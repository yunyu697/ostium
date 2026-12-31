//! UPS 与磁盘健康：读 NUT 状态、读 SMART 属性与阈值告警。
//!
//! 判断标准只有一条：**设备真实说了什么就报什么**。`upsc` / `smartctl` 不存在、
//! 服务连不上、磁盘不具备 SMART 能力时，一律 `available=false` 并把原始原因带出来，
//! 不补 0、不伪造「在线 / 正常」。220 是无 UPS、无真实 SMART 的虚拟机，本模块在
//! 那台机器上的正确输出就是「未安装 / 设备不具备 SMART」，而不是一张绿色卡片。
//!
//! 配置落 `LAND_HOME_PATH/power_health.json`，事件落 `power_health_events.json`
//! （目录 0700、文件 0600、原子替换，最多 200 条）。

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "power_health.json";
const EVENTS_FILE: &str = "power_health_events.json";
const EVENT_MAX: usize = 200;
const EVENT_VIEW: usize = 50;
const DEFAULT_INTERVAL_SECS: u64 = 60;
const UPS_TIMEOUT_SECS: u64 = 8;
const SMART_TIMEOUT_SECS: u64 = 20;

/// UPS 状态在界面上只允许四态，避免同一个电池状态在各处叫不同名字。
const UPS_STATE_ONLINE: &str = "online";
const UPS_STATE_ON_BATTERY: &str = "on_battery";
const UPS_STATE_LOW_BATTERY: &str = "low_battery";
const UPS_STATE_UNAVAILABLE: &str = "unavailable";

static STORE: Lazy<Mutex<Store>> = Lazy::new(|| {
    let config = load_config();
    let events = load_events();
    Mutex::new(Store {
        config,
        events,
        ups: UpsView::unavailable(None, "尚未采集"),
        disk: DiskView::unavailable(None, "尚未采集"),
        disks: Vec::new(),
        updated_at: None,
        last_ups_state: None,
        last_disk_state: None,
    })
});
static PROBE_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct PowerHealthConfig {
    /// 总开关：关掉后后台只休眠，手动刷新仍然可用。
    pub enabled: bool,
    pub interval_secs: u64,
    pub ups_enabled: bool,
    /// `upsc` 的 UPS 名（NUT 里的 `ups` 段名），空串按 NUT 默认的 `ups` 处理。
    pub ups_name: String,
    pub disk_enabled: bool,
    /// 目标块设备名（如 `sda`，不带 `/dev/`）；空串表示自动选第一块非虚拟设备。
    pub disk_device: String,
    pub smart_temp_max_c: u32,
    pub smart_reallocated_max: u64,
    pub smart_pending_max: u64,
    pub smart_uncorrectable_max: u64,
}

impl Default for PowerHealthConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_secs: DEFAULT_INTERVAL_SECS,
            ups_enabled: true,
            ups_name: String::new(),
            disk_enabled: true,
            disk_device: String::new(),
            smart_temp_max_c: 55,
            smart_reallocated_max: 0,
            smart_pending_max: 0,
            smart_uncorrectable_max: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct PowerHealthEvent {
    /// 单调递增序号，落盘保留；告警中心按它做增量游标，避免同一 ts 的多条事件被吞。
    #[serde(default)]
    pub seq: u64,
    pub ts: u64,
    /// `ups` / `disk`
    pub target: String,
    /// 机器可读的事件类型，如 `ups_on_battery`、`smart_warn`。
    pub kind: String,
    /// `info` / `warning` / `critical` / `recovered`
    pub level: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct UpsView {
    /// `upsc` 是否存在且读到了数据；任何一步失败都为 false。
    pub available: bool,
    pub tool_present: bool,
    pub reason: Option<String>,
    pub name: String,
    pub state: String,
    /// `ups.status` 的原始词表（`OL` / `OB` / `LB` / `CHRG` …），按出现顺序去重。
    pub status_flags: Vec<String>,
    pub on_battery: bool,
    pub low_battery: bool,
    pub charge_pct: Option<f32>,
    pub runtime_secs: Option<u32>,
    pub load_pct: Option<f32>,
    pub input_voltage: Option<f32>,
    pub battery_voltage: Option<f32>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub status_text: Option<String>,
}

impl UpsView {
    fn unavailable(tool_present: Option<bool>, reason: &str) -> Self {
        Self {
            available: false,
            tool_present: tool_present.unwrap_or(false),
            reason: Some(reason.to_string()),
            name: String::new(),
            state: UPS_STATE_UNAVAILABLE.to_string(),
            status_flags: Vec::new(),
            on_battery: false,
            low_battery: false,
            charge_pct: None,
            runtime_secs: None,
            load_pct: None,
            input_voltage: None,
            battery_voltage: None,
            manufacturer: None,
            model: None,
            status_text: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct DiskView {
    /// `smartctl` 是否存在且给出了可解析的健康结论；不具备 SMART 能力时为 false。
    pub available: bool,
    pub tool_present: bool,
    pub reason: Option<String>,
    pub device: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub size_bytes: Option<u64>,
    /// `smartctl` 是否声明该设备支持 SMART；未知为 null。
    pub smart_supported: Option<bool>,
    pub health_passed: Option<bool>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub uncorrectable_sectors: Option<u64>,
    /// 命中阈值的可读原因，空表示未告警。
    pub warn_reasons: Vec<String>,
    pub state: String,
}

impl DiskView {
    fn unavailable(tool_present: Option<bool>, reason: &str) -> Self {
        Self {
            available: false,
            tool_present: tool_present.unwrap_or(false),
            reason: Some(reason.to_string()),
            device: String::new(),
            model: None,
            serial: None,
            size_bytes: None,
            smart_supported: None,
            health_passed: None,
            temperature_c: None,
            power_on_hours: None,
            reallocated_sectors: None,
            pending_sectors: None,
            uncorrectable_sectors: None,
            warn_reasons: Vec::new(),
            state: "unavailable".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct DiskSummary {
    pub name: String,
    pub model: Option<String>,
    pub size_bytes: Option<u64>,
    pub rotational: Option<bool>,
    pub removable: Option<bool>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct PowerHealthSnapshot {
    pub config: PowerHealthConfig,
    pub ups: UpsView,
    pub disk: DiskView,
    pub disks: Vec<DiskSummary>,
    pub events: Vec<PowerHealthEvent>,
    pub updated_at: Option<u64>,
    /// 本机是否能执行 `upsc`（NUT 客户端）；只说明工具在不在，不代表 UPS 在线。
    pub upsc_present: bool,
    /// 本机是否能执行 `smartctl`。
    pub smartctl_present: bool,
}

#[derive(Default)]
struct Store {
    config: PowerHealthConfig,
    events: Vec<PowerHealthEvent>,
    ups: UpsView,
    disk: DiskView,
    disks: Vec<DiskSummary>,
    updated_at: Option<u64>,
    last_ups_state: Option<String>,
    last_disk_state: Option<String>,
}

impl Default for UpsView {
    fn default() -> Self {
        UpsView::unavailable(None, "尚未采集")
    }
}

impl Default for DiskView {
    fn default() -> Self {
        DiskView::unavailable(None, "尚未采集")
    }
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn events_path() -> PathBuf {
    LAND_HOME_PATH.join(EVENTS_FILE)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_config() -> PowerHealthConfig {
    let Ok(raw) = fs::read_to_string(config_path()) else {
        return PowerHealthConfig::default();
    };
    let mut config: PowerHealthConfig = serde_json::from_str(&raw).unwrap_or_default();
    config.interval_secs = config.interval_secs.clamp(30, 3600);
    config.smart_temp_max_c = config.smart_temp_max_c.clamp(30, 90);
    config
}

/// 供告警中心只读复用：同一份落盘事件，不重复探测、不改状态。
pub(crate) fn load_events() -> Vec<PowerHealthEvent> {
    let Ok(raw) = fs::read_to_string(events_path()) else {
        return Vec::new();
    };
    let mut events: Vec<PowerHealthEvent> = serde_json::from_str(&raw).unwrap_or_default();
    if events.len() > EVENT_MAX {
        events.drain(..events.len() - EVENT_MAX);
    }
    events
}

async fn persist_json<T: Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
    let Some(dir) = path.parent() else {
        return Err("配置路径没有父目录".into());
    };
    tokio::fs::create_dir_all(dir).await.map_err(|error| format!("创建配置目录失败：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| format!("序列化失败：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    use tokio::io::AsyncWriteExt;
    let mut handle =
        options.open(&tmp).await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    handle.write_all(&bytes).await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    handle.flush().await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    drop(handle);
    tokio::fs::rename(&tmp, path).await.map_err(|error| format!("替换文件失败：{error}"))
}

fn validate_config(input: PowerHealthConfig) -> Result<PowerHealthConfig, String> {
    let mut config = input;
    if !(30..=3600).contains(&config.interval_secs) {
        return Err("采集间隔须在 30–3600 秒之间".into());
    }
    if !(30..=90).contains(&config.smart_temp_max_c) {
        return Err("磁盘温度上限须在 30–90 ℃ 之间".into());
    }
    if config.smart_reallocated_max > 1000
        || config.smart_pending_max > 1000
        || config.smart_uncorrectable_max > 1000
    {
        return Err("SMART 计数阈值不得超过 1000".into());
    }
    config.ups_name = config.ups_name.trim().to_string();
    if config.ups_name.len() > 64 {
        return Err("UPS 名称不得超过 64 个字符".into());
    }
    if !config
        .ups_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | ':'))
    {
        return Err("UPS 名称只允许字母、数字与 - _ . @ :".into());
    }
    config.disk_device = config.disk_device.trim().trim_start_matches("/dev/").to_string();
    if config.disk_device.len() > 32
        || !config.disk_device.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("磁盘设备名只允许字母、数字与 - _".into());
    }
    Ok(config)
}

// ---------------------------------------------------------------- 解析

/// `upsc <name>` 的输出是 `key: value` 行；解析成键值表，重复键以后出现的为准。
pub(crate) fn parse_upsc(out: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for line in out.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        map.insert(key.trim().to_string(), value.trim().to_string());
    }
    map
}

/// 把 `ups.status` 拆成词表并去重，保持 NUT 给出的顺序。
pub(crate) fn parse_ups_flags(raw: &str) -> Vec<String> {
    let mut flags: Vec<String> = Vec::new();
    for token in raw.split_whitespace() {
        let token = token.trim().to_ascii_uppercase();
        if !token.is_empty() && !flags.contains(&token) {
            flags.push(token);
        }
    }
    flags
}

/// 由词表推导四态：`LB` 优先于 `OB`，都没有 `OB` 就是市电在线。
pub(crate) fn classify_ups_flags(flags: &[String]) -> &'static str {
    if flags.iter().any(|flag| flag == "LB") {
        UPS_STATE_LOW_BATTERY
    } else if flags.iter().any(|flag| flag == "OB") {
        UPS_STATE_ON_BATTERY
    } else {
        UPS_STATE_ONLINE
    }
}

fn ups_num(map: &std::collections::BTreeMap<String, String>, key: &str) -> Option<f64> {
    map.get(key).and_then(|value| value.trim().parse::<f64>().ok())
}

/// 从 `upsc` 键值表拼出视图；`available` 只由「有没有 `ups.status`」决定。
pub(crate) fn ups_view_from_map(
    map: &std::collections::BTreeMap<String, String>,
    name: &str,
) -> UpsView {
    let Some(status_raw) = map.get("ups.status") else {
        return UpsView::unavailable(Some(true), "upsc 没有返回 ups.status，可能没有连接 UPS");
    };
    let flags = parse_ups_flags(status_raw);
    let state = classify_ups_flags(&flags);
    UpsView {
        available: true,
        tool_present: true,
        reason: None,
        name: name.to_string(),
        state: state.to_string(),
        on_battery: flags.iter().any(|flag| flag == "OB"),
        low_battery: flags.iter().any(|flag| flag == "LB"),
        status_flags: flags,
        charge_pct: ups_num(map, "battery.charge").map(|value| value as f32),
        runtime_secs: ups_num(map, "battery.runtime").map(|value| value.max(0.0) as u32),
        load_pct: ups_num(map, "ups.load").map(|value| value as f32),
        input_voltage: ups_num(map, "input.voltage").map(|value| value as f32),
        battery_voltage: ups_num(map, "battery.voltage").map(|value| value as f32),
        manufacturer: map.get("ups.mfr").cloned().filter(|value| !value.is_empty()),
        model: map.get("ups.model").cloned().filter(|value| !value.is_empty()),
        status_text: map.get("ups.status").cloned(),
    }
}

/// `smartctl -j` 的相关字段；只认 JSON，文本解析会随版本漂移。
#[derive(Debug, Default, PartialEq)]
pub(crate) struct SmartRaw {
    pub model: Option<String>,
    pub serial: Option<String>,
    pub smart_supported: Option<bool>,
    pub health_passed: Option<bool>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub uncorrectable_sectors: Option<u64>,
    /// `smartctl.messages[]` 里的可读原因，用于把「设备不具备 SMART」如实带到界面。
    pub messages: Vec<String>,
}

fn u64_at(value: &serde_json::Value, path: &[&str]) -> Option<u64> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    current.as_u64().or_else(|| current.as_i64().map(|raw| raw.max(0) as u64))
}

fn i64_at(value: &serde_json::Value, path: &[&str]) -> Option<i64> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    current.as_i64()
}

fn str_at(value: &serde_json::Value, path: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    current.as_str().map(|raw| raw.trim().to_string()).filter(|raw| !raw.is_empty())
}

/// 解析 `smartctl -j -H -A -i` 的输出。缺字段就是 `None`，不拿 0 顶替。
pub(crate) fn parse_smartctl_json(raw: &str) -> Result<SmartRaw, String> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| format!("smartctl 输出不是合法 JSON：{error}"))?;
    let mut out = SmartRaw {
        model: str_at(&value, &["model_name"]).or_else(|| str_at(&value, &["scsi_model_name"])),
        serial: str_at(&value, &["serial_number"]),
        smart_supported: value
            .get("smart_support")
            .and_then(|node| node.get("available"))
            .and_then(|node| node.as_bool()),
        health_passed: value
            .get("smart_status")
            .and_then(|node| node.get("passed"))
            .and_then(|node| node.as_bool()),
        temperature_c: i64_at(&value, &["temperature", "current"]),
        power_on_hours: u64_at(&value, &["power_on_time", "hours"]),
        ..SmartRaw::default()
    };
    if let Some(table) = value
        .get("ata_smart_attributes")
        .and_then(|node| node.get("table"))
        .and_then(|node| node.as_array())
    {
        for row in table {
            let Some(id) = row.get("id").and_then(|node| node.as_u64()) else {
                continue;
            };
            let raw_value = row.get("raw").and_then(|node| node.get("value"));
            let number = match id {
                5 => u64_at_value(raw_value),
                197 => u64_at_value(raw_value),
                198 => u64_at_value(raw_value),
                _ => None,
            };
            match id {
                5 => out.reallocated_sectors = number,
                197 => out.pending_sectors = number,
                198 => out.uncorrectable_sectors = number,
                _ => {}
            }
        }
    }
    if let Some(messages) =
        value.get("smartctl").and_then(|node| node.get("messages")).and_then(|node| node.as_array())
    {
        for message in messages {
            if let Some(text) = message.get("string").and_then(|node| node.as_str()) {
                let text = text.trim();
                if !text.is_empty() {
                    out.messages.push(text.to_string());
                }
            }
        }
    }
    // smartctl 明确说这块盘不支持 SMART 时，温度、上电时间、扇区计数都只是占位值
    // （QEMU 假盘就给 temperature.current=0），一律不往外报，免得界面把 0 ℃ 当成真实读数。
    if out.smart_supported == Some(false) {
        out.temperature_c = None;
        out.power_on_hours = None;
        out.reallocated_sectors = None;
        out.pending_sectors = None;
        out.uncorrectable_sectors = None;
        out.health_passed = None;
    }
    Ok(out)
}

/// `raw.value` 在不同 smartctl 版本里可能是数字，也可能是字符串；两种都接住。
fn u64_at_value(node: Option<&serde_json::Value>) -> Option<u64> {
    let node = node?;
    if let Some(number) = node.as_u64() {
        return Some(number);
    }
    if let Some(number) = node.as_i64() {
        return Some(number.max(0) as u64);
    }
    node.as_str().and_then(|text| text.trim().parse::<u64>().ok())
}

/// 阈值判定：只输出人能读懂的原因，界面直接展示。
pub(crate) fn smart_warn_reasons(raw: &SmartRaw, config: &PowerHealthConfig) -> Vec<String> {
    let mut reasons = Vec::new();
    if raw.health_passed == Some(false) {
        reasons.push("SMART 整体健康自检未通过".to_string());
    }
    if let Some(temp) = raw.temperature_c
        && temp >= i64::from(config.smart_temp_max_c)
    {
        reasons.push(format!("温度 {temp} ℃ ≥ 阈值 {} ℃", config.smart_temp_max_c));
    }
    if let Some(value) = raw.reallocated_sectors
        && value > config.smart_reallocated_max
    {
        reasons.push(format!("重映射扇区 {value} > 阈值 {}", config.smart_reallocated_max));
    }
    if let Some(value) = raw.pending_sectors
        && value > config.smart_pending_max
    {
        reasons.push(format!("待重映射扇区 {value} > 阈值 {}", config.smart_pending_max));
    }
    if let Some(value) = raw.uncorrectable_sectors
        && value > config.smart_uncorrectable_max
    {
        reasons.push(format!("不可纠正扇区 {value} > 阈值 {}", config.smart_uncorrectable_max));
    }
    reasons
}

fn disk_state(available: bool, warnings: &[String]) -> String {
    if !available {
        return "unavailable".to_string();
    }
    if warnings.is_empty() { "healthy".to_string() } else { "warn".to_string() }
}

// ---------------------------------------------------------------- 采集

fn sys_u64(path: String) -> Option<u64> {
    fs::read_to_string(path).ok().and_then(|raw| raw.trim().parse::<u64>().ok())
}

/// `/sys/block` 的块设备清单；虚拟与光盘、RAM 盘不进候选，用户不会被 `loop0` 误导。
pub(crate) fn list_disks() -> Vec<DiskSummary> {
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return Vec::new();
    };
    let mut disks = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("loop")
            || name.starts_with("ram")
            || name.starts_with("dm-")
            || name.starts_with("md")
            || name.starts_with("zram")
            || name.starts_with("sr")
        {
            continue;
        }
        let model = fs::read_to_string(format!("/sys/block/{name}/device/model"))
            .ok()
            .map(|raw| raw.trim().to_string())
            .filter(|raw| !raw.is_empty());
        let rotational = fs::read_to_string(format!("/sys/block/{name}/queue/rotational"))
            .ok()
            .and_then(|raw| raw.trim().parse::<u8>().ok())
            .map(|value| value == 1);
        let removable = fs::read_to_string(format!("/sys/block/{name}/removable"))
            .ok()
            .and_then(|raw| raw.trim().parse::<u8>().ok())
            .map(|value| value == 1);
        let size_bytes = sys_u64(format!("/sys/block/{name}/size")).map(|sectors| sectors * 512);
        disks.push(DiskSummary { name, model, size_bytes, rotational, removable });
    }
    disks.sort_by(|left, right| left.name.cmp(&right.name));
    disks
}

fn resolve_ups_name(raw: &str) -> String {
    let name = raw.trim();
    // 空串按 NUT 默认的 ups 段名处理：`upsc` 不接受零参数，传空参只会得到
    // “invalid UPS definition”，那种报错对用户毫无信息量。
    if name.is_empty() { "ups".to_string() } else { name.to_string() }
}

async fn probe_ups(config: &PowerHealthConfig) -> UpsView {
    let resolved = resolve_ups_name(&config.ups_name);
    let mut view = probe_ups_named(config, &resolved).await;
    // 视图里的 name 必须是真正查的那个段名，不能把「留空」原样回给界面。
    view.name = resolved;
    view
}

async fn probe_ups_named(config: &PowerHealthConfig, resolved: &str) -> UpsView {
    if !config.ups_enabled {
        return UpsView::unavailable(None, "未启用 UPS 采集");
    }
    let result = run_timeout("upsc", &[resolved], UPS_TIMEOUT_SECS).await;
    let (code, out, err) = match result {
        Ok(value) => value,
        Err(error) if error.contains("无法执行") || error.contains("No such file") => {
            return UpsView::unavailable(
                Some(false),
                "未安装 NUT 客户端（upsc），无法读取 UPS 状态",
            );
        }
        Err(error) => return UpsView::unavailable(Some(true), &error),
    };
    if out.trim().is_empty() {
        return UpsView::unavailable(Some(true), &ups_failure_reason(code, &err));
    }
    let map = parse_upsc(&out);
    ups_view_from_map(&map, resolved)
}

fn first_line(raw: &str) -> String {
    raw.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("").to_string()
}

fn ups_failure_reason(code: i32, err: &str) -> String {
    if err.trim().is_empty() {
        format!("upsc 退出码 {code}，没有输出")
    } else {
        format!("upsc 失败：{}", first_line(err))
    }
}

/// 退回 SMART 判定：只认真实原因，不具备能力或没有结论时一律不可用。
fn assess_disk(parsed: &SmartRaw, code: i32, out: &str, err: &str) -> (bool, Option<String>) {
    let supported = parsed.smart_supported;
    let available = supported != Some(false) && parsed.health_passed.is_some();
    let reason = if available {
        None
    } else if supported == Some(false) {
        Some(
            parsed
                .messages
                .first()
                .cloned()
                .unwrap_or_else(|| "smartctl 报告该设备不支持 SMART".to_string()),
        )
    } else if out.trim().is_empty() {
        Some(format!("smartctl 退出码 {code}，没有输出：{}", first_line(err)))
    } else {
        Some(format!("smartctl 退出码 {code}：{}", first_line(err)))
    };
    (available, reason)
}

async fn probe_disk(config: &PowerHealthConfig) -> (DiskView, Vec<DiskSummary>) {
    let disks = list_disks();
    if !config.disk_enabled {
        return (DiskView::unavailable(None, "未启用磁盘健康采集"), disks);
    }
    let device = if config.disk_device.trim().is_empty() {
        disks.first().map(|disk| disk.name.clone()).unwrap_or_default()
    } else {
        config.disk_device.trim().to_string()
    };
    if device.is_empty() {
        return (DiskView::unavailable(None, "没有可采集的块设备"), disks);
    }
    let path = format!("/dev/{device}");
    let summary = disks.iter().find(|disk| disk.name == device).cloned();
    let result =
        run_timeout("smartctl", &["-j", "-H", "-A", "-i", &path], SMART_TIMEOUT_SECS).await;
    let (code, out, err) = match result {
        Ok(value) => value,
        Err(error) if error.contains("无法执行") || error.contains("No such file") => {
            let mut view = DiskView::unavailable(
                Some(false),
                "未安装 smartmontools（smartctl），无法读取 SMART 属性",
            );
            view.device = device;
            return (view, disks);
        }
        Err(error) => {
            let mut view = DiskView::unavailable(Some(true), &error);
            view.device = device;
            return (view, disks);
        }
    };
    let parsed = match parse_smartctl_json(&out) {
        Ok(raw) => raw,
        Err(error) => {
            let reason = if out.trim().is_empty() {
                format!("smartctl 退出码 {code}，没有输出：{}", first_line(&err))
            } else {
                format!("{error}（退出码 {code}）")
            };
            let mut view = DiskView::unavailable(Some(true), &reason);
            view.device = device;
            return (view, disks);
        }
    };
    let supported = parsed.smart_supported;
    let warnings = smart_warn_reasons(&parsed, config);
    let (available, reason) = assess_disk(&parsed, code, &out, &err);
    let state = disk_state(available, &warnings);
    (
        DiskView {
            available,
            tool_present: true,
            reason,
            device,
            model: parsed.model.or_else(|| summary.as_ref().and_then(|disk| disk.model.clone())),
            serial: parsed.serial,
            size_bytes: summary.as_ref().and_then(|disk| disk.size_bytes),
            smart_supported: supported,
            health_passed: parsed.health_passed,
            temperature_c: parsed.temperature_c,
            power_on_hours: parsed.power_on_hours,
            reallocated_sectors: parsed.reallocated_sectors,
            pending_sectors: parsed.pending_sectors,
            uncorrectable_sectors: parsed.uncorrectable_sectors,
            warn_reasons: warnings,
            state,
        },
        disks,
    )
}

/// 状态变化才记事件：同一故障每轮都写一条会把事件表刷成噪声。
fn push_event(store: &mut Store, target: &str, kind: &str, level: &str, detail: String) {
    let seq = store.events.last().map(|e| e.seq).unwrap_or(0) + 1;
    store.events.push(PowerHealthEvent {
        seq,
        ts: now_secs(),
        target: target.to_string(),
        kind: kind.to_string(),
        level: level.to_string(),
        detail,
    });
    if store.events.len() > EVENT_MAX {
        let overflow = store.events.len() - EVENT_MAX;
        store.events.drain(..overflow);
    }
}

fn watch_ups(store: &mut Store, next: UpsView) {
    let previous = store.last_ups_state.clone();
    let current = next.state.clone();
    if previous.as_deref() != Some(current.as_str()) {
        match current.as_str() {
            UPS_STATE_ON_BATTERY => push_event(
                store,
                "ups",
                "ups_on_battery",
                "warning",
                format!("UPS 转电池供电（{}）", next.status_text.clone().unwrap_or_default()),
            ),
            UPS_STATE_LOW_BATTERY => push_event(
                store,
                "ups",
                "ups_low_battery",
                "critical",
                format!("UPS 电量低（{}）", next.status_text.clone().unwrap_or_default()),
            ),
            UPS_STATE_ONLINE if previous.is_some() => push_event(
                store,
                "ups",
                "ups_restored",
                "recovered",
                format!("UPS 恢复市电供电（{}）", next.status_text.clone().unwrap_or_default()),
            ),
            UPS_STATE_UNAVAILABLE => {
                let detail = next.reason.clone().unwrap_or_else(|| "无法读取 UPS 状态".to_string());
                push_event(store, "ups", "ups_unavailable", "warning", detail);
            }
            _ => {}
        }
    }
    store.last_ups_state = Some(current);
    store.ups = next;
}

fn watch_disk(store: &mut Store, next: DiskView) {
    let previous = store.last_disk_state.clone();
    let current = next.state.clone();
    if previous.as_deref() != Some(current.as_str()) {
        match current.as_str() {
            "warn" => {
                push_event(store, "disk", "smart_warn", "warning", next.warn_reasons.join("；"))
            }
            "healthy" if previous.is_some() => push_event(
                store,
                "disk",
                "smart_clear",
                "recovered",
                format!("磁盘 {} 健康检查通过", next.device),
            ),
            "unavailable" => {
                let detail = next.reason.clone().unwrap_or_else(|| "无法读取磁盘健康".to_string());
                push_event(store, "disk", "smart_unavailable", "info", detail);
            }
            _ => {}
        }
    }
    store.last_disk_state = Some(current);
    store.disk = next;
}

async fn probe_once(config: &PowerHealthConfig) -> (UpsView, DiskView, Vec<DiskSummary>) {
    let ups = probe_ups(config).await;
    let (disk, disks) = probe_disk(config).await;
    (ups, disk, disks)
}

fn snapshot_from(store: &Store) -> PowerHealthSnapshot {
    let upsc_present = which_tool("upsc");
    let smartctl_present = which_tool("smartctl");
    snapshot_with_tools(store, upsc_present, smartctl_present)
}

fn snapshot_with_tools(
    store: &Store,
    upsc_present: bool,
    smartctl_present: bool,
) -> PowerHealthSnapshot {
    let events: Vec<PowerHealthEvent> =
        store.events.iter().rev().take(EVENT_VIEW).cloned().collect();
    // 工具可能在两次采集之间被卸掉。此时 store 里存的是上一次探测结论（例如「Connection
    // refused」），直接回出去会和同一份 payload 里的 tool_present 自相矛盾；工具不在就按
    // 「未安装」重写，让界面立刻给出真实原因，而不是等下一轮采集。
    let mut ups = store.ups.clone();
    if !upsc_present {
        let reason = "未安装 NUT 客户端（upsc），无法读取 UPS 状态";
        ups = UpsView::unavailable(Some(false), reason);
        ups.name = store.ups.name.clone();
    }
    let mut disk = store.disk.clone();
    if !smartctl_present {
        let reason = "未安装 smartmontools（smartctl），无法读取 SMART 属性";
        let device = store.disk.device.clone();
        let model = store.disk.model.clone();
        let size_bytes = store.disk.size_bytes;
        disk = DiskView::unavailable(Some(false), reason);
        // 设备名/型号/容量来自 /sys，跟工具在不在无关，保留下来仍有意义。
        disk.device = device;
        disk.model = model;
        disk.size_bytes = size_bytes;
    }
    PowerHealthSnapshot {
        config: store.config.clone(),
        ups,
        disk,
        disks: store.disks.clone(),
        events,
        updated_at: store.updated_at,
        upsc_present,
        smartctl_present,
    }
}

fn which_tool(name: &str) -> bool {
    let Ok(path) = std::env::var("PATH") else {
        return false;
    };
    path.split(':').any(|dir| {
        let candidate = PathBuf::from(dir).join(name);
        candidate.is_file()
    })
}

#[utoipa::path(
    get,
    path = "/power-health",
    tag = "System Config",
    operation_id = "get_power_health",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<PowerHealthSnapshot>)))
)]
pub async fn get_power_health() -> LandscapeApiResult<PowerHealthSnapshot> {
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

#[utoipa::path(
    put,
    path = "/power-health",
    tag = "System Config",
    operation_id = "save_power_health",
    request_body = PowerHealthConfig,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<PowerHealthSnapshot>)))
)]
pub async fn save_power_health(
    Json(input): Json<PowerHealthConfig>,
) -> LandscapeApiResult<PowerHealthSnapshot> {
    let config = validate_config(input).map_err(LandscapeApiError::PowerHealth)?;
    persist_json(&config_path(), &config).await.map_err(LandscapeApiError::PowerHealthApply)?;
    {
        let mut store = STORE.lock().await;
        store.config = config;
    }
    refresh().await.map_err(LandscapeApiError::PowerHealthApply)?;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

#[utoipa::path(
    post,
    path = "/power-health/refresh",
    tag = "System Config",
    operation_id = "refresh_power_health",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<PowerHealthSnapshot>)))
)]
pub async fn refresh_power_health(
    State(_app): State<LandscapeApp>,
) -> LandscapeApiResult<PowerHealthSnapshot> {
    refresh().await.map_err(LandscapeApiError::PowerHealthApply)?;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

/// 采集一轮并把结果写回 store；串行执行，避免两个入口同时刷事件。
async fn refresh() -> Result<(), String> {
    let _guard = PROBE_LOCK.lock().await;
    let config = {
        let store = STORE.lock().await;
        store.config.clone()
    };
    let (ups, disk, disks) = probe_once(&config).await;
    let mut store = STORE.lock().await;
    watch_ups(&mut store, ups);
    watch_disk(&mut store, disk);
    store.disks = disks;
    store.updated_at = Some(now_secs());
    let events = store.events.clone();
    drop(store);
    persist_json(&events_path(), &events).await?;
    Ok(())
}

pub fn get_power_health_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_power_health))
        .routes(routes!(save_power_health))
        .routes(routes!(refresh_power_health))
}

/// 后台采集；总开关关闭时只休眠，不产生事件。
pub async fn run_power_health_loop() {
    loop {
        let (enabled, interval) = {
            let store = STORE.lock().await;
            (store.config.enabled, store.config.interval_secs.clamp(30, 3600))
        };
        if enabled && let Err(error) = refresh().await {
            tracing::warn!(%error, "power health probe failed");
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn ups_map(raw: &str) -> std::collections::BTreeMap<String, String> {
        parse_upsc(raw)
    }

    /// QEMU 假盘的真实回包：`smart_support.available=false` 且 `temperature.current=0`。
    /// 这种 0 是占位值，parser 必须把它丢掉，不能让它变成界面上的「0 ℃」。
    #[test]
    fn unsupported_disk_drops_placeholder_numbers() {
        let raw = r#"{
            "smart_support": {"available": false},
            "temperature": {"current": 0},
            "power_on_time": {"hours": 0},
            "ata_smart_attributes": {"table": [{"id": 5, "raw": {"value": 0}}]},
            "device": {"name": "/dev/sda", "type": "scsi", "protocol": "SCSI"}
        }"#;
        let parsed = parse_smartctl_json(raw).expect("QEMU 回包应能解析");
        assert_eq!(parsed.smart_supported, Some(false));
        assert_eq!(parsed.temperature_c, None);
        assert_eq!(parsed.power_on_hours, None);
        assert_eq!(parsed.reallocated_sectors, None);
        assert_eq!(parsed.health_passed, None);
    }

    /// 反过来：支持 SMART 的盘，温度和计数必须原样保留。
    #[test]
    fn supported_disk_keeps_numbers() {
        let raw = r#"{
            "smart_support": {"available": true},
            "smart_status": {"passed": true},
            "temperature": {"current": 41},
            "power_on_time": {"hours": 1234},
            "ata_smart_attributes": {"table": [
                {"id": 5, "raw": {"value": 8}},
                {"id": 197, "raw": {"value": "2"}}
            ]}
        }"#;
        let parsed = parse_smartctl_json(raw).expect("合法 JSON");
        assert_eq!(parsed.temperature_c, Some(41));
        assert_eq!(parsed.power_on_hours, Some(1234));
        assert_eq!(parsed.reallocated_sectors, Some(8));
        assert_eq!(parsed.pending_sectors, Some(2));
        assert_eq!(parsed.health_passed, Some(true));
    }

    #[test]
    fn upsc_lines_become_key_values() {
        let map = ups_map(
            "battery.charge: 100\nbattery.runtime: 3600\nups.status: OL CHRG\nups.model: Back-UPS 650\n",
        );
        assert_eq!(map.get("battery.charge").map(String::as_str), Some("100"));
        assert_eq!(map.get("ups.status").map(String::as_str), Some("OL CHRG"));
        assert_eq!(map.get("ups.model").map(String::as_str), Some("Back-UPS 650"));
    }

    #[test]
    fn ups_flags_are_deduped_and_uppercased() {
        let flags = parse_ups_flags("OL ob ol CHRG");
        assert_eq!(flags, vec!["OL".to_string(), "OB".to_string(), "CHRG".to_string()]);
    }

    #[test]
    fn ups_state_prefers_low_battery_then_on_battery() {
        assert_eq!(classify_ups_flags(&parse_ups_flags("OL CHRG")), UPS_STATE_ONLINE);
        assert_eq!(classify_ups_flags(&parse_ups_flags("OB DISCHRG")), UPS_STATE_ON_BATTERY);
        assert_eq!(classify_ups_flags(&parse_ups_flags("OB LB")), UPS_STATE_LOW_BATTERY);
    }

    #[test]
    fn ups_view_keeps_missing_values_as_none() {
        let map = ups_map("ups.status: OL\nbattery.charge: 87\n");
        let view = ups_view_from_map(&map, "ups");
        assert!(view.available);
        assert_eq!(view.state, UPS_STATE_ONLINE);
        assert_eq!(view.charge_pct, Some(87.0));
        assert_eq!(view.runtime_secs, None);
        assert_eq!(view.load_pct, None);
        assert_eq!(view.model, None);
    }

    #[test]
    fn ups_view_without_status_is_unavailable() {
        let map = ups_map("battery.charge: 50\n");
        let view = ups_view_from_map(&map, "ups");
        assert!(!view.available);
        assert!(view.reason.is_some());
        assert_eq!(view.state, UPS_STATE_UNAVAILABLE);
    }

    fn ata_json() -> String {
        r#"{
          "model_name": "WDC WD40EFRX",
          "serial_number": "WD-ABC123",
          "smart_support": {"available": true, "enabled": true},
          "smart_status": {"passed": true},
          "temperature": {"current": 41},
          "power_on_time": {"hours": 12345},
          "ata_smart_attributes": {"table": [
            {"id": 5, "name": "Reallocated_Sector_Ct", "raw": {"value": 2}},
            {"id": 9, "name": "Power_On_Hours", "raw": {"value": 12345}},
            {"id": 197, "name": "Current_Pending_Sector", "raw": {"value": 0}},
            {"id": 198, "name": "Offline_Uncorrectable", "raw": {"value": "3"}}
          ]}
        }"#
        .to_string()
    }

    #[test]
    fn smart_json_reads_attributes() {
        let raw = parse_smartctl_json(&ata_json()).expect("json");
        assert_eq!(raw.model.as_deref(), Some("WDC WD40EFRX"));
        assert_eq!(raw.smart_supported, Some(true));
        assert_eq!(raw.health_passed, Some(true));
        assert_eq!(raw.temperature_c, Some(41));
        assert_eq!(raw.power_on_hours, Some(12345));
        assert_eq!(raw.reallocated_sectors, Some(2));
        assert_eq!(raw.pending_sectors, Some(0));
        assert_eq!(raw.uncorrectable_sectors, Some(3));
    }

    #[test]
    fn smart_json_without_ata_keeps_counts_none() {
        let raw = parse_smartctl_json(
            r#"{"device":{"name":"/dev/sda","type":"scsi"},"smart_support":{"available":false},"smartctl":{"messages":[{"string":"SMART support is: Unavailable - device lacks SMART capability."}]}}"#,
        )
        .expect("json");
        assert_eq!(raw.smart_supported, Some(false));
        assert_eq!(raw.health_passed, None);
        assert_eq!(raw.reallocated_sectors, None);
        assert!(raw.messages[0].contains("lacks SMART capability"));
    }

    #[test]
    fn smart_json_rejects_garbage() {
        assert!(parse_smartctl_json("SMART support is: Unavailable").is_err());
    }

    #[test]
    fn warn_reasons_follow_configured_thresholds() {
        let raw = SmartRaw {
            health_passed: Some(true),
            temperature_c: Some(58),
            reallocated_sectors: Some(2),
            pending_sectors: Some(0),
            uncorrectable_sectors: Some(0),
            ..SmartRaw::default()
        };
        let config = PowerHealthConfig {
            smart_temp_max_c: 55,
            ..PowerHealthConfig::default()
        };
        let reasons = smart_warn_reasons(&raw, &config);
        assert_eq!(reasons.len(), 2);
        assert!(reasons[0].contains("58"));
        assert!(reasons[1].contains("重映射"));
        let relaxed = PowerHealthConfig {
            smart_temp_max_c: 60,
            smart_reallocated_max: 10,
            ..PowerHealthConfig::default()
        };
        assert!(smart_warn_reasons(&raw, &relaxed).is_empty());
    }

    #[test]
    fn failed_health_always_warns() {
        let raw = SmartRaw { health_passed: Some(false), ..SmartRaw::default() };
        let reasons = smart_warn_reasons(&raw, &PowerHealthConfig::default());
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].contains("健康自检"));
    }

    #[test]
    fn disk_state_reflects_availability_and_warnings() {
        assert_eq!(disk_state(false, &[]), "unavailable");
        assert_eq!(disk_state(true, &[]), "healthy");
        assert_eq!(disk_state(true, &["温度过高".to_string()]), "warn");
    }

    #[test]
    fn config_validation_rejects_bad_input() {
        let fast = PowerHealthConfig { interval_secs: 5, ..PowerHealthConfig::default() };
        assert!(validate_config(fast).is_err());
        let hot = PowerHealthConfig {
            smart_temp_max_c: 120,
            ..PowerHealthConfig::default()
        };
        assert!(validate_config(hot).is_err());
        let injected = PowerHealthConfig {
            ups_name: "ups; rm -rf /".into(),
            ..PowerHealthConfig::default()
        };
        assert!(validate_config(injected).is_err());
        let with_prefix = PowerHealthConfig {
            disk_device: "/dev/sda".into(),
            ..PowerHealthConfig::default()
        };
        let saved = validate_config(with_prefix).expect("允许带 /dev/ 前缀");
        assert_eq!(saved.disk_device, "sda");
    }
    /// AGENTS §11 硬句 R-952dec7c：upsc 留空按 NUT 默认段 `ups` 查询，且视图 name 回写实际段名。
    #[test]
    fn upsc_blank_name_resolves_to_default_ups_and_writes_back() {
        assert_eq!(resolve_ups_name(""), "ups");
        assert_eq!(resolve_ups_name("   "), "ups");
        assert_eq!(resolve_ups_name("  myups  "), "myups");
        let map = ups_map("ups.status: OL\nbattery.charge: 80\n");
        let resolved = resolve_ups_name("");
        let view = ups_view_from_map(&map, &resolved);
        assert_eq!(view.name, "ups");
        assert_eq!(view.state, UPS_STATE_ONLINE);

        let src = include_str!("power_health.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let start = production.find("async fn probe_ups(").expect("probe_ups");
        let end = production[start + 10..]
            .find("\nasync fn ")
            .map(|i| start + 10 + i)
            .unwrap_or(production.len());
        let probe = &production[start..end];
        assert!(probe.contains("let resolved = resolve_ups_name(&config.ups_name);"));
        assert!(probe.contains("probe_ups_named(config, &resolved).await"));
        assert!(probe.contains("view.name = resolved;"));
    }
    /// AGENTS §11 硬句 R-e93ba132：工具存在性即时探测，缺 upsc/smartctl 时同步把
    /// tool_present 置 false、原因改写为未安装，并保留 /sys 已读到的设备型号与容量。
    #[test]
    fn snapshot_rewrites_missing_tools_and_keeps_disk_sys_fields() {
        let mut ups = UpsView::unavailable(Some(true), "旧原因");
        ups.available = true;
        ups.tool_present = true;
        ups.name = "ups".into();
        ups.state = UPS_STATE_ONLINE.into();
        let mut disk = DiskView::unavailable(Some(true), "旧原因");
        disk.available = true;
        disk.tool_present = true;
        disk.state = "healthy".into();
        disk.device = "sda".into();
        disk.model = Some("WDC WD40EFRX".into());
        disk.size_bytes = Some(4_000_787_150_336);
        let store = Store {
            config: PowerHealthConfig::default(),
            events: Vec::new(),
            ups,
            disk,
            disks: Vec::new(),
            updated_at: Some(1),
            last_ups_state: Some(UPS_STATE_ONLINE.into()),
            last_disk_state: Some("healthy".into()),
        };

        let missing = snapshot_with_tools(&store, false, false);
        assert!(!missing.upsc_present);
        assert!(!missing.smartctl_present);
        assert!(!missing.ups.available);
        assert!(!missing.ups.tool_present);
        assert_eq!(missing.ups.state, UPS_STATE_UNAVAILABLE);
        assert_eq!(missing.ups.name, "ups");
        assert!(missing.ups.reason.as_deref().unwrap().contains("未安装 NUT 客户端（upsc）"));
        assert!(!missing.disk.available);
        assert!(!missing.disk.tool_present);
        assert_eq!(missing.disk.state, "unavailable");
        assert_eq!(missing.disk.device, "sda");
        assert_eq!(missing.disk.model.as_deref(), Some("WDC WD40EFRX"));
        assert_eq!(missing.disk.size_bytes, Some(4_000_787_150_336));
        assert!(
            missing.disk.reason.as_deref().unwrap().contains("未安装 smartmontools（smartctl）")
        );

        let present = snapshot_with_tools(&store, true, true);
        assert!(present.upsc_present && present.smartctl_present);
        assert!(present.ups.available);
        assert!(present.ups.tool_present);
        assert_eq!(present.ups.state, UPS_STATE_ONLINE);
        assert!(present.disk.available);
        assert!(present.disk.tool_present);
        assert_eq!(present.disk.state, "healthy");

        let src = include_str!("power_health.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let snapshot_from = between(production, "fn snapshot_from", "fn snapshot_with_tools");
        assert_order(
            snapshot_from,
            &["which_tool(\"upsc\")", "which_tool(\"smartctl\")", "snapshot_with_tools"],
        );
        assert!(!snapshot_from.contains("store.ups.tool_present"));
    }

    /// AGENTS §11 硬句 R-7e024789：未装工具、连不上 NUT、盘不支持 SMART 都要给真实原因并置
    /// available=false；失败原因取 stderr 首行或 smartctl.messages[].string 首条，不显示在线/正常。
    #[test]
    fn ups_and_smart_failures_keep_real_reason_and_never_look_healthy() {
        assert_eq!(
            ups_failure_reason(1, "Error: Connection failure: Connection refused\nsecond line"),
            "upsc 失败：Error: Connection failure: Connection refused"
        );
        assert_eq!(ups_failure_reason(1, "  \n"), "upsc 退出码 1，没有输出");
        let failed_ups = UpsView::unavailable(Some(true), "upsc 失败：Connection refused");
        assert!(!failed_ups.available);
        assert_eq!(failed_ups.state, UPS_STATE_UNAVAILABLE);

        let unsupported = SmartRaw {
            smart_supported: Some(false),
            messages: vec![
                "SMART support is: Unavailable - device lacks SMART capability.".into(),
                "second message".into(),
            ],
            ..SmartRaw::default()
        };
        let (available, reason) = assess_disk(&unsupported, 2, "{}", "ignored stderr");
        assert!(!available);
        assert_eq!(
            reason.as_deref(),
            Some("SMART support is: Unavailable - device lacks SMART capability.")
        );
        assert_eq!(disk_state(available, &[]), "unavailable");

        let (available, reason) =
            assess_disk(&SmartRaw::default(), 4, "", "smartctl: command failed\nsecond");
        assert!(!available);
        assert!(reason.unwrap().contains("smartctl: command failed"));

        let healthy = SmartRaw {
            smart_supported: Some(true),
            health_passed: Some(true),
            ..SmartRaw::default()
        };
        let (available, reason) = assess_disk(&healthy, 0, "{}", "");
        assert!(available);
        assert!(reason.is_none());

        let src = include_str!("power_health.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let probe_ups = between(production, "async fn probe_ups_named", "fn first_line");
        assert!(probe_ups.contains("未安装 NUT 客户端（upsc），无法读取 UPS 状态"));
        assert!(probe_ups.contains("Some(false)"));
        let probe_disk = between(production, "async fn probe_disk", "fn push_event");
        assert!(probe_disk.contains("未安装 smartmontools（smartctl），无法读取 SMART 属性"));
        assert!(probe_disk.contains("Some(false)"));
    }
}
