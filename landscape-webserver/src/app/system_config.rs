use axum::extract::FromRef;
use landscape::sys_service::config_service::LandscapeConfigService;
use landscape_common::sys_config::{
    ChangePasswordRequest, ConfigUpdateError, UpdateConnectMetricConfigRequest,
    UpdateDnsCacheConfigRequest, UpdateDnsMetricConfigRequest, UpdateDohConfigRequest,
    UpdateGatewayConfigRequest, UpdateLanHostnameConfigRequest, UpdateSelfMonitorConfigRequest,
    UpdateTimeConfigRequest, UpdateUiConfigRequest, UpdateWebConfigRequest,
};
use landscape_core::time::SyncTimeService;

use super::LandscapeApp;

pub(crate) enum SystemConfigChange {
    Time(UpdateTimeConfigRequest),
    LanHostname(UpdateLanHostnameConfigRequest),
    DnsCache(UpdateDnsCacheConfigRequest),
    Doh(UpdateDohConfigRequest),
    ConnectMetric(UpdateConnectMetricConfigRequest),
    DnsMetric(UpdateDnsMetricConfigRequest),
    SelfMonitor(UpdateSelfMonitorConfigRequest),
    Gateway(UpdateGatewayConfigRequest),
    WebAccess(UpdateWebConfigRequest),
    Ui(UpdateUiConfigRequest),
    Password(ChangePasswordRequest),
}

#[derive(Clone)]
pub(crate) struct SystemConfigEditor {
    config: LandscapeConfigService,
    pub(super) time: SyncTimeService,
}

impl FromRef<LandscapeApp> for SystemConfigEditor {
    fn from_ref(app: &LandscapeApp) -> Self {
        app.system.settings.clone()
    }
}

impl FromRef<SystemConfigEditor> for LandscapeConfigService {
    fn from_ref(editor: &SystemConfigEditor) -> Self {
        editor.config.clone()
    }
}

impl SystemConfigEditor {
    pub(crate) fn new(config: LandscapeConfigService, time: SyncTimeService) -> Self {
        Self { config, time }
    }

    pub(crate) fn web_https_port(&self) -> u16 {
        self.config.get_web_runtime_config().https_port
    }

    pub(crate) async fn apply(&self, change: SystemConfigChange) -> Result<(), ConfigUpdateError> {
        use SystemConfigChange::*;
        match change {
            Time(req) => {
                self.config
                    .update_time_config(req.new_time, req.expected_hash, |runtime| {
                        self.time.update_config(runtime)
                    })
                    .await
            }
            LanHostname(req) => {
                self.config
                    .update_lan_hostname_config(req.new_lan_hostname, req.expected_hash)
                    .await
            }
            DnsCache(req) => {
                if req.new_cache.adguard_filter.unwrap_or(false) {
                    let port = req
                        .new_cache
                        .adguard_port
                        .unwrap_or(landscape_common::sys_config::dns::DEFAULT_ADGUARD_FILTER_PORT);
                    landscape_common::sys_config::dns::probe_filter_upstream(port).await?;
                }
                self.config.update_dns_cache_config(req.new_cache, req.expected_hash).await
            }
            Doh(req) => self.config.update_doh_config(req.new_doh, req.expected_hash).await,
            ConnectMetric(req) => {
                self.config.update_connect_metric_config(req.config, req.expected_hash).await
            }
            DnsMetric(req) => {
                self.config.update_dns_metric_config(req.config, req.expected_hash).await
            }
            SelfMonitor(req) => {
                self.config.update_self_monitor_config(req.config, req.expected_hash).await
            }
            Gateway(req) => {
                self.config.update_gateway_config(req.new_gateway, req.expected_hash).await
            }
            WebAccess(req) => {
                self.config.update_web_config(req.port, req.https_port, req.expected_hash).await
            }
            Ui(req) => Ok(self.config.update_ui_config(req.new_ui, req.expected_hash).await?),
            Password(req) => self.config.change_password(req).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::{
        args::WebCommArgs,
        database::error::DbError,
        sys_config::{LandscapeTimeConfig, RuntimeConfig},
    };
    use landscape_database::provider::LandscapeDBServiceProvider;

    #[tokio::test]
    async fn only_committed_time_edits_reach_the_running_service() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(landscape_common::LAND_CONFIG),
            "[time]\nenabled = false\nservers = []\n",
        )
        .unwrap();
        let runtime = RuntimeConfig::new(WebCommArgs {
            config_dir: Some(dir.path().into()),
            ..Default::default()
        });
        let time = SyncTimeService::start(runtime.time.clone());
        let config =
            LandscapeConfigService::new(runtime, LandscapeDBServiceProvider::mem_test_db().await)
                .await;
        let editor = SystemConfigEditor::new(config.clone(), time.clone());
        let (_, hash) = config.get_time_config_from_file().unwrap();
        let edit = |enabled: bool, hash: String| {
            SystemConfigChange::Time(UpdateTimeConfigRequest {
                new_time: LandscapeTimeConfig {
                    enabled: Some(enabled),
                    servers: Some(vec!["127.0.0.1:1".into()]),
                    ..Default::default()
                },
                expected_hash: hash,
            })
        };
        assert!(time.sync_now().is_err());
        editor.apply(edit(true, hash.clone())).await.unwrap();
        assert!(time.status().enabled);
        assert!(time.sync_now().is_ok());
        assert!(matches!(
            editor.apply(edit(false, hash)).await,
            Err(ConfigUpdateError::Storage(DbError::Conflict))
        ));
        assert!(time.status().enabled);
        let (saved, hash) = config.get_time_config_from_file().unwrap();
        assert_eq!(saved.enabled, Some(true));
        editor.apply(edit(false, hash)).await.unwrap();
        assert!(time.sync_now().is_err());
        time.stop().await;
    }

    /// AGENTS §11 R-db7c80c5：过滤开关默认关闭；开启前探测目标端口，无可解析应答时拒绝保存。
    #[tokio::test]
    async fn enabling_filter_probes_port_and_refuses_save_when_unreachable() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(landscape_common::LAND_CONFIG), "").unwrap();
        let runtime = RuntimeConfig::new(WebCommArgs {
            config_dir: Some(dir.path().into()),
            ..Default::default()
        });
        let time = SyncTimeService::start(runtime.time.clone());
        let config =
            LandscapeConfigService::new(runtime, LandscapeDBServiceProvider::mem_test_db().await)
                .await;
        let editor = SystemConfigEditor::new(config.clone(), time.clone());
        let (cache, hash) = config.get_dns_cache_from_file().unwrap();
        assert_eq!(cache.adguard_filter, None, "过滤开关默认不写入开启");

        // 占住一个本机 UDP 端口但不回包：探测必然超时失败。
        let silent = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = silent.local_addr().unwrap().port();
        let mut enable = cache.clone();
        enable.adguard_filter = Some(true);
        enable.adguard_port = Some(port);
        let error = editor
            .apply(SystemConfigChange::DnsCache(UpdateDnsCacheConfigRequest {
                new_cache: enable,
                expected_hash: hash.clone(),
            }))
            .await
            .expect_err("探测不到的过滤端口不能保存开启");
        assert!(matches!(error, ConfigUpdateError::Dns(_)), "got {error:?}");
        let (saved, saved_hash) = config.get_dns_cache_from_file().unwrap();
        assert_eq!(saved.adguard_filter, None);
        assert_eq!(saved_hash, hash);

        // 关闭方向不需要探测：同一端口仍然沉默，也能正常保存。
        let mut disable = cache;
        disable.adguard_filter = Some(false);
        editor
            .apply(SystemConfigChange::DnsCache(UpdateDnsCacheConfigRequest {
                new_cache: disable,
                expected_hash: hash,
            }))
            .await
            .unwrap();
        assert_eq!(config.get_dns_cache_from_file().unwrap().0.adguard_filter, Some(false));
        drop(silent);
        time.stop().await;
    }
}
