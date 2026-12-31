use axum::extract::{ConnectInfo, Path, State};
use landscape::{
    addresses_by_iface_name, canonical_ip, get_existing_linklocal, get_iface_by_name,
    prefix_contains, set_iface_ip_no_limit,
};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::dev::iface::{IfaceTopology, IfacesInfo};
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::{
    config_service::iface::{IfaceCpuSoftBalance, NetworkIfaceConfig},
    dev::iface::{BridgeCreate, VlanCreate},
};
use landscape_common::{
    config_service::iface::{IfaceZoneType, WifiMode},
    dev::iface::{AddController, ChangeZone},
};
use std::net::{IpAddr, SocketAddr};
use tracing::error;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiPath, JsonBody};
use crate::apps::wiring::iface_is_app_wired;
use crate::error::LandscapeApiError;
use crate::system::safe_mode::{arm_network_rollback, begin_network_change, cancel_network_change};
use crate::{LandscapeApp, api::LandscapeApiResp, error::LandscapeApiResult};
use landscape::sys_service::config_service::LandscapeConfigService;

/// 应用 TUN 的接线由安装流程锁定，接口层的区域/上级变更一律拒绝。
/// 这里必须在任何副作用（清理 DHCP、移除服务）之前调用。
async fn ensure_iface_wiring_editable(iface_name: &str) -> Result<(), LandscapeApiError> {
    match iface_is_app_wired(iface_name).await {
        Ok(false) => Ok(()),
        Ok(true) => {
            Err(LandscapeApiError::AppWiringReadonly { iface_name: iface_name.to_string() })
        }
        Err(err) => Err(LandscapeApiError::AppWiringStore(err)),
    }
}

/// 该网口是否承载当前面板会话。
///
/// 判据是内核地址：面板监听的地址来自网口配置，配置库里没有「管理口」这个字段，
/// 所以只能拿网口的**内核地址前缀**去套请求源地址。前缀里不含源地址就不是管理面。
/// 同族之外一律不命中（IPv4 网口不吃 IPv6 源地址），宁可漏判也不误把别的口当管理面。
async fn iface_carries_source(iface_name: &str, source: IpAddr) -> bool {
    addresses_by_iface_name(iface_name.to_string())
        .await
        .into_iter()
        .any(|info| prefix_contains(info.address, info.prefix_len, source))
}

/// 任何会让当前管理口断线的接口写操作都在服务端拒绝。
/// 前端的输入确认只是提示，不能替代后端闸：直接调 API 也必须挡住。
fn lockout_error(iface_name: &str, source: IpAddr) -> LandscapeApiError {
    LandscapeApiError::IfaceChangeWouldLockout {
        iface_name: iface_name.to_string(),
        peer: source.to_string(),
    }
}

async fn ensure_session_kept(iface_name: &str, source: IpAddr) -> Result<(), LandscapeApiError> {
    if iface_carries_source(iface_name, source).await {
        return Err(lockout_error(iface_name, source));
    }
    Ok(())
}

/// 只有「停用」才可能断线；启用永不放行闸。
fn status_change_would_lockout(enable: bool, carries_source: bool) -> bool {
    !enable && carries_source
}

pub fn get_iface_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_ifaces_old))
        .routes(routes!(get_ifaces_new))
        .routes(routes!(get_wan_ifaces))
        .routes(routes!(get_wan_candidates))
        .routes(routes!(manage_ifaces))
        .routes(routes!(create_bridge))
        .routes(routes!(create_vlan))
        .routes(routes!(delete_vlan))
        .routes(routes!(delete_bridge))
        .routes(routes!(set_controller))
        .routes(routes!(preview_zone_change))
        .routes(routes!(change_zone))
        .routes(routes!(change_dev_status))
        .routes(routes!(change_dev_boot_status))
        .routes(routes!(change_wifi_mode))
        .routes(routes!(get_cpu_balance, set_cpu_balance))
}

#[utoipa::path(
    get,
    path = "/all_old",
    tag = "Interfaces",
    operation_id = "get_ifaces_old",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<IfaceTopology>>))
)]
async fn get_ifaces_old(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<IfaceTopology>> {
    let result = state.managed.iface_config_service.old_read_ifaces().await;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/all",
    tag = "Interfaces",
    operation_id = "get_ifaces_new",
    responses((status = 200, description = "Success", body = CommonApiResp<IfacesInfo>))
)]
async fn get_ifaces_new(State(state): State<LandscapeApp>) -> LandscapeApiResult<IfacesInfo> {
    let result = state.managed.iface_config_service.read_ifaces().await;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/wan_configs",
    tag = "Interfaces",
    operation_id = "get_wan_ifaces",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<NetworkIfaceConfig>>))
)]
async fn get_wan_ifaces(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<NetworkIfaceConfig>> {
    let result = state.managed.iface_config_service.get_all_wan_iface_config().await;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/wan_candidates",
    tag = "Interfaces",
    operation_id = "get_wan_candidates",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<String>>))
)]
async fn get_wan_candidates(State(state): State<LandscapeApp>) -> LandscapeApiResult<Vec<String>> {
    let mut names: Vec<String> = state
        .managed
        .iface_config_service
        .get_all_wan_iface_config()
        .await
        .into_iter()
        .map(|c| c.name)
        .collect();

    let pppd_ifaces: Vec<String> = state
        .managed
        .wan_link_service
        .list()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|link| match link.kind {
            landscape_common::wan_link::WanLinkKind::Pppd { ppp_iface_name, .. } => {
                Some(ppp_iface_name)
            }
            _ => None,
        })
        .collect();

    for ppp_iface_name in pppd_ifaces {
        if !names.iter().any(|n| n == &ppp_iface_name) {
            names.push(ppp_iface_name);
        }
    }

    LandscapeApiResp::success(names)
}

#[utoipa::path(
    post,
    path = "/manage/{iface_name}",
    tag = "Interfaces",
    operation_id = "manage_iface",
    params(("iface_name" = String, Path, description = "Interface name")),
    responses((status = 200, description = "Success"))
)]
async fn manage_ifaces(
    State(state): State<LandscapeApp>,
    Path(iface_name): Path<String>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&iface_name).await?;
    state.managed.iface_config_service.manage_dev(iface_name).await;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/bridge",
    tag = "Interfaces",
    operation_id = "create_bridge",
    request_body = BridgeCreate,
    responses((status = 200, description = "Success"))
)]
async fn create_bridge(
    State(state): State<LandscapeApp>,
    JsonBody(bridge_create_request): JsonBody<BridgeCreate>,
) -> LandscapeApiResult<()> {
    state.managed.iface_config_service.create_bridge(bridge_create_request).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    delete,
    path = "/bridge/{bridge_name}",
    tag = "Interfaces",
    operation_id = "delete_bridge",
    params(("bridge_name" = String, Path, description = "Bridge name")),
    responses((status = 200, description = "Success"))
)]
async fn delete_bridge(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    Path(bridge_name): Path<String>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&bridge_name).await?;
    ensure_session_kept(&bridge_name, connect_info.0.ip()).await?;
    let mut session = begin_network_change(&config, &state.home_path).await?;
    let mutation: Result<(), LandscapeApiError> = async {
        state.remove_iface_services(&bridge_name).await;
        state.managed.iface_config_service.delete_bridge(bridge_name).await?;
        Ok(())
    }
    .await;
    match mutation {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:delete_bridge")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error)
        }
    }
}

#[utoipa::path(
    post,
    path = "/vlan",
    tag = "Interfaces",
    operation_id = "create_vlan",
    request_body = VlanCreate,
    responses((status = 200, description = "Success"))
)]
async fn create_vlan(
    State(state): State<LandscapeApp>,
    JsonBody(vlan_create_request): JsonBody<VlanCreate>,
) -> LandscapeApiResult<()> {
    state.managed.iface_config_service.create_vlan(vlan_create_request).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    delete,
    path = "/vlan/{vlan_name}",
    tag = "Interfaces",
    operation_id = "delete_vlan",
    params(("vlan_name" = String, Path, description = "VLAN interface name")),
    responses((status = 200, description = "Success"))
)]
async fn delete_vlan(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    Path(vlan_name): Path<String>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&vlan_name).await?;
    ensure_session_kept(&vlan_name, connect_info.0.ip()).await?;
    let mut session = begin_network_change(&config, &state.home_path).await?;
    let mutation: Result<(), LandscapeApiError> = async {
        state.remove_iface_services(&vlan_name).await;
        state.managed.iface_config_service.delete_vlan(vlan_name).await?;
        Ok(())
    }
    .await;
    match mutation {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:delete_vlan")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error)
        }
    }
}

#[utoipa::path(
    post,
    path = "/controller",
    tag = "Interfaces",
    operation_id = "set_controller",
    request_body = AddController,
    responses((status = 200, description = "Success"))
)]
async fn set_controller(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    JsonBody(controller): JsonBody<AddController>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&controller.link_name).await?;
    if let Some(master_name) = controller.master_name.as_deref() {
        ensure_iface_wiring_editable(master_name).await?;
        ensure_session_kept(&controller.link_name, connect_info.0.ip()).await?;
    } else {
        // 解绑时当前会话若在该网桥上，摘成员同样可能把管理面带走。
        if let Some(previous_master) = state
            .managed
            .iface_config_service
            .get_iface_config(controller.link_name.clone())
            .await
            .and_then(|config| config.controller_name)
        {
            ensure_session_kept(&previous_master, connect_info.0.ip()).await?;
        }
    }
    let mut session = begin_network_change(&config, &state.home_path).await?;
    match state.managed.iface_config_service.set_controller(controller).await {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:set_controller")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error.into())
        }
    }
}

// 切换 网卡 所属区域
// 改区前预演：只读，不产生副作用。界面拿它决定要不要把「会断线」写进确认框。
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ZoneChangePreview {
    pub iface_name: String,
    pub zone: IfaceZoneType,
    pub current_zone: Option<IfaceZoneType>,
    /// 该口是否承载当前请求的源地址（即「改它会把自己切掉」）
    pub carries_current_session: bool,
    /// 当前请求源地址，界面直接显示，不让前端自己推断
    pub source: String,
    /// 该口当前内核地址（含前缀），用来解释判定依据
    pub addresses: Vec<String>,
}

#[utoipa::path(
    post,
    path = "/zone/preview",
    tag = "Interfaces",
    operation_id = "preview_zone_change",
    request_body = ChangeZone,
    responses((status = 200, description = "Success", body = CommonApiResp<ZoneChangePreview>))
)]
async fn preview_zone_change(
    State(state): State<LandscapeApp>,
    connect_info: ConnectInfo<SocketAddr>,
    JsonBody(change): JsonBody<ChangeZone>,
) -> LandscapeApiResult<ZoneChangePreview> {
    let source = canonical_ip(connect_info.0.ip());
    let addrs = addresses_by_iface_name(change.iface_name.clone()).await;
    let carries_current_session =
        addrs.iter().any(|info| prefix_contains(info.address, info.prefix_len, source));
    let current_zone = state
        .managed
        .iface_config_service
        .get_iface_config(change.iface_name.clone())
        .await
        .map(|config| config.zone_type);
    LandscapeApiResp::success(ZoneChangePreview {
        iface_name: change.iface_name,
        zone: change.zone,
        current_zone,
        carries_current_session,
        source: source.to_string(),
        addresses: addrs
            .iter()
            .map(|info| format!("{}/{}", info.address, info.prefix_len))
            .collect(),
    })
}

// 切换 网卡 所属区域
#[utoipa::path(
    post,
    path = "/zone",
    tag = "Interfaces",
    operation_id = "change_zone",
    request_body = ChangeZone,
    responses((status = 200, description = "Success"))
)]
async fn change_zone(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    JsonBody(change_zone): JsonBody<ChangeZone>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&change_zone.iface_name).await?;
    // 改区会把该口的 L3 地址拆掉：若这个口正承载当前面板会话，操作员没看过说明就不许改。
    // 判据在拆服务之前算，避免「先拆后拒」停在半拆状态。
    if !change_zone.confirm_lockout {
        let source = canonical_ip(connect_info.0.ip());
        if iface_carries_source(&change_zone.iface_name, source).await {
            return Err(LandscapeApiError::IfaceZoneChangeWouldLockout {
                iface_name: change_zone.iface_name.clone(),
                peer: source.to_string(),
            });
        }
    }
    // 先判能不能改，再拆服务：判据在拆完之后才发现不过，接口就停在半拆状态。
    state
        .managed
        .iface_config_service
        .ensure_zone_change_allowed(&change_zone.iface_name, change_zone.zone.clone())
        .await?;
    let should_cleanup_dhcp_v4 = matches!(change_zone.zone.clone(), IfaceZoneType::Undefined);
    let dhcp_v4_cleanup = if should_cleanup_dhcp_v4 {
        state
            .managed
            .dhcp_v4_server_service
            .get_config_by_name(change_zone.iface_name.clone())
            .await
    } else {
        None
    };

    let mut session = begin_network_change(&config, &state.home_path).await?;
    let mutation: Result<(), LandscapeApiError> = async {
        state.remove_iface_services(&change_zone.iface_name).await;
        if let Some(config) = dhcp_v4_cleanup.as_ref() {
            state
                .managed
                .dhcp_v4_server_service
                .cleanup_lingering_iface_addr_if_present(config)
                .await;
        }
        state.managed.iface_config_service.change_zone(change_zone.clone()).await?;
        if matches!(change_zone.zone, IfaceZoneType::Wan)
            && get_existing_linklocal(&change_zone.iface_name).is_none()
            && let Some(iface) = get_iface_by_name(&change_zone.iface_name).await
            && let Some(ref mac) = iface.mac
        {
            let ll = mac.to_ipv6_link_local();
            if !set_iface_ip_no_limit(&change_zone.iface_name, IpAddr::V6(ll), 64).await {
                error!("Failed to set link-local address {ll} on {}", change_zone.iface_name);
            }
        }
        Ok(())
    }
    .await;
    match mutation {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:change_zone")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error)
        }
    }
}

#[utoipa::path(
    post,
    path = "/{iface_name}/status/{status}",
    tag = "Interfaces",
    operation_id = "change_dev_status",
    params(
        ("iface_name" = String, Path, description = "Interface name"),
        ("status" = bool, Path, description = "Enable in boot")
    ),
    responses((status = 200, description = "Success"))
)]
async fn change_dev_status(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    ApiPath((iface_name, enable_in_boot)): ApiPath<(String, bool)>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&iface_name).await?;
    let source = canonical_ip(connect_info.0.ip());
    let carries_source =
        if !enable_in_boot { iface_carries_source(&iface_name, source).await } else { false };
    if status_change_would_lockout(enable_in_boot, carries_source) {
        return Err(lockout_error(&iface_name, source));
    }
    let mut session = begin_network_change(&config, &state.home_path).await?;
    match state.managed.iface_config_service.change_dev_status(iface_name, enable_in_boot).await {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:change_iface_status")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error.into())
        }
    }
}

#[utoipa::path(
    post,
    path = "/{iface_name}/boot/{status}",
    tag = "Interfaces",
    operation_id = "change_dev_boot_status",
    params(
        ("iface_name" = String, Path, description = "Interface name"),
        ("status" = bool, Path, description = "Enable in boot")
    ),
    responses((status = 200, description = "Success"))
)]
async fn change_dev_boot_status(
    State(state): State<LandscapeApp>,
    ApiPath((iface_name, enable_in_boot)): ApiPath<(String, bool)>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&iface_name).await?;
    state.managed.iface_config_service.change_dev_boot_status(iface_name, enable_in_boot).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/{iface_name}/wifi_mode/{mode}",
    tag = "Interfaces",
    operation_id = "change_wifi_mode",
    params(
        ("iface_name" = String, Path, description = "Interface name"),
        ("mode" = WifiMode, Path, description = "WiFi mode")
    ),
    responses((status = 200, description = "Success"))
)]
async fn change_wifi_mode(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    connect_info: ConnectInfo<SocketAddr>,
    ApiPath((iface_name, mode)): ApiPath<(String, WifiMode)>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&iface_name).await?;
    ensure_session_kept(&iface_name, connect_info.0.ip()).await?;
    let mut session = begin_network_change(&config, &state.home_path).await?;
    match state.managed.iface_config_service.change_wifi_mode(iface_name, mode).await {
        Ok(()) => {
            arm_network_rollback(&state.home_path, &mut session, "network:change_wifi_mode")?;
            LandscapeApiResp::success(())
        }
        Err(error) => {
            cancel_network_change(&state.home_path, &session);
            Err(error.into())
        }
    }
}

#[utoipa::path(
    get,
    path = "/{iface_name}/cpu_balance",
    tag = "Interfaces",
    operation_id = "get_cpu_balance",
    params(("iface_name" = String, Path, description = "Interface name")),
    responses((status = 200, description = "Success", body = CommonApiResp<Option<IfaceCpuSoftBalance>>))
)]
async fn get_cpu_balance(
    State(state): State<LandscapeApp>,
    Path(iface_name): Path<String>,
) -> LandscapeApiResult<Option<IfaceCpuSoftBalance>> {
    let iface = state.managed.iface_config_service.get_iface_config(iface_name).await;
    LandscapeApiResp::success(iface.and_then(|iface| iface.xps_rps))
}

#[utoipa::path(
    post,
    path = "/{iface_name}/cpu_balance",
    tag = "Interfaces",
    operation_id = "set_cpu_balance",
    params(("iface_name" = String, Path, description = "Interface name")),
    request_body = Option<IfaceCpuSoftBalance>,
    responses((status = 200, description = "Success"))
)]
async fn set_cpu_balance(
    State(state): State<LandscapeApp>,
    Path(iface_name): Path<String>,
    JsonBody(balance): JsonBody<Option<IfaceCpuSoftBalance>>,
) -> LandscapeApiResult<()> {
    ensure_iface_wiring_editable(&iface_name).await?;
    state.managed.iface_config_service.change_cpu_balance(iface_name, balance).await?;
    LandscapeApiResp::success(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_change_guard_only_blocks_disabling_a_carrier() {
        assert!(status_change_would_lockout(false, true));
        assert!(!status_change_would_lockout(false, false));
        assert!(!status_change_would_lockout(true, true));
        assert!(!status_change_would_lockout(true, false));
    }

    #[test]
    fn lockout_error_is_conflict_with_source() {
        let source: IpAddr = "10.0.0.23".parse().unwrap();
        let error = lockout_error("ens18", source);
        assert_eq!(error.error_id(), "iface.change_would_lockout");
        assert_eq!(error.http_status(), axum::http::StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn loopback_source_is_refused_on_loopback_iface() {
        let source: IpAddr = "127.0.0.1".parse().unwrap();
        let error = ensure_session_kept("lo", source).await.unwrap_err();
        assert_eq!(error.error_id(), "iface.change_would_lockout");
    }

    #[tokio::test]
    async fn missing_iface_does_not_match_source() {
        let source: IpAddr = "127.0.0.1".parse().unwrap();
        ensure_session_kept("ostium-no-such-iface", source).await.unwrap();
    }
}
