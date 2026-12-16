//! SQM：在 WAN 出口和 LAN 出口分别挂 CAKE，做上下行带宽整形。
//!
//! 为什么下载整形挂在 LAN 出口，而不是 WAN ingress + IFB：
//! 220 的 WAN ingress 上已经挂着 `tc_wan_ingress_` eBPF 直通程序（direct-action），
//! 转发流量在 eBPF 里就被 redirect 走了，后面再挂 matchall 过滤器基本拦不到。
//! 把下载整形放在 `br-lan` 出口，转发到 LAN 客户端的流量仍然会经过 root qdisc，
//! 既避开了 eBPF 的 clsact，也不需要额外维护 IFB 设备。
//!
//! 安全回退：apply 不落盘，先写 `sqm.pending.json` 并在 60 秒后自动撤销；
//! 只有前端点“确认保留”才会写 `sqm.json`。这样即使把面板/SSH 掐断，
//! 60 秒后也会自动恢复原 qdisc，不会把 220 锁死。

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

use landscape_common::args::LAND_HOME_PATH;

const CONFIG_FILE: &str = "sqm.json";
const PENDING_FILE: &str = "sqm.pending.json";
const CONFIRM_SECONDS: u64 = 60;
const MAX_KBPS: u32 = 1_000_000;
const MAX_OVERHEAD: u16 = 100;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct SqmConfig {
    pub enabled: bool,
    pub wan_iface: String,
    pub lan_iface: String,
    /// 上传带宽，单位 kbit/s。
    pub upload_kbps: u32,
    /// 下载带宽，单位 kbit/s；实际作用在 LAN 出口。
    pub download_kbps: u32,
    /// 每包额外开销（PPPoE 常见 40，以太网 0）。
    pub overhead: u16,
    pub updated_at: u64,
    pub last_error: String,
}

impl Default for SqmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            wan_iface: String::new(),
            lan_iface: String::new(),
            upload_kbps: 0,
            download_kbps: 0,
            overhead: 0,
            updated_at: 0,
            last_error: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pending {
    token: String,
    deadline: u64,
    previous: SqmConfig,
    next: SqmConfig,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SqmLinkStatus {
    /// wan / lan
    pub role: String,
    pub iface: String,
    pub configured_kbps: u32,
    pub qdisc: String,
    pub applied: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SqmPendingStatus {
    pub token: String,
    pub seconds_left: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SqmStatus {
    pub config: SqmConfig,
    pub links: Vec<SqmLinkStatus>,
    pub pending: Option<SqmPendingStatus>,
    pub supported: bool,
    pub now: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct SqmApplyRequest {
    pub wan_iface: String,
    pub lan_iface: String,
    pub upload_kbps: u32,
    pub download_kbps: u32,
    #[serde(default)]
    pub overhead: u16,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SqmApplyResult {
    pub token: String,
    pub seconds_left: u64,
    pub config: SqmConfig,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn pending_path() -> PathBuf {
    LAND_HOME_PATH.join(PENDING_FILE)
}

fn load_config() -> SqmConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &PathBuf, data: &T) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(data).map_err(|e| format!("序列化失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn write_config(config: &SqmConfig) -> Result<(), String> {
    write_json(&config_path(), config)
}

fn load_pending() -> Option<Pending> {
    fs::read_to_string(pending_path()).ok().and_then(|raw| serde_json::from_str(&raw).ok())
}

fn valid_iface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn validate(req: &SqmApplyRequest) -> Result<(), String> {
    if !valid_iface(&req.wan_iface) {
        return Err("WAN 接口名不合法（1–15 个字符，仅字母、数字、_ - . :）".into());
    }
    if !valid_iface(&req.lan_iface) {
        return Err("LAN 接口名不合法（1–15 个字符，仅字母、数字、_ - . :）".into());
    }
    if req.wan_iface == req.lan_iface {
        return Err("上传与下载不能选同一个接口：同一 root qdisc 无法同时挂两套 CAKE".into());
    }
    if req.upload_kbps == 0 || req.download_kbps == 0 {
        return Err("上传与下载带宽都必须大于 0".into());
    }
    if req.upload_kbps > MAX_KBPS || req.download_kbps > MAX_KBPS {
        return Err(format!("带宽不能超过 {MAX_KBPS} kbit/s（1 Gbit/s）"));
    }
    if req.overhead > MAX_OVERHEAD {
        return Err(format!("overhead 不能超过 {MAX_OVERHEAD} 字节"));
    }
    Ok(())
}

fn is_linux() -> bool {
    cfg!(target_os = "linux")
}

async fn apply_one(role: &str, iface: &str, kbps: u32, overhead: u16) -> Result<(), String> {
    if !is_linux() {
        return Err("SQM 只在 Linux 主机上可用".into());
    }
    let kbps_s = format!("{kbps}kbit");
    let overhead_s = overhead.to_string();
    let mut args = vec![
        "qdisc",
        "replace",
        "dev",
        iface,
        "root",
        "cake",
        "bandwidth",
        kbps_s.as_str(),
        "mpu",
        "64",
    ];
    if overhead > 0 {
        args.extend(["overhead", overhead_s.as_str()]);
    }
    let (code, _out, err) =
        run_timeout("tc", &args, 20).await.map_err(|e| format!("{role} 整形失败：{e}"))?;
    if code != 0 {
        return Err(format!("{role} 整形失败：{}", err.trim()));
    }
    Ok(())
}

async fn clear_one(iface: &str) -> Result<(), String> {
    if !is_linux() || iface.is_empty() {
        return Ok(());
    }
    let (code, _out, err) = run_timeout("tc", &["qdisc", "del", "dev", iface, "root"], 20)
        .await
        .map_err(|e| format!("清理 {iface} 失败：{e}"))?;
    if code != 0 && !err.contains("Cannot delete") && !err.contains("No such file") {
        return Err(format!("清理 {iface} 失败：{}", err.trim()));
    }
    Ok(())
}

async fn apply_config(config: &SqmConfig) -> Result<(), String> {
    apply_one("WAN 上传", &config.wan_iface, config.upload_kbps, config.overhead).await?;
    if let Err(e) =
        apply_one("LAN 下载", &config.lan_iface, config.download_kbps, config.overhead).await
    {
        let _ = clear_one(&config.wan_iface).await;
        let _ = clear_one(&config.lan_iface).await;
        return Err(e);
    }
    Ok(())
}

async fn clear_config(config: &SqmConfig) -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(e) = clear_one(&config.wan_iface).await {
        errors.push(e);
    }
    if let Err(e) = clear_one(&config.lan_iface).await {
        errors.push(e);
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("；")) }
}

async fn inspect(role: &str, iface: &str, kbps: u32) -> SqmLinkStatus {
    let (qdisc, applied) = if iface.is_empty() {
        ("—".to_string(), false)
    } else if !is_linux() {
        ("仅 Linux 可用".to_string(), false)
    } else {
        let shown = run_timeout("tc", &["qdisc", "show", "dev", iface], 10)
            .await
            .ok()
            .map(|(_, out, _)| out.lines().next().unwrap_or("").trim().to_string())
            .filter(|line| !line.is_empty())
            .unwrap_or_else(|| "—".to_string());
        let applied = shown.split_whitespace().nth(1) == Some("cake");
        (shown, applied)
    };
    SqmLinkStatus {
        role: role.to_string(),
        iface: iface.to_string(),
        configured_kbps: kbps,
        qdisc,
        applied,
    }
}

async fn status_snapshot() -> SqmStatus {
    let config = load_config();
    let pending = load_pending().map(|p| {
        let seconds_left = p.deadline.saturating_sub(now_secs());
        SqmPendingStatus { token: p.token, seconds_left }
    });
    let links = vec![
        inspect("wan", &config.wan_iface, config.upload_kbps).await,
        inspect("lan", &config.lan_iface, config.download_kbps).await,
    ];
    SqmStatus {
        config,
        links,
        pending,
        supported: is_linux(),
        now: now_secs(),
    }
}

#[utoipa::path(
    get,
    path = "/sqm",
    tag = "System Config",
    operation_id = "get_sqm",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SqmStatus>)))
)]
pub async fn get_sqm() -> LandscapeApiResult<SqmStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/sqm/apply",
    tag = "System Config",
    operation_id = "apply_sqm",
    request_body = SqmApplyRequest,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SqmApplyResult>)))
)]
pub async fn apply_sqm(Json(req): Json<SqmApplyRequest>) -> LandscapeApiResult<SqmApplyResult> {
    validate(&req).map_err(LandscapeApiError::Sqm)?;
    let _guard = LOCK.lock().await;
    if load_pending().is_some() {
        return Err(LandscapeApiError::SqmConflict(
            "上一次整形还在等待确认，请先确认或等它自动回退".into(),
        ));
    }

    let previous = load_config();
    let next = SqmConfig {
        enabled: true,
        wan_iface: req.wan_iface,
        lan_iface: req.lan_iface,
        upload_kbps: req.upload_kbps,
        download_kbps: req.download_kbps,
        overhead: req.overhead,
        updated_at: now_secs(),
        last_error: String::new(),
    };
    let token = format!("{}-{}", now_secs(), std::process::id());
    let pending = Pending {
        token: token.clone(),
        deadline: now_secs() + CONFIRM_SECONDS,
        previous,
        next: next.clone(),
    };
    write_json(&pending_path(), &pending).map_err(LandscapeApiError::Sqm)?;

    if let Err(e) = apply_config(&next).await {
        let _ = clear_config(&next).await;
        let _ = restore_previous(&pending).await;
        let _ = fs::remove_file(pending_path());
        return Err(LandscapeApiError::Sqm(e));
    }

    let token_for_timer = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(CONFIRM_SECONDS)).await;
        let _guard = LOCK.lock().await;
        if let Some(current) = load_pending() {
            if current.token == token_for_timer && current.deadline <= now_secs() {
                let _ = restore_previous(&current).await;
                let _ = fs::remove_file(pending_path());
            }
        }
    });

    LandscapeApiResp::success(SqmApplyResult { token, seconds_left: CONFIRM_SECONDS, config: next })
}

#[utoipa::path(
    post,
    path = "/sqm/confirm",
    tag = "System Config",
    operation_id = "confirm_sqm",
    request_body = inline(ConfirmRequest),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SqmStatus>)))
)]
pub async fn confirm_sqm(Json(req): Json<ConfirmRequest>) -> LandscapeApiResult<SqmStatus> {
    let _guard = LOCK.lock().await;
    let Some(pending) = load_pending() else {
        return Err(LandscapeApiError::SqmConflict("没有待确认的整形变更".into()));
    };
    if pending.token != req.token {
        return Err(LandscapeApiError::SqmConflict("确认令牌不匹配".into()));
    }
    if pending.deadline <= now_secs() {
        let _ = restore_previous(&pending).await;
        let _ = fs::remove_file(pending_path());
        return Err(LandscapeApiError::SqmConflict("已超过确认时限，已自动回退".into()));
    }
    let mut config = pending.next.clone();
    config.enabled = true;
    config.updated_at = now_secs();
    write_config(&config).map_err(LandscapeApiError::Sqm)?;
    let _ = fs::remove_file(pending_path());
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/sqm/disable",
    tag = "System Config",
    operation_id = "disable_sqm",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SqmStatus>)))
)]
pub async fn disable_sqm() -> LandscapeApiResult<SqmStatus> {
    let _guard = LOCK.lock().await;
    let pending = load_pending();
    let config = load_config();
    if let Some(p) = &pending {
        let _ = clear_config(&p.next).await;
    }
    if let Err(e) = clear_config(&config).await {
        return Err(LandscapeApiError::Sqm(e));
    }
    let mut next = pending.map(|p| p.previous).unwrap_or(config);
    next.enabled = false;
    next.updated_at = now_secs();
    next.last_error.clear();
    write_config(&next).map_err(LandscapeApiError::Sqm)?;
    let _ = fs::remove_file(pending_path());
    LandscapeApiResp::success(status_snapshot().await)
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct ConfirmRequest {
    pub token: String,
}

async fn restore_previous(pending: &Pending) -> Result<(), String> {
    let _ = clear_config(&pending.next).await;
    let mut previous = pending.previous.clone();
    if previous.enabled {
        if let Err(e) = apply_config(&previous).await {
            previous.last_error = e;
            let _ = write_config(&previous);
            return Err(previous.last_error);
        }
    }
    previous.last_error.clear();
    write_config(&previous)
}

/// 启动时恢复：先处理崩溃/重启留下的未确认变更，再恢复已保存的整形。
pub fn init() {
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(8)).await;
        let _guard = LOCK.lock().await;
        if let Some(pending) = load_pending() {
            // 进程重启后没有任何页面能再点确认，直接回退最安全。
            let _ = restore_previous(&pending).await;
            let _ = fs::remove_file(pending_path());
        }
        let mut config = load_config();
        if config.enabled {
            if let Err(e) = apply_config(&config).await {
                config.last_error = e;
                let _ = write_config(&config);
            } else if !config.last_error.is_empty() {
                config.last_error.clear();
                let _ = write_config(&config);
            }
        }
    });
}

pub fn get_sqm_paths() -> OpenApiRouter<LandscapeApp> {
    // 一个 `routes!` 里不能放多个同方法 handler：宏会把它们折进同一个 MethodRouter，
    // 三个 POST 会直接触发 axum 的 “Overlapping method route” panic（release 是 panic=abort，
    // 启动即整个进程退出）。这里按 handler 分开注册，每个 path 只带自己的方法。
    OpenApiRouter::new()
        .routes(routes!(get_sqm))
        .routes(routes!(apply_sqm))
        .routes(routes!(confirm_sqm))
        .routes(routes!(disable_sqm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_iface_names() {
        assert!(valid_iface("ens18"));
        assert!(valid_iface("br-lan"));
        assert!(!valid_iface(""));
        assert!(!valid_iface("ens 18"));
        assert!(!valid_iface("1234567890123456"));
    }

    #[test]
    fn rejects_same_iface_and_zero_rates() {
        let mut req = SqmApplyRequest {
            wan_iface: "ens18".into(),
            lan_iface: "ens18".into(),
            upload_kbps: 1000,
            download_kbps: 1000,
            overhead: 0,
        };
        assert!(validate(&req).is_err());
        req.lan_iface = "br-lan".into();
        req.upload_kbps = 0;
        assert!(validate(&req).is_err());
        req.upload_kbps = 1000;
        assert!(validate(&req).is_ok());
    }
}
