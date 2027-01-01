//! Wi-Fi 访客 AP 向导：把「SSID / 密码 / 频段 / 信道 / 隔离 / 网段」这类结构化字段
//! 翻译成 hostapd 配置，再交给既有服务落地。
//!
//! 这里刻意不复制起停逻辑：
//! 1. hostapd 仍由 `WifiServiceManagerService` 起停（它写 conf、看子进程）；
//! 2. 地址池仍由 `DHCPv4ServerManagerService` 提供，本模块只负责把网段算对；
//! 3. 与 LAN 的隔离仍用 `nft`，独立一张表 `ostium_wifi_guest`，不与 F1 的
//!    `ostium_guest` 混用，避免任一侧重建时把对方规则一起删掉。
//!
//! 配置落在 `LAND_HOME_PATH/wifi_guest_ap.json`，只存向导字段，不存 hostapd 文本——
//! 文本是每次应用时从字段生成的，所以「向导」永远是唯一入口。

use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use landscape_common::config_service::iface::IfaceZoneType;
use landscape_common::dev::iface::ChangeZone;
use landscape_common::lan_service::ap::WifiServiceConfig;
use landscape_common::lan_service::lan_dhcpv4::config::{DHCPv4ServerConfig, DHCPv4ServiceConfig};
use landscape_common::service::controller::{ConfigStoreController, ConfigStoreServiceController};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "wifi_guest_ap.json";
const NFT_FILE: &str = "wifi_guest_ap.nft";
const NFT_TABLE: &str = "ostium_wifi_guest";
const LAN_BRIDGE: &str = "br-lan";
const MAX_SSID_BYTES: usize = 32;
const MAX_IFACE_NAME: usize = 15;
const MIN_PASSPHRASE: usize = 8;
const MAX_PASSPHRASE: usize = 63;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

/// 2.4G 与 5G 的信道白名单。只列标准信道，DFS 信道不放进来：
/// 这些信道需要 CAC 静默期，向导里勾上会让「保存成功但 AP 起不来」。
const CHANNELS_2G: [u8; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
const CHANNELS_5G: [u8; 13] = [36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116];

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct WifiGuestApConfig {
    pub ap: Option<WifiGuestAp>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WifiGuestAp {
    pub iface: String,
    pub ssid: String,
    /// WPA2 口令。落盘权限 0600，不对外返回（快照里只给「是否设置」）。
    pub passphrase: String,
    pub band: String,
    pub channel: u8,
    pub isolation: bool,
    pub server_ip: String,
    pub prefix_len: u8,
    pub range_start: String,
    pub range_end: String,
    pub lease_time: u32,
    pub created_at: u64,
    /// 这个 AP 是否由我们把无线接口登记进了接口配置库（DHCP 的 zone 校验只认库里
    /// 的记录）。撤销时只有自己登记过的才退回分区，不动用户原本配好的接口。
    #[serde(default)]
    pub zone_registered: bool,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WifiGuestApInput {
    pub iface: String,
    pub ssid: String,
    pub passphrase: String,
    /// `2g` 或 `5g`。
    pub band: String,
    /// 留空按频段给默认信道（2.4G 用 6，5G 用 36）。
    pub channel: Option<u8>,
    /// 是否隔离：开则 `ap_isolate=1` 且阻断 AP 网段与 LAN 的转发。
    pub isolation: Option<bool>,
    pub server_ip: String,
    pub prefix_len: u8,
    pub range_start: Option<String>,
    pub range_end: Option<String>,
    pub lease_time: Option<u32>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiPhyInfo {
    pub phy: String,
    pub supports_ap: bool,
    pub channels_2g: Vec<u8>,
    pub channels_5g: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiIfaceInfo {
    pub name: String,
    pub phy: Option<WifiPhyInfo>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiGuestApStatus {
    pub state: String,
    pub ssid: String,
    pub channel: u8,
    pub stations: usize,
    pub clients: Vec<WifiClient>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiClient {
    pub mac: String,
    pub signal_dbm: Option<i32>,
    pub rx_bytes: Option<u64>,
    pub tx_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiGuestApSnapshot {
    /// 已落盘的配置；`passphrase` 只回 `****`，真实口令不出服务端。
    pub ap: Option<WifiGuestApView>,
    pub status: Option<WifiGuestApStatus>,
    pub ifaces: Vec<WifiIfaceInfo>,
    /// `hostapd` 是否在 PATH 里；没有时向导仍可预演，但应用会被拒绝。
    pub hostapd_available: bool,
    /// `nft` 是否可用；隔离开而 nft 缺失时应用会被拒绝。
    pub firewall_available: bool,
    pub lan_bridge: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiGuestApView {
    pub iface: String,
    pub ssid: String,
    pub band: String,
    pub channel: u8,
    pub isolation: bool,
    pub server_ip: String,
    pub prefix_len: u8,
    pub range_start: String,
    pub range_end: String,
    pub lease_time: u32,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WifiGuestApPreview {
    /// 生成的 hostapd 配置原文，供界面「高级」折叠区展示与复核。
    pub hostapd_config: String,
    pub channel: u8,
    pub server_ip: String,
    pub range_start: String,
    pub range_end: String,
    pub warnings: Vec<String>,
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

fn load_config() -> WifiGuestApConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_config(config: &WifiGuestApConfig) -> Result<(), String> {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 里面是 Wi-Fi 口令，权限收到 0600。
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
    let start = Ipv4Addr::from(u32::from(server_ip) + 1);
    let end = Ipv4Addr::from(u32::from(broadcast) - 1);
    if u32::from(start) > u32::from(end) {
        return Err("网关后没有可用地址，请换一个更靠前的网关地址".into());
    }
    Ok((start, end))
}

fn band_channels(band: &str) -> &'static [u8] {
    if band == "5g" { &CHANNELS_5G } else { &CHANNELS_2G }
}

fn default_channel(band: &str) -> u8 {
    if band == "5g" { 36 } else { 6 }
}

fn normalize_band(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "2g" | "2.4g" | "24g" => Ok("2g".into()),
        "5g" => Ok("5g".into()),
        _ => Err("频段只能是 2g 或 5g".into()),
    }
}

fn validate_ssid(raw: &str) -> Result<String, String> {
    let ssid = raw.trim();
    if ssid.is_empty() {
        return Err("SSID 不能为空".into());
    }
    if ssid.len() > MAX_SSID_BYTES {
        return Err(format!("SSID 最多 {MAX_SSID_BYTES} 字节"));
    }
    if ssid.chars().any(|c| c.is_control()) {
        return Err("SSID 不能包含控制字符".into());
    }
    Ok(ssid.to_string())
}

fn validate_passphrase(raw: &str) -> Result<String, String> {
    let pass = raw.trim();
    if pass.len() < MIN_PASSPHRASE || pass.len() > MAX_PASSPHRASE {
        return Err(format!("WPA2 口令长度为 {MIN_PASSPHRASE}–{MAX_PASSPHRASE} 个字符"));
    }
    if pass.chars().any(|c| c.is_control()) {
        return Err("口令不能包含控制字符".into());
    }
    Ok(pass.to_string())
}

/// 校验并规范化输入。
///
/// 口令留空表示「沿用已保存的口令」（重新配置时前端拿不到明文，只能留空），
/// 因此必须带上已落盘的配置做兜底；没有旧配置且口令为空时按长度不合法拒绝。
fn validate_input(
    input: &WifiGuestApInput,
    existing: Option<&WifiGuestAp>,
) -> Result<WifiGuestAp, String> {
    let iface = input.iface.trim().to_string();
    if !valid_iface_name(&iface) {
        return Err("接口名不合法（1–15 个字符，仅字母、数字、_ -）".into());
    }
    let ssid = validate_ssid(&input.ssid)?;
    let passphrase = if input.passphrase.trim().is_empty() {
        match existing {
            Some(ap) => ap.passphrase.clone(),
            None => validate_passphrase(&input.passphrase)?,
        }
    } else {
        validate_passphrase(&input.passphrase)?
    };
    let band = normalize_band(&input.band)?;
    let allowed = band_channels(&band);
    let channel = input.channel.unwrap_or_else(|| default_channel(&band));
    if !allowed.contains(&channel) {
        return Err(format!(
            "信道 {channel} 不在 {} 的可用范围（{}）",
            if band == "5g" { "5G" } else { "2.4G" },
            allowed.iter().map(u8::to_string).collect::<Vec<_>>().join("/")
        ));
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
    if u32::from(range_start) <= u32::from(server_ip)
        && u32::from(server_ip) <= u32::from(range_end)
    {
        return Err("地址池不能跨过网关地址，请把地址池放在网关之后或之前".into());
    }
    let lease_time = input.lease_time.unwrap_or(7200);
    if lease_time == 0 {
        return Err("租期必须大于 0".into());
    }

    Ok(WifiGuestAp {
        iface,
        ssid,
        passphrase,
        band,
        channel,
        isolation: input.isolation.unwrap_or(true),
        server_ip: server_ip.to_string(),
        prefix_len: input.prefix_len,
        range_start: range_start.to_string(),
        range_end: range_end.to_string(),
        lease_time,
        created_at: 0,
        zone_registered: false,
    })
}

/// 字段 → hostapd 配置。这是 F2 的核心：向导生成的文本可复核、可复用，
/// 但不允许把「只有文本」当入口。
fn hostapd_config(ap: &WifiGuestAp) -> String {
    let hw_mode = if ap.band == "5g" { "a" } else { "g" };
    let ap_isolate = if ap.isolation { 1 } else { 0 };
    let mut body = String::new();
    body.push_str(&format!("interface={}\n", ap.iface));
    body.push_str("driver=nl80211\n");
    body.push_str(&format!("ssid={}\n", ap.ssid));
    body.push_str(&format!("hw_mode={hw_mode}\n"));
    body.push_str(&format!("channel={}\n", ap.channel));
    body.push_str("ieee80211n=1\n");
    body.push_str("wpa=2\n");
    body.push_str(&format!("wpa_passphrase={}\n", ap.passphrase));
    body.push_str("wpa_key_mgmt=WPA-PSK\n");
    body.push_str("rsn_pairwise=CCMP\n");
    body.push_str("auth_algs=1\n");
    body.push_str(&format!("ap_isolate={ap_isolate}\n"));
    body
}

fn dhcp_config(ap: &WifiGuestAp) -> Result<DHCPv4ServiceConfig, String> {
    Ok(DHCPv4ServiceConfig {
        iface_name: ap.iface.clone(),
        enable: true,
        config: DHCPv4ServerConfig {
            ip_range_start: parse_ipv4(&ap.range_start, "地址池起点")?,
            ip_range_end: Some(parse_ipv4(&ap.range_end, "地址池终点")?),
            server_ip_addr: parse_ipv4(&ap.server_ip, "网关地址")?,
            network_mask: ap.prefix_len,
            address_lease_time: Some(ap.lease_time),
            custom_options: vec![],
        },
        update_at: 0.0,
    })
}

/// 预演用的 hostapd 配置文本：沿用旧口令时把 `wpa_passphrase` 行打码成 `********` 并注明沿用，
/// 真实口令不出服务端（AGENTS §11 硬句 R-b238ebb6）。
fn masked_preview_config(ap: &WifiGuestAp, inherited: bool) -> String {
    let text = hostapd_config(ap);
    if !inherited {
        return text;
    }
    text.replace(
        &format!("wpa_passphrase={}\n", ap.passphrase),
        "wpa_passphrase=********\n# 口令沿用已保存的值\n",
    )
}

fn nft_rules(ap: &WifiGuestAp) -> String {
    let mut body = String::from(
        "table inet ostium_wifi_guest {\n  chain forward {\n    type filter hook forward priority -10; policy accept;\n",
    );
    if ap.isolation {
        // 访客 Wi-Fi 与 LAN 双向断开：既能防访客摸内网，也能防内网直连访客设备。
        // 带 counter，验收时可以直接看到「被拦了多少包」，不用靠 ping 超时猜。
        body.push_str(&format!(
            "    iifname \"{}\" oifname \"{}\" counter drop\n",
            ap.iface, LAN_BRIDGE
        ));
        body.push_str(&format!(
            "    iifname \"{}\" oifname \"{}\" counter drop\n",
            LAN_BRIDGE, ap.iface
        ));
    }
    body.push_str("  }\n}\n");
    body
}

/// 当前配置应下发的 nft 规则文本：只有隔离开启的已配置 AP 才写规则；
/// 未配置或 `isolation=false` 返回 `None`，调用方必须删表并清规则文件。
fn nft_rule_body(ap: Option<&WifiGuestAp>) -> Option<String> {
    ap.filter(|ap| ap.isolation).map(nft_rules)
}

async fn apply_nft(ap: &Option<WifiGuestAp>) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("Wi-Fi 访客隔离只在 Linux 主机上可用".into());
    }
    // 先删旧表；表不存在时返回非 0 是正常的。
    let _ = run_timeout("nft", &["delete", "table", "inet", NFT_TABLE], 5).await;
    let path = nft_path();
    let Some(body) = nft_rule_body(ap.as_ref()) else {
        let _ = fs::remove_file(&path);
        return Ok(());
    };
    fs::write(&path, body).map_err(|e| format!("写 nft 规则失败：{e}"))?;
    let path_text = path.to_string_lossy().to_string();
    let (code, _out, err) = run_timeout("nft", &["-f", &path_text], 5)
        .await
        .map_err(|e| format!("执行 nft 失败：{e}"))?;
    if code != 0 {
        return Err(format!("应用 Wi-Fi 访客隔离规则失败：{}", err.trim()));
    }
    Ok(())
}

/// 启动时调用：重启后 nft 表必然丢失，按落盘配置重建隔离。
pub async fn apply_persisted_isolation() -> Result<(), String> {
    let config = load_config();
    apply_nft(&config.ap).await
}

async fn nft_available() -> bool {
    cfg!(target_os = "linux")
        && run_timeout("nft", &["--version"], 3)
            .await
            .map(|(code, _, _)| code == 0)
            .unwrap_or(false)
}

/// `hostapd -v` 打印版本后**以 1 退出**（实测 220 上 hostapd 2.10 就是 rc=1），
/// 所以不能用退出码判可用性，只能看输出里有没有版本串。
fn hostapd_version_ok(stdout: &str, stderr: &str) -> bool {
    stdout.contains("hostapd v") || stderr.contains("hostapd v")
}

async fn hostapd_available() -> bool {
    match run_timeout("hostapd", &["-v"], 3).await {
        Ok((_, out, err)) => hostapd_version_ok(&out, &err),
        Err(_) => false,
    }
}

/// 从 `/sys/class/net/<iface>/phy80211` 反查 phy 名；没有这个链接就是普通以太网卡。
fn phy_of(iface: &str) -> Option<String> {
    let path = Path::new("/sys/class/net").join(iface).join("phy80211");
    let target = fs::read_link(path).ok()?;
    target.file_name().map(|name| name.to_string_lossy().to_string())
}

/// 解析 `iw phy <phy> info`：接口模式里有没有 AP，以及实际可用的 2.4G / 5G 信道。
fn parse_phy_info(text: &str) -> (bool, Vec<u8>, Vec<u8>) {
    let mut supports_ap = false;
    let mut channels_2g = Vec::new();
    let mut channels_5g = Vec::new();
    let mut in_modes = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Supported interface modes:") {
            in_modes = true;
            continue;
        }
        if in_modes {
            if trimmed == "* AP" {
                supports_ap = true;
                continue;
            }
            if !trimmed.starts_with('*') {
                in_modes = false;
            }
        }
        // 形如 `* 2412.0 MHz [1] (20.0 dBm)`；带 `(disabled)` 的信道不能用。
        if let Some(idx) = trimmed.find(" MHz [") {
            if trimmed.contains("(disabled)") {
                continue;
            }
            let freq: f64 = trimmed[2..idx].trim().parse().unwrap_or(0.0);
            if let Some(close) = trimmed[idx + 6..].find(']') {
                let channel: u8 = trimmed[idx + 6..idx + 6 + close].trim().parse().unwrap_or(0);
                if channel == 0 {
                    continue;
                }
                if (2400.0..2500.0).contains(&freq) {
                    channels_2g.push(channel);
                } else if freq >= 5000.0 {
                    channels_5g.push(channel);
                }
            }
        }
    }
    channels_2g.sort_unstable();
    channels_2g.dedup();
    channels_5g.sort_unstable();
    channels_5g.dedup();
    (supports_ap, channels_2g, channels_5g)
}

fn wireless_ifaces() -> Vec<String> {
    let root = Path::new("/sys/class/net");
    let Ok(entries) = fs::read_dir(root) else {
        return vec![];
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().join("phy80211").exists() { Some(name) } else { None }
        })
        .collect();
    names.sort();
    names
}

async fn iface_detail(name: &str) -> WifiIfaceInfo {
    let phy = phy_of(name);
    let phy_info = match &phy {
        Some(phy) => {
            let info = run_timeout("iw", &["phy", phy.as_str(), "info"], 5).await;
            info.ok().map(|(_, out, _)| {
                let (supports_ap, channels_2g, channels_5g) = parse_phy_info(&out);
                WifiPhyInfo {
                    phy: phy.clone(),
                    supports_ap,
                    channels_2g,
                    channels_5g,
                }
            })
        }
        None => None,
    };
    WifiIfaceInfo { name: name.to_string(), phy: phy_info }
}

fn parse_iw_info(text: &str) -> (Option<String>, Option<u8>, Option<String>) {
    let mut ssid = None;
    let mut channel = None;
    let mut kind = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("ssid ") {
            ssid = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("channel ") {
            let value = rest.split_whitespace().next().unwrap_or("");
            channel = value.parse::<u8>().ok();
        } else if let Some(rest) = trimmed.strip_prefix("type ") {
            kind = Some(rest.trim().to_string());
        }
    }
    (ssid, channel, kind)
}

/// `iw dev <iface> station dump` 的块状输出，按空行分块、按字段取值。
fn parse_station_dump(text: &str) -> Vec<WifiClient> {
    let mut clients = Vec::new();
    let mut current: Option<WifiClient> = None;
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Station ") {
            if let Some(client) = current.take() {
                clients.push(client);
            }
            current = Some(WifiClient {
                mac: rest.split_whitespace().next().unwrap_or_default().to_string(),
                signal_dbm: None,
                rx_bytes: None,
                tx_bytes: None,
            });
            continue;
        }
        let Some(client) = current.as_mut() else { continue };
        let trimmed = line.trim();
        let (key, value) = match trimmed.split_once(':') {
            Some(pair) => pair,
            None => continue,
        };
        let value = value.trim();
        match key.trim() {
            "signal" => {
                client.signal_dbm =
                    value.split_whitespace().next().and_then(|v| v.parse::<i32>().ok());
            }
            "rx bytes" => client.rx_bytes = value.parse::<u64>().ok(),
            "tx bytes" => client.tx_bytes = value.parse::<u64>().ok(),
            _ => {}
        }
    }
    if let Some(client) = current {
        clients.push(client);
    }
    clients
}

async fn ap_status(ap: &WifiGuestAp, running: bool) -> WifiGuestApStatus {
    let mut ssid = String::new();
    let mut channel = ap.channel;
    let mut state = if running { "running".to_string() } else { "stopped".to_string() };
    let mut clients = Vec::new();
    if let Ok((code, out, _)) = run_timeout("iw", &["dev", ap.iface.as_str(), "info"], 3).await {
        if code == 0 {
            let (ssid_info, channel_info, kind) = parse_iw_info(&out);
            // 只有 PHY 真的在 AP 模式时才算 running，避免「配置在、radio 没起」被当成功。
            if kind.as_deref() == Some("AP") {
                state = "running".to_string();
            } else if state == "running" {
                state = "starting".to_string();
            }
            if let Some(value) = ssid_info {
                ssid = value;
            } else {
                ssid = ap.ssid.clone();
            }
            if let Some(value) = channel_info {
                channel = value;
            }
        }
    } else {
        ssid = ap.ssid.clone();
    }
    if state == "running"
        && let Ok((code, out, _)) =
            run_timeout("iw", &["dev", ap.iface.as_str(), "station", "dump"], 3).await
        && code == 0
    {
        clients = parse_station_dump(&out);
    }
    WifiGuestApStatus {
        state,
        ssid,
        channel,
        stations: clients.len(),
        clients,
    }
}

fn to_view(ap: &WifiGuestAp) -> WifiGuestApView {
    WifiGuestApView {
        iface: ap.iface.clone(),
        ssid: ap.ssid.clone(),
        band: ap.band.clone(),
        channel: ap.channel,
        isolation: ap.isolation,
        server_ip: ap.server_ip.clone(),
        prefix_len: ap.prefix_len,
        range_start: ap.range_start.clone(),
        range_end: ap.range_end.clone(),
        lease_time: ap.lease_time,
        created_at: ap.created_at,
    }
}

async fn wifi_running(app: &LandscapeApp, iface: &str) -> bool {
    app.managed
        .wifi_service
        .get_all_status()
        .await
        .get(iface)
        .map(|status| {
            matches!(
                status,
                landscape_common::service::ServiceStatus::Running
                    | landscape_common::service::ServiceStatus::Staring
            )
        })
        .unwrap_or(false)
}

fn ip_addr_argv(ap: &WifiGuestAp) -> String {
    format!("{}/{}", ap.server_ip, ap.prefix_len)
}

/// 控制器按 `update_at` 做乐观锁；已有行必须原样带回库里的版本号，
/// 用 `0.0` 写会被 `409 config.conflict` 拒绝。
fn inherit_wifi_update_at(target: &mut WifiServiceConfig, old: Option<&WifiServiceConfig>) {
    if let Some(old) = old {
        target.update_at = old.update_at;
    }
}

fn inherit_dhcp_update_at(target: &mut DHCPv4ServiceConfig, old: Option<&DHCPv4ServiceConfig>) {
    if let Some(old) = old {
        target.update_at = old.update_at;
    }
}

async fn ensure_address(ap: &WifiGuestAp) -> Result<(), String> {
    let argv = ip_addr_argv(ap);
    let (code, _out, err) =
        run_timeout("ip", &["addr", "replace", argv.as_str(), "dev", ap.iface.as_str()], 5)
            .await
            .map_err(|e| format!("执行 ip addr 失败：{e}"))?;
    if code != 0 {
        return Err(format!("给 {} 配地址失败：{}", ap.iface, err.trim()));
    }
    let (code, _out, err) = run_timeout("ip", &["link", "set", ap.iface.as_str(), "up"], 5)
        .await
        .map_err(|e| format!("执行 ip link 失败：{e}"))?;
    if code != 0 {
        return Err(format!("拉起 {} 失败：{}", ap.iface, err.trim()));
    }
    Ok(())
}

async fn teardown(app: &LandscapeApp, ap: &WifiGuestAp) {
    let _ = app.managed.wifi_service.delete_and_stop_service(ap.iface.clone()).await;
    let _ = app.managed.dhcp_v4_server_service.delete_and_stop_service(ap.iface.clone()).await;
    let _ = run_timeout("ip", &["addr", "flush", "dev", ap.iface.as_str()], 5).await;
    let _ = apply_nft(&None).await;
    release_iface_zone(app, ap).await;
}

/// DHCP 的 `ZoneChecker` 只认接口配置库里的记录：内核里刚出现的无线网卡（比如
/// hwsim 的 wlan0）没有库记录，直接建 DHCP 会回 `service.iface_not_found`。
/// AP 自身就是本地网段，这里把它登记成 LAN；用户原本就在 WAN 分区的接口一律拒绝，
/// 不偷偷改分区。落库走 `change_zone`：接口没有记录时它会按内核信息建一条再写分区。
async fn ensure_iface_zone(app: &LandscapeApp, ap: &mut WifiGuestAp) -> Result<(), String> {
    if let Some(config) = app.managed.iface_config_service.get_iface_config(ap.iface.clone()).await
    {
        match config.zone_type {
            IfaceZoneType::Lan => return Ok(()),
            IfaceZoneType::Undefined => {}
            IfaceZoneType::Wan => {
                return Err(format!("{} 在 WAN 分区，访客 AP 只能用在 LAN 或未分区接口", ap.iface));
            }
        }
    } else if landscape::get_iface_by_name(&ap.iface).await.is_none() {
        return Err(format!("{} 不在内核里", ap.iface));
    }
    // LAN 是 DHCP 唯一接受的落点（`ZoneChecker` 走 `LanOnly`），未分区就归到 LAN。
    // `change_zone` 现在是可失败的：接口既不在配置库也不在内核时它会报错，
    // 这里必须把失败往外传，否则 DHCP 会拿着「以为已经登记」的分区去建服务。
    app.managed
        .iface_config_service
        .change_zone(ChangeZone {
            iface_name: ap.iface.clone(),
            zone: IfaceZoneType::Lan,
            confirm_lockout: false,
        })
        .await
        .map_err(|err| format!("把 {} 登记到 LAN 分区失败：{err}", ap.iface))?;
    ap.zone_registered = true;
    Ok(())
}

/// 只退自己登记过的接口，用户原有的接口配置不动。
async fn release_iface_zone(app: &LandscapeApp, ap: &WifiGuestAp) {
    if !ap.zone_registered {
        return;
    }
    // 退场是尽力而为：接口可能已经被用户删掉，这时候报错只会挡住后续清理。
    let _ = app
        .managed
        .iface_config_service
        .change_zone(ChangeZone {
            iface_name: ap.iface.clone(),
            zone: IfaceZoneType::Undefined,
            confirm_lockout: false,
        })
        .await;
}

#[utoipa::path(
    get,
    path = "/wifi-guest-ap",
    tag = "System Config",
    operation_id = "get_wifi_guest_ap",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WifiGuestApSnapshot>)))
)]
pub async fn get_wifi_guest_ap(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<WifiGuestApSnapshot> {
    let config = load_config();
    let mut ifaces = Vec::new();
    for name in wireless_ifaces() {
        ifaces.push(iface_detail(&name).await);
    }
    let status = match &config.ap {
        Some(ap) => Some(ap_status(ap, wifi_running(&app, &ap.iface).await).await),
        None => None,
    };
    LandscapeApiResp::success(WifiGuestApSnapshot {
        ap: config.ap.as_ref().map(to_view),
        status,
        ifaces,
        hostapd_available: hostapd_available().await,
        firewall_available: nft_available().await,
        lan_bridge: LAN_BRIDGE.to_string(),
    })
}

#[utoipa::path(
    post,
    path = "/wifi-guest-ap/preview",
    tag = "System Config",
    operation_id = "preview_wifi_guest_ap",
    request_body = WifiGuestApInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WifiGuestApPreview>)))
)]
pub async fn preview_wifi_guest_ap(
    Json(input): Json<WifiGuestApInput>,
) -> LandscapeApiResult<WifiGuestApPreview> {
    let existing = load_config().ap;
    let inherited = input.passphrase.trim().is_empty() && existing.is_some();
    let ap = validate_input(&input, existing.as_ref()).map_err(LandscapeApiError::Guest)?;
    let mut warnings = Vec::new();
    if phy_of(&ap.iface).is_none() {
        warnings.push(format!("{} 不是无线网卡（没有 phy80211），应用会失败", ap.iface));
    } else {
        let detail = iface_detail(&ap.iface).await;
        match detail.phy {
            Some(phy) => {
                if !phy.supports_ap {
                    warnings.push(format!("{} 的驱动不支持 AP 模式", phy.phy));
                }
                let channels = if ap.band == "5g" { &phy.channels_5g } else { &phy.channels_2g };
                if !channels.is_empty() && !channels.contains(&ap.channel) {
                    warnings.push(format!(
                        "{} 未报告信道 {} 可用，实际可能起不来",
                        phy.phy, ap.channel
                    ));
                }
            }
            None => warnings.push(format!("{} 没有 phy 信息，应用前请确认无线驱动", ap.iface)),
        }
    }
    if !hostapd_available().await {
        warnings.push("主机没有 hostapd，应用会被拒绝".into());
    }
    if ap.isolation && !nft_available().await {
        warnings.push("主机没有 nft，开启隔离后应用会被拒绝".into());
    }
    // 预演只给人看，真实口令不出服务端：沿用旧口令时把这一行打码。
    let config_text = masked_preview_config(&ap, inherited);
    LandscapeApiResp::success(WifiGuestApPreview {
        hostapd_config: config_text,
        channel: ap.channel,
        server_ip: ap.server_ip.clone(),
        range_start: ap.range_start.clone(),
        range_end: ap.range_end.clone(),
        warnings,
    })
}

#[utoipa::path(
    put,
    path = "/wifi-guest-ap",
    tag = "System Config",
    operation_id = "apply_wifi_guest_ap",
    request_body = WifiGuestApInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WifiGuestApStatus>)))
)]
pub async fn apply_wifi_guest_ap(
    State(app): State<LandscapeApp>,
    Json(input): Json<WifiGuestApInput>,
) -> LandscapeApiResult<WifiGuestApStatus> {
    let mut ap =
        validate_input(&input, load_config().ap.as_ref()).map_err(LandscapeApiError::Guest)?;
    if !cfg!(target_os = "linux") {
        return Err(LandscapeApiError::Guest("Wi-Fi 访客 AP 只在 Linux 主机上可用".into()));
    }
    if phy_of(&ap.iface).is_none() {
        return Err(LandscapeApiError::Guest(format!(
            "{} 不是无线网卡（没有 phy80211）",
            ap.iface
        )));
    }
    if !hostapd_available().await {
        return Err(LandscapeApiError::Guest("主机没有 hostapd，无法启动 AP".into()));
    }
    if ap.isolation && !nft_available().await {
        return Err(LandscapeApiError::Guest("主机没有可用的 nft，无法保证访客隔离".into()));
    }

    let mut dhcp = dhcp_config(&ap).map_err(LandscapeApiError::Guest)?;
    dhcp.config
        .validate()
        .map_err(|e| LandscapeApiError::Guest(format!("DHCP 配置校验失败：{e}")))?;
    app.managed
        .dhcp_v4_server_service
        .check_ip_range_conflict(&dhcp)
        .await
        .map_err(LandscapeApiError::Dhcp)?;

    let _guard = LOCK.lock().await;
    // 0) 接口先入库并归到 LAN：DHCP 的分区校验只认配置库里的记录，
    //    内核里刚出现的无线网卡（hwsim 的 wlan0）直接建 DHCP 会回 iface_not_found。
    ensure_iface_zone(&app, &mut ap).await.map_err(LandscapeApiError::Guest)?;
    let previous = load_config();
    let previous_iface = previous.ap.as_ref().map(|old| old.iface.clone());
    // 换网卡时先把旧的一套拆干净，否则旧 AP 会继续广播。
    if let Some(old) = previous.ap.as_ref()
        && old.iface != ap.iface
    {
        teardown(&app, old).await;
    }

    ap.created_at = previous.ap.as_ref().map(|old| old.created_at).unwrap_or_else(now_secs);

    // 1) hostapd：配置文本由字段生成，交给 Wi-Fi 服务起停。
    //    库里已有这条服务时必须带上它的 `update_at`——控制器的乐观锁按 `update_at`
    //    判「别人改过」，每次都拿 0.0 去写会被 409 `config.conflict` 挡掉，
    //    等于向导只能保存一次。
    let mut wifi_config = WifiServiceConfig {
        iface_name: ap.iface.clone(),
        enable: true,
        config: hostapd_config(&ap),
        update_at: 0.0,
    };
    let old_wifi = app.managed.wifi_service.find_by_id(ap.iface.clone()).await.ok().flatten();
    inherit_wifi_update_at(&mut wifi_config, old_wifi.as_ref());
    let old_dhcp =
        app.managed.dhcp_v4_server_service.find_by_id(ap.iface.clone()).await.ok().flatten();
    inherit_dhcp_update_at(&mut dhcp, old_dhcp.as_ref());
    if let Err(error) = app.managed.wifi_service.handle_service_config(wifi_config).await {
        if previous_iface.is_some() && previous_iface.as_deref() != Some(ap.iface.as_str()) {
            // 旧 AP 已经拆掉，新配置又失败，尽力把旧配置写回去，避免「两边都没有」。
            if let Some(old) = previous.ap.clone() {
                let _ = app
                    .managed
                    .wifi_service
                    .handle_service_config(WifiServiceConfig {
                        iface_name: old.iface.clone(),
                        enable: true,
                        config: hostapd_config(&old),
                        update_at: 0.0,
                    })
                    .await;
            }
        }
        release_iface_zone(&app, &ap).await;
        return Err(LandscapeApiError::Database(error));
    }

    // 2) 地址与链路：DHCP 绑地址但不会拉起接口，这里两步都做，顺序与 F1 一致。
    if let Err(error) = ensure_address(&ap).await {
        teardown(&app, &ap).await;
        return Err(LandscapeApiError::Guest(error));
    }

    // 3) 地址池。
    if let Err(error) = app.managed.dhcp_v4_server_service.handle_service_config(dhcp).await {
        teardown(&app, &ap).await;
        return Err(LandscapeApiError::Database(error));
    }
    // 4) 落盘 + 隔离。任一步失败都要把前三步撤掉。
    let config = WifiGuestApConfig { ap: Some(ap.clone()) };
    if let Err(error) = write_config(&config) {
        teardown(&app, &ap).await;
        return Err(LandscapeApiError::Guest(error));
    }
    if let Err(error) = apply_nft(&config.ap).await {
        let _ = write_config(&WifiGuestApConfig::default());
        teardown(&app, &ap).await;
        return Err(LandscapeApiError::Guest(error));
    }

    LandscapeApiResp::success(ap_status(&ap, wifi_running(&app, &ap.iface).await).await)
}

#[utoipa::path(
    delete,
    path = "/wifi-guest-ap",
    tag = "System Config",
    operation_id = "delete_wifi_guest_ap",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WifiGuestApView>)))
)]
pub async fn delete_wifi_guest_ap(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<WifiGuestApView> {
    let _guard = LOCK.lock().await;
    let config = load_config();
    let Some(ap) = config.ap.clone() else {
        return Err(LandscapeApiError::GuestNotFound("还没有 Wi-Fi 访客 AP".into()));
    };
    let view = to_view(&ap);
    teardown(&app, &ap).await;
    write_config(&WifiGuestApConfig::default()).map_err(LandscapeApiError::Guest)?;
    LandscapeApiResp::success(view)
}

pub fn get_wifi_guest_ap_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wifi_guest_ap))
        .routes(routes!(preview_wifi_guest_ap))
        .routes(routes!(apply_wifi_guest_ap))
        .routes(routes!(delete_wifi_guest_ap))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> WifiGuestApInput {
        WifiGuestApInput {
            iface: "wlan0".into(),
            ssid: "ostium-guest".into(),
            passphrase: "guestpass1".into(),
            band: "2g".into(),
            channel: None,
            isolation: None,
            server_ip: "192.168.70.1".into(),
            prefix_len: 24,
            range_start: None,
            range_end: None,
            lease_time: None,
        }
    }

    #[test]
    fn default_channel_follows_band() {
        let ap = validate_input(&input(), None).unwrap();
        assert_eq!(ap.channel, 6);
        let mut five = input();
        five.band = "5g".into();
        assert_eq!(validate_input(&five, None).unwrap().channel, 36);
    }

    #[test]
    fn default_range_skips_gateway() {
        let ap = validate_input(&input(), None).unwrap();
        assert_eq!(ap.range_start, "192.168.70.2");
        assert_eq!(ap.range_end, "192.168.70.254");
    }

    #[test]
    fn rejects_channel_outside_band() {
        let mut bad = input();
        bad.channel = Some(36);
        assert!(validate_input(&bad, None).is_err());
        let mut bad5 = input();
        bad5.band = "5g".into();
        bad5.channel = Some(6);
        assert!(validate_input(&bad5, None).is_err());
    }

    /// 220 实测：`hostapd -v` rc=1，只看退出码会把装好的 hostapd 判成"没装"。
    #[test]
    fn hostapd_detected_by_version_string_not_exit_code() {
        assert!(hostapd_version_ok("hostapd v2.10\n", ""));
        assert!(hostapd_version_ok("", "hostapd v2.10\n"));
        assert!(!hostapd_version_ok("", "sh: hostapd: command not found"));
    }

    #[test]
    fn rejects_short_passphrase() {
        let mut bad = input();
        bad.passphrase = "short".into();
        assert!(validate_input(&bad, None).is_err());
    }

    /// 重新配置时前端拿不到明文，口令留空必须沿用旧值；没有旧配置时留空仍要拒绝。
    #[test]
    fn empty_passphrase_inherits_saved_one() {
        let saved = validate_input(&input(), None).unwrap();
        let mut edit = input();
        edit.ssid = "ostium-guest-2".into();
        edit.passphrase = "   ".into();
        let ap = validate_input(&edit, Some(&saved)).unwrap();
        assert_eq!(ap.passphrase, "guestpass1");
        assert_eq!(ap.ssid, "ostium-guest-2");

        let mut fresh = input();
        fresh.passphrase = "".into();
        assert!(validate_input(&fresh, None).is_err());
    }

    /// AGENTS §11 硬句 R-b238ebb6：预演沿用旧口令时打码成 `********` 并注明沿用，
    /// 真实口令不出服务端；不沿用时原样输出。
    #[test]
    fn preview_masks_inherited_passphrase() {
        let saved = validate_input(&input(), None).unwrap();
        let mut edit = input();
        edit.passphrase = "".into();
        let ap = validate_input(&edit, Some(&saved)).unwrap();
        let masked = masked_preview_config(&ap, true);
        assert!(masked.contains("wpa_passphrase=********\n# 口令沿用已保存的值\n"));
        assert!(!masked.contains("guestpass1"));
        let plain = masked_preview_config(&ap, false);
        assert!(plain.contains("wpa_passphrase=guestpass1\n"));
    }

    #[test]
    fn rejects_ssid_with_newline() {
        let mut bad = input();
        bad.ssid = "guest\nnaughty".into();
        assert!(validate_input(&bad, None).is_err());
    }

    #[test]
    fn hostapd_config_carries_isolation() {
        let ap = validate_input(&input(), None).unwrap();
        let text = hostapd_config(&ap);
        assert!(text.contains("interface=wlan0"));
        assert!(text.contains("ssid=ostium-guest"));
        assert!(text.contains("hw_mode=g"));
        assert!(text.contains("channel=6"));
        assert!(text.contains("ap_isolate=1"));
        assert!(text.contains("wpa=2"));

        let mut open = input();
        open.isolation = Some(false);
        let text = hostapd_config(&validate_input(&open, None).unwrap());
        assert!(text.contains("ap_isolate=0"));
    }

    #[test]
    fn nft_rules_block_both_directions_and_respect_isolation() {
        let ap = validate_input(&input(), None).unwrap();
        let rules = nft_rules(&ap);
        assert!(rules.contains("iifname \"wlan0\" oifname \"br-lan\" counter drop"));
        assert!(rules.contains("iifname \"br-lan\" oifname \"wlan0\" counter drop"));

        let mut open = input();
        open.isolation = Some(false);
        let rules = nft_rules(&validate_input(&open, None).unwrap());
        assert!(!rules.contains("drop"));
    }

    /// AGENTS §11 硬句 R-bd92b7bc：isolation=false 与拆除都走删表：先 `nft delete table inet ostium_wifi_guest`，
    /// 再删规则文件并直接返回，不得再 `nft -f` 写回规则。
    #[test]
    fn missing_or_open_isolation_deletes_table_and_clears_nft_file() {
        let ap = validate_input(&input(), None).unwrap();
        assert!(
            nft_rule_body(Some(&ap)).expect("isolation=true 必须生成规则").contains("counter drop")
        );

        let mut open = input();
        open.isolation = Some(false);
        let open = validate_input(&open, None).unwrap();
        assert!(nft_rule_body(Some(&open)).is_none(), "isolation=false 必须删表");
        assert!(nft_rule_body(None).is_none(), "拆除后必须删表");

        let src = include_str!("wifi_guest_ap.rs");
        let body = between(src, "async fn apply_nft(", "pub async fn apply_persisted_isolation(");
        assert_before(
            body,
            "run_timeout(\"nft\", &[\"delete\", \"table\", \"inet\", NFT_TABLE], 5).await;",
            "nft_rule_body(ap.as_ref())",
        );
        let remove = between(body, "let Some(body) = nft_rule_body(ap.as_ref()) else {", "};");
        assert!(remove.contains("fs::remove_file(&path)"));
        assert!(remove.contains("return Ok(())"));
        assert!(!remove.contains("run_timeout(\"nft\""));
        assert_before(
            body,
            "let Some(body) = nft_rule_body(ap.as_ref())",
            "fs::write(&path, body)",
        );
        assert_before(
            body,
            "fs::write(&path, body)",
            "run_timeout(\"nft\", &[\"-f\", &path_text], 5)",
        );
    }

    /// AGENTS §11 硬句 R-5dd9c6da：preview 只读配置并回打码文本/warnings，不写 config、不写 nft、
    /// 不调用 wifi/DHCP 服务；四条路由挂进 OpenAPI。
    #[test]
    fn preview_never_persists_and_routes_are_mounted() {
        let src = include_str!("wifi_guest_ap.rs");
        let preview = between(
            src,
            "pub async fn preview_wifi_guest_ap(",
            "pub async fn apply_wifi_guest_ap(",
        );
        for forbidden in [
            "write_config(",
            "apply_nft(",
            "handle_service_config(",
            "teardown(",
            "write_atomic(",
            "fs::write(",
        ] {
            assert!(!preview.contains(forbidden), "preview 不得落盘或改服务，却出现 {forbidden}");
        }
        assert!(preview.contains("masked_preview_config(&ap, inherited)"));

        let routes = between(src, "pub fn get_wifi_guest_ap_paths()", "#[cfg(test)]");
        for route in [
            "get_wifi_guest_ap",
            "preview_wifi_guest_ap",
            "apply_wifi_guest_ap",
            "delete_wifi_guest_ap",
        ] {
            assert!(routes.contains(&format!("routes!({route})")), "缺路由 {route}");
        }
        let openapi = include_str!("../openapi.rs");
        assert!(openapi.contains("crate::system::wifi_guest_ap::get_wifi_guest_ap_paths()"));
    }

    #[test]
    fn parse_phy_info_reads_ap_mode_and_channels() {
        let sample = "\
Wiphy phy0
\tSupported interface modes:
\t\t * IBSS
\t\t * managed
\t\t * AP
\t\t * AP/VLAN
\tBand 1:
\t\tFrequencies:
\t\t\t* 2412.0 MHz [1] (20.0 dBm)
\t\t\t* 2437.0 MHz [6] (20.0 dBm)
\t\t\t* 2484.0 MHz [14] (disabled)
\tBand 2:
\t\tFrequencies:
\t\t\t* 5180.0 MHz [36] (20.0 dBm)
";
        let (supports_ap, band_2g, band_5g) = parse_phy_info(sample);
        assert!(supports_ap);
        assert_eq!(band_2g, vec![1, 6]);
        assert_eq!(band_5g, vec![36]);
    }

    #[test]
    fn parse_phy_info_without_ap_mode() {
        let sample = "Wiphy phy1\n\tSupported interface modes:\n\t\t * managed\n";
        let (supports_ap, _, _) = parse_phy_info(sample);
        assert!(!supports_ap);
    }

    #[test]
    fn parse_station_dump_reads_clients() {
        let sample = "\
Station 02:00:00:00:01:00 (on wlan0)
\tinactive time:\t1456 ms
\tsignal:\t\t-42 [-45, -48] dBm
\trx bytes:\t1329
\ttx bytes:\t409

";
        let clients = parse_station_dump(sample);
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].mac, "02:00:00:00:01:00");
        assert_eq!(clients[0].signal_dbm, Some(-42));
        assert_eq!(clients[0].rx_bytes, Some(1329));
        assert_eq!(clients[0].tx_bytes, Some(409));
    }

    #[test]
    fn parse_iw_info_reads_ssid_channel_and_type() {
        let sample = "\
Interface wlan0
\tifindex 30
\tssid ostium-guest
\ttype AP
\tchannel 6 (2437 MHz), width: 20 MHz
";
        let (ssid, channel, kind) = parse_iw_info(sample);
        assert_eq!(ssid.as_deref(), Some("ostium-guest"));
        assert_eq!(channel, Some(6));
        assert_eq!(kind.as_deref(), Some("AP"));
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

    /// AGENTS §11 R-767e8d8e：写 DHCP 前先把无线网卡登记进 LAN 分区；WAN 分区直接拒绝。
    #[test]
    fn wifi_guest_ap_registers_zone_before_writing_dhcp() {
        let src = include_str!("wifi_guest_ap.rs");
        let apply =
            between(src, "pub async fn apply_wifi_guest_ap(", "pub async fn delete_wifi_guest_ap(");
        assert_before(apply, "ensure_iface_zone(&app, &mut ap)", "handle_service_config(dhcp)");
        let zone = between(src, "async fn ensure_iface_zone(", "async fn release_iface_zone(");
        assert!(zone.contains("IfaceZoneType::Wan => {"));
        assert!(zone.contains("在 WAN 分区"));
        assert!(zone.contains("return Err(format!("));
        assert!(zone.contains("change_zone(ChangeZone"));
        assert!(zone.contains("zone: IfaceZoneType::Lan"));
        assert!(zone.contains("confirm_lockout: false"));
    }

    /// AGENTS §11 R-6b72d2c2：apply 是 upsert，必须继承库里 Wi-Fi / DHCP 的 update_at。
    #[test]
    fn wifi_ap_apply_inherits_stored_update_at_for_wifi_and_dhcp() {
        let mut wifi = WifiServiceConfig {
            iface_name: "wlan0".into(),
            enable: true,
            config: String::new(),
            update_at: 0.0,
        };
        let old_wifi = WifiServiceConfig { update_at: 42.5, ..wifi.clone() };
        inherit_wifi_update_at(&mut wifi, Some(&old_wifi));
        assert_eq!(wifi.update_at, 42.5);
        let mut wifi_new = WifiServiceConfig { update_at: 0.0, ..wifi.clone() };
        inherit_wifi_update_at(&mut wifi_new, None);
        assert_eq!(wifi_new.update_at, 0.0);

        let ap = validate_input(&input(), None).unwrap();
        let mut dhcp = dhcp_config(&ap).unwrap();
        let old_dhcp = DHCPv4ServiceConfig { update_at: 17.25, ..dhcp.clone() };
        inherit_dhcp_update_at(&mut dhcp, Some(&old_dhcp));
        assert_eq!(dhcp.update_at, 17.25);
        dhcp.update_at = 0.0;
        inherit_dhcp_update_at(&mut dhcp, None);
        assert_eq!(dhcp.update_at, 0.0);

        let src = include_str!("wifi_guest_ap.rs");
        let apply =
            between(src, "pub async fn apply_wifi_guest_ap(", "pub async fn delete_wifi_guest_ap(");
        assert_before(
            apply,
            "app.managed.wifi_service.find_by_id(ap.iface.clone())",
            "handle_service_config(wifi_config)",
        );
        assert_before(
            apply,
            "app.managed.dhcp_v4_server_service.find_by_id(ap.iface.clone())",
            "handle_service_config(dhcp)",
        );
        assert!(apply.contains("inherit_wifi_update_at(&mut wifi_config, old_wifi.as_ref())"));
        assert!(apply.contains("inherit_dhcp_update_at(&mut dhcp, old_dhcp.as_ref())"));
    }
}
