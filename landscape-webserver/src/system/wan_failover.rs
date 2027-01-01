//! G2 WAN 故障转移：主动探测多条 WAN、按阈值切换默认出口、按迟滞回切，
//! 并用 conntrack 活动连接数守住回切粘性。
//!
//! 只切换 `Flow 0` 的默认出口（内核 IPv4 默认路由 + eBPF 默认槽）。显式 Flow
//! 指定的出口不受影响。默认关闭；关闭或配置无效时清空选择器，回到原有
//! “所有 default_route 链路参与”的行为。探测失败只记错误，不伪造成功。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::sys_service::route_service::RouteOwner;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::system::wan_quality::{PingStats, ping_host};

const CONFIG_FILE: &str = "wan_failover.json";
const STATE_FILE: &str = "wan_failover_state.json";
const EVENTS_FILE: &str = "wan_failover_events.json";
const EVENTS_MAX: usize = 200;
const MAX_STANDBY: usize = 4;
const DEFAULT_INTERVAL_SECS: u64 = 10;
const DEFAULT_FAILURE_ROUNDS: u8 = 3;
const DEFAULT_RECOVERY_ROUNDS: u8 = 3;
const DEFAULT_FAILBACK_HOLD_SECS: u64 = 300;
const DEFAULT_STICKY_IDLE_SECS: u64 = 60;
const DEFAULT_MAX_LOSS_PCT: f32 = 20.0;
const DEFAULT_PROBE_HOST: &str = "1.1.1.1";

static STORE: Lazy<Mutex<Store>> = Lazy::new(|| {
    let config = load_config();
    let state = load_state();
    let events = load_events();
    Mutex::new(Store {
        config,
        state,
        events,
        links: BTreeMap::new(),
        link_meta: BTreeMap::new(),
        active_sessions: None,
        sticky_state: "unknown".to_string(),
        sticky_idle_since: None,
        selection_applied: false,
        egress_ok: true,
    })
});
static CYCLE_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct WanFailoverConfig {
    pub enabled: bool,
    pub primary_link_id: Option<Uuid>,
    pub standby_link_ids: Vec<Uuid>,
    pub check_interval_secs: u64,
    pub failure_rounds: u8,
    pub recovery_rounds: u8,
    pub failback_hold_secs: u64,
    /// 回切前要求 WAN 侧活动连接数为 0；0 表示关闭粘性检查。
    pub sticky_idle_secs: u64,
    pub max_loss_pct: f32,
    /// 0 表示不按延迟判失败。
    pub max_rtt_ms: f32,
    pub probe_host: String,
}

impl Default for WanFailoverConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            primary_link_id: None,
            standby_link_ids: Vec::new(),
            check_interval_secs: DEFAULT_INTERVAL_SECS,
            failure_rounds: DEFAULT_FAILURE_ROUNDS,
            recovery_rounds: DEFAULT_RECOVERY_ROUNDS,
            failback_hold_secs: DEFAULT_FAILBACK_HOLD_SECS,
            sticky_idle_secs: DEFAULT_STICKY_IDLE_SECS,
            max_loss_pct: DEFAULT_MAX_LOSS_PCT,
            max_rtt_ms: 0.0,
            probe_host: DEFAULT_PROBE_HOST.to_string(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WanFailoverConfigInput {
    pub enabled: bool,
    pub primary_link_id: Option<Uuid>,
    #[serde(default)]
    pub standby_link_ids: Vec<Uuid>,
    pub check_interval_secs: u64,
    pub failure_rounds: u8,
    pub recovery_rounds: u8,
    pub failback_hold_secs: u64,
    pub sticky_idle_secs: u64,
    pub max_loss_pct: f32,
    pub max_rtt_ms: f32,
    pub probe_host: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WanFailoverState {
    Disabled,
    Normal,
    Degraded,
    Failover,
    WaitingPrimary,
    WaitingIdle,
    BothDown,
    Error,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanFailoverLinkView {
    pub link_id: Uuid,
    pub name: String,
    pub iface: String,
    pub role: String,
    /// 最近一轮探测是否健康。`null` = **尚未探测过**，不是「不健康」：
    /// 界面必须把未知与 false 分开表达，不能默认落成功色或失败色。
    pub healthy: Option<bool>,
    /// 同一轮探测的丢包率（%）。尚未探测为 `null`，不是 0%。
    pub loss_pct: Option<f32>,
    /// 同一轮探测的延迟均值（毫秒）。尚未探测为 `null`，不是 0 ms。
    pub rtt_avg_ms: Option<f32>,
    /// 同一轮探测的抖动（毫秒）。尚未探测或有效样本不足两笔为 `null`。
    pub jitter_ms: Option<f32>,
    pub consecutive_failures: u32,
    pub consecutive_successes: u32,
    /// 最近一次探测时间（秒）；`null` = 从未探测。
    pub last_probe_ts: Option<u64>,
    /// 最近一次探测失败的原因；`null` = 这一轮没留下失败记录，**不等于探测成功**
    /// （成功要看 `healthy`）。
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WanFailoverEvent {
    pub ts: u64,
    pub event_type: String,
    pub from_link: Option<Uuid>,
    pub to_link: Option<Uuid>,
    pub reason: String,
    pub result: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanFailoverSnapshot {
    pub enabled: bool,
    /// 配置里的主链路；`null` = 没有配置主链路（不是「主链路挂了」）。
    pub primary_link_id: Option<Uuid>,
    pub standby_link_ids: Vec<Uuid>,
    pub check_interval_secs: u64,
    pub failure_rounds: u8,
    pub recovery_rounds: u8,
    pub failback_hold_secs: u64,
    pub sticky_idle_secs: u64,
    pub max_loss_pct: f32,
    pub max_rtt_ms: f32,
    pub probe_host: String,
    /// 当前承载出口；`null` = 没有出口在跑（与「出口是主链路」不是一回事）。
    pub active_link_id: Option<Uuid>,
    pub state: WanFailoverState,
    pub state_label: String,
    pub state_reason: String,
    /// 进入当前状态的时间（秒）；`null` = 状态还没建立过（例如刚启动、还没判过一次）。
    pub state_since: Option<u64>,
    /// 最近一次切换的时间（秒）；`null` = 从未切换过。
    pub last_switch_ts: Option<u64>,
    /// 最近一次切换的原因；`null` = 从未切换过（不是「切换了但没说原因」）。
    pub last_switch_reason: Option<String>,
    /// 走当前出口的活动会话数；`null` = 读数拿不到（**不等于 0 条**）。
    pub active_sessions: Option<u32>,
    pub sticky_state: String,
    pub probe_available: bool,
    pub links: Vec<WanFailoverLinkView>,
    pub events: Vec<WanFailoverEvent>,
}

#[derive(Clone, Debug)]
struct ResolvedLink {
    link_id: Uuid,
    name: String,
    iface: String,
    role: String,
    /// 该链路默认目标的网关；探测前用它给 probe_host 加一条 host 路由，
    /// 使非当前出口的链路也能被单独探测（否则主机默认路由只指向当前出口）。
    probe_gateway: Option<Ipv4Addr>,
    dev_only_probe: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct LinkRuntime {
    healthy: Option<bool>,
    loss_pct: Option<f32>,
    rtt_avg_ms: Option<f32>,
    jitter_ms: Option<f32>,
    consecutive_failures: u32,
    consecutive_successes: u32,
    healthy_since: Option<u64>,
    last_probe_ts: Option<u64>,
    last_error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PersistedState {
    active_link_id: Option<Uuid>,
    last_switch_ts: Option<u64>,
    last_switch_reason: Option<String>,
    state: Option<WanFailoverState>,
    state_reason: String,
    state_since: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct EventsFile {
    events: Vec<WanFailoverEvent>,
}

struct Store {
    config: WanFailoverConfig,
    state: PersistedState,
    events: Vec<WanFailoverEvent>,
    links: BTreeMap<Uuid, LinkRuntime>,
    link_meta: BTreeMap<Uuid, (String, String, String)>,
    active_sessions: Option<u32>,
    sticky_state: String,
    sticky_idle_since: Option<u64>,
    selection_applied: bool,
    /// 上一轮「内核默认路由是否与当前出口一致」。用来把自愈/丢失各记一条事件，
    /// 而不是每轮刷屏。
    egress_ok: bool,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn state_path() -> PathBuf {
    LAND_HOME_PATH.join(STATE_FILE)
}

fn events_path() -> PathBuf {
    LAND_HOME_PATH.join(EVENTS_FILE)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn round2(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

fn load_config() -> WanFailoverConfig {
    let Ok(raw) = fs::read_to_string(config_path()) else {
        return WanFailoverConfig::default();
    };
    let mut config: WanFailoverConfig = serde_json::from_str(&raw).unwrap_or_default();
    clamp_config(&mut config);
    config
}

fn clamp_config(config: &mut WanFailoverConfig) {
    config.check_interval_secs = config.check_interval_secs.clamp(5, 60);
    config.failure_rounds = config.failure_rounds.clamp(1, 10);
    config.recovery_rounds = config.recovery_rounds.clamp(1, 10);
    config.failback_hold_secs = config.failback_hold_secs.clamp(30, 3600);
    config.sticky_idle_secs = config.sticky_idle_secs.min(600);
    config.max_loss_pct = config.max_loss_pct.clamp(0.0, 100.0);
    config.max_rtt_ms = config.max_rtt_ms.clamp(0.0, 5000.0);
    config.standby_link_ids.truncate(MAX_STANDBY);
}

fn load_state() -> PersistedState {
    let Ok(raw) = fs::read_to_string(state_path()) else {
        return PersistedState::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn load_events() -> Vec<WanFailoverEvent> {
    let Ok(raw) = fs::read_to_string(events_path()) else {
        return Vec::new();
    };
    let mut file: EventsFile = serde_json::from_str(&raw).unwrap_or_default();
    if file.events.len() > EVENTS_MAX {
        let start = file.events.len() - EVENTS_MAX;
        file.events.drain(0..start);
    }
    file.events
}

async fn persist_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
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

fn probe_available() -> bool {
    cfg!(target_os = "linux")
        && (Path::new("/usr/bin/ping").exists() || Path::new("/bin/ping").exists())
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == ':' || c == '-' || c == '_')
}

fn validate_config(input: WanFailoverConfigInput) -> Result<WanFailoverConfig, String> {
    if !(5..=60).contains(&input.check_interval_secs) {
        return Err("检测间隔必须为 5–60 秒".into());
    }
    if !(1..=10).contains(&input.failure_rounds) {
        return Err("失败轮数必须为 1–10".into());
    }
    if !(1..=10).contains(&input.recovery_rounds) {
        return Err("恢复轮数必须为 1–10".into());
    }
    if !(30..=3600).contains(&input.failback_hold_secs) {
        return Err("回切等待必须为 30–3600 秒".into());
    }
    if input.sticky_idle_secs > 600 {
        return Err("粘性空闲必须为 0–600 秒".into());
    }
    if !(0.0..=100.0).contains(&input.max_loss_pct) {
        return Err("最大丢包率必须为 0–100%".into());
    }
    if !(0.0..=5000.0).contains(&input.max_rtt_ms) {
        return Err("最大延迟必须为 0–5000 ms".into());
    }
    if !valid_host(input.probe_host.trim()) {
        return Err("探测地址只允许字母、数字、点、冒号、短横线与下划线，且不超过 253 字符".into());
    }
    let mut seen = HashSet::new();
    if let Some(primary) = input.primary_link_id
        && !seen.insert(primary)
    {
        return Err("主链路与备用链路不能重复".into());
    }
    for standby in &input.standby_link_ids {
        if !seen.insert(*standby) {
            return Err("主链路与备用链路不能重复".into());
        }
    }
    if input.enabled && input.primary_link_id.is_none() {
        return Err("启用自动切换前必须选择主链路".into());
    }
    let mut config = WanFailoverConfig {
        enabled: input.enabled,
        primary_link_id: input.primary_link_id,
        standby_link_ids: input.standby_link_ids,
        check_interval_secs: input.check_interval_secs,
        failure_rounds: input.failure_rounds,
        recovery_rounds: input.recovery_rounds,
        failback_hold_secs: input.failback_hold_secs,
        sticky_idle_secs: input.sticky_idle_secs,
        max_loss_pct: input.max_loss_pct,
        max_rtt_ms: input.max_rtt_ms,
        probe_host: input.probe_host.trim().to_string(),
    };
    clamp_config(&mut config);
    Ok(config)
}

async fn resolve_links(
    app: &LandscapeApp,
    config: &WanFailoverConfig,
) -> Result<Vec<ResolvedLink>, String> {
    let mut out = Vec::new();
    if let Some(primary) = config.primary_link_id {
        out.push(resolve_link(app, primary, "primary").await?);
    }
    for standby in &config.standby_link_ids {
        out.push(resolve_link(app, *standby, "standby").await?);
    }
    Ok(out)
}

async fn resolve_link(app: &LandscapeApp, id: Uuid, role: &str) -> Result<ResolvedLink, String> {
    let link = app
        .managed
        .wan_link_service
        .find_by_id(id)
        .await
        .map_err(|error| format!("读取 WAN 链路失败：{error}"))?
        .ok_or_else(|| format!("WAN 链路 `{id}` 不存在"))?;
    if !link.active() {
        return Err(format!("WAN 链路 `{}` 未启用", link.name));
    }
    let route = app.route_service.get_ipv4_wan_route(&RouteOwner::Link(id)).await;
    let (probe_gateway, dev_only_probe) = match route {
        Some(info) => match info.gateway_ip {
            IpAddr::V4(gateway) if !gateway.is_unspecified() => {
                (Some(gateway), info.dev_only_nexthop)
            }
            _ => (None, info.dev_only_nexthop),
        },
        None => (None, false),
    };
    Ok(ResolvedLink {
        link_id: id,
        name: if link.name.trim().is_empty() {
            link.attach_iface_name.clone()
        } else {
            link.name.clone()
        },
        iface: link.section_iface_name().to_string(),
        role: role.to_string(),
        probe_gateway,
        dev_only_probe,
    })
}

/// 给 `probe_host` 加/删一条仅走本链路的 host 路由。默认出口只有一个，
/// 非当前链路的探测若只靠 `ping -I` 会因主机默认路由指向别处而失败；这条
/// `/32` 让每条 WAN 都能按自己的网关被独立探测。返回是否真的装上。
async fn set_probe_host_route(link: &ResolvedLink, host: Ipv4Addr, add: bool) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let dest = format!("{host}/32");
    let mut command = tokio::process::Command::new("ip");
    command.arg("route").arg(if add { "add" } else { "del" }).arg(&dest);
    if let Some(gateway) = link.probe_gateway {
        command.arg("via").arg(gateway.to_string());
    } else if !link.dev_only_probe {
        return false;
    }
    command.arg("dev").arg(&link.iface);
    command.status().await.map(|status| status.success()).unwrap_or(false)
}

async fn probe_link(link: &ResolvedLink, config: &WanFailoverConfig) -> LinkRuntime {
    let ts = now_secs();
    let host_ip = config.probe_host.parse::<Ipv4Addr>().ok();
    let route_installed = match host_ip {
        Some(host) => set_probe_host_route(link, host, true).await,
        None => false,
    };
    let result = ping_host(&link.iface, &config.probe_host, 3).await;
    if route_installed && let Some(host) = host_ip {
        // host 路由只服务于本轮探测；失败也尝试清掉，避免残留影响主机路由。
        let _ = set_probe_host_route(link, host, false).await;
    }
    probe_runtime_from(result, config, ts)
}

/// 把一轮 `ping_host` 结果翻译成链路运行态。
///
/// 判据只有一句：失败必须带得走的原因。成功样本要给出丢包/延迟读数，
/// 100% 丢包样本要判不健康并把「丢包多少、阈值多少」写进 `last_error`，
/// `ping_host` 返回的 Err（接口不存在、目标不可达）原样透出，不许换成
/// 一句「探测失败」把原因吞掉。抽成纯函数就是为了这条能被单测直接喂样本。
fn probe_runtime_from(
    result: Result<Option<PingStats>, String>,
    config: &WanFailoverConfig,
    ts: u64,
) -> LinkRuntime {
    match result {
        Ok(Some(stats)) => {
            let loss_bad = stats.loss_pct > config.max_loss_pct;
            let rtt_bad = config.max_rtt_ms > 0.0
                && stats.rtt_avg_ms.map(|rtt| rtt > config.max_rtt_ms).unwrap_or(true);
            let healthy = !loss_bad && !rtt_bad;
            let error = if loss_bad {
                Some(format!("丢包 {:.1}% 超过阈值 {:.1}%", stats.loss_pct, config.max_loss_pct))
            } else if rtt_bad {
                Some(format!(
                    "平均延迟 {} 超过阈值 {:.0} ms",
                    stats.rtt_avg_ms.map(|v| format!("{v:.1} ms")).unwrap_or_else(|| "缺失".into()),
                    config.max_rtt_ms
                ))
            } else {
                None
            };
            LinkRuntime {
                healthy: Some(healthy),
                loss_pct: Some(round2(stats.loss_pct)),
                rtt_avg_ms: stats.rtt_avg_ms.map(round2),
                jitter_ms: stats.jitter_ms.map(round2),
                last_probe_ts: Some(ts),
                last_error: error,
                ..LinkRuntime::default()
            }
        }
        Ok(None) => LinkRuntime {
            healthy: Some(false),
            loss_pct: Some(100.0),
            last_probe_ts: Some(ts),
            last_error: Some("ping 无统计输出".into()),
            ..LinkRuntime::default()
        },
        Err(error) => LinkRuntime {
            healthy: Some(false),
            last_probe_ts: Some(ts),
            last_error: Some(error),
            ..LinkRuntime::default()
        },
    }
}

fn apply_probe(state: &mut LinkRuntime, probe: LinkRuntime, now: u64) {
    state.loss_pct = probe.loss_pct;
    state.rtt_avg_ms = probe.rtt_avg_ms;
    state.jitter_ms = probe.jitter_ms;
    state.last_probe_ts = probe.last_probe_ts;
    state.last_error = probe.last_error;
    state.healthy = probe.healthy;
    match probe.healthy {
        Some(true) => {
            state.consecutive_successes = state.consecutive_successes.saturating_add(1);
            state.consecutive_failures = 0;
            state.healthy_since.get_or_insert(now);
        }
        Some(false) => {
            state.consecutive_failures = state.consecutive_failures.saturating_add(1);
            state.consecutive_successes = 0;
            state.healthy_since = None;
        }
        None => {}
    }
}

fn is_healthy(store: &Store, id: Uuid) -> bool {
    store.links.get(&id).and_then(|link| link.healthy) == Some(true)
}

fn failures(store: &Store, id: Uuid) -> u32 {
    store.links.get(&id).map(|link| link.consecutive_failures).unwrap_or(0)
}

fn successes(store: &Store, id: Uuid) -> u32 {
    store.links.get(&id).map(|link| link.consecutive_successes).unwrap_or(0)
}

fn healthy_since(store: &Store, id: Uuid) -> Option<u64> {
    store.links.get(&id).and_then(|link| link.healthy_since)
}

fn next_healthy_standby(store: &Store, active: Uuid) -> Option<Uuid> {
    store.config.standby_link_ids.iter().copied().find(|id| *id != active && is_healthy(store, *id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FailbackGate {
    WaitIdle,
    Switch,
}

fn failback_gate(idle_held: bool, sticky_idle_secs: u64) -> FailbackGate {
    if sticky_idle_secs == 0 || idle_held { FailbackGate::Switch } else { FailbackGate::WaitIdle }
}

fn switch_active(store: &mut Store, to: Uuid, reason: &str, event_type: &str, now: u64) {
    let from = store.state.active_link_id;
    if from == Some(to) {
        return;
    }
    store.state.active_link_id = Some(to);
    store.state.last_switch_ts = Some(now);
    store.state.last_switch_reason = Some(reason.to_string());
    store.state.state_since = Some(now);
    store.events.push(WanFailoverEvent {
        ts: now,
        event_type: event_type.to_string(),
        from_link: from,
        to_link: Some(to),
        reason: reason.to_string(),
        result: "success".to_string(),
        detail: format!(
            "active {} -> {}",
            from.map(|id| id.to_string()).unwrap_or_else(|| "none".into()),
            to
        ),
    });
    trim_events(store);
}

fn trim_events(store: &mut Store) {
    if store.events.len() > EVENTS_MAX {
        let start = store.events.len() - EVENTS_MAX;
        store.events.drain(0..start);
    }
}

fn push_event(
    store: &mut Store,
    event_type: &str,
    reason: &str,
    result: &str,
    detail: String,
    from: Option<Uuid>,
    to: Option<Uuid>,
) {
    store.events.push(WanFailoverEvent {
        ts: now_secs(),
        event_type: event_type.to_string(),
        from_link: from,
        to_link: to,
        reason: reason.to_string(),
        result: result.to_string(),
        detail,
    });
    trim_events(store);
}

fn set_state(store: &mut Store, state: WanFailoverState, reason: String) {
    if store.state.state != Some(state) || store.state.state_reason != reason {
        store.state.state = Some(state);
        store.state.state_reason = reason;
        store.state.state_since = Some(now_secs());
    }
}

async fn count_active_wan_sessions(app: &LandscapeApp) -> Result<u32, String> {
    let cidrs = app.route_service.get_ipv4_lan_cidrs().await;
    if cidrs.is_empty() {
        return Ok(0);
    }
    let raw = tokio::fs::read_to_string("/proc/net/nf_conntrack")
        .await
        .map_err(|error| format!("读取 conntrack 失败：{error}"))?;
    Ok(count_sessions_in(&raw, &cidrs))
}

/// 数 WAN 侧活动连接：目的不在 LAN 网段、且不处于关闭态。
/// 一行 conntrack 就是一条连接，不能按行首前缀去重（同一协议/超时的行首完全相同）。
fn count_sessions_in(raw: &str, cidrs: &[(Ipv4Addr, u8)]) -> u32 {
    let mut count = 0u32;
    for line in raw.lines().take(20_000) {
        if line.contains("TIME_WAIT")
            || line.contains("CLOSE_WAIT")
            || line.contains("CLOSE ")
            || line.contains("LAST_ACK")
        {
            continue;
        }
        if field_ip(line, "src=").is_none() {
            continue;
        }
        let Some(dst) = field_ip(line, "dst=") else {
            continue;
        };
        if cidrs.iter().any(|(base, prefix)| cidr_contains(dst, *base, *prefix)) {
            continue;
        }
        count = count.saturating_add(1);
    }
    count
}

fn field_ip(line: &str, key: &str) -> Option<Ipv4Addr> {
    let start = line.find(key)? + key.len();
    let token = line[start..].split_whitespace().next()?;
    token.parse().ok()
}

fn cidr_contains(ip: Ipv4Addr, base: Ipv4Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    let mask = u32::MAX << (32 - u32::from(prefix.min(32)));
    (u32::from(ip) & mask) == (u32::from(base) & mask)
}

fn snapshot_from(store: &Store) -> WanFailoverSnapshot {
    let config = &store.config;
    let mut views = Vec::new();
    let mut ordered: Vec<Uuid> = Vec::new();
    if let Some(primary) = config.primary_link_id {
        ordered.push(primary);
    }
    ordered.extend(config.standby_link_ids.iter().copied());
    for id in ordered {
        let runtime = store.links.get(&id);
        let (name, iface, role) = store.link_meta.get(&id).cloned().unwrap_or_default();
        views.push(WanFailoverLinkView {
            link_id: id,
            name,
            iface,
            role,
            healthy: runtime.and_then(|link| link.healthy),
            loss_pct: runtime.and_then(|link| link.loss_pct),
            rtt_avg_ms: runtime.and_then(|link| link.rtt_avg_ms),
            jitter_ms: runtime.and_then(|link| link.jitter_ms),
            consecutive_failures: runtime.map(|link| link.consecutive_failures).unwrap_or(0),
            consecutive_successes: runtime.map(|link| link.consecutive_successes).unwrap_or(0),
            last_probe_ts: runtime.and_then(|link| link.last_probe_ts),
            last_error: runtime.and_then(|link| link.last_error.clone()),
        });
    }
    let state = store.state.state.unwrap_or(if config.enabled {
        WanFailoverState::WaitingPrimary
    } else {
        WanFailoverState::Disabled
    });
    WanFailoverSnapshot {
        enabled: config.enabled,
        primary_link_id: config.primary_link_id,
        standby_link_ids: config.standby_link_ids.clone(),
        check_interval_secs: config.check_interval_secs,
        failure_rounds: config.failure_rounds,
        recovery_rounds: config.recovery_rounds,
        failback_hold_secs: config.failback_hold_secs,
        sticky_idle_secs: config.sticky_idle_secs,
        max_loss_pct: config.max_loss_pct,
        max_rtt_ms: config.max_rtt_ms,
        probe_host: config.probe_host.clone(),
        active_link_id: store.state.active_link_id,
        state,
        state_label: state.label().to_string(),
        state_reason: store.state.state_reason.clone(),
        state_since: store.state.state_since,
        last_switch_ts: store.state.last_switch_ts,
        last_switch_reason: store.state.last_switch_reason.clone(),
        active_sessions: store.active_sessions,
        sticky_state: store.sticky_state.clone(),
        probe_available: probe_available(),
        links: views,
        events: store.events.iter().rev().take(50).cloned().collect(),
    }
}

impl WanFailoverState {
    fn label(self) -> &'static str {
        match self {
            WanFailoverState::Disabled => "已停用",
            WanFailoverState::Normal => "主链路正常",
            WanFailoverState::Degraded => "主链路异常，无可用备线",
            WanFailoverState::Failover => "已切换到备线",
            WanFailoverState::WaitingPrimary => "等待主链路恢复",
            WanFailoverState::WaitingIdle => "主链路已恢复，等待活动连接结束",
            WanFailoverState::BothDown => "主备链路均不可用",
            WanFailoverState::Error => "策略配置或链路错误",
        }
    }
}

/// 一轮探测 + 决策。`PROBE_LOCK` 串行化人工探测与后台循环，避免两轮
/// 同时推进计数器或同时改默认出口。
async fn run_cycle(app: &LandscapeApp) -> Result<(), String> {
    let _guard = CYCLE_LOCK.lock().await;
    let config = {
        let store = STORE.lock().await;
        store.config.clone()
    };
    if !config.enabled {
        app.route_service.set_wan_default_selection(None).await;
        let mut store = STORE.lock().await;
        store.state.active_link_id = None;
        store.selection_applied = false;
        store.active_sessions = None;
        store.sticky_idle_since = None;
        set_state(&mut store, WanFailoverState::Disabled, "总开关关闭".into());
        persist_state(&store.state).await?;
        return Ok(());
    }
    if config.primary_link_id.is_none() {
        app.route_service.set_wan_default_selection(None).await;
        let mut store = STORE.lock().await;
        store.selection_applied = false;
        set_state(&mut store, WanFailoverState::Error, "未选择主链路".into());
        return Ok(());
    }
    let links = match resolve_links(app, &config).await {
        Ok(links) => links,
        Err(error) => {
            app.route_service.set_wan_default_selection(None).await;
            let mut store = STORE.lock().await;
            store.selection_applied = false;
            set_state(&mut store, WanFailoverState::Error, error.clone());
            push_event(&mut store, "policy_error", "config_invalid", "failed", error, None, None);
            persist_state(&store.state).await?;
            return Ok(());
        }
    };

    // 探测串行：每条链路临时占用同一条 probe_host /32 路由，并行会互相覆盖。
    let mut probes = Vec::with_capacity(links.len());
    for link in &links {
        probes.push(probe_link(link, &config).await);
    }
    // conntrack 在锁外读：这是文件 IO，不能占着状态锁。
    let sessions = count_active_wan_sessions(app).await.ok();
    let now = now_secs();
    let mut store = STORE.lock().await;
    let previous_state = store.state.state;
    store.active_sessions = sessions;
    store.sticky_state = match sessions {
        Some(0) => "idle".to_string(),
        Some(_) => "busy".to_string(),
        None => "unknown".to_string(),
    };
    if sessions == Some(0) {
        store.sticky_idle_since.get_or_insert(now);
    } else {
        store.sticky_idle_since = None;
    }
    store.links.retain(|id, _| links.iter().any(|link| link.link_id == *id));
    store.link_meta.retain(|id, _| links.iter().any(|link| link.link_id == *id));
    for (link, probe) in links.iter().zip(probes) {
        let entry = store.links.entry(link.link_id).or_default();
        apply_probe(entry, probe, now);
        store
            .link_meta
            .insert(link.link_id, (link.name.clone(), link.iface.clone(), link.role.clone()));
    }
    let primary = config.primary_link_id.expect("checked above");
    if store.state.active_link_id.is_none() {
        store.state.active_link_id = Some(primary);
    }
    let mut selection_changed = false;
    let mut active = store.state.active_link_id.unwrap_or(primary);
    if !links.iter().any(|link| link.link_id == active) {
        // 配置里删掉了当前出口：立刻退回主链路，不让策略停在已不存在的链路。
        active = primary;
        store.state.active_link_id = Some(primary);
        store.state.last_switch_ts = Some(now);
        store.state.last_switch_reason = Some("active_link_removed".to_string());
        selection_changed = true;
    }

    if active == primary {
        if is_healthy(&store, primary) {
            set_state(&mut store, WanFailoverState::Normal, "主链路探测正常".into());
        } else if failures(&store, primary) >= u32::from(config.failure_rounds) {
            if let Some(standby) = next_healthy_standby(&store, primary) {
                switch_active(&mut store, standby, "primary_unhealthy", "failover", now);
                set_state(&mut store, WanFailoverState::Failover, "主链路连续失败，已切换".into());
            } else {
                let failure_count = failures(&store, primary);
                set_state(
                    &mut store,
                    WanFailoverState::Degraded,
                    format!("主链路连续失败 {failure_count} 轮，无健康备线"),
                );
            }
        } else {
            let failure_count = failures(&store, primary);
            set_state(
                &mut store,
                WanFailoverState::Normal,
                format!("主链路单轮失败 {failure_count}/{}，未达切换阈值", config.failure_rounds),
            );
        }
    } else {
        let standby_healthy = is_healthy(&store, active);
        let primary_healthy = is_healthy(&store, primary);
        if !standby_healthy {
            if primary_healthy {
                switch_active(&mut store, primary, "standby_lost_primary_healthy", "failback", now);
                set_state(
                    &mut store,
                    WanFailoverState::Normal,
                    "备线故障，主链路可用，紧急回切".into(),
                );
            } else if let Some(next) = next_healthy_standby(&store, active) {
                switch_active(&mut store, next, "standby_lost", "failover", now);
                set_state(&mut store, WanFailoverState::Failover, "备线故障，切到下一备线".into());
            } else {
                set_state(&mut store, WanFailoverState::BothDown, "主备链路均不可用".into());
            }
        } else if primary_healthy && successes(&store, primary) >= u32::from(config.recovery_rounds)
        {
            let held = healthy_since(&store, primary)
                .map(|since| now.saturating_sub(since) >= config.failback_hold_secs)
                .unwrap_or(false);
            if !held {
                set_state(
                    &mut store,
                    WanFailoverState::WaitingPrimary,
                    format!("主链路已恢复，回切迟滞未满 {} 秒", config.failback_hold_secs),
                );
            } else {
                let idle_held = store
                    .sticky_idle_since
                    .map(|since| now.saturating_sub(since) >= config.sticky_idle_secs)
                    .unwrap_or(false);
                match failback_gate(idle_held, config.sticky_idle_secs) {
                    FailbackGate::WaitIdle => {
                        let sessions_text = sessions
                            .map(|count| count.to_string())
                            .unwrap_or_else(|| "未知".into());
                        set_state(
                            &mut store,
                            WanFailoverState::WaitingIdle,
                            format!(
                                "主链路已恢复，但 WAN 活动连接 {sessions_text} 条、空闲未满 {} 秒；等待清零或手动回切",
                                config.sticky_idle_secs
                            ),
                        );
                    }
                    FailbackGate::Switch => {
                        switch_active(
                            &mut store,
                            primary,
                            "failback_hysteresis_met",
                            "failback",
                            now,
                        );
                        set_state(
                            &mut store,
                            WanFailoverState::Normal,
                            "主链路恢复且满足回切条件".into(),
                        );
                    }
                }
            }
        } else if primary_healthy {
            let success_count = successes(&store, primary);
            set_state(
                &mut store,
                WanFailoverState::WaitingPrimary,
                format!("主链路恢复 {success_count}/{} 轮，继续观察", config.recovery_rounds),
            );
        } else {
            set_state(&mut store, WanFailoverState::Failover, "备线正常，主链路仍异常".into());
        }
    }

    if active != store.state.active_link_id.unwrap_or(active) {
        selection_changed = true;
    }
    let applied = store.state.active_link_id;
    if previous_state != store.state.state {
        let detail = store.state.state_reason.clone();
        match store.state.state {
            Some(WanFailoverState::Degraded) => push_event(
                &mut store,
                "degraded",
                "no_standby",
                "skipped",
                detail,
                Some(primary),
                None,
            ),
            Some(WanFailoverState::WaitingIdle) => {
                let sessions_text =
                    sessions.map(|count| count.to_string()).unwrap_or_else(|| "未知".into());
                push_event(
                    &mut store,
                    "failback_wait_idle",
                    "sticky_sessions",
                    "skipped",
                    format!("回切被粘性拦截：{sessions_text} 条活动连接"),
                    Some(active),
                    Some(primary),
                );
            }
            Some(WanFailoverState::BothDown) => push_event(
                &mut store,
                "both_down",
                "primary_and_standby_unhealthy",
                "failed",
                detail,
                Some(active),
                None,
            ),
            Some(WanFailoverState::Error) => {
                push_event(&mut store, "policy_error", "state_error", "failed", detail, None, None)
            }
            _ => {}
        }
        store.state.state_since = Some(now);
    }
    let should_apply_selection = selection_changed || !store.selection_applied;
    store.selection_applied = true;
    drop(store);

    if should_apply_selection {
        app.route_service
            .set_wan_default_selection(Some(vec![RouteOwner::Link(applied.expect("active"))]))
            .await;
        // AGENTS §11 硬句 R-98432ae6：失效切换换掉了默认出口，过滤上游的解析缓存
        // 作废。清理失败只记日志，切换照常算成功。
        crate::platform::adguard::clear_cache("wan-failover").await;
    }
    check_egress_route(app, applied, now).await;
    let store = STORE.lock().await;
    persist_state(&store.state).await?;
    persist_json(&events_path(), &EventsFile { events: store.events.clone() }).await?;
    Ok(())
}

/// 探测只证明「这台机器到探测目标可达」——它走 `probe_host/32 via 网关`，
/// 不依赖内核默认路由。默认路由被外部删掉（配置漂移、被别的东西覆盖）时
/// 探测照样成功，面板仍是绿灯，而整机已经出不了网。这一轮补上核对：
/// 不一致就先唤醒唯一写者重装，装不上就如实改口径并记事件。
///
/// 事件按「观测到的事实」记，不按「修好没修好」记：缺失在同一轮里被修好时，
/// 只看 `egress_ok` 是永远为真的，于是什么都不会留下——实测就踩了这个空。
async fn check_egress_route(app: &LandscapeApp, active: Option<Uuid>, now: u64) {
    let Some(active) = active else { return };
    if app.route_service.kernel_default_ipv4_consistent().await {
        let mut store = STORE.lock().await;
        if !store.egress_ok {
            store.egress_ok = true;
            push_event(
                &mut store,
                "egress_route_restored",
                "default_route_back",
                "success",
                "内核默认路由已与当前出口一致".into(),
                Some(active),
                None,
            );
        }
        return;
    }

    // 观测到缺失：先让唯一写者重装，再复核。
    app.route_service.refresh_default_router().await;
    let mut healed = false;
    for _ in 0..10 {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        if app.route_service.kernel_default_ipv4_consistent().await {
            healed = true;
            break;
        }
    }

    let mut store = STORE.lock().await;
    if healed {
        store.egress_ok = true;
        push_event(
            &mut store,
            "egress_route_repaired",
            "default_route_rewritten",
            "success",
            format!("内核默认路由与当前出口 {active} 不一致，已按当前出口重装（{now}）"),
            Some(active),
            None,
        );
        return;
    }
    // 装不上：链路探测再好也没意义，口径必须说清楚，且同一次故障只记一条。
    store.state.state_reason = "主链路探测正常，但内核默认路由缺失且重装失败".to_string();
    if store.egress_ok {
        store.egress_ok = false;
        push_event(
            &mut store,
            "egress_route_lost",
            "default_route_mismatch",
            "failed",
            format!("内核默认路由与当前出口 {active} 不一致，重装后仍不一致（{now}）"),
            Some(active),
            None,
        );
    }
}

async fn persist_state(state: &PersistedState) -> Result<(), String> {
    persist_json(&state_path(), state).await
}

#[utoipa::path(
    get,
    path = "/wan-failover",
    tag = "System Config",
    operation_id = "get_wan_failover",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanFailoverSnapshot>)))
)]
pub async fn get_wan_failover() -> LandscapeApiResult<WanFailoverSnapshot> {
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

#[utoipa::path(
    put,
    path = "/wan-failover",
    tag = "System Config",
    operation_id = "save_wan_failover",
    request_body = WanFailoverConfigInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanFailoverSnapshot>)))
)]
pub async fn save_wan_failover(
    State(app): State<LandscapeApp>,
    Json(input): Json<WanFailoverConfigInput>,
) -> LandscapeApiResult<WanFailoverSnapshot> {
    let config = validate_config(input).map_err(LandscapeApiError::WanFailover)?;
    if config.enabled {
        // 保存前解析一次：不存在/未启用的链路不能进策略，避免开启后每轮都进 error。
        resolve_links(&app, &config).await.map_err(LandscapeApiError::WanFailover)?;
    }
    persist_json(&config_path(), &config).await.map_err(LandscapeApiError::WanFailoverApply)?;
    {
        let mut store = STORE.lock().await;
        let primary_changed = store.config.primary_link_id != config.primary_link_id;
        store.config = config;
        if primary_changed || !store.config.enabled {
            store.state = PersistedState::default();
            store.links.clear();
        }
    }
    run_cycle(&app).await.map_err(LandscapeApiError::WanFailoverApply)?;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

#[utoipa::path(
    post,
    path = "/wan-failover/probe",
    tag = "System Config",
    operation_id = "probe_wan_failover",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanFailoverSnapshot>)))
)]
pub async fn probe_wan_failover(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<WanFailoverSnapshot> {
    run_cycle(&app).await.map_err(LandscapeApiError::WanFailoverApply)?;
    let store = STORE.lock().await;
    LandscapeApiResp::success(snapshot_from(&store))
}

/// 手动立即回切：只在主链路健康时允许；明确提示会重置备线上的活动连接。
#[utoipa::path(
    post,
    path = "/wan-failover/failback",
    tag = "System Config",
    operation_id = "force_failback_wan_failover",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanFailoverSnapshot>)))
)]
pub async fn force_failback_wan_failover(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<WanFailoverSnapshot> {
    let (enabled, primary, active) = {
        let store = STORE.lock().await;
        (store.config.enabled, store.config.primary_link_id, store.state.active_link_id)
    };
    if !enabled {
        return Err(LandscapeApiError::WanFailover("故障转移策略未启用".into()));
    }
    let Some(primary) = primary else {
        return Err(LandscapeApiError::WanFailover("未选择主链路".into()));
    };
    if active == Some(primary) {
        let store = STORE.lock().await;
        return LandscapeApiResp::success(snapshot_from(&store));
    }
    {
        let store = STORE.lock().await;
        if !is_healthy(&store, primary) {
            return Err(LandscapeApiError::WanFailover("主链路当前不健康，不能手动回切".into()));
        }
    }
    app.route_service.set_wan_default_selection(Some(vec![RouteOwner::Link(primary)])).await;
    let mut store = STORE.lock().await;
    switch_active(&mut store, primary, "manual_failback", "manual_switch", now_secs());
    set_state(&mut store, WanFailoverState::Normal, "手动回切，已重置备线活动连接".into());
    persist_state(&store.state).await.map_err(LandscapeApiError::WanFailoverApply)?;
    persist_json(&events_path(), &EventsFile { events: store.events.clone() })
        .await
        .map_err(LandscapeApiError::WanFailoverApply)?;
    LandscapeApiResp::success(snapshot_from(&store))
}

pub fn get_wan_failover_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_wan_failover))
        .routes(routes!(save_wan_failover))
        .routes(routes!(probe_wan_failover))
        .routes(routes!(force_failback_wan_failover))
}

/// 后台循环：关闭或配置为空时只休眠；每轮与人工探测串行。
pub async fn run_wan_failover_loop(app: LandscapeApp) {
    loop {
        let (enabled, interval) = {
            let store = STORE.lock().await;
            (store.config.enabled, store.config.check_interval_secs.clamp(5, 60))
        };
        if enabled && let Err(error) = run_cycle(&app).await {
            tracing::warn!(%error, "wan failover cycle failed");
        }
        tokio::time::sleep(std::time::Duration::from_secs(if enabled { interval } else { 10 }))
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> WanFailoverConfig {
        WanFailoverConfig {
            enabled: true,
            primary_link_id: Some(Uuid::new_v4()),
            standby_link_ids: vec![Uuid::new_v4()],
            check_interval_secs: 10,
            failure_rounds: 3,
            recovery_rounds: 3,
            failback_hold_secs: 300,
            sticky_idle_secs: 60,
            max_loss_pct: 20.0,
            max_rtt_ms: 0.0,
            probe_host: "1.1.1.1".into(),
        }
    }

    #[test]
    fn defaults_are_off_and_conservative() {
        let default = WanFailoverConfig::default();
        assert!(!default.enabled);
        assert_eq!(default.failure_rounds, 3);
        assert_eq!(default.failback_hold_secs, 300);
        assert_eq!(default.sticky_idle_secs, 60);
    }

    #[test]
    fn probe_counters_flip_only_after_the_configured_rounds() {
        let primary = Uuid::new_v4();
        let mut store = Store {
            config: config(),
            state: PersistedState {
                active_link_id: Some(primary),
                ..PersistedState::default()
            },
            events: Vec::new(),
            links: BTreeMap::new(),
            link_meta: BTreeMap::new(),
            active_sessions: None,
            sticky_state: "unknown".into(),
            sticky_idle_since: None,
            selection_applied: false,
            egress_ok: true,
        };
        store.links.insert(primary, LinkRuntime::default());
        let mut probe = LinkRuntime { healthy: Some(false), ..LinkRuntime::default() };
        apply_probe(store.links.get_mut(&primary).unwrap(), probe.clone(), 1);
        assert!(!is_healthy(&store, primary));
        assert_eq!(failures(&store, primary), 1);
        probe = LinkRuntime { healthy: Some(true), ..LinkRuntime::default() };
        apply_probe(store.links.get_mut(&primary).unwrap(), probe, 2);
        assert!(is_healthy(&store, primary));
        assert_eq!(successes(&store, primary), 1);
        assert_eq!(healthy_since(&store, primary), Some(2));
    }

    #[test]
    fn cidr_match_handles_prefixes() {
        let base: Ipv4Addr = "192.168.5.0".parse().unwrap();
        assert!(cidr_contains("192.168.5.35".parse().unwrap(), base, 24));
        assert!(!cidr_contains("10.0.0.220".parse().unwrap(), base, 24));
        assert!(cidr_contains("0.0.0.0".parse().unwrap(), base, 0));
    }

    #[test]
    fn active_sessions_count_distinct_wans_and_skip_lan_and_closed() {
        let lan = [("192.168.5.0".parse::<Ipv4Addr>().unwrap(), 24)];
        let raw = concat!(
            "ipv4 2 tcp 6 431999 ESTABLISHED src=192.168.5.10 dst=1.1.1.1 sport=51000 dport=443 ",
            "src=1.1.1.1 dst=10.0.0.220 sport=443 dport=51000\n",
            "ipv4 2 tcp 6 431999 ESTABLISHED src=192.168.5.11 dst=1.1.1.1 sport=51001 dport=443 ",
            "src=1.1.1.1 dst=10.0.0.220 sport=443 dport=51001\n",
            "ipv4 2 tcp 6 60 TIME_WAIT src=192.168.5.12 dst=1.1.1.1 sport=51002 dport=443 ",
            "src=1.1.1.1 dst=10.0.0.220 sport=443 dport=51002\n",
            "ipv4 2 tcp 6 431999 ESTABLISHED src=192.168.5.13 dst=192.168.5.20 sport=51003 dport=22 ",
            "src=192.168.5.20 dst=192.168.5.13 sport=22 dport=51003\n",
            "ipv4 2 tcp 6 431999 ESTABLISHED src=10.0.0.9 dst=10.0.0.220 sport=51004 dport=22 ",
            "src=10.0.0.220 dst=10.0.0.9 sport=22 dport=51004\n",
        );
        assert_eq!(count_sessions_in(raw, &lan), 3);
    }

    #[test]
    fn validation_rejects_duplicate_links_and_bad_hosts() {
        let id = Uuid::new_v4();
        let input = WanFailoverConfigInput {
            enabled: true,
            primary_link_id: Some(id),
            standby_link_ids: vec![id],
            check_interval_secs: 10,
            failure_rounds: 3,
            recovery_rounds: 3,
            failback_hold_secs: 300,
            sticky_idle_secs: 60,
            max_loss_pct: 20.0,
            max_rtt_ms: 0.0,
            probe_host: "1.1.1.1".into(),
        };
        assert!(validate_config(input).is_err());
        let mut input = WanFailoverConfigInput {
            enabled: true,
            primary_link_id: Some(Uuid::new_v4()),
            standby_link_ids: vec![],
            check_interval_secs: 10,
            failure_rounds: 3,
            recovery_rounds: 3,
            failback_hold_secs: 300,
            sticky_idle_secs: 60,
            max_loss_pct: 20.0,
            max_rtt_ms: 0.0,
            probe_host: "bad host".into(),
        };
        assert!(validate_config(input.clone()).is_err());
        input.probe_host = "1.1.1.1".into();
        assert!(validate_config(input).is_ok());
    }

    #[test]
    fn state_labels_are_honest() {
        assert_eq!(WanFailoverState::WaitingIdle.label(), "主链路已恢复，等待活动连接结束");
        assert_eq!(WanFailoverState::Degraded.label(), "主链路异常，无可用备线");
    }
    /// AGENTS §11 硬句 R-6dbd2ebe：粘性等待期间只置 waiting_idle，不切默认出口、
    /// 不动任何已建连接；只有手动强制回切才切换，并在状态原因与前端二次确认里明示重置备线连接。
    #[test]
    fn waiting_idle_holds_connections_and_force_failback_is_manual_only() {
        assert_eq!(failback_gate(false, 60), FailbackGate::WaitIdle);
        assert_eq!(failback_gate(true, 60), FailbackGate::Switch);
        assert_eq!(failback_gate(false, 0), FailbackGate::Switch);

        let src = include_str!("wan_failover.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let cycle = between(production, "async fn run_cycle", "async fn check_egress_route");
        let wait_start = cycle.find("FailbackGate::WaitIdle =>").expect("wait idle arm");
        let switch_start = cycle.find("FailbackGate::Switch =>").expect("switch arm");
        assert!(wait_start < switch_start, "WaitIdle 分支必须在 Switch 之前");
        let wait_arm = &cycle[wait_start..switch_start];
        assert!(wait_arm.contains("WanFailoverState::WaitingIdle"));
        assert!(!wait_arm.contains("switch_active"));
        assert!(!wait_arm.contains("set_wan_default_selection"));
        assert!(!wait_arm.contains("conntrack"));
        let switch_arm = &cycle[switch_start..];
        assert!(switch_arm.contains("switch_active("));
        assert!(switch_arm.contains("WanFailoverState::Normal"));
        assert!(!production.contains("conntrack -F"));
        let apply =
            between(production, "let should_apply_selection =", "if should_apply_selection");
        assert!(apply.contains("selection_changed || !store.selection_applied"));

        let force = between(
            production,
            "pub async fn force_failback_wan_failover",
            "pub fn get_wan_failover_paths",
        );
        assert_order(
            force,
            &[
                "if !is_healthy(&store, primary)",
                "set_wan_default_selection(Some(vec![RouteOwner::Link(primary)]))",
                "switch_active(&mut store, primary, \"manual_failback\", \"manual_switch\"",
                "WanFailoverState::Normal",
                "手动回切，已重置备线活动连接",
            ],
        );
    }

    /// AGENTS §11 硬句 R-2728de9d：失败必须能看见原因，验收至少覆盖一次真实成功样本
    /// 与一次真实 100% 丢包 / 错误样本。
    #[test]
    fn probe_reports_visible_reasons_for_success_and_full_loss_samples() {
        let cfg = config();

        // 真实成功样本：0% 丢包 + 12.5 ms，判健康且不编造错误。
        let ok = probe_runtime_from(
            Ok(Some(PingStats {
                sent: 3,
                received: 3,
                loss_pct: 0.0,
                rtt_avg_ms: Some(12.5),
                rtt_min_ms: Some(11.0),
                rtt_max_ms: Some(14.0),
                jitter_ms: Some(1.5),
            })),
            &cfg,
            100,
        );
        assert_eq!(ok.healthy, Some(true));
        assert_eq!(ok.loss_pct, Some(0.0));
        assert_eq!(ok.rtt_avg_ms, Some(12.5));
        assert_eq!(ok.last_error, None, "成功样本不许带错误文案");
        assert_eq!(ok.last_probe_ts, Some(100));

        // 真实 100% 丢包样本：判不健康，且原因里写清丢包读数与阈值。
        let dead = probe_runtime_from(
            Ok(Some(PingStats {
                sent: 3,
                received: 0,
                loss_pct: 100.0,
                rtt_avg_ms: None,
                rtt_min_ms: None,
                rtt_max_ms: None,
                jitter_ms: None,
            })),
            &cfg,
            101,
        );
        assert_eq!(dead.healthy, Some(false));
        assert_eq!(dead.loss_pct, Some(100.0));
        let reason = dead.last_error.expect("100% 丢包必须给原因");
        assert!(reason.contains("丢包 100.0%"), "{reason}");
        assert!(reason.contains("阈值 20.0%"), "{reason}");

        // 「接口不存在」「目标不可达」这类 Err 必须原样透出，不许换成一句「探测失败」。
        for raw in ["接口 `eth9` 不存在", "ping: connect: Network is unreachable"] {
            let failed = probe_runtime_from(Err(raw.to_string()), &cfg, 102);
            assert_eq!(failed.healthy, Some(false));
            assert_eq!(failed.last_error.as_deref(), Some(raw));
        }

        // 没有统计输出不能当 0 ms 成功样本。
        let empty = probe_runtime_from(Ok(None), &cfg, 103);
        assert_eq!(empty.healthy, Some(false));
        assert_eq!(empty.loss_pct, Some(100.0));
        assert_eq!(empty.last_error.as_deref(), Some("ping 无统计输出"));
    }

    /// AGENTS §11 硬句 R-695f09db：探测复用 G1 的 `ping_host`，按各 WAN link 的
    /// `section_iface_name()` 绑定；默认出口只有一个，非当前链路靠临时 `probe_host`
    /// host 路由独立探测。
    #[test]
    fn probe_reuses_shared_ping_host_bound_to_each_link_iface() {
        let src = include_str!("wan_failover.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();

        // 复用 G1 的实现，不另起一套 ping。
        assert!(
            production.contains("use crate::system::wan_quality::{PingStats, ping_host};"),
            "探测必须复用 wan_quality::ping_host"
        );
        assert!(
            !production.contains("Command::new(\"ping\")"),
            "不许自己再起 ping 进程：复用后重放/超时口径才一致"
        );

        // 绑定用 section_iface_name（eth0 / ppp0 这类真正下发到内核的名字），不用配置名。
        let resolve = between(
            production,
            "async fn resolve_link",
            "/// 给 `probe_host` 加/删一条仅走本链路的 host 路由",
        );
        assert!(resolve.contains("iface: link.section_iface_name().to_string()"));
        assert!(!resolve.contains("iface: link.attach_iface_name"));

        // 每条链路先装 /32 host 路由再探测，探完无论成败都拆掉。
        let probe = between(production, "async fn probe_link", "fn probe_runtime_from");
        assert_order(
            probe,
            &[
                "set_probe_host_route(link, host, true).await",
                "ping_host(&link.iface, &config.probe_host, 3).await",
                "set_probe_host_route(link, host, false).await",
            ],
        );

        // host 路由是 /32，走本链路网关与本链路 dev，不是改全局默认路由。
        let route = between(production, "async fn set_probe_host_route", "async fn probe_link");
        assert!(route.contains("format!(\"{host}/32\")"));
        assert!(route.contains("command.arg(\"via\").arg(gateway.to_string())"));
        assert!(route.contains("command.arg(\"dev\").arg(&link.iface)"));
        assert!(!route.contains("\"default\""), "探测路由不许动全局默认路由");
    }

    /// AGENTS §11 硬句 R-ee621ed1：故障转移只切 `Flow 0` 的默认出口——内核 IPv4 默认
    /// 路由与 eBPF 默认槽共用同一选择器，显式 Flow 的出口不受影响。
    #[test]
    fn failover_selection_moves_only_the_flow_zero_default_egress() {
        let src = include_str!("wan_failover.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();

        // 唯一出口写入点：单个 RouteOwner::Link 交给选择器（多元素 = 会变成多默认出口）。
        let apply = between(production, "let should_apply_selection =", "let store = STORE.lock()");
        assert_order(
            apply,
            &[
                "if should_apply_selection",
                "set_wan_default_selection(Some(vec![RouteOwner::Link(applied.expect(\"active\"))]))",
                "check_egress_route(app, applied, now).await",
            ],
        );

        // 故障转移自身不下发数据面：默认槽、显式 Flow 表、内核默认路由都不直接写。
        for forbidden in [
            "replace_wan_slots_v4",
            "replace_lan_default_slots_v4",
            "sync_kernel_default_ipv4",
            "flow_match_map",
            "flow4_ip_map",
        ] {
            assert!(
                !production.contains(forbidden),
                "故障转移不许直接写 {forbidden}：出口只经 set_wan_default_selection 收敛"
            );
        }

        // 选择器是唯一写者，且它只写 Flow 0 槽。
        let core_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../landscape-core/src/route/wan.rs");
        let core = std::fs::read_to_string(&core_path)
            .unwrap_or_else(|e| panic!("读不到 {}：{e}", core_path.display()));
        let setter = between(
            &core,
            "pub async fn set_wan_default_selection",
            "pub async fn get_wan_default_selection",
        );
        assert!(setter.contains("wan_default_selection.write()"));
        assert!(setter.contains("self.refresh_default_router().await"));
        assert!(!setter.contains("_slots_v4"), "选择器本身不直接写槽，写槽只在 refresh 里");

        let ipv4 =
            between(&core, "fn sync_default_ipv4_wan_route", "fn sync_default_ipv6_wan_route");
        assert!(ipv4.contains("replace_wan_slots_v4(0,"), "IPv4 默认槽必须是 Flow 0");
        assert!(ipv4.contains("del_wan_slots_v4(0)"));
        assert!(!ipv4.contains("replace_wan_slots_v4(1"), "不许写非 0 槽：那是显式 Flow 的出口");

        let ipv6 = between(
            &core,
            "fn sync_default_ipv6_wan_route",
            "/// Pick the LAN-only default target",
        );
        assert!(ipv6.contains("replace_wan_slots_v6(0,"));
        assert!(ipv6.contains("del_wan_slots_v6(0)"));
        assert!(!ipv6.contains("replace_wan_slots_v6(1"));

        let refresh =
            between(&core, "pub async fn refresh_default_router", "/// Keep the return half");
        for forbidden in ["flow_match_map", "flow4_ip_map", "flow4_dns_map", "flow_config"] {
            assert!(!refresh.contains(forbidden), "刷新默认出口不许碰显式 Flow 的 {forbidden}");
        }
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
