use std::collections::HashMap;

pub use landscape_common::dev::iface::{IfaceInfo, IfaceTopology, IfacesInfo, RawIfaceInfo};
use landscape_common::service::ServiceConfigError;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::{
    config_service::iface::{
        CreateDevType, IfaceCpuSoftBalance, IfaceError, IfaceZoneType, NetworkIfaceConfig, WifiMode,
    },
    database::store::ConfigStore,
    dev::iface::{AddController, BridgeCreate, ChangeZone, VlanCreate},
};
use landscape_database::iface::repository::NetIfaceRepository;
use landscape_database::provider::LandscapeDBServiceProvider;

use super::iface_config::from_phy_dev;
use super::iface_ownership::{vlan_children_violation, vlan_parent_violation, vlan_slot_conflict};
use crate::get_iface_by_name;
use crate::wan_service::setting_iface_balance;
use landscape_common::LANDSCAPE_DEFAULT_LAN_NAME;

fn validate_vlan_request(
    name: &str,
    parent: &str,
    vlan_id: u16,
    name_exists: bool,
    parent_exists: bool,
) -> Result<(), IfaceError> {
    if !(1..=4094).contains(&vlan_id) {
        return Err(IfaceError::InvalidVlanId { vlan_id });
    }
    if name_exists {
        return Err(IfaceError::AlreadyExists { name: name.to_string() });
    }
    if !parent_exists {
        return Err(IfaceError::NotFound { iface_name: parent.to_string() });
    }
    Ok(())
}

/// 删除入口的类型守卫：`/bridge` 只删网桥、`/vlan` 只删 VLAN 子接口。
///
/// 两种删除在内核侧都是「按名字删 link」，不查类型的话 `DELETE /interfaces/vlan/ens18`
/// 会把物理口的 link 和它整条 WAN 配置一起抹掉。配置行不在时放行（内核里遗留的
/// 无名 link 仍要能清掉），类型由配置行的 `create_dev_type` 决定。
fn ensure_delete_kind(
    name: String,
    config: Option<&NetworkIfaceConfig>,
    expected: CreateDevType,
) -> Result<(), IfaceError> {
    let Some(config) = config else { return Ok(()) };
    if config.create_dev_type == expected {
        return Ok(());
    }
    Err(IfaceError::DeleteKindMismatch {
        iface_name: name,
        expected: dev_type_label(expected).to_string(),
        actual: dev_type_label(config.create_dev_type.clone()).to_string(),
    })
}

fn dev_type_label(dev_type: CreateDevType) -> &'static str {
    match dev_type {
        CreateDevType::NoNeedToCreate => "physical interface",
        CreateDevType::Bridge => "bridge",
        CreateDevType::Vlan => "VLAN sub-interface",
    }
}

/// interface manager
#[derive(Clone)]
pub struct IfaceManagerService {
    /// 配置存储
    pub store_service: LandscapeDBServiceProvider,

    pub store: NetIfaceRepository,
}

impl IfaceManagerService {
    pub async fn new(store_service: LandscapeDBServiceProvider) -> Self {
        let store = store_service.iface_store();
        crate::init_devs(store.list().await.unwrap()).await;
        Self { store, store_service }
    }

    pub async fn manage_dev(&self, dev_name: String) {
        if self.get_iface_config(dev_name.clone()).await.is_none()
            && let Some(iface) = get_iface_by_name(&dev_name).await
        {
            let config = from_phy_dev(&iface);
            self.set_iface_config(config).await;
        }
    }

    pub async fn old_read_ifaces(&self) -> Vec<IfaceTopology> {
        let all_alive_devs = crate::get_all_devices().await;
        let add_wifi_dev = crate::get_all_wifi_devices().await;
        let all_config = self.list().await.unwrap_or_default();

        let mut comfig_map: HashMap<String, NetworkIfaceConfig> = HashMap::new();
        for config in all_config.into_iter() {
            comfig_map.insert(config.get_iface_name(), config);
        }

        let mut info = vec![];
        for each in all_alive_devs.into_iter() {
            if each.is_lo() {
                continue;
            }
            let config = if let Some(config) = comfig_map.remove(&each.name) {
                config
            } else {
                from_phy_dev(&each)
            };

            let wifi_info = add_wifi_dev.get(&config.name).cloned();
            info.push(IfaceTopology { config, status: each, wifi_info });
        }

        info
    }

    /// 读取所有的配置
    /// 返回已配置的网卡列表和未配置的网卡列表
    pub async fn read_ifaces(&self) -> IfacesInfo {
        let all_config = self.list().await.unwrap_or_default();
        let all_alive_devs = crate::get_all_devices().await;
        let mut all_wifi_dev = crate::get_all_wifi_devices().await;

        // 已有配置的 map
        let mut comfig_map: HashMap<String, NetworkIfaceConfig> = HashMap::new();
        for config in all_config.into_iter() {
            comfig_map.insert(config.get_iface_name(), config);
        }

        let mut managed = vec![];
        let mut unmanaged = vec![];

        for each in all_alive_devs.into_iter() {
            let wifi_info = all_wifi_dev.remove(&each.name);

            if let Some(config) = comfig_map.remove(&each.name) {
                // 如果是已经纳入配置的
                managed.push(IfaceInfo { config, status: Some(each), wifi_info });
            } else {
                unmanaged.push(RawIfaceInfo { status: each, wifi_info });
            };
        }
        IfacesInfo { managed, unmanaged }
    }

    pub async fn create_bridge(
        &self,
        bridge_config: BridgeCreate,
    ) -> Result<(), ServiceConfigError> {
        let name = bridge_config.name.clone();
        if crate::create_bridge(name.clone()).await {
            let bridge_info = NetworkIfaceConfig::crate_bridge(name, None);
            self.set_iface_config(bridge_info).await;
            Ok(())
        } else {
            Err(ServiceConfigError::InvalidConfig {
                reason: format!("failed to create bridge '{name}'"),
            })
        }
    }

    pub async fn create_vlan(&self, vlan_config: VlanCreate) -> Result<(), IfaceError> {
        let VlanCreate { name, parent, vlan_id, zone_type, enable_in_boot } = vlan_config;
        let name_exists = self.get_iface_config(name.clone()).await.is_some();
        let parent_dev = get_iface_by_name(&parent).await;
        validate_vlan_request(&name, &parent, vlan_id, name_exists, parent_dev.is_some())?;
        let Some(parent_dev) = parent_dev else {
            // validate_vlan_request 已经挡过，这里只是把 Option 收窄。
            return Err(IfaceError::NotFound { iface_name: parent });
        };

        // 归属规则先过，再碰内核：内核变更不可回滚，判据必须在动手之前。
        let parent_config = self.get_iface_config(parent.clone()).await;
        if let Some(err) =
            vlan_parent_violation(&parent_dev, parent_config.as_ref(), LANDSCAPE_DEFAULT_LAN_NAME)
        {
            return Err(err);
        }
        if let Some(err) = vlan_slot_conflict(
            &self.list().await.unwrap_or_default(),
            &crate::get_all_devices().await,
            &parent,
            parent_dev.index,
            vlan_id,
        ) {
            return Err(err);
        }

        if crate::create_vlan(name.clone(), parent.clone(), vlan_id).await {
            let mut vlan_info = NetworkIfaceConfig::crate_vlan(
                name.clone(),
                parent.clone(),
                vlan_id,
                Some(zone_type),
            );
            vlan_info.enable_in_boot = enable_in_boot;
            self.set_iface_config(vlan_info).await;
            Ok(())
        } else {
            Err(IfaceError::VlanCreateFailed { name, parent })
        }
    }

    pub async fn delete_bridge(&self, name: String) -> Result<(), IfaceError> {
        let config = self.get_iface_config(name.clone()).await;
        let link_exists = get_iface_by_name(&name).await.is_some();
        ensure_delete_kind(name.clone(), config.as_ref(), CreateDevType::Bridge)?;
        if !link_exists && config.is_none() {
            return Err(IfaceError::NotFound { iface_name: name });
        }
        if !crate::delete_bridge(name.clone()).await && link_exists {
            return Err(IfaceError::DeleteFailed { iface_name: name });
        }

        // Deleting a bridge detaches its members in the kernel, so their persisted
        // controller_name must be cleared too. Otherwise a reboot would try to
        // re-attach them to a bridge that no longer exists.
        let configs = self.list().await.unwrap_or_default();
        for mut config in configs {
            if config.controller_name.as_deref() == Some(name.as_str()) {
                config.controller_name = None;
                self.set_iface_config(config).await;
            }
        }

        let _ = self.delete(name).await;
        Ok(())
    }

    pub async fn delete_vlan(&self, name: String) -> Result<(), IfaceError> {
        // VLAN 子接口同样是普通 link，内核删除路径与网桥一致；区别只在
        // 持久化侧没有成员需要解绑。
        // link 可能已经不存在（父接口被移除、重启前被人工删除）；此时仍要
        // 删掉配置，否则残留的 iface 条目会让同名 VLAN 再也建不回来。
        let config = self.get_iface_config(name.clone()).await;
        let link_exists = get_iface_by_name(&name).await.is_some();
        ensure_delete_kind(name.clone(), config.as_ref(), CreateDevType::Vlan)?;
        if !link_exists && config.is_none() {
            return Err(IfaceError::NotFound { iface_name: name });
        }
        if link_exists && !crate::delete_bridge(name.clone()).await {
            return Err(IfaceError::DeleteFailed { iface_name: name });
        }
        let _ = self.delete(name).await;
        Ok(())
    }

    pub async fn set_controller(
        &self,
        AddController {
            link_name,
            link_ifindex: _,
            master_name,
            master_ifindex,
        }: AddController,
    ) -> Result<(), IfaceError> {
        // 挂到网桥上会把父口的上下行整段吞掉：VLAN 子接口还在，流量却没了。
        if master_ifindex.is_some() || master_name.is_some() {
            self.ensure_no_vlan_children(&link_name).await?;
        }
        let Some(iface_info) = crate::set_controller(&link_name, master_ifindex).await else {
            return Err(IfaceError::SetControllerFailed { iface_name: link_name.clone() });
        };
        let mut link_config =
            if let Some(link_config) = self.get_iface_config(link_name.clone()).await {
                link_config
            } else {
                from_phy_dev(&iface_info)
            };
        link_config.controller_name = master_name;
        self.set_iface_config(link_config).await;
        Ok(())
    }

    /// 接口还挂着 VLAN 子接口时拒绝改动它的归属（分区、master）。
    async fn ensure_no_vlan_children(&self, name: &str) -> Result<(), IfaceError> {
        let devices = crate::get_all_devices().await;
        let index = devices.iter().find(|dev| dev.name == name).map(|dev| dev.index);
        let configs = self.list().await.unwrap_or_default();
        match vlan_children_violation(&configs, &devices, name, index) {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// 改分区前的判据。命令类接口要能在动手之前就把「不能这么改」说出来：
    /// 一旦先拆服务、再发现改不了，接口就停在半拆状态。
    pub async fn ensure_zone_change_allowed(
        &self,
        iface_name: &str,
        zone: IfaceZoneType,
    ) -> Result<(), IfaceError> {
        let stored = self.get_iface_config(iface_name.to_string()).await;
        let live = get_iface_by_name(iface_name).await;
        if stored.is_none() && live.is_none() {
            return Err(IfaceError::NotFound { iface_name: iface_name.to_string() });
        }
        if matches!(zone, IfaceZoneType::Wan) {
            self.ensure_no_vlan_children(iface_name).await?;
        }
        Ok(())
    }

    pub async fn change_zone(
        &self,
        ChangeZone { iface_name, zone, .. }: ChangeZone,
    ) -> Result<(), IfaceError> {
        self.ensure_zone_change_allowed(&iface_name, zone.clone()).await?;
        let link_config = if let Some(link_config) = self.get_iface_config(iface_name.clone()).await
        {
            Some(link_config)
        } else {
            get_iface_by_name(&iface_name).await.map(|iface| from_phy_dev(&iface))
        };

        if let Some(mut link_config) = link_config {
            if matches!(zone, IfaceZoneType::Wan) {
                crate::set_controller(&iface_name, None).await;
                link_config.controller_name = None;
            }
            link_config.zone_type = zone;
            self.set_iface_config(link_config).await;
        }
        Ok(())
    }

    /// 切 wifi 模式。
    ///
    /// 顺序固定：先确认接口存在 → 先让内核改设备 → 改成功才落配置库。
    /// 反过来（先落库再改设备）会留下「配置说 AP、设备还是 managed」的假成功，
    /// 而失败又只记日志时，界面看到的就是「点了没反应」。
    pub async fn change_wifi_mode(
        &self,
        iface_name: String,
        mode: WifiMode,
    ) -> Result<(), IfaceError> {
        self.ensure_iface_exists(&iface_name).await?;

        let mut link_config =
            if let Some(link_config) = self.get_iface_config(iface_name.clone()).await {
                link_config
            } else if let Some(iface_info) = get_iface_by_name(&iface_name).await {
                from_phy_dev(&iface_info)
            } else {
                return Err(IfaceError::NotFound { iface_name });
            };

        if let Err(err) = crate::using_iw_change_wifi_mode(&link_config.name, &mode) {
            tracing::error!("change wifi mode for {} failed: {err}", link_config.name);
            return Err(IfaceError::ApplyFailed {
                iface_name: link_config.name,
                attr: "wifi_mode".to_string(),
            });
        }

        // 如果设置为 client 需要清理 controller 配置
        if matches!(mode, WifiMode::Client) {
            crate::set_controller(&iface_name, None).await;
            link_config.controller_name = None;
        }

        link_config.wifi_mode = mode;
        self.set_iface_config(link_config).await;
        Ok(())
    }

    /// 接口是否既不在配置库、也不在内核里。写操作前必须先过这一关，
    /// 否则「改一个不存在的接口」会被上层包成 200，失败被伪装成成功。
    pub async fn ensure_iface_exists(&self, iface_name: &str) -> Result<(), IfaceError> {
        if self.get_iface_config(iface_name.to_string()).await.is_some() {
            return Ok(());
        }
        if get_iface_by_name(iface_name).await.is_some() {
            return Ok(());
        }
        Err(IfaceError::NotFound { iface_name: iface_name.to_string() })
    }

    pub async fn change_dev_status(
        &self,
        iface_name: String,
        enable_in_boot: bool,
    ) -> Result<(), IfaceError> {
        self.ensure_iface_exists(&iface_name).await?;
        crate::change_dev_status(&iface_name, enable_in_boot).await;
        Ok(())
    }

    pub async fn change_dev_boot_status(
        &self,
        iface_name: String,
        enable_in_boot: bool,
    ) -> Result<(), IfaceError> {
        self.ensure_iface_exists(&iface_name).await?;

        if enable_in_boot {
            let _ = crate::change_dev_status(&iface_name, true).await;
        }

        let mut link_config =
            if let Some(link_config) = self.get_iface_config(iface_name.clone()).await {
                link_config
            } else if let Some(iface_info) = get_iface_by_name(&iface_name).await {
                from_phy_dev(&iface_info)
            } else {
                // ensure_iface_exists 已经挡过一次，这里只是兜底：期间接口被删掉也要报错，不能装作成功。
                return Err(IfaceError::NotFound { iface_name });
            };

        link_config.enable_in_boot = enable_in_boot;
        self.set_iface_config(link_config).await;
        Ok(())
    }

    /// 开/关 XPS-RPS 软负载。
    ///
    /// 与 wifi 模式同口径：设备层写成功才落配置库，写失败（`/sys` 只读、队列文件不在）
    /// 一律返错，不再「日志一条、接口 200」。
    pub async fn change_cpu_balance(
        &self,
        iface_name: String,
        balance: Option<IfaceCpuSoftBalance>,
    ) -> Result<(), IfaceError> {
        self.ensure_iface_exists(&iface_name).await?;

        let mut link_config =
            if let Some(link_config) = self.get_iface_config(iface_name.clone()).await {
                link_config
            } else if let Some(iface_info) = get_iface_by_name(&iface_name).await {
                from_phy_dev(&iface_info)
            } else {
                return Err(IfaceError::NotFound { iface_name });
            };

        match (&link_config.xps_rps, balance) {
            (_, Some(config)) => {
                if let Err(err) = setting_iface_balance(&link_config.name, config.clone()) {
                    tracing::error!("setting cpu balance for {} failed: {err:?}", link_config.name);
                    return Err(IfaceError::ApplyFailed {
                        iface_name: link_config.name,
                        attr: "xps_rps".to_string(),
                    });
                }
                link_config.xps_rps = Some(config);
            }
            (Some(_), None) => {
                if let Err(err) = crate::wan_service::setting_iface_balance(
                    &link_config.name,
                    IfaceCpuSoftBalance { xps: "0".into(), rps: "0".into() },
                ) {
                    tracing::error!("reset cpu balance for {} failed: {err:?}", link_config.name);
                    return Err(IfaceError::ApplyFailed {
                        iface_name: link_config.name,
                        attr: "xps_rps".to_string(),
                    });
                }
                link_config.xps_rps = None;
            }
            (None, None) => {
                // nothing to do
            }
        }

        self.set_iface_config(link_config).await;
        Ok(())
    }

    async fn set_iface_config(&self, config: NetworkIfaceConfig) {
        let store = self.store_service.iface_store();
        store.upsert(config).await.unwrap();
        drop(store);
    }

    pub async fn get_iface_config(&self, key: String) -> Option<NetworkIfaceConfig> {
        let store = self.store_service.iface_store();
        store.find_by_id(key).await.ok()?
    }

    pub async fn get_all_wan_iface_config(&self) -> Vec<NetworkIfaceConfig> {
        self.store.get_all_wan_iface().await.unwrap_or_default()
    }
}

#[async_trait::async_trait]
impl ConfigStoreController for IfaceManagerService {
    type Id = String;

    type Config = NetworkIfaceConfig;

    type Store = NetIfaceRepository;

    fn get_store(&self) -> &Self::Store {
        &self.store
    }
}

#[cfg(test)]
mod tests {
    use super::validate_vlan_request;
    use crate::config_service::iface_service::IfaceManagerService;
    use landscape_common::config_service::iface::{
        CreateDevType, IfaceCpuSoftBalance, IfaceError, IfaceZoneType, NetworkIfaceConfig, WifiMode,
    };
    use landscape_common::dev::iface::ChangeZone;
    use landscape_database::provider::LandscapeDBServiceProvider;

    fn err(result: Result<(), IfaceError>) -> IfaceError {
        match result {
            Err(error) => error,
            Ok(()) => panic!("expected an error"),
        }
    }

    fn service(provider: LandscapeDBServiceProvider) -> IfaceManagerService {
        // 不走 `IfaceManagerService::new`：它会去拉内核设备表。
        IfaceManagerService {
            store: provider.iface_store(),
            store_service: provider,
        }
    }

    /// 访客 AP 向导（F2）当初就是靠「`change_zone` 不返回错误」把登记失败吞掉的：
    /// 接口既不在配置库也不在内核里，分区一条都没写，向导照样往下建 DHCP。
    #[tokio::test]
    async fn zone_change_on_unknown_iface_fails_instead_of_pretending() {
        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let svc = service(provider);
        for zone in [IfaceZoneType::Lan, IfaceZoneType::Wan, IfaceZoneType::Undefined] {
            let name = format!("ghost-{zone:?}");
            assert!(matches!(
                err(svc.change_zone(ChangeZone { iface_name: name.clone(), zone, confirm_lockout: false }).await),
                IfaceError::NotFound { iface_name } if iface_name == name
            ));
            assert!(svc.get_iface_config(name).await.is_none());
        }
    }

    /// R1-F1：wifi 模式与 XPS/RPS 两条改写以前不查存在性，接口被打成 200、
    /// 配置库里也不会出现这一行。现在必须先老实报 not found，且不落库。
    #[tokio::test]
    async fn wifi_mode_and_cpu_balance_on_unknown_iface_fail_instead_of_pretending() {
        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let svc = service(provider);

        let name = "ghost-wifi".to_string();
        assert!(matches!(
            err(svc.change_wifi_mode(name.clone(), WifiMode::Client).await),
            IfaceError::NotFound { iface_name } if iface_name == name
        ));
        assert!(svc.get_iface_config(name.clone()).await.is_none());

        let name = "ghost-xps".to_string();
        assert!(matches!(
            err(
                svc.change_cpu_balance(
                    name.clone(),
                    Some(IfaceCpuSoftBalance { xps: "1".into(), rps: "1".into() })
                )
                .await
            ),
            IfaceError::NotFound { iface_name } if iface_name == name
        ));
        assert!(svc.get_iface_config(name).await.is_none());
    }

    #[test]
    fn vlan_request_rejects_out_of_range_id() {
        for vlan_id in [0, 4095, u16::MAX] {
            assert!(matches!(
                err(validate_vlan_request("vlan10", "eth0", vlan_id, false, true)),
                IfaceError::InvalidVlanId { vlan_id: rejected } if rejected == vlan_id
            ));
        }
        assert!(validate_vlan_request("vlan10", "eth0", 1, false, true).is_ok());
        assert!(validate_vlan_request("vlan10", "eth0", 4094, false, true).is_ok());
    }

    #[test]
    fn vlan_request_rejects_duplicate_name_or_missing_parent() {
        assert!(matches!(
            err(validate_vlan_request("vlan10", "eth0", 10, true, true)),
            IfaceError::AlreadyExists { name } if name == "vlan10"
        ));
        assert!(matches!(
            err(validate_vlan_request("vlan10", "eth9", 10, false, false)),
            IfaceError::NotFound { iface_name } if iface_name == "eth9"
        ));
        assert!(validate_vlan_request("vlan10", "eth0", 10, false, true).is_ok());
    }

    /// R1-F2：`DELETE /vlan/{name}` 与 `/bridge/{name}` 在内核侧都是「按名字删 link」。
    /// 不查类型的话，拿 `/vlan/ens18` 就能把物理口的 link 连同整条 WAN 配置抹掉；
    /// 两个对象都不存在时又要老实报 404，不能把「什么都没删」包成 200。
    #[tokio::test]
    async fn delete_endpoints_check_kind_and_presence_instead_of_pretending() {
        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let svc = service(provider);

        // ① 类型不符：物理口 / 网桥都不许从 `/vlan` 删，配置行必须原样留着。
        let phy = {
            let mut config = NetworkIfaceConfig::crate_bridge("ens18-phy".to_string(), None);
            config.create_dev_type = CreateDevType::NoNeedToCreate;
            config
        };
        svc.set_iface_config(phy.clone()).await;
        assert!(matches!(
            err(svc.delete_vlan(phy.name.clone()).await),
            IfaceError::DeleteKindMismatch { iface_name, .. } if iface_name == phy.name
        ));
        assert!(svc.get_iface_config(phy.name.clone()).await.is_some());

        let bridge = NetworkIfaceConfig::crate_bridge("br-r1f2".to_string(), None);
        svc.set_iface_config(bridge.clone()).await;
        assert!(matches!(
            err(svc.delete_vlan(bridge.name.clone()).await),
            IfaceError::DeleteKindMismatch { iface_name, .. } if iface_name == bridge.name
        ));
        assert!(matches!(
            err(svc.delete_bridge(phy.name.clone()).await),
            IfaceError::DeleteKindMismatch { iface_name, .. } if iface_name == phy.name
        ));
        assert!(svc.get_iface_config(bridge.name.clone()).await.is_some());

        // ② 什么都没有：不是幂等成功，是 404。
        for name in ["ghost-vlan".to_string(), "ghost-bridge".to_string()] {
            assert!(matches!(
                err(svc.delete_vlan(name.clone()).await),
                IfaceError::NotFound { iface_name } if iface_name == name
            ));
            assert!(matches!(
                err(svc.delete_bridge(name.clone()).await),
                IfaceError::NotFound { iface_name } if iface_name == name
            ));
        }

        // ③ link 已经不在、配置行还在：清理路径仍要放行（否则同名 VLAN 再也建不回来）。
        let vlan = NetworkIfaceConfig::crate_vlan(
            "ens18.100".to_string(),
            "ens18".to_string(),
            100,
            Some(IfaceZoneType::Lan),
        );
        svc.set_iface_config(vlan.clone()).await;
        assert!(svc.delete_vlan(vlan.name.clone()).await.is_ok());
        assert!(svc.get_iface_config(vlan.name.clone()).await.is_none());

        // ④ 网桥自身删得掉，成员口的 controller_name 一并清空。
        let member = {
            let mut config = NetworkIfaceConfig::crate_bridge("ens19-member".to_string(), None);
            config.create_dev_type = CreateDevType::NoNeedToCreate;
            config.controller_name = Some(bridge.name.clone());
            config
        };
        svc.set_iface_config(member.clone()).await;
        assert!(svc.delete_bridge(bridge.name.clone()).await.is_ok());
        assert!(svc.get_iface_config(bridge.name.clone()).await.is_none());
        let member_after = svc.get_iface_config(member.name.clone()).await.unwrap();
        assert!(member_after.controller_name.is_none());
        assert_eq!(member_after.create_dev_type, CreateDevType::NoNeedToCreate);
    }
}
