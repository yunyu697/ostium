//! Wake-on-LAN：向同一 IPv4 广播域内的设备发送魔术包。
//!
//! 路由挂 `/api/v1/system/wol`。配置只存 MAC、名称、接口与端口，不存明文凭据。
//! 发送时用接口自身的 IPv4 地址绑定 UDP socket，目标取该接口的 `brd` 广播地址，
//! 避免走错默认路由。魔术包遵循 6 字节 0xFF 同步头 + MAC 重复 16 次，共 102 字节。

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
use tokio::net::UdpSocket;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const CONFIG_FILE: &str = "wol.json";
const DEFAULT_PORT: u16 = 9;
const MAX_NAME: usize = 64;
const WAKE_PACKETS: u32 = 3;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct WolConfig {
    pub devices: Vec<WolDevice>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WolDevice {
    pub id: String,
    pub name: String,
    pub mac: String,
    pub iface: String,
    pub port: u16,
    pub last_woken_at: u64,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WolDeviceInput {
    pub name: String,
    pub mac: String,
    pub iface: String,
    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WolIface {
    pub name: String,
    pub ipv4: String,
    pub broadcast: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WolSnapshot {
    pub devices: Vec<WolDevice>,
    pub ifaces: Vec<WolIface>,
    pub supported: bool,
    pub online_macs: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WolWakeResult {
    pub sent: bool,
    pub mac: String,
    pub iface: String,
    pub local_ip: String,
    pub target: String,
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn load_config() -> WolConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_config(config: &WolConfig) -> Result<(), String> {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn valid_iface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn normalize_mac(input: &str) -> Result<String, String> {
    let mut hex = String::with_capacity(12);
    for c in input.chars() {
        if matches!(c, ':' | '-' | '.' | ' ') {
            continue;
        }
        if !c.is_ascii_hexdigit() {
            return Err("MAC 只能包含十六进制数字与 : - . 分隔符".into());
        }
        hex.push(c.to_ascii_uppercase());
    }
    if hex.len() != 12 {
        return Err("MAC 必须是 12 位十六进制，例如 AA:BB:CC:DD:EE:FF".into());
    }
    Ok(hex
        .as_bytes()
        .chunks(2)
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join(":"))
}

fn mac_bytes(mac: &str) -> Result<[u8; 6], String> {
    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return Err("存储的 MAC 不合法".into());
    }
    let mut out = [0u8; 6];
    for (i, chunk) in hex.as_bytes().chunks(2).enumerate() {
        let text = std::str::from_utf8(chunk).map_err(|_| "MAC 编码不合法")?;
        out[i] = u8::from_str_radix(text, 16).map_err(|_| "MAC 编码不合法")?;
    }
    Ok(out)
}

fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(102);
    packet.extend_from_slice(&[0xFF; 6]);
    for _ in 0..16 {
        packet.extend_from_slice(&mac);
    }
    packet
}

fn validate(input: &WolDeviceInput) -> Result<(String, String, String), String> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(format!("名称不能为空，且不能超过 {MAX_NAME} 个字符"));
    }
    if !valid_iface(input.iface.trim()) {
        return Err("接口名不合法（1–15 个字符，仅字母、数字、_ - . :）".into());
    }
    if input.port == 0 {
        return Err("端口必须大于 0".into());
    }
    let mac = normalize_mac(&input.mac)?;
    Ok((name, mac, input.iface.trim().to_string()))
}

fn new_id(config: &WolConfig) -> String {
    let base = now_millis();
    for offset in 0..1000 {
        let candidate = format!("wol-{}", base + offset);
        if !config.devices.iter().any(|d| d.id == candidate) {
            return candidate;
        }
    }
    format!("wol-{base}-x")
}

fn find_iface<'a>(config: &'a WolConfig, id: &str) -> Result<&'a WolDevice, String> {
    config.devices.iter().find(|d| d.id == id).ok_or_else(|| "设备不存在".to_string())
}

/// 解析 `ip -4 -o addr show`：返回 IPv4 接口、地址与广播地址。
async fn list_ifaces() -> Result<Vec<WolIface>, String> {
    if !cfg!(target_os = "linux") {
        return Ok(vec![]);
    }
    let (code, out, err) = run_timeout("ip", &["-4", "-o", "addr", "show"], 5)
        .await
        .map_err(|e| format!("读取接口失败：{e}"))?;
    if code != 0 {
        return Err(format!("读取接口失败：{}", err.trim()));
    }
    let mut ifaces = Vec::new();
    for line in out.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 || tokens[2] != "inet" {
            continue;
        }
        let name = tokens[1].trim_end_matches(':').to_string();
        let ipv4 = tokens[3].to_string();
        let broadcast =
            tokens.windows(2).find(|w| w[0] == "brd").map(|w| w[1].to_string()).unwrap_or_default();
        if broadcast.is_empty() {
            continue;
        }
        if !ifaces.iter().any(|i: &WolIface| i.name == name) {
            ifaces.push(WolIface { name, ipv4, broadcast });
        }
    }
    ifaces.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ifaces)
}

/// 读取内核邻居表（ARP）里已学会的 MAC，用于页面区分在线 / 离线。
async fn list_online_macs() -> Vec<String> {
    if !cfg!(target_os = "linux") {
        return vec![];
    }
    let Ok((code, out, _)) = run_timeout("ip", &["-4", "neigh", "show"], 5).await else {
        return vec![];
    };
    if code != 0 {
        return vec![];
    }
    let mut macs = Vec::new();
    for line in out.lines() {
        if line.contains("FAILED") || line.contains("INCOMPLETE") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(idx) = tokens.iter().position(|t| *t == "lladdr") else {
            continue;
        };
        let Some(mac) = tokens.get(idx + 1) else {
            continue;
        };
        if let Ok(mac) = normalize_mac(mac) {
            macs.push(mac);
        }
    }
    macs.sort();
    macs.dedup();
    macs
}

async fn iface_broadcast(iface: &str) -> Result<(Ipv4Addr, Ipv4Addr), String> {
    let (code, out, err) = run_timeout("ip", &["-4", "-o", "addr", "show", "dev", iface], 5)
        .await
        .map_err(|e| format!("读取接口 {iface} 失败：{e}"))?;
    if code != 0 {
        return Err(format!("接口 {iface} 不存在或不可用：{}", err.trim()));
    }
    let tokens: Vec<&str> = out.split_whitespace().collect();
    let local = tokens
        .windows(2)
        .find(|w| w[0] == "inet")
        .and_then(|w| w[1].split('/').next())
        .and_then(|s| s.parse::<Ipv4Addr>().ok())
        .ok_or_else(|| format!("接口 {iface} 没有 IPv4 地址，无法发送广播"))?;
    let broadcast = tokens
        .windows(2)
        .find(|w| w[0] == "brd")
        .and_then(|w| w[1].parse::<Ipv4Addr>().ok())
        .ok_or_else(|| format!("接口 {iface} 没有 IPv4 广播地址（点对点接口不支持 WoL）"))?;
    Ok((local, broadcast))
}

async fn send_magic(device: &WolDevice) -> Result<WolWakeResult, String> {
    if !cfg!(target_os = "linux") {
        return Err("WoL 只在 Linux 主机上可用".into());
    }
    let mac = mac_bytes(&device.mac)?;
    let (local, broadcast) = iface_broadcast(&device.iface).await?;
    let socket = UdpSocket::bind((local, 0)).await.map_err(|e| format!("绑定 UDP 失败：{e}"))?;
    socket.set_broadcast(true).map_err(|e| format!("开启广播失败：{e}"))?;
    let target = format!("{broadcast}:{}", device.port);
    let packet = magic_packet(mac);
    for index in 0..WAKE_PACKETS {
        socket.send_to(&packet, &target).await.map_err(|e| format!("发送魔术包失败：{e}"))?;
        if index + 1 < WAKE_PACKETS {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    Ok(WolWakeResult {
        sent: true,
        mac: device.mac.clone(),
        iface: device.iface.clone(),
        local_ip: local.to_string(),
        target,
    })
}

#[utoipa::path(
    get,
    path = "/wol",
    tag = "System Config",
    operation_id = "get_wol",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WolSnapshot>)))
)]
pub async fn get_wol() -> LandscapeApiResult<WolSnapshot> {
    let config = load_config();
    let ifaces = list_ifaces().await.unwrap_or_default();
    let online_macs = list_online_macs().await;
    LandscapeApiResp::success(WolSnapshot {
        devices: config.devices,
        ifaces,
        supported: cfg!(target_os = "linux"),
        online_macs,
    })
}

#[utoipa::path(
    post,
    path = "/wol/devices",
    tag = "System Config",
    operation_id = "create_wol_device",
    request_body = WolDeviceInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WolDevice>)))
)]
pub async fn create_wol_device(Json(input): Json<WolDeviceInput>) -> LandscapeApiResult<WolDevice> {
    let (name, mac, iface) = validate(&input).map_err(LandscapeApiError::Wol)?;
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    if config.devices.iter().any(|d| d.mac == mac) {
        return Err(LandscapeApiError::WolConflict("该 MAC 已在列表里".into()));
    }
    if !list_ifaces().await.map_err(LandscapeApiError::Wol)?.iter().any(|i| i.name == iface) {
        return Err(LandscapeApiError::Wol(format!("接口 {iface} 没有可用的 IPv4 广播地址")));
    }
    let now = now_secs();
    let device = WolDevice {
        id: new_id(&config),
        name,
        mac,
        iface,
        port: input.port,
        last_woken_at: 0,
        created_at: now,
        updated_at: now,
    };
    config.devices.push(device.clone());
    write_config(&config).map_err(LandscapeApiError::Wol)?;
    LandscapeApiResp::success(device)
}

#[utoipa::path(
    put,
    path = "/wol/devices/{id}",
    tag = "System Config",
    operation_id = "update_wol_device",
    params(("id" = String, Path, description = "设备 ID")),
    request_body = WolDeviceInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WolDevice>)))
)]
pub async fn update_wol_device(
    Path(id): Path<String>,
    Json(input): Json<WolDeviceInput>,
) -> LandscapeApiResult<WolDevice> {
    let (name, mac, iface) = validate(&input).map_err(LandscapeApiError::Wol)?;
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let now = now_secs();
    let idx = config
        .devices
        .iter()
        .position(|d| d.id == id)
        .ok_or_else(|| LandscapeApiError::WolNotFound("设备不存在".into()))?;
    if config.devices.iter().any(|d| d.id != id && d.mac == mac) {
        return Err(LandscapeApiError::WolConflict("该 MAC 已在列表里".into()));
    }
    let device = &mut config.devices[idx];
    device.name = name;
    device.mac = mac;
    device.iface = iface;
    device.port = input.port;
    device.updated_at = now;
    let device = device.clone();
    write_config(&config).map_err(LandscapeApiError::Wol)?;
    LandscapeApiResp::success(device)
}

#[utoipa::path(
    delete,
    path = "/wol/devices/{id}",
    tag = "System Config",
    operation_id = "delete_wol_device",
    params(("id" = String, Path, description = "设备 ID")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Vec<WolDevice>>)))
)]
pub async fn delete_wol_device(Path(id): Path<String>) -> LandscapeApiResult<Vec<WolDevice>> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let before = config.devices.len();
    config.devices.retain(|d| d.id != id);
    if config.devices.len() == before {
        return Err(LandscapeApiError::WolNotFound("设备不存在".into()));
    }
    write_config(&config).map_err(LandscapeApiError::Wol)?;
    LandscapeApiResp::success(config.devices)
}

#[utoipa::path(
    post,
    path = "/wol/devices/{id}/wake",
    tag = "System Config",
    operation_id = "wake_wol_device",
    params(("id" = String, Path, description = "设备 ID")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WolWakeResult>)))
)]
pub async fn wake_wol_device(Path(id): Path<String>) -> LandscapeApiResult<WolWakeResult> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let device = find_iface(&config, &id).map_err(LandscapeApiError::WolNotFound)?.clone();
    let result = send_magic(&device).await.map_err(LandscapeApiError::Wol)?;
    if let Some(row) = config.devices.iter_mut().find(|d| d.id == id) {
        row.last_woken_at = now_secs();
        row.updated_at = row.last_woken_at;
    }
    write_config(&config).map_err(LandscapeApiError::Wol)?;
    LandscapeApiResp::success(result)
}

pub fn get_wol_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wol))
        .routes(routes!(create_wol_device))
        .routes(routes!(update_wol_device))
        .routes(routes!(delete_wol_device))
        .routes(routes!(wake_wol_device))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_mac_with_common_separators() {
        assert_eq!(normalize_mac("aa-bb-cc-dd-ee-ff").unwrap(), "AA:BB:CC:DD:EE:FF");
        assert_eq!(normalize_mac("AABBCCDDEEFF").unwrap(), "AA:BB:CC:DD:EE:FF");
        assert!(normalize_mac("AA:BB:CC:DD:EE").is_err());
        assert!(normalize_mac("GG:BB:CC:DD:EE:FF").is_err());
    }

    #[test]
    fn magic_packet_has_sync_and_sixteen_repeats() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let packet = magic_packet(mac);
        assert_eq!(packet.len(), 102);
        assert_eq!(&packet[..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&packet[6 + i * 6..12 + i * 6], &mac);
        }
    }
}
