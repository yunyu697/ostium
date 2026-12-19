//! 物理链路诊断（E1）：只读采集网卡协商状态、错误计数与 carrier 变化历史。
//!
//! 数据口径：
//! - `/sys/class/net/<if>/` 是权威来源：operstate、carrier、speed、duplex、mtu、
//!   ifindex、type、statistics、carrier_changes 全部按文件真实值读取；缺失返回 `null`，
//!   不把缺失伪装成 0。
//! - `ethtool` 只补 sysfs 拿不到的协商速率/双工与 `-S` 里的 CRC/详细错误计数。
//!   220 当前没有安装 ethtool，接口仍返回 sysfs 值，并在 `ethtool.reason` 与
//!   `interfaces[].notes` 写明降级原因。
//! - carrier 变化历史由后台轮询写入 `LAND_HOME_PATH/link-diagnostics/history.json`。
//!   轮询间隔内多次翻转只记一条观察事件，`carrier_changes` 仍保留内核累计值；
//!   时间戳是“观察到变化”的时间，不是内核精确中断时间。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::error::LandscapeApiResult;

const SYSFS_NET: &str = "/sys/class/net";
const HISTORY_DIR: &str = "link-diagnostics";
const HISTORY_FILE: &str = "history.json";
const POLL_SECS: u64 = 15;
const MAX_EVENTS: usize = 300;

static ETHTOOL_VERSION: OnceLock<Option<String>> = OnceLock::new();

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct EthtoolStatus {
    /// 本机是否能执行 `ethtool --version`。
    pub available: bool,
    pub version: Option<String>,
    /// 不可用时的降级说明；可用时为 `null`。
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct LinkCounters {
    pub rx_bytes: Option<u64>,
    pub tx_bytes: Option<u64>,
    pub rx_packets: Option<u64>,
    pub tx_packets: Option<u64>,
    pub rx_errors: Option<u64>,
    pub tx_errors: Option<u64>,
    pub rx_dropped: Option<u64>,
    pub tx_dropped: Option<u64>,
    pub collisions: Option<u64>,
    pub carrier_changes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct LinkStatEntry {
    pub name: String,
    pub value: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct LinkInterface {
    pub name: String,
    pub kind: String,
    pub physical: bool,
    pub ifindex: Option<u64>,
    pub iface_type: Option<u64>,
    pub mac: Option<String>,
    pub operstate: Option<String>,
    pub carrier: Option<bool>,
    pub mtu: Option<u64>,
    pub driver: Option<String>,
    pub bus_address: Option<String>,
    pub speed_mbps: Option<u32>,
    pub duplex: Option<String>,
    pub auto_negotiation: Option<bool>,
    pub link_detected: Option<bool>,
    /// 字段来源：`sysfs` / `ethtool`；拿不到时为 `null`。
    pub speed_source: Option<String>,
    pub duplex_source: Option<String>,
    pub link_detected_source: Option<String>,
    pub crc_errors: Option<u64>,
    pub crc_source: Option<String>,
    pub stats: LinkCounters,
    /// 只保留错误/丢包/CRC 等诊断项，不返回整张网卡私有统计。
    pub ethtool_stats: Vec<LinkStatEntry>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct LinkCarrierEvent {
    /// 观察到变化的时间（Unix 秒）。轮询间隔内的多次翻转会合并成一条。
    pub at: u64,
    pub iface: String,
    /// `up` / `down` / `changed`（计数增长但轮询时 carrier 未变）。
    pub transition: String,
    pub carrier: Option<bool>,
    pub carrier_changes: Option<u64>,
    pub speed_mbps: Option<u32>,
    pub duplex: Option<String>,
    pub rx_errors: Option<u64>,
    pub tx_errors: Option<u64>,
    pub rx_dropped: Option<u64>,
    pub tx_dropped: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct LinkMonitorStatus {
    /// 后台轮询最近一次成功/失败的时间（Unix 秒）。
    pub last_poll_at: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct LinkDiagnosticsSnapshot {
    /// `/sys/class/net` 是否可读；不可读时接口列表为空并带 `read_error`。
    pub available: bool,
    pub collected_at: u64,
    pub ethtool: EthtoolStatus,
    pub interfaces: Vec<LinkInterface>,
    pub history: Vec<LinkCarrierEvent>,
    pub monitor: LinkMonitorStatus,
    pub history_path: String,
    pub read_error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct LinkHistoryFile {
    version: u32,
    tracked: BTreeMap<String, TrackedLink>,
    events: Vec<LinkCarrierEvent>,
    last_poll_at: Option<u64>,
    last_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct TrackedLink {
    carrier: Option<bool>,
    carrier_changes: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct LinkDiagService {
    path: PathBuf,
    inner: Arc<Mutex<LinkHistoryFile>>,
}

impl LinkDiagService {
    pub(crate) fn new(home_path: PathBuf) -> Self {
        let path = home_path.join(HISTORY_DIR).join(HISTORY_FILE);
        let (mut file, load_error) = load_history(&path);
        if let Some(reason) = load_error {
            file.last_error = Some(reason);
        }
        let service = Self { path, inner: Arc::new(Mutex::new(file)) };

        let worker = service.clone();
        tokio::spawn(async move {
            loop {
                worker.poll_once().await;
                tokio::time::sleep(Duration::from_secs(POLL_SECS)).await;
            }
        });
        service
    }

    async fn poll_once(&self) {
        let (available, interfaces, read_error) =
            tokio::task::spawn_blocking(|| sample_root(Path::new(SYSFS_NET), false))
                .await
                .unwrap_or((false, Vec::new(), Some("采集任务异常退出".to_string())));

        let now = now_secs();
        let mut inner = self.inner.lock().await;
        let mut dirty = inner.last_poll_at.is_none() || inner.version == 0;

        // 先按上一轮状态判断变化，再覆盖本轮快照；同一轮多个接口互不影响。
        for iface in &interfaces {
            if let Some(transition) = inner.tracked.get(&iface.name).and_then(|prev| {
                detect_transition(
                    prev.carrier,
                    iface.carrier,
                    prev.carrier_changes,
                    iface.stats.carrier_changes,
                )
            }) {
                inner.events.push(LinkCarrierEvent {
                    at: now,
                    iface: iface.name.clone(),
                    transition: transition.to_string(),
                    carrier: iface.carrier,
                    carrier_changes: iface.stats.carrier_changes,
                    speed_mbps: iface.speed_mbps,
                    duplex: iface.duplex.clone(),
                    rx_errors: iface.stats.rx_errors,
                    tx_errors: iface.stats.tx_errors,
                    rx_dropped: iface.stats.rx_dropped,
                    tx_dropped: iface.stats.tx_dropped,
                });
                dirty = true;
            }
        }

        let mut next_tracked = BTreeMap::new();
        for iface in &interfaces {
            let tracked = TrackedLink {
                carrier: iface.carrier,
                carrier_changes: iface.stats.carrier_changes,
            };
            let changed = inner
                .tracked
                .get(&iface.name)
                .map(|prev| {
                    prev.carrier != tracked.carrier
                        || prev.carrier_changes != tracked.carrier_changes
                })
                .unwrap_or(false);
            if changed {
                dirty = true;
            }
            next_tracked.insert(iface.name.clone(), tracked);
        }
        // 网卡消失/新增也算状态变化；历史里保留已发生的事件，不清 tracked 以外的记录。
        if inner.tracked != next_tracked {
            dirty = true;
        }
        inner.tracked = next_tracked;

        if inner.events.len() > MAX_EVENTS {
            let drop = inner.events.len() - MAX_EVENTS;
            inner.events.drain(0..drop);
            dirty = true;
        }

        if inner.last_error != read_error {
            inner.last_error = read_error;
            dirty = true;
        }
        if !available && inner.last_error.is_none() {
            inner.last_error = Some(format!("{SYSFS_NET} 不可读"));
            dirty = true;
        }
        inner.last_poll_at = Some(now);
        inner.version = 1;

        if dirty && let Err(e) = write_history(&self.path, &inner) {
            inner.last_error = Some(e);
        }
    }

    async fn snapshot(&self) -> LinkDiagnosticsSnapshot {
        let (available, interfaces, read_error) =
            tokio::task::spawn_blocking(|| sample_root(Path::new(SYSFS_NET), true))
                .await
                .unwrap_or((false, Vec::new(), Some("采集任务异常退出".to_string())));

        let inner = self.inner.lock().await;
        LinkDiagnosticsSnapshot {
            available,
            collected_at: now_secs(),
            ethtool: ethtool_status(),
            interfaces,
            history: inner.events.clone(),
            monitor: LinkMonitorStatus {
                last_poll_at: inner.last_poll_at,
                last_error: inner.last_error.clone(),
            },
            history_path: self.path.to_string_lossy().to_string(),
            read_error,
        }
    }
}

#[utoipa::path(
    get,
    path = "/link-diagnostics",
    tag = "System Config",
    operation_id = "get_link_diagnostics",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<LinkDiagnosticsSnapshot>)))
)]
pub async fn get_link_diagnostics(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<LinkDiagnosticsSnapshot> {
    LandscapeApiResp::success(app.link_diag.snapshot().await)
}

pub fn get_link_diag_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(get_link_diagnostics))
}

fn sample_root(root: &Path, with_ethtool: bool) -> (bool, Vec<LinkInterface>, Option<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return (false, Vec::new(), Some(format!("读取 {} 失败", root.display())));
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        out.push(read_interface(&entry.path(), &name, with_ethtool));
    }
    out.sort_by_key(|i| i.name.clone());
    (true, out, None)
}

fn read_interface(dir: &Path, name: &str, with_ethtool: bool) -> LinkInterface {
    let device = dir.join("device");
    let physical = fs::symlink_metadata(&device).is_ok();
    let iface_type = read_u64(dir.join("type"));
    let kind = if physical {
        "physical"
    } else if iface_type == Some(772) {
        "loopback"
    } else {
        "virtual"
    };

    let mut notes = Vec::new();
    let sysfs_speed = read_string(dir.join("speed")).and_then(|v| parse_speed(&v));
    let sysfs_duplex = read_string(dir.join("duplex")).and_then(|v| parse_duplex(&v));
    let mut speed_mbps = sysfs_speed;
    let mut duplex = sysfs_duplex.clone();
    let mut speed_source = sysfs_speed.map(|_| "sysfs".to_string());
    let mut duplex_source = sysfs_duplex.map(|_| "sysfs".to_string());
    let carrier = read_bool(dir.join("carrier"));
    let mut link_detected = carrier;
    let mut link_detected_source = carrier.map(|_| "sysfs".to_string());
    let mut auto_negotiation = None;

    let mut ethtool_stats = Vec::new();
    let mut crc_errors = None;
    let mut crc_source = None;

    // lo 没有物理链路，ethtool 对它的输出也没有诊断价值；其余接口尽量尝试。
    let can_ethtool = with_ethtool && iface_type != Some(772);
    if can_ethtool {
        match run_ethtool(&[name]) {
            Ok(text) => {
                let settings = parse_ethtool_settings(&text);
                if let Some(v) = settings.speed_mbps {
                    speed_mbps = Some(v);
                    speed_source = Some("ethtool".to_string());
                }
                if let Some(v) = settings.duplex {
                    duplex = Some(v);
                    duplex_source = Some("ethtool".to_string());
                }
                if let Some(v) = settings.link_detected {
                    link_detected = Some(v);
                    link_detected_source = Some("ethtool".to_string());
                }
                auto_negotiation = settings.auto_negotiation;
            }
            Err(e) => notes.push(format!("ethtool {name} 失败：{e}")),
        }

        match run_ethtool(&["-S", name]) {
            Ok(text) => {
                let stats = parse_ethtool_stats(&text);
                if let Some(v) = stats
                    .iter()
                    .find(|s| s.name == "rx_crc_errors" || s.name == "crc_errors")
                    .map(|s| s.value)
                {
                    crc_errors = Some(v);
                    crc_source = Some("ethtool".to_string());
                } else if !stats.is_empty() {
                    notes.push(format!("ethtool -S {name} 未找到 CRC 计数"));
                }
                ethtool_stats = stats;
            }
            Err(e) => notes.push(format!("ethtool -S {name} 失败：{e}")),
        }
    } else if !with_ethtool && (speed_mbps.is_none() || duplex.is_none()) {
        notes.push("ethtool 不可用：协商速率/双工仅取 sysfs，当前缺失".to_string());
    }

    let bus_address = read_string(device.join("uevent")).and_then(|text| {
        text.lines().find_map(|line| line.strip_prefix("PCI_SLOT_NAME=").map(str::to_string))
    });
    let driver = fs::read_link(device.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|v| v.to_string_lossy().to_string()));

    LinkInterface {
        name: name.to_string(),
        kind: kind.to_string(),
        physical,
        ifindex: read_u64(dir.join("ifindex")),
        iface_type,
        mac: read_string(dir.join("address")),
        operstate: read_string(dir.join("operstate")).map(|v| v.to_ascii_lowercase()),
        carrier,
        mtu: read_u64(dir.join("mtu")),
        driver,
        bus_address,
        speed_mbps,
        duplex,
        auto_negotiation,
        link_detected,
        speed_source,
        duplex_source,
        link_detected_source,
        crc_errors,
        crc_source,
        stats: LinkCounters {
            rx_bytes: read_u64(dir.join("statistics/rx_bytes")),
            tx_bytes: read_u64(dir.join("statistics/tx_bytes")),
            rx_packets: read_u64(dir.join("statistics/rx_packets")),
            tx_packets: read_u64(dir.join("statistics/tx_packets")),
            rx_errors: read_u64(dir.join("statistics/rx_errors")),
            tx_errors: read_u64(dir.join("statistics/tx_errors")),
            rx_dropped: read_u64(dir.join("statistics/rx_dropped")),
            tx_dropped: read_u64(dir.join("statistics/tx_dropped")),
            collisions: read_u64(dir.join("statistics/collisions")),
            carrier_changes: read_u64(dir.join("carrier_changes"))
                .or_else(|| read_u64(dir.join("statistics/carrier_changes"))),
        },
        ethtool_stats,
        notes,
    }
}

fn read_string(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn read_u64(path: impl AsRef<Path>) -> Option<u64> {
    read_string(path).and_then(|v| v.parse::<u64>().ok())
}

fn read_bool(path: impl AsRef<Path>) -> Option<bool> {
    read_u64(path).map(|v| v != 0)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn ethtool_version() -> Option<String> {
    ETHTOOL_VERSION
        .get_or_init(|| {
            Command::new("ethtool")
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|v| !v.is_empty())
        })
        .clone()
}

fn ethtool_status() -> EthtoolStatus {
    let version = ethtool_version();
    let available = version.is_some();
    EthtoolStatus {
        available,
        version,
        reason: (!available).then(|| {
            "未找到 ethtool：CRC/详细错误计数不可读；sysfs speed 为 -1 或 duplex=unknown 的接口无法补齐协商速率/双工"
                .to_string()
        }),
    }
}

fn run_ethtool(args: &[&str]) -> Result<String, String> {
    let output = Command::new("ethtool")
        .args(args)
        .output()
        .map_err(|e| format!("无法执行 ethtool：{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("ethtool 退出码 {}", output.status.code().unwrap_or(-1))
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[derive(Clone, Debug, Default, PartialEq)]
struct EthtoolSettings {
    speed_mbps: Option<u32>,
    duplex: Option<String>,
    auto_negotiation: Option<bool>,
    link_detected: Option<bool>,
}

fn parse_ethtool_settings(text: &str) -> EthtoolSettings {
    let mut fields = BTreeMap::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        fields.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    EthtoolSettings {
        speed_mbps: fields.get("speed").and_then(|v| parse_speed(v)),
        duplex: fields.get("duplex").and_then(|v| parse_duplex(v)),
        auto_negotiation: fields.get("auto-negotiation").map(|v| v.eq_ignore_ascii_case("on")),
        link_detected: fields.get("link detected").map(|v| v.eq_ignore_ascii_case("yes")),
    }
}

fn parse_ethtool_stats(text: &str) -> Vec<LinkStatEntry> {
    let mut stats = BTreeMap::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let Some(value) = value.trim().parse::<u64>().ok() else {
            continue;
        };
        if is_diagnostic_stat(key) {
            stats.insert(key.to_string(), value);
        }
    }
    stats.into_iter().map(|(name, value)| LinkStatEntry { name, value }).collect()
}

fn is_diagnostic_stat(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let prefixed = lower.starts_with("rx_") || lower.starts_with("tx_");
    lower == "collisions"
        || lower.contains("collision")
        || (prefixed
            && [
                "crc",
                "error",
                "drop",
                "missed",
                "over",
                "length",
                "frame",
                "fifo",
                "aborted",
                "carrier",
                "heartbeat",
                "window",
                "no_buffer",
            ]
            .iter()
            .any(|needle| lower.contains(needle)))
}

fn parse_speed(raw: &str) -> Option<u32> {
    let value = raw.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("unknown")
        || value.eq_ignore_ascii_case("unknown!")
    {
        return None;
    }
    if let Ok(n) = value.parse::<i64>() {
        return (n > 0).then_some(n as u32);
    }
    let lower = value.to_ascii_lowercase();
    let (number, multiplier) = if let Some(v) = lower.strip_suffix("mb/s") {
        (v.trim(), 1.0)
    } else if let Some(v) = lower.strip_suffix("gb/s") {
        (v.trim(), 1000.0)
    } else {
        (lower.as_str(), 1.0)
    };
    number
        .parse::<f64>()
        .ok()
        .filter(|n| *n > 0.0)
        .map(|n| (n * multiplier).round() as u32)
        .filter(|n| *n > 0)
}

fn parse_duplex(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    (value == "full" || value == "half").then_some(value)
}

fn detect_transition(
    previous: Option<bool>,
    current: Option<bool>,
    previous_changes: Option<u64>,
    current_changes: Option<u64>,
) -> Option<&'static str> {
    let previous = previous?;
    let current = current?;
    if previous == current {
        return match (previous_changes, current_changes) {
            (Some(before), Some(after)) if after > before => Some("changed"),
            _ => None,
        };
    }
    Some(if current { "up" } else { "down" })
}

fn history_dir(path: &Path) -> PathBuf {
    path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

fn load_history(path: &Path) -> (LinkHistoryFile, Option<String>) {
    if !path.exists() {
        return (LinkHistoryFile::default(), None);
    }
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<LinkHistoryFile>(&raw) {
            Ok(mut file) => {
                if file.events.len() > MAX_EVENTS {
                    let drop = file.events.len() - MAX_EVENTS;
                    file.events.drain(0..drop);
                }
                file.version = 1;
                (file, None)
            }
            Err(e) => (LinkHistoryFile::default(), Some(format!("carrier 历史解析失败：{e}"))),
        },
        Err(e) => (LinkHistoryFile::default(), Some(format!("读取 carrier 历史失败：{e}"))),
    }
}

fn write_history(path: &Path, file: &LinkHistoryFile) -> Result<(), String> {
    let dir = history_dir(path);
    fs::create_dir_all(&dir).map_err(|e| format!("创建 carrier 历史目录失败：{e}"))?;
    set_mode(&dir, 0o700);
    let body =
        serde_json::to_vec_pretty(file).map_err(|e| format!("序列化 carrier 历史失败：{e}"))?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)
        .map_err(|e| format!("创建 carrier 历史临时文件失败：{e}"))?;
    std::io::Write::write_all(&mut temp, &body)
        .map_err(|e| format!("写入 carrier 历史失败：{e}"))?;
    temp.as_file().sync_all().map_err(|e| format!("同步 carrier 历史失败：{e}"))?;
    temp.persist(path).map_err(|e| format!("替换 carrier 历史失败：{}", e.error))?;
    set_mode(path, 0o600);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, value: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }

    fn fixture_iface(root: &Path, name: &str) -> PathBuf {
        let dir = root.join("net").join(name);
        write(&dir.join("operstate"), "up\n");
        write(&dir.join("carrier"), "1\n");
        write(&dir.join("speed"), "1000\n");
        write(&dir.join("duplex"), "Full\n");
        write(&dir.join("mtu"), "1500\n");
        write(&dir.join("ifindex"), "2\n");
        write(&dir.join("type"), "1\n");
        write(&dir.join("carrier_changes"), "7\n");
        write(&dir.join("statistics/rx_bytes"), "123\n");
        write(&dir.join("statistics/tx_bytes"), "456\n");
        write(&dir.join("statistics/rx_errors"), "2\n");
        write(&dir.join("statistics/tx_dropped"), "3\n");
        dir
    }

    #[test]
    fn sysfs_values_are_read_without_fake_zeros() {
        let temp = tempfile::tempdir().unwrap();
        fixture_iface(temp.path(), "ens18");

        let (available, interfaces, error) = sample_root(&temp.path().join("net"), false);
        assert!(available);
        assert!(error.is_none());
        let iface = &interfaces[0];
        assert_eq!(iface.name, "ens18");
        assert_eq!(iface.speed_mbps, Some(1000));
        assert_eq!(iface.duplex.as_deref(), Some("full"));
        assert_eq!(iface.carrier, Some(true));
        assert_eq!(iface.stats.rx_bytes, Some(123));
        assert_eq!(iface.stats.tx_bytes, Some(456));
        assert_eq!(iface.stats.rx_errors, Some(2));
        assert_eq!(iface.stats.tx_dropped, Some(3));
        assert_eq!(iface.stats.carrier_changes, Some(7));
        assert_eq!(iface.crc_errors, None);
    }

    #[test]
    fn missing_sysfs_fields_remain_null() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("net/eth0");
        write(&dir.join("operstate"), "down\n");
        write(&dir.join("speed"), "-1\n");
        write(&dir.join("duplex"), "unknown\n");

        let (_, interfaces, _) = sample_root(&temp.path().join("net"), false);
        let iface = &interfaces[0];
        assert_eq!(iface.speed_mbps, None);
        assert_eq!(iface.duplex, None);
        assert_eq!(iface.stats.rx_bytes, None);
        assert_eq!(iface.crc_errors, None);
        assert_eq!(iface.carrier, None);
        assert!(iface.notes.iter().any(|n| n.contains("ethtool 不可用")));
    }

    #[test]
    fn parses_ethtool_settings() {
        let text = "Settings for ens18:\n\
                    \tSpeed: 1000Mb/s\n\
                    \tDuplex: Full\n\
                    \tAuto-negotiation: on\n\
                    \tLink detected: yes\n";
        let settings = parse_ethtool_settings(text);
        assert_eq!(settings.speed_mbps, Some(1000));
        assert_eq!(settings.duplex.as_deref(), Some("full"));
        assert_eq!(settings.auto_negotiation, Some(true));
        assert_eq!(settings.link_detected, Some(true));
    }

    #[test]
    fn parses_ethtool_stats_and_crc() {
        let text = "NIC statistics:\n\
                    \t     rx_crc_errors: 4\n\
                    \t     rx_errors: 9\n\
                    \t     tx_dropped: 2\n\
                    \t     rx_bytes: 123456\n\
                    \t     tx_queue_0_collisions: 1\n";
        let stats = parse_ethtool_stats(text);
        assert!(stats.iter().any(|s| s.name == "rx_crc_errors" && s.value == 4));
        assert!(stats.iter().any(|s| s.name == "rx_errors" && s.value == 9));
        assert!(stats.iter().any(|s| s.name == "tx_dropped" && s.value == 2));
        assert!(stats.iter().any(|s| s.name == "tx_queue_0_collisions" && s.value == 1));
        assert!(!stats.iter().any(|s| s.name == "rx_bytes"));
    }

    #[test]
    fn detects_carrier_transitions_and_flaps() {
        assert_eq!(detect_transition(Some(false), Some(true), Some(1), Some(2)), Some("up"));
        assert_eq!(detect_transition(Some(true), Some(false), Some(2), Some(3)), Some("down"));
        assert_eq!(detect_transition(Some(true), Some(true), Some(3), Some(5)), Some("changed"));
        assert_eq!(detect_transition(Some(true), Some(true), Some(5), Some(5)), None);
        assert_eq!(detect_transition(None, Some(true), None, Some(1)), None);
    }
}
