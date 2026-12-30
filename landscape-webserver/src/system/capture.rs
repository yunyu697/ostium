//! 抓包：把主机 `tcpdump` 包成一次性采集任务，产物是标准 pcap。
//!
//! 只做「按接口开一次采集 → 停止/超时收尾 → 下载 pcap」的最小闭环：
//! - 每次采集由一个 systemd 临时 unit 承载，带 `RuntimeMaxSec` 自动收尾，
//!   Ostium 重启不会留下无主 tcpdump；
//! - 元数据与 pcap 同目录、同 id，`/var/lib/ostium/captures/<id>.json|.pcap`；
//!   不能放 `<LAND_HOME_PATH>`：Debian 的 tcpdump AppArmor 配置对 `$HOME` 下点目录
//!   直接 `deny mrwkl`，`/root/.ostium/captures` 会以 `Permission denied` 失败；
//! - 接口必须存在于 `/sys/class/net`，过滤表达式只作为 tcpdump 参数传入，
//!   不经过 shell，也不接受以 `-` 开头的串；
//! - 删除是不可逆的：先停 unit，再删 pcap 与元数据。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::Path as AxumPath;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const TCPDUMP: &str = "/usr/bin/tcpdump";
const CAPTURE_DIR: &str = "/var/lib/ostium/captures";
const UNIT_PREFIX: &str = "ostium-capture-";
const MIN_SECONDS: u32 = 10;
const MAX_SECONDS: u32 = 3600;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct CaptureMeta {
    pub id: String,
    pub iface: String,
    pub filter: String,
    pub note: String,
    pub seconds: u32,
    pub created_at: u64,
    /// 抓包结束时间（秒）；`null` = **仍在跑**（不是「0 秒就结束」）。
    #[serde(default)]
    pub ended_at: Option<u64>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub last_error: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CaptureItem {
    #[serde(flatten)]
    pub meta: CaptureMeta,
    pub size: u64,
    pub running: bool,
    pub duration: u64,
    pub file: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CaptureIface {
    pub name: String,
    pub mac: String,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CaptureSnapshot {
    pub supported: bool,
    pub dir: String,
    pub ifaces: Vec<CaptureIface>,
    pub captures: Vec<CaptureItem>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct CaptureStartInput {
    pub iface: String,
    #[serde(default)]
    pub filter: String,
    #[serde(default)]
    pub note: String,
    pub seconds: u32,
}

fn dir_path() -> PathBuf {
    PathBuf::from(CAPTURE_DIR)
}

fn ensure_dir() -> Result<(), String> {
    let dir = dir_path();
    fs::create_dir_all(&dir).map_err(|e| format!("创建抓包目录失败：{e}"))?;
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default()
}

fn safe_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 80
        || id.contains('/')
        || id.contains('\\')
        || id == "."
        || id == ".."
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("抓包 id 非法".into());
    }
    Ok(())
}

fn pcap_path(id: &str) -> Result<PathBuf, String> {
    safe_id(id)?;
    Ok(dir_path().join(format!("{id}.pcap")))
}

fn meta_path(id: &str) -> Result<PathBuf, String> {
    safe_id(id)?;
    Ok(dir_path().join(format!("{id}.json")))
}

fn unit_name(id: &str) -> Result<String, String> {
    safe_id(id)?;
    Ok(format!("{UNIT_PREFIX}{id}.service"))
}

fn validate_filter(raw: &str) -> Result<String, String> {
    let filter = raw.trim();
    if filter.len() > 200 {
        return Err("过滤表达式不能超过 200 字符".into());
    }
    if filter.chars().any(|c| c.is_control()) {
        return Err("过滤表达式不能包含控制字符".into());
    }
    if filter.starts_with('-') {
        return Err("过滤表达式不能以 - 开头".into());
    }
    Ok(filter.to_string())
}

fn write_meta(meta: &CaptureMeta) -> Result<(), String> {
    ensure_dir()?;
    let path = meta_path(&meta.id)?;
    let body = serde_json::to_vec_pretty(meta).map_err(|e| format!("序列化抓包元数据失败：{e}"))?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, body).map_err(|e| format!("写抓包元数据失败：{e}"))?;
    fs::rename(&temp, &path).map_err(|e| format!("替换抓包元数据失败：{e}"))?;
    Ok(())
}

fn read_meta(path: &Path) -> Option<CaptureMeta> {
    let body = fs::read(path).ok()?;
    serde_json::from_slice(&body).ok()
}

async fn unit_active(unit: &str) -> bool {
    matches!(
        run_timeout("systemctl", &["is-active", unit], 10).await,
        Ok((0, out, _)) if out.trim() == "active"
    )
}

fn unit_error(unit: &str) -> String {
    format!("{unit} 未进入 active")
}

async fn finish(meta: &mut CaptureMeta) -> Result<(), String> {
    let unit = unit_name(&meta.id)?;
    let active = unit_active(&unit).await;
    let file = pcap_path(&meta.id)?;
    let size = fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    if active {
        meta.status = "running".into();
        meta.last_error.clear();
        return Ok(());
    }
    if meta.status == "running" || meta.status == "starting" {
        meta.status = if size > 0 { "stopped".into() } else { "failed".into() };
    }
    if meta.ended_at.is_none() {
        meta.ended_at = Some(now_secs());
    }
    if size == 0 {
        meta.status = "failed".into();
        if meta.last_error.is_empty() {
            meta.last_error = unit_error(&unit);
        }
    }
    write_meta(meta)
}

fn snapshot_item(meta: &CaptureMeta, active: bool) -> CaptureItem {
    let size =
        pcap_path(&meta.id).ok().and_then(|p| fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
    let running = active;
    let end = meta.ended_at.unwrap_or_else(now_secs);
    CaptureItem {
        meta: meta.clone(),
        size,
        running,
        duration: end.saturating_sub(meta.created_at),
        file: format!("{}.pcap", meta.id),
    }
}

/// 顺序即下拉默认：`up` 在最前，`unknown`（TUN / 隧道口）次之，down 垫底。
fn iface_rank(state: &str) -> u8 {
    match state {
        "up" => 0,
        "unknown" => 1,
        _ => 2,
    }
}

/// 同名同状态时按"是不是那块真网卡"再排一次：`ens/eth/enp/eno/ppp/wg/wlan/bond` 这类
/// 物理口与主口在前，`br-/docker/veth/virbr/lo/tun` 这类虚拟与网桥垫底。默认口落在
/// WAN 口上比落在 docker 网桥上合理——桥上的流量按容器分，抓它看不出路由在做什么。
fn iface_kind(name: &str) -> u8 {
    const MAIN: [&str; 10] =
        ["ens", "eth", "enp", "eno", "enx", "ppp", "wg", "wlan", "wlp", "bond"];
    if MAIN.iter().any(|p| name.starts_with(p)) { 0 } else { 1 }
}

fn read_ifaces_in(root: &Path) -> Vec<CaptureIface> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // `/sys/class/net` 下除真网卡外还挂着 `bonding_masters` 这类**控制文件**（不是网卡
        // 目录，没有 address/operstate）。把它列进下拉只会让人选到一个永远起不来的"接口"：
        // 2026-12-30 N67 机侧实测，选它起 tcpdump 的 unit 永远进不了 active。
        // 判据是真网卡必有 address（`ip link` 里也如此，veth/bridge/TUN 都有 MAC 行）。
        let Ok(mac) = fs::read_to_string(path.join("address")) else {
            continue;
        };
        let state = fs::read_to_string(path.join("operstate"))
            .map(|v| v.trim().to_string())
            .unwrap_or_default();
        out.push(CaptureIface {
            name: entry.file_name().to_string_lossy().to_string(),
            mac: mac.trim().to_string(),
            state,
        });
    }
    out.sort_by(|a, b| {
        iface_rank(&a.state)
            .cmp(&iface_rank(&b.state))
            .then(iface_kind(&a.name).cmp(&iface_kind(&b.name)))
            .then(a.name.cmp(&b.name))
    });
    out
}

fn read_ifaces() -> Vec<CaptureIface> {
    read_ifaces_in(Path::new("/sys/class/net"))
}

fn tcpdump_exists() -> bool {
    Path::new(TCPDUMP).is_file()
}

#[derive(Debug, Deserialize)]
pub struct CaptureTailQuery {
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    50
}

async fn list_items(limit: usize) -> Result<Vec<CaptureItem>, String> {
    ensure_dir()?;
    let mut metas: Vec<(u64, CaptureMeta)> = Vec::new();
    let Ok(entries) = fs::read_dir(dir_path()) else {
        return Ok(Vec::new());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Some(meta) = read_meta(&path) {
            metas.push((meta.created_at, meta));
        }
    }
    metas.sort_by_key(|(created, _)| std::cmp::Reverse(*created));
    let mut out = Vec::new();
    for (_, mut meta) in metas.into_iter().take(limit.clamp(1, 200)) {
        let unit = unit_name(&meta.id).unwrap_or_default();
        let active = unit_active(&unit).await;
        let before = meta.clone();
        if active {
            meta.status = "running".into();
            meta.ended_at = None;
        } else if meta.status == "running" || meta.status == "starting" {
            let _ = finish(&mut meta).await;
        }
        out.push(snapshot_item(&meta, active));
        if meta.status != before.status || meta.ended_at != before.ended_at {
            let _ = write_meta(&meta);
        }
    }
    Ok(out)
}

#[utoipa::path(
    get,
    path = "/capture",
    tag = "System Config",
    operation_id = "get_capture",
    params(("limit" = Option<usize>, Query, description = "最多返回条数，默认 50")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<CaptureSnapshot>)))
)]
pub async fn get_capture(
    ApiQuery(q): ApiQuery<CaptureTailQuery>,
) -> LandscapeApiResult<CaptureSnapshot> {
    let _guard = LOCK.lock().await;
    let captures = list_items(q.limit).await.map_err(LandscapeApiError::Capture)?;
    LandscapeApiResp::success(CaptureSnapshot {
        supported: tcpdump_exists(),
        dir: dir_path().to_string_lossy().to_string(),
        ifaces: read_ifaces(),
        captures,
    })
}

#[utoipa::path(
    post,
    path = "/capture/start",
    tag = "System Config",
    operation_id = "start_capture",
    request_body = CaptureStartInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<CaptureItem>)))
)]
pub async fn start_capture(Json(req): Json<CaptureStartInput>) -> LandscapeApiResult<CaptureItem> {
    let _guard = LOCK.lock().await;
    if !cfg!(target_os = "linux") {
        return Err(LandscapeApiError::Capture("抓包只在 Linux 主机上可用".into()));
    }
    if !tcpdump_exists() {
        return Err(LandscapeApiError::Capture(format!(
            "主机上找不到 {TCPDUMP}，请先安装 tcpdump"
        )));
    }
    let iface = req.iface.trim().to_string();
    if iface.is_empty() || iface.len() > 32 || iface.contains('/') {
        return Err(LandscapeApiError::Capture("接口名非法".into()));
    }
    if !read_ifaces().iter().any(|i| i.name == iface) {
        return Err(LandscapeApiError::Capture(format!("接口不存在：{iface}")));
    }
    if req.seconds < MIN_SECONDS || req.seconds > MAX_SECONDS {
        return Err(LandscapeApiError::Capture(format!(
            "采集时长必须在 {MIN_SECONDS}–{MAX_SECONDS} 秒之间"
        )));
    }
    let filter = validate_filter(&req.filter).map_err(LandscapeApiError::Capture)?;
    let note = req.note.trim();
    if note.chars().count() > 80 {
        return Err(LandscapeApiError::Capture("备注不能超过 80 字符".into()));
    }
    ensure_dir().map_err(LandscapeApiError::Capture)?;

    let id =
        format!("{}-{}", now_millis(), iface.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    let unit = unit_name(&id).map_err(LandscapeApiError::Capture)?;
    let pcap = pcap_path(&id).map_err(LandscapeApiError::Capture)?;
    let mut meta = CaptureMeta {
        id: id.clone(),
        iface: iface.clone(),
        filter: filter.clone(),
        note: note.to_string(),
        seconds: req.seconds,
        created_at: now_secs(),
        ended_at: None,
        status: "starting".into(),
        last_error: String::new(),
    };
    write_meta(&meta).map_err(LandscapeApiError::Capture)?;

    let pcap_s = pcap.to_string_lossy().to_string();
    let unit_s = unit.clone();
    let runtime_prop = format!("--property=RuntimeMaxSec={}", req.seconds);
    let mut args = vec![
        "--unit",
        unit_s.as_str(),
        "--collect",
        "--property=KillMode=mixed",
        runtime_prop.as_str(),
        TCPDUMP,
        "-i",
        iface.as_str(),
        "-n",
        "-s",
        "0",
        "-w",
        pcap_s.as_str(),
    ];
    if !filter.is_empty() {
        args.push(filter.as_str());
    }
    let (code, out, err) = run_timeout("systemd-run", &args, 30)
        .await
        .map_err(|e| LandscapeApiError::Capture(format!("启动 tcpdump 失败：{e}")))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        meta.status = "failed".into();
        meta.ended_at = Some(now_secs());
        meta.last_error = format!("systemd-run 失败：{detail}");
        write_meta(&meta).map_err(LandscapeApiError::Capture)?;
        return Err(LandscapeApiError::Capture(meta.last_error.clone()));
    }

    meta.status = "running".into();
    write_meta(&meta).map_err(LandscapeApiError::Capture)?;
    let active = unit_active(&unit).await;
    LandscapeApiResp::success(snapshot_item(&meta, active))
}

#[utoipa::path(
    post,
    path = "/capture/{id}/stop",
    tag = "System Config",
    operation_id = "stop_capture",
    params(("id" = String, Path, description = "抓包 id")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<CaptureItem>)))
)]
pub async fn stop_capture(AxumPath(id): AxumPath<String>) -> LandscapeApiResult<CaptureItem> {
    let _guard = LOCK.lock().await;
    let path = meta_path(&id).map_err(LandscapeApiError::Capture)?;
    let mut meta =
        read_meta(&path).ok_or_else(|| LandscapeApiError::Capture("抓包记录不存在".into()))?;
    let unit = unit_name(&id).map_err(LandscapeApiError::Capture)?;
    let (code, out, err) = run_timeout("systemctl", &["stop", &unit], 30)
        .await
        .map_err(|e| LandscapeApiError::Capture(format!("停止抓包失败：{e}")))?;
    if code != 0 && unit_active(&unit).await {
        return Err(LandscapeApiError::Capture(format!(
            "停止抓包失败：{}",
            if err.trim().is_empty() { &out } else { &err }.trim()
        )));
    }
    meta.status = "stopped".into();
    meta.ended_at = Some(now_secs());
    write_meta(&meta).map_err(LandscapeApiError::Capture)?;
    let active = unit_active(&unit).await;
    LandscapeApiResp::success(snapshot_item(&meta, active))
}

#[utoipa::path(
    get,
    path = "/capture/{id}/download",
    tag = "System Config",
    operation_id = "download_capture",
    params(("id" = String, Path, description = "抓包 id")),
    responses((status = 200, description = "pcap 文件", content_type = "application/vnd.tcpdump.pcap"))
)]
pub async fn download_capture(
    AxumPath(id): AxumPath<String>,
) -> Result<Response, LandscapeApiError> {
    let _guard = LOCK.lock().await;
    let meta_path = meta_path(&id).map_err(LandscapeApiError::Capture)?;
    if !meta_path.is_file() {
        return Err(LandscapeApiError::Capture("抓包记录不存在".into()));
    }
    let pcap = pcap_path(&id).map_err(LandscapeApiError::Capture)?;
    let body = tokio::fs::read(&pcap)
        .await
        .map_err(|e| LandscapeApiError::Capture(format!("读取 pcap 失败：{e}")))?;
    if body.is_empty() {
        return Err(LandscapeApiError::Capture("pcap 为空，先停止抓包再下载".into()));
    }
    let disposition = format!("attachment; filename=\"{id}.pcap\"");
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/vnd.tcpdump.pcap".to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        body,
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/capture/{id}",
    tag = "System Config",
    operation_id = "delete_capture",
    params(("id" = String, Path, description = "抓包 id")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<bool>)))
)]
pub async fn delete_capture(AxumPath(id): AxumPath<String>) -> LandscapeApiResult<bool> {
    let _guard = LOCK.lock().await;
    let meta = meta_path(&id).map_err(LandscapeApiError::Capture)?;
    if !meta.is_file() {
        return Err(LandscapeApiError::Capture("抓包记录不存在".into()));
    }
    let unit = unit_name(&id).map_err(LandscapeApiError::Capture)?;
    let _ = run_timeout("systemctl", &["stop", &unit], 30).await;
    let pcap = pcap_path(&id).map_err(LandscapeApiError::Capture)?;
    for path in [pcap, meta] {
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|e| format!("删除 {} 失败：{e}", path.display()))
                .map_err(LandscapeApiError::Capture)?;
        }
    }
    let _ = run_timeout("systemctl", &["reset-failed", &unit], 10).await;
    LandscapeApiResp::success(true)
}

pub fn get_capture_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_capture))
        .routes(routes!(start_capture))
        .routes(routes!(stop_capture))
        .routes(routes!(download_capture))
        .routes(routes!(delete_capture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_is_bounded_and_not_option_like() {
        assert_eq!(validate_filter(" tcp port 443 ").unwrap(), "tcp port 443");
        assert!(validate_filter("").is_ok());
        assert!(validate_filter(&"a".repeat(201)).is_err());
        assert!(validate_filter("-i lo").is_err());
        assert!(validate_filter("tcp\nport 80").is_err());
    }

    #[test]
    fn id_rejects_path_parts() {
        for bad in ["", ".", "..", "../x", "a/b", "a\\b", "x y"] {
            assert!(pcap_path(bad).is_err(), "{bad} 应该被拒绝");
        }
        assert!(pcap_path("1797430000000-br_lan").is_ok());
    }

    #[test]
    fn ifaces_skip_sysfs_control_files_and_put_up_first() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // 控制文件：不是网卡目录，没有 address/operstate
        fs::write(root.join("bonding_masters"), "").unwrap();
        for (name, mac, state) in [
            ("br-lan", "b2:88:d3:1a:a9:05", "down"),
            ("ens18", "bc:24:11:8d:5b:0f", "up"),
            ("br-5e9bc0f33e57", "02:42:9f:d7:ed:4d", "up"),
            ("tailscale0", "", "unknown"),
        ] {
            let dir = root.join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("address"), mac).unwrap();
            fs::write(dir.join("operstate"), state).unwrap();
        }
        let got = read_ifaces_in(root);
        let names: Vec<&str> = got.iter().map(|i| i.name.as_str()).collect();
        // 机器上同为 up 的还有 docker 网桥；默认口要落在 ens18 这种主口上，不在桥上
        assert_eq!(names, ["ens18", "br-5e9bc0f33e57", "tailscale0", "br-lan"]);
        assert_eq!(got[0].state, "up");
    }
}
