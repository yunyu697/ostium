//! Phase 1 应用接线与 scope 的只读观测。
//!
//! 这里只做三件事：启动时按 mihomo 实际运行态幂等回填 `app_wiring` /
//! 默认 LAN `scope_ownership` / `system_flow` 影子行，提供只读 API，以及
//! 扫描旧用户 Flow 是否指向应用 TUN。不创建真实 `flow_configs`，不改任何
//! 现有流量路径；写接口一律 409。

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use landscape::get_iface_by_name;
use landscape_apps::AppId;
use landscape_common::flow::api::{ApiFlowTarget, ApiWeightedFlowTarget};
use landscape_common::flow::config::FlowConfig;
use landscape_common::flow::{FlowEntryMatchMode, FlowEntryRule, FlowTarget, WeightedFlowTarget};
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::sys_service::route_service::{RouteOwner, WanRouteTarget};
use landscape_common::wan_link::{
    MIHOMO_TUN_IFACE, MIHOMO_TUN_LINK_ID, SINGBOX_TUN_IFACE, SINGBOX_TUN_LINK_ID,
};
use landscape_database::app_wiring::entity::{
    ActiveModel as WiringActive, Column as WiringColumn, Entity as WiringEntity,
};
use landscape_database::failover_event::entity::{
    ActiveModel as EventActive, Column as EventColumn, Entity as EventEntity,
};
use landscape_database::flow_rule::entity::{Column as FlowColumn, Entity as FlowEntity};
use landscape_database::scope_cidr::entity::{
    ActiveModel as ScopeCidrActive, Column as ScopeCidrColumn, Entity as ScopeCidrEntity,
    Model as ScopeCidrModel,
};
use landscape_database::scope_ownership::entity::{
    ActiveModel as ScopeActive, Column as ScopeColumn, Entity as ScopeEntity, Model as ScopeModel,
};
use landscape_database::system_flow::entity::{
    ActiveModel as SystemFlowActive, Column as SystemFlowColumn, Entity as SystemFlowEntity,
};
use landscape_database::update_job::update_scope_actions::entity::{
    ActiveModel as ScopeActionActive, Column as ScopeActionColumn, Entity as ScopeActionEntity,
    Model as ScopeActionModel,
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, TransactionTrait,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::ApiQuery;
use crate::apps::runtime;

type ApiError = (StatusCode, Json<Value>);
type ApiResult<T> = Result<T, ApiError>;

static WIRING_DB: OnceLock<DatabaseConnection> = OnceLock::new();
/// Scope publication is a read-modify-publish sequence across `system_flow`,
/// `flow_configs` and the eBPF maps; serialize it per process so two switches
/// cannot both allocate a revision from the same snapshot.
static SCOPE_PUBLISH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Sentinel prefix for "the target has no dedicated WAN egress chain" errors.
/// `apply_scope_switch` maps it to `E_SYSTEM_FLOW_UNSUPPORTED_TARGET` instead of
/// the generic publish failure code.
const UNSUPPORTED_TARGET_PREFIX: &str = "unsupported system flow target";

const MIHOMO_APP: &str = "mihomo";

const SINGBOX_APP: &str = "sing-box";

/// 端口与子网只从能力清单取。这里曾经各抄一份 `7891/9095/1053`、`198.18.0.1/30`，
/// 改端口时清单和探针不会同时变——面板于是连不上内核、还会被读成「内核挂了」（DT-535 同族）。
/// 清单 `validate()` 已保证透明出口必须声明 tun/iface/subnet 与三个端口，所以缺项只可能是
/// 本人写错清单，用 0/"" 落成显式失败而不是 panic（路由器进程不该为一个常量崩掉）。
fn manifest_ports(id: AppId) -> (i32, i32, i32) {
    let m = landscape_apps::manifest::manifest(id);
    (
        m.mixed_port.map(i32::from).unwrap_or(0),
        m.controller_port.map(i32::from).unwrap_or(0),
        m.dns_port.map(i32::from).unwrap_or(0),
    )
}

fn manifest_subnet(id: AppId) -> &'static str {
    landscape_apps::manifest::manifest(id).subnet.unwrap_or("")
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub(crate) fn db() -> Option<DatabaseConnection> {
    WIRING_DB.get().cloned()
}

/// Default Flow has no `flow_configs` row: its egress follows the active
/// wiring of the provisioned `default_lan` scope. Resolve that wiring to the
/// same `link_id` shape custom Flows use, so the read-only detail page can
/// reuse the existing target renderer instead of inventing a second model.
pub(crate) async fn default_lan_flow_targets() -> Vec<ApiWeightedFlowTarget> {
    let Some(db) = db() else {
        return Vec::new();
    };
    let Ok(Some(scope)) =
        ScopeEntity::find().filter(ScopeColumn::ScopeKind.eq("default_lan")).one(&db).await
    else {
        return Vec::new();
    };
    let egress = scope
        .active_egress
        .clone()
        .or(scope.preferred_primary_egress.clone())
        .or(scope.standby_egress.clone());
    let Some(wiring_id) = egress else {
        return Vec::new();
    };
    let Ok(Some(wiring)) =
        WiringEntity::find().filter(WiringColumn::WiringId.eq(wiring_id)).one(&db).await
    else {
        return Vec::new();
    };
    let Ok(link_id) = uuid::Uuid::parse_str(&wiring.link_id) else {
        return Vec::new();
    };
    vec![ApiWeightedFlowTarget {
        target: ApiFlowTarget::Interface { link_id },
        weight: 1,
    }]
}

/// 应用 TUN 由安装流程创建并锁定，接口层不允许再改它的区域或上级。
/// 这里只按 `iface_name` 命中接线行，不要求内核接口当前存在：`degraded` /
/// `detached` 的接线同样不能被用户接管。
pub async fn iface_is_app_wired(iface_name: &str) -> Result<bool, String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;
    let count = WiringEntity::find()
        .filter(WiringColumn::IfaceName.eq(iface_name))
        .count(&db)
        .await
        .map_err(|e| e.to_string())?;
    Ok(count > 0)
}

/// 启动一次后台健康循环。它只处理「有 standby 且策略允许自动接管」的 scope；
/// 没有 standby 的 scope 一个字节都不动，所以当前只有 mihomo 的环境不会被它
/// 改道。真正的双活要等 sing-box TUN 起来、standby 被显式挂上之后才生效。
const HEALTH_TICK_SECS: u64 = 10;
const HEALTH_FAIL_THRESHOLD: u32 = 2;
/// 独立于切备循环的接线探测周期：切备照旧 10s 判一次硬健康，探针只负责把
/// `proxy_ready`/`api_ready` 这类要真连一次才知道的结果落进健康快照，
/// 免得把 4s 的 CONNECT 超时叠进切备节拍。
const WIRING_PROBE_SECS: u64 = 15;
/// 出口延迟窗口只保留最近 1 小时，按接线 id 分开；样本是「CONNECT + 首字节」
/// 的端到端耗时，失败也记一条（ms=None），分位只统计成功样本。
const LATENCY_WINDOW_SECS: i64 = 3600;

#[derive(Clone, Copy)]
struct LatencyPoint {
    ts: i64,
    ms: Option<u64>,
}

static WIRING_LATENCY: OnceLock<Mutex<HashMap<String, Vec<LatencyPoint>>>> = OnceLock::new();

fn latency_store() -> &'static Mutex<HashMap<String, Vec<LatencyPoint>>> {
    WIRING_LATENCY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_wiring_latency(wiring_id: &str, ts: i64, ms: Option<u64>) {
    let Ok(mut map) = latency_store().lock() else { return };
    let points = map.entry(wiring_id.to_string()).or_default();
    points.push(LatencyPoint { ts, ms });
    let cutoff = ts - LATENCY_WINDOW_SECS;
    points.retain(|p| p.ts >= cutoff);
}

/// Nearest-rank percentile: p95 over 20 samples is the 19th value, not an
/// interpolation that hides a single slow tail. Empty input is unavailable,
/// not zero.
fn percentile_ms(samples: &[u64], pct: u8) -> Option<u64> {
    if samples.is_empty() || pct == 0 || pct > 100 {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let rank = ((pct as f64 / 100.0) * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted.get(rank.saturating_sub(1)).copied()
}

/// Snapshot used by the egress page. `available` only means there is at least
/// one successful sample: a probe that never came back must not render as 0 ms.
fn latency_snapshot() -> Value {
    let now = now_secs();
    let mut items = Vec::new();
    if let Ok(mut map) = latency_store().lock() {
        let cutoff = now - LATENCY_WINDOW_SECS;
        for (wiring_id, points) in map.iter_mut() {
            points.retain(|p| p.ts >= cutoff);
            let samples: Vec<u64> = points.iter().filter_map(|p| p.ms).collect();
            let failures = points.iter().filter(|p| p.ms.is_none()).count();
            let last_ms = points.iter().rev().find_map(|p| p.ms);
            let checked_at = points.last().map(|p| p.ts);
            items.push(json!({
                "wiring_id": wiring_id,
                "samples": samples.len(),
                "failures": failures,
                "p50_ms": percentile_ms(&samples, 50),
                "p95_ms": percentile_ms(&samples, 95),
                "max_ms": samples.iter().copied().max(),
                "last_ms": last_ms,
                "available": !samples.is_empty(),
                "checked_at": checked_at,
            }));
        }
    }
    items.sort_by(|a, b| {
        a["wiring_id"].as_str().unwrap_or("").cmp(b["wiring_id"].as_str().unwrap_or(""))
    });
    json!({
        "window_secs": LATENCY_WINDOW_SECS,
        "sample_interval_secs": WIRING_PROBE_SECS,
        "items": items,
    })
}

/// `failover-events` 默认页大小与硬上限：面板每 15s 拉一次列表，不分页就会把
/// 整张事件表（含例行 Flow 发布）反复搬上总线。默认 50 条足够首屏 24 条 + 余量。
const EVENT_PAGE_DEFAULT: u64 = 50;
const EVENT_PAGE_MAX: u64 = 200;
/// 单 scope 事件保留上限。例行 `system_flow_publish` 每分钟级增长，无上限的
/// 表会让分页查询和备份一起变慢；清理只从最旧的一端裁，不动其余 scope。
const EVENT_RETAIN_PER_SCOPE: u64 = 2000;
/// 单轮清理的删除上限，避免一次性 DELETE 上万行把面板卡住。
const EVENT_PRUNE_BATCH: u64 = 5000;
/// 清理周期：事件插入点分散在十多处，统一在健康循环里按时间闸门触发，
/// 避免给每个写入路径都挂一次删除。
const EVENT_PRUNE_SECS: i64 = 6 * 60 * 60;
static LAST_EVENT_PRUNE_AT: AtomicI64 = AtomicI64::new(0);
/// 启动回填 scope map 的重试上限（tick 数）：60 × 10s ≈ 10 分钟，
/// 足够等 app TUN 起链路；再等不到就交给成员变更触发，避免无限刷日志。
const SCOPE_MAP_MAX_ATTEMPTS: u32 = 60;

#[derive(Default)]
struct HealthStreak {
    active_failures: u32,
}

/// Pure gate for the health tick: user hold, maintenance, flapping and a
/// non-automatic policy all suppress failover.
fn auto_failover_allowed(state: &str, policy: &str, maintenance: i32) -> bool {
    maintenance == 0
        && state != "manual_hold"
        && state != "flapping"
        && policy == "on_unexpected_failure"
}

/// New scopes default to automatic failover: a slice scope that cannot
/// recover on its own leaves its members pointed at a dead TUN, and the
/// fallback (drop own LPM members, return to the default scope) is safe for
/// the rest of the LAN. `manual` stays available as an explicit opt-out.
fn normalize_scope_failover_policy(raw: Option<&str>) -> Result<&'static str, ()> {
    match raw {
        None | Some("on_unexpected_failure") => Ok("on_unexpected_failure"),
        Some("manual") => Ok("manual"),
        Some(_) => Err(()),
    }
}

/// Both egresses are unusable: active is already down, and standby cannot
/// carry a CONNECT. Keeping the LAN default pointed at the dead TUN would
/// blackhole every client, so this is the point where `both_down` must fire.
fn both_down_needed(
    active_healthy: bool,
    standby_healthy: bool,
    standby_proxy_ready: bool,
) -> bool {
    !active_healthy && !(standby_healthy && standby_proxy_ready)
}

/// Only the default scope owns the LAN-wide fallback: `lan_only_default` on
/// the 16 LAN slots and the global `lan_default_drop` switch. A `group` /
/// `device` scope falls back by dropping its own LPM members, so that slice
/// returns to the default scope instead of taking the whole LAN down.
fn both_down_touches_global_lan(scope_kind: &str) -> bool {
    scope_kind == "default_lan"
}

/// Which egress should take over when the current active fails. In
/// `standby_active` the stored `standby_egress` is already the active one, so
/// the real fallback is the preferred primary.
fn failover_alternative<'a>(
    state: &str,
    active: &str,
    primary: Option<&'a str>,
    standby: &'a str,
) -> (&'static str, &'a str) {
    if state == "standby_active"
        && let Some(primary) = primary
        && primary != active
    {
        return ("primary", primary);
    }
    ("standby", standby)
}

pub fn start_health_monitor(state: LandscapeApp) {
    // 接线探测单独一条循环：只写 `app_wiring.health_json`，不参与切备判定，
    // 也不挡在 health_tick 前面（CONNECT 最坏 4s，叠进去会把切备节拍拉长）。
    tokio::spawn(async move {
        loop {
            if let Err(e) = refresh_wiring_health().await {
                tracing::warn!("wiring health probe failed: {e}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(WIRING_PROBE_SECS)).await;
        }
    });
    tokio::spawn(async move {
        // 开关 map 每次启动都会重建（见 `init_lan_default_drop`），所以重启之后
        // 库里记着"已断网"的 scope 必须重新武装，否则面板重启就等于偷偷放行。
        rearm_lan_default_drop(&state).await;
        // 多 scope 的成员表同样是 rebuild 型：面板重启后必须先按库重灌，
        // 否则切片客户端在重启瞬间全部回落到默认 scope（静默行为变化）。
        //
        // 启动这一刻 app TUN 往往还没登记进 route_service，直接重灌会「成员在
        // 库里、出口链路不在数据面」，第一次实测就是 entries=0。改成每个
        // health tick 重试，直到「库里有成员且全部灌进表」或「库里没有成员」。
        let mut scope_map_ready = false;
        let mut scope_map_attempts = 0u32;
        let mut streaks: HashMap<String, HealthStreak> = HashMap::new();
        loop {
            if !scope_map_ready {
                scope_map_attempts += 1;
                match rebuild_lan_scope_map(&state).await {
                    Ok((0, 0)) => scope_map_ready = true,
                    Ok((entries, members)) if entries == members => {
                        scope_map_ready = true;
                        tracing::info!(entries, members, "lan scope map rebuilt after restart");
                    }
                    Ok((entries, members)) => {
                        if scope_map_attempts >= SCOPE_MAP_MAX_ATTEMPTS {
                            scope_map_ready = true;
                            tracing::warn!(
                                entries,
                                members,
                                attempts = scope_map_attempts,
                                "lan scope map still incomplete; giving up until membership changes"
                            );
                        } else {
                            tracing::info!(
                                entries,
                                members,
                                attempt = scope_map_attempts,
                                "lan scope map waiting for egress routes"
                            );
                        }
                    }
                    Err(e) => tracing::warn!("lan scope map rebuild skipped: {e}"),
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(HEALTH_TICK_SECS)).await;
            if let Err(e) = health_tick(&state, &mut streaks).await {
                tracing::warn!("scope health tick failed: {e}");
            }
            if event_prune_due()
                && let Some(db) = db()
            {
                match prune_failover_events(&db, EVENT_RETAIN_PER_SCOPE).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(n, "pruned old failover events"),
                    Err(e) => tracing::warn!("failover event prune failed: {e}"),
                }
            }
        }
    });
}

/// 启动时按 DB 里的记录补一次断网开关：维护窗口内 `maintenance_drop`、
/// 或 `both_down` + `fallback_action=drop` 的 scope 都要求 LAN 是暗的。
async fn rearm_lan_default_drop(state: &LandscapeApp) {
    let Some(db) = db() else { return };
    let maintenance_drop = ScopeEntity::find()
        .filter(ScopeColumn::Maintenance.eq(1))
        .filter(ScopeColumn::LastReason.eq(MAINTENANCE_DROP_REASON))
        .one(&db)
        .await
        .ok()
        .flatten()
        .is_some();
    let both_down_drop = SystemFlowEntity::find()
        .filter(SystemFlowColumn::LastError.eq("both_down_drop"))
        .one(&db)
        .await
        .ok()
        .flatten()
        .is_some();
    if maintenance_drop || both_down_drop {
        state.route_service.set_lan_default_drop(true).await;
        tracing::warn!(maintenance_drop, both_down_drop, "re-armed LAN default drop after restart");
    }
}

async fn health_tick(
    state: &LandscapeApp,
    streaks: &mut HashMap<String, HealthStreak>,
) -> Result<(), String> {
    let Some(db) = db() else { return Ok(()) };
    // 所有 scope 都参与健康巡检：默认 scope 管全 LAN，`group`/`device`
    // 只在自己的 CIDR 片段上生效，两侧都挂时该片段回落默认 scope。
    // `auto_failover_allowed` 仍按各自的 `failover_policy` 拦（默认建的
    // scope 是 `manual`，不会自己动）。
    let scopes = ScopeEntity::find().all(&db).await.map_err(|e| e.to_string())?;

    for scope in scopes {
        // `both_down` has no active egress. Recovery is the only job here:
        // try the primary first, then the standby. Without this branch the
        // scope would stay on direct forever after one double failure.
        if scope.state == "both_down" {
            if let Err(e) = try_recover_both_down(state, &scope).await {
                tracing::warn!(scope_id = %scope.scope_id, "both_down recovery failed: {e}");
            }
            continue;
        }
        // User stop / upgrade / explicit hold are decisions, not failures.
        // `flapping` stays frozen until reset or the 1h window drains.
        if !auto_failover_allowed(&scope.state, &scope.failover_policy, scope.maintenance) {
            streaks.remove(&scope.scope_id);
            continue;
        }
        let Some(active) = scope.active_egress.clone() else {
            streaks.remove(&scope.scope_id);
            continue;
        };

        if egress_hard_healthy(state, &active).await {
            streaks.remove(&scope.scope_id);
            continue;
        }

        // In `standby_active`, `standby_egress` is the egress that already
        // took over, so it equals `active`; the real fallback is the preferred
        // primary. Without this split, a failed standby would wrongly go
        // straight to `both_down` even when the primary is healthy.
        //
        // A slice scope may be configured with a single egress. Then there is
        // no alternative at all: once it fails twice, the slice must fall back
        // (drop its LPM members) instead of blackholing its clients.
        let alternative: Option<(&'static str, String)> = match scope.standby_egress.clone() {
            Some(standby) => {
                let (kind, id) = failover_alternative(
                    &scope.state,
                    &active,
                    scope.preferred_primary_egress.as_deref(),
                    &standby,
                );
                (id != active).then(|| (kind, id.to_string()))
            }
            None if scope.state == "standby_active" => scope
                .preferred_primary_egress
                .clone()
                .filter(|primary| primary != &active)
                .map(|primary| ("primary", primary)),
            None => None,
        };

        let failures = {
            let entry = streaks.entry(scope.scope_id.clone()).or_default();
            entry.active_failures = entry.active_failures.saturating_add(1);
            entry.active_failures
        };
        if failures < HEALTH_FAIL_THRESHOLD {
            continue;
        }

        let Some((alt_kind, alternative)) = alternative else {
            // No second egress to try: this is the fallback path itself.
            match enter_both_down(state, &scope.scope_id, &active, None).await {
                Ok(true) => {
                    streaks.remove(&scope.scope_id);
                    tracing::warn!(
                        scope_id = %scope.scope_id,
                        active = %active,
                        "single-egress scope unhealthy twice; dropped to fallback"
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(
                        scope_id = %scope.scope_id,
                        "failed to enter fallback without an alternative: {e}"
                    );
                }
            }
            continue;
        };

        // Only switch to an alternative that is both hard-healthy and can
        // actually carry a CONNECT through its mixed port. A live process with
        // a dead node would just move the blackhole from one TUN to the other.
        let alt_healthy = egress_hard_healthy(state, &alternative).await;
        let alt_proxy_ready = alt_healthy && egress_proxy_ready(&alternative).await;
        if both_down_needed(false, alt_healthy, alt_proxy_ready) {
            match enter_both_down(state, &scope.scope_id, &active, Some(&alternative)).await {
                Ok(true) => {
                    streaks.remove(&scope.scope_id);
                    tracing::warn!(
                        scope_id = %scope.scope_id,
                        active = %active,
                        alternative = %alternative,
                        "no viable egress left; dropped to both_down fallback"
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(
                        scope_id = %scope.scope_id,
                        "failed to enter both_down fallback: {e}"
                    );
                }
            }
            continue;
        }

        let event_type = if alt_kind == "primary" { "auto_failback" } else { "auto_failover" };
        match apply_scope_switch(
            state,
            &scope.scope_id,
            alt_kind,
            event_type,
            "active_unhealthy",
            "system",
            Some(scope.version),
            false,
            false,
        )
        .await
        {
            Ok(_) => {
                streaks.remove(&scope.scope_id);
                tracing::warn!(
                    scope_id = %scope.scope_id,
                    active = %active,
                    alternative = %alternative,
                    alt_kind,
                    "active egress unhealthy twice; switched to alternative"
                );
            }
            Err((status, body)) => {
                tracing::warn!(
                    scope_id = %scope.scope_id,
                    ?status,
                    body = %body.0,
                    "automatic failover rejected"
                );
            }
        }
    }
    Ok(())
}

/// Enter the `both_down` state and remove the dead LAN default target.
///
/// This runs under the publish lock and re-checks health, because the caller
/// may have raced a recovery between its sampling and this call. Returns
/// `false` when another path already changed the scope or an egress recovered,
/// so the caller does not log a false transition.
async fn enter_both_down(
    state: &LandscapeApp,
    scope_id: &str,
    expected_active: &str,
    expected_alternative: Option<&str>,
) -> Result<bool, String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;

    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("scope {scope_id} not found"))?;
    if scope.state == "both_down" {
        return Ok(false);
    }
    if !auto_failover_allowed(&scope.state, &scope.failover_policy, scope.maintenance) {
        return Ok(false);
    }
    if scope.active_egress.as_deref() != Some(expected_active) {
        return Ok(false);
    }
    if let Some(alternative) = expected_alternative
        && (scope.standby_egress.as_deref() != Some(alternative)
            && scope.preferred_primary_egress.as_deref() != Some(alternative))
    {
        return Ok(false);
    }
    if egress_hard_healthy(state, expected_active).await {
        return Ok(false);
    }
    if let Some(alternative) = expected_alternative
        && egress_hard_healthy(state, alternative).await
        && egress_proxy_ready(alternative).await
    {
        return Ok(false);
    }

    let flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("system_flow for scope {scope_id} not found"))?;
    let direct = flow.fallback_action == "direct";
    let drop = flow.fallback_action == "drop";
    let old_flow_id = flow.flow_config_id.clone();
    let touches_global_lan = both_down_touches_global_lan(&scope.scope_kind);

    // Clear the LAN-only default before touching the DB. If the DB write
    // fails, the worst case is a direct path that the next publish can
    // replace; the alternative order leaves a dead ifindex live and drops
    // every LAN packet.
    //
    // Only the default scope owns `lan_only_default` and the global drop
    // switch. A `group`/`device` scope must leave them alone: its fallback is
    // "stop matching members in the LPM table", so that slice falls back to
    // the default scope instead of taking the whole LAN down.
    if touches_global_lan && direct {
        // 直连之前先撤断网开关，否则清了 map 也照样丢包。
        state.route_service.set_lan_default_drop(false).await;
        let routes = state.route_service.get_all_ipv4_wan_routes().await;
        for tun_link in [MIHOMO_TUN_LINK_ID, SINGBOX_TUN_LINK_ID] {
            if let Some(tun) = routes.get(&RouteOwner::Link(tun_link)).cloned()
                && tun.info.lan_only_default
            {
                let mut cleared = tun;
                cleared.info.lan_only_default = false;
                state.route_service.insert_ipv4_link_route(tun_link, cleared).await;
            }
        }
        // The per-route refresh above already clears the map when the last
        // flag goes away. Call it once more so a route that vanished without
        // a refresh (crash/race) cannot leave a stale ifindex behind.
        state.route_service.refresh_default_router().await;
    } else if touches_global_lan && drop {
        // `fallback_action=drop`：两个出口都不可用时真断网。开关在 LAN ingress
        // 的 flow-0 判断最前面，写入 DB 之前武装，避免"库里已 both_down、
        // 实际还在走物理 WAN"的漏包窗口。map 保持不动，恢复时按原状态重发。
        state.route_service.set_lan_default_drop(true).await;
    }

    let now = now_secs();
    // One label for both the scope and the flow so the UI shows the same
    // reason: a slice scope falls back to the default scope instead of
    // taking the LAN direct/drop.
    let fallback_reason = if !touches_global_lan {
        "both_down_slice_fallback"
    } else if direct {
        "both_down_direct"
    } else if drop {
        "both_down_drop"
    } else {
        "both_down_drop_pending"
    };
    let next_revision = flow.compiled_revision.saturating_add(1);
    let txn = db.begin().await.map_err(|e| e.to_string())?;

    ScopeActive {
        scope_id: sea_orm::Set(scope.scope_id.clone()),
        active_egress: sea_orm::Set(None),
        state: sea_orm::Set("both_down".to_string()),
        last_reason: sea_orm::Set(Some(fallback_reason.to_string())),
        version: sea_orm::Set(scope.version.saturating_add(1)),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    // Keep the compiled revision increasing and the DB honest: there is no
    // live flow for this scope while both egresses are down.
    SystemFlowActive {
        system_flow_id: sea_orm::Set(flow.system_flow_id.clone()),
        flow_id: sea_orm::Set(None),
        flow_config_id: sea_orm::Set(None),
        target_egress: sea_orm::Set(None),
        state: sea_orm::Set("disabled".to_string()),
        compiled_revision: sea_orm::Set(next_revision),
        last_error: sea_orm::Set(Some(fallback_reason.to_string())),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.to_string()),
        event_type: sea_orm::Set("both_down".to_string()),
        from_egress: sea_orm::Set(Some(expected_active.to_string())),
        to_egress: sea_orm::Set(None),
        reason: sea_orm::Set("both_down".to_string()),
        actor: sea_orm::Set("system".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now),
        completed_at: sea_orm::Set(Some(now)),
        detail_json: sea_orm::Set(json!({
            "fallback_action": flow.fallback_action,
            "alternative_egress": expected_alternative,
            "compiled_revision": next_revision,
        })),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    txn.commit().await.map_err(|e| e.to_string())?;

    // The system_flow pointer is gone, so the old flow can no longer be
    // reached. Delete it after the commit; an orphan is harmless, a live
    // flow that matches LAN is not.
    if let Some(id) = old_flow_id
        && let Ok(uuid) = uuid::Uuid::parse_str(&id)
        && let Err(e) = state.managed.flow_rule_service.delete_flow_cascade(uuid).await
    {
        tracing::warn!(error = %e, "failed to delete old flow after both_down");
    }
    if direct
        && let Err(e) = landscape_ebpf::maps::flow::reconcile_flow_match_map(&state.ebpf_paths, &[])
    {
        tracing::warn!(error = %e, "failed to clear flow_match_map after both_down");
    }
    if !touches_global_lan && let Err(e) = rebuild_lan_scope_map(state).await {
        // `active_egress` is now NULL, so the rebuild drops this scope's
        // members and the slice falls back to the default scope. If the
        // rebuild fails the members keep pointing at a dead TUN, so surface
        // it instead of silently leaving blackholed clients.
        tracing::warn!(error = %e, scope_id = %scope_id, "failed to drop scope members after both_down");
    }

    Ok(true)
}

/// Recover from `both_down`: primary first, standby second. Uses the normal
/// switch path so version, cooldown, readiness and event semantics stay in
/// one place. Primary precedence implements the documented "主优先、备其次".
async fn try_recover_both_down(state: &LandscapeApp, scope: &ScopeModel) -> Result<(), String> {
    if !auto_failover_allowed(&scope.state, &scope.failover_policy, scope.maintenance) {
        return Ok(());
    }
    let primary = scope.preferred_primary_egress.clone();
    let standby = scope.standby_egress.clone();
    let mut candidates = Vec::new();
    if let Some(primary) = primary {
        candidates.push(("primary", primary));
    }
    if let Some(standby) = standby
        && candidates.iter().all(|(_, id)| id != &standby)
    {
        candidates.push(("standby", standby));
    }

    for (kind, egress_id) in candidates {
        if !egress_hard_healthy(state, &egress_id).await || !egress_proxy_ready(&egress_id).await {
            continue;
        }
        match apply_scope_switch(
            state,
            &scope.scope_id,
            kind,
            "auto_recover",
            "both_down_recovered",
            "system",
            Some(scope.version),
            false,
            true,
        )
        .await
        {
            Ok(_) => {
                tracing::warn!(
                    scope_id = %scope.scope_id,
                    egress = %egress_id,
                    kind,
                    "both_down recovered; republished LAN default"
                );
                return Ok(());
            }
            Err((status, body)) => {
                return Err(format!("recovery switch rejected: {status} {}", body.0));
            }
        }
    }
    Ok(())
}

async fn egress_hard_healthy(state: &LandscapeApp, egress_id: &str) -> bool {
    let Some(db) = db() else { return false };
    let Ok(Some(wiring)) = WiringEntity::find_by_id(egress_id.to_string()).one(&db).await else {
        return false;
    };
    if wiring.state != "active" {
        return false;
    }
    let Some(app) = AppId::from_key(&wiring.app_id) else { return false };
    let status = runtime::status(app).await;
    if !status["active"].as_bool().unwrap_or(false)
        || !status["listening"].as_bool().unwrap_or(false)
    {
        return false;
    }
    if get_iface_by_name(&wiring.iface_name).await.is_none() {
        return false;
    }
    let Ok(link_id) = uuid::Uuid::parse_str(&wiring.link_id) else { return false };
    state.route_service.get_ipv4_wan_route(&RouteOwner::Link(link_id)).await.is_some()
}

async fn egress_proxy_ready(egress_id: &str) -> bool {
    let Some(db) = db() else { return false };
    let Ok(Some(wiring)) = WiringEntity::find_by_id(egress_id.to_string()).one(&db).await else {
        return false;
    };
    let Some(app) = AppId::from_key(&wiring.app_id) else { return false };
    // 没有节点就等于没有上游：这时 mixed 口仍可能接受 CONNECT（规则把探测地址
    // 判了直连），切过去就是黑洞（DT-530）。
    let nodes = crate::apps::insight::ctrl_get(app, "/proxies")
        .await
        .as_ref()
        .map(crate::apps::insight::egress_node_count)
        .unwrap_or(0);
    nodes > 0 && mixed_proxy_ready(wiring.mixed_port).await
}

/// 注入连接池并在后台做一次启动回填。失败只记日志，不能让旧服务起不来。
///
/// 回填会查 `systemctl` 和内核二进制版本，最坏要等多个 60 秒超时。它只是
/// Phase 1 的影子观测数据，不能挡在面板 443 前面；否则一次内核探测卡住
/// 就会被 `Restart=always` 放大成启动循环。
pub async fn init(db: DatabaseConnection) {
    let _ = WIRING_DB.set(db.clone());
    tokio::spawn(async move {
        match backfill(&db).await {
            Ok(report) => tracing::info!(report = %report, "app wiring shadow backfill done"),
            Err(e) => tracing::warn!("app wiring shadow backfill failed: {e}"),
        }
    });
}

/// 两个透明出口应用的固定接线参数。mihomo 是主出口，sing-box 是备出口；
/// 二者都建 TUN、都登记成链路，差别只在是否自动加入默认 LAN scope。
struct TransparentApp {
    id: AppId,
    key: &'static str,
    iface: &'static str,
    link_id: uuid::Uuid,
    subnet: &'static str,
    mixed_port: i32,
    controller_port: i32,
    dns_port: i32,
    joins_default_scope: bool,
}

fn mihomo_desc() -> TransparentApp {
    let (mixed_port, controller_port, dns_port) = manifest_ports(AppId::Mihomo);
    TransparentApp {
        id: AppId::Mihomo,
        key: MIHOMO_APP,
        iface: MIHOMO_TUN_IFACE,
        link_id: MIHOMO_TUN_LINK_ID,
        subnet: manifest_subnet(AppId::Mihomo),
        mixed_port,
        controller_port,
        dns_port,
        joins_default_scope: true,
    }
}

fn singbox_desc() -> TransparentApp {
    let (mixed_port, controller_port, dns_port) = manifest_ports(AppId::SingBox);
    TransparentApp {
        id: AppId::SingBox,
        key: SINGBOX_APP,
        iface: SINGBOX_TUN_IFACE,
        link_id: SINGBOX_TUN_LINK_ID,
        subnet: manifest_subnet(AppId::SingBox),
        mixed_port,
        controller_port,
        dns_port,
        joins_default_scope: false,
    }
}

/// 应用启动成功后补建/更新接线。mihomo 额外维护默认 LAN scope；sing-box
/// 只登记备出口，是否接管由用户在 scope 里显式决定。
pub async fn on_app_started(id: AppId) {
    let Some(db) = db() else {
        return;
    };
    let desc = match id {
        AppId::Mihomo => mihomo_desc(),
        AppId::SingBox => singbox_desc(),
        AppId::Tailscale => return,
        AppId::Zerotier => return,
    };
    if let Err(e) = sync_transparent_app(&db, &desc).await {
        tracing::warn!(app = desc.key, "app wiring update after start failed: {e}");
    }
}

/// 手动启动成功后，把「因为这台应用停掉而被摘空」的 scope 重新挂回去。
///
/// 停机时 `mark_inactive` 会把 active 置空、scope 落到 `manual_hold`，这是对的
/// ——不能让 API 假装应用还在。但用户随后手动启动，数据面还是直连：scope 没有
/// 任何代码把指针装回去。这里只认两类证据：scope 的 `preferred_primary_egress`
/// 就是刚启动的这条接线，且 `active_egress` 为空、state 停在 `manual_hold`。
/// 用户自己切走过（state 是 standby_active / 指向别的出口）的 scope 一律不动。
pub async fn reattach_after_start(state: &LandscapeApp, id: AppId) -> Value {
    let Some(db) = db() else {
        return json!({ "reattached": 0, "skipped": "no_db" });
    };
    let wiring = match WiringEntity::find().filter(WiringColumn::AppId.eq(id.key())).one(&db).await
    {
        Ok(Some(w)) => w,
        Ok(None) => return json!({ "reattached": 0, "skipped": "no_wiring" }),
        Err(e) => return json!({ "reattached": 0, "error": e.to_string() }),
    };
    if wiring.state != "active" {
        return json!({ "reattached": 0, "skipped": format!("wiring_{}", wiring.state) });
    }

    let scopes = match ScopeEntity::find()
        .filter(ScopeColumn::PreferredPrimaryEgress.eq(wiring.wiring_id.clone()))
        .filter(ScopeColumn::ActiveEgress.is_null())
        .filter(ScopeColumn::State.eq("manual_hold"))
        .all(&db)
        .await
    {
        Ok(rows) => rows,
        Err(e) => return json!({ "reattached": 0, "error": e.to_string() }),
    };

    let mut done = Vec::new();
    let mut failed = Vec::new();
    for scope in scopes {
        let now = now_secs();
        let old = scope.clone();
        let mut active: ScopeActive = scope.into();
        active.active_egress = sea_orm::Set(Some(wiring.wiring_id.clone()));
        active.state = sea_orm::Set("normal".to_string());
        active.last_reason = sea_orm::Set(Some("app_start_reattach".to_string()));
        active.version = sea_orm::Set(old.version.saturating_add(1));
        active.updated_at = sea_orm::Set(now);
        if let Err(e) = update_scope_row(&db, active, Some(old.version), &old.scope_id).await {
            let msg =
                e.1.0
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scope update failed")
                    .to_string();
            failed.push(json!({ "scope_id": old.scope_id, "error": msg }));
            continue;
        }
        match publish_active_scope_locked(state, &old.scope_id).await {
            Ok(published) => {
                write_switch_event(
                    &db,
                    &old.scope_id,
                    "scope_reattach",
                    "app_start",
                    None,
                    Some(wiring.wiring_id.clone()),
                    json!({
                        "app": wiring.app_id,
                        "flow_id": published["flow_id"],
                        "compiled_revision": published["compiled_revision"],
                    }),
                    "user",
                )
                .await;
                done.push(json!({
                    "scope_id": old.scope_id,
                    "scope_kind": old.scope_kind,
                    "flow_id": published["flow_id"],
                }));
            }
            Err(e) => {
                // 发布失败就把指针退回空：宁可继续显示“没有出口”，也不让 API
                // 说这个应用在带 LAN、而数据面一条槽都没装。
                let restored = restore_scope_row(&db, &old.scope_id, &old).await;
                failed.push(json!({
                    "scope_id": old.scope_id,
                    "error": e,
                    "restored": restored,
                }));
            }
        }
    }

    json!({ "reattached": done.len(), "items": done, "failed": failed })
}

/// 应用停止后把接线事实改成 detached；如果它正承担 active 或 standby，
/// 同步清掉 scope 里的指针，避免 API 继续显示“还在用”。
pub async fn on_app_stopped(id: AppId) {
    let Some(db) = db() else {
        return;
    };
    if let Err(e) = mark_inactive(&db, id.key(), "detached").await {
        tracing::warn!(app = id.key(), "app wiring update after stop failed: {e}");
    }
}

/// 卸载后把接线行标成 deleted，避免 API 继续显示一条已不存在的出口。
pub async fn on_app_uninstalled(id: AppId) {
    let Some(db) = db() else {
        return;
    };
    if let Err(e) = mark_inactive(&db, id.key(), "deleted").await {
        tracing::warn!(app = id.key(), "app wiring update after uninstall failed: {e}");
    }
}

async fn mark_inactive(
    db: &DatabaseConnection,
    app_key: &str,
    wiring_state: &str,
) -> Result<(), String> {
    let Some(wiring) = WiringEntity::find()
        .filter(WiringColumn::AppId.eq(app_key))
        .one(db)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let now = now_secs();
    let txn = db.begin().await.map_err(|e| e.to_string())?;
    WiringActive {
        wiring_id: sea_orm::Set(wiring.wiring_id.clone()),
        state: sea_orm::Set(wiring_state.to_string()),
        health_json: sea_orm::Set(json!({
            "process_alive": false,
            "tun_present": false,
            "checked_at": now,
        })),
        last_health_at: sea_orm::Set(Some(now)),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    // A stopped app can be active in one scope and standby in another. Clear
    // both pointers; only the active one needs a SystemFlow teardown.
    let scopes = ScopeEntity::find()
        .filter(
            ScopeColumn::ActiveEgress
                .eq(wiring.wiring_id.clone())
                .or(ScopeColumn::StandbyEgress.eq(wiring.wiring_id.clone())),
        )
        .all(&txn)
        .await
        .map_err(|e| e.to_string())?;

    for scope in scopes {
        let was_active = scope.active_egress.as_deref() == Some(wiring.wiring_id.as_str());
        let was_standby = scope.standby_egress.as_deref() == Some(wiring.wiring_id.as_str());
        if !was_active && !was_standby {
            continue;
        }
        let mut active = ScopeActive {
            scope_id: sea_orm::Set(scope.scope_id.clone()),
            version: sea_orm::Set(scope.version + 1),
            last_reason: sea_orm::Set(Some(
                if was_active { "app_stop" } else { "standby_stop" }.to_string(),
            )),
            updated_at: sea_orm::Set(now),
            ..Default::default()
        };
        if was_active {
            active.active_egress = sea_orm::Set(None);
            active.state = sea_orm::Set("manual_hold".to_string());
        }
        if was_standby {
            active.standby_egress = sea_orm::Set(None);
        }
        active.update(&txn).await.map_err(|e| e.to_string())?;

        if was_active
            && let Some(flow) = SystemFlowEntity::find()
                .filter(SystemFlowColumn::ScopeId.eq(scope.scope_id))
                .one(&txn)
                .await
                .map_err(|e| e.to_string())?
        {
            SystemFlowActive {
                system_flow_id: sea_orm::Set(flow.system_flow_id),
                target_egress: sea_orm::Set(None),
                state: sea_orm::Set("disabled".to_string()),
                updated_at: sea_orm::Set(now),
                ..Default::default()
            }
            .update(&txn)
            .await
            .map_err(|e| e.to_string())?;
        }
    }
    txn.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// 启动回填入口：按实际运行态回填两个透明出口应用，未知应用不猜。
pub async fn backfill(db: &DatabaseConnection) -> Result<Value, String> {
    let mihomo = sync_mihomo(db).await?;
    let singbox = sync_singbox(db).await?;
    Ok(json!({ "mihomo": mihomo, "singbox": singbox }))
}

async fn sync_mihomo(db: &DatabaseConnection) -> Result<Value, String> {
    sync_transparent_app(db, &mihomo_desc()).await
}

async fn sync_singbox(db: &DatabaseConnection) -> Result<Value, String> {
    sync_transparent_app(db, &singbox_desc()).await
}

async fn sync_transparent_app(
    db: &DatabaseConnection,
    app: &TransparentApp,
) -> Result<Value, String> {
    let status = runtime::status(app.id).await;
    let installed = status["installed"].as_bool().unwrap_or(false);
    if !installed {
        // 没有应用就清掉“还在提供出口”的假象；保留行做审计，不物理删除。
        mark_inactive(db, app.key, "deleted").await?;
        return Ok(json!({ "app_id": app.key, "state": "absent", "created": false }));
    }

    let running = status["active"].as_bool().unwrap_or(false);
    let listening = status["listening"].as_bool().unwrap_or(false);
    // 应用配置还没按新命名重生成时，网卡仍是 `landscape-tun*`：这时必须继续认，
    // 否则升级瞬间两个出口都被判 degraded，默认 scope 会掉进 both_down。
    let iface = match get_iface_by_name(app.iface).await {
        Some(iface) => Some(iface),
        None => match legacy_app_tun_iface(app.key) {
            Some(legacy) => get_iface_by_name(legacy).await,
            None => None,
        },
    };
    let tun_present = iface.is_some();
    let state = if running && tun_present {
        "active"
    } else if running {
        "degraded"
    } else {
        "reserved"
    };
    let now = now_secs();
    let health = json!({
        "process_alive": running,
        "mixed_port_ok": listening,
        "controller_ok": Value::Null,
        "tun_present": tun_present,
        "ifindex": iface.as_ref().map(|i| i.index),
        "proxy_ready": Value::Null,
        "api_ready": Value::Null,
        "checked_at": now,
    });

    let existing = WiringEntity::find()
        .filter(WiringColumn::AppId.eq(app.key))
        .one(db)
        .await
        .map_err(|e| e.to_string())?;

    let (wiring_id, created) = match existing {
        Some(w) => {
            let active = WiringActive {
                wiring_id: sea_orm::Set(w.wiring_id.clone()),
                state: sea_orm::Set(state.to_string()),
                health_json: sea_orm::Set(health),
                last_ifindex: sea_orm::Set(iface.as_ref().map(|i| i.index as i32)),
                last_health_at: sea_orm::Set(Some(now)),
                materialized_at: sea_orm::Set(if state == "active" {
                    w.materialized_at.or(Some(now))
                } else {
                    w.materialized_at
                }),
                updated_at: sea_orm::Set(now),
                ..Default::default()
            };
            active.update(db).await.map_err(|e| e.to_string())?;
            (w.wiring_id, false)
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            WiringActive {
                wiring_id: sea_orm::Set(id.clone()),
                app_id: sea_orm::Set(app.key.to_string()),
                wiring_kind: sea_orm::Set("transparent_egress".to_string()),
                iface_name: sea_orm::Set(app.iface.to_string()),
                subnet: sea_orm::Set(app.subnet.to_string()),
                link_id: sea_orm::Set(app.link_id.to_string()),
                mtu: sea_orm::Set(1500),
                mixed_port: sea_orm::Set(app.mixed_port),
                controller_port: sea_orm::Set(app.controller_port),
                dns_port: sea_orm::Set(app.dns_port),
                dns_upstream: sea_orm::Set("127.0.0.1:53".to_string()),
                state: sea_orm::Set(state.to_string()),
                health_json: sea_orm::Set(health),
                last_ifindex: sea_orm::Set(iface.as_ref().map(|i| i.index as i32)),
                materialized_at: sea_orm::Set((state == "active").then_some(now)),
                last_health_at: sea_orm::Set(Some(now)),
                created_at: sea_orm::Set(now),
                updated_at: sea_orm::Set(now),
                readonly: sea_orm::Set(1),
                ..Default::default()
            }
            .insert(db)
            .await
            .map_err(|e| e.to_string())?;
            (id, true)
        }
    };

    let mut scope_created = false;
    if app.joins_default_scope && state == "active" {
        scope_created = ensure_default_scope(db, &wiring_id).await?;
    }

    Ok(json!({
        "app_id": app.key,
        "wiring_id": wiring_id,
        "state": state,
        "created": created,
        "scope_created": scope_created,
    }))
}

/// Resolve the egress an existing scope should keep targeting during wiring
/// reconciliation.  The current active egress wins over the configured primary:
/// a standby takeover must survive a panel restart.
fn next_scope_egress(preferred: Option<&str>, active: Option<&str>, wiring_id: &str) -> String {
    active.or(preferred).unwrap_or(wiring_id).to_string()
}

/// wiring reconcile 是否应跳过这条 scope。
///
/// 维护窗口（`maintenance=1`）与手动接管（`manual_hold` / `both_down`）期间
/// `active_egress` 是有意置空的：健康刷新或应用重启不能把它当作「新部署还没
/// 迁移」而补回主出口，否则窗口提前结束、释放规则也跟着走错分支。
fn wiring_reconcile_should_skip(state: &str, maintenance: i32) -> bool {
    maintenance == 1 || matches!(state, "manual_hold" | "both_down")
}

async fn ensure_default_scope(db: &DatabaseConnection, wiring_id: &str) -> Result<bool, String> {
    let scope = ScopeEntity::find()
        .filter(ScopeColumn::ScopeKind.eq("default_lan"))
        .one(db)
        .await
        .map_err(|e| e.to_string())?;
    let now = now_secs();

    if let Some(scope) = scope {
        // 维护窗口与手动接管期间 `active_egress` 是有意置空的。应用在窗口里重启
        // 会触发本函数（`on_app_started` → backfill），若这里再把 active 补回主
        // 出口，窗口会被提前结束：scope 已经变成 `normal`/`migration`，释放的
        // 判定也就从 Restore 退化成 Keep。
        if wiring_reconcile_should_skip(scope.state.as_str(), scope.maintenance) {
            return Ok(false);
        }
        // Wiring reconciliation runs on every panel start and on every app
        // health refresh.  It must not re-assert "this wiring is primary" on an
        // existing scope: doing so silently cancels a standby takeover and
        // rewrites last_reason on each restart.
        let preferred = scope.preferred_primary_egress.clone();
        let next_active =
            next_scope_egress(preferred.as_deref(), scope.active_egress.as_deref(), wiring_id);
        let mut active = ScopeActive {
            scope_id: sea_orm::Set(scope.scope_id.clone()),
            updated_at: sea_orm::Set(now),
            ..Default::default()
        };
        if preferred.is_none() {
            active.preferred_primary_egress = sea_orm::Set(Some(wiring_id.to_string()));
        }
        if scope.active_egress.is_none() {
            active.active_egress = sea_orm::Set(Some(next_active.clone()));
            active.state = sea_orm::Set("normal".to_string());
            active.last_reason = sea_orm::Set(Some("migration".to_string()));
        }
        if preferred.is_none() || scope.active_egress.is_none() {
            active.update(db).await.map_err(|e| e.to_string())?;
        }
        sync_system_flow(db, &scope.scope_id, &next_active).await?;
        return Ok(false);
    }

    let txn = db.begin().await.map_err(|e| e.to_string())?;
    let scope_id = uuid::Uuid::new_v4().to_string();
    ScopeActive {
        scope_id: sea_orm::Set(scope_id.clone()),
        scope_kind: sea_orm::Set("default_lan".to_string()),
        preferred_primary_egress: sea_orm::Set(Some(wiring_id.to_string())),
        active_egress: sea_orm::Set(Some(wiring_id.to_string())),
        failover_policy: sea_orm::Set("on_unexpected_failure".to_string()),
        ipv6_policy: sea_orm::Set("direct".to_string()),
        state: sea_orm::Set("normal".to_string()),
        last_reason: sea_orm::Set(Some("migration".to_string())),
        created_at: sea_orm::Set(now),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    let match_summary = json!({
        "scope_kind": "default_lan",
        "description": "All LAN clients without a more specific scope",
    });
    let match_hash = Sha256::digest(match_summary.to_string().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    SystemFlowActive {
        system_flow_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.clone()),
        target_egress: sea_orm::Set(Some(wiring_id.to_string())),
        fallback_action: sea_orm::Set("direct".to_string()),
        match_summary_json: sea_orm::Set(match_summary),
        match_hash: sea_orm::Set(match_hash),
        compiled_revision: sea_orm::Set(0),
        state: sea_orm::Set("pending".to_string()),
        readonly: sea_orm::Set(1),
        created_at: sea_orm::Set(now),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id),
        event_type: sea_orm::Set("migration".to_string()),
        from_egress: sea_orm::Set(None),
        to_egress: sea_orm::Set(Some(wiring_id.to_string())),
        reason: sea_orm::Set("migration".to_string()),
        actor: sea_orm::Set("migration".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now),
        completed_at: sea_orm::Set(Some(now)),
        detail_json: sea_orm::Set(json!({"phase": "phase_1_backfill"})),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    txn.commit().await.map_err(|e| e.to_string())?;
    Ok(true)
}

fn keeps_published_lan_default(
    state: &str,
    flow_id: Option<i32>,
    flow_config_id: Option<&str>,
    target_egress: Option<&str>,
    wiring_id: &str,
) -> bool {
    state == "active"
        && flow_id == Some(0)
        && flow_config_id.is_none()
        && target_egress == Some(wiring_id)
}

/// 非默认 scope 的「已发布」形态：`state=active`，没有 flow（`flow_id` /
/// `flow_config_id` 都是 NULL），出口指向本接线。这类 scope 靠 `scope_cidr`
/// 的 LPM 表分流，健康刷新同样不能把它打回 `pending`。
fn keeps_published_scope_redirect(
    state: &str,
    flow_id: Option<i32>,
    flow_config_id: Option<&str>,
    target_egress: Option<&str>,
    wiring_id: &str,
) -> bool {
    state == "active"
        && flow_id.is_none()
        && flow_config_id.is_none()
        && target_egress == Some(wiring_id)
}

async fn sync_system_flow(
    db: &DatabaseConnection,
    scope_id: &str,
    wiring_id: &str,
) -> Result<(), String> {
    let Some(flow) = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id))
        .one(db)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    // A published LAN-only redirect (mihomo TUN) owns flow 0 and has no
    // flow_config row.  App health refreshes must not knock it back to
    // pending: that would clear the LAN default on the next restart and
    // silently send LAN traffic back to the physical WAN.
    if keeps_published_lan_default(
        &flow.state,
        flow.flow_id,
        flow.flow_config_id.as_deref(),
        flow.target_egress.as_deref(),
        wiring_id,
    ) || keeps_published_scope_redirect(
        &flow.state,
        flow.flow_id,
        flow.flow_config_id.as_deref(),
        flow.target_egress.as_deref(),
        wiring_id,
    ) {
        return Ok(());
    }
    SystemFlowActive {
        system_flow_id: sea_orm::Set(flow.system_flow_id),
        target_egress: sea_orm::Set(Some(wiring_id.to_string())),
        state: sea_orm::Set("pending".to_string()),
        updated_at: sea_orm::Set(now_secs()),
        ..Default::default()
    }
    .update(db)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ------------------------------------------------------- Phase 2 发布器

fn flow_match_rules(cidrs: &[(std::net::Ipv4Addr, u8)]) -> Vec<FlowEntryRule> {
    cidrs
        .iter()
        .map(|(ip, prefix_len)| FlowEntryRule {
            qos: None,
            mode: FlowEntryMatchMode::Ip {
                ip: std::net::IpAddr::V4(*ip),
                prefix_len: *prefix_len,
            },
        })
        .collect()
}

fn match_summary(scope_kind: &str, prefixes: &[ScopePrefix]) -> Value {
    let mut ipv4_cidrs = Vec::new();
    let mut ipv6_cidrs = Vec::new();
    for prefix in prefixes {
        match prefix {
            ScopePrefix::V4(..) => ipv4_cidrs.push(prefix.canonical()),
            ScopePrefix::V6(..) => ipv6_cidrs.push(prefix.canonical()),
        }
    }
    json!({
        "scope_kind": scope_kind,
        "ipv4_cidrs": ipv4_cidrs,
        "ipv6_cidrs": ipv6_cidrs,
    })
}

fn match_hash(summary: &Value) -> String {
    Sha256::digest(summary.to_string().as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn ipv4_cidr_contains(network: Ipv4Addr, prefix: u8, ip: Ipv4Addr) -> bool {
    if prefix > 32 {
        return false;
    }
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    (u32::from(network) & mask) == (u32::from(ip) & mask)
}

/// Refuse to compile a SystemFlow whose LAN match covers a WAN or management
/// address. `get_ipv4_lan_cidrs()` already excludes `WanReachable` routes, but
/// this guard is the last line of defense: a misclassified interface or a
/// future caller must not be able to redirect the management plane into the
/// app TUN.
async fn reject_wan_overlap(state: &LandscapeApp, cidrs: &[(Ipv4Addr, u8)]) -> Result<(), String> {
    let wan_routes = state.route_service.get_all_ipv4_wan_routes().await;
    for (network, prefix) in cidrs {
        for target in wan_routes.values() {
            if target.info.is_docker {
                continue;
            }
            for addr in [target.info.iface_ip, target.info.gateway_ip] {
                let IpAddr::V4(ip) = addr else { continue };
                if ipv4_cidr_contains(*network, *prefix, ip) {
                    return Err(format!(
                        "SystemFlow CIDR {network}/{prefix} overlaps WAN/management address {ip} on {}; refusing to publish",
                        target.info.iface_name
                    ));
                }
            }
        }
    }
    Ok(())
}

/// A SystemFlow target must have a dedicated WAN egress chain *unless* it is
/// the mihomo TUN handled by the `lan_default_redirect` path below. App TUN
/// links register with `link_chain_id = 0` on purpose: LAN packets are
/// redirected into the TUN from `tc_lan_ingress` through flow 0, not re-routed
/// through the generic WAN egress slot path. Any other chain-0 target would
/// install a slot with no egress root and can blackhole the LAN.
fn ensure_supported_target_chain(link_chain_id: u16, iface_name: &str) -> Result<(), String> {
    if link_chain_id == 0 {
        return Err(format!(
            "{UNSUPPORTED_TARGET_PREFIX}: {iface_name} has no dedicated WAN egress chain (link_chain_id=0); publishing would blackhole LAN traffic"
        ));
    }
    Ok(())
}

fn publish_error_code(error: &str) -> &'static str {
    if error.starts_with(UNSUPPORTED_TARGET_PREFIX) {
        "E_SYSTEM_FLOW_UNSUPPORTED_TARGET"
    } else {
        "E_SYSTEM_FLOW_PUBLISH_FAILED"
    }
}

/// Whether the persisted SystemFlow says this app TUN owns the default LAN
/// egress. Used by `tun_link` when it re-registers the device (including after
/// a panel restart, when the in-memory route map is empty).
pub(crate) async fn tun_default_requested(link_id: uuid::Uuid) -> bool {
    let Some(db) = db() else { return false };
    let Ok(flow) = SystemFlowEntity::find()
        .filter(SystemFlowColumn::State.eq("active"))
        .filter(SystemFlowColumn::FlowId.eq(0))
        .one(&db)
        .await
    else {
        return false;
    };
    let Some(target) = flow.and_then(|f| f.target_egress) else { return false };
    let Ok(wiring) = WiringEntity::find_by_id(target).one(&db).await else { return false };
    wiring.is_some_and(|w| w.state == "active" && w.link_id == link_id.to_string())
}

/// `proxy_ready` 的门：进程活着、mixed 口在听、隧道里真有字节回来，
/// 且控制器里至少有 1 个真出口节点。缺一条就落 false——切备目标不能是黑洞（DT-530）。
fn proxy_ready_decision(
    running: bool,
    mixed_port_ok: bool,
    connect_ok: bool,
    egress_nodes: usize,
) -> bool {
    running && mixed_port_ok && connect_ok && egress_nodes > 0
}

/// 探「代理真能干活」只能看**隧道里真的有字节回来**。
///
/// 两点都是现场教训：①探测目标不能是会被规则判直连的域名——`www.gstatic.com`
/// 命中 `geosite-cn` → DIRECT，节点全挂、策略组选中 `block` 时 CONNECT 仍然 200；
/// ②只有 CONNECT 的 200 不够——sing-box 在真正拨号前就回 200，黑洞同样是 200。
/// 所以用境外 IP 字面量，并在隧道里发一条 HTTP 请求，必须读到响应首行（DT-530）。
const PROXY_PROBE_IP: &str = "1.1.1.1";
const PROXY_PROBE_PORT: u16 = 80;

fn tunnel_carried_bytes(connect_line: &str, origin_line: &str) -> bool {
    connect_line.starts_with("HTTP/1.1 200") && origin_line.starts_with("HTTP/")
}

/// 一次 CONNECT + 一次 GET。返回端到端毫秒数；端口开、节点在、但流量过不去时
/// 这里会 timeout 或连接被 reset，只有真收到响应才返回 Some。
async fn mixed_proxy_rtt(port: i32) -> Option<u64> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    if !(1..=65535).contains(&port) {
        return None;
    }
    let started = std::time::Instant::now();
    let probe = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port as u16)).await.ok()?;
        let connect = format!(
            "CONNECT {ip}:{p} HTTP/1.1\r\nHost: {ip}:{p}\r\n\r\n",
            ip = PROXY_PROBE_IP,
            p = PROXY_PROBE_PORT
        );
        stream.write_all(connect.as_bytes()).await.ok()?;
        let mut buf = [0u8; 64];
        let n = stream.read(&mut buf).await.ok()?;
        let connect_line =
            String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
        stream
            .write_all(
                format!(
                    "GET / HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nUser-Agent: landscape-probe\r\n\r\n",
                    PROXY_PROBE_IP, PROXY_PROBE_PORT
                )
                .as_bytes(),
            )
            .await
            .ok()?;
        let n = stream.read(&mut buf).await.ok()?;
        let origin_line =
            String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
        tunnel_carried_bytes(&connect_line, &origin_line)
            .then(|| started.elapsed().as_millis() as u64)
    };
    tokio::time::timeout(std::time::Duration::from_secs(4), probe).await.ok().flatten()
}

async fn mixed_proxy_ready(port: i32) -> bool {
    mixed_proxy_rtt(port).await.is_some()
}

/// 一次探针采到的原始事实。单独建模是为了能对「哪些信号进快照」做纯单测：
/// 控制器能连不等于 API 能读，API 能读也不等于代理真的有出口节点。
#[derive(Debug, Clone, Copy)]
struct HealthProbe {
    process_alive: bool,
    mixed_port_ok: bool,
    controller_ok: bool,
    tun_present: bool,
    ifindex: Option<i32>,
    dns_port_ok: bool,
    proxy_ready: bool,
    api_ready: bool,
    checked_at: i64,
}

fn probe_json(p: HealthProbe) -> Value {
    json!({
        "process_alive": p.process_alive,
        "mixed_port_ok": p.mixed_port_ok,
        "controller_ok": p.controller_ok,
        "tun_present": p.tun_present,
        "ifindex": p.ifindex,
        "dns_port_ok": p.dns_port_ok,
        "proxy_ready": p.proxy_ready,
        "api_ready": p.api_ready,
        "checked_at": p.checked_at,
    })
}

/// 清单声明了哪些能力，就只采哪些信号（Phase 6 第二片）。
///
/// 为什么不能一律采：给没有控制器的应用连 9095、给没有 DNS 的应用连 1053，
/// 结果永远是 false，界面上就变成一堆「异常」，而这类应用（Tailscale）本来
/// 就没有这些入口。这里按 `AppManifest` 的 `tun`/`dns`/`controller`/
/// `provides_egress` 收口，`false` 的语义是「不适用」，不是「检查失败」。
fn apply_manifest_capabilities(
    m: &landscape_apps::manifest::AppManifest,
    raw: HealthProbe,
) -> HealthProbe {
    HealthProbe {
        process_alive: raw.process_alive,
        mixed_port_ok: m.provides_egress && raw.mixed_port_ok,
        controller_ok: m.controller && raw.controller_ok,
        tun_present: m.tun && raw.tun_present,
        ifindex: if m.tun { raw.ifindex } else { None },
        dns_port_ok: m.dns && raw.dns_port_ok,
        proxy_ready: m.provides_egress && raw.proxy_ready,
        api_ready: m.controller && raw.api_ready,
        checked_at: raw.checked_at,
    }
}

/// 端口能不能连：只判 TCP 可达，不判对方是不是真能干活（那是 proxy/api 的事）。
async fn port_open(port: i32) -> bool {
    if !(1..=65535).contains(&port) {
        return false;
    }
    let fut = tokio::net::TcpStream::connect(("127.0.0.1", port as u16));
    tokio::time::timeout(std::time::Duration::from_millis(600), fut)
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
}

/// 每 15s 把接线健康快照写回库：只更新 `health_json` 与 `last_ifindex/checked_at`，
/// 不改 `state`（状态仍由 health_tick 的硬健康 + 切备策略决定），也不碰 scope。
async fn refresh_wiring_health() -> Result<(), String> {
    let Some(db) = db() else { return Ok(()) };
    let wirings = WiringEntity::find().all(&db).await.map_err(|e| e.to_string())?;
    let now = now_secs();
    for w in wirings {
        let Some(app) = AppId::from_key(&w.app_id) else {
            continue;
        };
        let status = runtime::status(app).await;
        let running = status["active"].as_bool().unwrap_or(false);
        let listening = status["listening"].as_bool().unwrap_or(false);
        // 清单是能力与资源的唯一来源：没声明的能力连都不连，别把「没有这个
        // 入口」记成「入口挂了」。
        let m = landscape_apps::manifest::manifest(app);
        let iface = if m.tun {
            match get_iface_by_name(&w.iface_name).await {
                Some(iface) => Some(iface),
                None => match legacy_app_tun_iface(&w.app_id) {
                    Some(legacy) => get_iface_by_name(legacy).await,
                    None => None,
                },
            }
        } else {
            None
        };
        let mixed_port_ok = m.provides_egress && (listening || port_open(w.mixed_port).await);
        let controller_ok = m.controller && running && port_open(w.controller_port).await;
        // 控制器只监听回环且要密钥；`ctrl_get` 现读生效配置里的 secret，
        // 配置重生成换了密钥也不会误报 401。顺便把节点数取出来给 proxy_ready 兜底。
        let proxies = if m.controller {
            crate::apps::insight::ctrl_get(app, "/proxies").await
        } else {
            Err("manifest: app 没有控制器".to_string())
        };
        let egress_nodes = if m.provides_egress {
            proxies.as_ref().map(crate::apps::insight::egress_node_count).unwrap_or(0)
        } else {
            0
        };
        // 与 insight 共用同一个判据函数：两处各写一套 `OR` 一定会哪天互否。
        let api_ready = controller_ok && crate::apps::insight::api_readable(&proxies);
        let dns_port_ok = m.dns && port_open(w.dns_port).await;
        // 真走一次 CONNECT：端口开但节点全挂时必须落 false，否则切备目标是个黑洞。
        // 同一趟把端到端毫秒数记进 1 小时窗口；失败也记，但分位只取成功样本。
        let proxy_rtt_ms = if m.provides_egress && running && mixed_port_ok {
            mixed_proxy_rtt(w.mixed_port).await
        } else {
            None
        };
        record_wiring_latency(&w.wiring_id, now, proxy_rtt_ms);
        let connect_ok = proxy_rtt_ms.is_some();
        let proxy_ready = proxy_ready_decision(running, mixed_port_ok, connect_ok, egress_nodes);
        let raw = HealthProbe {
            process_alive: running,
            mixed_port_ok,
            controller_ok,
            tun_present: iface.is_some(),
            ifindex: iface.map(|i| i.index as i32),
            dns_port_ok,
            proxy_ready,
            api_ready,
            checked_at: now,
        };
        let probe = apply_manifest_capabilities(m, raw);
        let active = WiringActive {
            wiring_id: sea_orm::Set(w.wiring_id.clone()),
            health_json: sea_orm::Set(probe_json(probe)),
            last_ifindex: sea_orm::Set(probe.ifindex),
            last_health_at: sea_orm::Set(Some(now)),
            updated_at: sea_orm::Set(now),
            ..Default::default()
        };
        active.update(&db).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 这个 scope 的发布该走哪条路径。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PublishMode {
    /// 默认 scope + app TUN：flow 0 + `lan_only_default`。
    LanDefaultRedirect,
    /// 默认 scope + 普通链路：通用 flow（带 egress slot）。
    FlowMatch,
    /// 非默认 scope：不造 flow，靠 `rt4_lan_scope_map` 按源 CIDR 分流。
    LanScopeRedirect,
}

/// 发布路径的纯判定。默认 scope 只有「app TUN + chain 0」和「普通链路」两条
/// 合法路径；非默认 scope 一律走按源 CIDR 的 LPM 分流，因为它拿不到 flow 0
/// （那是默认出口的全局单例），也不该碰通用 slot 路径（app TUN 没有 egress 链）。
fn publish_mode(
    scope_kind: &str,
    app_id: &str,
    iface_name: &str,
    link_chain_id: u16,
) -> Result<PublishMode, String> {
    let is_app_tun = app_id == MIHOMO_APP || app_id == SINGBOX_APP;
    if scope_kind == "default_lan" {
        if is_app_tun && link_chain_id == 0 {
            return Ok(PublishMode::LanDefaultRedirect);
        }
        if link_chain_id == 0 {
            ensure_supported_target_chain(link_chain_id, iface_name)?;
        }
        return Ok(PublishMode::FlowMatch);
    }
    if is_app_tun {
        return Ok(PublishMode::LanScopeRedirect);
    }
    Err(format!(
        "{UNSUPPORTED_TARGET_PREFIX}: scope egress app `{app_id}` is not an app TUN; only the default scope may publish a physical link"
    ))
}

/// 发布时该用的 match：默认 scope 是整张 LAN，其余 scope 只匹配自己的成员。
/// 拿全 LAN 的 match 去编译第二个 scope 等于把整张 LAN 拽到它的出口上。
async fn scope_publish_prefixes(
    state: &LandscapeApp,
    db: &DatabaseConnection,
    scope: &ScopeModel,
) -> Result<Vec<ScopePrefix>, String> {
    if scope.scope_kind == "default_lan" {
        let cidrs = state.route_service.get_ipv4_lan_cidrs().await;
        if cidrs.is_empty() {
            return Err(
                "no IPv4 LAN CIDR is registered; refusing to compile an empty match".to_string()
            );
        }
        return Ok(cidrs.into_iter().map(|(addr, len)| ScopePrefix::V4(addr, len)).collect());
    }
    let members = ScopeCidrEntity::find()
        .filter(ScopeCidrColumn::ScopeId.eq(scope.scope_id.clone()))
        .all(db)
        .await
        .map_err(|e| e.to_string())?;
    if members.is_empty() {
        return Err(format!(
            "scope {} has no member CIDR; refusing to publish an empty match",
            scope.scope_id
        ));
    }
    let mut prefixes = Vec::with_capacity(members.len());
    for row in members {
        let prefix = parse_scope_prefix(&row.cidr)
            .map_err(|e| format!("scope {} has an invalid member CIDR: {e}", scope.scope_id))?;
        prefixes.push(prefix);
    }
    Ok(prefixes)
}

/// v4 成员前缀（通用 flow 编译与 WAN 重叠守卫只认 v4：`flow_match_map` 的
/// 匹配规则是 v4 的，v6 成员靠 `rt6_lan_scope_map` 生效，不需要也不该进 flow）。
fn v4_members(prefixes: &[ScopePrefix]) -> Vec<(Ipv4Addr, u8)> {
    prefixes
        .iter()
        .filter_map(|prefix| match prefix {
            ScopePrefix::V4(addr, len) => Some((*addr, *len)),
            ScopePrefix::V6(..) => None,
        })
        .collect()
}

/// mihomo TUN 只有在「配置里有节点」且「至少一个节点延迟可用、或 mixed 口真能
/// CONNECT」时才能承载 LAN 流量，否则整段流量会被送进死 TUN。
async fn ensure_proxy_can_carry_lan(app_id: &str, mixed_port: i32) -> Result<(), String> {
    if app_id != MIHOMO_APP {
        return Ok(());
    }
    let health = crate::apps::insight::snapshot(AppId::Mihomo).await;
    let has_alive_node = health["nodes"]
        .as_array()
        .is_some_and(|nodes| nodes.iter().any(|n| n["alive"].as_bool() == Some(true)));
    let mixed_ok = mixed_proxy_ready(mixed_port).await;
    if !health["proxy_ready"].as_bool().unwrap_or(false) || (!has_alive_node && !mixed_ok) {
        return Err("mihomo has no reachable proxy node; publishing would blackhole LAN traffic"
            .to_string());
    }
    Ok(())
}

/// Compile the scope's current active egress into a real `flow_configs` row
/// and publish it through `FlowRuleService`. The caller holds
/// `SCOPE_PUBLISH_LOCK`: scope switching updates `scope_ownership` and then
/// publishes, and must hold the lock across both steps so a second switch
/// cannot interleave between the row update and the compiler read.
///
/// This is intentionally the only write path for `system_flow`: it validates
/// that the TUN route slot exists before creating a flow (otherwise the eBPF
/// target would resolve to nothing and drop LAN traffic), and it rolls the
/// flow back if the `system_flow` row cannot be moved to `active`.
async fn publish_active_scope_locked(
    state: &LandscapeApp,
    scope_id: &str,
) -> Result<Value, String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;

    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("scope {scope_id} not found"))?;
    let target = scope
        .active_egress
        .clone()
        .ok_or_else(|| format!("scope {scope_id} has no active egress"))?;
    let wiring = WiringEntity::find_by_id(target.clone())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("active egress {target} not found"))?;
    if wiring.state != "active" {
        return Err(format!("active egress {target} is {}, not active", wiring.state));
    }
    // `proxy_ready` only means the config has node entries. For publishing a
    // default route we need at least one node that actually passed its delay
    // test, otherwise every LAN packet would be sent into a dead TUN.
    ensure_proxy_can_carry_lan(&wiring.app_id, wiring.mixed_port).await?;

    let link_id = uuid::Uuid::parse_str(&wiring.link_id)
        .map_err(|e| format!("wiring link_id is not a uuid: {e}"))?;
    let routes = state.route_service.get_all_ipv4_wan_routes().await;
    let Some(route) = routes.get(&RouteOwner::Link(link_id)) else {
        return Err(format!(
            "app egress route {} ({}) is not registered in the dataplane; app TUNs must be named `{MIHOMO_TUN_IFACE}` (mihomo) / `{SINGBOX_TUN_IFACE}` (sing-box) and have TUN enabled",
            wiring.iface_name, wiring.link_id
        ));
    };
    // App TUN links register with `link_chain_id = 0` on purpose. They cannot
    // use a generic WAN egress slot, but they *can* own flow 0 (the default LAN
    // egress) through `lan_only_default`, which never touches the kernel
    // default route. Every other chain-0 target is still unsupported.
    let mode =
        publish_mode(&scope.scope_kind, &wiring.app_id, &wiring.iface_name, route.link_chain_id)?;

    // match 按 scope 收窄：默认 scope 是全 LAN，其余 scope 只是自己的成员前缀。
    let prefixes = scope_publish_prefixes(state, &db, &scope).await?;
    let cidrs = v4_members(&prefixes);
    reject_wan_overlap(state, &cidrs).await?;
    tracing::info!(scope_id = %scope_id, ?prefixes, ?mode, "publishing SystemFlow after CIDR guard");

    let system_flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("system_flow for scope {scope_id} not found"))?;
    let old_flow = match system_flow.flow_config_id.as_deref() {
        Some(id) => {
            let uuid = uuid::Uuid::parse_str(id).map_err(|e| e.to_string())?;
            state.managed.flow_rule_service.find_by_id(uuid).await.map_err(|e| e.to_string())?
        }
        None => None,
    };

    let summary = match_summary(&scope.scope_kind, &prefixes);
    let hash = match_hash(&summary);
    let next_revision = system_flow.compiled_revision.saturating_add(1);

    if mode == PublishMode::LanScopeRedirect {
        // 非默认 scope 不造 flow：数据面已经按源 CIDR 查 `rt4_lan_scope_map`。
        // 造一条覆盖全 LAN 的 flow 会遮蔽 flow 0 的默认出口；只覆盖自己那段
        // 又和 LPM 表争同一段流量（`flow_match_map` 命中会让包走通用 slot，
        // 而 app TUN 没有 egress 链）。所以这里只推进指针与 match 摘要，再把
        // map 整表重灌一次：数据面先动、DB 指针后动，失败时下次发布重来即可。
        let (entries, members) = rebuild_lan_scope_map(state).await?;
        if entries < members {
            tracing::warn!(
                scope_id = %scope_id,
                entries,
                members,
                "scope publish: egress route missing for some members"
            );
        }
        let _ = SystemFlowActive {
            system_flow_id: sea_orm::Set(system_flow.system_flow_id.clone()),
            flow_id: sea_orm::Set(None),
            flow_config_id: sea_orm::Set(None),
            target_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
            match_summary_json: sea_orm::Set(summary.clone()),
            match_hash: sea_orm::Set(hash),
            compiled_revision: sea_orm::Set(next_revision),
            state: sea_orm::Set("active".to_string()),
            last_compiled_at: sea_orm::Set(Some(now_secs())),
            last_error: sea_orm::Set(None),
            updated_at: sea_orm::Set(now_secs()),
            ..Default::default()
        }
        .update(&db)
        .await
        .map_err(|e| format!("system_flow update failed: {e}"))?;

        // 若这个 scope 曾经误发过一条 flow，现在必须删掉：它仍留在
        // `flow_match_map` 里，会继续抢同一段流量。
        if let Some(old) = old_flow
            && let Err(e) = state.managed.flow_rule_service.delete_flow_cascade(old.id).await
        {
            tracing::warn!(error = %e, "failed to delete stale flow for scope redirect");
        }

        let _ = EventActive {
            event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
            scope_id: sea_orm::Set(scope_id.to_string()),
            event_type: sea_orm::Set("system_flow_publish".to_string()),
            from_egress: sea_orm::Set(system_flow.target_egress.clone()),
            to_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
            reason: sea_orm::Set("system_flow_publish".to_string()),
            actor: sea_orm::Set("system".to_string()),
            result: sea_orm::Set("success".to_string()),
            occurred_at: sea_orm::Set(now_secs()),
            completed_at: sea_orm::Set(Some(now_secs())),
            detail_json: sea_orm::Set(json!({
                "flow_id": Value::Null,
                "flow_config_id": Value::Null,
                "compiled_revision": next_revision,
                "mode": "lan_scope_redirect",
                "map_entries": entries,
            })),
            ..Default::default()
        }
        .insert(&db)
        .await
        .map_err(|e| tracing::warn!("failed to write system_flow_publish event: {e}"));

        return Ok(json!({
            "scope_id": scope_id,
            "flow_id": Value::Null,
            "flow_config_id": Value::Null,
            "compiled_revision": next_revision,
            "target_egress": wiring.wiring_id,
            "ipv4_cidrs": summary["ipv4_cidrs"],
            "mode": "lan_scope_redirect",
            "map_entries": entries,
        }));
    }

    if mode == PublishMode::LanDefaultRedirect {
        // App TUNs cannot go through the generic WAN slot path. Make the TUN
        // the default LAN egress instead: flow 0 carries every LAN packet,
        // `lan_only_default` keeps it out of the kernel default-route set, so
        // host/management traffic stays on the physical WAN.
        let previous = route.clone();
        // 切换 TUN 出口时，旧 TUN 的 `lan_only_default` 必须一起清掉；
        // 否则下一次默认路由刷新会把两条 TUN 都算成 LAN 默认。
        for other in [MIHOMO_TUN_LINK_ID, SINGBOX_TUN_LINK_ID] {
            if other == link_id {
                continue;
            }
            if let Some(tun) = routes.get(&RouteOwner::Link(other)).cloned()
                && tun.info.lan_only_default
            {
                let mut cleared = tun;
                cleared.info.lan_only_default = false;
                state.route_service.insert_ipv4_link_route(other, cleared).await;
            }
        }
        let mut tun_target = route.clone();
        tun_target.info.lan_only_default = true;
        state.route_service.insert_ipv4_link_route(link_id, tun_target).await;

        let updated = SystemFlowActive {
            system_flow_id: sea_orm::Set(system_flow.system_flow_id.clone()),
            flow_id: sea_orm::Set(Some(0)),
            flow_config_id: sea_orm::Set(None),
            target_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
            match_summary_json: sea_orm::Set(summary.clone()),
            match_hash: sea_orm::Set(hash),
            compiled_revision: sea_orm::Set(next_revision),
            state: sea_orm::Set("active".to_string()),
            last_compiled_at: sea_orm::Set(Some(now_secs())),
            last_error: sea_orm::Set(None),
            updated_at: sea_orm::Set(now_secs()),
            ..Default::default()
        }
        .update(&db)
        .await;

        if let Err(e) = updated {
            state.route_service.insert_ipv4_link_route(link_id, previous).await;
            return Err(format!("system_flow update failed: {e}"));
        }

        // A flow row from a previous non-TUN publish would still match the
        // same LAN CIDRs and shadow flow 0. Remove it only after the
        // system_flow pointer moved.
        if let Some(old) = old_flow
            && let Err(e) = state.managed.flow_rule_service.delete_flow_cascade(old.id).await
        {
            tracing::warn!(error = %e, "failed to delete old flow after switching to TUN default");
        }

        // A manually rolled-back DB leaves no flow row but can leave a stale
        // `flow_match_map` entry pointing at the old flow id. That entry makes
        // LAN packets resolve to a non-zero flow and bypass the flow-0
        // `rt4_lan_default_map`. Clear every match rule for LAN-only mode.
        if let Err(e) = landscape_ebpf::maps::flow::reconcile_flow_match_map(&state.ebpf_paths, &[])
        {
            tracing::warn!(error = %e, "failed to clear flow_match_map for TUN default");
        }

        let _ = EventActive {
            event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
            scope_id: sea_orm::Set(scope_id.to_string()),
            event_type: sea_orm::Set("system_flow_publish".to_string()),
            from_egress: sea_orm::Set(system_flow.target_egress.clone()),
            to_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
            reason: sea_orm::Set("system_flow_publish".to_string()),
            actor: sea_orm::Set("system".to_string()),
            result: sea_orm::Set("success".to_string()),
            occurred_at: sea_orm::Set(now_secs()),
            completed_at: sea_orm::Set(Some(now_secs())),
            detail_json: sea_orm::Set(json!({
                "flow_id": 0,
                "flow_config_id": Value::Null,
                "compiled_revision": next_revision,
                "mode": "lan_default_redirect",
            })),
            ..Default::default()
        }
        .insert(&db)
        .await
        .map_err(|e| tracing::warn!("failed to write system_flow_publish event: {e}"));

        // 发布成功 = flow 0 已有真实出口，撤掉断网开关（幂等，未布防时只查一次 map）。
        state.route_service.set_lan_default_drop(false).await;

        return Ok(json!({
            "scope_id": scope_id,
            "flow_id": 0,
            "flow_config_id": Value::Null,
            "compiled_revision": next_revision,
            "target_egress": wiring.wiring_id,
            "ipv4_cidrs": summary["ipv4_cidrs"],
            "mode": "lan_default_redirect",
        }));
    }

    // Any other target means no app TUN owns the LAN default. Clear stale
    // `lan_only_default` flags so the next default refresh falls back to the
    // physical WAN instead of keeping LAN traffic on a TUN.
    for tun_link in [MIHOMO_TUN_LINK_ID, SINGBOX_TUN_LINK_ID] {
        if let Some(tun) = routes.get(&RouteOwner::Link(tun_link)).cloned()
            && tun.info.lan_only_default
        {
            let mut cleared = tun;
            cleared.info.lan_only_default = false;
            state.route_service.insert_ipv4_link_route(tun_link, cleared).await;
        }
    }

    let rules = flow_match_rules(&cidrs);
    let target = WeightedFlowTarget::new(
        FlowTarget::Interface { link_id, name: wiring.iface_name.clone() },
        1,
    );

    let mut created_flow = None;
    let saved = if let Some(mut flow) = old_flow.clone() {
        flow.enable = true;
        flow.flow_match_rules = rules;
        flow.flow_targets = vec![target];
        flow.name = format!("system-{}", scope.scope_kind);
        flow.remark = format!("SystemFlow for scope {scope_id}");
        state
            .managed
            .flow_rule_service
            .checked_set(flow)
            .await
            .map_err(|e| format!("update flow_configs failed: {e}"))?
    } else {
        let flow = FlowConfig {
            id: uuid::Uuid::new_v4(),
            enable: true,
            flow_id: 0,
            flow_match_rules: rules,
            flow_targets: vec![target],
            name: format!("system-{}", scope.scope_kind),
            remark: format!("SystemFlow for scope {scope_id}"),
            update_at: 0.0,
        };
        let saved = state
            .managed
            .flow_rule_service
            .create_with_allocated_flow_id(flow)
            .await
            .map_err(|e| format!("create flow_configs failed: {e}"))?;
        created_flow = Some(saved.clone());
        saved
    };

    let updated = SystemFlowActive {
        system_flow_id: sea_orm::Set(system_flow.system_flow_id.clone()),
        flow_id: sea_orm::Set(Some(saved.flow_id as i32)),
        flow_config_id: sea_orm::Set(Some(saved.id.to_string())),
        target_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
        match_summary_json: sea_orm::Set(summary.clone()),
        match_hash: sea_orm::Set(hash),
        compiled_revision: sea_orm::Set(next_revision),
        state: sea_orm::Set("active".to_string()),
        last_compiled_at: sea_orm::Set(Some(now_secs())),
        last_error: sea_orm::Set(None),
        updated_at: sea_orm::Set(now_secs()),
        ..Default::default()
    }
    .update(&db)
    .await;

    if let Err(e) = updated {
        // The flow already reached the dataplane. Put the previous config
        // back before returning; if there was no previous config, delete the
        // newly created one so a failed publish cannot leave a live flow.
        if let Some(old) = old_flow {
            if let Err(restore) = state.managed.flow_rule_service.checked_set(old).await {
                tracing::error!(error = %restore, "failed to restore old flow after system_flow write error");
            }
        } else if let Some(created) = created_flow
            && let Err(cleanup) =
                state.managed.flow_rule_service.delete_flow_cascade(created.id).await
        {
            tracing::error!(error = %cleanup, "failed to delete new flow after system_flow write error");
        }
        return Err(format!("system_flow update failed: {e}"));
    }

    // The new flow replaced the old one for this scope. Delete the old row
    // only after the system_flow pointer moved, so a crash leaves an orphan
    // (harmless) rather than a pointer to a deleted flow.
    if let Some(old) = old_flow
        && old.id != saved.id
    {
        let _ = state.managed.flow_rule_service.delete_flow_cascade(old.id).await;
    }

    let _ = EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.to_string()),
        event_type: sea_orm::Set("system_flow_publish".to_string()),
        from_egress: sea_orm::Set(system_flow.target_egress.clone()),
        to_egress: sea_orm::Set(Some(wiring.wiring_id.clone())),
        reason: sea_orm::Set("system_flow_publish".to_string()),
        actor: sea_orm::Set("system".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now_secs()),
        completed_at: sea_orm::Set(Some(now_secs())),
        detail_json: sea_orm::Set(json!({
            "flow_id": saved.flow_id,
            "flow_config_id": saved.id,
            "compiled_revision": next_revision,
        })),
        ..Default::default()
    }
    .insert(&db)
    .await
    .map_err(|e| tracing::warn!("failed to write system_flow_publish event: {e}"));

    // 发布成功 = flow 0 已有真实出口，撤掉断网开关（幂等，未布防时只查一次 map）。
    state.route_service.set_lan_default_drop(false).await;

    Ok(json!({
        "scope_id": scope_id,
        "flow_id": saved.flow_id,
        "flow_config_id": saved.id,
        "compiled_revision": next_revision,
        "target_egress": wiring.wiring_id,
        "ipv4_cidrs": summary["ipv4_cidrs"],
    }))
}

// -------------------------------------------------------- Phase 2 切换 API

const SWITCH_COOLDOWN_SECS: i64 = 30;
const SWITCH_WINDOW_SECS: i64 = 3600;
const SWITCH_LIMIT_PER_WINDOW: i32 = 3;

#[derive(Debug, Deserialize, Default)]
struct SwitchScopeBody {
    /// `standby` (default) or `primary`.
    to: Option<String>,
    expected_version: Option<i32>,
}

async fn ready_egress(
    state: &LandscapeApp,
    egress_id: &str,
    error_code: &str,
    label: &str,
) -> ApiResult<uuid::Uuid> {
    let db = db_state()?;
    let wiring = WiringEntity::find_by_id(egress_id.to_string())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| conflict(error_code, &format!("{label} {egress_id} 不存在")))?;
    if wiring.state != "active" {
        return Err(conflict(
            error_code,
            &format!("{label} {} 当前状态为 {}，不是 active", wiring.app_id, wiring.state),
        ));
    }
    let link_id = uuid::Uuid::parse_str(&wiring.link_id)
        .map_err(|e| conflict(error_code, &format!("{label} 的 link_id 不是 UUID: {e}")))?;
    let present =
        state.route_service.get_ipv4_wan_route(&RouteOwner::Link(link_id)).await.is_some();
    if !present {
        return Err(conflict(
            error_code,
            &format!("{label} 的 {} 尚未注册到数据面", wiring.iface_name),
        ));
    }
    Ok(link_id)
}

fn conflict(code: &str, message: &str) -> ApiError {
    (StatusCode::CONFLICT, Json(json!({ "code": code, "message": message, "detail": {} })))
}

fn db_error(e: sea_orm::DbErr) -> ApiError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "code": "E_DB", "message": e.to_string(), "detail": {} })),
    )
}

async fn update_scope_row(
    db: &DatabaseConnection,
    active: ScopeActive,
    expected_version: Option<i32>,
    scope_id: &str,
) -> ApiResult<()> {
    let mut query = ScopeEntity::update_many()
        .set(active)
        .filter(ScopeColumn::ScopeId.eq(scope_id.to_string()));
    if let Some(version) = expected_version {
        query = query.filter(ScopeColumn::Version.eq(version));
    }
    let result = query.exec(db).await.map_err(db_error)?;
    if result.rows_affected != 1 {
        return Err(conflict("E_VERSION_CONFLICT", "scope 版本已变化，请刷新后重试"));
    }
    Ok(())
}

/// 逐列把 `old` 复制成一个"要整行写回"的 ActiveModel。
///
/// 不能写成 `old.clone().into()`：`Model -> ActiveModel` 的转换不会把列标记为待写入，
/// 之后只有显式赋值过的列才会进 SET 子句，其余列被静默跳过（回滚就成了假成功）。
fn scope_active_snapshot(old: &ScopeModel, scope_id: &str) -> ScopeActive {
    ScopeActive {
        scope_id: sea_orm::Set(scope_id.to_string()),
        scope_kind: sea_orm::Set(old.scope_kind.clone()),
        scope_ref: sea_orm::Set(old.scope_ref.clone()),
        preferred_primary_egress: sea_orm::Set(old.preferred_primary_egress.clone()),
        standby_egress: sea_orm::Set(old.standby_egress.clone()),
        active_egress: sea_orm::Set(old.active_egress.clone()),
        failover_policy: sea_orm::Set(old.failover_policy.clone()),
        ipv6_policy: sea_orm::Set(old.ipv6_policy.clone()),
        state: sea_orm::Set(old.state.clone()),
        maintenance: sea_orm::Set(old.maintenance),
        last_switch_at: sea_orm::Set(old.last_switch_at),
        switch_count_1h: sea_orm::Set(old.switch_count_1h),
        health_epoch: sea_orm::Set(old.health_epoch),
        last_reason: sea_orm::Set(old.last_reason.clone()),
        version: sea_orm::Set(old.version),
        created_at: sea_orm::Set(old.created_at),
        updated_at: sea_orm::Set(old.updated_at),
    }
}

/// Rewrite the scope row back to `old` after a failed `system_flow` publish.
///
/// The row is restored column by column (see `scope_active_snapshot`) and written
/// by primary key, so a failure is either an error or a real rewrite — never a
/// silent no-op. The returned value goes into the event detail as `restored`.
async fn restore_scope_row(db: &DatabaseConnection, scope_id: &str, old: &ScopeModel) -> bool {
    let mut restore = scope_active_snapshot(old, scope_id);
    restore.updated_at = sea_orm::Set(now_secs());
    match restore.update(db).await {
        Ok(_) => true,
        Err(error) => {
            tracing::error!(error = %error, scope_id, "failed to restore scope after publish error");
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn write_switch_event(
    db: &DatabaseConnection,
    scope_id: &str,
    event_type: &str,
    reason: &str,
    from_egress: Option<String>,
    to_egress: Option<String>,
    detail: Value,
    actor: &str,
) {
    let _ = EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.to_string()),
        event_type: sea_orm::Set(event_type.to_string()),
        from_egress: sea_orm::Set(from_egress),
        to_egress: sea_orm::Set(to_egress),
        reason: sea_orm::Set(reason.to_string()),
        actor: sea_orm::Set(actor.to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now_secs()),
        completed_at: sea_orm::Set(Some(now_secs())),
        detail_json: sea_orm::Set(detail),
        ..Default::default()
    }
    .insert(db)
    .await
    .map_err(|e| tracing::warn!("failed to write {event_type} event: {e}"));
}

async fn scope_switch_result(
    db: &DatabaseConnection,
    scope_id: &str,
    published: Value,
    noop: bool,
) -> ApiResult<Json<Value>> {
    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_SCOPE_NOT_FOUND", "scope 不存在"))?;
    let flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
        .one(db)
        .await
        .map_err(db_error)?;
    let cidrs = scope_cidr_list(db, scope_id).await?;
    let mut value = scope_json(&scope, flow.as_ref(), &cidrs);
    value["published"] = published;
    value["noop"] = json!(noop);
    Ok(Json(value))
}

#[allow(clippy::too_many_arguments)]
async fn apply_scope_switch(
    state: &LandscapeApp,
    scope_id: &str,
    target_kind: &str,
    event_type: &str,
    reason: &str,
    actor: &str,
    expected_version: Option<i32>,
    only_manual_hold: bool,
    force: bool,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;

    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_SCOPE_NOT_FOUND", "scope 不存在"))?;

    if scope.state == "flapping" {
        return Err(conflict("E_FLAPPING_LOCKED", "scope 处于 flapping 锁定，请先 reset-flapping"));
    }
    if only_manual_hold && scope.state != "manual_hold" {
        return Err(conflict(
            "E_SCOPE_DECISION_REQUIRED",
            &format!("takeover 只允许在 manual_hold 下执行，当前状态为 {}", scope.state),
        ));
    }
    if let Some(expected) = expected_version
        && expected != scope.version
    {
        return Err(conflict("E_VERSION_CONFLICT", "scope 版本已变化，请刷新后重试"));
    }

    let target = match target_kind {
        "primary" => scope
            .preferred_primary_egress
            .clone()
            .ok_or_else(|| conflict("E_APP_TUN_UNAVAILABLE", "scope 没有 preferred primary"))?,
        "standby" => scope
            .standby_egress
            .clone()
            .ok_or_else(|| conflict("E_STANDBY_NOT_READY", "scope 没有 standby"))?,
        other => {
            return Err(conflict("E_SCOPE_DECISION_REQUIRED", &format!("未知切换目标 {other}")));
        }
    };

    if scope.active_egress.as_deref() == Some(target.as_str()) {
        let flow = SystemFlowEntity::find()
            .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
            .one(&db)
            .await
            .map_err(db_error)?;
        // Same egress is not automatically a no-op: a backfilled `system_flow`
        // can still be `pending` with no compiled flow. An explicit switch to
        // the current owner is also the reconcile path that publishes it.
        let already_published = flow.as_ref().is_some_and(|f| {
            f.state == "active"
                && f.flow_id.is_some()
                && (f.flow_config_id.is_some() || f.flow_id == Some(0))
        });
        if already_published {
            let published = json!({
                "noop": true,
                "flow_id": flow.as_ref().and_then(|f| f.flow_id),
                "flow_config_id": flow.as_ref().and_then(|f| f.flow_config_id.clone()),
                "compiled_revision": flow.as_ref().map(|f| f.compiled_revision),
            });
            return scope_switch_result(&db, scope_id, published, true).await;
        }
        let published = publish_active_scope_locked(state, scope_id)
            .await
            .map_err(|e| conflict(publish_error_code(&e), &e))?;
        return scope_switch_result(&db, scope_id, published, false).await;
    }

    let now = now_secs();
    if !force && let Some(last) = scope.last_switch_at {
        if now.saturating_sub(last) < SWITCH_COOLDOWN_SECS {
            return Err(conflict("E_FAILOVER_COOLDOWN", "切换冷却中，请稍后再试"));
        }
        if now.saturating_sub(last) < SWITCH_WINDOW_SECS
            && scope.switch_count_1h >= SWITCH_LIMIT_PER_WINDOW
        {
            // Refusing the switch is not enough: without persisting `flapping`
            // the next health tick would hammer the same limit every 10s. Lock
            // the scope until an explicit reset or the 1h window drains.
            let mut lock: ScopeActive = scope.clone().into();
            lock.state = sea_orm::Set("flapping".to_string());
            lock.last_reason = sea_orm::Set(Some("flapping_limit".to_string()));
            lock.version = sea_orm::Set(scope.version.saturating_add(1));
            lock.updated_at = sea_orm::Set(now);
            update_scope_row(&db, lock, Some(scope.version), scope_id).await?;
            write_switch_event(
                &db,
                scope_id,
                "failover_locked",
                "flapping_limit",
                scope.active_egress.clone(),
                Some(target.clone()),
                json!({
                    "switch_count_1h": scope.switch_count_1h,
                    "limit": SWITCH_LIMIT_PER_WINDOW,
                    "window_secs": SWITCH_WINDOW_SECS,
                }),
                actor,
            )
            .await;
            return Err(conflict("E_FLAPPING_LOCKED", "1 小时内切换次数已达上限，scope 已锁定"));
        }
    }

    let error_code =
        if target_kind == "primary" { "E_APP_TUN_UNAVAILABLE" } else { "E_STANDBY_NOT_READY" };
    let label = if target_kind == "primary" { "preferred primary" } else { "standby" };
    ready_egress(state, &target, error_code, label).await?;

    let old = scope.clone();
    // A forced both_down recovery is a new health epoch, not a flap. Reset the
    // window so the recovery itself does not consume the 3-switch budget and
    // immediately lock the next real failover into `flapping`.
    let next_count = if force {
        0
    } else if scope.last_switch_at.is_some_and(|ts| now.saturating_sub(ts) < SWITCH_WINDOW_SECS) {
        scope.switch_count_1h.saturating_add(1)
    } else {
        1
    };
    let next_state = if target_kind == "primary" { "normal" } else { "standby_active" };

    let mut active: ScopeActive = scope.into();
    active.active_egress = sea_orm::Set(Some(target.clone()));
    active.state = sea_orm::Set(next_state.to_string());
    active.last_switch_at = sea_orm::Set(if force { None } else { Some(now) });
    active.switch_count_1h = sea_orm::Set(next_count);
    active.version = sea_orm::Set(old.version.saturating_add(1));
    active.last_reason = sea_orm::Set(Some(reason.to_string()));
    active.updated_at = sea_orm::Set(now);

    update_scope_row(&db, active, Some(old.version), scope_id).await?;

    let published = match publish_active_scope_locked(state, scope_id).await {
        Ok(value) => value,
        Err(e) => {
            // The scope row already points at the new egress. Restore it before
            // returning so the observable owner and the compiled SystemFlow do
            // not diverge after a failed publish.
            let restored = restore_scope_row(&db, scope_id, &old).await;
            write_switch_event(
                &db,
                scope_id,
                event_type,
                reason,
                old.active_egress.clone(),
                Some(target.clone()),
                json!({ "error": e, "restored": restored }),
                actor,
            )
            .await;
            return Err(conflict(publish_error_code(&e), &e));
        }
    };

    write_switch_event(
        &db,
        scope_id,
        event_type,
        reason,
        old.active_egress.clone(),
        Some(target.clone()),
        json!({
            "from_state": old.state,
            "to_state": next_state,
            "switch_count_1h": next_count,
            "flow_id": published["flow_id"],
            "compiled_revision": published["compiled_revision"],
        }),
        actor,
    )
    .await;

    // AGENTS §11 硬句 R-98432ae6：出口换了，过滤上游缓存里按旧 scope 解析出来的
    // 地址就得作废。清理是尽力而为——失败只记日志，切换照常算成功。
    crate::platform::adguard::clear_cache("scope-switch").await;

    scope_switch_result(&db, scope_id, published, false).await
}

#[utoipa::path(
    get,
    path = "/scopes/{scope_id}/system-flow/preview",
    tag = "AppWiring",
    operation_id = "preview_system_flow",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not Found"), (status = 409, description = "Rejected"))
)]
async fn preview_system_flow(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let scope = ScopeEntity::find_by_id(scope_id.clone())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_SCOPE_NOT_FOUND", "scope 不存在"))?;
    let target = scope
        .active_egress
        .clone()
        .ok_or_else(|| conflict("E_STANDBY_NOT_READY", "scope 没有 active egress"))?;
    let wiring = WiringEntity::find_by_id(target.clone())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| conflict("E_STANDBY_NOT_READY", "active egress 不存在"))?;
    let link_id = uuid::Uuid::parse_str(&wiring.link_id).map_err(|e| {
        conflict("E_SYSTEM_FLOW_PUBLISH_FAILED", &format!("wiring link_id is not a uuid: {e}"))
    })?;

    let prefixes = scope_publish_prefixes(&state, &db, &scope).await.map_err(|e| {
        let code = if e.contains("no member CIDR") {
            "E_SCOPE_CIDR_INVALID"
        } else {
            "E_SYSTEM_FLOW_PUBLISH_FAILED"
        };
        conflict(code, &e)
    })?;
    let cidrs = v4_members(&prefixes);
    reject_wan_overlap(&state, &cidrs)
        .await
        .map_err(|e| conflict("E_MANAGEMENT_CIDR_OVERLAP", &e))?;

    let routes = state.route_service.get_all_ipv4_wan_routes().await;
    let (target_chain_id, publishable, reason, mode) = match routes.get(&RouteOwner::Link(link_id))
    {
        Some(route) => match publish_mode(
            &scope.scope_kind,
            &wiring.app_id,
            &wiring.iface_name,
            route.link_chain_id,
        ) {
            Ok(PublishMode::LanDefaultRedirect) => {
                (Some(route.link_chain_id), true, Value::Null, "lan_default_redirect")
            }
            Ok(PublishMode::LanScopeRedirect) => {
                (Some(route.link_chain_id), true, Value::Null, "lan_scope_redirect")
            }
            Ok(PublishMode::FlowMatch) => {
                (Some(route.link_chain_id), true, Value::Null, "flow_match")
            }
            Err(e) => (Some(route.link_chain_id), false, Value::String(e), "unsupported"),
        },
        None => (
            None,
            false,
            Value::String(format!(
                "app egress route {} ({}) is not registered in the dataplane",
                wiring.iface_name, wiring.link_id
            )),
            "unregistered",
        ),
    };

    Ok(Json(json!({
        "scope_id": scope_id,
        "target_egress": target,
        "target_iface": wiring.iface_name,
        "target_chain_id": target_chain_id,
        "ipv4_cidrs": cidrs.iter().map(|(ip, p)| format!("{ip}/{p}")).collect::<Vec<_>>(),
        "ipv6_cidrs": prefixes.iter().filter(|p| matches!(p, ScopePrefix::V6(..))).map(|p| p.canonical()).collect::<Vec<_>>(),
        "publishable": publishable,
        "reason": reason,
        "mode": mode,
    })))
}

#[utoipa::path(
    post,
    path = "/scopes/{scope_id}/switch",
    tag = "AppWiring",
    operation_id = "switch_scope",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 409, description = "Rejected"))
)]
async fn switch_scope(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
    body: Option<Json<SwitchScopeBody>>,
) -> ApiResult<Json<Value>> {
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let target_kind = body.to.unwrap_or_else(|| "standby".to_string());
    if target_kind != "standby" && target_kind != "primary" {
        return Err(conflict(
            "E_SCOPE_DECISION_REQUIRED",
            "switch 的 to 只能是 standby 或 primary",
        ));
    }
    let result = apply_scope_switch(
        &state,
        &scope_id,
        &target_kind,
        "manual_switch",
        "manual_switch",
        "user",
        body.expected_version,
        false,
        false,
    )
    .await?;
    // 切过出口之后，该 scope 的成员前缀必须指向新出口；整表重灌一次最省事。
    if let Err(e) = rebuild_lan_scope_map(&state).await {
        tracing::warn!("lan scope map rebuild after switch failed: {e}");
    }
    Ok(result)
}

#[utoipa::path(
    post,
    path = "/scopes/{scope_id}/failback",
    tag = "AppWiring",
    operation_id = "failback_scope",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 409, description = "Rejected"))
)]
async fn failback_scope(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let result = apply_scope_switch(
        &state,
        &scope_id,
        "primary",
        "failback",
        "manual_switch",
        "user",
        None,
        false,
        false,
    )
    .await?;
    if let Err(e) = rebuild_lan_scope_map(&state).await {
        tracing::warn!("lan scope map rebuild after failback failed: {e}");
    }
    Ok(result)
}

#[utoipa::path(
    post,
    path = "/scopes/{scope_id}/takeover",
    tag = "AppWiring",
    operation_id = "takeover_scope",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 409, description = "Rejected"))
)]
async fn takeover_scope(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    apply_scope_switch(
        &state,
        &scope_id,
        "standby",
        "manual_takeover",
        "manual_switch",
        "user",
        None,
        true,
        false,
    )
    .await
}

#[utoipa::path(
    post,
    path = "/scopes/{scope_id}/reset-flapping",
    tag = "AppWiring",
    operation_id = "reset_scope_flapping",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"))
)]
async fn reset_scope_flapping(
    State(_state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_SCOPE_NOT_FOUND", "scope 不存在"))?;
    let next_state =
        if scope.active_egress.is_some() && scope.active_egress == scope.preferred_primary_egress {
            "normal"
        } else if scope.active_egress.is_some() && scope.active_egress == scope.standby_egress {
            "standby_active"
        } else if scope.active_egress.is_none() {
            "manual_hold"
        } else {
            "normal"
        };
    let now = now_secs();
    let mut active: ScopeActive = scope.clone().into();
    active.state = sea_orm::Set(next_state.to_string());
    active.switch_count_1h = sea_orm::Set(0);
    active.last_switch_at = sea_orm::Set(None);
    active.last_reason = sea_orm::Set(Some("reset_flapping".to_string()));
    active.version = sea_orm::Set(scope.version.saturating_add(1));
    active.updated_at = sea_orm::Set(now);
    update_scope_row(&db, active, Some(scope.version), &scope_id).await?;
    write_switch_event(
        &db,
        &scope_id,
        "recovery",
        "flapping",
        scope.active_egress.clone(),
        scope.active_egress.clone(),
        json!({ "action": "reset_flapping", "from_state": scope.state, "to_state": next_state }),
        "user",
    )
    .await;
    scope_switch_result(&db, &scope_id, json!({ "noop": false }), false).await
}

// ---------------------------------------------------------------- 只读 API

fn readonly_error(code: &str, message: &str) -> ApiError {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "code": code,
            "message": message,
            "detail": {},
        })),
    )
}

fn not_found(code: &str, message: &str) -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "code": code,
            "message": message,
            "detail": {},
        })),
    )
}

fn db_state() -> ApiResult<DatabaseConnection> {
    db().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "code": "E_WIRING_STORE_UNAVAILABLE",
                "message": "接线观测库尚未初始化",
                "detail": {},
            })),
        )
    })
}

fn scope_json(
    scope: &landscape_database::scope_ownership::entity::Model,
    flow: Option<&landscape_database::system_flow::entity::Model>,
    cidrs: &[String],
) -> Value {
    // 成员按家族分两列回：面板的成员行是「按源 CIDR 归属」的，v6 前缀放进
    // ipv4 列表会被前端当成同一条地址去显示/校验。
    let mut ipv4_cidrs: Vec<String> = Vec::with_capacity(cidrs.len());
    let mut ipv6_cidrs: Vec<String> = Vec::new();
    for cidr in cidrs {
        if matches!(parse_scope_prefix(cidr), Ok(ScopePrefix::V6(..))) {
            ipv6_cidrs.push(cidr.clone());
        } else {
            ipv4_cidrs.push(cidr.clone());
        }
    }
    json!({
        "scope_id": scope.scope_id,
        "scope_kind": scope.scope_kind,
        "scope_ref": scope.scope_ref,
        // 这一列在 `scope_ownership` 上不存在：`readonly` 是 `system_flow` 表的
        // 冻结常量（`CHECK (readonly = 1)`）。scope 能不能写由种类决定：
        // `default_lan` 由启动回填创建，改成员/删除一律拒写；其余 scope 可写。
        "readonly": scope.scope_kind == "default_lan",
        "ipv4_cidrs": ipv4_cidrs,
        "ipv6_cidrs": ipv6_cidrs,
        "preferred_primary": scope.preferred_primary_egress,
        "standby": scope.standby_egress,
        "active": scope.active_egress,
        "preferred_primary_egress": scope.preferred_primary_egress,
        "standby_egress": scope.standby_egress,
        "active_egress": scope.active_egress,
        "failover_policy": scope.failover_policy,
        "ipv6_policy": scope.ipv6_policy,
        "state": scope.state,
        "maintenance": scope.maintenance == 1,
        "last_switch_at": scope.last_switch_at,
        "switch_count_1h": scope.switch_count_1h,
        "health_epoch": scope.health_epoch,
        "last_reason": scope.last_reason,
        "version": scope.version,
        "created_at": scope.created_at,
        "updated_at": scope.updated_at,
        "system_flow": flow.map(|f| json!({
            "system_flow_id": f.system_flow_id,
            "flow_id": f.flow_id,
            "flow_config_id": f.flow_config_id,
            "target_egress": f.target_egress,
            "fallback_action": f.fallback_action,
            "compiled_revision": f.compiled_revision,
            "state": f.state,
            "last_error": f.last_error,
        })),
    })
}

#[derive(Debug, Deserialize, Default)]
struct WiringListQuery {
    app: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct ScopeListQuery {
    kind: Option<String>,
    state: Option<String>,
    app: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct EventListQuery {
    scope_id: Option<String>,
    /// 缺省走 `EVENT_PAGE_DEFAULT`，超过 `EVENT_PAGE_MAX` 按上限截断。
    limit: Option<u64>,
    offset: Option<u64>,
}

#[utoipa::path(
    get,
    path = "/app-wirings",
    tag = "AppWiring",
    operation_id = "list_app_wirings",
    params(
        ("app" = Option<String>, Query, description = "应用标识"),
        ("state" = Option<String>, Query, description = "接线状态")
    ),
    responses((status = 200, description = "Success"))
)]
async fn list_app_wirings(
    State(_state): State<LandscapeApp>,
    ApiQuery(q): ApiQuery<WiringListQuery>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let mut query = WiringEntity::find();
    if let Some(app) = q.app {
        query = query.filter(WiringColumn::AppId.eq(app));
    }
    if let Some(state) = q.state {
        query = query.filter(WiringColumn::State.eq(state));
    }
    let rows = query.order_by_asc(WiringColumn::AppId).all(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?;
    Ok(Json(json!({ "items": rows, "readonly": true })))
}

/// 出口延迟分位：每个接线的真实探测样本，窗口最多 1 小时。
///
/// 这里不返回「最近一次」冒充分位：成功样本为 0 时 p50/p95/max 全为 null，
/// 由前端显式显示「无探测样本」。失败样本计入 failures，但不进入分位。
#[utoipa::path(
    get,
    path = "/egress-latency",
    tag = "AppWiring",
    operation_id = "list_egress_latency",
    responses((status = 200, description = "Success"))
)]
async fn list_egress_latency(State(_state): State<LandscapeApp>) -> ApiResult<Json<Value>> {
    Ok(Json(latency_snapshot()))
}

#[utoipa::path(
    get,
    path = "/app-wirings/{app_id}",
    tag = "AppWiring",
    operation_id = "get_app_wiring",
    params(("app_id" = String, Path, description = "应用标识")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"))
)]
async fn get_app_wiring(
    State(_state): State<LandscapeApp>,
    Path(app_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let Some(wiring) = WiringEntity::find()
        .filter(WiringColumn::AppId.eq(app_id.clone()))
        .one(&db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
            )
        })?
    else {
        return Err(not_found("E_APP_WIRING_NOT_FOUND", "该应用没有接线"));
    };
    let scopes = ScopeEntity::find().all(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?;
    let participating: Vec<Value> = scopes
        .iter()
        .filter(|s| {
            s.preferred_primary_egress.as_deref() == Some(wiring.wiring_id.as_str())
                || s.standby_egress.as_deref() == Some(wiring.wiring_id.as_str())
                || s.active_egress.as_deref() == Some(wiring.wiring_id.as_str())
        })
        .map(|s| json!({ "scope_id": s.scope_id, "state": s.state, "role": if s.active_egress.as_deref() == Some(wiring.wiring_id.as_str()) { "active" } else if s.standby_egress.as_deref() == Some(wiring.wiring_id.as_str()) { "standby" } else { "preferred_primary" } }))
        .collect();
    Ok(Json(json!({
        "wiring": wiring,
        "participating_scopes": participating,
        "readonly": true,
    })))
}

#[utoipa::path(
    get,
    path = "/scopes",
    tag = "AppWiring",
    operation_id = "list_scopes",
    params(
        ("kind" = Option<String>, Query, description = "scope 类型"),
        ("state" = Option<String>, Query, description = "scope 状态"),
        ("app" = Option<String>, Query, description = "参与应用")
    ),
    responses((status = 200, description = "Success"))
)]
async fn list_scopes(
    State(_state): State<LandscapeApp>,
    ApiQuery(q): ApiQuery<ScopeListQuery>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let mut query = ScopeEntity::find();
    if let Some(kind) = q.kind {
        query = query.filter(ScopeColumn::ScopeKind.eq(kind));
    }
    if let Some(state) = q.state {
        query = query.filter(ScopeColumn::State.eq(state));
    }
    let rows = query.order_by_asc(ScopeColumn::ScopeKind).all(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?;
    let flows = SystemFlowEntity::find().all(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?;
    let app_filter = if let Some(app) = q.app {
        WiringEntity::find()
            .filter(WiringColumn::AppId.eq(app))
            .one(&db)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
                )
            })?
            .map(|w| w.wiring_id)
    } else {
        None
    };
    let members = scope_cidr_rows(&db).await?;
    let items: Vec<Value> = rows
        .iter()
        .filter(|s| {
            app_filter.as_ref().is_none_or(|wiring_id| {
                [&s.preferred_primary_egress, &s.standby_egress, &s.active_egress]
                    .into_iter()
                    .flatten()
                    .any(|w| w == wiring_id)
            })
        })
        .map(|s| {
            let flow = flows.iter().find(|f| f.scope_id == s.scope_id);
            let cidrs: Vec<String> = members
                .iter()
                .filter(|m| m.scope_id == s.scope_id)
                .map(|m| m.cidr.clone())
                .collect();
            scope_json(s, flow, &cidrs)
        })
        .collect();
    // 写接口自 Phase 3.6 起已存在（建 scope / 改成员 / 删 scope），所以这里
    // 不再声称整个集合只读；每个 item 自带 `readonly`，只有 `default_lan`
    // 那行是真正的只读。
    Ok(Json(json!({ "items": items, "readonly": false, "membership": "source_cidr" })))
}

#[utoipa::path(
    get,
    path = "/scopes/{scope_id}",
    tag = "AppWiring",
    operation_id = "get_scope",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"))
)]
async fn get_scope(
    State(_state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let Some(scope) = ScopeEntity::find_by_id(scope_id.clone()).one(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?
    else {
        return Err(not_found("E_SCOPE_NOT_FOUND", "scope 不存在"));
    };
    let flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.clone()))
        .one(&db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
            )
        })?;
    let last_event = EventEntity::find()
        .filter(EventColumn::ScopeId.eq(scope_id))
        .order_by_desc(EventColumn::OccurredAt)
        .one(&db)
        .await
        .ok()
        .flatten();
    let cidrs = scope_cidr_list(&db, &scope.scope_id).await?;
    let mut value = scope_json(&scope, flow.as_ref(), &cidrs);
    value["last_event"] = json!(last_event);
    Ok(Json(value))
}

#[utoipa::path(
    get,
    path = "/system-flows",
    tag = "AppWiring",
    operation_id = "list_system_flows",
    responses((status = 200, description = "Success"))
)]
async fn list_system_flows(State(_state): State<LandscapeApp>) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let rows =
        SystemFlowEntity::find().order_by_asc(SystemFlowColumn::ScopeId).all(&db).await.map_err(
            |e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
                )
            },
        )?;
    Ok(Json(json!({ "items": rows, "readonly": true })))
}

#[utoipa::path(
    get,
    path = "/system-flows/{system_flow_id}",
    tag = "AppWiring",
    operation_id = "get_system_flow",
    params(("system_flow_id" = String, Path, description = "系统 Flow ID")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"))
)]
async fn get_system_flow(
    State(_state): State<LandscapeApp>,
    Path(system_flow_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let Some(flow) = SystemFlowEntity::find_by_id(system_flow_id).one(&db).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
        )
    })?
    else {
        return Err(not_found("E_SYSTEM_FLOW_NOT_FOUND", "系统 Flow 不存在"));
    };
    Ok(Json(json!(flow)))
}

/// 事件清理的时间闸门：插入点散落在十来处，统一在健康循环里按周期触发。
fn event_prune_due() -> bool {
    let now = now_secs();
    let last = LAST_EVENT_PRUNE_AT.load(Ordering::Relaxed);
    if now.saturating_sub(last) < EVENT_PRUNE_SECS {
        return false;
    }
    LAST_EVENT_PRUNE_AT.store(now, Ordering::Relaxed);
    true
}

/// 每个 scope 只保留最新 `retain` 条事件，返回删除条数。
///
/// 按 `event_id` 删而不是按 `occurred_at` 截断：同一秒里可能连着写多条
/// `system_flow_publish`，按时间裁会连边界上的新记录一起删。
async fn prune_failover_events(db: &DatabaseConnection, retain: u64) -> Result<usize, String> {
    let scopes: Vec<(String,)> = EventEntity::find()
        .select_only()
        .column(EventColumn::ScopeId)
        .distinct()
        .into_tuple::<(String,)>()
        .all(db)
        .await
        .map_err(|e| e.to_string())?;
    let mut deleted = 0usize;
    for (scope_id,) in scopes {
        let stale: Vec<(String,)> = EventEntity::find()
            .filter(EventColumn::ScopeId.eq(scope_id.clone()))
            .select_only()
            .column(EventColumn::EventId)
            .order_by_desc(EventColumn::OccurredAt)
            .order_by_desc(EventColumn::EventId)
            .offset(retain)
            // SQLite 不接受裸 OFFSET，必须带 LIMIT；单轮最多清这么多，
            // 异常堆积时下一轮接着清。
            .limit(EVENT_PRUNE_BATCH)
            .into_tuple::<(String,)>()
            .all(db)
            .await
            .map_err(|e| e.to_string())?;
        for chunk in stale.chunks(500) {
            let ids: Vec<String> = chunk.iter().map(|(id,)| id.clone()).collect();
            let res = EventEntity::delete_many()
                .filter(EventColumn::EventId.is_in(ids))
                .exec(db)
                .await
                .map_err(|e| e.to_string())?;
            deleted += res.rows_affected as usize;
        }
    }
    Ok(deleted)
}

#[utoipa::path(
    get,
    path = "/failover-events",
    tag = "AppWiring",
    operation_id = "list_failover_events",
    params(
        ("scope_id" = Option<String>, Query, description = "scope ID"),
        ("limit" = Option<u64>, Query, description = "每页条数，默认 50，上限 200"),
        ("offset" = Option<u64>, Query, description = "跳过条数，默认 0")
    ),
    responses((status = 200, description = "Success"))
)]
async fn list_failover_events(
    State(_state): State<LandscapeApp>,
    ApiQuery(q): ApiQuery<EventListQuery>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let mut query = EventEntity::find();
    if let Some(scope_id) = q.scope_id {
        query = query.filter(EventColumn::ScopeId.eq(scope_id));
    }
    let limit = q.limit.unwrap_or(EVENT_PAGE_DEFAULT).min(EVENT_PAGE_MAX);
    let offset = q.offset.unwrap_or(0);
    let total = query.clone().count(&db).await.map_err(db_error)?;
    // `occurred_at` 同秒并发时会重复，补 `event_id` 倒序保证翻页不跳不重。
    let rows = query
        .order_by_desc(EventColumn::OccurredAt)
        .order_by_desc(EventColumn::EventId)
        .offset(offset)
        .limit(limit)
        .all(&db)
        .await
        .map_err(db_error)?;
    Ok(Json(json!({
        "items": rows,
        "total": total,
        "limit": limit,
        "offset": offset,
        "readonly": true
    })))
}

#[utoipa::path(
    get,
    path = "/migration/legacy-flows",
    tag = "AppWiring",
    operation_id = "list_legacy_flows",
    responses((status = 200, description = "Success"))
)]
async fn list_legacy_flows(State(_state): State<LandscapeApp>) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let flows =
        FlowEntity::find().filter(FlowColumn::Enable.eq(true)).all(&db).await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"code":"E_DB","message":e.to_string(),"detail":{}})),
            )
        })?;
    let tun = MIHOMO_TUN_IFACE;
    let tun_legacy = landscape_common::wan_link::MIHOMO_TUN_IFACE_LEGACY;
    let link = MIHOMO_TUN_LINK_ID.to_string();
    let items: Vec<Value> = flows
        .into_iter()
        .filter(|f| {
            // 旧 flow 可能写旧名也可能写新名，两个都要认，否则升级后诊断会漏。
            value_mentions(&f.packet_handle_iface_name, tun, &link)
                || value_mentions(&f.packet_handle_iface_name, tun_legacy, &link)
        })
        .map(|f| {
            json!({
                "flow_id": f.flow_id,
                "name": f.name,
                "enable": f.enable,
                "target": f.packet_handle_iface_name,
                "reason": "app_egress_not_user_editable",
                "legacy_invalid": true,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items, "readonly": true })))
}

fn value_mentions(value: &Value, tun: &str, link: &str) -> bool {
    match value {
        Value::String(s) => s == tun || s == link,
        Value::Array(items) => items.iter().any(|v| value_mentions(v, tun, link)),
        Value::Object(map) => map.values().any(|v| value_mentions(v, tun, link)),
        _ => false,
    }
}

#[utoipa::path(
    put,
    path = "/app-wirings/{app_id}",
    tag = "AppWiring",
    operation_id = "put_app_wiring",
    params(("app_id" = String, Path, description = "应用标识")),
    responses((status = 409, description = "Readonly"))
)]
async fn put_app_wiring(Path(_app_id): Path<String>) -> ApiResult<Json<Value>> {
    Err(readonly_error("E_SYSTEM_RESOURCE_READONLY", "接线由系统托管，不能直接修改"))
}

#[utoipa::path(
    delete,
    path = "/app-wirings/{app_id}",
    tag = "AppWiring",
    operation_id = "delete_app_wiring",
    params(("app_id" = String, Path, description = "应用标识")),
    responses((status = 409, description = "Use uninstall"))
)]
async fn delete_app_wiring(Path(_app_id): Path<String>) -> ApiResult<Json<Value>> {
    Err(readonly_error("E_USE_APP_UNINSTALL", "接线不能直接删除，请走应用卸载"))
}

#[utoipa::path(
    put,
    path = "/system-flows/{system_flow_id}",
    tag = "AppWiring",
    operation_id = "put_system_flow",
    params(("system_flow_id" = String, Path, description = "系统 Flow ID")),
    responses((status = 409, description = "Readonly"))
)]
async fn put_system_flow(Path(_system_flow_id): Path<String>) -> ApiResult<Json<Value>> {
    Err(readonly_error("E_SYSTEM_RESOURCE_READONLY", "系统 Flow 只读"))
}

#[utoipa::path(
    delete,
    path = "/system-flows/{system_flow_id}",
    tag = "AppWiring",
    operation_id = "delete_system_flow",
    params(("system_flow_id" = String, Path, description = "系统 Flow ID")),
    responses((status = 409, description = "Readonly"))
)]
async fn delete_system_flow(Path(_system_flow_id): Path<String>) -> ApiResult<Json<Value>> {
    Err(readonly_error("E_SYSTEM_RESOURCE_READONLY", "系统 Flow 只读"))
}

#[derive(Debug, Deserialize, Default)]
struct StandbyBody {
    egress_id: String,
    expected_version: Option<i32>,
}

#[utoipa::path(
    post,
    path = "/scopes/{scope_id}/standby",
    tag = "AppWiring",
    operation_id = "attach_scope_standby",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"), (status = 409, description = "Rejected"))
)]
async fn attach_scope_standby(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
    Json(body): Json<StandbyBody>,
) -> ApiResult<Json<Value>> {
    let db = db_state()?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;
    let scope = ScopeEntity::find_by_id(scope_id.clone())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_SCOPE_NOT_FOUND", "scope 不存在"))?;
    if let Some(expected) = body.expected_version
        && expected != scope.version
    {
        return Err(conflict("E_VERSION_CONFLICT", "scope 版本已变化，请刷新后重试"));
    }
    if scope.active_egress.as_deref() == Some(body.egress_id.as_str()) {
        return Err(conflict("E_STANDBY_NOT_READY", "standby 不能与当前 active 是同一个出口"));
    }

    // Reuse the same readiness gate as a switch: a wiring row that is only
    // `reserved` or whose TUN is not in the dataplane must not become standby.
    ready_egress(&state, &body.egress_id, "E_STANDBY_NOT_READY", "standby").await?;
    let wiring = WiringEntity::find_by_id(body.egress_id.clone())
        .one(&db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| not_found("E_APP_WIRING_NOT_FOUND", "standby wiring 不存在"))?;

    let now = now_secs();
    let mut active: ScopeActive = scope.clone().into();
    active.standby_egress = sea_orm::Set(Some(wiring.wiring_id.clone()));
    active.last_reason = sea_orm::Set(Some("standby_attach".to_string()));
    active.version = sea_orm::Set(scope.version.saturating_add(1));
    active.updated_at = sea_orm::Set(now);
    update_scope_row(&db, active, Some(scope.version), &scope_id).await?;
    write_switch_event(
        &db,
        &scope_id,
        "standby_attach",
        "standby_attach",
        scope.standby_egress.clone(),
        Some(wiring.wiring_id.clone()),
        json!({
            "app_id": wiring.app_id,
            "iface_name": wiring.iface_name,
            "from_state": scope.state,
        }),
        "user",
    )
    .await;
    scope_switch_result(&db, &scope_id, json!({ "noop": false }), false).await
}

// ------------------------------------------------------- Phase 3.5 维护接管
//
// 内核升级/回滚/上传会停掉应用，而默认 LAN 可能正指向它的 TUN。Phase 2 的
// `impact::quiesce` 只撤用户自己的 Flow/目的 IP/静态 NAT，不会动 LAN 默认，
// 于是停服窗口里整段 LAN 会被打进死 TUN。这里补的是 scope 级接管：
// 维护窗口内先把 LAN 默认切到健康备位，没有备位则按 `fallback_action`
// 回落直连，并在 `update_scope_actions` 留下可审计的动作行。

const MAINTENANCE_REASON: &str = "kernel_upgrade";
const MAINTENANCE_DIRECT_REASON: &str = "maintenance_direct";
const MAINTENANCE_DROP_REASON: &str = "maintenance_drop";

#[derive(Debug, Clone, PartialEq, Eq)]
enum MaintenanceChoice {
    /// 切到另一个出口。`primary=true` 表示目标就是 preferred primary，
    /// 切过去应收敛成 `normal`，否则记 `standby_active`。
    Switch {
        egress: String,
        primary: bool,
    },
    FallbackDirect,
    /// 没有健康候选且 scope 是 `fallback_action=drop`：武装 LAN 断网开关，
    /// 升级窗口内一个包都不许漏到物理 WAN。
    FallbackDrop,
    Noop,
}

/// 维护窗口内该不该切流、往哪切。纯函数，便于单测。
///
/// 候选出口由调用方按优先级排好（active 是备位时主用在前，反之备位在前），
/// 这里只取第一个真正健康的。备位进程活着但过不了 CONNECT 等同黑洞，
/// 必须当作不可用——否则升级窗口会把 LAN 打进一个连不出去的 TUN。
fn maintenance_choice(
    active: Option<&str>,
    candidates: &[(String, bool, bool)],
    fallback_action: &str,
) -> Result<MaintenanceChoice, String> {
    if active.is_none() {
        // 已经没有 active（例如 both_down），没有可撤的出口。
        return Ok(MaintenanceChoice::Noop);
    }
    if let Some((egress, primary, _)) =
        candidates.iter().find(|(egress, _, ready)| *ready && Some(egress.as_str()) != active)
    {
        return Ok(MaintenanceChoice::Switch { egress: egress.clone(), primary: *primary });
    }
    match fallback_action {
        "direct" => Ok(MaintenanceChoice::FallbackDirect),
        // 断网保护：armed 之后 LAN 流 0 在 `tc_lan_ingress` 里直接 SHOT，
        // 不依赖死 TUN 的 ifindex 是否被复用。
        "drop" => Ok(MaintenanceChoice::FallbackDrop),
        other => Err(format!("未知 fallback_action：{other}")),
    }
}

async fn wiring_app_key(db: &DatabaseConnection, wiring_id: &str) -> Option<String> {
    WiringEntity::find_by_id(wiring_id.to_string()).one(db).await.ok().flatten().map(|w| w.app_id)
}

/// 只按 version 做 CAS 的 scope 更新，避免和健康轮询/手动切换互相覆盖。
async fn update_scope_cas(
    db: &DatabaseConnection,
    scope_id: &str,
    expected_version: i32,
    active: ScopeActive,
) -> Result<(), String> {
    let result = ScopeEntity::update_many()
        .set(active)
        .filter(ScopeColumn::ScopeId.eq(scope_id.to_string()))
        .filter(ScopeColumn::Version.eq(expected_version))
        .exec(db)
        .await
        .map_err(|e| e.to_string())?;
    if result.rows_affected != 1 {
        return Err("scope 版本已变化，维护接管中止".to_string());
    }
    Ok(())
}

async fn set_scope_maintenance(
    db: &DatabaseConnection,
    scope_id: &str,
    on: bool,
) -> Result<(), String> {
    // 每次重新读版本再 CAS：调用方手里的行可能在切流/发布之后已经过期，
    // 拿旧 version 写只会一直 rows_affected=0，维护标记永远清不掉。
    let mut last = String::new();
    for _ in 0..3 {
        let Some(scope) = ScopeEntity::find_by_id(scope_id.to_string())
            .one(db)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Err(format!("scope {scope_id} not found"));
        };
        let mut active: ScopeActive = scope.clone().into();
        active.maintenance = sea_orm::Set(i32::from(on));
        active.version = sea_orm::Set(scope.version.saturating_add(1));
        active.updated_at = sea_orm::Set(now_secs());
        match update_scope_cas(db, scope_id, scope.version, active).await {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[allow(clippy::too_many_arguments)]
async fn upsert_scope_action(
    db: &DatabaseConnection,
    job_id: &str,
    scope_id: &str,
    action_kind: &str,
    before_active: Option<&str>,
    switched_to: Option<&str>,
    fallback_action: Option<&str>,
    restore_active: i32,
    result: &str,
    error: Option<&str>,
) -> Result<(), String> {
    let now = now_secs();
    let before_active = before_active.map(str::to_string);
    let before_app = match before_active.as_deref() {
        Some(id) => wiring_app_key(db, id).await,
        None => None,
    };
    let switched_app = match switched_to {
        Some(id) => wiring_app_key(db, id).await,
        None => None,
    };
    let existing = ScopeActionEntity::find()
        .filter(ScopeActionColumn::JobId.eq(job_id.to_string()))
        .filter(ScopeActionColumn::ScopeId.eq(scope_id.to_string()))
        .one(db)
        .await
        .map_err(|e| e.to_string())?;
    if existing.is_some() {
        ScopeActionActive {
            job_id: sea_orm::Set(job_id.to_string()),
            scope_id: sea_orm::Set(scope_id.to_string()),
            action_kind: sea_orm::Set(action_kind.to_string()),
            before_active: sea_orm::Set(before_active),
            before_active_app: sea_orm::Set(before_app),
            switched_to: sea_orm::Set(switched_to.map(str::to_string)),
            switched_to_app: sea_orm::Set(switched_app),
            fallback_action: sea_orm::Set(fallback_action.map(str::to_string)),
            restore_active: sea_orm::Set(restore_active),
            result: sea_orm::Set(result.to_string()),
            error: sea_orm::Set(error.map(str::to_string)),
            created_at: sea_orm::NotSet,
            updated_at: sea_orm::Set(now),
        }
        .update(db)
        .await
        .map_err(|e| e.to_string())?;
    } else {
        ScopeActionActive {
            job_id: sea_orm::Set(job_id.to_string()),
            scope_id: sea_orm::Set(scope_id.to_string()),
            action_kind: sea_orm::Set(action_kind.to_string()),
            before_active: sea_orm::Set(before_active),
            before_active_app: sea_orm::Set(before_app),
            switched_to: sea_orm::Set(switched_to.map(str::to_string)),
            switched_to_app: sea_orm::Set(switched_app),
            fallback_action: sea_orm::Set(fallback_action.map(str::to_string)),
            restore_active: sea_orm::Set(restore_active),
            result: sea_orm::Set(result.to_string()),
            error: sea_orm::Set(error.map(str::to_string)),
            created_at: sea_orm::Set(now),
            updated_at: sea_orm::Set(now),
        }
        .insert(db)
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 维护窗口内的切换：与手动 switch 同一条发布路径，但**不动**
/// `last_switch_at` / `switch_count_1h`——升级不是 flap，不该消耗
/// 1 小时 3 次的故障转移预算。
async fn maintenance_switch(
    state: &LandscapeApp,
    scope_id: &str,
    target: &str,
    target_state: &str,
    event_type: &str,
    reason: &str,
    job_id: &str,
) -> Result<Value, String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;
    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("scope {scope_id} not found"))?;
    if scope.state == "flapping" {
        return Err("scope 处于 flapping 锁定，维护接管中止".to_string());
    }
    ready_egress(state, target, "E_STANDBY_NOT_READY", "maintenance target").await.map_err(
        |(_, body)| body.0["message"].as_str().unwrap_or("维护接管目标不可用").to_string(),
    )?;

    let old = scope.clone();
    let now = now_secs();
    let mut active: ScopeActive = scope.into();
    active.active_egress = sea_orm::Set(Some(target.to_string()));
    active.state = sea_orm::Set(target_state.to_string());
    active.last_reason = sea_orm::Set(Some(reason.to_string()));
    active.version = sea_orm::Set(old.version.saturating_add(1));
    active.updated_at = sea_orm::Set(now);
    update_scope_cas(&db, scope_id, old.version, active).await?;

    match publish_active_scope_locked(state, scope_id).await {
        Ok(published) => {
            write_switch_event(
                &db,
                scope_id,
                event_type,
                reason,
                old.active_egress.clone(),
                Some(target.to_string()),
                json!({
                    "job_id": job_id,
                    "from_state": old.state,
                    "to_state": target_state,
                    "compiled_revision": published["compiled_revision"],
                }),
                "system",
            )
            .await;
            Ok(published)
        }
        Err(e) => {
            // 发布失败：先把 DB 整行指回旧目标，再尝试把数据面也拉回去。
            let bumped = old.version.saturating_add(1);
            let mut back = scope_active_snapshot(&old, scope_id);
            back.version = sea_orm::Set(bumped.saturating_add(1));
            back.updated_at = sea_orm::Set(now_secs());
            let _ = update_scope_cas(&db, scope_id, bumped, back).await;
            let _ = publish_active_scope_locked(state, scope_id).await;
            Err(format!("维护接管发布失败：{e}"))
        }
    }
}

/// 维护窗口内没有备位：按 `fallback_action=direct` 撤掉 LAN 默认，回落物理 WAN。
/// 与 `both_down` 的区别是状态记 `manual_hold`：这是主动决策，不是双挂。
async fn maintenance_fallback_direct(
    state: &LandscapeApp,
    scope_id: &str,
    job_id: &str,
) -> Result<(), String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;
    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("scope {scope_id} not found"))?;
    let flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("system_flow for scope {scope_id} not found"))?;
    let old_flow_id = flow.flow_config_id.clone();

    // 先清数据面：DB 写失败最多让下一次发布重来，反过来会留一个死 ifindex。
    let routes = state.route_service.get_all_ipv4_wan_routes().await;
    for tun_link in [MIHOMO_TUN_LINK_ID, SINGBOX_TUN_LINK_ID] {
        if let Some(tun) = routes.get(&RouteOwner::Link(tun_link)).cloned()
            && tun.info.lan_only_default
        {
            let mut cleared = tun;
            cleared.info.lan_only_default = false;
            state.route_service.insert_ipv4_link_route(tun_link, cleared).await;
        }
    }
    state.route_service.refresh_default_router().await;

    let now = now_secs();
    let next_revision = flow.compiled_revision.saturating_add(1);
    let txn = db.begin().await.map_err(|e| e.to_string())?;

    ScopeActive {
        scope_id: sea_orm::Set(scope.scope_id.clone()),
        active_egress: sea_orm::Set(None),
        state: sea_orm::Set("manual_hold".to_string()),
        last_reason: sea_orm::Set(Some(MAINTENANCE_DIRECT_REASON.to_string())),
        version: sea_orm::Set(scope.version.saturating_add(1)),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    SystemFlowActive {
        system_flow_id: sea_orm::Set(flow.system_flow_id.clone()),
        flow_id: sea_orm::Set(None),
        flow_config_id: sea_orm::Set(None),
        target_egress: sea_orm::Set(None),
        state: sea_orm::Set("disabled".to_string()),
        compiled_revision: sea_orm::Set(next_revision),
        last_error: sea_orm::Set(Some(MAINTENANCE_DIRECT_REASON.to_string())),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.to_string()),
        event_type: sea_orm::Set("maintenance_fallback".to_string()),
        from_egress: sea_orm::Set(scope.active_egress.clone()),
        to_egress: sea_orm::Set(None),
        reason: sea_orm::Set(MAINTENANCE_REASON.to_string()),
        actor: sea_orm::Set("system".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now),
        completed_at: sea_orm::Set(Some(now)),
        detail_json: sea_orm::Set(json!({
            "job_id": job_id,
            "fallback_action": "direct",
            "compiled_revision": next_revision,
        })),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    txn.commit().await.map_err(|e| e.to_string())?;

    if let Some(id) = old_flow_id
        && let Ok(uuid) = uuid::Uuid::parse_str(&id)
        && let Err(e) = state.managed.flow_rule_service.delete_flow_cascade(uuid).await
    {
        tracing::warn!(error = %e, "failed to delete old flow after maintenance direct");
    }
    if let Err(e) = landscape_ebpf::maps::flow::reconcile_flow_match_map(&state.ebpf_paths, &[]) {
        tracing::warn!(error = %e, "failed to clear flow_match_map after maintenance direct");
    }
    Ok(())
}

/// 维护窗口内没有备位且 scope 是 `fallback_action=drop`：武装 LAN 断网开关。
/// 与 `both_down` 的差别同 direct：状态记 `manual_hold`，这是主动决策。
/// 数据面先武装再写 DB：DB 写失败最多让下一次发布重来，反过来会留一段
/// "库里说已断网、实际还在走物理 WAN" 的漏包窗口。
async fn maintenance_fallback_drop(
    state: &LandscapeApp,
    scope_id: &str,
    job_id: &str,
) -> Result<(), String> {
    let db = db().ok_or_else(|| "wiring store unavailable".to_string())?;
    let _guard = SCOPE_PUBLISH_LOCK.lock().await;
    let scope = ScopeEntity::find_by_id(scope_id.to_string())
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("scope {scope_id} not found"))?;
    let flow = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.to_string()))
        .one(&db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("system_flow for scope {scope_id} not found"))?;
    let old_flow_id = flow.flow_config_id.clone();

    state.route_service.set_lan_default_drop(true).await;

    let now = now_secs();
    let next_revision = flow.compiled_revision.saturating_add(1);
    let txn = db.begin().await.map_err(|e| e.to_string())?;

    ScopeActive {
        scope_id: sea_orm::Set(scope.scope_id.clone()),
        active_egress: sea_orm::Set(None),
        state: sea_orm::Set("manual_hold".to_string()),
        last_reason: sea_orm::Set(Some(MAINTENANCE_DROP_REASON.to_string())),
        version: sea_orm::Set(scope.version.saturating_add(1)),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    SystemFlowActive {
        system_flow_id: sea_orm::Set(flow.system_flow_id.clone()),
        flow_id: sea_orm::Set(None),
        flow_config_id: sea_orm::Set(None),
        target_egress: sea_orm::Set(None),
        state: sea_orm::Set("disabled".to_string()),
        compiled_revision: sea_orm::Set(next_revision),
        last_error: sea_orm::Set(Some(MAINTENANCE_DROP_REASON.to_string())),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .update(&txn)
    .await
    .map_err(|e| e.to_string())?;

    EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.to_string()),
        event_type: sea_orm::Set("maintenance_fallback".to_string()),
        from_egress: sea_orm::Set(scope.active_egress.clone()),
        to_egress: sea_orm::Set(None),
        reason: sea_orm::Set(MAINTENANCE_REASON.to_string()),
        actor: sea_orm::Set("system".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now),
        completed_at: sea_orm::Set(Some(now)),
        detail_json: sea_orm::Set(json!({
            "job_id": job_id,
            "fallback_action": "drop",
            "compiled_revision": next_revision,
        })),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| e.to_string())?;

    txn.commit().await.map_err(|e| e.to_string())?;

    if let Some(id) = old_flow_id
        && let Ok(uuid) = uuid::Uuid::parse_str(&id)
        && let Err(e) = state.managed.flow_rule_service.delete_flow_cascade(uuid).await
    {
        tracing::warn!(error = %e, "failed to delete old flow after maintenance drop");
    }
    if let Err(e) = landscape_ebpf::maps::flow::reconcile_flow_match_map(&state.ebpf_paths, &[]) {
        tracing::warn!(error = %e, "failed to clear flow_match_map after maintenance drop");
    }
    Ok(())
}

/// 升级/回滚/上传进入 `quiescing` 前调用：给参与 scope 置 maintenance 并接管流量。
pub(crate) async fn maintenance_take_over(
    state: &LandscapeApp,
    id: AppId,
    job_id: &str,
) -> Result<Value, String> {
    let Some(db) = db() else {
        return Ok(json!({ "scopes": [], "note": "wiring store unavailable" }));
    };
    let wirings = WiringEntity::find()
        .filter(WiringColumn::AppId.eq(id.key().to_string()))
        .all(&db)
        .await
        .map_err(|e| e.to_string())?;
    let mut taken = Vec::new();
    for wiring in wirings {
        let scopes = ScopeEntity::find()
            .filter(ScopeColumn::ScopeKind.eq("default_lan"))
            .filter(ScopeColumn::ActiveEgress.eq(wiring.wiring_id.clone()))
            .all(&db)
            .await
            .map_err(|e| e.to_string())?;
        for scope in scopes {
            let flow = SystemFlowEntity::find()
                .filter(SystemFlowColumn::ScopeId.eq(scope.scope_id.clone()))
                .one(&db)
                .await
                .map_err(|e| e.to_string())?;
            let fallback = flow
                .as_ref()
                .map(|f| f.fallback_action.clone())
                .unwrap_or_else(|| "direct".to_string());
            // 候选出口按优先级排序：active 是主用时先看备位，active 是备位时
            // 先看主用（否则升级备位就只能掉直连，明明主用是健康的）。
            let active = scope.active_egress.clone();
            let mut candidates: Vec<(String, bool, bool)> = Vec::new();
            for (candidate, primary) in [
                (scope.preferred_primary_egress.clone(), true),
                (scope.standby_egress.clone(), false),
            ] {
                let Some(candidate) = candidate else { continue };
                if Some(candidate.as_str()) == active.as_deref() {
                    continue;
                }
                let ready = egress_hard_healthy(state, &candidate).await
                    && egress_proxy_ready(&candidate).await;
                candidates.push((candidate, primary, ready));
            }
            let choice = maintenance_choice(active.as_deref(), &candidates, &fallback)?;

            match choice {
                MaintenanceChoice::Noop => {
                    upsert_scope_action(
                        &db,
                        job_id,
                        &scope.scope_id,
                        "noop",
                        scope.active_egress.as_deref(),
                        None,
                        None,
                        0,
                        "success",
                        None,
                    )
                    .await?;
                    taken.push(json!({ "scope_id": scope.scope_id, "action": "noop" }));
                }
                MaintenanceChoice::Switch { egress, primary } => {
                    let target = egress;
                    let target_state = if primary { "normal" } else { "standby_active" };
                    // 切到 preferred primary 与切到备位是两条不同的审计动作：
                    // `switch_to_primary` 由 m20261208_010000 的迁移加进 CHECK。
                    let action_kind =
                        if primary { "switch_to_primary" } else { "switch_to_standby" };
                    // 先置 maintenance：健康轮询不得在升级窗口里自己再切一次。
                    set_scope_maintenance(&db, &scope.scope_id, true).await?;
                    upsert_scope_action(
                        &db,
                        job_id,
                        &scope.scope_id,
                        action_kind,
                        scope.active_egress.as_deref(),
                        Some(&target),
                        None,
                        0,
                        "pending",
                        None,
                    )
                    .await?;
                    match maintenance_switch(
                        state,
                        &scope.scope_id,
                        &target,
                        target_state,
                        "maintenance_switch",
                        MAINTENANCE_REASON,
                        job_id,
                    )
                    .await
                    {
                        Ok(_) => {
                            upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                action_kind,
                                scope.active_egress.as_deref(),
                                Some(&target),
                                None,
                                0,
                                "success",
                                None,
                            )
                            .await?;
                            taken.push(json!({
                                "scope_id": scope.scope_id,
                                "action": action_kind,
                                "to": target,
                            }));
                        }
                        Err(e) => {
                            let _ = set_scope_maintenance(&db, &scope.scope_id, false).await;
                            let _ = upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                action_kind,
                                scope.active_egress.as_deref(),
                                Some(&target),
                                None,
                                0,
                                "failed",
                                Some(&e),
                            )
                            .await;
                            return Err(e);
                        }
                    }
                }
                MaintenanceChoice::FallbackDirect => {
                    set_scope_maintenance(&db, &scope.scope_id, true).await?;
                    upsert_scope_action(
                        &db,
                        job_id,
                        &scope.scope_id,
                        "fallback_direct",
                        scope.active_egress.as_deref(),
                        None,
                        Some("direct"),
                        1,
                        "pending",
                        None,
                    )
                    .await?;
                    match maintenance_fallback_direct(state, &scope.scope_id, job_id).await {
                        Ok(_) => {
                            upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                "fallback_direct",
                                scope.active_egress.as_deref(),
                                None,
                                Some("direct"),
                                1,
                                "success",
                                None,
                            )
                            .await?;
                            taken.push(json!({
                                "scope_id": scope.scope_id,
                                "action": "fallback_direct",
                            }));
                        }
                        Err(e) => {
                            let _ = set_scope_maintenance(&db, &scope.scope_id, false).await;
                            let _ = upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                "fallback_direct",
                                scope.active_egress.as_deref(),
                                None,
                                Some("direct"),
                                1,
                                "failed",
                                Some(&e),
                            )
                            .await;
                            return Err(e);
                        }
                    }
                }
                MaintenanceChoice::FallbackDrop => {
                    set_scope_maintenance(&db, &scope.scope_id, true).await?;
                    upsert_scope_action(
                        &db,
                        job_id,
                        &scope.scope_id,
                        "fallback_drop",
                        scope.active_egress.as_deref(),
                        None,
                        Some("drop"),
                        1,
                        "pending",
                        None,
                    )
                    .await?;
                    match maintenance_fallback_drop(state, &scope.scope_id, job_id).await {
                        Ok(_) => {
                            upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                "fallback_drop",
                                scope.active_egress.as_deref(),
                                None,
                                Some("drop"),
                                1,
                                "success",
                                None,
                            )
                            .await?;
                            taken.push(json!({
                                "scope_id": scope.scope_id,
                                "action": "fallback_drop",
                            }));
                        }
                        Err(e) => {
                            // 武装失败：立刻收枪，不能让 scope 停在"库里断网、
                            // 数据面还在走"的半截状态。
                            state.route_service.set_lan_default_drop(false).await;
                            let _ = set_scope_maintenance(&db, &scope.scope_id, false).await;
                            let _ = upsert_scope_action(
                                &db,
                                job_id,
                                &scope.scope_id,
                                "fallback_drop",
                                scope.active_egress.as_deref(),
                                None,
                                Some("drop"),
                                1,
                                "failed",
                                Some(&e),
                            )
                            .await;
                            return Err(e);
                        }
                    }
                }
            }
        }
    }
    Ok(json!({ "scopes": taken }))
}

/// 动作类型对应的 `fallback_action` 列值：只有两条 fallback 路径需要落值。
fn fallback_action_of(action_kind: &str) -> Option<&'static str> {
    match action_kind {
        "fallback_direct" => Some("direct"),
        "fallback_drop" => Some("drop"),
        _ => None,
    }
}

fn restore_state_for(db_state: &str, before: &str, primary: Option<&str>) -> &'static str {
    if db_state == "standby_active" || primary == Some(before) {
        "normal"
    } else {
        "standby_active"
    }
}

/// 作业收口时对一条 scope 动作的处理方向。
#[derive(Debug, PartialEq, Eq)]
enum ReleasePlan<'a> {
    /// 窗口内切了备、升级的是原 active：把流量还给原 active。
    AutoFailback(&'a str),
    /// 窗口内走了 fallback 且 `restore_active=1`：按原 active 回切。
    Restore(&'a str),
    /// 作业失败/中止：把流量还给原 active，动作记 `reverted`。
    Revert(&'a str),
    /// 保持接管后的方向，等用户手动处理。
    Keep,
}

/// 纯判定，便于单测：释放维护窗口时该往哪切。
///
/// `switch_to_standby` 成功必须回切被升级的原 active——否则“升级主出口”的
/// 结果是把全家永久留在备位上。`switch_to_primary` 成功不回切：那是用户在
/// 窗口里主动提的主，回切等于撤销他的决定。
fn plan_maintenance_release<'a>(
    action_kind: &str,
    success: bool,
    before_active: Option<&'a str>,
    current_active: Option<&str>,
    restore_active: i32,
) -> ReleasePlan<'a> {
    if !success {
        return match before_active {
            Some(before) => ReleasePlan::Revert(before),
            None => ReleasePlan::Keep,
        };
    }
    match action_kind {
        "switch_to_standby" => match before_active {
            Some(before) if current_active != Some(before) => ReleasePlan::AutoFailback(before),
            _ => ReleasePlan::Keep,
        },
        "switch_to_primary" => ReleasePlan::Keep,
        "fallback_direct" | "fallback_drop" if restore_active == 1 => match before_active {
            Some(before) if current_active != Some(before) => ReleasePlan::Restore(before),
            _ => ReleasePlan::Keep,
        },
        _ => ReleasePlan::Keep,
    }
}

/// 只改 `last_reason`（顺带 `version`），不切流。
///
/// 用在“窗口已结束、方向保持不变”的分支：这类分支不经过 `maintenance_switch`，
/// 若不动 `last_reason`，界面会一直读到 `kernel_upgrade`，看起来像维护还没收尾。
/// 与 `set_scope_maintenance` 一样每次重读版本再 CAS：清维护标记本身就会 +1，
/// 用调用方手里的旧版本写必然 rows_affected=0。
async fn set_scope_reason(db: &DatabaseConnection, scope_id: &str, reason: &str) {
    let mut last = String::new();
    for _ in 0..3 {
        let Some(scope) =
            ScopeEntity::find_by_id(scope_id.to_string()).one(db).await.ok().flatten()
        else {
            tracing::warn!(scope_id = %scope_id, reason = reason, "failed to record scope reason: scope not found");
            return;
        };
        let mut active: ScopeActive = scope.clone().into();
        active.last_reason = sea_orm::Set(Some(reason.to_string()));
        active.version = sea_orm::Set(scope.version.saturating_add(1));
        active.updated_at = sea_orm::Set(now_secs());
        match update_scope_cas(db, scope_id, scope.version, active).await {
            Ok(()) => return,
            Err(e) => last = e,
        }
    }
    tracing::warn!(scope_id = %scope_id, reason = reason, error = %last, "failed to record scope reason");
}

/// 作业收口时释放维护接管：成功按维护恢复规则（切备的自动回切原 active、切主保持、
/// fallback 的按 `restore_active` 回切），失败则把流量还给原 active 并记 `reverted`。
pub(crate) async fn maintenance_release(
    state: &LandscapeApp,
    job_id: &str,
    success: bool,
) -> Value {
    let Some(db) = db() else { return json!({ "scopes": [] }) };
    let rows = match ScopeActionEntity::find()
        .filter(ScopeActionColumn::JobId.eq(job_id.to_string()))
        .all(&db)
        .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!(error = %e, "failed to read update_scope_actions");
            return json!({ "scopes": [], "error": e.to_string() });
        }
    };
    let mut report = Vec::new();
    for row in rows {
        let ScopeActionModel {
            scope_id,
            action_kind,
            result,
            restore_active,
            before_active,
            ..
        } = row;
        if action_kind == "noop" {
            report.push(json!({ "scope_id": scope_id, "action": "noop" }));
            continue;
        }
        let Some(scope) = ScopeEntity::find_by_id(scope_id.clone()).one(&db).await.ok().flatten()
        else {
            let _ = upsert_scope_action(
                &db,
                job_id,
                &scope_id,
                &action_kind,
                None,
                None,
                None,
                restore_active,
                "failed",
                Some("scope 已不存在"),
            )
            .await;
            report.push(
                json!({ "scope_id": scope_id, "action": action_kind, "result": "scope_missing" }),
            );
            continue;
        };
        // 释放规则分三档，判定抽进 plan_maintenance_release：
        // - `switch_to_standby` 成功：把流量还给被升级的原 active。早先停在备位
        //   等于“升级主出口后全家永久跑备位”，用户不点 failback 就一直是备；
        // - `switch_to_primary` 成功：那是窗口里主动提的主，保持；
        // - `fallback_*` 成功且 restore_active=1：按 before_active 回切。
        let plan = plan_maintenance_release(
            &action_kind,
            success,
            before_active.as_deref(),
            scope.active_egress.as_deref(),
            restore_active,
        );
        let auto_failback = matches!(plan, ReleasePlan::AutoFailback(_));
        let (target_egress, event) = match plan {
            ReleasePlan::Keep => {
                // 没有可回切的出口：drop scope 必须收枪，否则 LAN 会永久断网；
                // 已回切成功的 drop scope 同样要收枪，流量才能跟着新 Flow 出去。
                if action_kind == "fallback_drop" {
                    state.route_service.set_lan_default_drop(false).await;
                }
                if let Err(e) = set_scope_maintenance(&db, &scope.scope_id, false).await {
                    tracing::warn!(error = %e, scope_id = %scope_id, "failed to clear maintenance");
                }
                set_scope_reason(&db, &scope_id, "maintenance_end").await;
                write_switch_event(
                    &db,
                    &scope_id,
                    "maintenance_end",
                    "maintenance_end",
                    scope.active_egress.clone(),
                    scope.active_egress.clone(),
                    json!({
                        "job_id": job_id,
                        "kept": scope.active_egress,
                        "auto_failback": false,
                    }),
                    "system",
                )
                .await;
                report.push(json!({
                    "scope_id": scope_id,
                    "action": action_kind,
                    "result": "kept",
                }));
                continue;
            }
            ReleasePlan::AutoFailback(before) => (before.to_string(), "maintenance_end"),
            ReleasePlan::Restore(before) => (before.to_string(), "maintenance_end"),
            ReleasePlan::Revert(before) => (before.to_string(), "maintenance_revert"),
        };

        let next_state = restore_state_for(
            scope.state.as_str(),
            &target_egress,
            scope.preferred_primary_egress.as_deref(),
        );
        match maintenance_switch(state, &scope_id, &target_egress, next_state, event, event, job_id)
            .await
        {
            Ok(_) => {
                // 回切成功后才收枪：先发布新 Flow，再撤断网开关，避免中间
                // 出现"开关已撤、Flow 还指着死 TUN"的漏包/掉包窗口。
                if action_kind == "fallback_drop" {
                    state.route_service.set_lan_default_drop(false).await;
                }
                if let Err(e) = set_scope_maintenance(&db, &scope.scope_id, false).await {
                    tracing::warn!(error = %e, scope_id = %scope_id, "failed to clear maintenance");
                }
                let next_result = if event == "maintenance_revert" && result == "success" {
                    "reverted".to_string()
                } else {
                    result.clone()
                };
                let _ = upsert_scope_action(
                    &db,
                    job_id,
                    &scope_id,
                    &action_kind,
                    before_active.as_deref(),
                    if matches!(action_kind.as_str(), "switch_to_standby" | "switch_to_primary") {
                        Some(&target_egress)
                    } else {
                        None
                    },
                    fallback_action_of(&action_kind),
                    restore_active,
                    next_result.as_str(),
                    None,
                )
                .await;
                report.push(json!({
                    "scope_id": scope_id,
                    "action": action_kind,
                    "result": next_result,
                    "to": target_egress,
                }));
            }
            Err(e) => {
                // 自动回切失败：动作本身（切备）是成功的，不能把它记成 failed；
                // 保持备位、清维护标记，把原因写进事件与报告，等人处理。
                if auto_failback {
                    if let Err(err) = set_scope_maintenance(&db, &scope.scope_id, false).await {
                        tracing::warn!(error = %err, scope_id = %scope_id, "failed to clear maintenance");
                    }
                    // 方向仍是备位，但窗口已经结束：`last_reason` 必须说清“回切失败”，
                    // 否则界面读到 `kernel_upgrade` 会以为维护还在进行。
                    set_scope_reason(&db, &scope_id, "maintenance_auto_failback_failed").await;
                    write_switch_event(
                        &db,
                        &scope_id,
                        "maintenance_end",
                        "maintenance_auto_failback_failed",
                        scope.active_egress.clone(),
                        scope.active_egress.clone(),
                        json!({
                            "job_id": job_id,
                            "kept": scope.active_egress,
                            "auto_failback": false,
                            "target": target_egress,
                            "error": e,
                        }),
                        "system",
                    )
                    .await;
                    report.push(json!({
                        "scope_id": scope_id,
                        "action": action_kind,
                        "result": "kept",
                        "auto_failback": false,
                        "error": e,
                    }));
                    continue;
                }
                // 回切失败：drop scope 保持断网（宁可断，也不在代理不可用时漏包），
                // 等下一次发布或用户手动处理。
                if let Err(err) = set_scope_maintenance(&db, &scope.scope_id, false).await {
                    tracing::warn!(error = %err, scope_id = %scope_id, "failed to clear maintenance");
                }
                let _ = upsert_scope_action(
                    &db,
                    job_id,
                    &scope_id,
                    &action_kind,
                    before_active.as_deref(),
                    None,
                    fallback_action_of(&action_kind),
                    restore_active,
                    "failed",
                    Some(&e),
                )
                .await;
                report.push(json!({
                    "scope_id": scope_id,
                    "action": action_kind,
                    "result": "failed",
                    "error": e,
                }));
            }
        }
    }
    json!({ "scopes": report })
}

// ---------------------------------------------------------------------------
// 多 scope 成员（`scope_cidr`）
//
// 成员语义固定为「按客户端源地址 CIDR 切片」：数据面 `rt4_lan_scope_map` 用
// 源地址做 LPM 查询，命中的包直接进该 scope 的当前出口；未命中的仍走默认
// scope 的 LAN 默认出口。这里只做三件事：落成员、挡住重叠、把成员重灌进 map。
// ---------------------------------------------------------------------------

const E_SCOPE_OVERLAP: &str = "E_SCOPE_OVERLAP";
const E_SCOPE_CIDR_INVALID: &str = "E_SCOPE_CIDR_INVALID";
const E_SCOPE_CIDR_OUTSIDE_LAN: &str = "E_SCOPE_CIDR_OUTSIDE_LAN";
const E_SCOPE_EGRESS_UNSUPPORTED: &str = "E_SCOPE_EGRESS_UNSUPPORTED";
const E_SCOPE_READONLY: &str = "E_SCOPE_READONLY";
const E_SCOPE_NOT_FOUND: &str = "E_SCOPE_NOT_FOUND";
const E_SCOPE_HAS_ACTIVE_FLOW: &str = "E_SCOPE_HAS_ACTIVE_FLOW";

#[derive(Debug, Deserialize)]
struct CreateScopeBody {
    scope_kind: String,
    #[serde(default)]
    scope_ref: Option<String>,
    cidrs: Vec<String>,
    #[serde(default)]
    active_egress: Option<String>,
    #[serde(default)]
    standby_egress: Option<String>,
    #[serde(default)]
    failover_policy: Option<String>,
    #[serde(default)]
    ipv6_policy: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ScopeCidrsBody {
    cidrs: Vec<String>,
}

fn api_error(
    code: &str,
    status: StatusCode,
    message: impl Into<String>,
    detail: Value,
) -> ApiError {
    (status, Json(json!({"code": code, "message": message.into(), "detail": detail})))
}

fn ipv4_net_mask(prefixlen: u8) -> u32 {
    if prefixlen == 0 { 0 } else { u32::MAX << (32 - prefixlen) }
}

fn ipv6_net_mask(prefixlen: u8) -> u128 {
    if prefixlen == 0 { 0 } else { u128::MAX << (128 - prefixlen) }
}

/// 一个 scope 成员前缀。v4 与 v6 走同一套语法/主机位/重叠/LAN 归属规则，但
/// 存储列（`family`）、LPM 表、「落在哪个 LAN 前缀内」的判据都按家族分开：
/// v6 前缀写不进 v4 trie，拿 v4 LAN 网段校验 v6 也永远不成立。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopePrefix {
    V4(Ipv4Addr, u8),
    V6(Ipv6Addr, u8),
}

impl ScopePrefix {
    fn family(self) -> &'static str {
        match self {
            Self::V4(..) => "v4",
            Self::V6(..) => "v6",
        }
    }

    fn prefixlen(self) -> u8 {
        match self {
            Self::V4(_, len) | Self::V6(_, len) => len,
        }
    }

    fn canonical(self) -> String {
        match self {
            Self::V4(addr, len) => format!("{addr}/{len}"),
            Self::V6(addr, len) => format!("{addr}/{len}"),
        }
    }

    /// 同家族才谈得上重叠：v4 与 v6 前缀在数据面是两张互不覆盖的表。
    fn overlaps(self, other: Self) -> bool {
        match (self, other) {
            (Self::V4(a, la), Self::V4(b, lb)) => cidrs_overlap((a, la), (b, lb)),
            (Self::V6(a, la), Self::V6(b, lb)) => cidrs_overlap_v6((a, la), (b, lb)),
            _ => false,
        }
    }
}

/// 只接受 `a.b.c.d/len`（len 1..=32）或 `x:x::x/len`（len 1..=128），且主机位
/// 为零的规范化网络地址。`/0` 两种家族都拒绝：它等于「整个地址空间」，一旦
/// 落进 scope 表就等于把默认 scope 整个吞掉，属于配置事故而不是意图。
fn parse_scope_prefix(text: &str) -> Result<ScopePrefix, String> {
    let text = text.trim();
    let (addr, len) = text
        .split_once('/')
        .ok_or_else(|| format!("CIDR `{text}` must be <address>/<prefixlen>"))?;
    let prefixlen: u8 =
        len.parse().map_err(|_| format!("CIDR `{text}` has an invalid prefix length"))?;

    if let Ok(addr) = addr.parse::<Ipv4Addr>() {
        if !(1..=32).contains(&prefixlen) {
            return Err(format!("CIDR `{text}`: prefix length must be within 1..=32"));
        }
        let mask = ipv4_net_mask(prefixlen);
        if addr.to_bits() & !mask != 0 {
            let network = Ipv4Addr::from(addr.to_bits() & mask);
            return Err(format!(
                "CIDR `{text}`: host bits must be zero (did you mean `{network}/{prefixlen}`?)"
            ));
        }
        return Ok(ScopePrefix::V4(addr, prefixlen));
    }

    let addr: Ipv6Addr =
        addr.parse().map_err(|_| format!("CIDR `{text}` has an invalid IPv4/IPv6 address"))?;
    if !(1..=128).contains(&prefixlen) {
        return Err(format!("CIDR `{text}`: prefix length must be within 1..=128"));
    }
    let mask = ipv6_net_mask(prefixlen);
    if u128::from(addr) & !mask != 0 {
        let network = Ipv6Addr::from(u128::from(addr) & mask);
        return Err(format!(
            "CIDR `{text}`: host bits must be zero (did you mean `{network}/{prefixlen}`?)"
        ));
    }
    Ok(ScopePrefix::V6(addr, prefixlen))
}

fn canonical_scope_prefix(text: &str) -> Result<(String, ScopePrefix), String> {
    let prefix = parse_scope_prefix(text)?;
    Ok((prefix.canonical(), prefix))
}

fn ipv4_in_cidr(network: Ipv4Addr, prefixlen: u8, ip: Ipv4Addr) -> bool {
    let mask = ipv4_net_mask(prefixlen);
    ip.to_bits() & mask == network.to_bits() & mask
}

fn ipv6_in_cidr(network: Ipv6Addr, prefixlen: u8, ip: Ipv6Addr) -> bool {
    let mask = ipv6_net_mask(prefixlen);
    u128::from(ip) & mask == u128::from(network) & mask
}

fn cidrs_overlap(a: (Ipv4Addr, u8), b: (Ipv4Addr, u8)) -> bool {
    // 前缀更短的那个如果包含另一个的起点，两者就相交。
    let (shorter, longer) = if a.1 <= b.1 { (a, b) } else { (b, a) };
    ipv4_in_cidr(shorter.0, shorter.1, longer.0)
}

fn cidrs_overlap_v6(a: (Ipv6Addr, u8), b: (Ipv6Addr, u8)) -> bool {
    let (shorter, longer) = if a.1 <= b.1 { (a, b) } else { (b, a) };
    ipv6_in_cidr(shorter.0, shorter.1, longer.0)
}

/// 候选前缀只要和「别的 scope 已占用的同家族前缀」相交就拒绝。默认 scope 不占
/// 具体前缀（它就是 LAN 的剩余部分），所以不需要参与比较。
fn find_scope_overlap(candidate: ScopePrefix, taken: &[(String, ScopePrefix)]) -> Option<String> {
    taken.iter().find(|(_, other)| candidate.overlaps(*other)).map(|(cidr, _)| cidr.clone())
}

async fn scope_cidr_rows(db: &DatabaseConnection) -> Result<Vec<ScopeCidrModel>, ApiError> {
    ScopeCidrEntity::find().all(db).await.map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })
}

async fn scope_cidr_list(db: &DatabaseConnection, scope_id: &str) -> Result<Vec<String>, ApiError> {
    let rows = ScopeCidrEntity::find()
        .filter(ScopeCidrColumn::ScopeId.eq(scope_id.to_string()))
        .all(db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    Ok(rows.into_iter().map(|r| r.cidr).collect())
}

/// 校验一批成员前缀：语法、必须落在某个 LAN 前缀内（v4 对 v4 LAN、v6 对 v6
/// LAN）、同家族内彼此不重叠、不与 `exclude_scope` 之外的其它 scope 重叠。
/// 返回规范化后的前缀，顺序与请求一致。
async fn validate_scope_prefixes(
    state: &LandscapeApp,
    db: &DatabaseConnection,
    requested: &[String],
    exclude_scope: Option<&str>,
) -> Result<Vec<(String, ScopePrefix)>, ApiError> {
    if requested.is_empty() {
        return Err(api_error(
            E_SCOPE_CIDR_INVALID,
            StatusCode::UNPROCESSABLE_ENTITY,
            "a non-default scope needs at least one CIDR",
            Value::Null,
        ));
    }
    let mut parsed: Vec<(String, ScopePrefix)> = Vec::new();
    for raw in requested {
        let canonical = canonical_scope_prefix(raw).map_err(|e| {
            api_error(E_SCOPE_CIDR_INVALID, StatusCode::UNPROCESSABLE_ENTITY, e, Value::Null)
        })?;
        if parsed.iter().any(|(_, existing)| canonical.1.overlaps(*existing)) {
            return Err(api_error(
                E_SCOPE_OVERLAP,
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("`{}` overlaps another CIDR in the same request", canonical.0),
                json!({"offending": canonical.0}),
            ));
        }
        parsed.push(canonical);
    }

    // 必须整段落在某个 LAN 前缀里：否则 scope 匹配的是路由器根本不接管的
    // 地址，写进 LPM 表既不会命中，也掩盖了「配错了」这件事。v6 成员对 v6
    // LAN 前缀集合（`get_ipv6_lan_cidrs` 含静态 WAN v6 的自有 host /128，
    // 因为路径 A 下这是路由器唯一登记的 v6 前缀）。
    let lan_v4 = state.route_service.get_ipv4_lan_cidrs().await;
    let lan_v6 = state.route_service.get_ipv6_lan_cidrs().await;
    for (cidr, prefix) in &parsed {
        let inside = match *prefix {
            ScopePrefix::V4(addr, len) => lan_v4.iter().any(|(lan_addr, lan_len)| {
                *lan_len <= len && ipv4_in_cidr(*lan_addr, *lan_len, addr)
            }),
            ScopePrefix::V6(addr, len) => lan_v6.iter().any(|(lan_addr, lan_len)| {
                *lan_len <= len && ipv6_in_cidr(*lan_addr, *lan_len, addr)
            }),
        };
        if !inside {
            return Err(api_error(
                E_SCOPE_CIDR_OUTSIDE_LAN,
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("`{cidr}` is not inside any LAN prefix this router owns"),
                json!({"offending": cidr, "family": prefix.family()}),
            ));
        }
    }

    let rows = scope_cidr_rows(db).await?;
    let taken: Vec<(String, ScopePrefix)> = rows
        .iter()
        .filter(|row| Some(row.scope_id.as_str()) != exclude_scope)
        .filter_map(|row| canonical_scope_prefix(&row.cidr).ok())
        .collect();
    for (cidr, prefix) in &parsed {
        if let Some(other) = find_scope_overlap(*prefix, &taken) {
            return Err(api_error(
                E_SCOPE_OVERLAP,
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("`{cidr}` overlaps `{other}` owned by another scope"),
                json!({"offending": cidr, "conflicts_with": other}),
            ));
        }
    }
    Ok(parsed)
}

/// 应用 TUN 的网卡名是固定契约，命名规则 `<应用>-tun`：mihomo 生成的配置强制
/// `device: mihomo-tun`，sing-box 强制 `interface_name: singbox-tun`。这样人
/// 一眼就能看出网卡属于哪个应用（旧名 `landscape-tun`/`landscape-tun2` 只差
/// 一个序号，认不出来）。识别出口时靠它做一次核对，
/// 但**路由归属只按 link_id**（网卡名不能当身份：TUN 每次重启都会重建、ifindex 递增）。
fn expected_app_tun_iface(app_id: &str) -> Option<&'static str> {
    match app_id {
        MIHOMO_APP => Some(MIHOMO_TUN_IFACE),
        SINGBOX_APP => Some(SINGBOX_TUN_IFACE),
        _ => None,
    }
}

/// 升级前的旧网卡名，只用于过渡期识别（新配置一律写新名字）。
fn legacy_app_tun_iface(app_id: &str) -> Option<&'static str> {
    match app_id {
        MIHOMO_APP => Some(landscape_common::wan_link::MIHOMO_TUN_IFACE_LEGACY),
        SINGBOX_APP => Some(landscape_common::wan_link::SINGBOX_TUN_IFACE_LEGACY),
        _ => None,
    }
}

/// scope 的出口必须是已登记、且真的存在于数据面的 app TUN：普通链路要用 slot
/// 路径，而 scope 表只负责「把源地址送到哪个接口」，两者不能混。名字对不上或
/// 路由没登记时直接拒绝——否则成员会被静默跳过，客户端悄悄回落默认出口。
async fn ensure_scope_egress(
    state: &LandscapeApp,
    db: &DatabaseConnection,
    wiring_id: &str,
) -> Result<(), ApiError> {
    let wiring = WiringEntity::find_by_id(wiring_id.to_string())
        .one(db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?
        .ok_or_else(|| {
            api_error(
                E_SCOPE_EGRESS_UNSUPPORTED,
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("egress wiring `{wiring_id}` does not exist"),
                json!({"wiring_id": wiring_id}),
            )
        })?;
    let Some(expected_iface) = expected_app_tun_iface(&wiring.app_id) else {
        return Err(api_error(
            E_SCOPE_EGRESS_UNSUPPORTED,
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("egress `{}` is not an app TUN", wiring.app_id),
            json!({"wiring_id": wiring_id, "app_id": wiring.app_id}),
        ));
    };
    if wiring.state != "active" {
        return Err(api_error(
            E_SCOPE_EGRESS_UNSUPPORTED,
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("egress `{wiring_id}` is {}, not active", wiring.state),
            json!({"wiring_id": wiring_id, "state": wiring.state}),
        ));
    }
    // 网卡名偏离命名规则 ⇒ 这份接线指的不是应用 TUN（或被用户改成了别的名字），
    // 按 link_id 查路由必然落空，成员会被静默跳过。
    if wiring.iface_name != expected_iface {
        return Err(api_error(
            E_SCOPE_EGRESS_UNSUPPORTED,
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "egress iface `{}` is not `{expected_iface}`; app TUNs must follow the landscape naming rule (`{MIHOMO_TUN_IFACE}` for mihomo, `{SINGBOX_TUN_IFACE}` for sing-box)",
                wiring.iface_name
            ),
            json!({
                "wiring_id": wiring_id,
                "iface_name": wiring.iface_name,
                "expected_iface": expected_iface,
            }),
        ));
    }
    let link_id = uuid::Uuid::parse_str(&wiring.link_id).map_err(|e| {
        api_error(
            "E_DB",
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("wiring link_id is not a uuid: {e}"),
            Value::Null,
        )
    })?;
    if state.route_service.get_ipv4_wan_route(&RouteOwner::Link(link_id)).await.is_none() {
        return Err(api_error(
            E_SCOPE_EGRESS_UNSUPPORTED,
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "app TUN `{}` is not registered in the dataplane; make sure the app has TUN enabled and the iface is still named `{expected_iface}`",
                wiring.iface_name
            ),
            json!({"wiring_id": wiring_id, "iface_name": wiring.iface_name}),
        ));
    }
    Ok(())
}

/// 从 DB 整表重建 `rt4_lan_scope_map` 与 `rt6_lan_scope_map`。两张表都是
/// rebuild 型（重启即空），所以启动、成员变更、出口切换之后都必须按库重灌
/// 一次；只增不减会留下已删除 scope 的前缀继续偷流量。
///
/// 每个家族各自整表替换：v4 成员写不进 v6 trie，反之亦然，所以两边条数相加
/// 才是「灌进表的条数」。
///
/// 返回 `(灌进两张表的条数, 库里的成员条数)`。两者不等说明成员存在但出口链路
/// 还没在数据面出现（启动阶段 TUN 尚未登记），调用方应重试而不是当成完成。
pub async fn rebuild_lan_scope_map(state: &LandscapeApp) -> Result<(usize, usize), String> {
    let Some(db) = db() else { return Err("wiring store unavailable".to_string()) };
    let map_path = &state.ebpf_paths.rt4_lan_scope_map;
    if !std::path::Path::new(map_path).exists() {
        return Err(format!("{} is not pinned yet", map_path.display()));
    }
    let map6_path = &state.ebpf_paths.rt6_lan_scope_map;
    if !std::path::Path::new(map6_path).exists() {
        return Err(format!("{} is not pinned yet", map6_path.display()));
    }
    let members = ScopeCidrEntity::find().all(&db).await.map_err(|e| e.to_string())?;
    if members.is_empty() {
        landscape_ebpf::maps::route::replace_lan_scope_targets_v4(&state.ebpf_paths, &[]);
        landscape_ebpf::maps::route::replace_lan_scope_targets_v6(&state.ebpf_paths, &[]);
        return Ok((0, 0));
    }
    let scopes = ScopeEntity::find().all(&db).await.map_err(|e| e.to_string())?;
    let routes = state.route_service.get_all_ipv4_wan_routes().await;
    let mut entries: Vec<(Ipv4Addr, u8, WanRouteTarget)> = Vec::new();
    let mut entries_v6: Vec<(Ipv6Addr, u8, WanRouteTarget)> = Vec::new();
    for scope in scopes.iter().filter(|s| s.scope_kind != "default_lan") {
        let Some(egress) = scope.active_egress.as_deref() else { continue };
        let Ok(Some(wiring)) = WiringEntity::find_by_id(egress.to_string()).one(&db).await else {
            continue;
        };
        if wiring.state != "active" {
            continue;
        }
        let Ok(link_id) = uuid::Uuid::parse_str(&wiring.link_id) else { continue };
        let Some(route) = routes.get(&RouteOwner::Link(link_id)) else {
            tracing::warn!(scope_id = %scope.scope_id, egress, "scope egress not in dataplane; skipped");
            continue;
        };
        let target = WanRouteTarget::link(route.link_chain_id, route.info.clone());
        for row in members.iter().filter(|m| m.scope_id == scope.scope_id) {
            match parse_scope_prefix(&row.cidr) {
                Ok(ScopePrefix::V4(addr, prefixlen)) => {
                    entries.push((addr, prefixlen, target.clone()))
                }
                Ok(ScopePrefix::V6(addr, prefixlen)) => {
                    entries_v6.push((addr, prefixlen, target.clone()))
                }
                Err(e) => tracing::warn!(scope_id = %scope.scope_id, "bad scope cidr: {e}"),
            }
        }
    }
    let count = entries.len() + entries_v6.len();
    landscape_ebpf::maps::route::replace_lan_scope_targets_v4(&state.ebpf_paths, &entries);
    landscape_ebpf::maps::route::replace_lan_scope_targets_v6(&state.ebpf_paths, &entries_v6);
    Ok((count, members.len()))
}

#[utoipa::path(
    post,
    path = "/scopes",
    tag = "AppWiring",
    operation_id = "create_scope",
    request_body = Value,
    responses((status = 201, description = "Created"), (status = 422, description = "Validation failed"))
)]
async fn create_scope(
    State(state): State<LandscapeApp>,
    Json(body): Json<CreateScopeBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let db = db().ok_or_else(|| {
        api_error("E_DB", StatusCode::SERVICE_UNAVAILABLE, "wiring store unavailable", Value::Null)
    })?;
    if !matches!(body.scope_kind.as_str(), "group" | "device") {
        return Err(api_error(
            E_SCOPE_READONLY,
            StatusCode::UNPROCESSABLE_ENTITY,
            "only `group` and `device` scopes can be created; `default_lan` is provisioned at startup",
            json!({"scope_kind": body.scope_kind}),
        ));
    }
    // 同一 (kind, ref) 只能有一个 scope；唯一索引会兜底，这里先给出明确错误。
    if ScopeEntity::find()
        .filter(ScopeColumn::ScopeKind.eq(body.scope_kind.clone()))
        .filter(ScopeColumn::ScopeRef.eq(body.scope_ref.clone()))
        .one(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?
        .is_some()
    {
        return Err(api_error(
            E_SCOPE_OVERLAP,
            StatusCode::CONFLICT,
            "a scope with the same kind and ref already exists",
            json!({"scope_kind": body.scope_kind, "scope_ref": body.scope_ref}),
        ));
    }
    let parsed = validate_scope_prefixes(&state, &db, &body.cidrs, None).await?;
    // `scope_ownership.failover_policy` has a DB CHECK (`manual` /
    // `on_unexpected_failure`); reject anything else here so a bad body gets
    // a 422 instead of a 500 from the insert.
    let failover_policy = normalize_scope_failover_policy(body.failover_policy.as_deref())
        .map_err(|_| {
            api_error(
                "E_SCOPE_POLICY_INVALID",
                StatusCode::UNPROCESSABLE_ENTITY,
                "failover_policy must be `manual` or `on_unexpected_failure`",
                json!({"failover_policy": body.failover_policy}),
            )
        })?;
    let active_egress = match body.active_egress.as_deref() {
        Some(w) => {
            ensure_scope_egress(&state, &db, w).await?;
            Some(w.to_string())
        }
        None => None,
    };
    let now = now_secs();
    let scope_id = uuid::Uuid::new_v4().to_string();
    // scope 行、成员、`system_flow` 影子行必须一起落地：分开写会留下
    // 「scope 建好了、影子行没建」的半成品（实测踩到过：`system_flow` 表上有
    // `CHECK (readonly = 1)`，写 0 直接 500，scope 和成员却已经提交）。
    let txn = db.begin().await.map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })?;
    let scope = ScopeActive {
        scope_id: sea_orm::Set(scope_id.clone()),
        scope_kind: sea_orm::Set(body.scope_kind.clone()),
        scope_ref: sea_orm::Set(body.scope_ref.clone()),
        preferred_primary_egress: sea_orm::Set(active_egress.clone()),
        standby_egress: sea_orm::Set(body.standby_egress.clone()),
        active_egress: sea_orm::Set(active_egress.clone()),
        failover_policy: sea_orm::Set(failover_policy.to_string()),
        ipv6_policy: sea_orm::Set(body.ipv6_policy.unwrap_or_else(|| "direct".to_string())),
        state: sea_orm::Set("normal".to_string()),
        maintenance: sea_orm::Set(0),
        switch_count_1h: sea_orm::Set(0),
        health_epoch: sea_orm::Set(0),
        version: sea_orm::Set(1),
        created_at: sea_orm::Set(now),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    };
    scope.insert(&txn).await.map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })?;
    for (cidr, prefix) in &parsed {
        ScopeCidrActive {
            scope_id: sea_orm::Set(scope_id.clone()),
            cidr: sea_orm::Set(cidr.clone()),
            prefixlen: sea_orm::Set(prefix.prefixlen() as i32),
            family: sea_orm::Set(prefix.family().to_string()),
            created_at: sea_orm::Set(now),
        }
        .insert(&txn)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    }
    // 新 scope 必须有 `system_flow` 影子行：发布、健康刷新、删除守卫都按
    // scope_id 找它。默认 scope 那行走启动回填，这里补非默认 scope 的那条。
    // `flow_id` / `flow_config_id` 留空——非默认 scope 的发布形态是
    // 「不占 flow、按源 CIDR 分流」，见 `publish_mode`。
    // `readonly` 在这张表上是冻结常量（`CHECK (readonly = 1)`），scope 是否
    // 可写由 API 按 `scope_kind` 说出来，不靠这一列。
    let prefixes: Vec<ScopePrefix> = parsed.iter().map(|(_, p)| *p).collect();
    let summary = match_summary(&body.scope_kind, &prefixes);
    let hash = match_hash(&summary);
    SystemFlowActive {
        system_flow_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        flow_id: sea_orm::Set(None),
        flow_config_id: sea_orm::Set(None),
        scope_id: sea_orm::Set(scope_id.clone()),
        target_egress: sea_orm::Set(active_egress.clone()),
        fallback_action: sea_orm::Set("direct".to_string()),
        match_summary_json: sea_orm::Set(summary),
        match_hash: sea_orm::Set(hash),
        compiled_revision: sea_orm::Set(0),
        state: sea_orm::Set("pending".to_string()),
        readonly: sea_orm::Set(1),
        created_at: sea_orm::Set(now),
        updated_at: sea_orm::Set(now),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })?;
    txn.commit().await.map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })?;
    let (applied, members) = rebuild_lan_scope_map(&state)
        .await
        .map_err(|e| api_error("E_SCOPE_MAP", StatusCode::INTERNAL_SERVER_ERROR, e, Value::Null))?;
    if applied < members {
        tracing::warn!(applied, members, "scope members not fully applied: egress route missing");
    }
    let _ = EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.clone()),
        event_type: sea_orm::Set("scope_membership".to_string()),
        from_egress: sea_orm::Set(None),
        to_egress: sea_orm::Set(active_egress.clone()),
        reason: sea_orm::Set("create_scope".to_string()),
        actor: sea_orm::Set("api".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now),
        completed_at: sea_orm::Set(Some(now)),
        detail_json: sea_orm::Set(json!({
            "cidrs": parsed.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(),
            "map_entries": applied,
        })),
        ..Default::default()
    }
    .insert(&db)
    .await;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "scope_id": scope_id,
            "scope_kind": body.scope_kind,
            "scope_ref": body.scope_ref,
            "active_egress": active_egress,
            "ipv4_cidrs": parsed.iter().filter(|(_, p)| matches!(p, ScopePrefix::V4(..))).map(|(c, _)| c.clone()).collect::<Vec<_>>(),
            "ipv6_cidrs": parsed.iter().filter(|(_, p)| matches!(p, ScopePrefix::V6(..))).map(|(c, _)| c.clone()).collect::<Vec<_>>(),
            "map_entries": applied,
        })),
    ))
}

#[utoipa::path(
    put,
    path = "/scopes/{scope_id}/cidrs",
    tag = "AppWiring",
    operation_id = "set_scope_cidrs",
    params(("scope_id" = String, Path, description = "scope ID")),
    request_body = Value,
    responses((status = 200, description = "Success"), (status = 404, description = "Not found"), (status = 422, description = "Validation failed"))
)]
async fn set_scope_cidrs(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
    Json(body): Json<ScopeCidrsBody>,
) -> ApiResult<Json<Value>> {
    let db = db().ok_or_else(|| {
        api_error("E_DB", StatusCode::SERVICE_UNAVAILABLE, "wiring store unavailable", Value::Null)
    })?;
    let scope = ScopeEntity::find_by_id(scope_id.clone())
        .one(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?
        .ok_or_else(|| {
            api_error(E_SCOPE_NOT_FOUND, StatusCode::NOT_FOUND, "scope not found", Value::Null)
        })?;
    if scope.scope_kind == "default_lan" {
        return Err(api_error(
            E_SCOPE_READONLY,
            StatusCode::CONFLICT,
            "the default LAN scope owns everything that is not assigned to another scope",
            Value::Null,
        ));
    }
    let parsed = validate_scope_prefixes(&state, &db, &body.cidrs, Some(&scope_id)).await?;
    let now = now_secs();
    ScopeCidrEntity::delete_many()
        .filter(ScopeCidrColumn::ScopeId.eq(scope_id.clone()))
        .exec(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    for (cidr, prefix) in &parsed {
        ScopeCidrActive {
            scope_id: sea_orm::Set(scope_id.clone()),
            cidr: sea_orm::Set(cidr.clone()),
            prefixlen: sea_orm::Set(prefix.prefixlen() as i32),
            family: sea_orm::Set(prefix.family().to_string()),
            created_at: sea_orm::Set(now),
        }
        .insert(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    }
    let (applied, members) = rebuild_lan_scope_map(&state)
        .await
        .map_err(|e| api_error("E_SCOPE_MAP", StatusCode::INTERNAL_SERVER_ERROR, e, Value::Null))?;
    if applied < members {
        tracing::warn!(applied, members, "scope members not fully applied: egress route missing");
    }
    // 成员换了，match 摘要也要跟着换：摘要就是发布契约里的「这个 scope 匹配谁」，
    // 留着旧前缀等于让审计看到一个已经不存在的匹配。
    let prefixes: Vec<ScopePrefix> = parsed.iter().map(|(_, p)| *p).collect();
    let summary = match_summary(&scope.scope_kind, &prefixes);
    let hash = match_hash(&summary);
    if let Some(flow) = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.clone()))
        .one(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?
    {
        let _ = SystemFlowActive {
            system_flow_id: sea_orm::Set(flow.system_flow_id),
            match_summary_json: sea_orm::Set(summary),
            match_hash: sea_orm::Set(hash),
            updated_at: sea_orm::Set(now_secs()),
            ..Default::default()
        }
        .update(&db)
        .await;
    }
    // 回显按家族分列：v6 成员放进 `ipv4_cidrs` 会被前端当成 v4 前缀塞回表单，
    // 保存一次就变成 `E_SCOPE_CIDR_INVALID`（220 实测 PUT 两条 v6 成员即如此）。
    let v4: Vec<String> = parsed
        .iter()
        .filter(|(_, p)| matches!(p, ScopePrefix::V4(..)))
        .map(|(c, _)| c.clone())
        .collect();
    let v6: Vec<String> = parsed
        .iter()
        .filter(|(_, p)| matches!(p, ScopePrefix::V6(..)))
        .map(|(c, _)| c.clone())
        .collect();
    Ok(Json(json!({
        "scope_id": scope_id,
        "ipv4_cidrs": v4,
        "ipv6_cidrs": v6,
        "map_entries": applied,
    })))
}

#[utoipa::path(
    delete,
    path = "/scopes/{scope_id}",
    tag = "AppWiring",
    operation_id = "delete_scope",
    params(("scope_id" = String, Path, description = "scope ID")),
    responses((status = 200, description = "Deleted"), (status = 404, description = "Not found"), (status = 409, description = "Refused"))
)]
async fn delete_scope(
    State(state): State<LandscapeApp>,
    Path(scope_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let db = db().ok_or_else(|| {
        api_error("E_DB", StatusCode::SERVICE_UNAVAILABLE, "wiring store unavailable", Value::Null)
    })?;
    let scope = ScopeEntity::find_by_id(scope_id.clone())
        .one(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?
        .ok_or_else(|| {
            api_error(E_SCOPE_NOT_FOUND, StatusCode::NOT_FOUND, "scope not found", Value::Null)
        })?;
    if scope.scope_kind == "default_lan" {
        return Err(api_error(
            E_SCOPE_READONLY,
            StatusCode::CONFLICT,
            "the default LAN scope cannot be deleted",
            Value::Null,
        ));
    }
    let flows = SystemFlowEntity::find()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.clone()))
        .all(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    // 只有「真 flow」必须先把出口回滚掉（它会被别的 scope / 物理链路共享）。
    // 非默认 scope 的 `lan_scope_redirect` 没有 `flow_configs`，它只占自己这段
    // 前缀；删 scope 时下面的 system_flow + scope_cidr 删除与整表重灌就是它
    // 天然的回滚路径——若也挡，会留下删不掉的 redirect scope（没有回滚 API）。
    if flows.iter().any(|f| f.flow_config_id.is_some()) {
        return Err(api_error(
            E_SCOPE_HAS_ACTIVE_FLOW,
            StatusCode::CONFLICT,
            "scope still owns a published egress; roll it back before deleting",
            json!({"scope_id": scope_id}),
        ));
    }
    ScopeCidrEntity::delete_many()
        .filter(ScopeCidrColumn::ScopeId.eq(scope_id.clone()))
        .exec(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    SystemFlowEntity::delete_many()
        .filter(SystemFlowColumn::ScopeId.eq(scope_id.clone()))
        .exec(&db)
        .await
        .map_err(|e| {
            api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
        })?;
    ScopeEntity::delete_by_id(scope_id.clone()).exec(&db).await.map_err(|e| {
        api_error("E_DB", StatusCode::INTERNAL_SERVER_ERROR, e.to_string(), Value::Null)
    })?;
    let (applied, members) = rebuild_lan_scope_map(&state)
        .await
        .map_err(|e| api_error("E_SCOPE_MAP", StatusCode::INTERNAL_SERVER_ERROR, e, Value::Null))?;
    if applied < members {
        tracing::warn!(applied, members, "scope members not fully applied: egress route missing");
    }
    let _ = EventActive {
        event_id: sea_orm::Set(uuid::Uuid::new_v4().to_string()),
        scope_id: sea_orm::Set(scope_id.clone()),
        event_type: sea_orm::Set("scope_membership".to_string()),
        from_egress: sea_orm::Set(scope.active_egress.clone()),
        to_egress: sea_orm::Set(None),
        reason: sea_orm::Set("delete_scope".to_string()),
        actor: sea_orm::Set("api".to_string()),
        result: sea_orm::Set("success".to_string()),
        occurred_at: sea_orm::Set(now_secs()),
        completed_at: sea_orm::Set(Some(now_secs())),
        detail_json: sea_orm::Set(json!({"map_entries": applied})),
        ..Default::default()
    }
    .insert(&db)
    .await;
    Ok(Json(json!({"scope_id": scope_id, "deleted": true, "map_entries": applied})))
}

pub fn get_wiring_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        // `routes!` 把同一组里的所有 handler 注册到组内每个 path；列表和详情是
        // 两个 path，必须分组，否则 `/app-wirings` 会同时挂两个 GET 而 panic。
        .routes(routes!(list_app_wirings))
        .routes(routes!(get_app_wiring, put_app_wiring, delete_app_wiring))
        .routes(routes!(list_egress_latency))
        .routes(routes!(list_scopes))
        .routes(routes!(create_scope))
        .routes(routes!(get_scope, delete_scope))
        .routes(routes!(set_scope_cidrs))
        .routes(routes!(preview_system_flow))
        .routes(routes!(switch_scope))
        .routes(routes!(failback_scope))
        .routes(routes!(takeover_scope))
        .routes(routes!(attach_scope_standby))
        .routes(routes!(reset_scope_flapping))
        .routes(routes!(list_system_flows))
        .routes(routes!(get_system_flow, put_system_flow, delete_system_flow))
        .routes(routes!(list_failover_events))
        .routes(routes!(list_legacy_flows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::Set;

    #[test]
    fn latency_percentile_uses_nearest_rank_not_zero_fill() {
        assert_eq!(percentile_ms(&[], 50), None);
        assert_eq!(percentile_ms(&[7], 95), Some(7));
        assert_eq!(percentile_ms(&[10, 20, 30, 40], 50), Some(20));
        // 20 个样本里的 p95 是第 19 个，单个长尾不会被平均掉。
        let mut samples: Vec<u64> = (1..=20).collect();
        assert_eq!(percentile_ms(&samples, 95), Some(19));
        samples[19] = 900;
        assert_eq!(percentile_ms(&samples, 95), Some(19));
        assert_eq!(percentile_ms(&samples, 100), Some(900));
    }

    #[test]
    fn latency_window_keeps_only_recent_samples() {
        let key = "test-latency-window";
        let now = now_secs();
        record_wiring_latency(key, now - 3_601, Some(12));
        record_wiring_latency(key, now - 100, Some(30));
        let snapshot = latency_snapshot();
        let item = snapshot["items"]
            .as_array()
            .and_then(|items| items.iter().find(|i| i["wiring_id"].as_str() == Some(key)))
            .cloned()
            .unwrap();
        assert_eq!(item["samples"], 1);
        assert_eq!(item["p50_ms"], 30);
        assert_eq!(item["checked_at"], now - 100);
    }

    #[test]
    fn router_builds_without_overlapping_methods() {
        let _ = get_wiring_paths().split_for_parts();
    }

    #[test]
    fn management_cidr_overlap_detection() {
        let management = Ipv4Addr::new(10, 0, 0, 220);
        assert!(ipv4_cidr_contains(Ipv4Addr::new(10, 0, 0, 0), 24, management));
        assert!(ipv4_cidr_contains(Ipv4Addr::new(0, 0, 0, 0), 0, management));
        assert!(!ipv4_cidr_contains(Ipv4Addr::new(192, 168, 5, 0), 24, management));
        assert!(!ipv4_cidr_contains(Ipv4Addr::new(10, 0, 1, 0), 24, management));
    }

    #[test]
    fn system_flow_chain_zero_is_rejected() {
        let error = ensure_supported_target_chain(0, "landscape-tun").unwrap_err();
        assert_eq!(publish_error_code(&error), "E_SYSTEM_FLOW_UNSUPPORTED_TARGET");
        assert!(ensure_supported_target_chain(3, "ens18").is_ok());
        assert_eq!(publish_error_code("some other publish error"), "E_SYSTEM_FLOW_PUBLISH_FAILED");
    }

    #[test]
    fn legacy_flow_detects_tun_name_and_link_id() {
        let by_name = json!([
            { "target": { "t": "interface", "name": "eth0" }, "weight": 1 },
            { "target": { "t": "interface", "name": "mihomo-tun" }, "weight": 2 }
        ]);
        assert!(value_mentions(&by_name, MIHOMO_TUN_IFACE, &MIHOMO_TUN_LINK_ID.to_string()));
        // 升级前写下的旧名同样必须被诊断认出。
        let by_legacy = json!([
            { "target": { "t": "interface", "name": "landscape-tun" }, "weight": 1 }
        ]);
        assert!(value_mentions(
            &by_legacy,
            landscape_common::wan_link::MIHOMO_TUN_IFACE_LEGACY,
            &MIHOMO_TUN_LINK_ID.to_string()
        ));
        assert!(!value_mentions(&by_legacy, MIHOMO_TUN_IFACE, &MIHOMO_TUN_LINK_ID.to_string()));

        let by_id =
            json!({ "target": { "t": "interface", "link_id": MIHOMO_TUN_LINK_ID.to_string() } });
        assert!(value_mentions(&by_id, MIHOMO_TUN_IFACE, &MIHOMO_TUN_LINK_ID.to_string()));
    }

    #[test]
    fn app_tun_iface_names_are_fixed() {
        // 识别应用 TUN 只按 app_id 取固定名字；路由归属仍按 link_id。
        // 识别应用 TUN 只按 app_id 取固定名字；路由归属仍按 link_id。
        assert_eq!(expected_app_tun_iface(MIHOMO_APP), Some("mihomo-tun"));
        assert_eq!(expected_app_tun_iface(SINGBOX_APP), Some("singbox-tun"));
        // 跨 crate：配置生成侧写出的设备名必须和这里的识别名一致。
        assert_eq!(MIHOMO_TUN_IFACE, landscape_apps::compile::MIHOMO_TUN_DEVICE);
        assert_eq!(SINGBOX_TUN_IFACE, landscape_apps::singbox::SB_TUN_IFACE);
        assert_eq!(expected_app_tun_iface("ens18"), None);
        assert_ne!(MIHOMO_TUN_LINK_ID, SINGBOX_TUN_LINK_ID);
    }

    /// 接线描述里的端口/子网必须逐字等于能力清单。这条断言存在的意义是：
    /// 以前这里是六份手抄的常量，改端口时清单改了、接线没改，面板就会连错口
    /// 并把「连不上」读成「内核挂了」（DT-535 同族）。
    #[test]
    fn wiring_descriptors_come_from_manifest() {
        for (desc, id) in [(mihomo_desc(), AppId::Mihomo), (singbox_desc(), AppId::SingBox)] {
            let m = landscape_apps::manifest::manifest(id);
            assert_eq!(Some(desc.mixed_port as u16), m.mixed_port);
            assert_eq!(Some(desc.controller_port as u16), m.controller_port);
            assert_eq!(Some(desc.dns_port as u16), m.dns_port);
            assert_eq!(Some(desc.subnet), m.subnet);
            assert_eq!(Some(desc.iface), m.iface_name);
            // unwrap_or(0) 的兜底绝不能真的落到 0：清单 validate() 必须保证三项齐全。
            assert!(desc.mixed_port > 0 && desc.controller_port > 0 && desc.dns_port > 0);
            assert!(!desc.subnet.is_empty());
        }
    }

    #[test]
    fn scope_redirect_survives_app_health_sync() {
        let wiring = "wiring-sb";
        assert!(keeps_published_scope_redirect("active", None, None, Some(wiring), wiring));
        // 回填出来的影子行是 pending，必须允许被拉回 pending（等于无操作）。
        assert!(!keeps_published_scope_redirect("pending", None, None, Some(wiring), wiring));
        // 有 flow 的行不是 scope 分流形态；出口不同也不是。
        assert!(!keeps_published_scope_redirect("active", Some(0), None, Some(wiring), wiring));
        assert!(!keeps_published_scope_redirect(
            "active",
            None,
            None,
            Some("other-wiring"),
            wiring
        ));
    }

    #[test]
    fn publish_mode_narrows_non_default_scopes() {
        // 默认 scope + app TUN → flow 0；默认 scope + 物理链路 → 通用 flow。
        assert_eq!(
            publish_mode("default_lan", MIHOMO_APP, "tun", 0).unwrap(),
            PublishMode::LanDefaultRedirect
        );
        assert_eq!(
            publish_mode("default_lan", "ens18", "ens18", 3).unwrap(),
            PublishMode::FlowMatch
        );
        // 非默认 scope 一律走按源 CIDR 的 LPM 分流，绝不占 flow 0。
        assert_eq!(
            publish_mode("group", SINGBOX_APP, "singbox-tun", 0).unwrap(),
            PublishMode::LanScopeRedirect
        );
        assert_eq!(
            publish_mode("device", MIHOMO_APP, "mihomo-tun", 0).unwrap(),
            PublishMode::LanScopeRedirect
        );
        // 非 app TUN 的出口不能当 scope 出口；默认 scope 的 chain-0 非 TUN 也不行。
        let err = publish_mode("group", "ens18", "ens18", 3).unwrap_err();
        assert_eq!(publish_error_code(&err), "E_SYSTEM_FLOW_UNSUPPORTED_TARGET");
        let err = publish_mode("default_lan", "ens18", "ens18", 0).unwrap_err();
        assert_eq!(publish_error_code(&err), "E_SYSTEM_FLOW_UNSUPPORTED_TARGET");
    }

    #[test]
    fn lan_default_survives_app_health_sync() {
        let wiring = "wiring-1";
        assert!(keeps_published_lan_default("active", Some(0), None, Some(wiring), wiring));
        assert!(!keeps_published_lan_default("pending", Some(0), None, Some(wiring), wiring));
        assert!(!keeps_published_lan_default(
            "active",
            Some(1),
            Some("flow-1"),
            Some(wiring),
            wiring
        ));
        assert!(!keeps_published_lan_default(
            "active",
            Some(0),
            None,
            Some("other-wiring"),
            wiring
        ));
    }

    #[test]
    fn wiring_reconcile_keeps_active_standby() {
        // A standby takeover must not be reset to the primary by a panel restart.
        assert_eq!(next_scope_egress(Some("mihomo"), Some("sing-box"), "mihomo"), "sing-box");
        assert_eq!(next_scope_egress(Some("mihomo"), None, "sing-box"), "mihomo");
        assert_eq!(next_scope_egress(None, None, "mihomo"), "mihomo");
    }

    #[test]
    fn auto_failover_gate_respects_holds_and_policy() {
        assert!(auto_failover_allowed("normal", "on_unexpected_failure", 0));
        assert!(auto_failover_allowed("standby_active", "on_unexpected_failure", 0));
        assert!(!auto_failover_allowed("manual_hold", "on_unexpected_failure", 0));
        assert!(!auto_failover_allowed("flapping", "on_unexpected_failure", 0));
        assert!(!auto_failover_allowed("normal", "manual", 0));
        assert!(!auto_failover_allowed("normal", "on_unexpected_failure", 1));
    }

    #[test]
    fn new_scopes_default_to_automatic_failover() {
        // A slice scope left on `manual` keeps its members on a dead TUN;
        // omission now means automatic, and anything outside the enum is
        // rejected before the DB CHECK turns it into a 500.
        assert_eq!(normalize_scope_failover_policy(None), Ok("on_unexpected_failure"));
        assert_eq!(
            normalize_scope_failover_policy(Some("on_unexpected_failure")),
            Ok("on_unexpected_failure")
        );
        assert_eq!(normalize_scope_failover_policy(Some("manual")), Ok("manual"));
        assert_eq!(normalize_scope_failover_policy(Some("drop")), Err(()));
        assert_eq!(normalize_scope_failover_policy(Some("")), Err(()));
    }

    #[test]
    fn both_down_only_fires_when_no_egress_can_carry_traffic() {
        assert!(both_down_needed(false, false, false));
        // A live standby process whose node cannot pass CONNECT is still a
        // blackhole; it must not suppress the direct fallback.
        assert!(both_down_needed(false, true, false));
        // A healthy, CONNECT-capable standby suppresses both_down.
        assert!(!both_down_needed(false, true, true));
        assert!(!both_down_needed(true, false, false));
    }

    #[test]
    fn standby_active_falls_back_to_primary_not_itself() {
        assert_eq!(
            failover_alternative("standby_active", "box", Some("mihomo"), "box"),
            ("primary", "mihomo")
        );
        assert_eq!(
            failover_alternative("normal", "mihomo", Some("mihomo"), "box"),
            ("standby", "box")
        );
    }

    #[test]
    fn wiring_reconcile_skips_maintenance_and_manual_hold() {
        // 维护窗口里 active 是空的，应用重启触发的 reconcile 不能把主出口补回来。
        assert!(wiring_reconcile_should_skip("normal", 1));
        assert!(wiring_reconcile_should_skip("manual_hold", 0));
        assert!(wiring_reconcile_should_skip("both_down", 1));
        // 正常态与首次迁移（fresh DB，state=normal、active 为空）仍要补。
        assert!(!wiring_reconcile_should_skip("normal", 0));
        assert!(!wiring_reconcile_should_skip("standby_active", 0));
    }

    #[test]
    fn both_down_only_touches_global_lan_for_the_default_scope() {
        // 默认 scope 的 both_down 才可清 16 槽 / 布防全局断网；
        // 切片 scope 只允许撤回自己的 LPM 成员，不能连累整片 LAN。
        assert!(both_down_touches_global_lan("default_lan"));
        assert!(!both_down_touches_global_lan("group"));
        assert!(!both_down_touches_global_lan("device"));
    }

    #[test]
    fn release_plan_reverts_after_failure_and_restores_fallbacks() {
        // 作业失败：无论窗口里切到哪，都把流量还给原 active 并记 reverted。
        assert_eq!(
            plan_maintenance_release(
                "switch_to_standby",
                false,
                Some("mihomo"),
                Some("sing-box"),
                0
            ),
            ReleasePlan::Revert("mihomo")
        );
        assert_eq!(
            plan_maintenance_release("fallback_drop", false, Some("mihomo"), None, 1),
            ReleasePlan::Revert("mihomo")
        );
        assert_eq!(
            plan_maintenance_release("switch_to_standby", false, None, Some("sing-box"), 0),
            ReleasePlan::Keep
        );
        // fallback 成功：只有 restore_active=1 才回切。
        assert_eq!(
            plan_maintenance_release("fallback_drop", true, Some("mihomo"), None, 1),
            ReleasePlan::Restore("mihomo")
        );
        assert_eq!(
            plan_maintenance_release("fallback_direct", true, Some("mihomo"), None, 0),
            ReleasePlan::Keep
        );
    }

    #[test]
    fn release_plan_failbacks_after_standby_window_but_not_after_promotion() {
        // 升级原 active：窗口切备，成功后必须回切它，不能永久跑备位。
        assert_eq!(
            plan_maintenance_release(
                "switch_to_standby",
                true,
                Some("mihomo"),
                Some("sing-box"),
                0
            ),
            ReleasePlan::AutoFailback("mihomo")
        );
        // 窗口里主动提了主：成功后保持，不撤销用户的决定。
        assert_eq!(
            plan_maintenance_release(
                "switch_to_primary",
                true,
                Some("sing-box"),
                Some("mihomo"),
                0
            ),
            ReleasePlan::Keep
        );
        // 已经指着原 active（例如面板重启后已回过）或没有原 active：保持。
        assert_eq!(
            plan_maintenance_release("switch_to_standby", true, Some("mihomo"), Some("mihomo"), 0),
            ReleasePlan::Keep
        );
        assert_eq!(
            plan_maintenance_release("switch_to_standby", true, None, Some("sing-box"), 0),
            ReleasePlan::Keep
        );
    }

    #[test]
    fn restore_state_for_collapses_to_normal_only_on_the_primary() {
        // 已经是备位接管：回切即收敛成 normal。
        assert_eq!(restore_state_for("standby_active", "mihomo", Some("mihomo")), "normal");
        assert_eq!(restore_state_for("standby_active", "sing-box", None), "normal");
        // 从 normal 出发：回到 preferred primary 才是 normal，别的出口仍是备位接管。
        assert_eq!(restore_state_for("normal", "mihomo", Some("mihomo")), "normal");
        assert_eq!(restore_state_for("normal", "sing-box", Some("mihomo")), "standby_active");
    }

    #[test]
    fn maintenance_choice_prefers_healthy_candidate_then_fallback() {
        let cand = |egress: &str, primary: bool, ready: bool| (egress.to_string(), primary, ready);
        // active 是主用：切到健康的备位。
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[cand("sing-box", false, true)], "direct").unwrap(),
            MaintenanceChoice::Switch { egress: "sing-box".into(), primary: false }
        );
        // active 是备位：切回健康的主用，收敛成 normal。
        assert_eq!(
            maintenance_choice(Some("sing-box"), &[cand("mihomo", true, true)], "direct").unwrap(),
            MaintenanceChoice::Switch { egress: "mihomo".into(), primary: true }
        );
        // 候选进程活着但过不了 CONNECT：等于黑洞，按不可用处理。
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[cand("sing-box", false, false)], "direct")
                .unwrap(),
            MaintenanceChoice::FallbackDirect
        );
        // 没有候选 / 候选就是 active。
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[], "direct").unwrap(),
            MaintenanceChoice::FallbackDirect
        );
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[cand("mihomo", false, true)], "direct").unwrap(),
            MaintenanceChoice::FallbackDirect
        );
        // 没有 active 就没有可撤的出口。
        assert_eq!(
            maintenance_choice(None, &[cand("sing-box", false, true)], "direct").unwrap(),
            MaintenanceChoice::Noop
        );
        // drop scope 没有健康候选：走断网保护，不再是拒绝作业。
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[], "drop").unwrap(),
            MaintenanceChoice::FallbackDrop
        );
        assert_eq!(
            maintenance_choice(Some("mihomo"), &[cand("sing-box", false, false)], "drop").unwrap(),
            MaintenanceChoice::FallbackDrop
        );
        // 未知取值仍在动流量之前拒绝。
        assert!(maintenance_choice(Some("mihomo"), &[], "bogus").is_err());
    }

    #[test]
    fn fallback_action_column_matches_action_kind() {
        assert_eq!(fallback_action_of("fallback_direct"), Some("direct"));
        assert_eq!(fallback_action_of("fallback_drop"), Some("drop"));
        assert_eq!(fallback_action_of("switch_to_primary"), None);
        assert_eq!(fallback_action_of("noop"), None);
    }

    #[test]
    fn legacy_flow_ignores_unrelated_targets() {
        let value = json!([
            { "target": { "t": "interface", "name": "eth0" } },
            { "target": { "t": "interface", "name": "landscape-tun0" } }
        ]);
        assert!(!value_mentions(&value, MIHOMO_TUN_IFACE, &MIHOMO_TUN_LINK_ID.to_string()));
    }

    /// 与 `scope_ownership` 实体逐列一致的最小表结构，用于 DB 级回滚测试。
    async fn scope_test_db() -> DatabaseConnection {
        use sea_orm::{ConnectionTrait, Database};
        let db = Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            r#"
            CREATE TABLE scope_ownership (
                scope_id TEXT PRIMARY KEY NOT NULL,
                scope_kind TEXT NOT NULL,
                scope_ref TEXT,
                preferred_primary_egress TEXT,
                standby_egress TEXT,
                active_egress TEXT,
                failover_policy TEXT NOT NULL,
                ipv6_policy TEXT NOT NULL,
                state TEXT NOT NULL,
                maintenance INTEGER NOT NULL DEFAULT 0,
                last_switch_at INTEGER,
                switch_count_1h INTEGER NOT NULL DEFAULT 0,
                health_epoch INTEGER NOT NULL DEFAULT 0,
                last_reason TEXT,
                version INTEGER NOT NULL DEFAULT 1,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )
        .await
        .unwrap();
        db
    }

    fn scope_snapshot(
        active: Option<&str>,
        state: &str,
        version: i32,
        reason: Option<&str>,
    ) -> ScopeModel {
        ScopeModel {
            scope_id: "scope-1".to_string(),
            scope_kind: "group".to_string(),
            scope_ref: Some("p48".to_string()),
            preferred_primary_egress: Some("mihomo".to_string()),
            standby_egress: Some("sing-box".to_string()),
            active_egress: active.map(str::to_string),
            failover_policy: "drop".to_string(),
            ipv6_policy: "follow".to_string(),
            state: state.to_string(),
            maintenance: 0,
            last_switch_at: Some(100),
            switch_count_1h: 1,
            health_epoch: 0,
            last_reason: reason.map(str::to_string),
            version,
            created_at: 100,
            updated_at: 100,
        }
    }

    #[tokio::test]
    async fn restore_after_publish_error_rewrites_the_scope_row() {
        let db = scope_test_db().await;
        let before = scope_snapshot(Some("mihomo"), "normal", 1, Some("maintenance_end"));
        let switched = scope_snapshot(Some("sing-box"), "standby_active", 2, Some("manual_switch"));
        let switched_active: ScopeActive = switched.into();
        switched_active.insert(&db).await.unwrap();

        assert!(restore_scope_row(&db, "scope-1", &before).await);

        let row = ScopeEntity::find_by_id("scope-1".to_string()).one(&db).await.unwrap().unwrap();
        assert_eq!(row.active_egress.as_deref(), Some("mihomo"));
        assert_eq!(row.state, "normal");
        assert_eq!(row.version, 1);
        assert_eq!(row.last_reason.as_deref(), Some("maintenance_end"));
        assert_eq!(row.active_egress, before.active_egress);
        assert_eq!(row.state, before.state);
    }

    #[tokio::test]
    async fn restore_after_publish_error_reports_zero_rows_instead_of_claiming_success() {
        let db = scope_test_db().await;
        let before = scope_snapshot(Some("mihomo"), "normal", 1, None);
        // 过滤条件匹配不到行时 `UpdateMany` 仍返回 Ok，回滚必须以 rows_affected 判定。
        assert!(!restore_scope_row(&db, "missing-scope", &before).await);
    }

    #[tokio::test]
    async fn cas_restore_writes_every_column_back() {
        // 维护接管失败走的是 update_scope_cas + 整行快照，同样必须逐列写回。
        let db = scope_test_db().await;
        let before = scope_snapshot(Some("mihomo"), "normal", 1, Some("maintenance_end"));
        let switched = scope_snapshot(Some("sing-box"), "manual_hold", 2, Some("takeover"));
        let switched_active: ScopeActive = switched.into();
        switched_active.insert(&db).await.unwrap();

        let mut back = scope_active_snapshot(&before, "scope-1");
        back.version = sea_orm::Set(3);
        update_scope_cas(&db, "scope-1", 2, back).await.unwrap();

        let row = ScopeEntity::find_by_id("scope-1".to_string()).one(&db).await.unwrap().unwrap();
        assert_eq!(row.active_egress.as_deref(), Some("mihomo"));
        assert_eq!(row.state, "normal");
        assert_eq!(row.last_reason.as_deref(), Some("maintenance_end"));
        assert_eq!(row.version, 3);
    }

    #[test]
    fn scope_cidr_parser_accepts_networks_and_refuses_wildcards() {
        match parse_scope_prefix("10.99.7.0/24").unwrap() {
            ScopePrefix::V4(addr, len) => {
                assert_eq!(addr.to_string(), "10.99.7.0");
                assert_eq!(len, 24);
            }
            other => panic!("expected IPv4, got {other:?}"),
        }

        // /0 等于整个 IPv4 空间，落进 scope 表就等于吞掉默认 scope。
        assert!(parse_scope_prefix("0.0.0.0/0").is_err());
        assert!(parse_scope_prefix("10.0.0.0/33").is_err());
        assert!(parse_scope_prefix("10.9.9.9").is_err());
        // 主机位非零：LPM 表按位比较，写进去的前缀和用户以为的不是一回事。
        let err = parse_scope_prefix("10.99.7.5/24").unwrap_err();
        assert!(err.contains("10.99.7.0/24"), "error should suggest the network form: {err}");

        let (canonical, prefix) = canonical_scope_prefix(" 10.99.7.0/24 ").unwrap();
        assert_eq!(canonical, "10.99.7.0/24");
        match prefix {
            ScopePrefix::V4(addr, len) => {
                assert_eq!(addr, "10.99.7.0".parse::<Ipv4Addr>().unwrap());
                assert_eq!(len, 24);
            }
            other => panic!("expected IPv4, got {other:?}"),
        }
    }

    #[test]
    fn scope_cidr_parser_accepts_ipv6_members() {
        // 同一套规则搬到 v6：主机位必须为零、`/0` 拒绝、前缀长度放到 128。
        let err = parse_scope_prefix("fd00:0:0:1::5/64").unwrap_err();
        assert!(err.contains("fd00:0:0:1::/64"), "suggest the network form: {err}");
        let prefix = parse_scope_prefix("fd00:0:0:1::/64").unwrap();
        assert_eq!(prefix.canonical(), "fd00:0:0:1::/64");
        assert_eq!(prefix.prefixlen(), 64);
        assert_eq!(prefix.family(), "v6");
        assert!(parse_scope_prefix("::/0").is_err());
        assert!(parse_scope_prefix("fd00::/129").is_err());
        // 单主机成员：路径 A 里路由器只登记自己的 host /128，实测就写成这种形态。
        let host = parse_scope_prefix("2408:8256:1475:5ee4::220/128").unwrap();
        assert!(matches!(host, ScopePrefix::V6(_, 128)));
    }

    #[test]
    fn scope_cidr_overlap_is_range_based_not_string_based() {
        let lan = ScopePrefix::V4("10.99.0.0".parse().unwrap(), 16);
        let a = ScopePrefix::V4("10.99.7.0".parse().unwrap(), 24);
        let b = ScopePrefix::V4("10.99.9.0".parse().unwrap(), 24);
        assert!(lan.overlaps(a));
        assert!(!a.overlaps(b));

        let taken = vec![("10.99.7.0/24".to_string(), a)];
        assert_eq!(find_scope_overlap(lan, &taken).as_deref(), Some("10.99.7.0/24"));
        assert!(find_scope_overlap(b, &taken).is_none());

        // 跨家族永不重叠：v4 前缀和 v6 前缀在数据面是两张互不覆盖的表，
        // 把它们判成冲突等于「建 v6 scope 时被 v4 的 192.168.5.0/24 拦住」。
        let v6 = ScopePrefix::V6("fd00:0:0:1::".parse().unwrap(), 64);
        assert!(!v6.overlaps(a));
        assert!(!a.overlaps(v6));
        assert!(v6.overlaps(ScopePrefix::V6("fd00:0:0:1::5".parse().unwrap(), 128)));
    }

    fn probe_fixture() -> HealthProbe {
        HealthProbe {
            process_alive: true,
            mixed_port_ok: true,
            controller_ok: true,
            tun_present: true,
            ifindex: Some(186),
            dns_port_ok: true,
            proxy_ready: true,
            api_ready: true,
            checked_at: 1_795_000_000,
        }
    }

    #[test]
    fn probe_only_collects_signals_the_manifest_declares() {
        let raw = probe_fixture();
        let mihomo = apply_manifest_capabilities(
            landscape_apps::manifest::manifest(landscape_apps::AppId::Mihomo),
            raw,
        );
        assert!(mihomo.process_alive && mihomo.tun_present);
        assert!(mihomo.mixed_port_ok && mihomo.controller_ok && mihomo.dns_port_ok);
        assert!(mihomo.proxy_ready && mihomo.api_ready);
        assert_eq!(mihomo.ifindex, Some(186));

        // Tailscale 没有 TUN / 控制器 / DNS / 出口：未声明的能力必须落 false，
        // 这是「不适用」，不是「入口挂了」。否则界面上全是假异常。
        let ts = apply_manifest_capabilities(
            landscape_apps::manifest::manifest(landscape_apps::AppId::Tailscale),
            raw,
        );
        assert!(ts.process_alive);
        assert!(!ts.mixed_port_ok && !ts.controller_ok && !ts.proxy_ready && !ts.api_ready);
        assert!(!ts.dns_port_ok);
        assert!(!ts.tun_present);
        assert_eq!(ts.ifindex, None);
        assert_eq!(ts.checked_at, raw.checked_at);
    }

    #[test]
    fn probe_requires_real_node_behind_the_tunnel() {
        // 进程活着、mixed 在听、CONNECT 也回了 200，但节点表是空的：
        // 这正是 220 上 sing-box 的实际状态，旧判据把它报成 proxy_ready。
        assert!(!proxy_ready_decision(true, true, true, 0));
        assert!(!proxy_ready_decision(false, true, true, 3));
        assert!(!proxy_ready_decision(true, false, true, 3));
        assert!(!proxy_ready_decision(true, true, false, 3));
        assert!(proxy_ready_decision(true, true, true, 1));
    }

    #[test]
    fn tunnel_ready_needs_bytes_from_origin() {
        // 只有 CONNECT 的 200 不算：sing-box 拨号前就回 200，黑洞也是 200。
        assert!(!tunnel_carried_bytes("HTTP/1.1 200 Connection established", ""));
        // 直连规则放行的域名会让 CONNECT 和响应都成功，所以在探针侧换成了境外 IP；
        // 这条用例守住「必须真收到响应首行」。
        assert!(tunnel_carried_bytes(
            "HTTP/1.1 200 Connection established",
            "HTTP/1.1 301 Moved Permanently"
        ));
        assert!(!tunnel_carried_bytes("HTTP/1.1 502 Bad Gateway", "HTTP/1.1 502 Bad Gateway"));
    }

    #[test]
    fn probe_json_keeps_proxy_and_api_independent() {
        let mut p = probe_fixture();
        p.proxy_ready = false;
        let v = probe_json(p);
        assert_eq!(v["proxy_ready"], json!(false));
        assert_eq!(v["api_ready"], json!(true));
        assert_eq!(v["controller_ok"], json!(true));

        // 端口通不等于代理可用：这条正是旧快照只有 `mixed_port_ok` 时会漏掉的。
        let mut p = probe_fixture();
        p.mixed_port_ok = true;
        p.proxy_ready = false;
        p.api_ready = false;
        let v = probe_json(p);
        assert_eq!(v["mixed_port_ok"], json!(true));
        assert_eq!(v["proxy_ready"], json!(false));
        assert_eq!(v["api_ready"], json!(false));
    }

    #[test]
    fn probe_json_carries_ifindex_and_check_time() {
        let mut p = probe_fixture();
        p.tun_present = false;
        p.ifindex = None;
        let v = probe_json(p);
        assert_eq!(v["ifindex"], Value::Null);
        assert_eq!(v["tun_present"], json!(false));
        assert_eq!(v["checked_at"], json!(1_795_000_000));
    }

    /// `failover_event` 只建测试需要的列，实体列名保持一致。
    async fn event_test_db() -> DatabaseConnection {
        use sea_orm::{ConnectionTrait, Database};
        let db = Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            r#"
            CREATE TABLE failover_event (
                event_id TEXT PRIMARY KEY NOT NULL,
                scope_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                from_egress TEXT,
                to_egress TEXT,
                reason TEXT NOT NULL,
                actor TEXT NOT NULL,
                result TEXT NOT NULL,
                occurred_at INTEGER NOT NULL,
                completed_at INTEGER,
                duration_ms INTEGER,
                detail_json JSON NOT NULL
            );
            "#,
        )
        .await
        .unwrap();
        db
    }

    fn event_row(scope: &str, id: &str, occurred_at: i64) -> EventActive {
        EventActive {
            event_id: Set(id.to_string()),
            scope_id: Set(scope.to_string()),
            event_type: Set("auto_failover".to_string()),
            from_egress: Set(Some("mihomo".to_string())),
            to_egress: Set(Some("sing-box".to_string())),
            reason: Set("test".to_string()),
            actor: Set("system".to_string()),
            result: Set("success".to_string()),
            occurred_at: Set(occurred_at),
            completed_at: Set(Some(occurred_at + 10)),
            duration_ms: Set(Some(10)),
            detail_json: Set(json!({})),
        }
    }

    #[tokio::test]
    async fn prune_keeps_newest_rows_per_scope_only() {
        let db = event_test_db().await;
        for i in 0..5 {
            event_row("scope-a", &format!("a{i}"), 100 + i).insert(&db).await.unwrap();
        }
        // 边缘 scope 只有两条，不该被其它 scope 的清理连坐。
        for i in 0..2 {
            event_row("scope-b", &format!("b{i}"), 200 + i).insert(&db).await.unwrap();
        }

        let deleted = prune_failover_events(&db, 2).await.unwrap();
        assert_eq!(deleted, 3);

        let left: Vec<String> = EventEntity::find()
            .filter(EventColumn::ScopeId.eq("scope-a"))
            .order_by_desc(EventColumn::OccurredAt)
            .all(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.event_id)
            .collect();
        // 5 条留最新 2 条，且必须是按时间来的 a4、a3。
        assert_eq!(left, vec!["a4".to_string(), "a3".to_string()]);
        let scope_b = EventEntity::find()
            .filter(EventColumn::ScopeId.eq("scope-b"))
            .count(&db)
            .await
            .unwrap();
        assert_eq!(scope_b, 2);
    }

    #[tokio::test]
    async fn prune_is_noop_below_retention() {
        let db = event_test_db().await;
        event_row("scope-a", "a0", 100).insert(&db).await.unwrap();
        assert_eq!(prune_failover_events(&db, 2).await.unwrap(), 0);
    }
}
