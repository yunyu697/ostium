//! 告警中心：站内事件流 + 通用 webhook 渠道。
//!
//! B1 只做「事件进得来、存得住、去得了重、推得出去」：
//! - 事件落 `<LAND_HOME_PATH>/alerts/store.json`，原子替换，0600；
//! - 同 `dedupe_key` 5 分钟内只保留一条，次数累加，保留最近 500 条；
//! - webhook 用 HMAC-SHA256 对 `timestamp.body` 签名，带超时与有限重试；
//! - 周期扫描磁盘、证书与 failover 事件（读 `failover_event` 表），
//!   已有未确认同类事件时不重复制造新条目。
//!
//! 这里不做页面、已读筛选 UI 与维护窗口，那属于 B2。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path as FsPath, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use hmac::{Hmac, KeyInit, Mac};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::concurrency::spawn_task;
use landscape_common::service::controller::ConfigStoreController;
use once_cell::sync::Lazy;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::error::{LandscapeApiError, LandscapeApiResult};

const ALERT_DIR: &str = "alerts";
const STORE_FILE: &str = "store.json";
const WEBHOOK_FILE: &str = "webhook.json";
const SETTINGS_FILE: &str = "settings.json";
const MAX_EVENTS: usize = 500;
const DEDUPE_WINDOW_SECS: u64 = 300;
const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;
const DEFAULT_TIMEOUT_MS: u64 = 5000;
const MAX_TIMEOUT_MS: u64 = 15000;
const DEFAULT_RETRIES: u8 = 2;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn alert_dir(home: &FsPath) -> PathBuf {
    home.join(ALERT_DIR)
}

fn ensure_dir(home: &FsPath) -> Result<(), LandscapeApiError> {
    let dir = alert_dir(home);
    fs::create_dir_all(&dir)
        .map_err(|e| LandscapeApiError::Alert(format!("创建告警目录失败：{e}")))?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    Ok(())
}

fn write_json_atomic<T: Serialize>(
    dir: &FsPath,
    name: &str,
    value: &T,
) -> Result<(), LandscapeApiError> {
    ensure_dir_for(dir)?;
    let body = serde_json::to_vec_pretty(value).map_err(LandscapeApiError::JsonError)?;
    let target = dir.join(name);
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .map_err(|e| LandscapeApiError::Alert(format!("创建临时文件失败：{e}")))?;
    std::io::Write::write_all(&mut temp, &body)
        .map_err(|e| LandscapeApiError::Alert(format!("写入告警文件失败：{e}")))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| LandscapeApiError::Alert(format!("同步告警文件失败：{e}")))?;
    temp.persist(&target)
        .map_err(|e| LandscapeApiError::Alert(format!("替换告警文件失败：{}", e.error)))?;
    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o600));
    Ok(())
}

fn ensure_dir_for(dir: &FsPath) -> Result<(), LandscapeApiError> {
    fs::create_dir_all(dir)
        .map_err(|e| LandscapeApiError::Alert(format!("创建告警目录失败：{e}")))?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &FsPath) -> Result<Option<T>, LandscapeApiError> {
    if !path.exists() {
        return Ok(None);
    }
    let body =
        fs::read(path).map_err(|e| LandscapeApiError::Alert(format!("读取告警文件失败：{e}")))?;
    let value = serde_json::from_slice(&body)
        .map_err(|e| LandscapeApiError::Alert(format!("解析告警文件失败：{e}")))?;
    Ok(Some(value))
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertDelivery {
    pub status: String,
    pub attempts: u32,
    pub last_at: Option<u64>,
    pub last_error: String,
}

impl AlertDelivery {
    fn new(status: &str) -> Self {
        Self {
            status: status.into(),
            attempts: 0,
            last_at: None,
            last_error: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertEvent {
    pub id: String,
    pub first_at: u64,
    pub last_at: u64,
    pub severity: String,
    pub source: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub dedupe_key: String,
    pub count: u32,
    pub acknowledged: bool,
    /// 只有「状态已恢复，由系统自动确认」才置 true；用户手工 ack 不算恢复。
    /// 电源类告警据此判断同类问题是否还开着：没恢复就只留一条，恢复了才允许再开新的。
    #[serde(default)]
    pub resolved: bool,
    pub silenced_until: Option<u64>,
    pub delivery: AlertDelivery,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct AlertInput {
    pub severity: String,
    pub source: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub dedupe_key: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct MaintenanceWindow {
    pub enabled: bool,
    pub start_at: Option<u64>,
    pub end_at: Option<u64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertSettings {
    pub enabled: bool,
    pub disk_threshold_percent: u8,
    pub cert_warn_days: u32,
    #[serde(default)]
    pub maintenance: MaintenanceWindow,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            disk_threshold_percent: 90,
            cert_warn_days: 30,
            maintenance: MaintenanceWindow::default(),
        }
    }
}

fn maintenance_active(settings: &AlertSettings, now: u64) -> bool {
    let window = &settings.maintenance;
    window.enabled
        && matches!((window.start_at, window.end_at), (Some(start), Some(end)) if now >= start && now < end)
}

fn validate_maintenance(window: &MaintenanceWindow) -> Result<(), LandscapeApiError> {
    if !window.enabled {
        return Ok(());
    }
    let (Some(start), Some(end)) = (window.start_at, window.end_at) else {
        return Err(LandscapeApiError::Alert("维护窗口需要同时填写开始和结束时间".into()));
    };
    if end <= start {
        return Err(LandscapeApiError::Alert("维护窗口的结束时间必须晚于开始时间".into()));
    }
    if end - start > 7 * 86400 {
        return Err(LandscapeApiError::Alert("维护窗口不能超过 7 天".into()));
    }
    if window.note.chars().count() > 120 {
        return Err(LandscapeApiError::Alert("维护窗口备注不能超过 120 字符".into()));
    }
    if window.note.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::Alert("维护窗口备注不能包含控制字符".into()));
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlertStore {
    #[serde(default = "store_version")]
    pub version: u8,
    #[serde(default)]
    pub failover_cursor: Option<i64>,
    /// 电源/磁盘事件的增量游标：只认 `PowerHealthEvent.seq`，回放不重复、不吞同 ts 的多条。
    #[serde(default)]
    pub power_cursor: Option<u64>,
    #[serde(default)]
    pub events: Vec<AlertEvent>,
}

impl Default for AlertStore {
    fn default() -> Self {
        Self {
            version: store_version(),
            failover_cursor: None,
            power_cursor: None,
            events: Vec::new(),
        }
    }
}

fn store_version() -> u8 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct WebhookConfig {
    pub enabled: bool,
    pub url: String,
    #[serde(default)]
    pub secret: Option<String>,
    pub timeout_ms: u64,
    pub max_retries: u8,
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: String::new(),
            secret: None,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_retries: DEFAULT_RETRIES,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WebhookView {
    pub enabled: bool,
    pub url: String,
    pub has_secret: bool,
    pub timeout_ms: u64,
    pub max_retries: u8,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WebhookInput {
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub secret: Option<String>,
    pub timeout_ms: Option<u64>,
    pub max_retries: Option<u8>,
    #[serde(default)]
    pub clear_secret: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WebhookTestResult {
    pub ok: bool,
    pub attempts: u32,
    pub error: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AlertStatus {
    pub total: usize,
    pub unacked: usize,
    pub critical_unacked: usize,
    pub settings: AlertSettings,
    pub webhook_enabled: bool,
    pub webhook_url: String,
    pub maintenance_active: bool,
    pub maintenance_until: Option<u64>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AlertList {
    pub events: Vec<AlertEvent>,
    pub total: usize,
    pub unacked: usize,
    pub critical_unacked: usize,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct AlertQuery {
    pub limit: Option<u32>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub unacked: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct SilenceInput {
    pub seconds: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AckAllResult {
    pub acknowledged: usize,
}

fn load_store(home: &FsPath) -> Result<AlertStore, LandscapeApiError> {
    Ok(read_json(&alert_dir(home).join(STORE_FILE))?.unwrap_or_default())
}

fn save_store(home: &FsPath, store: &AlertStore) -> Result<(), LandscapeApiError> {
    write_json_atomic(&alert_dir(home), STORE_FILE, store)
}

fn load_settings(home: &FsPath) -> Result<AlertSettings, LandscapeApiError> {
    Ok(read_json(&alert_dir(home).join(SETTINGS_FILE))?.unwrap_or_default())
}

fn save_settings(home: &FsPath, settings: &AlertSettings) -> Result<(), LandscapeApiError> {
    write_json_atomic(&alert_dir(home), SETTINGS_FILE, settings)
}

fn load_webhook(home: &FsPath) -> Result<WebhookConfig, LandscapeApiError> {
    Ok(read_json(&alert_dir(home).join(WEBHOOK_FILE))?.unwrap_or_default())
}

fn save_webhook(home: &FsPath, config: &WebhookConfig) -> Result<(), LandscapeApiError> {
    write_json_atomic(&alert_dir(home), WEBHOOK_FILE, config)
}

fn severity_rank(value: &str) -> Option<u8> {
    match value {
        "info" => Some(0),
        "warning" => Some(1),
        "critical" => Some(2),
        _ => None,
    }
}

fn validate_text(value: &str, field: &str, max: usize) -> Result<String, LandscapeApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(LandscapeApiError::Alert(format!("{field} 不能为空")));
    }
    if trimmed.chars().count() > max {
        return Err(LandscapeApiError::Alert(format!("{field} 不能超过 {max} 字符")));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LandscapeApiError::Alert(format!("{field} 不能包含控制字符")));
    }
    Ok(trimmed.to_string())
}

fn normalize_input(mut input: AlertInput) -> Result<AlertInput, LandscapeApiError> {
    input.severity = input.severity.trim().to_ascii_lowercase();
    if severity_rank(&input.severity).is_none() {
        return Err(LandscapeApiError::Alert("severity 只能是 info / warning / critical".into()));
    }
    input.source = validate_text(&input.source, "source", 32)?.to_ascii_lowercase();
    input.kind = validate_text(&input.kind, "kind", 64)?;
    input.title = validate_text(&input.title, "title", 160)?;
    input.detail = if input.detail.trim().is_empty() {
        String::new()
    } else {
        validate_text(&input.detail, "detail", 2000)?
    };
    input.dedupe_key = if input.dedupe_key.trim().is_empty() {
        format!("{}:{}", input.source, input.kind)
    } else {
        validate_text(&input.dedupe_key, "dedupe_key", 120)?
    };
    Ok(input)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum InsertMode {
    Dedupe,
    OnlyIfClosed,
    /// 同一 `dedupe_key` 只要还有「没被系统确认恢复」的告警就不新开（用户 ack 不算恢复）。
    OnlyWhileUnresolved,
}

fn insert_event(
    store: &mut AlertStore,
    input: AlertInput,
    mode: InsertMode,
) -> Option<(AlertEvent, bool)> {
    let now = now_secs();

    if mode == InsertMode::OnlyWhileUnresolved
        && store.events.iter().any(|e| e.dedupe_key == input.dedupe_key && !e.resolved)
    {
        return None;
    }

    if mode == InsertMode::OnlyIfClosed
        && store.events.iter().any(|e| {
            e.dedupe_key == input.dedupe_key
                && !e.acknowledged
                && e.silenced_until.is_none_or(|until| until > now)
        })
    {
        return None;
    }

    if mode == InsertMode::Dedupe
        && let Some(event) = store.events.iter_mut().find(|e| {
            e.dedupe_key == input.dedupe_key && now.saturating_sub(e.last_at) <= DEDUPE_WINDOW_SECS
        })
    {
        event.count = event.count.saturating_add(1);
        event.last_at = now;
        if severity_rank(&input.severity).unwrap_or(0) > severity_rank(&event.severity).unwrap_or(0)
        {
            event.severity = input.severity;
        }
        event.title = input.title;
        if !input.detail.is_empty() {
            event.detail = input.detail;
        }
        event.acknowledged = false;
        return Some((event.clone(), false));
    }

    let event = AlertEvent {
        id: uuid::Uuid::new_v4().to_string(),
        first_at: now,
        last_at: now,
        severity: input.severity,
        source: input.source,
        kind: input.kind,
        title: input.title,
        detail: input.detail,
        dedupe_key: input.dedupe_key,
        count: 1,
        acknowledged: false,
        resolved: false,
        silenced_until: None,
        delivery: AlertDelivery::new("pending"),
    };
    store.events.insert(0, event.clone());
    if store.events.len() > MAX_EVENTS {
        store.events.truncate(MAX_EVENTS);
    }
    Some((event, true))
}

async fn ingest(
    home: &FsPath,
    input: AlertInput,
    mode: InsertMode,
) -> Result<Option<AlertEvent>, LandscapeApiError> {
    let input = normalize_input(input)?;
    let (event, counted) = {
        let _guard = LOCK.lock().await;
        ensure_dir(home)?;
        let mut store = load_store(home)?;
        let Some((event, is_new)) = insert_event(&mut store, input, mode) else {
            return Ok(None);
        };
        save_store(home, &store)?;
        (event, is_new)
    };
    if counted {
        spawn_delivery(home.to_path_buf(), event.clone());
    }
    Ok(Some(event))
}

async fn mark_delivery(
    home: &FsPath,
    event_id: &str,
    status: &str,
    attempts: u32,
    last_error: &str,
) {
    let _guard = LOCK.lock().await;
    let Ok(mut store) = load_store(home) else { return };
    let Some(target) = store.events.iter_mut().find(|e| e.id == event_id) else { return };
    target.delivery = AlertDelivery {
        status: status.into(),
        attempts,
        last_at: Some(now_secs()),
        last_error: last_error.into(),
    };
    let _ = save_store(home, &store);
}

fn spawn_delivery(home: PathBuf, event: AlertEvent) {
    tokio::spawn(async move {
        let Ok(settings) = load_settings(&home) else { return };
        if !settings.enabled {
            mark_delivery(&home, &event.id, "skipped", 0, "告警中心已停用").await;
            return;
        }
        if maintenance_active(&settings, now_secs()) {
            mark_delivery(&home, &event.id, "skipped", 0, "维护窗口内不推送").await;
            return;
        }
        let config = match load_webhook(&home) {
            Ok(config) => config,
            Err(_) => return,
        };
        if !config.enabled || config.secret.as_deref().unwrap_or("").is_empty() {
            mark_delivery(&home, &event.id, "skipped", 0, "webhook 未启用或缺少签名密钥").await;
            return;
        }
        let (ok, attempts, error) = deliver_with_retry(&event, &config).await;
        mark_delivery(&home, &event.id, if ok { "sent" } else { "failed" }, attempts, &error).await;
    });
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn webhook_signature(secret: &str, timestamp: u64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(format!("{timestamp}.{body}").as_bytes());
    hex(&mac.finalize().into_bytes())
}

async fn deliver_once(event: &AlertEvent, config: &WebhookConfig) -> Result<(), String> {
    let secret = config.secret.as_deref().unwrap_or("");
    if secret.is_empty() {
        return Err("webhook 未配置签名密钥".into());
    }
    let payload = serde_json::json!({
        "source": "ostium",
        "event": event,
        "sent_at": now_secs(),
    });
    let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    let timestamp = now_secs();
    let signature = webhook_signature(secret, timestamp, &body);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(config.timeout_ms.clamp(1000, MAX_TIMEOUT_MS)))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .post(&config.url)
        .header("Content-Type", "application/json")
        .header("X-Ostium-Timestamp", timestamp.to_string())
        .header("X-Ostium-Signature", format!("sha256={signature}"))
        .header("X-Ostium-Event", &event.id)
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("webhook 返回 HTTP {}", response.status().as_u16()))
    }
}

async fn deliver_with_retry(event: &AlertEvent, config: &WebhookConfig) -> (bool, u32, String) {
    let mut attempts = 0u32;
    let mut last = String::new();
    let total = config.max_retries.saturating_add(1);
    for attempt in 0..total {
        attempts = u32::from(attempt) + 1;
        match deliver_once(event, config).await {
            Ok(()) => return (true, attempts, String::new()),
            Err(error) => {
                last = error;
                if attempt + 1 < total {
                    tokio::time::sleep(std::time::Duration::from_secs(1u64 << attempt)).await;
                }
            }
        }
    }
    (false, attempts, last)
}

fn validate_webhook_url(raw: &str, required: bool) -> Result<String, LandscapeApiError> {
    let url = raw.trim();
    if url.is_empty() {
        if required {
            return Err(LandscapeApiError::Alert("启用 webhook 时地址不能为空".into()));
        }
        return Ok(String::new());
    }
    let parsed = reqwest::Url::parse(url)
        .map_err(|e| LandscapeApiError::Alert(format!("webhook 地址非法：{e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(LandscapeApiError::Alert("webhook 只支持 http/https".into()));
    }
    if parsed.host_str().is_none() {
        return Err(LandscapeApiError::Alert("webhook 地址缺少主机名".into()));
    }
    if parsed.username() != "" || parsed.password().is_some() {
        return Err(LandscapeApiError::Alert("webhook 地址不能包含账号密码".into()));
    }
    if url.chars().count() > 500 {
        return Err(LandscapeApiError::Alert("webhook 地址不能超过 500 字符".into()));
    }
    Ok(url.to_string())
}

#[utoipa::path(
    get,
    path = "/alerts",
    tag = "System Config",
    operation_id = "list_alerts",
    params(
        ("limit" = Option<u32>, Query, description = "最多返回条数，默认 50"),
        ("severity" = Option<String>, Query, description = "按级别过滤"),
        ("source" = Option<String>, Query, description = "按来源过滤"),
        ("unacked" = Option<bool>, Query, description = "只看未确认")
    ),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertList>)))
)]
pub async fn list_alerts(
    State(state): State<LandscapeApp>,
    ApiQuery(query): ApiQuery<AlertQuery>,
) -> LandscapeApiResult<AlertList> {
    let store = load_store(&state.home_path)?;
    let unacked = store.events.iter().filter(|e| !e.acknowledged).count();
    let critical_unacked =
        store.events.iter().filter(|e| !e.acknowledged && e.severity == "critical").count();
    let mut events: Vec<AlertEvent> = store
        .events
        .into_iter()
        .filter(|e| query.severity.as_deref().is_none_or(|s| e.severity == s))
        .filter(|e| query.source.as_deref().is_none_or(|s| e.source.eq_ignore_ascii_case(s)))
        .filter(|e| query.unacked.is_none_or(|only| !only || !e.acknowledged))
        .collect();
    let total = events.len();
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
    events.truncate(limit);
    LandscapeApiResp::success(AlertList { events, total, unacked, critical_unacked })
}

#[utoipa::path(
    get,
    path = "/alerts/status",
    tag = "System Config",
    operation_id = "get_alert_status",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertStatus>)))
)]
pub async fn get_alert_status(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<AlertStatus> {
    let store = load_store(&state.home_path)?;
    let settings = load_settings(&state.home_path)?;
    let webhook = load_webhook(&state.home_path)?;
    let unacked = store.events.iter().filter(|e| !e.acknowledged).count();
    let critical_unacked =
        store.events.iter().filter(|e| !e.acknowledged && e.severity == "critical").count();
    let now = now_secs();
    let maintenance_active = maintenance_active(&settings, now);
    LandscapeApiResp::success(AlertStatus {
        total: store.events.len(),
        unacked,
        critical_unacked,
        maintenance_until: if maintenance_active { settings.maintenance.end_at } else { None },
        settings,
        webhook_enabled: webhook.enabled,
        webhook_url: webhook.url,
        maintenance_active,
    })
}

#[utoipa::path(
    post,
    path = "/alerts/events",
    tag = "System Config",
    operation_id = "ingest_alert_event",
    request_body = AlertInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertEvent>)))
)]
pub async fn ingest_alert_event(
    State(state): State<LandscapeApp>,
    Json(input): Json<AlertInput>,
) -> LandscapeApiResult<AlertEvent> {
    let event = ingest(&state.home_path, input, InsertMode::Dedupe)
        .await?
        .ok_or_else(|| LandscapeApiError::Alert("事件未写入".into()))?;
    LandscapeApiResp::success(event)
}

#[utoipa::path(
    post,
    path = "/alerts/{id}/ack",
    tag = "System Config",
    operation_id = "ack_alert",
    params(("id" = String, Path, description = "事件 id")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertEvent>)))
)]
pub async fn ack_alert(
    State(state): State<LandscapeApp>,
    AxumPath(id): AxumPath<String>,
) -> LandscapeApiResult<AlertEvent> {
    let _guard = LOCK.lock().await;
    let mut store = load_store(&state.home_path)?;
    let Some(event) = store.events.iter_mut().find(|e| e.id == id) else {
        return Err(LandscapeApiError::AlertNotFound(id));
    };
    event.acknowledged = true;
    let event = event.clone();
    save_store(&state.home_path, &store)?;
    LandscapeApiResp::success(event)
}

#[utoipa::path(
    post,
    path = "/alerts/ack-all",
    tag = "System Config",
    operation_id = "ack_all_alerts",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AckAllResult>)))
)]
pub async fn ack_all_alerts(State(state): State<LandscapeApp>) -> LandscapeApiResult<AckAllResult> {
    let _guard = LOCK.lock().await;
    let mut store = load_store(&state.home_path)?;
    let mut acknowledged = 0usize;
    for event in store.events.iter_mut().filter(|e| !e.acknowledged) {
        event.acknowledged = true;
        acknowledged += 1;
    }
    if acknowledged > 0 {
        save_store(&state.home_path, &store)?;
    }
    LandscapeApiResp::success(AckAllResult { acknowledged })
}

#[utoipa::path(
    post,
    path = "/alerts/{id}/silence",
    tag = "System Config",
    operation_id = "silence_alert",
    params(("id" = String, Path, description = "事件 id")),
    request_body = SilenceInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertEvent>)))
)]
pub async fn silence_alert(
    State(state): State<LandscapeApp>,
    AxumPath(id): AxumPath<String>,
    Json(input): Json<SilenceInput>,
) -> LandscapeApiResult<AlertEvent> {
    if input.seconds > 7 * 86400 {
        return Err(LandscapeApiError::Alert("静音不能超过 7 天".into()));
    }
    let _guard = LOCK.lock().await;
    let mut store = load_store(&state.home_path)?;
    let Some(event) = store.events.iter_mut().find(|e| e.id == id) else {
        return Err(LandscapeApiError::AlertNotFound(id));
    };
    event.silenced_until = if input.seconds == 0 { None } else { Some(now_secs() + input.seconds) };
    let event = event.clone();
    save_store(&state.home_path, &store)?;
    LandscapeApiResp::success(event)
}

#[utoipa::path(
    get,
    path = "/alerts/settings",
    tag = "System Config",
    operation_id = "get_alert_settings",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertSettings>)))
)]
pub async fn get_alert_settings(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<AlertSettings> {
    LandscapeApiResp::success(load_settings(&state.home_path)?)
}

#[utoipa::path(
    put,
    path = "/alerts/settings",
    tag = "System Config",
    operation_id = "save_alert_settings",
    request_body = AlertSettings,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AlertSettings>)))
)]
pub async fn save_alert_settings(
    State(state): State<LandscapeApp>,
    Json(mut settings): Json<AlertSettings>,
) -> LandscapeApiResult<AlertSettings> {
    if !(50..=99).contains(&settings.disk_threshold_percent) {
        return Err(LandscapeApiError::Alert("磁盘阈值必须在 50–99% 之间".into()));
    }
    if !(1..=3650).contains(&settings.cert_warn_days) {
        return Err(LandscapeApiError::Alert("证书预警天数必须在 1–3650 之间".into()));
    }
    validate_maintenance(&settings.maintenance)?;
    settings.maintenance.note = settings.maintenance.note.trim().to_string();
    save_settings(&state.home_path, &settings)?;
    LandscapeApiResp::success(settings)
}

#[utoipa::path(
    get,
    path = "/alerts/webhook",
    tag = "System Config",
    operation_id = "get_alert_webhook",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WebhookView>)))
)]
pub async fn get_alert_webhook(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<WebhookView> {
    let config = load_webhook(&state.home_path)?;
    LandscapeApiResp::success(WebhookView {
        enabled: config.enabled,
        url: config.url,
        has_secret: config.secret.as_deref().is_some_and(|s| !s.is_empty()),
        timeout_ms: config.timeout_ms,
        max_retries: config.max_retries,
    })
}

#[utoipa::path(
    put,
    path = "/alerts/webhook",
    tag = "System Config",
    operation_id = "save_alert_webhook",
    request_body = WebhookInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WebhookView>)))
)]
pub async fn save_alert_webhook(
    State(state): State<LandscapeApp>,
    Json(input): Json<WebhookInput>,
) -> LandscapeApiResult<WebhookView> {
    let url = validate_webhook_url(&input.url, input.enabled)?;
    let timeout_ms = input.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS).clamp(1000, MAX_TIMEOUT_MS);
    let max_retries = input.max_retries.unwrap_or(DEFAULT_RETRIES).min(3);
    let _guard = LOCK.lock().await;
    let existing = load_webhook(&state.home_path)?;
    let secret = if input.clear_secret {
        None
    } else {
        match input.secret.as_deref().map(str::trim) {
            Some(value) if !value.is_empty() => {
                if value.chars().count() > 200 {
                    return Err(LandscapeApiError::Alert("签名密钥不能超过 200 字符".into()));
                }
                Some(value.to_string())
            }
            _ => existing.secret,
        }
    };
    if input.enabled && secret.as_deref().unwrap_or("").is_empty() {
        return Err(LandscapeApiError::Alert("启用 webhook 前请设置签名密钥".into()));
    }
    let config = WebhookConfig {
        enabled: input.enabled,
        url,
        secret,
        timeout_ms,
        max_retries,
    };
    save_webhook(&state.home_path, &config)?;
    LandscapeApiResp::success(WebhookView {
        enabled: config.enabled,
        url: config.url,
        has_secret: config.secret.as_deref().is_some_and(|s| !s.is_empty()),
        timeout_ms: config.timeout_ms,
        max_retries: config.max_retries,
    })
}

#[utoipa::path(
    post,
    path = "/alerts/webhook/test",
    tag = "System Config",
    operation_id = "test_alert_webhook",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WebhookTestResult>)))
)]
pub async fn test_alert_webhook(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<WebhookTestResult> {
    let config = load_webhook(&state.home_path)?;
    if !config.enabled || config.url.is_empty() {
        return Err(LandscapeApiError::Alert("webhook 未启用或地址为空".into()));
    }
    let event = AlertEvent {
        id: format!("test-{}", now_millis()),
        first_at: now_secs(),
        last_at: now_secs(),
        severity: "info".into(),
        source: "system".into(),
        kind: "webhook_test".into(),
        title: "Ostium webhook 测试".into(),
        detail: "如果你收到这条消息，说明签名、超时和投递链路可用。".into(),
        dedupe_key: "system:webhook_test".into(),
        count: 1,
        acknowledged: false,
        resolved: false,
        silenced_until: None,
        delivery: AlertDelivery::new("test"),
    };
    let (ok, attempts, error) = deliver_with_retry(&event, &config).await;
    LandscapeApiResp::success(WebhookTestResult { ok, attempts, error })
}

fn read_disk_used_percent(path: &str) -> Option<u8> {
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        let c_path = CString::new(path).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
        if rc != 0 || stat.f_blocks == 0 {
            return None;
        }
        let used = stat.f_blocks.saturating_sub(stat.f_bfree);
        Some(((used.saturating_mul(100)) / stat.f_blocks).min(100) as u8)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        None
    }
}

async fn scan_disk(home: &FsPath, settings: &AlertSettings) {
    let Some(percent) = read_disk_used_percent("/") else { return };
    if percent < settings.disk_threshold_percent {
        return;
    }
    let input = AlertInput {
        severity: "critical".into(),
        source: "disk".into(),
        kind: "root_usage".into(),
        title: format!("根分区使用率 {percent}%"),
        detail: format!(
            "根分区已用 {percent}%，超过阈值 {}%。请检查日志、容器镜像与备份目录。",
            settings.disk_threshold_percent
        ),
        dedupe_key: "disk:root".into(),
    };
    let _ = ingest(home, input, InsertMode::OnlyIfClosed).await;
}

async fn scan_certs(app: &LandscapeApp, home: &FsPath, settings: &AlertSettings) {
    let Ok(certs) = app.managed.cert_service.list().await else { return };
    let now = now_secs() as f64;
    for cert in certs {
        let Some(expires_at) = cert.expires_at else { continue };
        let remaining = ((expires_at - now) / 86400.0).floor() as i64;
        if remaining > i64::from(settings.cert_warn_days) {
            continue;
        }
        let severity = if remaining <= 7 { "critical" } else { "warning" };
        let title = if remaining <= 0 {
            format!("证书「{}」已过期", cert.name)
        } else {
            format!("证书「{}」{remaining} 天后过期", cert.name)
        };
        let input = AlertInput {
            severity: severity.into(),
            source: "cert".into(),
            kind: format!("expiry:{}", cert.id),
            title,
            detail: format!(
                "域名：{}；到期时间：{}",
                cert.domains.join(", "),
                expires_at.max(0.0) as i64
            ),
            dedupe_key: format!("cert:{}", cert.id),
        };
        let _ = ingest(home, input, InsertMode::OnlyIfClosed).await;
    }
}

async fn scan_failover(home: &FsPath) {
    let Some(db) = crate::apps::wiring::db() else { return };
    use landscape_database::failover_event::entity::{Column, Entity};

    let cursor = match load_store(home) {
        Ok(store) => store.failover_cursor,
        Err(_) => return,
    };
    let Some(cursor) = cursor else {
        // 首次运行不回溯历史事件，只把游标推到当前末尾。
        if let Ok(Some(last)) = Entity::find().order_by_desc(Column::OccurredAt).one(&db).await {
            let _guard = LOCK.lock().await;
            if let Ok(mut store) = load_store(home) {
                store.failover_cursor = Some(last.occurred_at);
                let _ = save_store(home, &store);
            }
        }
        return;
    };
    let rows = match Entity::find()
        .filter(Column::OccurredAt.gt(cursor))
        .order_by_asc(Column::OccurredAt)
        .limit(100)
        .all(&db)
        .await
    {
        Ok(rows) => rows,
        Err(_) => return,
    };
    if rows.is_empty() {
        return;
    }
    let mut max_cursor = cursor;
    for row in &rows {
        max_cursor = max_cursor.max(row.occurred_at);
        let (severity, title) = match row.event_type.as_str() {
            "both_down" => ("critical", "主备出口同时不可用".to_string()),
            "auto_failover" => ("warning", "已自动切换到备用出口".to_string()),
            "auto_failback" => ("info", "已自动切回主出口".to_string()),
            _ => continue,
        };
        let input = AlertInput {
            severity: severity.into(),
            source: "failover".into(),
            kind: row.event_type.clone(),
            title,
            detail: format!(
                "{} → {}：{}",
                row.from_egress.clone().unwrap_or_else(|| "无".into()),
                row.to_egress.clone().unwrap_or_else(|| "无".into()),
                row.reason
            ),
            dedupe_key: format!("failover:{}:{}", row.scope_id, row.event_type),
        };
        let _ = ingest(home, input, InsertMode::Dedupe).await;
    }
    let _guard = LOCK.lock().await;
    if let Ok(mut store) = load_store(home) {
        store.failover_cursor = Some(max_cursor);
        let _ = save_store(home, &store);
    }
}

/// 电源/磁盘事件 → 告警动作。恢复类事件不新开告警，只关掉同类未关闭告警，
/// 否则「已恢复」会变成又一条 alarm，把真实故障挤出视野。
#[derive(Debug, PartialEq)]
enum PowerAction {
    Insert { severity: &'static str, title: &'static str, dedupe_key: String },
    Close { prefixes: Vec<String> },
    Ignore,
}

/// 只按 `kind` 分派，不看 `level`：两个字段各说一套会互相打架，类别本身已经区分恢复与故障。
fn power_action(target: &str, kind: &str) -> PowerAction {
    let key = |suffix: &str| format!("power:{target}:{suffix}");
    match (target, kind) {
        ("ups", "ups_low_battery") => PowerAction::Insert {
            severity: "critical",
            title: "UPS 电量低",
            dedupe_key: key("ups_low_battery"),
        },
        ("ups", "ups_on_battery") => PowerAction::Insert {
            severity: "warning",
            title: "UPS 转电池供电",
            dedupe_key: key("ups_on_battery"),
        },
        ("ups", "ups_unavailable") => PowerAction::Insert {
            severity: "warning",
            title: "无法读取 UPS 状态",
            dedupe_key: key("ups_unavailable"),
        },
        ("ups", "ups_restored") => PowerAction::Close {
            prefixes: vec![key("ups_on_battery"), key("ups_low_battery"), key("ups_unavailable")],
        },
        ("disk", "smart_warn") => PowerAction::Insert {
            severity: "warning",
            title: "磁盘健康告警",
            dedupe_key: key("smart_warn"),
        },
        ("disk", "smart_unavailable") => PowerAction::Insert {
            severity: "info",
            title: "无法读取磁盘健康",
            dedupe_key: key("smart_unavailable"),
        },
        ("disk", "smart_clear") => PowerAction::Close {
            prefixes: vec![key("smart_warn"), key("smart_unavailable")],
        },
        _ => PowerAction::Ignore,
    }
}

/// 把同类告警标记为「已恢复」；用户已 ack 的只置 `resolved`、不改文案。
/// 标记 `resolved` 是让同名问题下次真发生时还能再开一条。
/// 不比时间戳：告警的 `first_at` 取入库时的墙钟，事件 `ts` 是采集时刻，两者天然错开几秒，
/// 拿它们比大小只会把该关的告警漏掉。
fn close_matching(store: &mut AlertStore, prefixes: &[String], note: &str) -> bool {
    let mut changed = false;
    for alert in store.events.iter_mut() {
        if !prefixes.iter().any(|p| p == &alert.dedupe_key) {
            continue;
        }
        if alert.acknowledged {
            if !alert.resolved {
                alert.resolved = true;
                changed = true;
            }
            continue;
        }
        alert.acknowledged = true;
        alert.resolved = true;
        let merged = format!("{}（自动确认：{note}）", alert.detail);
        alert.detail = merged.chars().take(2000).collect();
        changed = true;
    }
    changed
}

/// 首次运行（无游标）不回溯整段历史，但每类事件只认「最后一条」：
/// 稳态问题（读不到 UPS、读不到 SMART）本来就没发生过状态跳变，全跳过等于永远不告警。
/// 已经恢复过的那类事件，其恢复记录 seq 更靠后，会在同一批里把它自动确认掉。
fn pending_power_events(
    events: Vec<crate::system::power_health::PowerHealthEvent>,
    cursor: Option<u64>,
) -> (Vec<crate::system::power_health::PowerHealthEvent>, u64) {
    let latest = events.iter().map(|e| e.seq).max().unwrap_or(0);
    let mut pending: Vec<_> = match cursor {
        Some(cursor) => events.into_iter().filter(|e| e.seq > cursor).collect(),
        None => {
            let mut last: std::collections::BTreeMap<(String, String), _> =
                std::collections::BTreeMap::new();
            for event in events {
                last.insert((event.target.clone(), event.kind.clone()), event);
            }
            last.into_values().collect()
        }
    };
    pending.sort_by_key(|e| e.seq);
    (pending, latest.max(cursor.unwrap_or(0)))
}

/// 只读 power_health 落盘事件，按 `seq` 增量转发，不重复探测、不改电源模块状态。
async fn scan_power_health(home: &FsPath) {
    let events = crate::system::power_health::load_events();
    scan_power_events(home, events).await;
}

async fn scan_power_events(
    home: &FsPath,
    events: Vec<crate::system::power_health::PowerHealthEvent>,
) {
    if events.is_empty() {
        return;
    }
    let Ok(store) = load_store(home) else {
        return;
    };
    let (pending, latest) = pending_power_events(events, store.power_cursor);
    for event in &pending {
        match power_action(&event.target, &event.kind) {
            PowerAction::Insert { severity, title, dedupe_key } => {
                let input = AlertInput {
                    severity: severity.to_string(),
                    source: "power".into(),
                    kind: event.kind.clone(),
                    title: title.to_string(),
                    detail: event.detail.clone(),
                    dedupe_key,
                };
                let _ = ingest(home, input, InsertMode::OnlyWhileUnresolved).await;
            }
            PowerAction::Close { prefixes } => {
                let _guard = LOCK.lock().await;
                let Ok(mut store) = load_store(home) else {
                    continue;
                };
                if close_matching(&mut store, &prefixes, &event.detail) {
                    let _ = save_store(home, &store);
                }
            }
            PowerAction::Ignore => {}
        }
    }
    let _guard = LOCK.lock().await;
    if let Ok(mut store) = load_store(home) {
        let next = store.power_cursor.unwrap_or(0).max(latest);
        if store.power_cursor != Some(next) {
            store.power_cursor = Some(next);
            let _ = save_store(home, &store);
        }
    }
}

/// 导出目标的告警门槛。syslog 是逐条投递、偶发一两条失败很正常，攒到 5 条
/// 才算「接收端真的不通」；flow 是一轮一整包，连续两轮失败就已经过半分钟没
/// 有数据出去，值得报。
const SYSLOG_FAILURE_THRESHOLD: u64 = 5;
const FLOW_FAILURE_THRESHOLD: u64 = 2;

async fn close_matched(home: &FsPath, prefixes: &[String], note: &str) {
    let _guard = LOCK.lock().await;
    let Ok(mut store) = load_store(home) else {
        return;
    };
    if close_matching(&mut store, prefixes, note) {
        let _ = save_store(home, &store);
    }
}

/// 一轮扫描要做的动作。抽成纯函数是为了能直接喂计数做单测——真正的
/// 扫描只负责取状态、执行、落盘。
#[derive(Debug, Default)]
struct ObservabilityPlan {
    open: Vec<AlertInput>,
    /// (dedupe_key, 自动确认时附在当前事件上的说明)
    close: Vec<(String, String)>,
}

fn observability_plan(
    config: &landscape_common::observability::ObservabilityConfig,
    syslog: &landscape_common::observability::syslog::SyslogRuntimeStatus,
    flow: &crate::system::observability::flow::FlowExportStatus,
) -> ObservabilityPlan {
    let mut plan = ObservabilityPlan::default();

    let syslog_key = "observability:syslog".to_string();
    if config.syslog.enabled && syslog.consecutive_failures >= SYSLOG_FAILURE_THRESHOLD {
        plan.open.push(AlertInput {
            severity: "warning".into(),
            source: "observability".into(),
            kind: "syslog_unreachable".into(),
            title: "远程 syslog 持续投递失败".into(),
            detail: format!(
                "目标 {}:{} 连续 {} 条投递失败（每条已按 200ms / 1s 退避重试两次，累计重试 {} 次）；最后错误：{}",
                config.syslog.target,
                config.syslog.port,
                syslog.consecutive_failures,
                syslog.retried,
                syslog.last_error.as_deref().unwrap_or("（未记录）")
            ),
            dedupe_key: syslog_key.clone(),
        });
    } else if syslog.consecutive_failures == 0 {
        plan.close.push((syslog_key, "远程 syslog 投递已恢复".into()));
    }

    let flow_key = "observability:flow".to_string();
    if config.flow.enabled && flow.consecutive_failures >= FLOW_FAILURE_THRESHOLD {
        plan.open.push(AlertInput {
            severity: "warning".into(),
            source: "observability".into(),
            kind: "flow_export_failed".into(),
            title: "NetFlow 导出持续失败".into(),
            detail: format!(
                "收集器 {}:{} 连续 {} 轮导出失败（每 {} 秒一轮，约 {} 秒无数据发出）；最后错误：{}",
                config.flow.collector,
                config.flow.port,
                flow.consecutive_failures,
                config.flow.interval_secs,
                flow.consecutive_failures.saturating_mul(config.flow.interval_secs),
                flow.last_error.as_deref().unwrap_or("（未记录）")
            ),
            dedupe_key: flow_key.clone(),
        });
    } else if flow.consecutive_failures == 0 {
        plan.close.push((flow_key, "NetFlow 导出已恢复".into()));
    }

    plan
}

/// 只读导出器的运行计数，连续失败越线就开告警、回到 0 就自动确认。
/// 这里不碰导出器状态，也不触发一次真实发送——探测是设置页「测试」按钮的事。
async fn scan_observability(home: &FsPath) {
    let config = landscape_common::observability::current();
    let syslog = landscape_common::observability::syslog::status(&config.syslog);
    let flow = crate::system::observability::flow::status(&config.flow);
    let plan = observability_plan(&config, &syslog, &flow);
    for input in plan.open {
        let _ = ingest(home, input, InsertMode::OnlyWhileUnresolved).await;
    }
    for (key, note) in plan.close {
        close_matched(home, &[key], &note).await;
    }
}

async fn scan_once(home: &FsPath, app: &LandscapeApp, tick: u64) {
    let settings = match load_settings(home) {
        Ok(settings) => settings,
        Err(_) => return,
    };
    if !settings.enabled {
        return;
    }
    scan_disk(home, &settings).await;
    if tick.is_multiple_of(10) {
        scan_certs(app, home, &settings).await;
    }
    scan_failover(home).await;
    scan_power_health(home).await;
    scan_observability(home).await;
}

/// 启动 60s 周期扫描。磁盘与 failover 每分钟，证书每 10 分钟。
pub fn start(home: PathBuf, app: LandscapeApp) {
    spawn_task("alerts.scanner", async move {
        let mut tick = 0u64;
        loop {
            scan_once(&home, &app, tick).await;
            tick = tick.wrapping_add(1);
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

pub fn get_alert_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(list_alerts))
        .routes(routes!(get_alert_status))
        .routes(routes!(ingest_alert_event))
        .routes(routes!(ack_alert))
        .routes(routes!(ack_all_alerts))
        .routes(routes!(silence_alert))
        .routes(routes!(get_alert_settings))
        .routes(routes!(save_alert_settings))
        .routes(routes!(get_alert_webhook))
        .routes(routes!(save_alert_webhook))
        .routes(routes!(test_alert_webhook))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::power_health::PowerHealthEvent;

    fn input(severity: &str, kind: &str) -> AlertInput {
        AlertInput {
            severity: severity.into(),
            source: "test".into(),
            kind: kind.into(),
            title: format!("event {kind}"),
            detail: String::new(),
            dedupe_key: String::new(),
        }
    }

    #[test]
    fn merge_within_window_and_reopen() {
        let mut store = AlertStore::default();
        let (first, new) =
            insert_event(&mut store, input("warning", "wan"), InsertMode::Dedupe).unwrap();
        assert!(new);
        let (second, new) =
            insert_event(&mut store, input("critical", "wan"), InsertMode::Dedupe).unwrap();
        assert!(!new);
        assert_eq!(store.events.len(), 1);
        assert_eq!(second.id, first.id);
        assert_eq!(second.count, 2);
        assert_eq!(second.severity, "critical");
        assert!(!second.acknowledged);
    }

    #[test]
    fn only_if_closed_skips_open_event() {
        let mut store = AlertStore::default();
        assert!(
            insert_event(&mut store, input("warning", "root"), InsertMode::OnlyIfClosed).is_some()
        );
        assert!(
            insert_event(&mut store, input("warning", "root"), InsertMode::OnlyIfClosed).is_none()
        );
        store.events[0].acknowledged = true;
        assert!(
            insert_event(&mut store, input("warning", "root"), InsertMode::OnlyIfClosed).is_some()
        );
    }

    #[test]
    fn invalid_severity_is_rejected() {
        assert!(normalize_input(input("fatal", "wan")).is_err());
        assert!(normalize_input(input("INFO", "wan")).is_ok());
    }

    #[test]
    fn webhook_url_and_secret_validation() {
        assert!(validate_webhook_url("ftp://example.com", true).is_err());
        assert!(validate_webhook_url("http://127.0.0.1:9000/hook", true).is_ok());
        assert!(validate_webhook_url("http://user:pass@example.com/hook", true).is_err());
        assert!(validate_webhook_url("", false).is_ok());
        assert!(validate_webhook_url("", true).is_err());
    }

    #[test]
    fn signature_is_stable_and_bound_to_timestamp() {
        let a = webhook_signature("secret", 100, "{\"a\":1}");
        let b = webhook_signature("secret", 100, "{\"a\":1}");
        let c = webhook_signature("secret", 101, "{\"a\":1}");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn store_round_trip_uses_private_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(AlertStore::default().version, 1);
        let mut store = AlertStore::default();
        insert_event(&mut store, input("info", "x"), InsertMode::Dedupe).unwrap();
        save_store(dir.path(), &store).unwrap();
        let loaded = load_store(dir.path()).unwrap();
        assert_eq!(loaded.events.len(), 1);
        let mode =
            fs::metadata(dir.path().join(ALERT_DIR).join(STORE_FILE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn maintenance_window_only_blocks_inside_enabled_range() {
        let mut settings = AlertSettings {
            maintenance: MaintenanceWindow {
                enabled: true,
                start_at: Some(1000),
                end_at: Some(2000),
                note: "upgrade".into(),
            },
            ..AlertSettings::default()
        };
        assert!(!maintenance_active(&settings, 999));
        assert!(maintenance_active(&settings, 1000));
        assert!(maintenance_active(&settings, 1999));
        assert!(!maintenance_active(&settings, 2000));
        settings.maintenance.enabled = false;
        assert!(!maintenance_active(&settings, 1500));
    }

    #[test]
    fn maintenance_window_validation_rejects_missing_and_long_ranges() {
        let mut window = MaintenanceWindow {
            enabled: true,
            start_at: Some(100),
            end_at: None,
            note: String::new(),
        };
        assert!(validate_maintenance(&window).is_err());
        window.end_at = Some(100);
        assert!(validate_maintenance(&window).is_err());
        window.end_at = Some(100 + 7 * 86400 + 1);
        assert!(validate_maintenance(&window).is_err());
        window.end_at = Some(100 + 3600);
        assert!(validate_maintenance(&window).is_ok());
        window.enabled = false;
        window.end_at = None;
        assert!(validate_maintenance(&window).is_ok());
    }

    fn power_event(seq: u64, ts: u64, target: &str, kind: &str, level: &str) -> PowerHealthEvent {
        PowerHealthEvent {
            seq,
            ts,
            target: target.into(),
            kind: kind.into(),
            level: level.into(),
            detail: format!("{kind} @{ts}"),
        }
    }

    #[test]
    fn power_events_map_to_expected_actions() {
        assert_eq!(
            power_action("ups", "ups_low_battery"),
            PowerAction::Insert {
                severity: "critical",
                title: "UPS 电量低",
                dedupe_key: "power:ups:ups_low_battery".into(),
            }
        );
        assert_eq!(
            power_action("ups", "ups_on_battery"),
            PowerAction::Insert {
                severity: "warning",
                title: "UPS 转电池供电",
                dedupe_key: "power:ups:ups_on_battery".into(),
            }
        );
        assert_eq!(
            power_action("ups", "ups_restored"),
            PowerAction::Close {
                prefixes: vec![
                    "power:ups:ups_on_battery".into(),
                    "power:ups:ups_low_battery".into(),
                    "power:ups:ups_unavailable".into(),
                ],
            }
        );
        assert_eq!(
            power_action("disk", "smart_clear"),
            PowerAction::Close {
                prefixes: vec![
                    "power:disk:smart_warn".into(),
                    "power:disk:smart_unavailable".into(),
                ],
            }
        );
        assert_eq!(power_action("ups", "unknown_kind"), PowerAction::Ignore);
        let disk_warn = power_action("disk", "smart_warn");
        assert!(matches!(disk_warn, PowerAction::Insert { severity: "warning", .. }));
    }

    #[test]
    fn first_run_takes_last_event_per_kind_then_replays_incrementally() {
        let backlog = vec![
            power_event(1, 100, "ups", "ups_on_battery", "warning"),
            power_event(2, 200, "ups", "ups_restored", "recovered"),
            power_event(3, 300, "disk", "smart_warn", "warning"),
            power_event(4, 400, "disk", "smart_warn", "warning"),
        ];
        let (mut pending, latest) = pending_power_events(backlog.clone(), None);
        assert_eq!(latest, 4);
        // 每类（target + kind）只留最后一条：两次 smart_warn 只剩 seq 4，恢复记录照旧进批，
        // 好在同一批里把 ups 的告警自动确认掉。
        assert_eq!(pending.len(), 3);
        let seqs: Vec<u64> = {
            pending.sort_by_key(|e| e.seq);
            pending.iter().map(|e| e.seq).collect()
        };
        assert_eq!(seqs, vec![1, 2, 4]);

        let mut more = backlog;
        more.push(power_event(5, 500, "ups", "ups_low_battery", "critical"));
        let (pending, latest) = pending_power_events(more, Some(4));
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].seq, 5);
        assert_eq!(latest, 5);
    }

    fn export_config() -> landscape_common::observability::ObservabilityConfig {
        let mut config = landscape_common::observability::ObservabilityConfig::default();
        config.syslog.enabled = true;
        config.syslog.target = "127.0.0.1".into();
        config.syslog.port = 5514;
        config.flow.enabled = true;
        config.flow.collector = "127.0.0.1".into();
        config.flow.port = 9995;
        config.flow.interval_secs = 30;
        config
    }

    fn syslog_status(
        failures: u64,
        retried: u64,
    ) -> landscape_common::observability::syslog::SyslogRuntimeStatus {
        landscape_common::observability::syslog::SyslogRuntimeStatus {
            consecutive_failures: failures,
            retried,
            last_error: Some("发送到 127.0.0.1:5514 失败：Connection refused".into()),
            ..landscape_common::observability::syslog::status(
                &landscape_common::observability::SyslogConfig::default(),
            )
        }
    }

    fn flow_status(failures: u64) -> crate::system::observability::flow::FlowExportStatus {
        crate::system::observability::flow::FlowExportStatus {
            consecutive_failures: failures,
            last_error: Some("发送到 127.0.0.1:9995 失败：Connection refused".into()),
            ..Default::default()
        }
    }

    #[test]
    fn observability_thresholds_hold_until_failures_pile_up() {
        let config = export_config();

        // 未越线：一次都不报，避免偶发抖动刷告警。
        let calm = observability_plan(&config, &syslog_status(4, 4), &flow_status(1));
        assert!(calm.open.is_empty(), "没到门槛就不该开告警");

        // syslog 到 5 条、flow 到 2 轮：各开一条 warning，去重键按协议区分。
        let hot = observability_plan(&config, &syslog_status(5, 5), &flow_status(2));
        assert_eq!(hot.open.len(), 2);
        assert_eq!(hot.open[0].dedupe_key, "observability:syslog");
        assert_eq!(hot.open[0].severity, "warning");
        assert!(hot.open[0].detail.contains("127.0.0.1:5514"), "{}", hot.open[0].detail);
        assert!(hot.open[0].detail.contains("累计重试 5 次"), "{}", hot.open[0].detail);
        assert_eq!(hot.open[1].dedupe_key, "observability:flow");
        assert!(hot.open[1].detail.contains("约 60 秒"), "{}", hot.open[1].detail);
        assert!(hot.close.is_empty());
    }

    #[test]
    fn observability_closes_only_after_counters_reset() {
        let config = export_config();
        let plan = observability_plan(&config, &syslog_status(0, 0), &flow_status(0));
        assert!(plan.open.is_empty());
        let keys: Vec<&str> = plan.close.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, vec!["observability:syslog", "observability:flow"]);

        // 关掉开关后即使残留计数也不该再开告警，计数清零才收尾。
        let mut off = export_config();
        off.flow.enabled = false;
        let plan = observability_plan(&off, &syslog_status(9, 9), &flow_status(0));
        assert_eq!(plan.open.len(), 1, "只剩 syslog 一条");
        assert_eq!(plan.close.len(), 1);
        assert_eq!(plan.close[0].0, "observability:flow");
    }

    #[tokio::test]
    async fn scan_forwards_power_events_and_autocloses_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();

        // 首次扫描不回溯整段历史，但每类事件取最后一条：稳态问题（读不到 UPS）才算得出告警。
        scan_power_events(home, vec![power_event(1, 100, "ups", "ups_unavailable", "warning")])
            .await;
        let store = load_store(home).unwrap();
        assert_eq!(store.events.len(), 1);
        assert_eq!(store.events[0].kind, "ups_unavailable");
        assert_eq!(store.power_cursor, Some(1));

        // 游标之后的新事件入库，源一律为 power，去重键按 target + kind 区分。
        scan_power_events(
            home,
            vec![
                power_event(1, 100, "ups", "ups_unavailable", "warning"),
                power_event(2, 200, "ups", "ups_on_battery", "warning"),
                power_event(3, 300, "ups", "ups_low_battery", "critical"),
                power_event(4, 400, "disk", "smart_warn", "warning"),
            ],
        )
        .await;
        let store = load_store(home).unwrap();
        assert_eq!(store.events.len(), 4);
        assert!(store.events.iter().all(|e| e.source == "power"));
        assert_eq!(store.power_cursor, Some(4));
        assert!(store.events.iter().any(|e| e.severity == "critical"));

        // 恢复事件不再新开告警，只把同类未关闭告警自动确认；无关类别不受影响。
        scan_power_events(home, vec![power_event(5, 500, "ups", "ups_restored", "recovered")])
            .await;
        let store = load_store(home).unwrap();
        assert_eq!(store.events.len(), 4);
        let ups_alerts: Vec<_> =
            store.events.iter().filter(|e| e.dedupe_key.starts_with("power:ups:")).collect();
        assert_eq!(ups_alerts.len(), 3);
        assert!(ups_alerts.iter().all(|e| e.acknowledged && e.detail.contains("自动确认")));
        let disk = store.events.iter().find(|e| e.kind == "smart_warn").unwrap();
        assert!(!disk.acknowledged);
        assert_eq!(store.power_cursor, Some(5));

        // 重复扫描同一批事件不再产生新告警。
        scan_power_events(home, vec![power_event(5, 500, "ups", "ups_restored", "recovered")])
            .await;
        assert_eq!(load_store(home).unwrap().events.len(), 4);
    }

    /// 重启会重新采集出同样的「读不到 UPS」事件；没恢复之前不能再开一条，也不能把已 ack 的重新点开。
    #[tokio::test]
    async fn unchanged_state_replay_does_not_reopen_acked_power_alert() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();

        scan_power_events(home, vec![power_event(1, 100, "ups", "ups_unavailable", "warning")])
            .await;
        let event = load_store(home).unwrap().events[0].clone();
        assert!(!event.resolved);

        // 用户 ack 之后，重启重放同一状态（seq 前进）不应再开新告警，也不应把 ack 撤掉。
        {
            let mut store = load_store(home).unwrap();
            store.events[0].acknowledged = true;
            save_store(home, &store).unwrap();
        }
        scan_power_events(
            home,
            vec![
                power_event(1, 100, "ups", "ups_unavailable", "warning"),
                power_event(2, 200, "ups", "ups_unavailable", "warning"),
            ],
        )
        .await;
        let store = load_store(home).unwrap();
        assert_eq!(store.events.len(), 1);
        assert!(store.events[0].acknowledged);
        assert!(!store.events[0].resolved);
        assert_eq!(store.power_cursor, Some(2));

        // 真恢复之后同一问题再出现，才算新告警。
        scan_power_events(home, vec![power_event(3, 300, "ups", "ups_restored", "ok")]).await;
        let store = load_store(home).unwrap();
        assert!(store.events[0].resolved);
        assert!(store.events[0].acknowledged);

        scan_power_events(home, vec![power_event(4, 400, "ups", "ups_unavailable", "warning")])
            .await;
        let store = load_store(home).unwrap();
        assert_eq!(store.events.len(), 2);
        let fresh = store.events.iter().find(|e| !e.resolved).unwrap();
        assert!(!fresh.acknowledged);
    }
}
