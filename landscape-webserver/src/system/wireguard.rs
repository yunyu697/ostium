//! WireGuard：Ostium 作为 hub，管理一块 `wg0` 服务端接口与客户端对端。
//!
//! 只做服务端：配置 `Address` 是路由器隧道地址，`ListenPort` 是 UDP 监听端口；
//! 每个对端拿 `/32` 隧道地址，服务端配置里只写对方的 `PublicKey` 与 `AllowedIPs`。
//! 客户端 `.conf` 在新增对端时生成并只导出一次：私钥先保存在本机 `wireguard.json`（0600），
//! 首次导出后立即清空并写回；面板不把服务端私钥或对端私钥直接放在列表响应里。
//!
//! 安全边界：
//! - 接口地址不允许与现有网卡网段重叠；
//! - 只做服务端接口，不接管默认路由，不会把面板自身锁在隧道里；
//! - 修改配置或增删对端时若接口已启动，先 `wg-quick down`、写文件、再 `up`，
//!   `up` 失败就恢复旧配置并重新启动旧接口；不做“写坏不回头”。

use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::Path;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const CONFIG_FILE: &str = "wireguard.json";
const IFACE_NAME: &str = "wg0";
const SYSTEM_CONF: &str = "/etc/wireguard/wg0.conf";
const DEFAULT_PORT: u16 = 51820;
const MIN_PORT: u16 = 1024;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WireGuardConfig {
    pub address: String,
    pub listen_port: u16,
    pub endpoint: String,
    pub access_lan: bool,
    pub lan_iface: String,
    pub wan_iface: String,
    pub private_key: String,
    pub peers: Vec<WireGuardPeer>,
    pub updated_at: u64,
}

fn default_enabled() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireGuardPeer {
    pub id: String,
    pub name: String,
    pub public_key: String,
    pub private_key: String,
    pub tunnel_ip: String,
    pub created_at: u64,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WireGuardConfigView {
    pub address: String,
    pub listen_port: u16,
    pub endpoint: String,
    pub access_lan: bool,
    pub lan_iface: String,
    pub wan_iface: String,
    pub updated_at: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WireGuardPeerView {
    pub id: String,
    pub name: String,
    pub public_key: String,
    pub tunnel_ip: String,
    pub handshake_secs: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub online: bool,
    pub exportable: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WireGuardIface {
    pub name: String,
    pub ipv4: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WireGuardStatus {
    pub supported: bool,
    pub installed: bool,
    pub up: bool,
    pub public_key: String,
    pub server_address: String,
    pub listen_port: u16,
    pub iface_rx_bytes: u64,
    pub iface_tx_bytes: u64,
    pub config: WireGuardConfigView,
    pub peers: Vec<WireGuardPeerView>,
    pub ifaces: Vec<WireGuardIface>,
    pub last_error: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct WireGuardConfigInput {
    pub address: String,
    pub listen_port: u16,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub access_lan: bool,
    #[serde(default)]
    pub lan_iface: String,
    #[serde(default)]
    pub wan_iface: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct WireGuardPeerInput {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct WireGuardPeerEnabledInput {
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct WireGuardConfigImportInput {
    pub content: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WireGuardClientConfig {
    pub filename: String,
    pub content: String,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn system_conf_path() -> PathBuf {
    PathBuf::from(SYSTEM_CONF)
}

fn parse_cidr(raw: &str) -> Option<(Ipv4Addr, u8)> {
    let (ip_raw, prefix_raw) = raw.trim().split_once('/')?;
    let ip: Ipv4Addr = ip_raw.parse().ok()?;
    let prefix: u8 = prefix_raw.parse().ok()?;
    if !(8..=30).contains(&prefix) {
        return None;
    }
    Some((ip, prefix))
}

fn network_of(ip: Ipv4Addr, prefix: u8) -> u32 {
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    u32::from(ip) & mask
}

fn prefix_mask(prefix: u8) -> u32 {
    if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) }
}

fn valid_cidr(raw: &str) -> Result<(Ipv4Addr, u8), String> {
    let (ip, prefix) = parse_cidr(raw)
        .ok_or_else(|| "地址必须是 IPv4 CIDR，前缀 8–30，例如 10.66.0.1/24".to_string())?;
    let network = network_of(ip, prefix);
    let broadcast = network | !prefix_mask(prefix);
    if u32::from(ip) == network || u32::from(ip) == broadcast {
        return Err("地址不能是网段地址或广播地址，请填一个可用的主机地址".into());
    }
    Ok((ip, prefix))
}

fn normalize_endpoint(raw: &str) -> String {
    raw.trim().trim_end_matches(':').to_string()
}

fn valid_iface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn read_config_json() -> Option<WireGuardConfig> {
    fs::read_to_string(config_path()).ok().and_then(|raw| serde_json::from_str(&raw).ok())
}

fn parse_system_conf(raw: &str) -> WireGuardConfig {
    let mut config = WireGuardConfig { listen_port: DEFAULT_PORT, ..Default::default() };
    let mut section = "";
    let mut current: Option<WireGuardPeer> = None;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            if section == "[Peer]"
                && let Some(peer) = current.as_mut()
                && peer.name.is_empty()
            {
                peer.name = comment.trim().to_string();
            }
            continue;
        }
        if line.starts_with('[') {
            if let Some(peer) = current.take() {
                config.peers.push(peer);
            }
            section = line;
            if section == "[Peer]" {
                current = Some(WireGuardPeer {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: String::new(),
                    public_key: String::new(),
                    private_key: String::new(),
                    tunnel_ip: String::new(),
                    created_at: now_secs(),
                    enabled: true,
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match section {
            "[Interface]" => match key {
                "Address" => {
                    config.address = value.split(',').next().unwrap_or(value).trim().to_string()
                }
                "ListenPort" => {
                    if let Ok(port) = value.parse() {
                        config.listen_port = port;
                    }
                }
                "PrivateKey" => config.private_key = value.to_string(),
                "PostUp" if value.contains("MASQUERADE") => config.access_lan = true,
                _ => {}
            },
            "[Peer]" => {
                if let Some(peer) = current.as_mut() {
                    match key {
                        "PublicKey" => peer.public_key = value.to_string(),
                        "AllowedIPs" => {
                            peer.tunnel_ip = value
                                .split(',')
                                .next()
                                .unwrap_or(value)
                                .trim()
                                .split('/')
                                .next()
                                .unwrap_or("")
                                .to_string()
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(peer) = current.take() {
        config.peers.push(peer);
    }
    for (idx, peer) in config.peers.iter_mut().enumerate() {
        if peer.name.is_empty() {
            peer.name = format!("peer-{}", idx + 1);
        }
    }
    config.updated_at = now_secs();
    config
}

fn load_config() -> WireGuardConfig {
    if let Some(config) = read_config_json() {
        return config;
    }
    fs::read_to_string(system_conf_path())
        .ok()
        .map(|raw| parse_system_conf(&raw))
        .unwrap_or_default()
}

fn write_json(config: &WireGuardConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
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

fn render_conf(config: &WireGuardConfig) -> Result<String, String> {
    if config.private_key.trim().is_empty() {
        return Err("服务端私钥为空，请先安装 WireGuard 并重新生成".into());
    }
    let (_, prefix) = valid_cidr(&config.address)?;
    let subnet = network_of(
        config.address.split('/').next().unwrap_or("").parse().unwrap_or(Ipv4Addr::UNSPECIFIED),
        prefix,
    );
    let subnet_cidr = format!("{}/{}", Ipv4Addr::from(subnet), prefix);
    let mut out = String::new();
    out.push_str("[Interface]\n");
    out.push_str(&format!("Address = {}\n", config.address));
    out.push_str(&format!("ListenPort = {}\n", config.listen_port));
    out.push_str(&format!("PrivateKey = {}\n", config.private_key));
    if config.access_lan {
        let lan = if valid_iface(&config.lan_iface) { config.lan_iface.as_str() } else { "br-lan" };
        out.push_str("PostUp = sysctl -w net.ipv4.ip_forward=1; iptables -C FORWARD -i %i -j ACCEPT 2>/dev/null || iptables -A FORWARD -i %i -j ACCEPT; iptables -C FORWARD -o %i -j ACCEPT 2>/dev/null || iptables -A FORWARD -o %i -j ACCEPT\n");
        out.push_str(&format!(
            "PostUp = iptables -t nat -C POSTROUTING -s {subnet_cidr} -o {lan} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {subnet_cidr} -o {lan} -j MASQUERADE\n"
        ));
        out.push_str("PostDown = iptables -D FORWARD -i %i -j ACCEPT 2>/dev/null || true; iptables -D FORWARD -o %i -j ACCEPT 2>/dev/null || true\n");
        out.push_str(&format!(
            "PostDown = iptables -t nat -D POSTROUTING -s {subnet_cidr} -o {lan} -j MASQUERADE 2>/dev/null || true\n"
        ));
    }
    out.push('\n');
    for peer in &config.peers {
        if !peer.enabled || peer.public_key.is_empty() || peer.tunnel_ip.is_empty() {
            continue;
        }
        out.push_str("[Peer]\n");
        out.push_str(&format!("# {}\n", peer.name));
        out.push_str(&format!("PublicKey = {}\n", peer.public_key));
        out.push_str(&format!("AllowedIPs = {}/32\n\n", peer.tunnel_ip));
    }
    Ok(out)
}

fn write_system_conf(config: &WireGuardConfig) -> Result<(), String> {
    let body = render_conf(config)?;
    if let Some(parent) = system_conf_path().parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建 /etc/wireguard 失败：{e}"))?;
    }
    let path = system_conf_path();
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, body).map_err(|e| format!("写 WireGuard 配置失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("替换 WireGuard 配置失败：{e}"))?;
    Ok(())
}

async fn run_stdin(
    program: &str,
    args: &[&str],
    input: &str,
    secs: u64,
) -> Result<(i32, String, String), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} 无法执行：{e}"))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(input.as_bytes()).await.map_err(|e| format!("写入 {program} 失败：{e}"))?;
    }
    drop(child.stdin.take());
    let output =
        tokio::time::timeout(std::time::Duration::from_secs(secs), child.wait_with_output())
            .await
            .map_err(|_| format!("{program} 执行超时（{secs}s）"))?
            .map_err(|e| format!("{program} 无法等待：{e}"))?;
    Ok((
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

async fn command_exists(name: &str) -> bool {
    let cmd = format!("command -v {name} >/dev/null 2>&1");
    run_timeout("sh", &["-c", cmd.as_str()], 5).await.map(|(code, _, _)| code == 0).unwrap_or(false)
}

async fn wg_public_key(private_key: &str) -> Result<String, String> {
    if private_key.trim().is_empty() {
        return Ok(String::new());
    }
    let (code, out, err) = run_stdin("wg", &["pubkey"], private_key, 10).await?;
    if code != 0 {
        return Err(format!("从私钥推导公钥失败：{}", err.trim()));
    }
    let key = out.trim().to_string();
    if key.is_empty() {
        return Err("从私钥推导公钥为空".into());
    }
    Ok(key)
}

async fn generate_keypair() -> Result<(String, String), String> {
    let (code, out, err) = run_timeout("wg", &["genkey"], 10).await?;
    if code != 0 {
        return Err(format!("生成 WireGuard 私钥失败：{}", err.trim()));
    }
    let private = out.trim().to_string();
    if private.is_empty() {
        return Err("生成的 WireGuard 私钥为空".into());
    }
    let public = wg_public_key(&private).await?;
    Ok((private, public))
}

async fn wg_up() -> Result<(), String> {
    let (code, out, err) = run_timeout("wg-quick", &["up", IFACE_NAME], 60).await?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("启动 wg0 失败：{detail}"));
    }
    Ok(())
}

async fn wg_down() -> Result<(), String> {
    let (code, out, err) = run_timeout("wg-quick", &["down", IFACE_NAME], 60).await?;
    if code != 0 && !err.contains("not a WireGuard interface") {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("停止 wg0 失败：{detail}"));
    }
    Ok(())
}

async fn interface_up() -> bool {
    run_timeout("wg", &["show", IFACE_NAME], 10)
        .await
        .map(|(code, _, _)| code == 0)
        .unwrap_or(false)
}

async fn list_ifaces() -> Vec<WireGuardIface> {
    let Ok((code, out, _)) = run_timeout("ip", &["-4", "-o", "addr", "show"], 10).await else {
        return Vec::new();
    };
    if code != 0 {
        return Vec::new();
    }
    out.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let _index = parts.next()?;
            let name = parts.next()?.trim_end_matches(':').to_string();
            let _family = parts.next()?;
            let addr = parts.next()?;
            Some(WireGuardIface { name, ipv4: addr.to_string() })
        })
        .collect()
}

fn iface_counter(name: &str) -> u64 {
    fs::read_to_string(format!("/sys/class/net/{IFACE_NAME}/statistics/{name}"))
        .ok()
        .and_then(|raw| raw.trim().parse().ok())
        .unwrap_or(0)
}

async fn status_snapshot() -> WireGuardStatus {
    let config = load_config();
    let installed = command_exists("wg").await && command_exists("wg-quick").await;
    let up = installed && interface_up().await;
    let iface_rx_bytes = if up { iface_counter("rx_bytes") } else { 0 };
    let iface_tx_bytes = if up { iface_counter("tx_bytes") } else { 0 };
    let public_key = if installed {
        wg_public_key(&config.private_key).await.unwrap_or_default()
    } else {
        String::new()
    };
    let mut peers = Vec::new();
    if up
        && let Ok((code, out, _)) = run_timeout("wg", &["show", IFACE_NAME, "dump"], 10).await
        && code == 0
    {
        let mut lines = out.lines();
        let _ = lines.next();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.is_empty() {
                continue;
            }
            let pubkey = fields[0];
            let Some(model) = config.peers.iter().find(|p| p.public_key == pubkey) else {
                continue;
            };
            let handshake: u64 = fields.get(4).and_then(|v| v.parse().ok()).unwrap_or(0);
            let rx: u64 = fields.get(5).and_then(|v| v.parse().ok()).unwrap_or(0);
            let tx: u64 = fields.get(6).and_then(|v| v.parse().ok()).unwrap_or(0);
            let now = now_secs();
            peers.push(WireGuardPeerView {
                id: model.id.clone(),
                name: model.name.clone(),
                public_key: model.public_key.clone(),
                tunnel_ip: model.tunnel_ip.clone(),
                handshake_secs: handshake,
                rx_bytes: rx,
                tx_bytes: tx,
                online: model.enabled && handshake > 0 && now.saturating_sub(handshake) <= 180,
                exportable: !model.private_key.is_empty(),
                enabled: model.enabled,
            });
        }
    }
    if peers.len() != config.peers.len() {
        for model in &config.peers {
            if !peers.iter().any(|p| p.id == model.id) {
                peers.push(WireGuardPeerView {
                    id: model.id.clone(),
                    name: model.name.clone(),
                    public_key: model.public_key.clone(),
                    tunnel_ip: model.tunnel_ip.clone(),
                    handshake_secs: 0,
                    rx_bytes: 0,
                    tx_bytes: 0,
                    online: false,
                    exportable: !model.private_key.is_empty(),
                    enabled: model.enabled,
                });
            }
        }
    }
    WireGuardStatus {
        supported: cfg!(target_os = "linux"),
        installed,
        up,
        server_address: config.address.clone(),
        listen_port: config.listen_port,
        iface_rx_bytes,
        iface_tx_bytes,
        public_key,
        config: WireGuardConfigView {
            address: config.address.clone(),
            listen_port: config.listen_port,
            endpoint: config.endpoint.clone(),
            access_lan: config.access_lan,
            lan_iface: config.lan_iface.clone(),
            wan_iface: config.wan_iface.clone(),
            updated_at: config.updated_at,
        },
        peers,
        ifaces: list_ifaces().await,
        last_error: String::new(),
    }
}

fn validate_config(config: &WireGuardConfig) -> Result<(Ipv4Addr, u8), String> {
    let (ip, prefix) = valid_cidr(&config.address)?;
    if !(MIN_PORT..=65535).contains(&config.listen_port) {
        return Err("监听端口必须在 1024–65535".into());
    }
    if config.access_lan {
        if !valid_iface(&config.lan_iface) {
            return Err("LAN 接口名不合法".into());
        }
        if !valid_iface(&config.wan_iface) {
            return Err("WAN 接口名不合法".into());
        }
        if config.lan_iface == config.wan_iface {
            return Err("LAN 与 WAN 不能是同一个接口".into());
        }
    }
    Ok((ip, prefix))
}

async fn ensure_no_overlap(config: &WireGuardConfig) -> Result<(), String> {
    let _ = valid_cidr(&config.address)?;
    let Ok((code, out, _)) = run_timeout("ip", &["-4", "-o", "addr", "show"], 10).await else {
        return Ok(());
    };
    if code != 0 {
        return Ok(());
    }
    overlap_conflict(&out, &config.address)
}

/// `ensure_no_overlap` 的判定本体：拿 `ip -4 -o addr show` 的输出逐行比对，
/// WireGuard 网段与任一现有网卡地址（除 wg0 自身）有交集即拒。
fn overlap_conflict(addrs_show: &str, address: &str) -> Result<(), String> {
    let (ip, prefix) = valid_cidr(address)?;
    let net = network_of(ip, prefix);
    let mask = prefix_mask(prefix);
    for line in addrs_show.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        let name = fields[1].trim_end_matches(':');
        if name == IFACE_NAME {
            continue;
        }
        let Some((other, other_prefix)) = parse_cidr(fields[3]) else {
            continue;
        };
        let other_net = network_of(other, other_prefix);
        let other_mask = prefix_mask(other_prefix);
        if (net & other_mask) == (other_net & mask) {
            return Err(format!(
                "WireGuard 网段 {}/{} 与现有 {name} 的 {} 重叠，请换一个网段",
                Ipv4Addr::from(net),
                prefix,
                fields[3]
            ));
        }
    }
    Ok(())
}

fn next_peer_ip(config: &WireGuardConfig) -> Result<String, String> {
    let (ip, prefix) = valid_cidr(&config.address)?;
    let net = network_of(ip, prefix);
    let size = 1u64 << (32 - prefix);
    let used: Vec<u32> = config
        .peers
        .iter()
        .filter_map(|p| p.tunnel_ip.parse::<Ipv4Addr>().ok().map(u32::from))
        .collect();
    let start = u32::from(ip);
    for offset in 2..size.saturating_sub(1).min(1024) {
        let candidate = net + offset as u32;
        if candidate != start && !used.contains(&candidate) {
            return Ok(Ipv4Addr::from(candidate).to_string());
        }
    }
    Err("该网段没有可分配的对端地址了".into())
}

async fn lan_network(config: &WireGuardConfig) -> Option<String> {
    let (_, addr) = lan_addr(config).await?;
    let (ip, prefix) = parse_cidr(&addr)?;
    Some(format!("{}/{}", Ipv4Addr::from(network_of(ip, prefix)), prefix))
}

async fn lan_addr(config: &WireGuardConfig) -> Option<(Ipv4Addr, String)> {
    if !config.access_lan || !valid_iface(&config.lan_iface) {
        return None;
    }
    let (code, out, _) =
        run_timeout("ip", &["-4", "-o", "addr", "show", "dev", &config.lan_iface], 10)
            .await
            .ok()?;
    if code != 0 {
        return None;
    }
    let fields: Vec<&str> = out.split_whitespace().collect();
    let addr = fields.get(3)?.to_string();
    let (ip, _) = parse_cidr(&addr)?;
    Some((ip, addr))
}

fn client_endpoint(config: &WireGuardConfig) -> String {
    let endpoint = normalize_endpoint(&config.endpoint);
    if endpoint.is_empty() {
        return String::new();
    }
    if endpoint.starts_with('[') {
        return if endpoint.contains("]:") {
            endpoint
        } else {
            format!("{endpoint}:{}", config.listen_port)
        };
    }
    let colons = endpoint.matches(':').count();
    if colons >= 2 {
        format!("[{endpoint}]:{}", config.listen_port)
    } else if colons == 1 {
        endpoint
    } else {
        format!("{endpoint}:{}", config.listen_port)
    }
}

async fn client_config(
    config: &WireGuardConfig,
    peer: &WireGuardPeer,
    server_public_key: &str,
) -> String {
    let (_, prefix) = valid_cidr(&config.address).unwrap_or((Ipv4Addr::UNSPECIFIED, 24));
    let net = network_of(
        config.address.split('/').next().unwrap_or("").parse().unwrap_or(Ipv4Addr::UNSPECIFIED),
        prefix,
    );
    let mut allowed = format!("{}/{}", Ipv4Addr::from(net), prefix);
    let lan = lan_network(config).await;
    if let Some(ref lan) = lan {
        allowed.push_str(&format!(", {lan}"));
    }
    let mut out = String::new();
    out.push_str("[Interface]\n");
    out.push_str(&format!("PrivateKey = {}\n", peer.private_key));
    out.push_str(&format!("Address = {}/32\n", peer.tunnel_ip));
    if let Some((dns, _)) = lan_addr(config).await {
        out.push_str(&format!("DNS = {dns}\n"));
    }
    out.push('\n');
    out.push_str("[Peer]\n");
    out.push_str(&format!("PublicKey = {server_public_key}\n"));
    out.push_str(&format!("Endpoint = {}\n", client_endpoint(config)));
    out.push_str(&format!("AllowedIPs = {allowed}\n"));
    out.push_str("PersistentKeepalive = 25\n");
    out
}

async fn write_and_restart(
    previous: &WireGuardConfig,
    next: &WireGuardConfig,
    was_up: bool,
) -> Result<(), String> {
    if was_up {
        wg_down().await?;
    }
    if let Err(err) = write_system_conf(next) {
        if was_up {
            let _ = wg_up().await;
        }
        return Err(err);
    }
    if was_up && let Err(err) = wg_up().await {
        let _ = write_system_conf(previous);
        let _ = wg_up().await;
        return Err(err);
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/wireguard",
    tag = "System Config",
    operation_id = "get_wireguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn get_wireguard() -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/wireguard/install",
    tag = "System Config",
    operation_id = "install_wireguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn install_wireguard() -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    if command_exists("wg").await && command_exists("wg-quick").await {
        return LandscapeApiResp::success(status_snapshot().await);
    }
    let mut last = String::new();
    for attempt in 0..2 {
        let args = if attempt == 0 {
            vec!["install", "-y", "wireguard-tools"]
        } else {
            vec!["update", "-qq"]
        };
        let (code, out, err) = run_timeout("apt-get", &args, 180)
            .await
            .map_err(|e| LandscapeApiError::WireGuard(format!("安装 wireguard-tools 失败：{e}")))?;
        last = if err.trim().is_empty() { out.trim().to_string() } else { err.trim().to_string() };
        if code == 0 && attempt == 0 {
            break;
        }
        if attempt == 1 {
            let _ = run_timeout("apt-get", &["install", "-y", "wireguard-tools"], 180).await;
        }
    }
    if !(command_exists("wg").await && command_exists("wg-quick").await) {
        return Err(LandscapeApiError::WireGuard(format!("安装后仍未找到 wg / wg-quick：{last}")));
    }
    let _ = run_timeout("modprobe", &["wireguard"], 20).await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    put,
    path = "/wireguard/config",
    tag = "System Config",
    operation_id = "save_wireguard_config",
    request_body = WireGuardConfigInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn save_wireguard_config(
    Json(req): Json<WireGuardConfigInput>,
) -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    if !(command_exists("wg").await && command_exists("wg-quick").await) {
        return Err(LandscapeApiError::WireGuard("WireGuard 尚未安装".into()));
    }
    let previous = load_config();
    let mut next = previous.clone();
    next.address = req.address.trim().to_string();
    next.listen_port = req.listen_port;
    next.endpoint = normalize_endpoint(&req.endpoint);
    next.access_lan = req.access_lan;
    next.lan_iface = req.lan_iface.trim().to_string();
    next.wan_iface = req.wan_iface.trim().to_string();
    next.updated_at = now_secs();
    validate_config(&next).map_err(LandscapeApiError::WireGuard)?;
    ensure_no_overlap(&next).await.map_err(LandscapeApiError::WireGuard)?;
    if next.private_key.is_empty() {
        let (private, _) = generate_keypair().await.map_err(LandscapeApiError::WireGuard)?;
        next.private_key = private;
    }
    let was_up = interface_up().await;
    write_and_restart(&previous, &next, was_up).await.map_err(LandscapeApiError::WireGuard)?;
    write_json(&next).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/wireguard/up",
    tag = "System Config",
    operation_id = "up_wireguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn up_wireguard() -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    if !(command_exists("wg").await && command_exists("wg-quick").await) {
        return Err(LandscapeApiError::WireGuard("WireGuard 尚未安装".into()));
    }
    let config = load_config();
    validate_config(&config).map_err(LandscapeApiError::WireGuard)?;
    if config.private_key.is_empty() {
        return Err(LandscapeApiError::WireGuard("请先保存服务端配置，生成密钥".into()));
    }
    write_system_conf(&config).map_err(LandscapeApiError::WireGuard)?;
    wg_up().await.map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/wireguard/down",
    tag = "System Config",
    operation_id = "down_wireguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn down_wireguard() -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    wg_down().await.map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/wireguard/config/export",
    tag = "System Config",
    operation_id = "export_wireguard_config",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardClientConfig>)))
)]
pub async fn export_wireguard_config() -> LandscapeApiResult<WireGuardClientConfig> {
    let _guard = LOCK.lock().await;
    let config = load_config();
    if config.private_key.trim().is_empty() {
        return Err(LandscapeApiError::WireGuard("服务端私钥为空，无法导出配置".into()));
    }
    let content = render_conf(&config).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(WireGuardClientConfig {
        filename: format!("{IFACE_NAME}.conf"),
        content,
    })
}

#[utoipa::path(
    post,
    path = "/wireguard/config/import",
    tag = "System Config",
    operation_id = "import_wireguard_config",
    request_body = WireGuardConfigImportInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn import_wireguard_config(
    Json(req): Json<WireGuardConfigImportInput>,
) -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    if !(command_exists("wg").await && command_exists("wg-quick").await) {
        return Err(LandscapeApiError::WireGuard("WireGuard 尚未安装".into()));
    }
    if req.content.trim().is_empty() {
        return Err(LandscapeApiError::WireGuard("导入的配置内容为空".into()));
    }
    let previous = load_config();
    let mut next = parse_system_conf(&req.content);
    next.updated_at = now_secs();
    validate_config(&next).map_err(LandscapeApiError::WireGuard)?;
    ensure_no_overlap(&next).await.map_err(LandscapeApiError::WireGuard)?;
    if next.private_key.trim().is_empty() {
        let (private, _) = generate_keypair().await.map_err(LandscapeApiError::WireGuard)?;
        next.private_key = private;
    }
    let was_up = interface_up().await;
    write_and_restart(&previous, &next, was_up).await.map_err(LandscapeApiError::WireGuard)?;
    write_json(&next).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/wireguard/peers/{id}/enabled",
    tag = "System Config",
    operation_id = "set_wireguard_peer_enabled",
    params(("id" = String, Path, description = "对端 ID")),
    request_body = WireGuardPeerEnabledInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn set_wireguard_peer_enabled(
    Path(id): Path<String>,
    Json(req): Json<WireGuardPeerEnabledInput>,
) -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    let previous = load_config();
    let Some(peer) = previous.peers.iter().find(|p| p.id == id) else {
        return Err(LandscapeApiError::WireGuardNotFound("对端不存在".into()));
    };
    if peer.enabled == req.enabled {
        return LandscapeApiResp::success(status_snapshot().await);
    }
    let mut next = previous.clone();
    if let Some(target) = next.peers.iter_mut().find(|p| p.id == id) {
        target.enabled = req.enabled;
    }
    next.updated_at = now_secs();
    let was_up = interface_up().await;
    write_and_restart(&previous, &next, was_up).await.map_err(LandscapeApiError::WireGuard)?;
    write_json(&next).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeerExportError {
    NotFound,
    NoPrivateKey,
}

/// 首次导出前取出对端，并立即清空配置里的私钥；后续调用不再给第二份 `.conf`。
fn take_peer_for_export(
    config: &mut WireGuardConfig,
    id: &str,
) -> Result<WireGuardPeer, PeerExportError> {
    let Some(peer) = config.peers.iter_mut().find(|p| p.id == id) else {
        return Err(PeerExportError::NotFound);
    };
    if peer.private_key.is_empty() {
        return Err(PeerExportError::NoPrivateKey);
    }
    let snapshot = peer.clone();
    peer.private_key.clear();
    Ok(snapshot)
}

#[utoipa::path(
    post,
    path = "/wireguard/peers",
    tag = "System Config",
    operation_id = "add_wireguard_peer",
    request_body = WireGuardPeerInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn add_wireguard_peer(
    Json(req): Json<WireGuardPeerInput>,
) -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    if !(command_exists("wg").await && command_exists("wg-quick").await) {
        return Err(LandscapeApiError::WireGuard("WireGuard 尚未安装".into()));
    }
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 32 {
        return Err(LandscapeApiError::WireGuard("对端名称必须是 1–32 个字符".into()));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::WireGuard("对端名称不能包含控制字符".into()));
    }
    let previous = load_config();
    validate_config(&previous).map_err(LandscapeApiError::WireGuard)?;
    if normalize_endpoint(&previous.endpoint).is_empty() {
        return Err(LandscapeApiError::WireGuard(
            "请先在服务端配置里填写客户端连接地址（公网 IP 或域名）".into(),
        ));
    }
    let tunnel_ip = next_peer_ip(&previous).map_err(LandscapeApiError::WireGuard)?;
    let (private_key, public_key) =
        generate_keypair().await.map_err(LandscapeApiError::WireGuard)?;
    let mut next = previous.clone();
    next.peers.push(WireGuardPeer {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        public_key,
        private_key,
        tunnel_ip,
        created_at: now_secs(),
        enabled: true,
    });
    next.updated_at = now_secs();
    let was_up = interface_up().await;
    write_and_restart(&previous, &next, was_up).await.map_err(LandscapeApiError::WireGuard)?;
    write_json(&next).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    delete,
    path = "/wireguard/peers/{id}",
    tag = "System Config",
    operation_id = "delete_wireguard_peer",
    params(("id" = String, Path, description = "对端 ID")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardStatus>)))
)]
pub async fn delete_wireguard_peer(Path(id): Path<String>) -> LandscapeApiResult<WireGuardStatus> {
    let _guard = LOCK.lock().await;
    let previous = load_config();
    if !previous.peers.iter().any(|p| p.id == id) {
        return Err(LandscapeApiError::WireGuardNotFound("对端不存在".into()));
    }
    let mut next = previous.clone();
    next.peers.retain(|p| p.id != id);
    next.updated_at = now_secs();
    let was_up = interface_up().await;
    write_and_restart(&previous, &next, was_up).await.map_err(LandscapeApiError::WireGuard)?;
    write_json(&next).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/wireguard/peers/{id}/config",
    tag = "System Config",
    operation_id = "get_wireguard_peer_config",
    params(("id" = String, Path, description = "对端 ID")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WireGuardClientConfig>)))
)]
pub async fn get_wireguard_peer_config(
    Path(id): Path<String>,
) -> LandscapeApiResult<WireGuardClientConfig> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let peer = take_peer_for_export(&mut config, &id).map_err(|error| match error {
        PeerExportError::NotFound => LandscapeApiError::WireGuardNotFound("对端不存在".into()),
        PeerExportError::NoPrivateKey => LandscapeApiError::WireGuardConflict(
            "该对端的客户端配置已导出过或来自系统已有配置，无法再次导出".into(),
        ),
    })?;
    let server_public =
        wg_public_key(&config.private_key).await.map_err(LandscapeApiError::WireGuard)?;
    let content = client_config(&config, &peer, &server_public).await;
    write_json(&config).map_err(LandscapeApiError::WireGuard)?;
    LandscapeApiResp::success(WireGuardClientConfig {
        filename: format!("{}-{}.conf", IFACE_NAME, peer.name),
        content,
    })
}

pub fn get_wireguard_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wireguard))
        .routes(routes!(install_wireguard))
        .routes(routes!(save_wireguard_config))
        .routes(routes!(up_wireguard))
        .routes(routes!(down_wireguard))
        .routes(routes!(export_wireguard_config))
        .routes(routes!(import_wireguard_config))
        .routes(routes!(set_wireguard_peer_enabled))
        .routes(routes!(add_wireguard_peer))
        .routes(routes!(delete_wireguard_peer))
        .routes(routes!(get_wireguard_peer_config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ipv4_cidr() {
        assert!(valid_cidr("10.66.0.1/24").is_ok());
        assert!(valid_cidr("10.66.0.0/24").is_err());
        assert!(valid_cidr("10.66.0.255/24").is_err());
        assert!(valid_cidr("10.66.0.1/31").is_err());
        assert!(valid_cidr("not-an-ip/24").is_err());
    }

    #[test]
    fn assigns_next_peer_ip() {
        let config = WireGuardConfig {
            address: "10.66.0.1/24".into(),
            peers: vec![WireGuardPeer {
                id: "a".into(),
                name: "a".into(),
                public_key: "x".into(),
                private_key: "y".into(),
                tunnel_ip: "10.66.0.2".into(),
                created_at: 1,
                enabled: true,
            }],
            ..Default::default()
        };
        assert_eq!(next_peer_ip(&config).unwrap(), "10.66.0.3");
    }

    #[test]
    fn renders_peer_blocks_and_lan_rules() {
        let config = WireGuardConfig {
            address: "10.66.0.1/24".into(),
            listen_port: 51820,
            private_key: "secret".into(),
            access_lan: true,
            lan_iface: "br-lan".into(),
            wan_iface: "ens18".into(),
            peers: vec![WireGuardPeer {
                id: "a".into(),
                name: "phone".into(),
                public_key: "pub".into(),
                private_key: "priv".into(),
                tunnel_ip: "10.66.0.2".into(),
                created_at: 1,
                enabled: true,
            }],
            ..Default::default()
        };
        let text = render_conf(&config).unwrap();
        assert!(text.contains("Address = 10.66.0.1/24"));
        assert!(text.contains("[Peer]"));
        assert!(text.contains("PublicKey = pub"));
        assert!(text.contains("AllowedIPs = 10.66.0.2/32"));
        assert!(text.contains("MASQUERADE"));
        assert!(text.contains("-o br-lan -j MASQUERADE"));
        assert!(!text.contains("-o ens18 -j MASQUERADE"));
    }

    #[test]
    fn parses_system_conf_into_model() {
        let raw = "[Interface]\nAddress = 10.66.0.1/24\nListenPort = 51820\nPrivateKey = abc\n\n[Peer]\nPublicKey = def\nAllowedIPs = 10.66.0.2/32\n";
        let config = parse_system_conf(raw);
        assert_eq!(config.address, "10.66.0.1/24");
        assert_eq!(config.listen_port, 51820);
        assert_eq!(config.peers.len(), 1);
        assert_eq!(config.peers[0].tunnel_ip, "10.66.0.2");
    }

    /// AGENTS §11 硬句 R-89b6b42b：地址必须是 IPv4 CIDR 且前缀 8–30；监听端口 1024–65535；
    /// 新对端隧道地址必须在接口网段内且不重复。（「不得与现有网卡网段重叠」在 ensure_no_overlap 里跑 `ip`，不在本测试范围。）
    #[test]
    fn enforces_cidr_prefix_port_range_and_unique_peer_ip() {
        // 前缀边界：8 与 30 可以，7 与 31 不行。
        assert!(valid_cidr("10.66.0.1/8").is_ok());
        assert!(valid_cidr("10.66.0.1/30").is_ok());
        assert!(valid_cidr("10.66.0.1/7").is_err());
        assert!(valid_cidr("10.66.0.1/31").is_err());
        assert!(valid_cidr("10.66.0.1/32").is_err());

        let base = WireGuardConfig {
            address: "10.66.0.1/24".into(),
            listen_port: 51820,
            ..Default::default()
        };
        assert!(validate_config(&base).is_ok());
        let mut low = base.clone();
        low.listen_port = 1023;
        assert!(validate_config(&low).is_err());
        low.listen_port = 1024;
        assert!(validate_config(&low).is_ok());
        low.listen_port = 65535;
        assert!(validate_config(&low).is_ok());
        let mut bad_addr = base.clone();
        bad_addr.address = "10.66.0.0/24".into();
        assert!(validate_config(&bad_addr).is_err());

        // 新对端地址落在接口网段内，且跳过已占用地址。
        let mut config = base.clone();
        config.peers = vec![
            WireGuardPeer {
                id: "a".into(),
                name: "a".into(),
                public_key: "x".into(),
                private_key: "y".into(),
                tunnel_ip: "10.66.0.2".into(),
                created_at: 1,
                enabled: true,
            },
            WireGuardPeer {
                id: "b".into(),
                name: "b".into(),
                public_key: "x".into(),
                private_key: "y".into(),
                tunnel_ip: "10.66.0.3".into(),
                created_at: 2,
                enabled: true,
            },
        ];
        let next = next_peer_ip(&config).unwrap();
        assert_eq!(next, "10.66.0.4");
        let (peer_ip, prefix) = valid_cidr(&format!("{next}/24")).unwrap();
        assert_eq!(prefix, 24);
        assert_eq!(network_of(peer_ip, prefix), network_of("10.66.0.1".parse().unwrap(), 24));
        assert!(config.peers.iter().all(|p| p.tunnel_ip != next));
        assert_ne!(next, config.address.split('/').next().unwrap());
    }

    /// AGENTS §11 硬句 R-89b6b42b：WireGuard 网段不得与现有网卡地址重叠（ensure_no_overlap 判定）。
    #[test]
    fn wireguard_network_overlap_with_existing_iface_is_rejected() {
        let show = "2: ens18    inet 10.0.0.220/24 brd 10.0.0.255 scope global ens18\\       valid_lft forever preferred_lft forever\n\
                    3: br-lan    inet 192.168.5.1/24 brd 192.168.5.255 scope global br-lan\\       valid_lft forever preferred_lft forever\n";
        // 与 10.0.0.0/24 重叠（WG 网段更小，落在现有网段内）：拒，报错点名冲突网卡与现有地址。
        let err = overlap_conflict(show, "10.0.0.10/28").unwrap_err();
        assert!(err.contains("ens18"), "{err}");
        assert!(err.contains("10.0.0.220/24"), "{err}");
        assert!(err.contains("10.0.0.0/28"), "{err}");
        assert!(err.contains("重叠"), "{err}");
        // 包含关系反向（WG 网段更大，把现有网段包进去）同样算重叠。
        assert!(overlap_conflict(show, "192.168.0.1/16").is_err());
        // 不重叠的网段放行。
        assert!(overlap_conflict(show, "10.66.0.1/24").is_ok());
        // wg0 自己那一行不参与比较：已有同名接口不影响判定。
        let own = format!("{show}9: wg0    inet 10.66.0.1/24 scope global wg0\n");
        assert!(overlap_conflict(&own, "10.66.0.1/24").is_ok());
    }
    /// AGENTS §11 硬句 R-80c3d93b：新增前必须有已保存的客户端连接地址；新增时生成密钥对、
    /// 分配下一个可用地址；客户端 .conf 首次导出即消费私钥，后续不可再次导出。
    #[test]
    fn peer_add_requires_saved_endpoint_and_config_is_single_export() {
        let mut config = WireGuardConfig {
            address: "10.66.0.1/24".into(),
            endpoint: "vpn.example.com".into(),
            private_key: "server-private".into(),
            peers: vec![WireGuardPeer {
                id: "a".into(),
                name: "phone".into(),
                public_key: "pub".into(),
                private_key: "peer-private".into(),
                tunnel_ip: "10.66.0.2".into(),
                created_at: 1,
                enabled: true,
            }],
            ..Default::default()
        };
        let exported = take_peer_for_export(&mut config, "a").expect("first export");
        assert_eq!(exported.private_key, "peer-private");
        assert_eq!(exported.name, "phone");
        assert!(config.peers[0].private_key.is_empty());
        assert_eq!(
            take_peer_for_export(&mut config, "a").unwrap_err(),
            PeerExportError::NoPrivateKey
        );
        assert_eq!(
            take_peer_for_export(&mut config, "missing").unwrap_err(),
            PeerExportError::NotFound
        );
        assert_eq!(next_peer_ip(&config).unwrap(), "10.66.0.3");

        let src = include_str!("wireguard.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let add = between(
            production,
            "pub async fn add_wireguard_peer",
            "pub async fn delete_wireguard_peer",
        );
        assert_order(
            add,
            &[
                "if normalize_endpoint(&previous.endpoint).is_empty()",
                "请先在服务端配置里填写客户端连接地址",
                "let tunnel_ip = next_peer_ip(&previous)",
                "generate_keypair().await",
                "next.peers.push(WireGuardPeer",
                "private_key,",
                "write_and_restart(&previous, &next, was_up)",
                "write_json(&next)",
            ],
        );
        let get = between(
            production,
            "pub async fn get_wireguard_peer_config",
            "pub fn get_wireguard_paths",
        );
        assert_order(
            get,
            &[
                "let mut config = load_config();",
                "take_peer_for_export(&mut config, &id)",
                "wg_public_key(&config.private_key)",
                "client_config(&config, &peer, &server_public)",
                "write_json(&config)",
                "LandscapeApiResp::success",
            ],
        );
    }

    fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let from = source.find(start).unwrap_or_else(|| panic!("missing start: {start}"));
        let to = source[from + start.len()..]
            .find(end)
            .map(|i| from + start.len() + i)
            .unwrap_or_else(|| panic!("missing end: {end}"));
        &source[from..to]
    }

    fn assert_order(haystack: &str, needles: &[&str]) {
        let mut cursor = 0usize;
        for needle in needles {
            let found = haystack[cursor..]
                .find(needle)
                .unwrap_or_else(|| panic!("missing ordered step: {needle}"));
            cursor += found + needle.len();
        }
    }
}
