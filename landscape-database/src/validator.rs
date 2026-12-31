use landscape_common::database::store::ConfigStore;
use sea_orm::DatabaseConnection;

use landscape_common::config_service::iface::{IfaceZoneType, ZoneAwareConfig, ZoneRequirement};
use landscape_common::service::ServiceConfigError;

use crate::iface::repository::NetIfaceRepository;
use crate::wan_link::repository::WanLinkRepository;
use landscape_common::wan_link::WanLinkKind;

/// 共享 zone 校验器:检查 config 的 iface 是否存在于 iface 表且
/// zone 类型满足服务域的 [`ZoneRequirement`]。
pub struct ZoneChecker {
    db: DatabaseConnection,
}

impl ZoneChecker {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    pub async fn check<C: ZoneAwareConfig>(&self, config: &C) -> Result<(), ServiceConfigError> {
        let iface_name = config.iface_name();
        let requirement = C::zone_requirement();

        if matches!(requirement, ZoneRequirement::WanOrPpp)
            && self.ppp_iface_is_declared(iface_name).await?
        {
            return Ok(());
        }

        if iface_name == "docker0" && matches!(requirement, ZoneRequirement::LanOnly) {
            return Ok(());
        }

        let iface_config = NetIfaceRepository::new(self.db.clone())
            .find_by_id(iface_name.to_string())
            .await
            .map_err(ServiceConfigError::internal)?
            .ok_or_else(|| ServiceConfigError::IfaceNotFound {
                iface_name: iface_name.to_string(),
            })?;

        let allowed = match requirement {
            ZoneRequirement::WanOnly | ZoneRequirement::WanOrPpp => {
                matches!(iface_config.zone_type, IfaceZoneType::Wan)
            }
            ZoneRequirement::LanOnly => matches!(iface_config.zone_type, IfaceZoneType::Lan),
            ZoneRequirement::WanOrLan => {
                matches!(iface_config.zone_type, IfaceZoneType::Wan | IfaceZoneType::Lan)
            }
            ZoneRequirement::LanOrUndefined => {
                matches!(iface_config.zone_type, IfaceZoneType::Lan | IfaceZoneType::Undefined)
            }
        };

        if allowed {
            Ok(())
        } else {
            Err(ServiceConfigError::ZoneMismatch {
                service_name: C::service_kind(),
                iface_name: iface_name.to_string(),
            })
        }
    }

    /// Whether a pppd WAN link owns `iface_name` as its ppp device, with the
    /// link's attach iface still present.
    async fn ppp_iface_is_declared(&self, iface_name: &str) -> Result<bool, ServiceConfigError> {
        let links = WanLinkRepository::new(self.db.clone())
            .list()
            .await
            .map_err(ServiceConfigError::internal)?;
        for link in links {
            let WanLinkKind::Pppd { ppp_iface_name, .. } = &link.kind else {
                continue;
            };
            if ppp_iface_name != iface_name {
                continue;
            }
            let attach_exists = NetIfaceRepository::new(self.db.clone())
                .find_by_id(link.attach_iface_name.clone())
                .await
                .map_err(ServiceConfigError::internal)?
                .is_some();
            if attach_exists {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::config_service::iface::{
        CreateDevType, NetworkIfaceConfig, ServiceKind, WifiMode,
    };
    use landscape_common::database::store::ConfigStore;
    use landscape_common::wan_link::{WanLinkConfig, WanLinkKind};
    use sea_orm::prelude::Uuid;

    use crate::provider::LandscapeDBServiceProvider;

    struct PppProbe(String);

    impl ZoneAwareConfig for PppProbe {
        fn iface_name(&self) -> &str {
            &self.0
        }
        fn zone_requirement() -> ZoneRequirement {
            ZoneRequirement::WanOrPpp
        }
        fn service_kind() -> ServiceKind {
            ServiceKind::RouteWan
        }
    }

    fn wan_iface(name: &str) -> NetworkIfaceConfig {
        NetworkIfaceConfig {
            name: name.to_string(),
            create_dev_type: CreateDevType::NoNeedToCreate,
            controller_name: None,
            vlan_parent: None,
            vlan_id: None,
            zone_type: IfaceZoneType::Wan,
            enable_in_boot: true,
            wifi_mode: WifiMode::default(),
            xps_rps: None,
            update_at: 0.0,
        }
    }

    fn lan_iface(name: &str) -> NetworkIfaceConfig {
        NetworkIfaceConfig { zone_type: IfaceZoneType::Lan, ..wan_iface(name) }
    }

    fn dhcp_v4_for(
        iface_name: &str,
    ) -> landscape_common::lan_service::lan_dhcpv4::config::DHCPv4ServiceConfig {
        use landscape_common::lan_service::lan_dhcpv4::config::DHCPv4ServerConfig;
        landscape_common::lan_service::lan_dhcpv4::config::DHCPv4ServiceConfig {
            iface_name: iface_name.to_string(),
            enable: true,
            config: DHCPv4ServerConfig::default(),
            update_at: 0.0,
        }
    }

    fn pppd_link(attach: &str, ppp: &str) -> WanLinkConfig {
        WanLinkConfig {
            id: Uuid::new_v4(),
            name: String::new(),
            isp: String::new(),
            rated_mbps: 0,
            attach_iface_name: attach.to_string(),
            link_chain_id: 0,
            kind: WanLinkKind::Pppd {
                ppp_iface_name: ppp.to_string(),
                peer_id: "peer".to_string(),
                password: "pass".to_string(),
                ac: None,
                plugin: Default::default(),
            },
            v4: Default::default(),
            pd: Default::default(),
            nat: Default::default(),
            firewall: Default::default(),
            mss: Default::default(),
            health_check: Default::default(),
            update_at: 0.0,
        }
    }

    #[tokio::test]
    async fn ppp_iface_declared_by_a_wan_link_is_accepted() {
        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        provider.iface_store().upsert(wan_iface("ens6")).await.unwrap();
        provider.wan_link_store().upsert(pppd_link("ens6", "ppp-ens6-1i73")).await.unwrap();

        let checker = ZoneChecker::new(provider.database());
        let probe = PppProbe("ppp-ens6-1i73".to_string());
        assert!(checker.check(&probe).await.is_ok());
    }

    #[tokio::test]
    async fn unknown_iface_is_rejected() {
        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let checker = ZoneChecker::new(provider.database());
        let probe = PppProbe("ppp-does-not-exist".to_string());
        assert!(matches!(
            checker.check(&probe).await,
            Err(ServiceConfigError::IfaceNotFound { .. })
        ));
    }

    /// AGENTS §11 R-767e8d8e：DHCPv4 写入必须过 ZoneChecker；未登记接口报 iface_not_found，
    /// WAN 分区报 zone_mismatch，先用 change_zone 登记为 LAN 后才允许落库。
    #[tokio::test]
    async fn dhcp_v4_write_requires_iface_registered_in_lan_zone() {
        use landscape_common::config_service::iface::ServiceKind;
        use landscape_common::database::error::DbError;

        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let store = provider.dhcp_v4_server_store();

        let err = store.checked_upsert(dhcp_v4_for("wlan0")).await.unwrap_err();
        assert!(
            matches!(
                err,
                DbError::Validation(ServiceConfigError::IfaceNotFound { ref iface_name })
                    if iface_name == "wlan0"
            ),
            "unregistered wlan0 must be rejected by ZoneChecker, got {err:?}"
        );

        provider.iface_store().upsert(wan_iface("wlan0")).await.unwrap();
        let err = store.checked_upsert(dhcp_v4_for("wlan0")).await.unwrap_err();
        assert!(
            matches!(
                err,
                DbError::Validation(ServiceConfigError::ZoneMismatch {
                    service_name: ServiceKind::DhcpV4,
                    ref iface_name,
                }) if iface_name == "wlan0"
            ),
            "WAN iface must be rejected for DHCPv4, got {err:?}"
        );

        // 模拟 ensure_iface_zone 的 change_zone(Lan) 登记后重试。
        let mut registered = wan_iface("wlan0");
        registered.zone_type = IfaceZoneType::Lan;
        registered.update_at = 1.0;
        provider.iface_store().upsert(registered).await.unwrap();
        store.checked_upsert(dhcp_v4_for("wlan0")).await.unwrap();

        // 对照：LAN 接口从初始状态就允许写入（换一个网段，避开跨接口地址池重叠校验）。
        provider.iface_store().upsert(lan_iface("wlan1")).await.unwrap();
        let mut lan_dhcp = dhcp_v4_for("wlan1");
        lan_dhcp.config.server_ip_addr = "192.168.99.1".parse().unwrap();
        lan_dhcp.config.ip_range_start = "192.168.99.2".parse().unwrap();
        store.checked_upsert(lan_dhcp).await.unwrap();
    }
}
