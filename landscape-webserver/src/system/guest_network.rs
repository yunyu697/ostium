//! 访客 / IoT 网络：把 VLAN、DHCP 与访客隔离规则收成一个事务。
//!
//! 这里不复制接口或 DHCP 的配置逻辑：VLAN 仍走 `IfaceManagerService`，DHCP
//! 仍走 `DHCPv4ServerManagerService`，本模块只负责三件事：
//! 1. 校验访客网段与现有 DHCP 地址池不重叠；
//! 2. 任一步失败时按相反顺序回滚，不留下半个网络；
//! 3. 用独立的 `nft` 表阻断访客 VLAN 与 LAN 桥之间的转发。
//!
//! 配置落在 `LAND_HOME_PATH/guest_networks.json`，只存展示名、接口名、父接口、
//! VLAN ID 与 DHCP 参数。DHCP 的权威配置仍在 DHCP store，删除时一并清掉。

use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use landscape_common::config_service::iface::IfaceZoneType;
use landscape_common::dev::iface::VlanCreate;
use landscape_common::lan_service::lan_dhcpv4::config::{DHCPv4ServerConfig, DHCPv4ServiceConfig};
use landscape_common::service::controller::ConfigStoreServiceController;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "guest_networks.json";
const NFT_FILE: &str = "guest_networks.nft";
const LAN_BRIDGE: &str = "br-lan";
const MAX_NAME: usize = 32;
const MAX_IFACE_NAME: usize = 15;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct GuestNetworkConfig {
    pub networks: Vec<GuestNetwork>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct GuestNetwork {
    pub id: String,
    pub name: String,
    /// 实际 VLAN 子接口名，例如 `guest100`。
    pub iface_name: String,
    pub parent: String,
    pub vlan_id: u16,
    pub server_ip: String,
    pub prefix_len: u8,
    pub range_start: String,
    pub range_end: String,
    pub lease_time: u32,
    pub created_at: u64,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct GuestNetworkInput {
    pub name: String,
    pub parent: String,
    pub vlan_id: u16,
    /// 访客网段网关，例如 `192.168.60.1`。
    pub server_ip: String,
    /// 掩码位数，1..=30。
    pub prefix_len: u8,
    /// 地址池起点；留空时从网关后一个地址开始。
    pub range_start: Option<String>,
    /// 地址池终点；留空时取网段广播地址前一个地址。
    pub range_end: Option<String>,
    /// 租期秒数；留空使用 DHCP 默认值。
    pub lease_time: Option<u32>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct GuestNetworkSnapshot {
    pub networks: Vec<GuestNetwork>,
    /// 当前主机是否有 `nft`，没有时创建会被拒绝，避免“看起来隔离了”。
    pub firewall_available: bool,
    pub lan_bridge: String,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn nft_path() -> PathBuf {
    LAND_HOME_PATH.join(NFT_FILE)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_config() -> GuestNetworkConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_config(config: &GuestNetworkConfig) -> Result<(), String> {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn valid_iface_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IFACE_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(format!("名称不能为空，且不能超过 {MAX_NAME} 个字符"));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("名称不能包含控制字符".into());
    }
    Ok(name.to_string())
}

fn parse_ipv4(input: &str, field: &str) -> Result<Ipv4Addr, String> {
    input.trim().parse::<Ipv4Addr>().map_err(|_| format!("{field} 不是合法的 IPv4 地址"))
}

fn network_bounds(server_ip: Ipv4Addr, prefix_len: u8) -> Result<(Ipv4Addr, Ipv4Addr), String> {
    if prefix_len == 0 || prefix_len > 30 {
        return Err("掩码位数必须在 1 到 30 之间".into());
    }
    let mask = 0xFFFF_FFFFu32 << (32 - prefix_len);
    let server = u32::from(server_ip);
    let network = server & mask;
    let broadcast = network | !mask;
    let first = Ipv4Addr::from(network);
    let last = Ipv4Addr::from(broadcast);
    if server == network || server == broadcast {
        return Err(format!("网关 {server_ip} 必须是 /{prefix_len} 网段内的可用主机地址"));
    }
    Ok((first, last))
}

fn default_range(server_ip: Ipv4Addr, prefix_len: u8) -> Result<(Ipv4Addr, Ipv4Addr), String> {
    let (_network, broadcast) = network_bounds(server_ip, prefix_len)?;
    // 从网关后一个地址开始，保证 DHCP 永远不会把网关本身租出去。
    let start = Ipv4Addr::from(u32::from(server_ip) + 1);
    let end = Ipv4Addr::from(u32::from(broadcast) - 1);
    if u32::from(start) > u32::from(end) {
        return Err("网关后没有可用地址，请换一个更靠前的网关地址".into());
    }
    Ok((start, end))
}

fn validate_input(input: &GuestNetworkInput) -> Result<GuestNetwork, String> {
    let name = validate_name(&input.name)?;
    if !(1..=4094).contains(&input.vlan_id) {
        return Err("VLAN ID 必须在 1 到 4094 之间".into());
    }
    if !valid_iface_name(input.parent.trim()) {
        return Err("父接口名不合法（1–15 个字符，仅字母、数字、_ -）".into());
    }
    let parent = input.parent.trim().to_string();
    if parent == LAN_BRIDGE {
        return Err("父接口必须是物理网口，不能直接用 LAN 桥".into());
    }
    let server_ip = parse_ipv4(&input.server_ip, "网关地址")?;
    let (range_start, range_end) = match (&input.range_start, &input.range_end) {
        (None, None) => default_range(server_ip, input.prefix_len)?,
        (Some(start), Some(end)) => {
            let start = parse_ipv4(start, "地址池起点")?;
            let end = parse_ipv4(end, "地址池终点")?;
            if u32::from(start) > u32::from(end) {
                return Err("地址池起点不能大于终点".into());
            }
            (start, end)
        }
        _ => return Err("地址池起点和终点必须同时填写或同时留空".into()),
    };
    let (network, broadcast) = network_bounds(server_ip, input.prefix_len)?;
    let mask = 0xFFFF_FFFFu32 << (32 - input.prefix_len);
    for (label, ip) in [("地址池起点", range_start), ("地址池终点", range_end)] {
        let value = u32::from(ip);
        if value & mask != u32::from(network) || ip == network || ip == broadcast {
            return Err(format!("{label} {ip} 不在 /{} 网段内或不是可用地址", input.prefix_len));
        }
    }
    if range_start == server_ip || range_end == server_ip {
        return Err("地址池不能包含网关地址".into());
    }
    if u32::from(range_start) <= u32::from(server_ip)
        && u32::from(server_ip) <= u32::from(range_end)
    {
        return Err("地址池不能跨过网关地址，请把地址池放在网关之后或之前".into());
    }
    let lease_time = input.lease_time.unwrap_or(7200);
    if lease_time == 0 {
        return Err("租期必须大于 0".into());
    }
    let iface_name = format!("guest{}", input.vlan_id);
    if !valid_iface_name(&iface_name) {
        return Err("生成的接口名不合法".into());
    }
    Ok(GuestNetwork {
        id: String::new(),
        name,
        iface_name,
        parent,
        vlan_id: input.vlan_id,
        server_ip: server_ip.to_string(),
        prefix_len: input.prefix_len,
        range_start: range_start.to_string(),
        range_end: range_end.to_string(),
        lease_time,
        created_at: 0,
    })
}

fn new_id(config: &GuestNetworkConfig) -> String {
    let base = now_secs();
    for offset in 0..1000 {
        let candidate = format!("guest-{}", base + offset);
        if !config.networks.iter().any(|n| n.id == candidate) {
            return candidate;
        }
    }
    format!("guest-{base}-x")
}

fn dhcp_config(network: &GuestNetwork) -> Result<DHCPv4ServiceConfig, String> {
    Ok(DHCPv4ServiceConfig {
        iface_name: network.iface_name.clone(),
        enable: true,
        config: DHCPv4ServerConfig {
            ip_range_start: parse_ipv4(&network.range_start, "地址池起点")?,
            ip_range_end: Some(parse_ipv4(&network.range_end, "地址池终点")?),
            server_ip_addr: parse_ipv4(&network.server_ip, "网关地址")?,
            network_mask: network.prefix_len,
            address_lease_time: Some(network.lease_time),
            custom_options: vec![],
        },
        update_at: 0.0,
    })
}

fn nft_rules(config: &GuestNetworkConfig) -> String {
    let mut body = String::from(
        "table inet ostium_guest {\n  chain forward {\n    type filter hook forward priority -10; policy accept;\n",
    );
    for network in &config.networks {
        // 两个方向都断：访客不能横向摸到 LAN 设备，LAN 侧也不能直接进访客网。
        body.push_str(&format!(
            "    iifname \"{}\" oifname \"{}\" drop\n",
            network.iface_name, LAN_BRIDGE
        ));
        body.push_str(&format!(
            "    iifname \"{}\" oifname \"{}\" drop\n",
            LAN_BRIDGE, network.iface_name
        ));
        // 同一父接口上的多个访客 VLAN 之间也不互通，避免访客彼此扫到。
        for other in &config.networks {
            if other.iface_name != network.iface_name {
                body.push_str(&format!(
                    "    iifname \"{}\" oifname \"{}\" drop\n",
                    network.iface_name, other.iface_name
                ));
            }
        }
    }
    body.push_str("  }\n}\n");
    body
}

fn nft_tool() -> &'static str {
    "nft"
}

fn clear_nft_file(path: &std::path::Path) {
    let _ = fs::remove_file(path);
}

async fn apply_nft(config: &GuestNetworkConfig) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("访客隔离只在 Linux 主机上可用".into());
    }
    // 先删旧表；不存在时返回非 0 是正常的。
    let _ = run_timeout(nft_tool(), &["delete", "table", "inet", "ostium_guest"], 5).await;
    let path = nft_path();
    if config.networks.is_empty() {
        // 没有访客网络时不留下旧规则文件，验收口径是「规则与地址池一起清干净」。
        clear_nft_file(&path);
        return Ok(());
    }
    let body = nft_rules(config);
    fs::write(&path, body).map_err(|e| format!("写 nft 规则失败：{e}"))?;
    let path_text = path.to_string_lossy().to_string();
    let (code, _out, err) = run_timeout(nft_tool(), &["-f", &path_text], 5)
        .await
        .map_err(|e| format!("执行 nft 失败：{e}"))?;
    if code != 0 {
        return Err(format!("应用访客隔离规则失败：{}", err.trim()));
    }
    Ok(())
}

/// 启动时调用：按落盘配置重建 nft 表。VLAN 与 DHCP 由各自服务启动，
/// 这里只恢复“隔离”这一层，避免重启后规则消失。
pub async fn apply_persisted_isolation() -> Result<(), String> {
    let config = load_config();
    apply_nft(&config).await
}

async fn rollback_create(
    app: &LandscapeApp,
    iface_name: &str,
    config: &mut GuestNetworkConfig,
    id: &str,
) {
    config.networks.retain(|n| n.id != id);
    let _ = write_config(config);
    let _ = apply_nft(config).await;
    let _ =
        app.managed.dhcp_v4_server_service.delete_and_stop_service(iface_name.to_string()).await;
    let _ = app.managed.iface_config_service.delete_vlan(iface_name.to_string()).await;
}

#[utoipa::path(
    get,
    path = "/guest-networks",
    tag = "System Config",
    operation_id = "get_guest_networks",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuestNetworkSnapshot>)))
)]
pub async fn get_guest_networks() -> LandscapeApiResult<GuestNetworkSnapshot> {
    let config = load_config();
    let firewall_available = cfg!(target_os = "linux")
        && run_timeout(nft_tool(), &["--version"], 3)
            .await
            .map(|(code, _, _)| code == 0)
            .unwrap_or(false);
    LandscapeApiResp::success(GuestNetworkSnapshot {
        networks: config.networks,
        firewall_available,
        lan_bridge: LAN_BRIDGE.to_string(),
    })
}

#[utoipa::path(
    post,
    path = "/guest-networks",
    tag = "System Config",
    operation_id = "create_guest_network",
    request_body = GuestNetworkInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuestNetwork>)))
)]
pub async fn create_guest_network(
    State(app): State<LandscapeApp>,
    Json(input): Json<GuestNetworkInput>,
) -> LandscapeApiResult<GuestNetwork> {
    let mut network = validate_input(&input).map_err(LandscapeApiError::Guest)?;
    if !cfg!(target_os = "linux") {
        return Err(LandscapeApiError::Guest("访客网络只在 Linux 主机上可用".into()));
    }
    if run_timeout(nft_tool(), &["--version"], 3)
        .await
        .map(|(code, _, _)| code != 0)
        .unwrap_or(true)
    {
        return Err(LandscapeApiError::Guest("主机没有可用的 nft，无法保证访客隔离".into()));
    }

    let _guard = LOCK.lock().await;
    let mut config = load_config();
    if config.networks.iter().any(|n| n.iface_name == network.iface_name) {
        return Err(LandscapeApiError::GuestConflict(format!(
            "VLAN {} 已经有一个访客网络",
            network.vlan_id
        )));
    }
    if config.networks.iter().any(|n| n.name == network.name) {
        return Err(LandscapeApiError::GuestConflict("访客网络名称已存在".into()));
    }
    if landscape::get_iface_by_name(&network.parent).await.is_none() {
        return Err(LandscapeApiError::Guest(format!("父接口 {} 不存在", network.parent)));
    }
    let dhcp = dhcp_config(&network).map_err(LandscapeApiError::Guest)?;
    dhcp.config
        .validate()
        .map_err(|e| LandscapeApiError::Guest(format!("DHCP 配置校验失败：{e}")))?;
    app.managed
        .dhcp_v4_server_service
        .check_ip_range_conflict(&dhcp)
        .await
        .map_err(LandscapeApiError::Dhcp)?;

    network.id = new_id(&config);
    network.created_at = now_secs();

    // 1) 先建 VLAN。接口层会自己持久化，失败直接返回。
    let vlan = VlanCreate {
        name: network.iface_name.clone(),
        parent: network.parent.clone(),
        vlan_id: network.vlan_id,
        zone_type: IfaceZoneType::Lan,
        enable_in_boot: true,
    };
    app.managed.iface_config_service.create_vlan(vlan).await?;
    // VLAN 刚创建时内核默认是 DOWN；DHCP 会绑定地址但不负责把接口拉起来，
    // 不拉起会出现「socket 已监听、ARP 全失败」的假运行态。拉起失败必须回滚 VLAN，
    // 不能吞掉返回值继续建 DHCP。
    if landscape::change_dev_status(&network.iface_name, true).await.is_none() {
        let _ = app.managed.iface_config_service.delete_vlan(network.iface_name.clone()).await;
        return Err(LandscapeApiError::Guest(format!("拉起 {} 失败", network.iface_name)));
    }

    // 2) 再建 DHCP；失败则删掉刚建的 VLAN。
    if let Err(error) = app.managed.dhcp_v4_server_service.handle_service_config(dhcp).await {
        let _ = app.managed.iface_config_service.delete_vlan(network.iface_name.clone()).await;
        return Err(LandscapeApiError::Database(error));
    }

    // 3) 落盘访客清单后应用隔离；这一步失败必须把前两步一起撤掉。
    config.networks.push(network.clone());
    if let Err(error) = write_config(&config) {
        let _ = app
            .managed
            .dhcp_v4_server_service
            .delete_and_stop_service(network.iface_name.clone())
            .await;
        let _ = app.managed.iface_config_service.delete_vlan(network.iface_name.clone()).await;
        return Err(LandscapeApiError::Guest(error));
    }
    if let Err(error) = apply_nft(&config).await {
        rollback_create(&app, &network.iface_name, &mut config, &network.id).await;
        return Err(LandscapeApiError::Guest(error));
    }

    LandscapeApiResp::success(network)
}

#[utoipa::path(
    delete,
    path = "/guest-networks/{id}",
    tag = "System Config",
    operation_id = "delete_guest_network",
    params(("id" = String, Path, description = "访客网络 ID")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Vec<GuestNetwork>>)))
)]
pub async fn delete_guest_network(
    State(app): State<LandscapeApp>,
    Path(id): Path<String>,
) -> LandscapeApiResult<Vec<GuestNetwork>> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let Some(network) = config.networks.iter().find(|n| n.id == id).cloned() else {
        return Err(LandscapeApiError::GuestNotFound("访客网络不存在".into()));
    };

    // 先停 DHCP 再删 VLAN：反过来会让 DHCP 服务指向一个已经消失的接口。
    let _ = app
        .managed
        .dhcp_v4_server_service
        .delete_and_stop_service(network.iface_name.clone())
        .await;
    // 删除必须幂等：VLAN link 可能因父接口移除、重启或人工删除而消失，
    // delete_vlan 内部会跳过不存在的 link，但仍清掉配置条目。
    app.managed.iface_config_service.delete_vlan(network.iface_name.clone()).await?;
    config.networks.retain(|n| n.id != id);
    write_config(&config).map_err(LandscapeApiError::Guest)?;
    apply_nft(&config).await.map_err(LandscapeApiError::Guest)?;
    LandscapeApiResp::success(config.networks)
}

pub fn get_guest_networks_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_guest_networks))
        .routes(routes!(create_guest_network))
        .routes(routes!(delete_guest_network))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GuestNetworkInput {
        GuestNetworkInput {
            name: "访客".into(),
            parent: "ens19".into(),
            vlan_id: 100,
            server_ip: "192.168.60.1".into(),
            prefix_len: 24,
            range_start: None,
            range_end: None,
            lease_time: None,
        }
    }

    #[test]
    fn default_range_skips_gateway_and_broadcast() {
        let network = validate_input(&input()).unwrap();
        assert_eq!(network.iface_name, "guest100");
        assert_eq!(network.range_start, "192.168.60.2");
        assert_eq!(network.range_end, "192.168.60.254");
    }

    #[test]
    fn default_range_starts_after_gateway() {
        let mut middle = input();
        middle.server_ip = "192.168.60.10".into();
        let network = validate_input(&middle).unwrap();
        assert_eq!(network.range_start, "192.168.60.11");
        assert_eq!(network.range_end, "192.168.60.254");
    }

    #[test]
    fn rejects_gateway_inside_explicit_range() {
        let mut bad = input();
        bad.range_start = Some("192.168.60.1".into());
        bad.range_end = Some("192.168.60.20".into());
        assert!(validate_input(&bad).is_err());
    }

    #[test]
    fn rejects_vlan_out_of_range() {
        let mut bad = input();
        bad.vlan_id = 0;
        assert!(validate_input(&bad).is_err());
    }

    #[test]
    fn rejects_half_range() {
        let mut bad = input();
        bad.range_start = Some("192.168.60.10".into());
        bad.range_end = None;
        assert!(validate_input(&bad).is_err());
    }

    #[test]
    fn nft_rules_block_both_directions() {
        let network = validate_input(&input()).unwrap();
        let config = GuestNetworkConfig { networks: vec![network] };
        let rules = nft_rules(&config);
        assert!(rules.contains("iifname \"guest100\" oifname \"br-lan\" drop"));
        assert!(rules.contains("iifname \"br-lan\" oifname \"guest100\" drop"));
    }

    fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
        let from = src.find(start).expect("start marker");
        let rest = &src[from..];
        let to = rest.find(end).expect("end marker");
        &rest[..to]
    }

    fn assert_before(body: &str, first: &str, second: &str) {
        let a = body.find(first).unwrap_or_else(|| panic!("missing: {first}"));
        let b = body.find(second).unwrap_or_else(|| panic!("missing: {second}"));
        assert!(a < b, "{first} must appear before {second}");
    }

    /// AGENTS §11 R-df024875：创建 VLAN 事务顺序，拉起接口失败必须回滚 VLAN 并返回错误。
    #[test]
    fn create_vlan_transaction_orders_steps_and_propagates_link_up_failure() {
        let src = include_str!("guest_network.rs");
        let body = between(
            src,
            "pub async fn create_guest_network(",
            "pub async fn delete_guest_network(",
        );
        assert!(!body.contains("let _ = landscape::change_dev_status"));
        let link_up =
            "if landscape::change_dev_status(&network.iface_name, true).await.is_none() {";
        assert_before(body, "create_vlan(vlan)", link_up);
        assert_before(body, link_up, "handle_service_config(dhcp)");
        assert_before(body, "handle_service_config(dhcp)", "config.networks.push(network.clone())");
        assert_before(body, "config.networks.push(network.clone())", "write_config(&config)");
        assert_before(body, "write_config(&config)", "apply_nft(&config)");
        let link_err = between(body, link_up, "// 2) 再建 DHCP");
        assert!(
            link_err.contains("delete_vlan(network.iface_name.clone())")
                && link_err.contains("return Err("),
            "拉起失败分支必须先删 VLAN 再返回错误"
        );
    }

    /// AGENTS §11 R-ded0fb28：删除顺序固定，清单为空时必须删除旧 nft 规则文件。
    #[test]
    fn delete_vlan_transaction_orders_steps_and_clears_empty_nft_file() {
        let src = include_str!("guest_network.rs");
        let body =
            between(src, "pub async fn delete_guest_network(", "pub fn get_guest_networks_paths(");
        assert_before(body, "delete_and_stop_service", "delete_vlan");
        assert_before(body, "delete_vlan", "config.networks.retain");
        assert_before(body, "config.networks.retain", "write_config(&config)");
        assert_before(body, "write_config(&config)", "apply_nft(&config)");

        let apply_body =
            between(src, "async fn apply_nft(", "pub async fn apply_persisted_isolation");
        let empty_branch = between(apply_body, "if config.networks.is_empty()", "return Ok(())");
        assert!(empty_branch.contains("clear_nft_file(&path)"));

        let path = std::env::temp_dir().join(format!("ostium-guest-nft-{}.nft", now_secs()));
        fs::write(&path, "table inet ostium_guest {}\n").unwrap();
        clear_nft_file(&path);
        assert!(!path.exists(), "空清单必须删掉旧规则文件");
    }

    /// AGENTS §11 硬句 R-218cafac（路由挂载）：三条访客网络路由挂进 OpenAPI，前端 /network/guest-networks 可达。
    #[test]
    fn guest_network_routes_are_mounted_in_openapi() {
        let src = include_str!("guest_network.rs");
        let routes = between(src, "pub fn get_guest_networks_paths()", "#[cfg(test)]");
        for route in ["get_guest_networks", "create_guest_network", "delete_guest_network"] {
            assert!(routes.contains(&format!("routes!({route})")), "缺路由 {route}");
        }
        let openapi = include_str!("../openapi.rs");
        assert!(openapi.contains("crate::system::guest_network::get_guest_networks_paths()"));
    }
}
