//! WAN 质量主动探测：延迟、丢包、抖动与按目标的历史。
//!
//! 探测只调用系统 `ping`，不伪造样本：100% 丢包会记 `loss_pct=100` 且
//! `rtt_avg_ms/min/max/jitter` 全为 `None`；`ping` 不可执行或输出不可解析时只记
//! `last_error`，不补 0。配置落 `LAND_HOME_PATH/wan_quality.json`，历史落
//! `wan_quality_history.json`（目录 0700、文件 0600、原子替换）。

use std::collections::BTreeMap;
use std::fs;
use std::net::Ipv4Addr;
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

const CONFIG_FILE: &str = "wan_quality.json";
const HISTORY_FILE: &str = "wan_quality_history.json";
const HISTORY_MAX: usize = 720;
const VIEW_SAMPLES: usize = 120;
const MAX_TARGETS: usize = 8;
const DEFAULT_INTERVAL_SECS: u64 = 30;

static STORE: Lazy<Mutex<Store>> = Lazy::new(|| {
    let config = load_config();
    let histories = load_history();
    let mut runtimes = BTreeMap::new();
    let mut updated_at = None;
    for target in &config.targets {
        let mut runtime = TargetRuntime::default();
        if let Some(samples) = histories.targets.get(&target.id) {
            runtime.samples = samples.iter().rev().take(HISTORY_MAX).rev().cloned().collect();
            runtime.latest = runtime.samples.back().cloned();
            if let Some(ts) = runtime.latest.as_ref().map(|sample| sample.ts) {
                updated_at = Some(updated_at.map_or(ts, |current: u64| current.max(ts)));
            }
        }
        runtimes.insert(target.id.clone(), runtime);
    }
    Mutex::new(Store { config, runtimes, updated_at })
});
static PROBE_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct WanQualityConfig {
    pub enabled: bool,
    pub interval_secs: u64,
    pub targets: Vec<WanQualityTarget>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WanQualityTarget {
    pub id: String,
    pub label: String,
    /// 绑定探测的 WAN 接口；空串表示按系统路由。
    pub iface: String,
    pub host: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WanQualitySample {
    pub ts: u64,
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f32,
    pub rtt_avg_ms: Option<f32>,
    pub rtt_min_ms: Option<f32>,
    pub rtt_max_ms: Option<f32>,
    pub jitter_ms: Option<f32>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityTargetView {
    pub id: String,
    pub label: String,
    pub iface: String,
    pub host: String,
    pub enabled: bool,
    pub latest: Option<WanQualitySample>,
    pub samples: Vec<WanQualitySample>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualitySnapshot {
    pub enabled: bool,
    pub interval_secs: u64,
    pub updated_at: Option<u64>,
    pub targets: Vec<WanQualityTargetView>,
    /// 本机是否有可执行的 `ping`；没有时只能保存配置，探测会报错。
    pub probe_available: bool,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WanQualityConfigInput {
    pub enabled: bool,
    pub interval_secs: u64,
    pub targets: Vec<WanQualityTargetInput>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WanQualityTargetInput {
    pub id: Option<String>,
    pub label: String,
    pub iface: Option<String>,
    pub host: String,
    pub enabled: bool,
}

#[derive(Default)]
struct Store {
    config: WanQualityConfig,
    runtimes: BTreeMap<String, TargetRuntime>,
    updated_at: Option<u64>,
}

#[derive(Default)]
struct TargetRuntime {
    latest: Option<WanQualitySample>,
    samples: std::collections::VecDeque<WanQualitySample>,
    last_error: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct HistoryFile {
    targets: BTreeMap<String, Vec<WanQualitySample>>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct PingStats {
    pub(crate) sent: u32,
    pub(crate) received: u32,
    pub(crate) loss_pct: f32,
    pub(crate) rtt_avg_ms: Option<f32>,
    pub(crate) rtt_min_ms: Option<f32>,
    pub(crate) rtt_max_ms: Option<f32>,
    pub(crate) jitter_ms: Option<f32>,
}

impl Default for WanQualityConfig {
    fn default() -> Self {
        let targets = default_targets();
        Self {
            enabled: !targets.is_empty(),
            interval_secs: DEFAULT_INTERVAL_SECS,
            targets,
        }
    }
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn history_path() -> PathBuf {
    LAND_HOME_PATH.join(HISTORY_FILE)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_config() -> WanQualityConfig {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return WanQualityConfig::default();
    };
    let mut config: WanQualityConfig = serde_json::from_str(&raw).unwrap_or_default();
    config.interval_secs = config.interval_secs.clamp(5, 300);
    config.targets.truncate(MAX_TARGETS);
    config
}

fn load_history() -> HistoryFile {
    let path = history_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return HistoryFile::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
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

fn default_targets() -> Vec<WanQualityTarget> {
    let Some((iface, gateway)) = detect_default_route() else {
        return Vec::new();
    };
    vec![
        WanQualityTarget {
            id: "gateway".into(),
            label: "默认网关".into(),
            iface: iface.clone(),
            host: gateway,
            enabled: true,
        },
        WanQualityTarget {
            id: "public".into(),
            label: "公网 1.1.1.1".into(),
            iface,
            host: "1.1.1.1".into(),
            enabled: true,
        },
    ]
}

/// 只读 `/proc/net/route`，取 metric 最小的 IPv4 默认路由。
fn detect_default_route() -> Option<(String, String)> {
    let raw = fs::read_to_string("/proc/net/route").ok()?;
    let mut best: Option<(u32, String, String)> = None;
    for line in raw.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 || fields[1] != "00000000" {
            continue;
        }
        let flags = match u32::from_str_radix(fields[3], 16) {
            Ok(flags) => flags,
            Err(_) => continue,
        };
        if flags & 0x2 == 0 {
            continue;
        }
        let raw_gw = match u32::from_str_radix(fields[2], 16) {
            Ok(raw_gw) => raw_gw,
            Err(_) => continue,
        };
        let ip = Ipv4Addr::from(raw_gw.to_le_bytes()).to_string();
        let metric = fields[6].parse::<u32>().unwrap_or(u32::MAX);
        if best.as_ref().map(|b| metric < b.0).unwrap_or(true) {
            best = Some((metric, fields[0].to_string(), ip));
        }
    }
    best.map(|(_, iface, ip)| (iface, ip))
}

fn validate_config(input: WanQualityConfigInput) -> Result<WanQualityConfig, String> {
    if !(5..=300).contains(&input.interval_secs) {
        return Err("探测间隔必须在 5–300 秒".into());
    }
    if input.targets.len() > MAX_TARGETS {
        return Err(format!("最多 {MAX_TARGETS} 个探测目标"));
    }
    let mut targets = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for (index, item) in input.targets.into_iter().enumerate() {
        let id = item.id.unwrap_or_default().trim().to_string();
        let id = if id.is_empty() { format!("t{}", index + 1) } else { id };
        if id.len() > 32
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(format!("目标 id `{id}` 只允许小写字母、数字、短横线与下划线"));
        }
        if !ids.insert(id.clone()) {
            return Err(format!("目标 id `{id}` 重复"));
        }
        let label = item.label.trim().to_string();
        if label.is_empty() || label.chars().count() > 32 {
            return Err("目标名称必须为 1–32 个字符".into());
        }
        let host = item.host.trim().to_string();
        if host.is_empty() || host.len() > 253 {
            return Err("探测地址必须为 1–253 个字符".into());
        }
        if !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == ':' || c == '-' || c == '_')
        {
            return Err(format!("探测地址 `{host}` 含不允许的字符"));
        }
        let iface = item.iface.unwrap_or_default().trim().to_string();
        if iface.len() > 15
            || (!iface.is_empty()
                && !iface
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        {
            return Err("接口名只允许字母、数字、点、短横线与下划线".into());
        }
        #[cfg(target_os = "linux")]
        if !iface.is_empty() && !std::path::Path::new(&format!("/sys/class/net/{iface}")).exists() {
            return Err(format!("接口 `{iface}` 不存在"));
        }
        targets.push(WanQualityTarget { id, label, iface, host, enabled: item.enabled });
    }
    Ok(WanQualityConfig {
        enabled: input.enabled,
        interval_secs: input.interval_secs,
        targets,
    })
}

async fn ping_once(target: &WanQualityTarget) -> Result<Option<PingStats>, String> {
    ping_host(&target.iface, &target.host, 4).await
}

/// Shared by G1 quality samples and G2 failover probes: four 0.2 s-spaced
/// echoes through the given interface, parsed by [`parse_ping`]. An empty
/// output or unparseable output is an error, never a synthetic 0 ms sample.
pub(crate) async fn ping_host(
    iface: &str,
    host: &str,
    count: u32,
) -> Result<Option<PingStats>, String> {
    if !cfg!(target_os = "linux") {
        return Err("主动探测只在 Linux 主机上可用".into());
    }
    let count = count.to_string();
    let mut args: Vec<&str> =
        vec!["LC_ALL=C", "ping", "-c", count.as_str(), "-i", "0.2", "-W", "1"];
    if !iface.is_empty() {
        args.push("-I");
        args.push(iface);
    }
    args.push(host);
    let (code, out, err) = run_timeout("env", &args, 10).await?;
    if out.trim().is_empty() {
        let detail = if err.trim().is_empty() {
            format!("ping 退出码 {code}")
        } else {
            err.trim().to_string()
        };
        return Err(detail);
    }
    let stats = parse_ping(&out).ok_or_else(|| "无法解析 ping 输出".to_string())?;
    Ok(Some(stats))
}

fn parse_ping(out: &str) -> Option<PingStats> {
    let mut samples = Vec::new();
    let mut sent = 0;
    let mut received = 0;
    let mut loss = None;
    let mut rtt_line = None;
    for line in out.lines() {
        if let Some(index) = line.find("time=") {
            let rest = &line[index + 5..];
            let number: String =
                rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            if let Ok(ms) = number.parse::<f32>() {
                samples.push(ms);
            }
        }
        if line.contains("packets transmitted") {
            let fields: Vec<&str> = line.split_whitespace().collect();
            sent = fields.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            received = fields.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
        }
        if line.contains("packet loss")
            && let Some(token) = line.split_whitespace().find(|t| t.ends_with('%'))
        {
            loss = token.trim_end_matches('%').parse::<f32>().ok();
        }
        if line.contains("rtt min/avg/max/mdev")
            && let Some((_, tail)) = line.split_once('=')
        {
            let parts: Vec<f32> = tail
                .trim()
                .trim_end_matches(" ms")
                .split('/')
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .collect();
            if parts.len() >= 4 {
                rtt_line = Some(parts);
            }
        }
    }
    if sent == 0 && samples.is_empty() {
        return None;
    }
    let sent = if sent == 0 { samples.len() as u32 } else { sent };
    let received =
        if received == 0 && !samples.is_empty() { samples.len() as u32 } else { received };
    let loss_pct = loss.unwrap_or_else(|| {
        if sent == 0 {
            100.0
        } else {
            ((sent.saturating_sub(received)) as f32 / sent as f32) * 100.0
        }
    });
    let (avg, min, max, jitter) = if samples.is_empty() {
        (None, None, None, None)
    } else {
        let avg = rtt_line
            .as_ref()
            .map(|p| p[1])
            .or_else(|| Some(samples.iter().sum::<f32>() / samples.len() as f32));
        let min =
            rtt_line.as_ref().map(|p| p[0]).or_else(|| samples.iter().cloned().reduce(f32::min));
        let max =
            rtt_line.as_ref().map(|p| p[2]).or_else(|| samples.iter().cloned().reduce(f32::max));
        let jitter = if samples.len() >= 2 {
            let total: f32 = samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
            Some(total / (samples.len() - 1) as f32)
        } else {
            None
        };
        (avg, min, max, jitter)
    };
    Some(PingStats {
        sent,
        received,
        loss_pct,
        rtt_avg_ms: avg,
        rtt_min_ms: min,
        rtt_max_ms: max,
        jitter_ms: jitter,
    })
}

fn sample_from_stats(stats: PingStats) -> WanQualitySample {
    WanQualitySample {
        ts: now_secs(),
        sent: stats.sent,
        received: stats.received,
        loss_pct: round2(stats.loss_pct),
        rtt_avg_ms: stats.rtt_avg_ms.map(round2),
        rtt_min_ms: stats.rtt_min_ms.map(round2),
        rtt_max_ms: stats.rtt_max_ms.map(round2),
        jitter_ms: stats.jitter_ms.map(round2),
    }
}

fn round2(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

/// 首次启动时默认路由可能还没由网络服务装好，`STORE` 若在那一刻初始化就会永久空目标。
/// 只要没有配置文件、目标仍为空，就重新探测默认路由并落盘；用户主动保存空配置后不再补。
async fn ensure_default_targets() {
    let needs_seed = {
        let store = STORE.lock().await;
        store.config.targets.is_empty() && !config_path().exists()
    };
    if !needs_seed {
        return;
    }
    let defaults = WanQualityConfig::default();
    if defaults.targets.is_empty() {
        return;
    }
    {
        let mut store = STORE.lock().await;
        if !store.config.targets.is_empty() || config_path().exists() {
            return;
        }
        store.config = defaults.clone();
        for target in &defaults.targets {
            store.runtimes.entry(target.id.clone()).or_default();
        }
    }
    if let Err(error) = persist_json(&config_path(), &defaults).await {
        tracing::warn!(%error, "wan quality seed defaults persist failed");
    } else {
        tracing::info!(targets = defaults.targets.len(), "wan quality seeded default targets");
    }
}

async fn probe_cycle() -> Result<(), String> {
    ensure_default_targets().await;
    let _serial = PROBE_LOCK.lock().await;
    let targets = {
        let store = STORE.lock().await;
        store.config.targets.iter().filter(|t| t.enabled).cloned().collect::<Vec<_>>()
    };
    if targets.is_empty() {
        return Ok(());
    }
    let mut results = Vec::new();
    for target in targets {
        let result = ping_once(&target).await;
        results.push((target.id, result));
    }
    let now = now_secs();
    let mut history = HistoryFile::default();
    {
        let mut store = STORE.lock().await;
        for (id, result) in results {
            let runtime = store.runtimes.entry(id).or_default();
            match result {
                Ok(Some(stats)) => {
                    let sample = sample_from_stats(stats);
                    runtime.latest = Some(sample.clone());
                    runtime.samples.push_back(sample);
                    while runtime.samples.len() > HISTORY_MAX {
                        runtime.samples.pop_front();
                    }
                    runtime.last_error = None;
                }
                Ok(None) => runtime.last_error = Some("没有收到有效探测样本".into()),
                Err(error) => runtime.last_error = Some(error),
            }
        }
        store.updated_at = Some(now);
        for (id, runtime) in &store.runtimes {
            history.targets.insert(id.clone(), runtime.samples.iter().cloned().collect());
        }
    }
    persist_json(&history_path(), &history).await
}

fn snapshot_from(store: &Store) -> WanQualitySnapshot {
    let targets = store
        .config
        .targets
        .iter()
        .map(|target| {
            let runtime = store.runtimes.get(&target.id);
            let samples = runtime
                .map(|r| r.samples.iter().rev().take(VIEW_SAMPLES).rev().cloned().collect())
                .unwrap_or_default();
            WanQualityTargetView {
                id: target.id.clone(),
                label: target.label.clone(),
                iface: target.iface.clone(),
                host: target.host.clone(),
                enabled: target.enabled,
                latest: runtime.and_then(|r| r.latest.clone()),
                samples,
                last_error: runtime.and_then(|r| r.last_error.clone()),
            }
        })
        .collect();
    WanQualitySnapshot {
        enabled: store.config.enabled,
        interval_secs: store.config.interval_secs,
        updated_at: store.updated_at,
        targets,
        probe_available: cfg!(target_os = "linux") && which_ping(),
    }
}

fn which_ping() -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ["/bin/ping", "/usr/bin/ping", "/sbin/ping"].iter().any(|path| {
            std::fs::metadata(path)
                .map(|meta| meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
    }
    #[cfg(not(unix))]
    false
}

#[utoipa::path(
    get,
    path = "/wan-quality",
    tag = "System Config",
    operation_id = "get_wan_quality",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanQualitySnapshot>)))
)]
pub async fn get_wan_quality() -> LandscapeApiResult<WanQualitySnapshot> {
    ensure_default_targets().await;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

#[utoipa::path(
    put,
    path = "/wan-quality",
    tag = "System Config",
    operation_id = "save_wan_quality",
    request_body = WanQualityConfigInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanQualitySnapshot>)))
)]
pub async fn save_wan_quality(
    Json(input): Json<WanQualityConfigInput>,
) -> LandscapeApiResult<WanQualitySnapshot> {
    let config = validate_config(input).map_err(LandscapeApiError::WanQuality)?;
    persist_json(&config_path(), &config).await.map_err(LandscapeApiError::WanQualityApply)?;
    let snapshot = {
        let mut store = STORE.lock().await;
        let ids: std::collections::HashSet<&str> =
            config.targets.iter().map(|t| t.id.as_str()).collect();
        store.runtimes.retain(|id, _| ids.contains(id.as_str()));
        // 同一个 id 换了 WAN 或探测地址就不能沿用旧样本，否则历史会把两条路径混在一起。
        let changed: Vec<String> = config
            .targets
            .iter()
            .filter(|target| {
                store
                    .config
                    .targets
                    .iter()
                    .find(|previous| previous.id == target.id)
                    .map(|previous| previous.host != target.host || previous.iface != target.iface)
                    .unwrap_or(false)
            })
            .map(|target| target.id.clone())
            .collect();
        for id in changed {
            store.runtimes.insert(id, TargetRuntime::default());
        }
        store.config = config;
        snapshot_from(&store)
    };
    if snapshot.enabled {
        tokio::spawn(async {
            if let Err(error) = probe_cycle().await {
                tracing::warn!(%error, "wan quality probe after save failed");
            }
        });
    }
    LandscapeApiResp::success(snapshot)
}

#[utoipa::path(
    post,
    path = "/wan-quality/probe",
    tag = "System Config",
    operation_id = "probe_wan_quality",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanQualitySnapshot>)))
)]
pub async fn probe_wan_quality(
    State(_app): State<LandscapeApp>,
) -> LandscapeApiResult<WanQualitySnapshot> {
    probe_cycle().await.map_err(LandscapeApiError::WanQualityApply)?;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

pub fn get_wan_quality_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wan_quality))
        .routes(routes!(save_wan_quality))
        .routes(routes!(probe_wan_quality))
}

/// 后台自动探测；配置关闭时只休眠，不产生样本。
pub async fn run_wan_quality_loop() {
    loop {
        ensure_default_targets().await;
        let (enabled, interval) = {
            let store = STORE.lock().await;
            (store.config.enabled, store.config.interval_secs.clamp(5, 300))
        };
        if enabled && let Err(error) = probe_cycle().await {
            tracing::warn!(%error, "wan quality auto probe failed");
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_output() -> String {
        "PING 10.0.0.1 (10.0.0.1) 56(84) bytes of data.\n\
         64 bytes from 10.0.0.1: icmp_seq=1 ttl=64 time=0.123 ms\n\
         64 bytes from 10.0.0.1: icmp_seq=2 ttl=64 time=0.145 ms\n\
         64 bytes from 10.0.0.1: icmp_seq=3 ttl=64 time=0.131 ms\n\
         64 bytes from 10.0.0.1: icmp_seq=4 ttl=64 time=0.160 ms\n\
         \n--- 10.0.0.1 ping statistics ---\n\
         4 packets transmitted, 4 received, 0% packet loss, time 301ms\n\
         rtt min/avg/max/mdev = 0.123/0.139/0.160/0.014 ms\n"
            .to_string()
    }

    #[test]
    fn parses_full_ping_sample() {
        let stats = parse_ping(&full_output()).unwrap();
        assert_eq!(stats.sent, 4);
        assert_eq!(stats.received, 4);
        assert_eq!(stats.loss_pct, 0.0);
        assert_eq!(stats.rtt_avg_ms, Some(0.139));
        assert_eq!(stats.rtt_min_ms, Some(0.123));
        assert_eq!(stats.rtt_max_ms, Some(0.160));
        assert!(stats.jitter_ms.unwrap() > 0.0);
    }

    #[test]
    fn loss_is_real_sample_not_zero() {
        let output = "--- 10.0.0.9 ping statistics ---\n\
             4 packets transmitted, 0 received, 100% packet loss, time 3000ms\n";
        let stats = parse_ping(output).unwrap();
        assert_eq!(stats.loss_pct, 100.0);
        assert_eq!(stats.received, 0);
        assert!(stats.rtt_avg_ms.is_none());
        assert!(stats.rtt_min_ms.is_none());
        assert!(stats.jitter_ms.is_none());
    }

    #[test]
    fn unparsable_output_is_none() {
        assert!(parse_ping("ping: connect: Network is unreachable").is_none());
    }

    #[test]
    fn rejects_interval_out_of_range() {
        let input = WanQualityConfigInput { enabled: true, interval_secs: 2, targets: vec![] };
        assert!(validate_config(input).is_err());
    }

    #[test]
    fn rejects_shell_chars_in_host() {
        let input = WanQualityConfigInput {
            enabled: true,
            interval_secs: 30,
            targets: vec![WanQualityTargetInput {
                id: Some("bad".into()),
                label: "坏目标".into(),
                iface: Some("ens18".into()),
                host: "1.1.1.1;rm -rf /".into(),
                enabled: true,
            }],
        };
        assert!(validate_config(input).is_err());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let input = WanQualityConfigInput {
            enabled: true,
            interval_secs: 30,
            targets: vec![
                WanQualityTargetInput {
                    id: Some("a".into()),
                    label: "A".into(),
                    iface: None,
                    host: "10.0.0.1".into(),
                    enabled: true,
                },
                WanQualityTargetInput {
                    id: Some("a".into()),
                    label: "B".into(),
                    iface: None,
                    host: "10.0.0.2".into(),
                    enabled: true,
                },
            ],
        };
        assert!(validate_config(input).is_err());
    }
}
