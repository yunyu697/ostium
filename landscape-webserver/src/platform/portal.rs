//! Unified application portal: registry, one-time ticket bridge and path-prefix reverse proxy.
//!
//! The panel already owns a session for `/api/v1`. Third-party web UIs cannot send the
//! `Authorization: Bearer` header, so the portal issues a one-time ticket which is exchanged
//! for an HttpOnly, per-app cookie scoped to `/portal/<id>`. The proxy then forwards requests
//! to the loopback upstream and rewrites `Location` / `Set-Cookie` back into the portal path.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, Path, Request};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiPath, ApiQuery};

const PORTAL_CONFIG_VERSION: u32 = 1;
const PORTAL_TICKET_TTL: Duration = Duration::from_secs(60);
const PORTAL_SESSION_TTL: Duration = Duration::from_secs(8 * 3600);
const PORTAL_COOKIE_PREFIX: &str = "ostium_portal_";
const PORTAL_BODY_LIMIT: usize = 32 * 1024 * 1024;
const PORTAL_UPSTREAM_TIMEOUT: Duration = Duration::from_secs(60);

static PORTAL_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
static PORTAL_TICKETS: Lazy<Mutex<HashMap<String, PortalTicket>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static PORTAL_SESSIONS: Lazy<Mutex<HashMap<String, PortalSession>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PortalApp {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    pub port: u16,
    /// `proxy` keeps the app behind the portal path; `direct` only records a LAN link.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// `loopback` means the upstream listens on 127.0.0.1 only and must use proxy mode;
    /// `lan` means it is reachable from the LAN. Defaults to `lan` for old config files.
    #[serde(default = "default_upstream_bind")]
    pub upstream_bind: String,
    #[serde(default = "default_base_path")]
    pub base_path: String,
    #[serde(default = "default_health_path")]
    pub health_path: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_mode() -> String {
    "proxy".to_string()
}
fn default_upstream_bind() -> String {
    "lan".to_string()
}
fn default_base_path() -> String {
    "/".to_string()
}
fn default_health_path() -> String {
    "/".to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct PortalAppView {
    #[serde(flatten)]
    pub app: PortalApp,
    pub upstream_open: bool,
    pub open_path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct PortalConfigFile {
    version: u32,
    apps: Vec<PortalApp>,
}

#[derive(Clone, Debug)]
struct PortalTicket {
    app_id: String,
    expires: Instant,
}

#[derive(Clone, Debug)]
struct PortalSession {
    app_id: String,
    expires: Instant,
}

#[derive(Debug, Deserialize)]
struct PortalQuery {
    #[serde(default)]
    ticket: Option<String>,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join("platform").join("portal.json")
}

fn default_apps() -> Vec<PortalApp> {
    vec![
        PortalApp {
            id: "adguard".to_string(),
            name: "AdGuard Home".to_string(),
            summary: "DNS 过滤、查询日志与拦截统计".to_string(),
            port: 3000,
            mode: "proxy".to_string(),
            upstream_bind: "loopback".to_string(),
            base_path: "/".to_string(),
            health_path: "/".to_string(),
            enabled: true,
        },
        PortalApp {
            id: "netdata".to_string(),
            name: "netdata".to_string(),
            summary: "主机与容器实时监控".to_string(),
            port: 19999,
            mode: "proxy".to_string(),
            upstream_bind: "loopback".to_string(),
            base_path: "/".to_string(),
            health_path: "/".to_string(),
            enabled: true,
        },
        PortalApp {
            id: "homeassistant".to_string(),
            name: "Home Assistant".to_string(),
            summary: "外部主机上的智能家居面板，仅登记直连入口".to_string(),
            port: 8123,
            mode: "direct".to_string(),
            upstream_bind: "lan".to_string(),
            base_path: "/".to_string(),
            health_path: "/".to_string(),
            enabled: false,
        },
    ]
}

fn load_apps() -> Vec<PortalApp> {
    let path = config_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return default_apps();
    };
    match serde_json::from_str::<PortalConfigFile>(&raw) {
        Ok(file) => file.apps,
        Err(err) => {
            tracing::warn!("portal config {} is invalid: {err}", path.display());
            default_apps()
        }
    }
}

fn save_apps(apps: &[PortalApp]) -> Result<(), String> {
    let path = config_path();
    let dir = path.parent().ok_or_else(|| "portal config path has no parent".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let body = serde_json::to_vec_pretty(&PortalConfigFile {
        version: PORTAL_CONFIG_VERSION,
        apps: apps.to_vec(),
    })
    .map_err(|e| format!("serialize portal config: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &body).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

fn normalize_id(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_ascii_lowercase();
    if id.len() < 2 || id.len() > 32 {
        return Err("ID 长度需为 2-32 个字符".to_string());
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("ID 只允许小写字母、数字和连字符".to_string());
    }
    if id.starts_with('-') || id.ends_with('-') {
        return Err("ID 不能以连字符开头或结尾".to_string());
    }
    Ok(id)
}

fn normalize_path(raw: &str, field: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > 64 {
        return Err(format!("{field} 长度需为 1-64 个字符"));
    }
    if !value.starts_with('/') {
        return Err(format!("{field} 必须以 / 开头"));
    }
    if value.contains("..") || value.chars().any(char::is_whitespace) {
        return Err(format!("{field} 不能包含 .. 或空白"));
    }
    Ok(value.to_string())
}

fn normalize_app(mut app: PortalApp) -> Result<PortalApp, String> {
    app.id = normalize_id(&app.id)?;
    app.name = app.name.trim().to_string();
    if app.name.is_empty() || app.name.len() > 64 {
        return Err("名称长度需为 1-64 个字符".to_string());
    }
    app.summary = app.summary.trim().to_string();
    if app.summary.chars().count() > 160 {
        return Err("说明最多 160 个字符".to_string());
    }
    if app.port == 0 {
        return Err("端口需为 1-65535".to_string());
    }
    app.mode = app.mode.trim().to_ascii_lowercase();
    if app.mode != "proxy" && app.mode != "direct" {
        return Err("模式只能是 proxy 或 direct".to_string());
    }
    app.upstream_bind = app.upstream_bind.trim().to_ascii_lowercase();
    if app.upstream_bind != "loopback" && app.upstream_bind != "lan" {
        return Err("上游绑定范围只能是 loopback 或 lan".to_string());
    }
    if app.upstream_bind == "loopback" && app.mode == "direct" {
        return Err("上游只监听 127.0.0.1 的应用必须使用代理模式".to_string());
    }
    app.base_path = normalize_path(&app.base_path, "上游路径")?;
    app.health_path = normalize_path(&app.health_path, "健康路径")?;
    Ok(app)
}

/// 更新接口只用路径里的 id：请求体自带的 id 一律忽略，id 建后不可改。
fn apply_update_identity(path_id: &str, mut input: PortalApp) -> Result<PortalApp, String> {
    let id = normalize_id(path_id)?;
    input.id = id;
    normalize_app(input)
}

fn validate_unique(
    apps: &[PortalApp],
    candidate: &PortalApp,
    skip_id: Option<&str>,
) -> Result<(), String> {
    for app in apps {
        if Some(app.id.as_str()) == skip_id {
            continue;
        }
        if app.id == candidate.id {
            return Err(format!("ID {} 已被占用", candidate.id));
        }
        if app.port == candidate.port {
            return Err(format!("端口 {} 已被 {} 占用", candidate.port, app.name));
        }
    }
    Ok(())
}

fn random_token() -> String {
    rand::rng().sample_iter(rand::distr::Alphanumeric).take(48).map(char::from).collect()
}

fn portal_cookie_name(app_id: &str) -> String {
    format!("{PORTAL_COOKIE_PREFIX}{app_id}")
}

async fn issue_ticket(app_id: &str) -> String {
    let now = Instant::now();
    let token = random_token();
    let mut tickets = PORTAL_TICKETS.lock().await;
    tickets.retain(|_, ticket| ticket.expires > now);
    tickets.insert(
        token.clone(),
        PortalTicket {
            app_id: app_id.to_string(),
            expires: now + PORTAL_TICKET_TTL,
        },
    );
    token
}

async fn take_ticket(token: &str) -> Option<String> {
    let now = Instant::now();
    let mut tickets = PORTAL_TICKETS.lock().await;
    tickets.retain(|_, ticket| ticket.expires > now);
    let ticket = tickets.remove(token)?;
    if ticket.expires <= now {
        return None;
    }
    Some(ticket.app_id)
}

async fn issue_session(app_id: &str) -> String {
    let now = Instant::now();
    let token = random_token();
    let mut sessions = PORTAL_SESSIONS.lock().await;
    sessions.retain(|_, session| session.expires > now);
    sessions.insert(
        token.clone(),
        PortalSession {
            app_id: app_id.to_string(),
            expires: now + PORTAL_SESSION_TTL,
        },
    );
    token
}

async fn session_valid(app_id: &str, token: &str) -> bool {
    let now = Instant::now();
    let mut sessions = PORTAL_SESSIONS.lock().await;
    sessions.retain(|_, session| session.expires > now);
    sessions
        .get(token)
        .map(|session| session.app_id == app_id && session.expires > now)
        .unwrap_or(false)
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|part| {
        let part = part.trim();
        let (key, value) = part.split_once('=')?;
        (key.trim() == name).then(|| value.trim().to_string())
    })
}

fn session_cookie(app_id: &str, token: &str) -> String {
    format!(
        "{name}={token}; Path=/portal/{app_id}/; HttpOnly; Secure; SameSite=Lax; Max-Age={age}",
        name = portal_cookie_name(app_id),
        age = PORTAL_SESSION_TTL.as_secs()
    )
}

fn strip_query_param(query: Option<&str>, key: &str) -> Option<String> {
    let mut kept = Vec::new();
    for pair in query?.split('&') {
        if pair.is_empty() {
            continue;
        }
        let k = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
        if k != key {
            kept.push(pair);
        }
    }
    (!kept.is_empty()).then(|| kept.join("&"))
}

fn unauthorized_page(message: &str) -> Response {
    let escaped = message.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    (
        StatusCode::UNAUTHORIZED,
        Html(format!(
            "<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>需要授权</title>\
             <body style=\"font-family:system-ui,-apple-system,sans-serif;max-width:560px;margin:12vh auto;padding:0 24px;color:#1f2937\">\
             <h1 style=\"font-size:20px;margin:0 0 12px\">需要授权</h1>\
             <p style=\"margin:0 0 16px;line-height:1.6\">{escaped}</p>\
             <a href=\"/portal\" style=\"color:#2563eb\">返回应用门户</a></body></html>"
        )),
    )
        .into_response()
}

async fn upstream_open(port: u16) -> bool {
    let addr = format!("127.0.0.1:{port}");
    tokio::time::timeout(Duration::from_millis(600), TcpStream::connect(&addr))
        .await
        .ok()
        .and_then(Result::ok)
        .is_some()
}

fn view(app: PortalApp, upstream_open: bool) -> PortalAppView {
    PortalAppView {
        open_path: format!("/portal/{}/", app.id),
        app,
        upstream_open,
    }
}

#[utoipa::path(
    get,
    path = "/portal",
    tag = "Platform",
    summary = "List portal apps",
    responses((status = 200, description = "Portal registry", body = Value))
)]
pub async fn list_portal_apps() -> Json<Value> {
    let apps = load_apps();
    let mut views = Vec::with_capacity(apps.len());
    for app in apps {
        let is_open = upstream_open(app.port).await;
        views.push(view(app, is_open));
    }
    Json(json!({ "apps": views }))
}

#[utoipa::path(
    post,
    path = "/portal/apps",
    tag = "Platform",
    summary = "Create a portal app",
    request_body = Value,
    responses((status = 200, description = "Created app", body = Value))
)]
pub async fn create_portal_app(Json(input): Json<PortalApp>) -> Response {
    let _guard = PORTAL_LOCK.lock().await;
    let candidate = match normalize_app(input) {
        Ok(app) => app,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
        }
    };
    let mut apps = load_apps();
    if let Err(message) = validate_unique(&apps, &candidate, None) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
    }
    apps.push(candidate.clone());
    if let Err(message) = save_apps(&apps) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": message })))
            .into_response();
    }
    Json(json!({ "app": view(candidate.clone(), upstream_open(candidate.port).await) }))
        .into_response()
}

#[utoipa::path(
    put,
    path = "/portal/apps/{id}",
    tag = "Platform",
    summary = "Update a portal app",
    params(("id" = String, Path, description = "Portal app id")),
    request_body = Value,
    responses((status = 200, description = "Updated app", body = Value))
)]
pub async fn update_portal_app(Path(id): Path<String>, Json(input): Json<PortalApp>) -> Response {
    let _guard = PORTAL_LOCK.lock().await;
    let candidate = match apply_update_identity(&id, input) {
        Ok(app) => app,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
        }
    };
    let id = candidate.id.clone();
    let mut apps = load_apps();
    let Some(index) = apps.iter().position(|app| app.id == id) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "message": "应用不存在" }))).into_response();
    };
    if let Err(message) = validate_unique(&apps, &candidate, Some(&id)) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
    }
    apps[index] = candidate.clone();
    if let Err(message) = save_apps(&apps) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": message })))
            .into_response();
    }
    Json(json!({ "app": view(candidate.clone(), upstream_open(candidate.port).await) }))
        .into_response()
}

#[utoipa::path(
    delete,
    path = "/portal/apps/{id}",
    tag = "Platform",
    summary = "Delete a portal app",
    params(("id" = String, Path, description = "Portal app id")),
    responses((status = 200, description = "Deleted"))
)]
pub async fn delete_portal_app(Path(id): Path<String>) -> Response {
    let _guard = PORTAL_LOCK.lock().await;
    let id = match normalize_id(&id) {
        Ok(id) => id,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
        }
    };
    let mut apps = load_apps();
    let Some(index) = apps.iter().position(|app| app.id == id) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "message": "应用不存在" }))).into_response();
    };
    apps.remove(index);
    if let Err(message) = save_apps(&apps) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": message })))
            .into_response();
    }
    Json(json!({ "deleted": id })).into_response()
}

#[utoipa::path(
    post,
    path = "/portal/ticket/{id}",
    tag = "Platform",
    summary = "Issue a one-time portal ticket",
    params(("id" = String, Path, description = "Portal app id")),
    responses((status = 200, description = "Ticket", body = Value))
)]
pub async fn portal_ticket(Path(id): Path<String>) -> Response {
    let id = match normalize_id(&id) {
        Ok(id) => id,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "message": message }))).into_response();
        }
    };
    let Some(app) = load_apps().into_iter().find(|app| app.id == id && app.enabled) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "message": "应用未启用或不存在" })))
            .into_response();
    };
    if app.mode != "proxy" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "该应用配置为直连模式，无需门户票据" })),
        )
            .into_response();
    }
    let ticket = issue_ticket(&id).await;
    Json(json!({
        "ticket": ticket,
        "expires_in": PORTAL_TICKET_TTL.as_secs(),
        "open_path": format!("/portal/{id}/"),
    }))
    .into_response()
}

pub fn get_portal_api_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(list_portal_apps))
        .routes(routes!(create_portal_app))
        .routes(routes!(update_portal_app))
        .routes(routes!(delete_portal_app))
        .routes(routes!(portal_ticket))
}

/// Routes served on the panel origin, outside `/api`.
pub fn get_portal_page_router() -> Router {
    Router::new()
        .route("/portal/{id}", get(proxy_portal_root))
        .route("/portal/{id}/", any(proxy_portal_slash))
        .route("/portal/{id}/{*rest}", any(proxy_portal))
}

async fn proxy_portal_slash(
    Path(id): Path<String>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    ApiQuery(query): ApiQuery<PortalQuery>,
    req: Request<Body>,
) -> Response {
    proxy_portal(
        ApiPath::<(String, String)>((id, String::new())),
        ConnectInfo(peer),
        ApiQuery(query),
        req,
    )
    .await
}

async fn proxy_portal_root(Path(id): Path<String>, req: Request<Body>) -> Response {
    let id = match normalize_id(&id) {
        Ok(id) => id,
        Err(message) => return (StatusCode::NOT_FOUND, message).into_response(),
    };
    let location = match req.uri().query() {
        Some(query) => format!("/portal/{id}/?{query}"),
        None => format!("/portal/{id}/"),
    };
    axum::response::Redirect::temporary(&location).into_response()
}

fn rewrite_set_cookie(raw: &str, app_id: &str) -> String {
    let prefix = format!("/portal/{app_id}/");
    let mut parts = Vec::new();
    let mut has_path = false;
    for (index, attr) in raw.split(';').enumerate() {
        let attr = attr.trim();
        if index == 0 {
            parts.push(attr.to_string());
            continue;
        }
        let lower = attr.to_ascii_lowercase();
        if lower.starts_with("path=") {
            has_path = true;
            let old = attr[5..].trim();
            let new_path = if old.starts_with(&prefix) {
                old.to_string()
            } else if old == "/" || old.is_empty() {
                prefix.clone()
            } else if old.starts_with('/') {
                format!("{prefix}{}", old.trim_start_matches('/'))
            } else {
                prefix.clone()
            };
            parts.push(format!("Path={new_path}"));
            continue;
        }
        if lower.starts_with("domain=") {
            // A cookie issued by a loopback upstream must be scoped to the panel origin.
            continue;
        }
        if !attr.is_empty() {
            parts.push(attr.to_string());
        }
    }
    if !has_path {
        parts.push(format!("Path={prefix}"));
    }
    parts.join("; ")
}

fn rewrite_location(raw: &str, app_id: &str, port: u16) -> String {
    let prefix = format!("/portal/{app_id}");
    if raw.starts_with(&prefix) {
        return raw.to_string();
    }
    for base in [
        format!("http://127.0.0.1:{port}"),
        format!("https://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        format!("https://localhost:{port}"),
    ] {
        if let Some(rest) = raw.strip_prefix(&base) {
            return format!("{prefix}{rest}");
        }
    }
    if raw.starts_with('/') {
        return format!("{prefix}{raw}");
    }
    raw.to_string()
}

fn portal_client() -> reqwest::Result<reqwest::Client> {
    // 上游的 302/303 必须原样交给浏览器，由门户改写 Location；
    // 跟着跳会在丢失上游 Cookie 的情况下再次请求，登录页直接变成 401。
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(PORTAL_UPSTREAM_TIMEOUT)
        .build()
}

fn is_hop_by_hop(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "content-length"
            | "accept-encoding"
    )
}

async fn proxy_portal(
    ApiPath((id, rest)): ApiPath<(String, String)>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    ApiQuery(query): ApiQuery<PortalQuery>,
    req: Request<Body>,
) -> Response {
    let id = match normalize_id(&id) {
        Ok(id) => id,
        Err(message) => return (StatusCode::NOT_FOUND, message).into_response(),
    };
    let Some(app) = load_apps().into_iter().find(|app| app.id == id && app.enabled) else {
        return (StatusCode::NOT_FOUND, "应用不存在或未启用").into_response();
    };
    if app.mode != "proxy" {
        return (StatusCode::BAD_REQUEST, "该应用配置为直连模式，请从门户直接打开").into_response();
    }
    if rest.contains("..") || rest.contains('\\') {
        return (StatusCode::BAD_REQUEST, "上游路径不能包含 .. 或反斜杠").into_response();
    }

    let uri = req.uri().clone();
    let cookie_name = portal_cookie_name(&id);

    if req.method() == Method::GET
        && let Some(ticket) = query.ticket.as_deref()
    {
        if let Some(ticket_app) = take_ticket(ticket).await
            && ticket_app == id
        {
            let session = issue_session(&id).await;
            let location = match strip_query_param(uri.query(), "ticket") {
                Some(query) => format!("{}?{query}", uri.path()),
                None => uri.path().to_string(),
            };
            let cookie = session_cookie(&id, &session);
            let mut response = Response::builder()
                .status(StatusCode::SEE_OTHER)
                .header(header::LOCATION, location)
                .body(Body::empty())
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            if let Ok(value) = HeaderValue::from_str(&cookie) {
                response.headers_mut().insert(header::SET_COOKIE, value);
            }
            return response;
        }
        return unauthorized_page("票据无效或已过期，请从 Ostium 应用门户重新打开。");
    }

    let authorized = match cookie_value(req.headers(), &cookie_name) {
        Some(token) => session_valid(&id, &token).await,
        None => false,
    };
    if !authorized {
        return unauthorized_page("会话不存在或已过期，请从 Ostium 应用门户重新打开。");
    }

    let (parts, body) = req.into_parts();
    let body = match to_bytes(body, PORTAL_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, "请求体超过 32 MiB").into_response(),
    };

    let base = app.base_path.trim_end_matches('/');
    let rest = rest.trim_start_matches('/');
    let upstream_path = if rest.is_empty() {
        if base.is_empty() { "/".to_string() } else { format!("{base}/") }
    } else if base.is_empty() {
        format!("/{rest}")
    } else {
        format!("{base}/{rest}")
    };
    let upstream_uri = match uri.query() {
        Some(query) => format!("http://127.0.0.1:{}{upstream_path}?{query}", app.port),
        None => format!("http://127.0.0.1:{}{upstream_path}", app.port),
    };

    let mut headers = HeaderMap::new();
    for (name, value) in parts.headers.iter() {
        if is_hop_by_hop(name) {
            continue;
        }
        if name == header::COOKIE {
            let raw = value.to_str().unwrap_or_default();
            let filtered = raw
                .split(';')
                .map(str::trim)
                .filter(|part| !part.starts_with(PORTAL_COOKIE_PREFIX))
                .collect::<Vec<_>>()
                .join("; ");
            if !filtered.is_empty()
                && let Ok(value) = HeaderValue::from_str(&filtered)
            {
                headers.insert(header::COOKIE, value);
            }
            continue;
        }
        headers.append(name.clone(), value.clone());
    }
    if let Some(host) = parts.headers.get(header::HOST) {
        headers.insert(header::HOST, host.clone());
    }
    headers.insert(HeaderName::from_static("x-forwarded-proto"), HeaderValue::from_static("https"));
    headers.insert(
        HeaderName::from_static("x-forwarded-prefix"),
        HeaderValue::from_str(&format!("/portal/{id}"))
            .unwrap_or_else(|_| HeaderValue::from_static("/portal")),
    );
    if let Some(host) = parts.headers.get(header::HOST) {
        headers.insert(HeaderName::from_static("x-forwarded-host"), host.clone());
    }
    if let Ok(value) = HeaderValue::from_str(&peer.ip().to_string()) {
        headers.insert(HeaderName::from_static("x-forwarded-for"), value);
    }

    let method = match reqwest::Method::from_bytes(parts.method.as_str().as_bytes()) {
        Ok(method) => method,
        Err(_) => return (StatusCode::METHOD_NOT_ALLOWED, "不支持的请求方法").into_response(),
    };
    let client = match portal_client() {
        Ok(client) => client,
        Err(err) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
        }
    };
    let upstream =
        match client.request(method, &upstream_uri).headers(headers).body(body).send().await {
            Ok(response) => response,
            Err(err) => {
                tracing::warn!("portal upstream {id} {} failed: {err}", app.port);
                return (
                    StatusCode::BAD_GATEWAY,
                    format!("上游应用未响应：{}:{}（{err}）", "127.0.0.1", app.port),
                )
                    .into_response();
            }
        };

    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    if is_portal_login_failure(&parts.method, &upstream_path, status) {
        crate::platform::fail2ban::record_auth_failure(
            peer.ip(),
            &format!("portal/{id}"),
            "-",
            "upstream-login",
        );
    }
    let upstream_headers = upstream.headers().clone();
    let bytes = match upstream.bytes().await {
        Ok(bytes) => bytes,
        Err(err) => {
            return (StatusCode::BAD_GATEWAY, format!("读取上游响应失败：{err}")).into_response();
        }
    };

    let mut out_headers = HeaderMap::new();
    for (name, value) in upstream_headers.iter() {
        if is_hop_by_hop(name)
            || name == header::SET_COOKIE
            || name == header::LOCATION
            || name == header::CONTENT_LENGTH
            || name == header::CONTENT_ENCODING
        {
            continue;
        }
        out_headers.append(name.clone(), value.clone());
    }
    for value in upstream_headers.get_all(header::SET_COOKIE).iter() {
        if let Ok(raw) = value.to_str()
            && let Ok(rewritten) = HeaderValue::from_str(&rewrite_set_cookie(raw, &id))
        {
            out_headers.append(header::SET_COOKIE, rewritten);
        }
    }
    if let Some(value) = upstream_headers.get(header::LOCATION)
        && let Ok(raw) = value.to_str()
        && let Ok(rewritten) = HeaderValue::from_str(&rewrite_location(raw, &id, app.port))
    {
        out_headers.insert(header::LOCATION, rewritten);
    }
    let mut response = Response::builder()
        .status(status)
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    for (name, value) in out_headers.iter() {
        response.headers_mut().append(name.clone(), value.clone());
    }
    response
}

/// 门户上游「登录失败」判定：POST 且路径含 login / /auth / signin，上游回 401 或 403。
/// 命中才写 auth.log（fail2ban 的 ostium-auth jail 按 `ostium_auth_failed` 行判）。
fn is_portal_login_failure(method: &Method, upstream_path: &str, status: StatusCode) -> bool {
    *method == Method::POST
        && (upstream_path.contains("login")
            || upstream_path.contains("/auth")
            || upstream_path.contains("signin"))
        && matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AGENTS §11 硬句 R-c9acaaed（后半）：门户上游登录失败只认 POST 且路径含 login/auth/signin 的 401/403。
    #[test]
    fn portal_login_failure_is_post_on_login_path_with_401_or_403() {
        assert!(is_portal_login_failure(&Method::POST, "/login", StatusCode::UNAUTHORIZED));
        assert!(is_portal_login_failure(&Method::POST, "/api/auth/login", StatusCode::FORBIDDEN));
        assert!(is_portal_login_failure(&Method::POST, "/signin", StatusCode::UNAUTHORIZED));
        assert!(!is_portal_login_failure(&Method::GET, "/login", StatusCode::UNAUTHORIZED));
        assert!(!is_portal_login_failure(&Method::POST, "/login", StatusCode::OK));
        assert!(!is_portal_login_failure(&Method::POST, "/login", StatusCode::BAD_GATEWAY));
        assert!(!is_portal_login_failure(&Method::POST, "/api/status", StatusCode::UNAUTHORIZED));

        // 代理处理里就得走这条判定并落到 record_auth_failure，不能另起一份条件。
        let src = include_str!("portal.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(
            production
                .contains("if is_portal_login_failure(&parts.method, &upstream_path, status) {")
        );
        assert!(production.contains("crate::platform::fail2ban::record_auth_failure("));
        assert!(!production.contains("let login_post"));
    }

    #[test]
    fn portal_page_router_builds() {
        // Route conflicts panic at construction; this guards `/portal/{id}` vs the catch-all.
        let _ = get_portal_page_router();
    }

    #[tokio::test]
    async fn portal_trailing_slash_reaches_the_proxy() {
        use axum::http::Request;
        use tower::ServiceExt;

        let router = get_portal_page_router();
        let mut req = Request::builder().uri("/portal/adguard/").body(Body::empty()).unwrap();
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 12345))));
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn portal_root_redirects_to_trailing_slash() {
        use axum::http::Request;
        use tower::ServiceExt;

        let router = get_portal_page_router();
        let req = Request::builder().uri("/portal/adguard?ticket=abc").body(Body::empty()).unwrap();
        let response = router.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "/portal/adguard/?ticket=abc"
        );
        let req = Request::builder().uri("/portal/adguard").body(Body::empty()).unwrap();
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(response.headers().get(header::LOCATION).unwrap(), "/portal/adguard/");
    }

    #[tokio::test]
    async fn portal_ticket_is_exchanged_for_a_scoped_cookie() {
        use axum::http::Request;
        use tower::ServiceExt;

        let ticket = issue_ticket("adguard").await;
        let router = get_portal_page_router();
        let mut req = Request::builder()
            .uri(format!("/portal/adguard/?ticket={ticket}"))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 12345))));
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers().get(header::LOCATION).unwrap(), "/portal/adguard/");
        let cookie = response.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
        assert!(cookie.starts_with("ostium_portal_adguard="));
        assert!(cookie.contains("Path=/portal/adguard/"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Max-Age=28800"));
    }

    #[tokio::test]
    async fn portal_client_does_not_follow_upstream_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            socket
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: /home\r\nContent-Length: 0\r\nConnection: \
                      close\r\n\r\n",
                )
                .await
                .unwrap();
        });
        let response =
            portal_client().unwrap().get(format!("http://{addr}/login")).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FOUND);
        assert_eq!(response.headers().get(reqwest::header::LOCATION).unwrap(), "/home");
        server.await.unwrap();
    }

    #[test]
    fn rewrite_location_adds_the_portal_prefix() {
        assert_eq!(rewrite_location("/home", "adguard", 3000), "/portal/adguard/home");
        assert_eq!(
            rewrite_location("http://127.0.0.1:3000/a/b", "adguard", 3000),
            "/portal/adguard/a/b"
        );
        assert_eq!(
            rewrite_location("/portal/adguard/home", "adguard", 3000),
            "/portal/adguard/home"
        );
    }

    #[test]
    fn normalize_id_rejects_bad_ids() {
        assert!(normalize_id("AdGuard").is_ok());
        assert!(normalize_id("a").is_err());
        assert!(normalize_id("bad id").is_err());
        assert!(normalize_id("-bad").is_err());
        assert!(normalize_id("bad-").is_err());
        assert!(normalize_id("bad/id").is_err());
    }

    #[test]
    fn normalize_path_rejects_parent_traversal() {
        assert!(normalize_path("/", "path").is_ok());
        assert!(normalize_path("/foo", "path").is_ok());
        assert!(normalize_path("foo", "path").is_err());
        assert!(normalize_path("/../etc", "path").is_err());
    }

    #[test]
    fn set_cookie_path_is_scoped_to_portal() {
        assert_eq!(
            rewrite_set_cookie("sid=abc; Path=/; HttpOnly", "adguard"),
            "sid=abc; Path=/portal/adguard/; HttpOnly"
        );
        assert_eq!(
            rewrite_set_cookie("sid=abc; Domain=127.0.0.1; Path=/login", "adguard"),
            "sid=abc; Path=/portal/adguard/login"
        );
        assert_eq!(
            rewrite_set_cookie("sid=abc; Path=/portal/adguard/x", "adguard"),
            "sid=abc; Path=/portal/adguard/x"
        );
    }

    #[test]
    fn location_is_rewritten_to_portal_prefix() {
        assert_eq!(rewrite_location("/login", "adguard", 3000), "/portal/adguard/login");
        assert_eq!(
            rewrite_location("http://127.0.0.1:3000/login", "adguard", 3000),
            "/portal/adguard/login"
        );
        assert_eq!(
            rewrite_location("/portal/adguard/login", "adguard", 3000),
            "/portal/adguard/login"
        );
        assert_eq!(rewrite_location("login", "adguard", 3000), "login");
    }

    #[test]
    fn query_helpers_keep_other_params() {
        assert_eq!(strip_query_param(Some("ticket=abc&x=1"), "ticket"), Some("x=1".to_string()));
        assert_eq!(strip_query_param(Some("ticket=abc"), "ticket"), None);
    }

    fn portal_app(id: &str, port: u16) -> PortalApp {
        PortalApp {
            id: id.to_string(),
            name: "Demo".to_string(),
            summary: String::new(),
            port,
            mode: "proxy".to_string(),
            upstream_bind: "loopback".to_string(),
            base_path: "/".to_string(),
            health_path: "/".to_string(),
            enabled: true,
        }
    }

    async fn portal_route(uri: &str) -> Response {
        use axum::http::Request;
        use tower::ServiceExt;

        let mut req = Request::builder().uri(uri).body(Body::empty()).unwrap();
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 12345))));
        get_portal_page_router().oneshot(req).await.unwrap()
    }

    #[tokio::test]
    async fn portal_router_does_not_mount_spa_apps_paths() {
        for uri in ["/apps", "/apps/mihomo", "/api/v1/apps"] {
            assert_eq!(portal_route(uri).await.status(), StatusCode::NOT_FOUND);
        }
        let spa = include_str!("../../../landscape-webui/src/router/index.ts");
        assert!(spa.contains("path: \"/portal\""));
        assert!(spa.contains("path: \"/apps\""));
        assert!(spa.contains("path: \"/apps/mihomo\""));
    }

    #[test]
    fn portal_registry_path_and_id_rules_and_port_conflict() {
        assert_eq!(config_path(), LAND_HOME_PATH.join("platform").join("portal.json"));
        assert_eq!(normalize_id("AdGuard").unwrap(), "adguard");
        assert_eq!(normalize_id("a1-b2").unwrap(), "a1-b2");
        assert!(normalize_id("a").is_err());
        assert!(normalize_id(&"a".repeat(33)).is_err());
        assert!(normalize_id("bad_id").is_err());
        assert!(normalize_id("bad.id").is_err());

        let apps = vec![portal_app("adguard", 3000)];
        let err = validate_unique(&apps, &portal_app("adguard", 3001), None).unwrap_err();
        assert!(err.contains("ID adguard"));
        let err = validate_unique(&apps, &portal_app("newapp", 3000), None).unwrap_err();
        assert!(err.contains("端口 3000"));
        assert!(validate_unique(&apps, &portal_app("adguard", 3000), Some("adguard")).is_ok());

        let mut body = portal_app("evil", 3001);
        body.id = "evil".to_string();
        let updated = apply_update_identity("adguard", body).unwrap();
        assert_eq!(updated.id, "adguard");
        let mut body = portal_app("evil", 3001);
        body.id = "evil".to_string();
        assert!(apply_update_identity("bad id", body).is_err());
    }

    #[test]
    fn loopback_only_upstream_requires_proxy_mode() {
        let mut direct_loopback = portal_app("directapp", 8123);
        direct_loopback.mode = "direct".to_string();
        direct_loopback.upstream_bind = "loopback".to_string();
        let err = normalize_app(direct_loopback).unwrap_err();
        assert!(err.contains("127.0.0.1"));
        assert!(err.contains("代理模式"));

        let mut direct_lan = portal_app("directlan", 8123);
        direct_lan.mode = "direct".to_string();
        direct_lan.upstream_bind = "lan".to_string();
        assert!(normalize_app(direct_lan).is_ok());

        let mut proxy_lan = portal_app("proxylan", 3000);
        proxy_lan.upstream_bind = "lan".to_string();
        assert!(normalize_app(proxy_lan).is_ok());

        let mut bad_bind = portal_app("badbind", 3000);
        bad_bind.upstream_bind = "public".to_string();
        assert!(normalize_app(bad_bind).is_err());

        let defaults = default_apps();
        for app in &defaults {
            assert!(
                app.mode == "proxy" || app.upstream_bind == "lan",
                "{} 直连却声明只监听 127.0.0.1",
                app.id
            );
        }
        let legacy: PortalApp =
            serde_json::from_str(r#"{"id":"old","name":"Old","port":8123,"mode":"direct"}"#)
                .unwrap();
        assert_eq!(legacy.upstream_bind, "lan");
    }

    #[tokio::test]
    async fn portal_auth_rejects_missing_bad_expired_cross_app_and_reused_ticket() {
        assert_eq!(PORTAL_TICKET_TTL, Duration::from_secs(60));
        assert_eq!(PORTAL_SESSION_TTL, Duration::from_secs(8 * 3600));

        for uri in ["/portal/adguard/", "/portal/adguard/?ticket=bogus"] {
            let response = portal_route(uri).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert!(String::from_utf8_lossy(&bytes).contains("href=\"/portal\""));
        }

        let cross = issue_ticket("adguard").await;
        let response = portal_route(&format!("/portal/netdata/?ticket={cross}")).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        PORTAL_TICKETS.lock().await.insert(
            "expired-ticket".to_string(),
            PortalTicket {
                app_id: "adguard".to_string(),
                expires: Instant::now() - Duration::from_secs(1),
            },
        );
        let response = portal_route("/portal/adguard/?ticket=expired-ticket").await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let once = issue_ticket("adguard").await;
        assert_eq!(
            portal_route(&format!("/portal/adguard/?ticket={once}")).await.status(),
            StatusCode::SEE_OTHER
        );
        assert_eq!(
            portal_route(&format!("/portal/adguard/?ticket={once}")).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn portal_proxy_limits_and_client_policy_are_wired() {
        assert_eq!(PORTAL_BODY_LIMIT, 32 * 1024 * 1024);
        assert_eq!(PORTAL_UPSTREAM_TIMEOUT, Duration::from_secs(60));
        let src = include_str!("portal.rs");
        assert!(src.contains(".redirect(reqwest::redirect::Policy::none())"));
        assert!(src.contains(".timeout(PORTAL_UPSTREAM_TIMEOUT)"));
        assert!(src.contains("to_bytes(body, PORTAL_BODY_LIMIT)"));
    }

    #[tokio::test]
    async fn portal_proxy_rejects_body_over_thirty_two_mib() {
        use axum::http::Request;
        use tower::ServiceExt;

        let session = issue_session("adguard").await;
        let cookie = format!("ostium_portal_adguard={session}");
        let req = Request::builder()
            .method(Method::POST)
            .uri("/portal/adguard/api")
            .header(header::COOKIE, cookie)
            .body(Body::from(vec![0u8; PORTAL_BODY_LIMIT + 1]))
            .unwrap();
        let mut req = req;
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 12345))));
        let response = get_portal_page_router().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
