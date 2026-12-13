use std::sync::Arc;

use landscape_common::{
    concurrency::{spawn_task, task_label},
    database::store::Change,
    event::dns::DstIpEvent,
    flow::ip_mark::IpConfig,
    service::controller::ConfigStoreController,
    wan_service::firewall::blacklist::{FirewallBlacklistConfig, FirewallBlacklistSource},
    wan_service::firewall::dataplane::FirewallDataplane,
};
use landscape_database::{
    firewall_blacklist::repository::FirewallBlacklistRepository,
    provider::LandscapeDBServiceProvider,
};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::geo::ip_service::GeoIpService;

#[derive(Clone)]
pub struct FirewallBlacklistService {
    store: FirewallBlacklistRepository,
    geo_ip_service: GeoIpService,
    dataplane: Arc<dyn FirewallDataplane>,
}

impl FirewallBlacklistService {
    pub async fn new(
        store: LandscapeDBServiceProvider,
        geo_ip_service: GeoIpService,
        mut receiver: broadcast::Receiver<DstIpEvent>,
        dataplane: Arc<dyn FirewallDataplane>,
    ) -> Self {
        let store = store.firewall_blacklist_store();
        let service = Self { store, geo_ip_service, dataplane };

        // Initial full sync. Pinned maps survive restarts, so clear stale
        // entries first (rules may have been deleted while the daemon was down).
        service.dataplane.reset_blacklist();
        let configs = service.list().await.unwrap_or_else(|error| {
            tracing::warn!(%error, "reading firewall blacklist configs for initial sync failed");
            Vec::new()
        });
        resolve_and_sync_blacklist(
            &service.geo_ip_service,
            configs.clone(),
            configs,
            service.dataplane.as_ref(),
        )
        .await;

        // Listen for GeoIP update events
        let service_clone = service.clone();
        spawn_task(task_label::task::FIREWALL_BLACKLIST_OBSERVER, async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    event = receiver.recv() => {
                        let Ok(event) = event else { break };
                        match event {
                            DstIpEvent::GeoIpUpdated { changed_keys } => {
                                tracing::info!(
                                    "refresh firewall blacklist for {} changed geo key(s)",
                                    changed_keys.len()
                                );
                                let configs = service_clone.list().await.unwrap_or_default();
                                let affected = affected_blacklist_configs(configs, &changed_keys);
                                if affected.is_empty() {
                                    continue;
                                }
                                resolve_and_sync_blacklist(
                                    &service_clone.geo_ip_service,
                                    affected,
                                    vec![],
                                    service_clone.dataplane.as_ref(),
                                )
                                .await;
                            }
                        }
                    }
                    _ = tick.tick() => {
                        // A temporary ban may have expired without a config change.
                        let configs = service_clone.list().await.unwrap_or_default();
                        if configs.iter().any(|c| c.expires_at.is_some()) {
                            resolve_and_sync_blacklist(
                                &service_clone.geo_ip_service,
                                configs.clone(),
                                configs,
                                service_clone.dataplane.as_ref(),
                            )
                            .await;
                        }
                    }
                }
            }
        });

        service
    }

    /// Per-rule packet counters from the datapath (empty when unavailable).
    pub fn blacklist_hits(
        &self,
    ) -> std::collections::HashMap<
        u32,
        landscape_common::wan_service::firewall::dataplane::BlacklistHitStat,
    > {
        self.dataplane.blacklist_hits()
    }
}

#[async_trait::async_trait]
impl ConfigStoreController for FirewallBlacklistService {
    type Id = Uuid;
    type Config = FirewallBlacklistConfig;
    type Store = FirewallBlacklistRepository;

    fn get_store(&self) -> &Self::Store {
        &self.store
    }

    async fn notify_changed(&self, changes: Vec<Change<Self::Config>>) {
        let new_configs: Vec<_> = changes.iter().map(|c| c.new.clone()).collect();
        let old_configs: Vec<_> = changes.iter().filter_map(|c| c.old.clone()).collect();
        resolve_and_sync_blacklist(
            &self.geo_ip_service,
            new_configs,
            old_configs,
            self.dataplane.as_ref(),
        )
        .await;
    }

    async fn notify_deleted(&self, old: Self::Config) {
        resolve_and_sync_blacklist(
            &self.geo_ip_service,
            vec![],
            vec![old],
            self.dataplane.as_ref(),
        )
        .await;
    }
}

fn affected_blacklist_configs(
    configs: Vec<FirewallBlacklistConfig>,
    changed_keys: &std::collections::HashSet<
        landscape_common::config_service::geo::GeoFileCacheKey,
    >,
) -> Vec<FirewallBlacklistConfig> {
    // `update_at` is unix milliseconds; `expires_at` is documented as unix
    // seconds, so normalize here instead of comparing two different clocks.
    let now = landscape_common::utils::time::get_f64_timestamp() / 1000.0;
    configs
        .into_iter()
        .filter(|config| {
            config.enable
                && !config.is_expired_at(now)
                && config.source.iter().any(|source| match source {
                    FirewallBlacklistSource::GeoKey(key) => {
                        changed_keys.iter().any(|changed| key.matches_file_cache_key(changed))
                    }
                    FirewallBlacklistSource::Config(_) => false,
                })
        })
        .collect()
}

pub async fn resolve_and_sync_blacklist(
    geo_ip_service: &GeoIpService,
    new_configs: Vec<FirewallBlacklistConfig>,
    old_configs: Vec<FirewallBlacklistConfig>,
    dataplane: &dyn FirewallDataplane,
) {
    let new_ips = resolve_configs(geo_ip_service, &new_configs, false).await;
    // Old side keeps expired entries so a deadline that just passed is removed
    // from the datapath instead of being silently skipped.
    let old_ips = resolve_configs(geo_ip_service, &old_configs, true).await;

    tracing::info!("sync firewall blacklist: new_ips={}, old_ips={}", new_ips.len(), old_ips.len());

    dataplane.sync_blacklist(new_ips, old_ips);
}

async fn resolve_configs(
    geo_ip_service: &GeoIpService,
    configs: &[FirewallBlacklistConfig],
    include_expired: bool,
) -> Vec<(u32, IpConfig)> {
    let mut result = vec![];
    let now = landscape_common::utils::time::get_f64_timestamp() / 1000.0;

    for config in configs.iter().filter(|c| c.enable && (include_expired || !c.is_expired_at(now)))
    {
        let slot = config.rule_slot();
        for source in &config.source {
            match source {
                FirewallBlacklistSource::Config(ip_config) => {
                    result.push((slot, ip_config.clone()));
                }
                FirewallBlacklistSource::GeoKey(geo_key) => {
                    let mut resolved = Vec::new();
                    geo_ip_service.extend_geo_key_ips(geo_key, &mut resolved).await;
                    result.extend(resolved.into_iter().map(|ip| (slot, ip)));
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use landscape_common::{
        config_service::geo::{GeoConfigKey, GeoFileCacheKey},
        flow::IpConfig,
    };
    use uuid::Uuid;

    use super::{FirewallBlacklistConfig, FirewallBlacklistSource, affected_blacklist_configs};

    fn geo_key(key: &str) -> GeoConfigKey {
        GeoConfigKey {
            name: "geoip".to_string(),
            key: key.to_string(),
            inverse: false,
            attribute_key: None,
        }
    }

    fn config(enable: bool, source: Vec<FirewallBlacklistSource>) -> FirewallBlacklistConfig {
        FirewallBlacklistConfig {
            id: Uuid::new_v4(),
            name: None,
            enable,
            source,
            remark: String::new(),
            update_at: 0.0,
            expires_at: None,
        }
    }

    #[test]
    fn only_blacklists_referencing_changed_geo_keys_are_selected() {
        let configs = vec![
            config(true, vec![FirewallBlacklistSource::GeoKey(geo_key("CN"))]),
            config(true, vec![FirewallBlacklistSource::GeoKey(geo_key("US"))]),
            config(
                true,
                vec![FirewallBlacklistSource::Config(IpConfig {
                    ip: "192.0.2.1".parse().unwrap(),
                    prefix: 24,
                })],
            ),
            config(false, vec![FirewallBlacklistSource::GeoKey(geo_key("CN"))]),
        ];
        let changed =
            HashSet::from([GeoFileCacheKey { name: "geoip".to_string(), key: "CN".to_string() }]);

        let affected = affected_blacklist_configs(configs, &changed);
        assert_eq!(affected.len(), 1);
        assert!(matches!(
            affected[0].source[0],
            FirewallBlacklistSource::GeoKey(ref key) if key.key == "CN"
        ));
    }
}
