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

use crate::api::ApiQuery;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "wan_quality.json";
const HISTORY_FILE: &str = "wan_quality_history.json";
const HISTORY_MAX: usize = 720;
const VIEW_SAMPLES: usize = 120;
const MAX_TARGETS: usize = 8;
const DEFAULT_INTERVAL_SECS: u64 = 30;

/// 24h 历史的落库粒度：5 分钟一桶 → 一天 288 桶/目标。原始样本环只用于「最近 n 笔」，
/// 24h 曲线与分段统计一律从桶上算，避免按 5 秒间隔存 17280 条/目标。
const BUCKET_SECS: u64 = 300;
const WINDOW_SECS: u64 = 86_400;
const SEGMENT_SECS: u64 = 14_400;
const THRESH_RTT_MS: f32 = 20.0;
const THRESH_LOSS_PCT: f32 = 1.0;
const THRESH_JITTER_MS: f32 = 3.0;
const BUCKET_FILE: &str = "wan_quality_buckets.json";

static STORE: Lazy<Mutex<Store>> = Lazy::new(|| {
    let config = load_config();
    let histories = load_history();
    let mut buckets = load_buckets();
    let now = now_secs();
    for list in buckets.values_mut() {
        let floor = now.saturating_sub(WINDOW_SECS);
        while list.first().map(|bucket| bucket.start + BUCKET_SECS <= floor).unwrap_or(false) {
            list.remove(0);
        }
    }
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
    Mutex::new(Store { config, runtimes, buckets, updated_at })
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
    /// 延迟均值（毫秒）。这一笔没测到 ICMP 回复时为 `null`，**不是 0 ms**：
    /// 100% 丢包的那一笔只有 `loss_pct`、没有延迟。
    pub rtt_avg_ms: Option<f32>,
    /// 延迟最小值（毫秒）；无有效回复时为 `null`，不拿 0 顶替。
    pub rtt_min_ms: Option<f32>,
    /// 延迟最大值（毫秒）；无有效回复时为 `null`，不拿 0 顶替。
    pub rtt_max_ms: Option<f32>,
    /// 抖动（毫秒），由相邻有效回复的差值算；有效样本不足两笔时为 `null`，不是 0 ms。
    pub jitter_ms: Option<f32>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityTargetView {
    pub id: String,
    pub label: String,
    pub iface: String,
    pub host: String,
    pub enabled: bool,
    /// 该目标最近一笔样本；`null` = 这个目标**还没出过样本**（不是「样本读数都是 0」）。
    pub latest: Option<WanQualitySample>,
    pub samples: Vec<WanQualitySample>,
    /// 最近一次探测失败的原因；`null` = 没有留下失败记录，**不等于探测成功**
    /// （成功要看 `latest` 是否非空且 `loss_pct` 合理）。
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualitySnapshot {
    pub enabled: bool,
    pub interval_secs: u64,
    /// 快照最近写入时间（秒）；`null` = 到现在一次都没写过快照。
    pub updated_at: Option<u64>,
    pub targets: Vec<WanQualityTargetView>,
    /// 本机是否有可执行的 `ping`；没有时只能保存配置，探测会报错。
    pub probe_available: bool,
}

/// 一个 5 分钟桶的读数。缺样本时 `rtt_*` / `jitter_*` / `loss_pct` 保持 `None`，
/// 不拿 0 顶替——100% 丢包的那一桶只有丢包率、没有延迟。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityBucketView {
    pub start: u64,
    pub samples: u32,
    pub rtt_avg_ms: Option<f32>,
    pub rtt_max_ms: Option<f32>,
    pub jitter_avg_ms: Option<f32>,
    pub loss_pct: Option<f32>,
    /// 桶内超阈样本数（延迟 > 20ms 或丢包 > 1% 或抖动 > 3ms，任一即计一次）。
    pub over: u32,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityThresholds {
    pub rtt_ms: f32,
    pub loss_pct: f32,
    pub jitter_ms: f32,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualitySegmentView {
    pub start: u64,
    pub end: u64,
    pub samples: u32,
    pub rtt_avg_ms: Option<f32>,
    pub rtt_max_ms: Option<f32>,
    pub worst_at: Option<u64>,
    pub jitter_avg_ms: Option<f32>,
    pub loss_pct: Option<f32>,
    pub over: u32,
    /// 这一段是否走满；今日未走完的最后一段为 `false`。
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualitySummaryView {
    pub samples: u32,
    pub rtt_avg_ms: Option<f32>,
    pub rtt_max_ms: Option<f32>,
    pub worst_at: Option<u64>,
    pub jitter_avg_ms: Option<f32>,
    pub loss_pct: Option<f32>,
    pub over: u32,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityCoverageView {
    /// 窗口内应有的桶数（24h / 5min = 288）。
    pub expected_buckets: u32,
    /// 真有样本的桶数；界面按它算覆盖率，缺数据的时段不画成 0。
    pub covered_buckets: u32,
    pub samples: u32,
    pub from: Option<u64>,
    pub to: Option<u64>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanQualityHistoryView {
    pub target: String,
    pub label: String,
    pub iface: String,
    pub host: String,
    pub window_secs: u64,
    pub bucket_secs: u64,
    pub segment_secs: u64,
    pub thresholds: WanQualityThresholds,
    pub summary: WanQualitySummaryView,
    pub coverage: WanQualityCoverageView,
    /// 三线（延迟均值 / 抖动均值 / 丢包）同一时间轴，按下标逐点对齐。
    pub series: Vec<WanQualityBucketView>,
    pub segments: Vec<WanQualitySegmentView>,
}

#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct WanQualityHistoryQuery {
    /// 不传时取第一个已启用目标；传了不存在的 id 回 404。
    pub target: Option<String>,
    /// 窗口秒数，只接受 3600–86400，缺省 86400。
    pub window_secs: Option<u64>,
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
    buckets: BTreeMap<String, Vec<Bucket>>,
    updated_at: Option<u64>,
}

#[derive(Default)]
struct TargetRuntime {
    latest: Option<WanQualitySample>,
    samples: std::collections::VecDeque<WanQualitySample>,
    last_error: Option<String>,
}

/// 记一笔新样本并按 HISTORY_MAX 截断（AGENTS §11 硬句 R-636555d1）：每个目标最多 720 条。
fn record_sample(runtime: &mut TargetRuntime, sample: WanQualitySample) {
    runtime.latest = Some(sample.clone());
    runtime.samples.push_back(sample);
    while runtime.samples.len() > HISTORY_MAX {
        runtime.samples.pop_front();
    }
}

/// 同一个 id 改了 host 或 iface 的目标 id 列表：这些目标旧样本必须清空，两条 WAN 的历史不能混。
fn changed_target_ids(previous: &[WanQualityTarget], next: &[WanQualityTarget]) -> Vec<String> {
    next.iter()
        .filter(|target| {
            previous
                .iter()
                .find(|old| old.id == target.id)
                .map(|old| old.host != target.host || old.iface != target.iface)
                .unwrap_or(false)
        })
        .map(|target| target.id.clone())
        .collect()
}

#[derive(Default, Serialize, Deserialize)]
struct HistoryFile {
    targets: BTreeMap<String, Vec<WanQualitySample>>,
}

/// 24h 历史的存储单元：5 分钟一桶，桶内只留聚合量，落库文件因此只有几十 KB。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Bucket {
    start: u64,
    samples: u32,
    rtt_sum: f64,
    rtt_n: u32,
    rtt_max: Option<f32>,
    jitter_sum: f64,
    jitter_n: u32,
    loss_sum: f64,
    loss_max: f32,
    over: u32,
}

impl Bucket {
    fn new(start: u64) -> Self {
        Self { start, ..Default::default() }
    }

    fn add(&mut self, sample: &WanQualitySample) {
        self.samples += 1;
        self.loss_sum += sample.loss_pct as f64;
        self.loss_max = self.loss_max.max(sample.loss_pct);
        if let Some(rtt) = sample.rtt_avg_ms {
            self.rtt_sum += rtt as f64;
            self.rtt_n += 1;
            self.rtt_max = Some(self.rtt_max.map_or(rtt, |value| value.max(rtt)));
        }
        if let Some(jitter) = sample.jitter_ms {
            self.jitter_sum += jitter as f64;
            self.jitter_n += 1;
        }
        let over_rtt = sample.rtt_avg_ms.map(|value| value > THRESH_RTT_MS).unwrap_or(false);
        let over_jitter = sample.jitter_ms.map(|value| value > THRESH_JITTER_MS).unwrap_or(false);
        if over_rtt || over_jitter || sample.loss_pct > THRESH_LOSS_PCT {
            self.over += 1;
        }
    }

    fn view(&self) -> WanQualityBucketView {
        WanQualityBucketView {
            start: self.start,
            samples: self.samples,
            rtt_avg_ms: mean(self.rtt_sum, self.rtt_n),
            rtt_max_ms: self.rtt_max.map(round2),
            jitter_avg_ms: mean(self.jitter_sum, self.jitter_n),
            loss_pct: if self.samples == 0 {
                None
            } else {
                Some(round2(self.loss_sum as f32 / self.samples as f32))
            },
            over: self.over,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct BucketFile {
    targets: BTreeMap<String, Vec<Bucket>>,
}

fn mean(sum: f64, count: u32) -> Option<f32> {
    if count == 0 { None } else { Some(round2((sum / count as f64) as f32)) }
}

/// 把若干桶合成一段读数；没有样本的桶不参与均值，也不把丢包写成 0。
fn aggregate(buckets: &[&Bucket]) -> WanQualitySummaryView {
    let mut samples = 0u32;
    let mut rtt_sum = 0f64;
    let mut rtt_n = 0u32;
    let mut rtt_max: Option<f32> = None;
    let mut worst_at: Option<u64> = None;
    let mut jitter_sum = 0f64;
    let mut jitter_n = 0u32;
    let mut loss_sum = 0f64;
    let mut over = 0u32;
    for bucket in buckets {
        if bucket.samples == 0 {
            continue;
        }
        samples += bucket.samples;
        rtt_sum += bucket.rtt_sum;
        rtt_n += bucket.rtt_n;
        jitter_sum += bucket.jitter_sum;
        jitter_n += bucket.jitter_n;
        loss_sum += bucket.loss_sum;
        over += bucket.over;
        if let Some(value) = bucket.rtt_max
            && rtt_max.map(|current| value > current).unwrap_or(true)
        {
            rtt_max = Some(value);
            worst_at = Some(bucket.start);
        }
    }
    WanQualitySummaryView {
        samples,
        rtt_avg_ms: mean(rtt_sum, rtt_n),
        rtt_max_ms: rtt_max.map(round2),
        worst_at,
        jitter_avg_ms: mean(jitter_sum, jitter_n),
        loss_pct: if samples == 0 {
            None
        } else {
            Some(round2((loss_sum / samples as f64) as f32))
        },
        over,
    }
}

/// 分段边界对齐本地整点（默认 4 小时一段），窗口起点与「今日未走完」会造成首尾两段不满。
fn segment_starts(from: u64, now: u64, offset_secs: i64) -> Vec<u64> {
    let local_from = from as i64 + offset_secs;
    let anchored = local_from - local_from.rem_euclid(SEGMENT_SECS as i64);
    let mut starts = Vec::new();
    let mut cursor = anchored;
    while cursor - offset_secs < now as i64 && starts.len() < 8 {
        starts.push((cursor - offset_secs).max(0) as u64);
        cursor += SEGMENT_SECS as i64;
    }
    starts
}

fn build_history(
    target: &WanQualityTarget,
    buckets: &[Bucket],
    now: u64,
    offset_secs: i64,
    window_secs: u64,
) -> WanQualityHistoryView {
    let window_secs = window_secs.clamp(3600, WINDOW_SECS);
    let from = now.saturating_sub(window_secs);
    let selected: Vec<&Bucket> = buckets
        .iter()
        .filter(|bucket| bucket.start + BUCKET_SECS > from && bucket.start <= now)
        .collect();
    let series: Vec<WanQualityBucketView> = selected.iter().map(|bucket| bucket.view()).collect();
    let summary = aggregate(&selected);
    let covered = selected.iter().filter(|bucket| bucket.samples > 0).count() as u32;
    let coverage = WanQualityCoverageView {
        expected_buckets: (window_secs / BUCKET_SECS) as u32,
        covered_buckets: covered,
        samples: summary.samples,
        from: selected.iter().find(|bucket| bucket.samples > 0).map(|bucket| bucket.start),
        to: selected
            .iter()
            .rev()
            .find(|bucket| bucket.samples > 0)
            .map(|bucket| bucket.start + BUCKET_SECS),
    };
    let starts = segment_starts(from, now, offset_secs);
    let mut segments = Vec::new();
    for start in starts {
        let in_segment: Vec<&Bucket> = selected
            .iter()
            .filter(|bucket| bucket.start >= start && bucket.start < start + SEGMENT_SECS)
            .copied()
            .collect();
        let stats = aggregate(&in_segment);
        segments.push(WanQualitySegmentView {
            start,
            end: start + SEGMENT_SECS,
            samples: stats.samples,
            rtt_avg_ms: stats.rtt_avg_ms,
            rtt_max_ms: stats.rtt_max_ms,
            worst_at: stats.worst_at,
            jitter_avg_ms: stats.jitter_avg_ms,
            loss_pct: stats.loss_pct,
            over: stats.over,
            complete: start >= from && start + SEGMENT_SECS <= now,
        });
    }
    WanQualityHistoryView {
        target: target.id.clone(),
        label: target.label.clone(),
        iface: target.iface.clone(),
        host: target.host.clone(),
        window_secs,
        bucket_secs: BUCKET_SECS,
        segment_secs: SEGMENT_SECS,
        thresholds: WanQualityThresholds {
            rtt_ms: THRESH_RTT_MS,
            loss_pct: THRESH_LOSS_PCT,
            jitter_ms: THRESH_JITTER_MS,
        },
        summary,
        coverage,
        series,
        segments,
    }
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

fn bucket_path() -> PathBuf {
    LAND_HOME_PATH.join(BUCKET_FILE)
}

fn load_buckets() -> BTreeMap<String, Vec<Bucket>> {
    let path = bucket_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return BTreeMap::new();
    };
    serde_json::from_str::<BucketFile>(&raw).map(|file| file.targets).unwrap_or_default()
}

/// 一条样本落进当前 5 分钟桶；跨桶时新开一个，超过 24h 的老桶从队头丢掉。
fn push_bucket(list: &mut Vec<Bucket>, sample: &WanQualitySample, now: u64) {
    let start = sample.ts - sample.ts % BUCKET_SECS;
    match list.last_mut() {
        Some(last) if last.start == start => last.add(sample),
        _ => {
            let mut bucket = Bucket::new(start);
            bucket.add(sample);
            list.push(bucket);
        }
    }
    let floor = now.saturating_sub(WINDOW_SECS);
    while list.first().map(|bucket| bucket.start + BUCKET_SECS <= floor).unwrap_or(false) {
        list.remove(0);
    }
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
    default_targets_from(detect_default_route())
}

/// 由解析出的默认路由生成两个默认目标；没有默认路由时不造目标（AGENTS §11 硬句 R-b61b885e）。
fn default_targets_from(route: Option<(String, String)>) -> Vec<WanQualityTarget> {
    let Some((iface, gateway)) = route else {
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
    parse_default_route(&raw)
}

/// 从 `/proc/net/route` 文本里取 metric 最小的 IPv4 默认路由（`Destination=00000000` 且 flag 的
/// `RTF_UP` 位为 1）；网关列是主机字节序的小端十六进制。
fn parse_default_route(raw: &str) -> Option<(String, String)> {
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
    let buckets_file: BucketFile;
    {
        let mut store = STORE.lock().await;
        for (id, result) in results {
            let sample = match result {
                Ok(Some(stats)) => {
                    let sample = sample_from_stats(stats);
                    let runtime = store.runtimes.entry(id.clone()).or_default();
                    record_sample(runtime, sample.clone());
                    runtime.last_error = None;
                    Some(sample)
                }
                Ok(None) => {
                    store.runtimes.entry(id.clone()).or_default().last_error =
                        Some("没有收到有效探测样本".into());
                    None
                }
                Err(error) => {
                    store.runtimes.entry(id.clone()).or_default().last_error = Some(error);
                    None
                }
            };
            if let Some(sample) = sample {
                push_bucket(store.buckets.entry(id).or_default(), &sample, now);
            }
        }
        store.updated_at = Some(now);
        for (id, runtime) in &store.runtimes {
            history.targets.insert(id.clone(), runtime.samples.iter().cloned().collect());
        }
        buckets_file = BucketFile { targets: store.buckets.clone() };
    }
    persist_json(&history_path(), &history).await?;
    persist_json(&bucket_path(), &buckets_file).await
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
        store.buckets.retain(|id, _| ids.contains(id.as_str()));
        // 同一个 id 换了 WAN 或探测地址就不能沿用旧样本，否则历史会把两条路径混在一起。
        let changed = changed_target_ids(&store.config.targets, &config.targets);
        for id in changed {
            store.runtimes.insert(id.clone(), TargetRuntime::default());
            store.buckets.remove(&id);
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

#[utoipa::path(
    get,
    path = "/wan-quality/history",
    tag = "System Config",
    operation_id = "get_wan_quality_history",
    params(
        ("target" = Option<String>, Query, description = "探测目标 id；缺省取第一个已启用目标"),
        ("window_secs" = Option<u64>, Query, description = "窗口秒数 3600–86400，缺省 86400")
    ),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanQualityHistoryView>)))
)]
pub async fn get_wan_quality_history(
    ApiQuery(query): ApiQuery<WanQualityHistoryQuery>,
) -> LandscapeApiResult<WanQualityHistoryView> {
    ensure_default_targets().await;
    let store = STORE.lock().await;
    let wanted = query.target.as_deref().map(str::trim).filter(|id| !id.is_empty());
    let target = match wanted {
        Some(id) => {
            store.config.targets.iter().find(|target| target.id == id).ok_or_else(|| {
                LandscapeApiError::WanQualityNotFound(format!("目标 `{id}` 不存在"))
            })?
        }
        None => store
            .config
            .targets
            .iter()
            .find(|target| target.enabled)
            .or_else(|| store.config.targets.first())
            .ok_or_else(|| LandscapeApiError::WanQualityNotFound("还没有配置探测目标".into()))?,
    };
    let buckets = store.buckets.get(&target.id).cloned().unwrap_or_default();
    let now = now_secs();
    let offset_secs = chrono::Local::now().offset().local_minus_utc() as i64;
    let window_secs = query.window_secs.unwrap_or(WINDOW_SECS);
    LandscapeApiResp::success(build_history(target, &buckets, now, offset_secs, window_secs))
}

pub fn get_wan_quality_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wan_quality))
        .routes(routes!(get_wan_quality_history))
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

    /// AGENTS §11 硬句 R-b61b885e：`/proc/net/route` 里只认 Destination 全零且带 RTF_UP 的
    /// IPv4 默认路由，metric 最小者胜；网关列按小端十六进制解出点分十进地址。
    #[test]
    fn default_route_uses_lowest_metric_gateway() {
        let header =
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n";
        let raw = format!(
            "{header}\
             eth0\t00000000\t0100000A\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
             eth1\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
             eth2\t0001A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n\
             eth3\t00000000\t0200000A\t0001\t0\t0\t1\t00000000\t0\t0\t0\n"
        );
        assert_eq!(
            parse_default_route(&raw),
            Some(("eth1".to_string(), "192.168.1.1".to_string()))
        );
        assert_eq!(parse_default_route(header), None);
    }

    /// AGENTS §11 硬句 R-b61b885e：默认目标固定为「默认网关」+「公网 1.1.1.1」两个、同绑该
    /// WAN 接口；没有默认路由时不造目标。
    #[test]
    fn default_targets_follow_detected_route() {
        let targets = default_targets_from(Some(("eth1".into(), "192.168.1.1".into())));
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].id, "gateway");
        assert_eq!(targets[0].label, "默认网关");
        assert_eq!(targets[0].host, "192.168.1.1");
        assert_eq!(targets[0].iface, "eth1");
        assert_eq!(targets[1].id, "public");
        assert_eq!(targets[1].label, "公网 1.1.1.1");
        assert_eq!(targets[1].host, "1.1.1.1");
        assert_eq!(targets[1].iface, "eth1");
        assert!(targets.iter().all(|t| t.enabled));
        assert!(default_targets_from(None).is_empty());
    }

    fn target_input(id: &str, host: &str, iface: Option<&str>) -> WanQualityTargetInput {
        WanQualityTargetInput {
            id: Some(id.into()),
            label: format!("目标 {id}"),
            iface: iface.map(str::to_string),
            host: host.into(),
            enabled: true,
        }
    }

    /// AGENTS §11 硬句 R-b61b885e：最多 8 个目标；id 只允许小写字母/数字/短横线/下划线；
    /// host 只允许字母数字点冒号短横线/下划线；非空接口在 Linux 下必须存在。
    #[test]
    fn config_bounds_targets_ids_hosts_and_iface() {
        let nine: Vec<WanQualityTargetInput> =
            (0..9).map(|i| target_input(&format!("t{i}"), "1.1.1.1", None)).collect();
        assert!(
            validate_config(WanQualityConfigInput {
                enabled: true,
                interval_secs: 30,
                targets: nine,
            })
            .is_err()
        );

        let eight: Vec<WanQualityTargetInput> =
            (0..8).map(|i| target_input(&format!("t{i}"), "1.1.1.1", None)).collect();
        assert!(
            validate_config(WanQualityConfigInput {
                enabled: false,
                interval_secs: 300,
                targets: eight,
            })
            .is_ok()
        );

        let bad_id = validate_config(WanQualityConfigInput {
            enabled: true,
            interval_secs: 30,
            targets: vec![target_input("Bad ID", "1.1.1.1", None)],
        });
        assert!(bad_id.is_err());

        let bad_host = validate_config(WanQualityConfigInput {
            enabled: true,
            interval_secs: 30,
            targets: vec![target_input("ok", "1.1.1.1|x", None)],
        });
        assert!(bad_host.is_err());

        #[cfg(target_os = "linux")]
        {
            let missing_iface = validate_config(WanQualityConfigInput {
                enabled: true,
                interval_secs: 30,
                targets: vec![target_input("ok", "1.1.1.1", Some("ostium-no-such-iface"))],
            });
            assert!(missing_iface.is_err());
        }
    }

    /// AGENTS §11 硬句 R-636555d1：落盘目录 0700、文件 0600、临时文件改名原子替换；
    /// 配置文件名为 `wan_quality.json`、历史为 `wan_quality_history.json`。
    #[tokio::test]
    async fn persist_json_writes_private_dir_and_atomic_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state").join("wan_quality.json");
        persist_json(&path, &serde_json::json!({ "version": 1 })).await.unwrap();
        assert!(path.is_file());
        assert!(!path.with_extension("json.tmp").exists());
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"version\": 1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode =
                fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }
        assert_eq!(config_path().file_name().unwrap(), "wan_quality.json");
        assert_eq!(history_path().file_name().unwrap(), "wan_quality_history.json");
        assert_eq!(bucket_path().file_name().unwrap(), "wan_quality_buckets.json");
    }

    /// AGENTS §11 硬句 R-636555d1：每个目标最多留 720 条样本，接口只回最近 120 条。
    #[test]
    fn history_caps_at_max_and_view_returns_last_120() {
        let mut runtime = TargetRuntime::default();
        let total = HISTORY_MAX as u64 + 5;
        for ts in 1..=total {
            record_sample(&mut runtime, sample_at(ts, Some(0.1), 0.0, None));
        }
        assert_eq!(runtime.samples.len(), HISTORY_MAX);
        assert_eq!(runtime.samples.front().unwrap().ts, 6);
        assert_eq!(runtime.latest.as_ref().unwrap().ts, total);

        let store = Store {
            config: WanQualityConfig {
                enabled: true,
                interval_secs: 30,
                targets: vec![target_fixture()],
            },
            runtimes: BTreeMap::from([("public".to_string(), runtime)]),
            ..Store::default()
        };
        let snapshot = snapshot_from(&store);
        let samples = &snapshot.targets[0].samples;
        assert_eq!(samples.len(), VIEW_SAMPLES);
        assert_eq!(samples.first().unwrap().ts, total - VIEW_SAMPLES as u64 + 1);
        assert_eq!(samples.last().unwrap().ts, total);
    }

    /// AGENTS §11 硬句 R-636555d1：同一个 id 改 host 或 iface 才清旧样本；只改名称、
    /// 新增或删除目标都不触发清理。
    #[test]
    fn changed_target_ids_reset_only_when_host_or_iface_changes() {
        let previous = vec![target_fixture()];
        assert!(changed_target_ids(&previous, &previous).is_empty());

        let mut renamed = target_fixture();
        renamed.label = "换个名字".into();
        assert!(changed_target_ids(&previous, &[renamed]).is_empty());

        let mut added = previous.clone();
        added.push(WanQualityTarget {
            id: "second".into(),
            label: "第二条".into(),
            iface: "eth1".into(),
            host: "8.8.8.8".into(),
            enabled: true,
        });
        assert!(changed_target_ids(&previous, &added).is_empty());

        let mut moved_host = target_fixture();
        moved_host.host = "8.8.8.8".into();
        assert_eq!(changed_target_ids(&previous, &[moved_host]), vec!["public".to_string()]);

        let mut moved_iface = target_fixture();
        moved_iface.iface = "eth1".into();
        assert_eq!(changed_target_ids(&previous, &[moved_iface]), vec!["public".to_string()]);
    }

    fn sample_at(ts: u64, rtt: Option<f32>, loss: f32, jitter: Option<f32>) -> WanQualitySample {
        WanQualitySample {
            ts,
            sent: 4,
            received: if rtt.is_some() { 4 } else { 0 },
            loss_pct: loss,
            rtt_avg_ms: rtt,
            rtt_min_ms: rtt,
            rtt_max_ms: rtt,
            jitter_ms: jitter,
        }
    }

    fn target_fixture() -> WanQualityTarget {
        WanQualityTarget {
            id: "public".into(),
            label: "公网".into(),
            iface: "eth0".into(),
            host: "1.1.1.1".into(),
            enabled: true,
        }
    }

    #[test]
    fn bucket_averages_and_counts_over_threshold_once_per_sample() {
        let mut bucket = Bucket::new(0);
        bucket.add(&sample_at(10, Some(10.0), 0.0, Some(1.0)));
        bucket.add(&sample_at(20, Some(30.0), 2.0, Some(4.0)));
        let view = bucket.view();
        assert_eq!(view.samples, 2);
        assert_eq!(view.rtt_avg_ms, Some(20.0));
        assert_eq!(view.rtt_max_ms, Some(30.0));
        assert_eq!(view.jitter_avg_ms, Some(2.5));
        assert_eq!(view.loss_pct, Some(1.0));
        assert_eq!(view.over, 1, "第二条三项全超阈仍只算一次超阈");
    }

    #[test]
    fn loss_only_bucket_reports_no_latency() {
        let mut bucket = Bucket::new(0);
        bucket.add(&sample_at(1, None, 100.0, None));
        let view = bucket.view();
        assert_eq!(view.rtt_avg_ms, None);
        assert_eq!(view.rtt_max_ms, None);
        assert_eq!(view.jitter_avg_ms, None);
        assert_eq!(view.loss_pct, Some(100.0));
        assert_eq!(view.over, 1);
    }

    #[test]
    fn push_bucket_aggregates_within_bucket_and_drops_beyond_window() {
        let mut list = Vec::new();
        push_bucket(&mut list, &sample_at(301, Some(9.0), 0.0, Some(0.5)), 301);
        push_bucket(&mut list, &sample_at(302, Some(11.0), 0.0, Some(0.5)), 302);
        assert_eq!(list.len(), 1, "同一 5 分钟桶应累加");
        assert_eq!(list[0].samples, 2);
        push_bucket(&mut list, &sample_at(601, Some(9.0), 0.0, Some(0.5)), 601);
        assert_eq!(list.len(), 2);
        let late = 601 + WINDOW_SECS;
        push_bucket(&mut list, &sample_at(late, Some(9.0), 0.0, Some(0.5)), late);
        assert_eq!(list.len(), 2, "超过 24h 的老桶从队头丢掉");
        assert!(list[0].start >= 600);
    }

    #[test]
    fn history_segments_snap_to_local_four_hour_boundaries() {
        let now = 1_798_000_000u64;
        let offset = 28_800i64;
        let starts = segment_starts(now - WINDOW_SECS, now, offset);
        assert!(starts.len() >= 6 && starts.len() <= 8, "24h 窗口应切出 6–8 段");
        for start in &starts {
            let local = *start as i64 + offset;
            assert_eq!(local.rem_euclid(SEGMENT_SECS as i64), 0, "段边界必须落在本地整 4 小时");
        }
        let last = *starts.last().unwrap();
        assert!(last <= now, "最后一段不能从未来开始");
        assert!(last + SEGMENT_SECS > now, "最后一段是「今日未走完」的那段");
    }

    #[test]
    fn history_reports_coverage_and_never_fills_gaps_with_zero() {
        let now = 1_798_000_000u64;
        let mut list = Vec::new();
        for index in 0..12u64 {
            let ts = now - 3600 + index * BUCKET_SECS;
            push_bucket(&mut list, &sample_at(ts, Some(10.0), 0.0, Some(1.0)), ts);
        }
        let view = build_history(&target_fixture(), &list, now, 28_800, WINDOW_SECS);
        assert_eq!(view.coverage.expected_buckets, 288);
        assert_eq!(view.coverage.covered_buckets, 12);
        assert_eq!(view.series.len(), 12, "只给有样本的桶，不给空桶补 0 点");
        assert_eq!(view.summary.rtt_avg_ms, Some(10.0));
        assert_eq!(view.summary.over, 0);
        assert!(view.segments.iter().any(|segment| !segment.complete), "未走完的段必须标 false");
        assert_eq!(view.segments.iter().map(|segment| segment.over).sum::<u32>(), 0);
    }

    #[test]
    fn history_clamps_window_and_stays_empty_without_samples() {
        let now = 1_798_000_000u64;
        let list: Vec<Bucket> = Vec::new();
        assert_eq!(build_history(&target_fixture(), &list, now, 0, 60).window_secs, 3600);
        assert_eq!(
            build_history(&target_fixture(), &list, now, 0, 999_999).window_secs,
            WINDOW_SECS
        );
        let view = build_history(&target_fixture(), &list, now, 0, WINDOW_SECS);
        assert!(view.series.is_empty());
        assert_eq!(view.summary.rtt_avg_ms, None);
        assert_eq!(view.summary.loss_pct, None);
        assert_eq!(view.coverage.covered_buckets, 0);
        assert!(view.segments.iter().all(|segment| segment.samples == 0));
    }
}
