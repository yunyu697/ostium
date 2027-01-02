//! 网络测速：iperf3 服务端/客户端 + WAN HTTP 测速。
//!
//! iperf3 服务端用 systemd transient unit 跑，不挂在 Ostium 自己的 cgroup 里：
//! Ostium 升级/重启不会把测速服务一起带走，重启后由 `init()` 按配置恢复。
//! 服务端默认只绑一个明确的 IPv4 地址，不做 0.0.0.0 全接口监听；
//! iperf3 没有认证，暴露到 WAN 等于把带宽测试口开放给公网。
//!
//! WAN 测速走 curl，下载/上传/延迟分别取 curl 的 `%{speed_download}`、
//! `%{speed_upload}` 与 `%{time_connect}`。默认端点是 Cloudflare Speed，
//! 下载 URL 支持 `{bytes}` 占位，方便按配置改测试体积。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use landscape_common::config::ConfigId;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::wan_link::WanLinkConfig;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{Mutex, RwLock};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const CONFIG_FILE: &str = "speedtest.json";
const IPERF3_UNIT: &str = "ostium-iperf3-server";
const IPERF3_BIN: &str = "/usr/bin/iperf3";
const DEFAULT_IPERF3_PORT: u16 = 5201;
const MIN_PORT: u16 = 1024;
const MAX_DURATION_SECS: u32 = 60;
const MAX_STREAMS: u16 = 16;
const MIN_WAN_BYTES: u64 = 1_000_000;
const MAX_WAN_BYTES: u64 = 100_000_000;
const MAX_URL_LEN: usize = 2048;
const WAN_HISTORY_LEN: usize = 5;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
// 布尔量的「在跑」标记必须能被 Drop 复位：HTTP 客户端断开时 axum 会直接取消
// handler 的 future，写在 `.await` 之后的 `store(false)` 永远执行不到。
static IPERF3_RUNNING: AtomicBool = AtomicBool::new(false);
static WAN_RUNNING: AtomicBool = AtomicBool::new(false);
static LAST_IPERF3: Lazy<RwLock<Option<Iperf3Result>>> = Lazy::new(|| RwLock::new(None));
static WAN_HISTORY: Lazy<RwLock<Vec<WanResult>>> = Lazy::new(|| RwLock::new(Vec::new()));
static LAST_ERROR: Lazy<RwLock<String>> = Lazy::new(|| RwLock::new(String::new()));

/// 测速「在跑」标记的租约。
///
/// 标记由租约持有：测速任务结束、出错、panic 或被取消，租约都在 `Drop` 里把标记
/// 复位，所以不存在「某条路径忘了 store(false)」把界面卡在「正在测速」的形态。
/// 租约跟着**后台任务**走而不是跟着 HTTP 请求走：客户端中途断开只丢掉这次响应，
/// 测速本身继续跑完并把结果写进历史，界面下一轮轮询就能拿到读数。
struct RunLease(&'static AtomicBool);

impl RunLease {
    fn acquire(flag: &'static AtomicBool) -> Result<Self, ()> {
        if flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return Err(());
        }
        Ok(Self(flag))
    }
}

impl Drop for RunLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct SpeedtestConfig {
    pub iperf3_port: u16,
    pub iperf3_iface: String,
    pub iperf3_autostart: bool,
    pub wan_download_url: String,
    pub wan_upload_url: String,
    pub wan_latency_url: String,
    pub wan_download_bytes: u64,
    pub wan_upload_bytes: u64,
    pub updated_at: u64,
}

impl Default for SpeedtestConfig {
    fn default() -> Self {
        Self {
            iperf3_port: DEFAULT_IPERF3_PORT,
            iperf3_iface: String::new(),
            iperf3_autostart: false,
            wan_download_url: "https://speed.cloudflare.com/__down?bytes={bytes}".into(),
            wan_upload_url: "https://speed.cloudflare.com/__up".into(),
            wan_latency_url: "https://speed.cloudflare.com/__down?bytes=0".into(),
            wan_download_bytes: 25_000_000,
            wan_upload_bytes: 10_000_000,
            updated_at: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Iperf3Iface {
    pub name: String,
    pub ipv4: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Iperf3ServerStatus {
    pub installed: bool,
    pub running: bool,
    pub unit: String,
    pub port: u16,
    pub iface: String,
    pub bind_ip: String,
    pub pid: Option<u32>,
    pub autostart: bool,
    pub last_error: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Iperf3ServerRequest {
    pub port: u16,
    pub iface: String,
    #[serde(default)]
    pub autostart: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Iperf3RunRequest {
    pub host: String,
    #[serde(default)]
    pub port: u16,
    pub duration_secs: u32,
    pub streams: u16,
    /// upload：客户端发给服务端；download：服务端发给客户端（iperf3 -R）。
    pub direction: String,
    #[serde(default)]
    pub bind_iface: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Iperf3Result {
    pub host: String,
    pub port: u16,
    pub direction: String,
    pub streams: u16,
    pub mbps: f64,
    pub bytes: u64,
    pub seconds: f64,
    pub retransmits: u64,
    pub tested_at: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct WanResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub link_id: Option<String>,
    #[serde(default)]
    pub link_name: String,
    pub download_mbps: f64,
    pub upload_mbps: f64,
    pub latency_ms: f64,
    pub download_bytes: u64,
    pub upload_bytes: u64,
    pub download_secs: f64,
    pub upload_secs: f64,
    #[serde(default)]
    pub duration_secs: u32,
    #[serde(default)]
    pub streams: u16,
    pub tested_at: u64,
    pub download_url: String,
    pub upload_url: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct WanRunRequest {
    #[serde(default)]
    pub link_id: Option<String>,
    #[serde(default)]
    pub duration_secs: Option<u32>,
    #[serde(default)]
    pub streams: Option<u16>,
}

#[derive(Clone, Copy, Debug)]
struct WanRunOptions {
    duration_secs: u32,
    streams: u16,
}

#[derive(Clone, Debug)]
struct WanTarget {
    link_id: Option<String>,
    link_name: String,
    iface: Option<String>,
}

fn wan_link_display_name(link: &WanLinkConfig) -> String {
    let named = link.name.trim();
    if !named.is_empty() {
        return named.to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    if link.link_chain_id > 0 {
        parts.push(format!("WAN{}", link.link_chain_id));
    }
    let isp = link.isp.trim();
    if !isp.is_empty() {
        parts.push(isp.to_string());
    }
    if link.rated_mbps > 0 {
        parts.push(format!("{}M", link.rated_mbps));
    }
    if parts.is_empty() {
        let fallback = link.attach_iface_name.trim().to_uppercase();
        return if fallback.is_empty() { "WAN".to_string() } else { fallback };
    }
    parts.join(" ")
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SpeedtestSnapshot {
    pub supported: bool,
    pub installed: bool,
    pub config: SpeedtestConfig,
    pub ifaces: Vec<Iperf3Iface>,
    pub server: Iperf3ServerStatus,
    pub last_iperf3: Option<Iperf3Result>,
    pub wan: Option<WanResult>,
    pub wan_history: Vec<WanResult>,
    pub iperf3_running: bool,
    pub wan_running: bool,
    pub now: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct SpeedtestLogs {
    pub unit: String,
    pub lines: Vec<String>,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn load_config() -> SpeedtestConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_config(config: &SpeedtestConfig) -> Result<(), String> {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败：{e}"))?;
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn is_linux() -> bool {
    cfg!(target_os = "linux")
}

fn valid_iface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn valid_host(host: &str) -> bool {
    let host = host.trim();
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

fn valid_url(raw: &str) -> bool {
    let url = raw.trim();
    !url.is_empty()
        && url.len() <= MAX_URL_LEN
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(char::is_whitespace)
}

fn valid_bytes(bytes: u64) -> bool {
    (MIN_WAN_BYTES..=MAX_WAN_BYTES).contains(&bytes)
}

fn default_iface(ifaces: &[Iperf3Iface]) -> String {
    ifaces
        .iter()
        .find(|i| i.name == "br-lan")
        .or_else(|| ifaces.first())
        .map(|i| i.name.clone())
        .unwrap_or_default()
}

async fn list_ifaces() -> Result<Vec<Iperf3Iface>, String> {
    if !is_linux() {
        return Ok(Vec::new());
    }
    let (code, out, err) = run_timeout("ip", &["-4", "-o", "addr", "show"], 5)
        .await
        .map_err(|e| format!("读取接口失败：{e}"))?;
    if code != 0 {
        return Err(format!("读取接口失败：{}", err.trim()));
    }
    let mut ifaces = Vec::new();
    for line in out.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 || tokens[2] != "inet" {
            continue;
        }
        let name = tokens[1];
        if name == "lo" {
            continue;
        }
        let ipv4 = tokens[3].split('/').next().unwrap_or("").trim();
        if ipv4.is_empty() {
            continue;
        }
        ifaces.push(Iperf3Iface { name: name.to_string(), ipv4: ipv4.to_string() });
    }
    Ok(ifaces)
}

fn iface_ip(ifaces: &[Iperf3Iface], name: &str) -> Option<String> {
    ifaces.iter().find(|i| i.name == name).map(|i| i.ipv4.clone())
}

async fn iperf3_installed() -> bool {
    if !is_linux() {
        return false;
    }
    if PathBuf::from(IPERF3_BIN).exists() {
        return true;
    }
    run_timeout("sh", &["-c", "command -v iperf3 >/dev/null 2>&1"], 5)
        .await
        .map(|(code, _, _)| code == 0)
        .unwrap_or(false)
}

async fn server_running() -> bool {
    if !is_linux() {
        return false;
    }
    run_timeout("systemctl", &["is-active", "--quiet", IPERF3_UNIT], 5)
        .await
        .map(|(code, _, _)| code == 0)
        .unwrap_or(false)
}

async fn server_pid() -> Option<u32> {
    let (code, out, _) =
        run_timeout("systemctl", &["show", "-p", "MainPID", "--value", IPERF3_UNIT], 5)
            .await
            .ok()?;
    if code != 0 {
        return None;
    }
    let pid: u32 = out.trim().trim_start_matches("MainPID=").parse().ok()?;
    (pid > 0).then_some(pid)
}

async fn port_in_use(port: u16) -> bool {
    if !is_linux() {
        return false;
    }
    let Ok((code, out, _)) = run_timeout("ss", &["-lntu"], 5).await else {
        return false;
    };
    if code != 0 {
        return false;
    }
    let suffix = format!(":{port}");
    out.lines().any(|line| line.split_whitespace().any(|token| token.ends_with(&suffix)))
}

async fn start_server_unit(port: u16, bind_ip: &str) -> Result<(), String> {
    if !is_linux() {
        return Err("只有 Linux 路由器支持 iperf3 服务端".into());
    }
    let missing = !PathBuf::from(IPERF3_BIN).exists();
    if missing {
        return Err("iperf3 尚未安装".into());
    }
    if port_in_use(port).await {
        return Err(format!("端口 {port} 已被其它进程占用"));
    }
    let _ = run_timeout("systemctl", &["stop", IPERF3_UNIT], 10).await;
    let _ = run_timeout("systemctl", &["reset-failed", IPERF3_UNIT], 10).await;

    let port_text = port.to_string();
    let args = vec![
        format!("--unit={IPERF3_UNIT}"),
        "--description=Ostium iperf3 server".to_string(),
        "--collect".to_string(),
        "--property=Restart=no".to_string(),
        IPERF3_BIN.to_string(),
        "-s".to_string(),
        "-p".to_string(),
        port_text,
        "-B".to_string(),
        bind_ip.to_string(),
    ];
    let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, out, err) = run_timeout("systemd-run", &args_ref, 15)
        .await
        .map_err(|e| format!("启动 systemd-run 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("启动 iperf3 服务端失败：{detail}"));
    }

    tokio::time::sleep(Duration::from_millis(800)).await;
    if !server_running().await {
        let (_, logs, _) =
            run_timeout("journalctl", &["-u", IPERF3_UNIT, "-n", "20", "--no-pager"], 10)
                .await
                .unwrap_or((0, String::new(), String::new()));
        let tail = logs.lines().rev().take(4).collect::<Vec<_>>().join(" / ");
        return Err(format!("iperf3 服务端没有保持运行：{tail}"));
    }
    Ok(())
}

async fn stop_server_unit() -> Result<(), String> {
    if !is_linux() {
        return Ok(());
    }
    let (code, out, err) = run_timeout("systemctl", &["stop", IPERF3_UNIT], 15)
        .await
        .map_err(|e| format!("停止 iperf3 服务端失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        // unit 本来就不存在时 systemctl 也会返回非 0，这种情况不当作失败。
        if !detail.contains("not loaded") && !detail.contains("not found") {
            return Err(format!("停止 iperf3 服务端失败：{detail}"));
        }
    }
    let _ = run_timeout("systemctl", &["reset-failed", IPERF3_UNIT], 10).await;
    if server_running().await {
        return Err("iperf3 服务端仍在运行".into());
    }
    Ok(())
}

async fn install_iperf3() -> Result<(), String> {
    if iperf3_installed().await {
        return Ok(());
    }
    if !is_linux() {
        return Err("只有 Linux 路由器支持安装 iperf3".into());
    }
    let (code, out, err) =
        run_timeout("sh", &["-c", "DEBIAN_FRONTEND=noninteractive apt-get install -y iperf3"], 180)
            .await
            .map_err(|e| format!("安装 iperf3 失败：{e}"))?;
    if code != 0 || !iperf3_installed().await {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("安装 iperf3 失败：{}", detail.chars().take(240).collect::<String>()));
    }
    Ok(())
}

fn parse_curl_metrics(out: &str) -> HashMap<String, f64> {
    let mut metrics = HashMap::new();
    for token in out.split_whitespace() {
        if let Some((key, value)) = token.split_once('=')
            && let Ok(number) = value.parse::<f64>()
        {
            metrics.insert(key.to_string(), number);
        }
    }
    metrics
}

fn extract_iperf3(
    value: &Value,
    req: &Iperf3RunRequest,
    port: u16,
) -> Result<Iperf3Result, String> {
    let end = value.get("end").ok_or_else(|| "iperf3 JSON 缺少 end".to_string())?;
    let sent = end.get("sum_sent");
    let received = end.get("sum_received");
    let stats = if req.direction == "download" { received.or(sent) } else { sent.or(received) }
        .ok_or_else(|| "iperf3 JSON 缺少汇总数据".to_string())?;

    let bits_per_second = stats
        .get("bits_per_second")
        .and_then(Value::as_f64)
        .or_else(|| {
            let bytes = stats.get("bytes").and_then(Value::as_u64)?;
            let seconds = stats.get("seconds").and_then(Value::as_f64)?;
            (seconds > 0.0).then_some(bytes as f64 * 8.0 / seconds)
        })
        .ok_or_else(|| "iperf3 JSON 缺少吞吐".to_string())?;
    let bytes = stats.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    let seconds = stats.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
    let retransmits = ["sum_sent", "sum_received"]
        .iter()
        .filter_map(|key| end.get(*key))
        .filter_map(|stats| stats.get("retransmits").and_then(Value::as_u64))
        .max()
        .unwrap_or(0);

    Ok(Iperf3Result {
        host: req.host.trim().to_string(),
        port,
        direction: req.direction.clone(),
        streams: req.streams,
        mbps: bits_per_second / 1_000_000.0,
        bytes,
        seconds,
        retransmits,
        tested_at: now_secs(),
    })
}

async fn run_iperf3_client(req: Iperf3RunRequest) -> Result<Iperf3Result, String> {
    if !iperf3_installed().await {
        return Err("iperf3 尚未安装".into());
    }
    let host = req.host.trim();
    if !valid_host(host) {
        return Err("服务端地址不合法".into());
    }
    let port = if req.port == 0 { load_config().iperf3_port } else { req.port };
    if !(1..=65535).contains(&port) {
        return Err("端口不合法".into());
    }
    if req.duration_secs == 0 || req.duration_secs > MAX_DURATION_SECS {
        return Err(format!("测试时长必须在 1-{MAX_DURATION_SECS} 秒之间"));
    }
    if req.streams == 0 || req.streams > MAX_STREAMS {
        return Err(format!("并发流必须在 1-{MAX_STREAMS} 之间"));
    }
    if req.direction != "upload" && req.direction != "download" {
        return Err("方向只能是 upload 或 download".into());
    }

    let mut args = vec![
        "-c".to_string(),
        host.to_string(),
        "-p".to_string(),
        port.to_string(),
        "-t".to_string(),
        req.duration_secs.to_string(),
        "-P".to_string(),
        req.streams.to_string(),
        "-J".to_string(),
    ];
    if req.direction == "download" {
        args.push("-R".to_string());
    }
    if !req.bind_iface.is_empty() {
        if !valid_iface(&req.bind_iface) {
            return Err("绑定接口不合法".into());
        }
        let ifaces = list_ifaces().await?;
        let ip = iface_ip(&ifaces, &req.bind_iface)
            .ok_or_else(|| format!("接口 {} 没有 IPv4 地址", req.bind_iface))?;
        args.push("-B".to_string());
        args.push(ip);
    }

    let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
    let timeout = req.duration_secs as u64 + 20;
    let (code, out, err) = run_timeout("iperf3", &args_ref, timeout)
        .await
        .map_err(|e| format!("执行 iperf3 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!(
            "iperf3 测试失败：{}",
            detail.lines().rev().take(3).collect::<Vec<_>>().join(" / ")
        ));
    }
    let value: Value =
        serde_json::from_str(&out).map_err(|e| format!("解析 iperf3 JSON 失败：{e}"))?;
    extract_iperf3(&value, &req, port)
}

fn curl_iface_args(args: &mut Vec<String>, iface: Option<&str>) {
    if let Some(iface) = iface.filter(|value| !value.trim().is_empty()) {
        args.push("--interface".to_string());
        args.push(iface.to_string());
    }
}

async fn download_stream(
    download_url: String,
    iface: Option<String>,
    duration_secs: u32,
) -> Result<f64, String> {
    let started = Instant::now();
    let mut total_bytes = 0.0_f64;
    let dl_format =
        "http=%{http_code} size=%{size_download} speed=%{speed_download} time=%{time_total}";
    loop {
        let elapsed = started.elapsed().as_secs_f64();
        if elapsed >= duration_secs as f64 {
            break;
        }
        let remain = (duration_secs as f64 - elapsed).max(0.2);
        let max_time = format!("{remain:.2}");
        let mut args: Vec<String> = vec![
            "-L".into(),
            "-sS".into(),
            "--max-time".into(),
            max_time.clone(),
            "-o".into(),
            "/dev/null".into(),
            "-w".into(),
            dl_format.into(),
        ];
        curl_iface_args(&mut args, iface.as_deref());
        args.push(download_url.clone());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let timeout = remain.ceil() as u64 + 5;
        let (code, out, err) =
            run_timeout("curl", &refs, timeout).await.map_err(|e| format!("下载测速失败：{e}"))?;
        if code != 0 && code != 28 {
            return Err(format!("下载测速失败：{}", err.trim()));
        }
        let metrics = parse_curl_metrics(&out);
        if let Some(http) = metrics.get("http")
            && !(200.0..400.0).contains(http)
        {
            return Err(format!("下载测速返回 HTTP {http:.0}"));
        }
        let size = metrics.get("size").copied().unwrap_or(0.0);
        total_bytes += size;
        if code == 28 {
            break;
        }
        if size <= 0.0 {
            return Err("下载测速没有拿到有效数据".into());
        }
    }
    if total_bytes <= 0.0 {
        return Err("下载测速没有拿到有效数据".into());
    }
    Ok(total_bytes)
}

async fn upload_stream(
    upload_url: String,
    data_arg: String,
    iface: Option<String>,
    duration_secs: u32,
) -> Result<f64, String> {
    let started = Instant::now();
    let mut total_bytes = 0.0_f64;
    let up_format =
        "http=%{http_code} size=%{size_upload} speed=%{speed_upload} time=%{time_total}";
    loop {
        let elapsed = started.elapsed().as_secs_f64();
        if elapsed >= duration_secs as f64 {
            break;
        }
        let remain = (duration_secs as f64 - elapsed).max(0.2);
        let max_time = format!("{remain:.2}");
        let mut args: Vec<String> = vec![
            "-L".into(),
            "-sS".into(),
            "--max-time".into(),
            max_time.clone(),
            "-o".into(),
            "/dev/null".into(),
            "-X".into(),
            "POST".into(),
            "-H".into(),
            "Expect:".into(),
            "-H".into(),
            "Content-Type: application/octet-stream".into(),
            "--data-binary".into(),
            data_arg.clone(),
            "-w".into(),
            up_format.into(),
        ];
        curl_iface_args(&mut args, iface.as_deref());
        args.push(upload_url.clone());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let timeout = remain.ceil() as u64 + 5;
        let (code, out, err) =
            run_timeout("curl", &refs, timeout).await.map_err(|e| format!("上传测速失败：{e}"))?;
        if code != 0 && code != 28 {
            return Err(format!("上传测速失败：{}", err.trim()));
        }
        let metrics = parse_curl_metrics(&out);
        let size = metrics.get("size").copied().unwrap_or(0.0);
        if let Some(http) = metrics.get("http").copied()
            && http > 0.0
            && !(200.0..400.0).contains(&http)
        {
            return Err(format!("上传测速返回 HTTP {http:.0}"));
        }
        if size <= 0.0 {
            return Err("上传测速没有拿到有效数据".into());
        }
        total_bytes += size;
        if code == 28 {
            break;
        }
    }
    if total_bytes <= 0.0 {
        return Err("上传测速没有拿到有效数据".into());
    }
    Ok(total_bytes)
}

async fn run_wan_speed(
    config: &SpeedtestConfig,
    target: &WanTarget,
    options: WanRunOptions,
) -> Result<WanResult, String> {
    let download_url = config
        .wan_download_url
        .replace("{bytes}", &config.wan_download_bytes.min(90_000_000).to_string());
    let upload_url = config.wan_upload_url.trim().to_string();
    let latency_url = config.wan_latency_url.replace("{bytes}", "0");
    if !valid_url(&download_url) || !valid_url(&upload_url) || !valid_url(&latency_url) {
        return Err("测速 URL 必须是 http/https 地址".into());
    }
    let duration_secs = options.duration_secs;
    let download_started = Instant::now();
    let dl_tasks = (0..options.streams)
        .map(|_| download_stream(download_url.clone(), target.iface.clone(), duration_secs));
    let dl_results = futures::future::join_all(dl_tasks).await;
    let download_secs = download_started.elapsed().as_secs_f64().max(0.001);
    let mut download_bytes = 0.0_f64;
    for result in dl_results {
        download_bytes += result?;
    }
    if download_bytes <= 0.0 {
        return Err("下载测速没有拿到有效数据".into());
    }

    let temp_path =
        LAND_HOME_PATH.join(format!(".speedtest-upload-{}-{}.bin", now_secs(), std::process::id()));
    let prepare = (|| -> Result<(), String> {
        let file =
            fs::File::create(&temp_path).map_err(|e| format!("创建上传测试文件失败：{e}"))?;
        file.set_len(config.wan_upload_bytes)
            .map_err(|e| format!("设置上传测试文件大小失败：{e}"))?;
        Ok(())
    })();
    if let Err(e) = prepare {
        let _ = fs::remove_file(&temp_path);
        return Err(e);
    }
    let data_arg = format!("@{}", temp_path.display());
    let upload_started = Instant::now();
    let up_tasks = (0..options.streams).map(|_| {
        upload_stream(upload_url.clone(), data_arg.clone(), target.iface.clone(), duration_secs)
    });
    let up_results = futures::future::join_all(up_tasks).await;
    let _ = fs::remove_file(&temp_path);
    let mut upload_bytes = 0.0_f64;
    for result in up_results {
        upload_bytes += result?;
    }
    let upload_secs = upload_started.elapsed().as_secs_f64().max(0.001);

    let mut latency_args: Vec<String> = vec![
        "-L".into(),
        "-sS".into(),
        "--max-time".into(),
        "30".into(),
        "-o".into(),
        "/dev/null".into(),
        "-w".into(),
        "http=%{http_code} connect=%{time_connect} tls=%{time_appconnect} first=%{time_starttransfer}"
            .into(),
    ];
    curl_iface_args(&mut latency_args, target.iface.as_deref());
    latency_args.push(latency_url);
    let latency_refs: Vec<&str> = latency_args.iter().map(String::as_str).collect();
    let latency = run_timeout("curl", &latency_refs, 40)
        .await
        .ok()
        .and_then(|(code, out, _)| (code == 0).then_some(out))
        .and_then(|out| parse_curl_metrics(&out).get("connect").copied())
        .unwrap_or(0.0);

    Ok(WanResult {
        ok: true,
        error: None,
        link_id: target.link_id.clone(),
        link_name: target.link_name.clone(),
        download_mbps: download_bytes * 8.0 / download_secs / 1_000_000.0,
        upload_mbps: upload_bytes * 8.0 / upload_secs / 1_000_000.0,
        latency_ms: latency * 1000.0,
        download_bytes: download_bytes as u64,
        upload_bytes: upload_bytes as u64,
        download_secs,
        upload_secs,
        duration_secs,
        streams: options.streams,
        tested_at: now_secs(),
        download_url,
        upload_url,
    })
}

async fn set_last_error(message: impl Into<String>) {
    *LAST_ERROR.write().await = message.into();
}

async fn status_snapshot() -> SpeedtestSnapshot {
    let config = load_config();
    let installed = iperf3_installed().await;
    let ifaces = list_ifaces().await.unwrap_or_default();
    let running = server_running().await;
    let iface = if config.iperf3_iface.is_empty() {
        default_iface(&ifaces)
    } else {
        config.iperf3_iface.clone()
    };
    let bind_ip = iface_ip(&ifaces, &iface).unwrap_or_default();
    let last_iperf3 = LAST_IPERF3.read().await.clone();
    let wan_history = WAN_HISTORY.read().await.clone();
    let wan = wan_history.iter().find(|item| item.ok).cloned();
    let last_error = LAST_ERROR.read().await.clone();
    SpeedtestSnapshot {
        supported: is_linux(),
        installed,
        server: Iperf3ServerStatus {
            installed,
            running,
            unit: IPERF3_UNIT.to_string(),
            port: config.iperf3_port,
            iface,
            bind_ip,
            pid: if running { server_pid().await } else { None },
            autostart: config.iperf3_autostart,
            last_error,
        },
        config,
        ifaces,
        last_iperf3,
        wan,
        wan_history,
        iperf3_running: IPERF3_RUNNING.load(Ordering::SeqCst),
        wan_running: WAN_RUNNING.load(Ordering::SeqCst),
        now: now_secs(),
    }
}

async fn validate_config(config: &mut SpeedtestConfig) -> Result<(), String> {
    if !(MIN_PORT..=65535).contains(&config.iperf3_port) {
        return Err(format!("iperf3 端口必须在 {MIN_PORT}-65535 之间"));
    }
    if config.iperf3_iface.trim().is_empty() {
        config.iperf3_iface = default_iface(&list_ifaces().await?);
    }
    if !valid_iface(&config.iperf3_iface) {
        return Err("iperf3 绑定接口不合法".into());
    }
    if iface_ip(&list_ifaces().await?, &config.iperf3_iface).is_none() {
        return Err(format!("接口 {} 没有 IPv4 地址", config.iperf3_iface));
    }
    if !valid_bytes(config.wan_download_bytes) || !valid_bytes(config.wan_upload_bytes) {
        return Err(format!(
            "测速体积必须在 {} MB - {} MB 之间",
            MIN_WAN_BYTES / 1_000_000,
            MAX_WAN_BYTES / 1_000_000
        ));
    }
    let download =
        config.wan_download_url.replace("{bytes}", &config.wan_download_bytes.to_string());
    let latency = config.wan_latency_url.replace("{bytes}", "0");
    if !valid_url(&download) || !valid_url(&config.wan_upload_url) || !valid_url(&latency) {
        return Err("测速 URL 必须是 http/https 地址".into());
    }
    Ok(())
}

pub fn init() {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(8)).await;
        let _guard = LOCK.lock().await;
        let config = load_config();
        if !config.iperf3_autostart || !is_linux() || !iperf3_installed().await {
            return;
        }
        if server_running().await {
            return;
        }
        let ifaces = match list_ifaces().await {
            Ok(ifaces) => ifaces,
            Err(e) => {
                set_last_error(e).await;
                return;
            }
        };
        let Some(ip) = iface_ip(&ifaces, &config.iperf3_iface) else {
            set_last_error(format!("接口 {} 没有 IPv4 地址", config.iperf3_iface)).await;
            return;
        };
        match start_server_unit(config.iperf3_port, &ip).await {
            Ok(()) => set_last_error("").await,
            Err(e) => set_last_error(e).await,
        }
    });
}

#[utoipa::path(
    get,
    path = "/speedtest",
    tag = "System Config",
    operation_id = "get_speedtest",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestSnapshot>)))
)]
pub async fn get_speedtest() -> LandscapeApiResult<SpeedtestSnapshot> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    put,
    path = "/speedtest/config",
    tag = "System Config",
    operation_id = "save_speedtest_config",
    request_body = SpeedtestConfig,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestSnapshot>)))
)]
pub async fn save_speedtest_config(
    Json(mut config): Json<SpeedtestConfig>,
) -> LandscapeApiResult<SpeedtestSnapshot> {
    let _guard = LOCK.lock().await;
    let ifaces = list_ifaces().await.map_err(LandscapeApiError::Speedtest)?;
    if config.iperf3_iface.trim().is_empty() {
        config.iperf3_iface = default_iface(&ifaces);
    }
    let running = server_running().await;
    let previous = load_config();
    if running
        && (previous.iperf3_port != config.iperf3_port
            || previous.iperf3_iface != config.iperf3_iface)
    {
        return Err(LandscapeApiError::SpeedtestConflict(
            "iperf3 服务端正在运行，先停止再改端口或接口".into(),
        ));
    }
    validate_config(&mut config).await.map_err(LandscapeApiError::Speedtest)?;
    config.updated_at = now_secs();
    write_config(&config).map_err(LandscapeApiError::Speedtest)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/speedtest/iperf3/install",
    tag = "System Config",
    operation_id = "install_iperf3",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestSnapshot>)))
)]
pub async fn install_iperf3_handler() -> LandscapeApiResult<SpeedtestSnapshot> {
    let _guard = LOCK.lock().await;
    if let Err(e) = install_iperf3().await {
        set_last_error(e.clone()).await;
        return Err(LandscapeApiError::Speedtest(e));
    }
    set_last_error("").await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/speedtest/iperf3/server/start",
    tag = "System Config",
    operation_id = "start_iperf3_server",
    request_body = Iperf3ServerRequest,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestSnapshot>)))
)]
pub async fn start_iperf3_server(
    Json(req): Json<Iperf3ServerRequest>,
) -> LandscapeApiResult<SpeedtestSnapshot> {
    let _guard = LOCK.lock().await;
    if !iperf3_installed().await {
        return Err(LandscapeApiError::Speedtest("iperf3 尚未安装".into()));
    }
    if !(MIN_PORT..=65535).contains(&req.port) {
        return Err(LandscapeApiError::Speedtest(format!("端口必须在 {MIN_PORT}-65535 之间")));
    }
    let ifaces = list_ifaces().await.map_err(LandscapeApiError::Speedtest)?;
    let iface = if req.iface.trim().is_empty() {
        default_iface(&ifaces)
    } else {
        req.iface.trim().to_string()
    };
    if !valid_iface(&iface) {
        return Err(LandscapeApiError::Speedtest("绑定接口不合法".into()));
    }
    let ip = iface_ip(&ifaces, &iface)
        .ok_or_else(|| LandscapeApiError::Speedtest(format!("接口 {iface} 没有 IPv4 地址")))?;

    let previous = load_config();
    let was_running = server_running().await;
    if was_running {
        stop_server_unit().await.map_err(LandscapeApiError::Speedtest)?;
    }
    if let Err(e) = start_server_unit(req.port, &ip).await {
        if was_running && let Some(previous_ip) = iface_ip(&ifaces, &previous.iperf3_iface) {
            let _ = start_server_unit(previous.iperf3_port, &previous_ip).await;
        }
        set_last_error(e.clone()).await;
        return Err(LandscapeApiError::Speedtest(e));
    }

    let mut config = previous;
    config.iperf3_port = req.port;
    config.iperf3_iface = iface;
    config.iperf3_autostart = req.autostart;
    config.updated_at = now_secs();
    if let Err(e) = write_config(&config) {
        let _ = stop_server_unit().await;
        set_last_error(e.clone()).await;
        return Err(LandscapeApiError::Speedtest(e));
    }
    set_last_error("").await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/speedtest/iperf3/server/stop",
    tag = "System Config",
    operation_id = "stop_iperf3_server",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestSnapshot>)))
)]
pub async fn stop_iperf3_server() -> LandscapeApiResult<SpeedtestSnapshot> {
    let _guard = LOCK.lock().await;
    stop_server_unit().await.map_err(LandscapeApiError::Speedtest)?;
    set_last_error("").await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/speedtest/iperf3/logs",
    tag = "System Config",
    operation_id = "get_iperf3_logs",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<SpeedtestLogs>)))
)]
pub async fn get_iperf3_logs() -> LandscapeApiResult<SpeedtestLogs> {
    let lines = if is_linux() {
        run_timeout("journalctl", &["-u", IPERF3_UNIT, "-n", "40", "--no-pager"], 10)
            .await
            .map(|(_, out, _)| out.lines().map(str::to_string).collect())
            .unwrap_or_else(|_| Vec::new())
    } else {
        Vec::new()
    };
    LandscapeApiResp::success(SpeedtestLogs { unit: IPERF3_UNIT.to_string(), lines })
}

async fn run_iperf3_task(req: Iperf3RunRequest, lease: RunLease) -> Result<Iperf3Result, String> {
    let result = run_iperf3_client(req).await;
    drop(lease);
    match &result {
        Ok(result) => {
            *LAST_IPERF3.write().await = Some(result.clone());
            set_last_error("").await;
        }
        Err(e) => set_last_error(e.clone()).await,
    }
    result
}

#[utoipa::path(
    post,
    path = "/speedtest/iperf3/run",
    tag = "System Config",
    operation_id = "run_iperf3_client",
    request_body = Iperf3RunRequest,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Iperf3Result>)))
)]
pub async fn run_iperf3_client_handler(
    Json(req): Json<Iperf3RunRequest>,
) -> LandscapeApiResult<Iperf3Result> {
    let lease = RunLease::acquire(&IPERF3_RUNNING)
        .map_err(|_| LandscapeApiError::SpeedtestConflict("已有 iperf3 测试在运行".into()))?;
    match tokio::spawn(run_iperf3_task(req, lease)).await {
        Ok(Ok(result)) => LandscapeApiResp::success(result),
        Ok(Err(e)) => Err(LandscapeApiError::Speedtest(e)),
        Err(e) => Err(LandscapeApiError::Speedtest(format!("iperf3 测试任务异常退出：{e}"))),
    }
}

async fn resolve_wan_target(
    state: &LandscapeApp,
    link_id: Option<&str>,
) -> Result<WanTarget, String> {
    let links = state
        .managed
        .wan_link_service
        .list()
        .await
        .map_err(|e| format!("读取链路清单失败：{e:?}"))?;
    let link = if let Some(raw) = link_id.map(str::trim).filter(|value| !value.is_empty()) {
        let id = ConfigId::parse_str(raw).map_err(|_| "测试链路 ID 无效".to_string())?;
        links.into_iter().find(|item| item.id == id).ok_or_else(|| "测试链路不存在".to_string())?
    } else {
        links.into_iter().next().ok_or_else(|| "没有可测速的 WAN 链路".to_string())?
    };
    let iface = link.section_iface_name().trim().to_string();
    Ok(WanTarget {
        link_id: Some(link.id.to_string()),
        link_name: wan_link_display_name(&link),
        iface: (!iface.is_empty()).then_some(iface),
    })
}

async fn run_wan_speed_task(
    config: SpeedtestConfig,
    target: WanTarget,
    options: WanRunOptions,
    lease: RunLease,
) -> Result<WanResult, String> {
    let result = run_wan_speed(&config, &target, options).await;
    drop(lease);
    match &result {
        Ok(result) => {
            {
                let mut history = WAN_HISTORY.write().await;
                history.insert(0, result.clone());
                history.truncate(WAN_HISTORY_LEN);
            }
            set_last_error("").await;
        }
        Err(e) => {
            {
                let mut history = WAN_HISTORY.write().await;
                history.insert(
                    0,
                    WanResult {
                        ok: false,
                        error: Some(e.clone()),
                        link_id: target.link_id.clone(),
                        link_name: target.link_name.clone(),
                        download_mbps: 0.0,
                        upload_mbps: 0.0,
                        latency_ms: 0.0,
                        download_bytes: 0,
                        upload_bytes: 0,
                        download_secs: 0.0,
                        upload_secs: 0.0,
                        duration_secs: options.duration_secs,
                        streams: options.streams,
                        tested_at: now_secs(),
                        download_url: config.wan_download_url.clone(),
                        upload_url: config.wan_upload_url.clone(),
                    },
                );
                history.truncate(WAN_HISTORY_LEN);
            }
            set_last_error(e.clone()).await;
        }
    }
    result
}

#[utoipa::path(
    post,
    path = "/speedtest/wan/run",
    tag = "System Config",
    operation_id = "run_wan_speed",
    request_body = WanRunRequest,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<WanResult>)))
)]
pub async fn run_wan_speed_handler(
    State(state): State<LandscapeApp>,
    Json(req): Json<WanRunRequest>,
) -> LandscapeApiResult<WanResult> {
    let duration_secs = req.duration_secs.unwrap_or(10);
    if !(5..=MAX_DURATION_SECS).contains(&duration_secs) {
        return Err(LandscapeApiError::Speedtest(format!(
            "下载时长必须在 5-{MAX_DURATION_SECS} 秒之间"
        )));
    }
    let streams = req.streams.unwrap_or(4);
    if streams == 0 || streams > MAX_STREAMS {
        return Err(LandscapeApiError::Speedtest(format!("并发连接必须在 1-{MAX_STREAMS} 之间")));
    }
    let target = resolve_wan_target(&state, req.link_id.as_deref())
        .await
        .map_err(LandscapeApiError::Speedtest)?;
    let lease = RunLease::acquire(&WAN_RUNNING)
        .map_err(|_| LandscapeApiError::SpeedtestConflict("已有 WAN 测速在运行".into()))?;
    let config = load_config();
    let options = WanRunOptions { duration_secs, streams };
    match tokio::spawn(run_wan_speed_task(config, target, options, lease)).await {
        Ok(Ok(result)) => LandscapeApiResp::success(result),
        Ok(Err(e)) => Err(LandscapeApiError::Speedtest(e)),
        Err(e) => Err(LandscapeApiError::Speedtest(format!("WAN 测速任务异常退出：{e}"))),
    }
}

pub fn get_speedtest_paths() -> OpenApiRouter<LandscapeApp> {
    // 一个 `routes!` 里不能放多个同方法 handler；这里每个 handler 单独注册，
    // 避免 axum 在构造 MethodRouter 时直接 panic。
    OpenApiRouter::new()
        .routes(routes!(get_speedtest))
        .routes(routes!(save_speedtest_config))
        .routes(routes!(install_iperf3_handler))
        .routes(routes!(start_iperf3_server))
        .routes(routes!(stop_iperf3_server))
        .routes(routes!(get_iperf3_logs))
        .routes(routes!(run_iperf3_client_handler))
        .routes(routes!(run_wan_speed_handler))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_hosts_and_interfaces() {
        assert!(valid_host("192.168.5.1"));
        assert!(valid_host("iperf.example.com"));
        assert!(valid_host("2001:db8::1"));
        assert!(!valid_host("-oops"));
        assert!(!valid_host("host name"));
        assert!(valid_iface("br-lan"));
        assert!(!valid_iface(""));
        assert!(!valid_iface("ens 18"));
    }

    #[test]
    fn parses_curl_metrics() {
        let metrics = parse_curl_metrics("http=200 size=25000000 speed=543446.1 time=3.68");
        assert_eq!(metrics.get("http"), Some(&200.0));
        assert_eq!(metrics.get("size"), Some(&25_000_000.0));
        assert!(metrics.get("speed").copied().unwrap_or(0.0) > 0.0);
    }

    #[test]
    fn extracts_iperf3_upload_and_download() {
        let json = serde_json::json!({
            "end": {
                "sum_sent": { "bytes": 1000, "seconds": 1.0, "bits_per_second": 8000.0, "retransmits": 3 },
                "sum_received": { "bytes": 900, "seconds": 1.0, "bits_per_second": 7200.0, "retransmits": 0 }
            }
        });
        let mut req = Iperf3RunRequest {
            host: "192.168.5.1".into(),
            port: 5201,
            duration_secs: 5,
            streams: 1,
            direction: "upload".into(),
            bind_iface: String::new(),
        };
        let result = extract_iperf3(&json, &req, 5201).unwrap();
        assert_eq!(result.mbps, 0.008);
        assert_eq!(result.retransmits, 3);
        req.direction = "download".into();
        let result = extract_iperf3(&json, &req, 5201).unwrap();
        assert_eq!(result.mbps, 0.0072);
    }

    #[test]
    fn run_lease_is_exclusive_and_self_releasing() {
        static A: AtomicBool = AtomicBool::new(false);
        static B: AtomicBool = AtomicBool::new(false);
        {
            let _held = RunLease::acquire(&A).expect("首次应当拿到");
            assert!(RunLease::acquire(&A).is_err(), "占着的时候第二次必须被拒");
            assert!(RunLease::acquire(&B).is_ok(), "不同标记互不阻塞");
            assert!(A.load(Ordering::SeqCst));
        }
        assert!(!A.load(Ordering::SeqCst), "租约离开作用域必须把标记复位");
        assert!(RunLease::acquire(&A).is_ok(), "复位之后应当能再拿到");
    }

    #[test]
    fn validates_url_and_bytes() {
        assert!(valid_url("https://speed.cloudflare.com/__down?bytes=1000"));
        assert!(!valid_url("ftp://example.com"));
        assert!(!valid_url("https://example.com/a b"));
        assert!(valid_bytes(10_000_000));
        assert!(!valid_bytes(500_000));
    }
}
