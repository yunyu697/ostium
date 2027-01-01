//! 安全模式（safe mode）：把一次会重启的配置变更包成有期限的事务。
//!
//! 设计边界：
//! - 只有“应用配置版本”会进入安全模式；普通页面里即时生效的字段不走这条路径。
//! - 会话、基线、结论都落在 `LAND_HOME_PATH/safe-mode/`，目录 `0700`、文件 `0600`。
//! - 超时回滚不能依赖 Ostium 进程：应用前先启动独立 systemd transient unit 的看门狗，
//!   即使新配置把面板打挂，看门狗仍会在 60 秒后把基线写回并重启服务。
//! - 心跳只延长到 `max_expires_at`，不允许一个会话无限期挂着。

use std::fs;
use std::io::Write;
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{FromRef, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use landscape::sys_service::config_service::LandscapeConfigService;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::config::InitConfigError;
use landscape_common::database::error::DbError;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::system::config::{import_init_config_content, parse_and_validate_init_config};
use crate::system::config_revision::{create_snapshot, read_revision};

const DIR: &str = "safe-mode";
const SESSION_FILE: &str = "session.json";
const OUTCOME_FILE: &str = "outcome.json";
const CONFIRM_SECONDS: u64 = 60;
const MAX_SECONDS: u64 = 1800;
const SERVICE: &str = "ostium.service";
static SEQ: AtomicU64 = AtomicU64::new(0);
static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct SafeModeSession {
    pub id: String,
    /// `armed` = 已开启但还没应用；`applied` = 已应用、等待确认。
    pub state: String,
    pub started_at: u64,
    pub expires_at: u64,
    pub max_expires_at: u64,
    pub heartbeat_at: u64,
    /// 本次会话实际应用到的配置版本；`null` = 会话刚建立、还没应用。
    pub applied_revision: Option<String>,
    /// 应用前自动备份的版本；`null` = 没有备份（即还没应用过，不是备份丢了）。
    pub backup_revision: Option<String>,
    pub baseline_sha256: String,
    pub last_error: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct SafeModeOutcome {
    /// `confirmed`、`rolled_back`、`cancelled`
    pub state: String,
    pub at: u64,
    pub reason: String,
    pub revision: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SafeModeStatus {
    pub active: bool,
    /// 进行中的安全模式会话；`null` = **没有进行中的会话**（不是「会话已结束」：
    /// 已结束的读法在 `outcome` 里，两者互不替代）。
    pub session: Option<SafeModeSession>,
    pub seconds_left: u64,
    pub now: u64,
    /// 最近一次会话的结果；`null` = 从来没跑过安全模式。
    pub outcome: Option<SafeModeOutcome>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SafeModeApplyResult {
    pub session_id: String,
    pub restart_requested: bool,
    pub expires_at: u64,
    pub backup_revision: Option<String>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct SafeModeApplyRequest {
    pub revision_id: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct SafeModeSessionRequest {
    pub session_id: String,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn safe_dir(home: &FsPath) -> PathBuf {
    home.join(DIR)
}

fn session_path(home: &FsPath) -> PathBuf {
    safe_dir(home).join(SESSION_FILE)
}

fn outcome_path(home: &FsPath) -> PathBuf {
    safe_dir(home).join(OUTCOME_FILE)
}

fn baseline_path(home: &FsPath, id: &str) -> Result<PathBuf, LandscapeApiError> {
    if id.is_empty()
        || id.len() > 96
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话号不合法".into()));
    }
    Ok(safe_dir(home).join(format!("{id}.toml")))
}

fn new_session_id() -> String {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    format!("{millis}-{:04}", SEQ.fetch_add(1, Ordering::Relaxed))
}

fn sha256_hex(content: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(content.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(unix)]
fn restrict_mode(path: &FsPath, mode: u32) -> Result<(), LandscapeApiError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(DbError::from)?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_mode(_path: &FsPath, _mode: u32) -> Result<(), LandscapeApiError> {
    Ok(())
}

fn ensure_dir(home: &FsPath) -> Result<PathBuf, LandscapeApiError> {
    let dir = safe_dir(home);
    fs::create_dir_all(&dir).map_err(DbError::from)?;
    restrict_mode(&dir, 0o700)?;
    Ok(dir)
}

fn write_private(path: &FsPath, content: &str) -> Result<(), LandscapeApiError> {
    let dir = path
        .parent()
        .ok_or_else(|| LandscapeApiError::SafeModeConflict("安全模式文件没有父目录".into()))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(DbError::from)?;
    temp.write_all(content.as_bytes()).map_err(DbError::from)?;
    temp.as_file().sync_all().map_err(DbError::from)?;
    temp.persist(path).map_err(|error| DbError::from(error.error))?;
    restrict_mode(path, 0o600)?;
    Ok(())
}

fn load_session(home: &FsPath) -> Option<SafeModeSession> {
    fs::read_to_string(session_path(home)).ok().and_then(|raw| serde_json::from_str(&raw).ok())
}

fn save_session(home: &FsPath, session: &SafeModeSession) -> Result<(), LandscapeApiError> {
    ensure_dir(home)?;
    let raw = serde_json::to_string_pretty(session).map_err(LandscapeApiError::JsonError)?;
    write_private(&session_path(home), &raw)
}

fn load_outcome(home: &FsPath) -> Option<SafeModeOutcome> {
    fs::read_to_string(outcome_path(home)).ok().and_then(|raw| serde_json::from_str(&raw).ok())
}

fn save_outcome(
    home: &FsPath,
    state: &str,
    reason: &str,
    revision: Option<&str>,
) -> Result<(), LandscapeApiError> {
    ensure_dir(home)?;
    let outcome = SafeModeOutcome {
        state: state.to_string(),
        at: now_secs(),
        reason: reason.to_string(),
        revision: revision.map(|value| value.to_string()),
    };
    let raw = serde_json::to_string_pretty(&outcome).map_err(LandscapeApiError::JsonError)?;
    write_private(&outcome_path(home), &raw)
}

fn clear_session(home: &FsPath) {
    let _ = fs::remove_file(session_path(home));
}

fn is_expired_at(session: &SafeModeSession, now: u64) -> bool {
    session.expires_at <= now
}

fn is_expired(session: &SafeModeSession) -> bool {
    is_expired_at(session, now_secs())
}

/// 确认接口的门槛（AGENTS §11 硬句 R-85bd004c）：会话号要对得上，且 `expires_at` 没过；
/// 到点即拒，不再看心跳。
fn confirm_gate(
    session: &SafeModeSession,
    payload_id: &str,
    now: u64,
) -> Result<(), LandscapeApiError> {
    if session.id != payload_id {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话号不匹配".into()));
    }
    if is_expired_at(session, now) {
        return Err(LandscapeApiError::SafeModeConflict("安全模式已超时，不能确认保留".into()));
    }
    Ok(())
}

/// 心跳把确认时限续到「现在 + 60 秒」，但不得超过开启后的 30 分钟上限
/// （AGENTS §11 硬句 R-85bd004c）。
fn extend_heartbeat(session: &mut SafeModeSession, now: u64) {
    session.heartbeat_at = now;
    session.expires_at = (now + CONFIRM_SECONDS).min(session.max_expires_at);
}

fn status_snapshot(home: &FsPath) -> SafeModeStatus {
    let now = now_secs();
    let session = load_session(home);
    let seconds_left =
        session.as_ref().map(|value| value.expires_at.saturating_sub(now)).unwrap_or(0);
    let active =
        session.as_ref().is_some_and(|value| matches!(value.state.as_str(), "armed" | "applied"))
            && seconds_left > 0;
    SafeModeStatus {
        active,
        session,
        seconds_left,
        now,
        outcome: load_outcome(home),
    }
}

async fn start_session(
    config: &LandscapeConfigService,
    home: &FsPath,
) -> Result<SafeModeSession, LandscapeApiError> {
    if let Some(existing) = load_session(home)
        && matches!(existing.state.as_str(), "armed" | "applied")
        && !is_expired(&existing)
    {
        return Err(LandscapeApiError::SafeModeConflict("已有一个安全模式会话在进行中".into()));
    }

    let init = config.export_init_config().await?;
    let content = toml::to_string(&init).map_err(InitConfigError::ExportSerialization)?;
    // 基线必须自身可导入，否则超时回滚会写出坏文件。
    parse_and_validate_init_config(&content)?;

    let dir = ensure_dir(home)?;
    let id = new_session_id();
    let baseline = baseline_path(home, &id)?;
    write_private(&baseline, &content)?;
    let _ = fs::remove_file(outcome_path(home));

    let now = now_secs();
    let session = SafeModeSession {
        id,
        state: "armed".into(),
        started_at: now,
        expires_at: now + CONFIRM_SECONDS,
        max_expires_at: now + MAX_SECONDS,
        heartbeat_at: now,
        applied_revision: None,
        backup_revision: None,
        baseline_sha256: sha256_hex(&content),
        last_error: String::new(),
    };
    save_session(home, &session)?;
    tracing::info!("safe mode armed: id={} dir={}", session.id, dir.to_string_lossy());
    Ok(session)
}

/// 开始一次即时生效网络写入的 commit-confirm 事务。
/// 只留基线并占住会话（armed）；真正写入在调用方执行，成功后必须
/// `arm_network_rollback`，失败则 `cancel_network_change`。
pub async fn begin_network_change(
    config: &LandscapeConfigService,
    home: &FsPath,
) -> Result<SafeModeSession, LandscapeApiError> {
    let _guard = LOCK.lock().await;
    start_session(config, home).await
}

fn mark_network_applied(
    home: &FsPath,
    session: &mut SafeModeSession,
    label: &str,
) -> Result<(), LandscapeApiError> {
    let now = now_secs();
    session.state = "applied".into();
    session.applied_revision = Some(label.to_string());
    extend_heartbeat(session, now);
    if let Err(error) = save_session(home, session) {
        let _ = rollback_to_baseline(home, session, "state write failed");
        return Err(error);
    }
    Ok(())
}

/// 网络写入已经生效：切换为 applied 并启动独立看门狗。
/// 若 expires_at 前没有确认，看门狗会写回基线并重启 Ostium。
pub fn arm_network_rollback(
    home: &FsPath,
    session: &mut SafeModeSession,
    label: &str,
) -> Result<(), LandscapeApiError> {
    ensure_restartable()?;
    mark_network_applied(home, session, label)?;
    if let Err(error) = spawn_watchdog(home, session) {
        let _ = rollback_to_baseline(home, session, "watchdog spawn failed");
        let _ = spawn_restart(home, &session.id, 1);
        return Err(LandscapeApiError::SafeMode(format!(
            "无法启动网络写操作看门狗，已回滚：{error}"
        )));
    }
    Ok(())
}

/// 写入失败且尚无副作用：撤掉会话与基线，不触发重启。
pub fn cancel_network_change(home: &FsPath, session: &SafeModeSession) {
    clear_session(home);
    if let Ok(baseline) = baseline_path(home, &session.id) {
        let _ = fs::remove_file(baseline);
    }
}

/// 网络平面写入口盘点表：`guard` 由中间件统一接入本文件的 commit-confirm；
/// `handler` 由 handler 自己逐操作判定后接入（中间件不再重复包一层）；
/// `exempt` 必须写明不接入理由（由 `scripts/check_network_write_guard.py` 机核）。
pub const NETWORK_WRITE_GUARD_MANIFEST: &str =
    include_str!("../../../docs/design/audit-2026-12-30-r2/network-write-guard.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NetworkWriteDisposition {
    /// 中间件整段接入 commit-confirm
    Guard,
    /// handler 内部逐操作判定后接入，中间件放行（如 `/interfaces` 域）
    Handler,
    /// 不接入，note 写明理由
    Exempt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NetworkWriteRule {
    disposition: NetworkWriteDisposition,
    method: &'static str,
    path: &'static str,
}

fn network_write_rules() -> &'static [NetworkWriteRule] {
    static RULES: Lazy<Vec<NetworkWriteRule>> = Lazy::new(|| {
        NETWORK_WRITE_GUARD_MANIFEST
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let cols: Vec<&'static str> = line.split('\t').collect();
                assert_eq!(
                    cols.len(),
                    4,
                    "network-write-guard.tsv 每行必须是 mode/method/path/note 四列：{line}"
                );
                let disposition = match cols[0] {
                    "guard" => NetworkWriteDisposition::Guard,
                    "handler" => NetworkWriteDisposition::Handler,
                    "exempt" => NetworkWriteDisposition::Exempt,
                    other => panic!("network-write-guard.tsv mode 非法：{other}"),
                };
                assert!(!cols[1].is_empty(), "network-write-guard.tsv method 为空：{line}");
                assert!(!cols[2].is_empty(), "network-write-guard.tsv path 为空：{line}");
                assert!(!cols[3].is_empty(), "network-write-guard.tsv note 为空：{line}");
                NetworkWriteRule { disposition, method: cols[1], path: cols[2] }
            })
            .collect()
    });
    &RULES
}

fn manifest_path_matches(pattern: &str, actual: &str) -> bool {
    let pattern_segs: Vec<&str> = pattern.trim_matches('/').split('/').collect();
    let actual_segs: Vec<&str> = actual.trim_matches('/').split('/').collect();
    if pattern_segs.len() != actual_segs.len() {
        return false;
    }
    pattern_segs.iter().zip(actual_segs.iter()).all(|(pattern, actual)| {
        if pattern.starts_with('{') && pattern.ends_with('}') {
            !actual.is_empty()
        } else {
            pattern == actual
        }
    })
}

fn lookup_network_write_rule(method: &str, path: &str) -> Option<NetworkWriteRule> {
    network_write_rules()
        .iter()
        .find(|rule| {
            rule.method.eq_ignore_ascii_case(method) && manifest_path_matches(rule.path, path)
        })
        .copied()
}

/// 挂在网络平面域路由上的写入口守卫；每个域用自己的前缀拼出完整 API 路径，
/// 再去盘点表里查是 guard 还是 exempt。未登记的路径按原样放行（盘点表闸会红）。
#[derive(Clone)]
pub struct NetworkWriteGuard {
    app: LandscapeApp,
    prefix: &'static str,
}

impl NetworkWriteGuard {
    pub fn new(app: LandscapeApp, prefix: &'static str) -> Self {
        Self { app, prefix }
    }
}

pub async fn network_write_guard(
    State(guard): State<NetworkWriteGuard>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().as_str().to_ascii_uppercase();
    let relative = request.uri().path();
    let full_path = if relative == "/" {
        guard.prefix.to_string()
    } else {
        format!("{}{}", guard.prefix, relative)
    };
    let Some(rule) = lookup_network_write_rule(&method, &full_path) else {
        return next.run(request).await;
    };
    // handler 口径由 handler 自己判定并接入，中间件不重复包一层（同一请求会挂两份事务）。
    if matches!(
        rule.disposition,
        NetworkWriteDisposition::Exempt | NetworkWriteDisposition::Handler
    ) {
        return next.run(request).await;
    }

    let config: LandscapeConfigService = FromRef::from_ref(&guard.app);
    let home = &guard.app.home_path;
    let mut session = match begin_network_change(&config, home).await {
        Ok(session) => session,
        Err(error) => return error.into_response(),
    };

    let response = next.run(request).await;
    if response.status().is_success() {
        let label = format!("network:{method} {full_path}");
        if let Err(error) = arm_network_rollback(home, &mut session, &label) {
            return error.into_response();
        }
    } else {
        cancel_network_change(home, &session);
    }
    response
}

fn write_init(home: &FsPath, content: &str) -> Result<(), LandscapeApiError> {
    parse_and_validate_init_config(content)?;
    let init_path = home.join(landscape_common::INIT_FILE_NAME);
    let mut temp = tempfile::NamedTempFile::new_in(home).map_err(DbError::from)?;
    temp.write_all(content.as_bytes()).map_err(DbError::from)?;
    temp.as_file().sync_all().map_err(DbError::from)?;
    temp.persist(&init_path).map_err(|error| DbError::from(error.error))?;
    restrict_mode(&init_path, 0o600)?;
    for lock_name in [
        landscape_common::OSTIUM_INIT_LOCK_FILE_NAME,
        landscape_common::LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME,
    ] {
        match fs::remove_file(home.join(lock_name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(DbError::from(error).into()),
        }
    }
    Ok(())
}

fn rollback_to_baseline(
    home: &FsPath,
    session: &SafeModeSession,
    reason: &str,
) -> Result<(), LandscapeApiError> {
    let baseline = baseline_path(home, &session.id)?;
    let content = fs::read_to_string(&baseline)
        .map_err(|error| LandscapeApiError::SafeMode(format!("读取安全模式基线失败：{error}")))?;
    write_init(home, &content)?;
    save_outcome(home, "rolled_back", reason, session.applied_revision.as_deref())?;
    clear_session(home);
    Ok(())
}

fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn watchdog_script_path(home: &FsPath, id: &str) -> PathBuf {
    safe_dir(home).join(format!("watchdog-{id}.sh"))
}

fn restart_script_path(home: &FsPath, id: &str) -> PathBuf {
    safe_dir(home).join(format!("restart-{id}.sh"))
}

fn write_watchdog_script(
    home: &FsPath,
    session: &SafeModeSession,
) -> Result<PathBuf, LandscapeApiError> {
    let dir = ensure_dir(home)?;
    let script = watchdog_script_path(home, &session.id);
    let log = dir.join(format!("watchdog-{}.log", session.id));
    let baseline = baseline_path(home, &session.id)?;
    let init = home.join(landscape_common::INIT_FILE_NAME);
    let lock_new = home.join(landscape_common::OSTIUM_INIT_LOCK_FILE_NAME);
    let lock_old = home.join(landscape_common::LEGACY_LANDSCAPE_INIT_LOCK_FILE_NAME);
    let session_path = session_path(home);
    let outcome = outcome_path(home);
    let lockdir = dir.join(format!("watchdog-{}.lock", session.id));
    let body = format!(
        r#"#!/bin/sh
set -u
ID={id_q}
SESSION={session_q}
OUTCOME={outcome_q}
BASELINE={baseline_q}
INIT={init_q}
LOCK_NEW={lock_new_q}
LOCK_OLD={lock_old_q}
SERVICE={service_q}
LOCKDIR={lockdir_q}
LOG={log_q}
exec >>"$LOG" 2>&1
# 同一个会话只允许一个看门狗；重复启动（例如进程重启后的 resume）直接退出。
if ! mkdir "$LOCKDIR" 2>/dev/null; then
  exit 0
fi
trap 'rmdir "$LOCKDIR" 2>/dev/null || true' EXIT
echo "$(date +%s) watchdog start $ID"
while :; do
  [ -f "$SESSION" ] || exit 0
  state="$(sed -n 's/.*"state": *"\([^"]*\)".*/\1/p' "$SESSION" | head -n1)"
  [ "$state" = "applied" ] || exit 0
  expires="$(sed -n 's/.*"expires_at": *\([0-9]*\).*/\1/p' "$SESSION" | head -n1)"
  now="$(date +%s)"
  if [ -n "$expires" ] && [ "$now" -ge "$expires" ]; then
    echo "$now rollback $ID: heartbeat timeout"
    cp "$BASELINE" "$INIT.next" || exit 1
    chmod 600 "$INIT.next" || exit 1
    mv -f "$INIT.next" "$INIT" || exit 1
    rm -f "$LOCK_NEW" "$LOCK_OLD"
    rev="$(sed -n 's/.*"applied_revision": *"\([^"]*\)".*/\1/p' "$SESSION" | head -n1)"
    rev_json=""
    [ -n "$rev" ] && rev_json=",\"revision\":\"$rev\""
    printf '{{"state":"rolled_back","at":%s,"reason":"heartbeat timeout"%s}}\n' "$now" "$rev_json" > "$OUTCOME.tmp" || exit 1
    mv -f "$OUTCOME.tmp" "$OUTCOME" || exit 1
    rm -f "$SESSION"
    systemctl restart "$SERVICE" >/dev/null 2>&1 || true
    exit 0
  fi
  sleep 2
done
"#,
        id_q = sh_quote(&session.id),
        session_q = sh_quote(&session_path.to_string_lossy()),
        outcome_q = sh_quote(&outcome.to_string_lossy()),
        baseline_q = sh_quote(&baseline.to_string_lossy()),
        init_q = sh_quote(&init.to_string_lossy()),
        lock_new_q = sh_quote(&lock_new.to_string_lossy()),
        lock_old_q = sh_quote(&lock_old.to_string_lossy()),
        service_q = sh_quote(SERVICE),
        lockdir_q = sh_quote(&lockdir.to_string_lossy()),
        log_q = sh_quote(&log.to_string_lossy()),
    );
    write_private(&script, &body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script, fs::Permissions::from_mode(0o700));
    }
    Ok(script)
}

fn write_restart_script(home: &FsPath, id: &str, delay: u64) -> Result<PathBuf, LandscapeApiError> {
    let dir = ensure_dir(home)?;
    let script = restart_script_path(home, id);
    let log = dir.join(format!("restart-{id}.log"));
    let body = format!(
        r#"#!/bin/sh
set -u
exec >>{log_q} 2>&1
sleep {delay}
echo "$(date +%s) restart requested by safe mode {id}"
systemctl restart {service_q} || true
"#,
        log_q = sh_quote(&log.to_string_lossy()),
        delay = delay,
        id = id,
        service_q = sh_quote(SERVICE),
    );
    write_private(&script, &body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script, fs::Permissions::from_mode(0o700));
    }
    Ok(script)
}

#[cfg(unix)]
fn transient_unit_args(unit_prefix: &str, id: &str, script: &FsPath) -> Vec<String> {
    vec![
        "--unit".into(),
        format!("{unit_prefix}-{id}"),
        "--collect".into(),
        // 这些单元要跑几十秒到几十分钟，必须异步排队：systemd-run 默认会等
        // oneshot 结束，而它自己又在 ostium.service 的 cgroup 里，等待会让
        // 重启停服务时连调用者一起卡住（实测 deactivating 40 秒以上）。
        "--no-block".into(),
        "--property=Type=oneshot".into(),
        "--property=StandardOutput=null".into(),
        "--property=StandardError=null".into(),
        "/bin/sh".into(),
        script.to_string_lossy().into_owned(),
    ]
}

#[cfg(unix)]
fn spawn_detached(unit_prefix: &str, id: &str, script: &FsPath) -> Result<(), String> {
    use std::process::{Command, Stdio};

    // 必须脱离 ostium.service 的 cgroup：脚本会重启它所属的服务，
    // 留在同一个 cgroup 会在 restart 时被一起杀掉。
    let args = transient_unit_args(unit_prefix, id, script);
    let out = Command::new("systemd-run")
        .args(&args)
        .output()
        .map_err(|error| format!("启动 systemd 单元失败：{error}"))?;
    if out.status.success() {
        return Ok(());
    }
    Command::new("setsid")
        .arg("/bin/sh")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("启动独立脚本失败：{error}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn spawn_detached(_unit_prefix: &str, _id: &str, _script: &FsPath) -> Result<(), String> {
    Err("安全模式自动重启只在 Linux 设备上可用".into())
}

fn spawn_watchdog(home: &FsPath, session: &SafeModeSession) -> Result<(), String> {
    let script = write_watchdog_script(home, session).map_err(|error| error.to_string())?;
    spawn_detached("ostium-safe-watch", &session.id, &script)
}

fn spawn_restart(home: &FsPath, id: &str, delay: u64) -> Result<(), String> {
    let script = write_restart_script(home, id, delay).map_err(|error| error.to_string())?;
    spawn_detached("ostium-safe-restart", id, &script)
}

/// 服务启动后调用：如果上一次安全模式应用后面板重启过，看门狗可能已经
/// 在独立单元里跑着；再用 mkdir 锁兜底，重复启动的那个会直接退出。
pub fn resume_on_start(home: &FsPath) {
    let Some(session) = load_session(home) else {
        return;
    };
    if session.state != "applied" {
        return;
    }
    if let Err(error) = spawn_watchdog(home, &session) {
        tracing::warn!("safe mode watchdog resume failed: {error}");
    }
}

fn ensure_restartable() -> Result<(), LandscapeApiError> {
    if cfg!(unix) {
        Ok(())
    } else {
        Err(LandscapeApiError::SafeMode("安全模式自动回滚只在 Linux 设备上可用".into()))
    }
}

#[utoipa::path(
    get,
    path = "/safe-mode",
    tag = "System Config",
    operation_id = "get_safe_mode",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SafeModeStatus>)))
)]
async fn get_safe_mode(State(state): State<LandscapeApp>) -> LandscapeApiResult<SafeModeStatus> {
    LandscapeApiResp::success(status_snapshot(&state.home_path))
}

#[utoipa::path(
    post,
    path = "/safe-mode/start",
    tag = "System Config",
    operation_id = "start_safe_mode",
    responses(
        (status = 200, description = "Success", body = inline(CommonApiResp<SafeModeStatus>)),
        (status = 409, description = "Session already active")
    )
)]
async fn start_safe_mode(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
) -> LandscapeApiResult<SafeModeStatus> {
    let _guard = LOCK.lock().await;
    start_session(&config, &state.home_path).await?;
    LandscapeApiResp::success(status_snapshot(&state.home_path))
}

#[utoipa::path(
    post,
    path = "/safe-mode/heartbeat",
    tag = "System Config",
    operation_id = "heartbeat_safe_mode",
    request_body = SafeModeSessionRequest,
    responses(
        (status = 200, description = "Success", body = inline(CommonApiResp<SafeModeStatus>)),
        (status = 409, description = "Session expired or missing")
    )
)]
async fn heartbeat_safe_mode(
    State(state): State<LandscapeApp>,
    axum::Json(payload): axum::Json<SafeModeSessionRequest>,
) -> LandscapeApiResult<SafeModeStatus> {
    let _guard = LOCK.lock().await;
    let home = &state.home_path;
    let Some(mut session) = load_session(home) else {
        return Err(LandscapeApiError::SafeModeConflict("没有安全模式会话".into()));
    };
    if session.id != payload.session_id {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话号不匹配".into()));
    }
    if session.state != "applied" && session.state != "armed" {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话已结束".into()));
    }
    if is_expired(&session) {
        return Err(LandscapeApiError::SafeModeConflict("安全模式已超时，正在回滚".into()));
    }
    let now = now_secs();
    extend_heartbeat(&mut session, now);
    save_session(home, &session)?;
    LandscapeApiResp::success(status_snapshot(home))
}

#[utoipa::path(
    post,
    path = "/safe-mode/apply",
    tag = "System Config",
    operation_id = "apply_safe_mode",
    request_body = SafeModeApplyRequest,
    responses(
        (status = 200, description = "Applied; restart scheduled", body = inline(CommonApiResp<SafeModeApplyResult>)),
        (status = 400, description = "Revision invalid"),
        (status = 404, description = "Revision not found"),
        (status = 409, description = "Session conflict")
    )
)]
async fn apply_safe_mode(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    axum::Json(payload): axum::Json<SafeModeApplyRequest>,
) -> LandscapeApiResult<SafeModeApplyResult> {
    ensure_restartable()?;
    let _guard = LOCK.lock().await;
    let home = &state.home_path;

    // 先校验目标版本，再碰会话：坏版本必须在任何会话/基线落盘前拒绝。
    let (meta, content) = read_revision(home, &payload.revision_id)?;
    parse_and_validate_init_config(&content)?;

    let mut session = match load_session(home) {
        None => start_session(&config, home).await?,
        Some(session) if session.state == "armed" && is_expired(&session) => {
            // 过期但没应用的 armed 会话没有副作用，直接开启新会话。
            start_session(&config, home).await?
        }
        Some(session) => session,
    };
    if session.state == "applied" {
        // 幂等：同一个版本再次点击只续期，不重复写配置。
        if session.applied_revision.as_deref() == Some(payload.revision_id.as_str())
            && !is_expired(&session)
        {
            let now = now_secs();
            extend_heartbeat(&mut session, now);
            save_session(home, &session)?;
            return LandscapeApiResp::success(SafeModeApplyResult {
                session_id: session.id,
                restart_requested: false,
                expires_at: session.expires_at,
                backup_revision: session.backup_revision,
            });
        }
        return Err(LandscapeApiError::SafeModeConflict("上一次安全模式变更还在等待确认".into()));
    }
    if session.state != "armed" || is_expired(&session) {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话已过期，请重新开始".into()));
    }

    let backup = create_snapshot(&config, home, &format!("pre-safe-mode {}", session.id)).await?;
    import_init_config_content(home, &content, false).await?;

    let now = now_secs();
    session.state = "applied".into();
    session.applied_revision = Some(meta.id.clone());
    session.backup_revision = Some(backup.id.clone());
    extend_heartbeat(&mut session, now);
    if let Err(error) = save_session(home, &session) {
        // 配置已经写上去了，状态写不下就立刻回滚，别留一个没人管的变更。
        let _ = rollback_to_baseline(home, &session, "state write failed");
        return Err(error);
    }

    if let Err(error) = spawn_watchdog(home, &session) {
        let _ = rollback_to_baseline(home, &session, "watchdog spawn failed");
        return Err(LandscapeApiError::SafeMode(format!(
            "无法启动安全模式看门狗，已回滚：{error}"
        )));
    }

    let mut restart_requested = true;
    let mut last_error = String::new();
    if let Err(error) = spawn_restart(home, &session.id, 2) {
        restart_requested = false;
        last_error = error;
    }
    session.last_error = last_error;
    save_session(home, &session)?;

    LandscapeApiResp::success(SafeModeApplyResult {
        session_id: session.id,
        restart_requested,
        expires_at: session.expires_at,
        backup_revision: session.backup_revision,
    })
}

#[utoipa::path(
    post,
    path = "/safe-mode/confirm",
    tag = "System Config",
    operation_id = "confirm_safe_mode",
    request_body = SafeModeSessionRequest,
    responses(
        (status = 200, description = "Confirmed", body = inline(CommonApiResp<SafeModeStatus>)),
        (status = 404, description = "Session not found"),
        (status = 409, description = "Session expired")
    )
)]
async fn confirm_safe_mode(
    State(state): State<LandscapeApp>,
    State(config): State<LandscapeConfigService>,
    axum::Json(payload): axum::Json<SafeModeSessionRequest>,
) -> LandscapeApiResult<SafeModeStatus> {
    let _guard = LOCK.lock().await;
    let home = &state.home_path;
    let Some(session) = load_session(home) else {
        return Err(LandscapeApiError::SafeModeConflict("没有安全模式会话".into()));
    };
    confirm_gate(&session, &payload.session_id, now_secs())?;
    if session.state == "applied" {
        let _ =
            create_snapshot(&config, home, &format!("safe-mode {} confirmed", session.id)).await;
    }
    let reason = if session.state == "applied" { "user confirmed" } else { "user cancelled" };
    save_outcome(
        home,
        if session.state == "applied" { "confirmed" } else { "cancelled" },
        reason,
        session.applied_revision.as_deref(),
    )?;
    clear_session(home);
    LandscapeApiResp::success(status_snapshot(home))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RollbackAction {
    RestoreBaseline,
    CancelArmed,
}

fn rollback_action(state: &str) -> RollbackAction {
    if state == "applied" { RollbackAction::RestoreBaseline } else { RollbackAction::CancelArmed }
}

#[utoipa::path(
    post,
    path = "/safe-mode/rollback",
    tag = "System Config",
    operation_id = "rollback_safe_mode",
    request_body = SafeModeSessionRequest,
    responses(
        (status = 200, description = "Rolled back; restart scheduled", body = inline(CommonApiResp<SafeModeStatus>)),
        (status = 404, description = "Session not found"),
        (status = 409, description = "Session conflict")
    )
)]
async fn rollback_safe_mode(
    State(state): State<LandscapeApp>,
    axum::Json(payload): axum::Json<SafeModeSessionRequest>,
) -> LandscapeApiResult<SafeModeStatus> {
    ensure_restartable()?;
    let _guard = LOCK.lock().await;
    let home = &state.home_path;
    let Some(session) = load_session(home) else {
        return Err(LandscapeApiError::SafeModeConflict("没有安全模式会话".into()));
    };
    if session.id != payload.session_id {
        return Err(LandscapeApiError::SafeModeConflict("安全模式会话号不匹配".into()));
    }

    match rollback_action(&session.state) {
        RollbackAction::RestoreBaseline => {
            rollback_to_baseline(home, &session, "user rolled back")?;
            if let Err(error) = spawn_restart(home, &session.id, 2) {
                return Err(LandscapeApiError::SafeMode(format!(
                    "回滚已写入，但重启失败：{error}"
                )));
            }
        }
        RollbackAction::CancelArmed => {
            save_outcome(
                home,
                "cancelled",
                "user cancelled before applying",
                session.applied_revision.as_deref(),
            )?;
            clear_session(home);
        }
    }
    LandscapeApiResp::success(status_snapshot(home))
}

pub fn get_safe_mode_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_safe_mode, start_safe_mode))
        .routes(routes!(heartbeat_safe_mode))
        .routes(routes!(apply_safe_mode))
        .routes(routes!(confirm_safe_mode))
        .routes(routes!(rollback_safe_mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = include_str!("safe_mode.rs");

    fn function_body(name: &str) -> &'static str {
        let marker = format!("fn {name}(");
        let start = SOURCE.find(&marker).expect("function must exist");
        let rest = &SOURCE[start..];
        let open = rest.find('{').expect("function body must open");
        let mut depth = 0usize;
        for (offset, ch) in rest[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &rest[..open + offset + 1];
                    }
                }
                _ => {}
            }
        }
        panic!("function body must close");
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

    fn session_for_test() -> SafeModeSession {
        let now = now_secs();
        SafeModeSession {
            id: "test-0001".into(),
            state: "applied".into(),
            started_at: now,
            expires_at: now + 60,
            max_expires_at: now + 1800,
            heartbeat_at: now,
            applied_revision: Some("rev-1".into()),
            backup_revision: Some("rev-0".into()),
            baseline_sha256: sha256_hex("version = '1'\n"),
            last_error: String::new(),
        }
    }

    #[test]
    fn session_roundtrip_uses_private_files() {
        let dir = tempfile::tempdir().unwrap();
        let session = session_for_test();
        save_session(dir.path(), &session).unwrap();
        assert!(session_path(dir.path()).is_file());
        let loaded = load_session(dir.path()).unwrap();
        assert_eq!(loaded.id, session.id);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = fs::metadata(safe_dir(dir.path())).unwrap().permissions().mode() & 0o777;
            let file_mode =
                fs::metadata(session_path(dir.path())).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }
    }

    /// AGENTS §11 硬句 R-85bd004c：心跳续到「现在 + 60 秒」，封顶 30 分钟；到点即过期。
    #[test]
    fn heartbeat_extension_is_capped() {
        let now = 1_000_000;
        let mut session = session_for_test();
        session.max_expires_at = now + MAX_SECONDS;
        session.expires_at = now + 10;
        extend_heartbeat(&mut session, now);
        assert_eq!(session.heartbeat_at, now);
        assert_eq!(session.expires_at, now + CONFIRM_SECONDS);
        assert!(!is_expired_at(&session, now + CONFIRM_SECONDS - 1));
        assert!(is_expired_at(&session, now + CONFIRM_SECONDS));

        session.max_expires_at = now + 30;
        extend_heartbeat(&mut session, now);
        assert_eq!(session.expires_at, now + 30);
    }

    /// AGENTS §11 硬句 R-85bd004c：基线落 `safe-mode/<id>.toml`；到点后确认接口直接拒。
    #[test]
    fn baseline_path_and_expired_confirmation_are_pinned() {
        let dir = tempfile::tempdir().unwrap();
        let baseline = baseline_path(dir.path(), "test-0001").unwrap();
        assert_eq!(safe_dir(dir.path()), dir.path().join("safe-mode"));
        assert_eq!(baseline, dir.path().join("safe-mode").join("test-0001.toml"));
        assert_eq!(baseline.parent().unwrap(), safe_dir(dir.path()));

        let now = now_secs();
        let mut session = session_for_test();
        session.expires_at = now;
        let err = confirm_gate(&session, &session.id, now).unwrap_err();
        assert!(err.to_string().contains("超时"), "{err}");
        let err = confirm_gate(&session, "other-id", now - 1).unwrap_err();
        assert!(err.to_string().contains("会话号不匹配"), "{err}");
        assert!(confirm_gate(&session, &session.id, now - 1).is_ok());

        // 确认接口先过这道门槛，再碰快照与 outcome。
        assert_order(
            function_body("confirm_safe_mode"),
            &[
                "load_session(home)",
                "confirm_gate(&session, &payload.session_id, now_secs())",
                "create_snapshot",
                "save_outcome(",
            ],
        );
    }

    /// AGENTS §11 硬句 R-44635a03：apply 与启动恢复都走独立 systemd transient unit 起看门狗；
    /// 同一会话第二个实例因锁目录直接退出由 `watchdog_lock_dir_is_exclusive` 实测。
    #[cfg(unix)]
    #[test]
    fn watchdog_spawns_in_transient_unit_and_resumes_on_start() {
        let script = std::path::Path::new("/var/lib/ostium/safe-mode/watchdog-test-0001.sh");
        let args = transient_unit_args("ostium-safe-watch", "test-0001", script);
        assert_eq!(args[0], "--unit");
        assert_eq!(args[1], "ostium-safe-watch-test-0001");
        assert!(args.contains(&"--collect".to_string()));
        assert!(args.contains(&"--no-block".to_string()));
        assert!(args.contains(&"--property=Type=oneshot".to_string()));
        assert_eq!(args[args.len() - 2], "/bin/sh");
        assert!(args.last().unwrap().ends_with("watchdog-test-0001.sh"));

        assert_order(
            function_body("spawn_detached"),
            &["transient_unit_args(unit_prefix, id, script)", "Command::new(\"systemd-run\")"],
        );
        assert_order(
            function_body("apply_safe_mode"),
            &[
                "load_session(home)",
                "create_snapshot",
                "import_init_config_content",
                "save_session(home, &session)",
                "spawn_watchdog(home, &session)",
            ],
        );
        assert_order(
            function_body("resume_on_start"),
            &["load_session(home)", "state != \"applied\"", "spawn_watchdog(home, &session)"],
        );
    }

    #[test]
    fn watchdog_script_contains_rollback_contract() {
        let dir = tempfile::tempdir().unwrap();
        let session = session_for_test();
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        fs::write(baseline_path(dir.path(), &session.id).unwrap(), "version = '1'\n").unwrap();
        let script = write_watchdog_script(dir.path(), &session).unwrap();
        let body = fs::read_to_string(script).unwrap();
        assert!(body.contains("\"state\""));
        assert!(body.contains("heartbeat timeout"));
        assert!(body.contains("systemctl restart"));
        assert!(body.contains("LOCKDIR"));
        assert!(body.contains("ostium_init.toml"));
    }

    /// AGENTS §11 硬句 R-f2e0fe71：看门狗锁目录互斥，同一会话第二个实例直接退出。
    #[cfg(unix)]
    #[test]
    fn watchdog_lock_dir_is_exclusive() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let mut session = session_for_test();
        session.state = "applied".into();
        session.expires_at = now_secs() + 3600;
        session.max_expires_at = session.expires_at;
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        fs::write(baseline_path(dir.path(), &session.id).unwrap(), "baseline\n").unwrap();
        save_session(dir.path(), &session).unwrap();
        let script = write_watchdog_script(dir.path(), &session).unwrap();
        let lockdir = safe_dir(dir.path()).join(format!("watchdog-{}.lock", session.id));
        let log = safe_dir(dir.path()).join(format!("watchdog-{}.log", session.id));

        let mut first = Command::new("/bin/sh")
            .arg(&script)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if log.is_file()
                && fs::read_to_string(&log).unwrap_or_default().contains("watchdog start")
                && lockdir.is_dir()
            {
                break;
            }
            if first.try_wait().unwrap().is_some() {
                panic!("first watchdog exited before holding the lock");
            }
            if Instant::now() >= deadline {
                let _ = first.kill();
                let _ = first.wait();
                panic!("first watchdog did not acquire the lock in time");
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let mut second = Command::new("/bin/sh")
            .arg(&script)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let second_deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            if let Some(status) = second.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= second_deadline {
                let _ = second.kill();
                let _ = second.wait();
                let _ = first.kill();
                let _ = first.wait();
                panic!("second watchdog did not exit; lock directory is not exclusive");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success(), "second watchdog should exit 0 without touching state");
        let log_text = fs::read_to_string(&log).unwrap();
        assert_eq!(log_text.matches("watchdog start").count(), 1);
        assert!(!dir.path().join(landscape_common::INIT_FILE_NAME).exists());
        assert!(load_session(dir.path()).is_some());
        let _ = first.kill();
        let _ = first.wait();
    }

    /// AGENTS §11 硬句 R-7db38f7a：armed 取消只记 cancelled 不重启；applied 先写回基线再重启。
    #[test]
    fn rollback_action_cancels_armed_without_restart_and_restores_applied() {
        assert_eq!(rollback_action("armed"), RollbackAction::CancelArmed);
        assert_eq!(rollback_action("applied"), RollbackAction::RestoreBaseline);
        let body = function_body("rollback_safe_mode");
        let restore =
            body.find("RollbackAction::RestoreBaseline => {").expect("restore arm must exist");
        let cancel = body.find("RollbackAction::CancelArmed => {").expect("cancel arm must exist");
        assert!(restore < cancel);
        let restore_arm = &body[restore..cancel];
        assert_order(restore_arm, &["rollback_to_baseline", "spawn_restart"]);
        let success = body.find("LandscapeApiResp::success").expect("handler must return status");
        let cancel_arm = &body[cancel..success];
        assert!(cancel_arm.contains("save_outcome"));
        assert!(cancel_arm.contains("\"cancelled\""));
        assert!(cancel_arm.contains("clear_session"));
        assert!(!cancel_arm.contains("spawn_restart"));
        assert!(!cancel_arm.contains("rollback_to_baseline"));
    }

    #[test]
    fn rollback_to_baseline_restores_baseline_and_clears_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session_for_test();
        session.state = "applied".into();
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        let baseline = baseline_path(dir.path(), &session.id).unwrap();
        let content = format!("version = \"{}\"\n", landscape_common::VERSION);
        fs::write(&baseline, &content).unwrap();
        fs::write(dir.path().join(landscape_common::INIT_FILE_NAME), "original").unwrap();
        save_session(dir.path(), &session).unwrap();

        rollback_to_baseline(dir.path(), &session, "user rolled back").unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(landscape_common::INIT_FILE_NAME)).unwrap(),
            content
        );
        assert!(load_session(dir.path()).is_none());
        let outcome = load_outcome(dir.path()).unwrap();
        assert_eq!(outcome.state, "rolled_back");
        assert_eq!(outcome.reason, "user rolled back");
    }

    #[test]
    fn invalid_session_id_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        assert!(baseline_path(dir.path(), "../etc/passwd").is_err());
        assert!(baseline_path(dir.path(), "ok-1").is_ok());
    }

    /// AGENTS §11 硬句 R-d7fcd55c / R-851cb3e2：会话文件损坏、快照缺失都在写任何初始化文件之前拒绝。
    #[test]
    fn corrupt_session_and_missing_snapshot_reject_before_any_init_write() {
        let dir = tempfile::tempdir().unwrap();
        let init = dir.path().join(landscape_common::INIT_FILE_NAME);
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        // 会话文件损坏：读出来按缺失处理（None），处理器不会拿着半个会话往下写。
        fs::write(session_path(dir.path()), "{ this is not json").unwrap();
        assert!(load_session(dir.path()).is_none());

        // 快照缺失：回滚读基线失败即返回，ostium_init.toml 一字不动，会话与 outcome 都不动。
        let session = session_for_test();
        save_session(dir.path(), &session).unwrap();
        fs::write(&init, "original").unwrap();
        let err = rollback_to_baseline(dir.path(), &session, "heartbeat timeout").unwrap_err();
        assert!(err.to_string().contains("读取安全模式基线失败"), "{err}");
        assert_eq!(fs::read_to_string(&init).unwrap(), "original");
        assert!(load_session(dir.path()).is_some());
        assert!(load_outcome(dir.path()).is_none());

        // 三个写路径都先读会话（None 即拒）再碰快照/初始化文件；回滚先读基线再写。
        assert_order(
            function_body("apply_safe_mode"),
            &["load_session(home)", "create_snapshot", "import_init_config_content"],
        );
        assert_order(
            function_body("rollback_safe_mode"),
            &["load_session(home)", "rollback_to_baseline"],
        );
        assert_order(
            function_body("confirm_safe_mode"),
            &["load_session(home)", "save_outcome(", "clear_session(home)"],
        );
        assert_order(
            function_body("rollback_to_baseline"),
            &["fs::read_to_string(&baseline)", "write_init(home, &content)"],
        );
    }

    /// AGENTS §11 硬句 R-d7fcd55c / R-851cb3e2：基线写入失败不得留下半写入的 ostium_init.toml。
    #[test]
    fn baseline_write_failure_leaves_no_partial_init() {
        let dir = tempfile::tempdir().unwrap();
        let session = session_for_test();
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        // 基线内容非法：写前校验先拒，原有 ostium_init.toml 与初始化锁都保持原样。
        let baseline = baseline_path(dir.path(), &session.id).unwrap();
        fs::write(&baseline, "not = [valid toml").unwrap();
        let init = dir.path().join(landscape_common::INIT_FILE_NAME);
        fs::write(&init, "original").unwrap();
        let lock = dir.path().join(landscape_common::OSTIUM_INIT_LOCK_FILE_NAME);
        fs::write(&lock, "1").unwrap();
        let listing = |p: &FsPath| {
            let mut names: Vec<String> = fs::read_dir(p)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        let before = listing(dir.path());
        assert!(rollback_to_baseline(dir.path(), &session, "user rolled back").is_err());
        assert_eq!(fs::read_to_string(&init).unwrap(), "original");
        assert_eq!(fs::read_to_string(&lock).unwrap(), "1");
        assert!(load_outcome(dir.path()).is_none());
        assert_eq!(listing(dir.path()), before, "失败路径不得留下临时文件或半写入文件");
    }

    #[test]
    fn network_change_marks_applied_and_keeps_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session_for_test();
        session.state = "armed".into();
        session.applied_revision = None;
        session.backup_revision = None;
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        fs::write(baseline_path(dir.path(), &session.id).unwrap(), "version = '1'\n").unwrap();
        save_session(dir.path(), &session).unwrap();

        mark_network_applied(dir.path(), &mut session, "network:disable_iface").unwrap();
        let loaded = load_session(dir.path()).unwrap();
        assert_eq!(loaded.state, "applied");
        assert_eq!(loaded.applied_revision.as_deref(), Some("network:disable_iface"));
        assert!(baseline_path(dir.path(), &loaded.id).unwrap().is_file());
    }

    #[test]
    fn failed_network_change_cancels_session_and_removes_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session_for_test();
        session.state = "armed".into();
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        let baseline = baseline_path(dir.path(), &session.id).unwrap();
        fs::write(&baseline, "version = '1'\n").unwrap();
        save_session(dir.path(), &session).unwrap();

        cancel_network_change(dir.path(), &session);
        assert!(load_session(dir.path()).is_none());
        assert!(!baseline.exists());
    }

    #[cfg(unix)]
    #[test]
    fn watchdog_timeout_restores_baseline_without_ostium_process() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        let dir = tempfile::tempdir().unwrap();
        let mut session = session_for_test();
        session.expires_at = now_secs().saturating_sub(1);
        fs::create_dir_all(safe_dir(dir.path())).unwrap();
        let baseline = baseline_path(dir.path(), &session.id).unwrap();
        fs::write(&baseline, "baseline-content\n").unwrap();
        save_session(dir.path(), &session).unwrap();
        let script = write_watchdog_script(dir.path(), &session).unwrap();

        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let called = bin.join("systemctl.called");
        let stub = bin.join("systemctl");
        fs::write(&stub, format!("#!/bin/sh\necho \"$@\" > '{}'\n", called.display())).unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();

        let status = Command::new("/bin/sh")
            .arg(&script)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            fs::read_to_string(dir.path().join(landscape_common::INIT_FILE_NAME)).unwrap(),
            "baseline-content\n"
        );
        assert!(load_session(dir.path()).is_none());
        let outcome = load_outcome(dir.path()).unwrap();
        assert_eq!(outcome.state, "rolled_back");
        assert_eq!(outcome.reason, "heartbeat timeout");
        assert!(fs::read_to_string(&called).unwrap().contains("restart ostium.service"));
    }

    #[test]
    fn network_write_manifest_is_well_formed() {
        let rules = network_write_rules();
        assert!(!rules.is_empty(), "network-write-guard.tsv 不能为空");
        let mut seen = std::collections::BTreeSet::new();
        for rule in rules {
            assert!(
                seen.insert((rule.method, rule.path)),
                "盘点表重复登记：{} {}",
                rule.method,
                rule.path
            );
        }
    }

    #[test]
    fn network_write_manifest_guards_core_network_writes() {
        for (method, path) in [
            ("PUT", "/services/wan-links/00000000-0000-0000-0000-000000000000"),
            ("POST", "/services/wan-links"),
            ("DELETE", "/services/wan-links/abc"),
            ("PUT", "/services/wan"),
            ("DELETE", "/services/wan/{iface_name}"),
            ("PUT", "/services/lan"),
            ("DELETE", "/services/lan/{iface_name}"),
            ("PUT", "/services/dhcp_v4"),
            ("PUT", "/services/wifi"),
            ("PUT", "/services/lan_ipv6"),
            ("POST", "/dns/rules"),
            ("POST", "/dns/rules/batch"),
            ("DELETE", "/dns/rules/abc"),
            ("POST", "/dns/redirects/dynamic"),
            ("POST", "/dns/upstreams"),
            ("POST", "/dns/provider_profiles"),
            ("POST", "/dns/ddns"),
            ("POST", "/firewall/blacklists"),
            ("DELETE", "/firewall/blacklists/abc"),
            ("POST", "/flow/rules"),
            ("POST", "/flow/dst_ip_rules/abc"),
            ("POST", "/nat/static_mappings/v4"),
            ("PUT", "/nat/static_mappings/v4/abc"),
            ("DELETE", "/nat/static_mappings/v6/abc"),
            ("PUT", "/upnp/dmz"),
            ("DELETE", "/upnp/mappings/abc"),
            ("POST", "/system/config/edit/dns/cache"),
            ("POST", "/system/config/edit/dns/doh"),
        ] {
            let rule = lookup_network_write_rule(method, path)
                .unwrap_or_else(|| panic!("缺少盘点行：{method} {path}"));
            assert_eq!(
                rule.disposition,
                NetworkWriteDisposition::Guard,
                "{method} {path} 应接入 commit-confirm"
            );
        }

        for (method, path) in [
            ("POST", "/services/routing/trace/verdict"),
            ("POST", "/services/routing/reset_cache"),
            ("POST", "/dns/service/cache/refresh"),
            ("POST", "/dns/provider_profiles/validate"),
            ("PUT", "/system/wan-failover"),
            ("PUT", "/system/config/management_access"),
            ("PUT", "/upnp/config"),
        ] {
            let rule = lookup_network_write_rule(method, path)
                .unwrap_or_else(|| panic!("缺少盘点行：{method} {path}"));
            assert_eq!(
                rule.disposition,
                NetworkWriteDisposition::Exempt,
                "{method} {path} 应显式登记为 exempt"
            );
        }

        // 接口域：handler 自己判定并接入 commit-confirm，中间件放行
        for (method, path) in [
            ("DELETE", "/interfaces/bridge/br-lan"),
            ("DELETE", "/interfaces/vlan/vlan10"),
            ("POST", "/interfaces/controller"),
            ("POST", "/interfaces/zone"),
            ("POST", "/interfaces/ens18/status/false"),
            ("POST", "/interfaces/ens18/wifi_mode/ap"),
        ] {
            let rule = lookup_network_write_rule(method, path)
                .unwrap_or_else(|| panic!("缺少盘点行：{method} {path}"));
            assert_eq!(
                rule.disposition,
                NetworkWriteDisposition::Handler,
                "{method} {path} 应由 handler 判定接入"
            );
        }

        // 接口域里不接入的六条：只读预演、开机标记、队列权重、新增桥/VLAN、首次纳管
        for (method, path) in [
            ("POST", "/interfaces/zone/preview"),
            ("POST", "/interfaces/ens18/boot/true"),
            ("POST", "/interfaces/ens18/cpu_balance"),
            ("POST", "/interfaces/bridge"),
            ("POST", "/interfaces/vlan"),
            ("POST", "/interfaces/manage/ens19"),
        ] {
            let rule = lookup_network_write_rule(method, path)
                .unwrap_or_else(|| panic!("缺少盘点行：{method} {path}"));
            assert_eq!(
                rule.disposition,
                NetworkWriteDisposition::Exempt,
                "{method} {path} 应显式登记为 exempt"
            );
        }

        assert!(lookup_network_write_rule("POST", "/system/safe-mode/start").is_none());
    }

    #[test]
    fn network_write_path_param_matching_is_segment_aware() {
        assert!(manifest_path_matches(
            "/nat/static_mappings/v4/{id}",
            "/nat/static_mappings/v4/5813184e"
        ));
        assert!(manifest_path_matches(
            "/system/config/edit/dns/cache",
            "/system/config/edit/dns/cache"
        ));
        assert!(!manifest_path_matches("/nat/static_mappings/v4/{id}", "/nat/static_mappings/v4"));
        assert!(!manifest_path_matches(
            "/nat/static_mappings/v4/{id}",
            "/nat/static_mappings/v4/abc/extra"
        ));
        assert!(!manifest_path_matches(
            "/services/wan-links/{id}",
            "/services/wan-links/{{id}}/extra"
        ));
    }
}
