//! frp：Ostium 只做 frpc 客户端，frps 留在外部。
//!
//! 配置落在 `LAND_HOME_PATH/frp/frp.json` 与 `frpc.toml`（0600），二进制固定
//! `LAND_HOME_PATH/frp/bin/frpc`，systemd 单元固定 `ostium-frpc.service`。
//! 安装走官方 GitHub Release 的 tar.gz，下载后按同一 Release 的 SHA256 清单校验；
//! 只接受 Linux 上的 x86_64 / aarch64 / armv7，不尝试在别的平台伪造可用。
//!
//! 安全边界：
//! - token 只存本机，列表接口不返回；
//! - `serverAddr` 为空时允许保存草稿，但不允许启动；
//! - 面板 6443 经 frp 暴露时只在界面上提示“仅放行对应 remotePort + token/TLS”，
//!   不自动替你开公网端口；
//! - 改配置时若 unit 正在跑，先写临时文件再 `systemctl restart`，失败恢复旧 TOML
//!   并重启旧配置，不做“写坏不回头”。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;

use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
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

const CONFIG_FILE: &str = "frp.json";
const UNIT_NAME: &str = "ostium-frpc.service";
const UNIT_PATH: &str = "/etc/systemd/system/ostium-frpc.service";
const DEFAULT_SERVER_PORT: u16 = 7000;
const FRP_REPO: &str = "fatedier/frp";
const PANEL_PORT: u16 = 6443;
const ADMIN_PORT: u16 = 7400;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FrpConfig {
    pub server_addr: String,
    pub server_port: u16,
    pub token: String,
    pub tls_enable: bool,
    pub transport: String,
    pub login_fail_exit: bool,
    pub check_updates: bool,
    pub proxies: Vec<FrpProxy>,
    pub updated_at: u64,
}

impl Default for FrpConfig {
    fn default() -> Self {
        Self {
            server_addr: String::new(),
            server_port: DEFAULT_SERVER_PORT,
            token: String::new(),
            tls_enable: true,
            transport: "tcp".into(),
            login_fail_exit: false,
            check_updates: true,
            proxies: Vec::new(),
            updated_at: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct FrpProxy {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub local_ip: String,
    pub local_port: u16,
    #[serde(default)]
    pub remote_port: Option<u16>,
    #[serde(default)]
    pub custom_domains: String,
    #[serde(default)]
    pub subdomain: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FrpProxyView {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_port: Option<u16>,
    pub custom_domains: String,
    pub subdomain: String,
    pub enabled: bool,
    pub online: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FrpConfigView {
    pub server_addr: String,
    pub server_port: u16,
    pub has_token: bool,
    pub tls_enable: bool,
    pub transport: String,
    pub login_fail_exit: bool,
    pub check_updates: bool,
    pub proxies: Vec<FrpProxyView>,
    pub updated_at: u64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FrpStatus {
    pub supported: bool,
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub current_version: String,
    pub binary_path: String,
    pub config_path: String,
    pub unit: String,
    pub config: FrpConfigView,
    pub last_error: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct FrpConfigInput {
    pub server_addr: String,
    pub server_port: u16,
    /// 留空表示不改已有 token；`clear_token=true` 才清空。
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub clear_token: bool,
    #[serde(default)]
    pub tls_enable: bool,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub login_fail_exit: bool,
    #[serde(default = "default_true")]
    pub check_updates: bool,
    #[serde(default)]
    pub proxies: Vec<FrpProxy>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct FrpInstallInput {
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FrpReleaseInfo {
    pub current: String,
    pub latest: String,
    pub versions: Vec<String>,
    pub source: String,
}

#[derive(Debug, Deserialize)]
pub struct FrpLogQuery {
    pub tail: Option<u32>,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn frp_dir() -> PathBuf {
    LAND_HOME_PATH.join("frp")
}

fn json_path() -> PathBuf {
    frp_dir().join(CONFIG_FILE)
}

fn bin_path() -> PathBuf {
    frp_dir().join("bin").join("frpc")
}

fn toml_path() -> PathBuf {
    frp_dir().join("frpc.toml")
}

fn read_config() -> FrpConfig {
    fs::read_to_string(json_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_secret(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建 {} 失败：{e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, body).map_err(|e| format!("写临时文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| format!("替换文件失败：{e}"))?;
    Ok(())
}

fn write_json(config: &FrpConfig) -> Result<(), String> {
    let body = serde_json::to_string_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    write_secret(&json_path(), &body)
}

fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn proxy_domains(proxy: &FrpProxy) -> Vec<String> {
    proxy
        .custom_domains
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn render_conf(config: &FrpConfig) -> String {
    let mut out = String::new();
    out.push_str(&format!("serverAddr = {}\n", toml_string(config.server_addr.trim())));
    out.push_str(&format!("serverPort = {}\n", config.server_port));
    out.push_str("webServer.addr = \"127.0.0.1\"\n");
    out.push_str(&format!("webServer.port = {ADMIN_PORT}\n"));
    out.push_str(&format!("loginFailExit = {}\n", config.login_fail_exit));
    out.push_str(&format!("transport.protocol = {}\n", toml_string(&config.transport)));
    out.push_str(&format!("transport.tls.enable = {}\n", config.tls_enable));
    out.push_str("auth.method = \"token\"\n");
    if !config.token.trim().is_empty() {
        out.push_str(&format!("auth.token = {}\n", toml_string(config.token.trim())));
    }
    for proxy in config.proxies.iter().filter(|proxy| proxy.enabled) {
        out.push_str("\n[[proxies]]\n");
        out.push_str(&format!("name = {}\n", toml_string(&proxy.name)));
        out.push_str(&format!("type = {}\n", toml_string(&proxy.kind)));
        out.push_str(&format!("localIP = {}\n", toml_string(proxy.local_ip.trim())));
        out.push_str(&format!("localPort = {}\n", proxy.local_port));
        if matches!(proxy.kind.as_str(), "tcp" | "udp") {
            if let Some(port) = proxy.remote_port {
                out.push_str(&format!("remotePort = {port}\n"));
            }
        } else {
            let domains = proxy_domains(proxy);
            if !domains.is_empty() {
                out.push_str("customDomains = [");
                for (idx, domain) in domains.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&toml_string(domain));
                }
                out.push_str("]\n");
            }
            if !proxy.subdomain.trim().is_empty() {
                out.push_str(&format!("subdomain = {}\n", toml_string(proxy.subdomain.trim())));
            }
        }
    }
    out
}

fn write_toml(config: &FrpConfig) -> Result<(), String> {
    write_secret(&toml_path(), &render_conf(config))
}

fn valid_host(raw: &str) -> bool {
    let value = raw.trim();
    !value.is_empty()
        && value.len() <= 253
        && !value.chars().any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '\\')
}

fn valid_proxy_name(raw: &str) -> bool {
    let name = raw.trim();
    !name.is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(|c| c.is_control() || c == '"' || c == '\\')
}

fn valid_proxy_kind(kind: &str) -> bool {
    matches!(kind.trim(), "tcp" | "udp" | "http" | "https")
}

fn validate_config(config: &FrpConfig) -> Result<(), String> {
    if !config.server_addr.trim().is_empty() && !valid_host(&config.server_addr) {
        return Err("frps 地址必须是主机名或 IP，不能包含空白、斜杠或控制字符".into());
    }
    if !(1..=65535).contains(&config.server_port) {
        return Err("frps 端口必须在 1–65535".into());
    }
    if !matches!(config.transport.as_str(), "tcp" | "kcp" | "quic" | "websocket") {
        return Err("传输协议只能是 tcp / kcp / quic / websocket".into());
    }
    if config.token.chars().count() > 256 || config.token.chars().any(char::is_control) {
        return Err("token 最长 256 字符，且不能包含控制字符".into());
    }
    let mut names = std::collections::HashSet::new();
    let mut remote_ports = std::collections::HashSet::new();
    for (idx, proxy) in config.proxies.iter().enumerate() {
        let label = if proxy.name.trim().is_empty() {
            format!("第 {} 条代理", idx + 1)
        } else {
            proxy.name.trim().to_string()
        };
        if !valid_proxy_name(&proxy.name) {
            return Err(format!("{label}：代理名称必须是 1–64 个字符，不能包含引号或控制字符"));
        }
        if !names.insert(proxy.name.trim()) {
            return Err(format!("{label}：代理名称重复"));
        }
        if !valid_proxy_kind(&proxy.kind) {
            return Err(format!("{label}：类型只能是 tcp / udp / http / https"));
        }
        if !valid_host(&proxy.local_ip) {
            return Err(format!("{label}：本地地址不合法"));
        }
        if !(1..=65535).contains(&proxy.local_port) {
            return Err(format!("{label}：本地端口必须在 1–65535"));
        }
        match proxy.kind.trim() {
            "tcp" | "udp" => {
                let Some(port) = proxy.remote_port else {
                    return Err(format!("{label}：tcp/udp 必须填 frps 侧 remotePort"));
                };
                if !(1..=65535).contains(&port) {
                    return Err(format!("{label}：remotePort 必须在 1–65535"));
                }
                if !remote_ports.insert(port) {
                    return Err(format!("{label}：remotePort {port} 与其他代理重复"));
                }
            }
            "http" | "https"
                if proxy_domains(proxy).is_empty() && proxy.subdomain.trim().is_empty() =>
            {
                return Err(format!("{label}：http/https 必须填 customDomains 或 subdomain"));
            }
            _ => {}
        }
    }
    Ok(())
}

fn view_config(config: &FrpConfig, online: &std::collections::HashSet<String>) -> FrpConfigView {
    FrpConfigView {
        server_addr: config.server_addr.clone(),
        server_port: config.server_port,
        has_token: !config.token.trim().is_empty(),
        tls_enable: config.tls_enable,
        transport: config.transport.clone(),
        login_fail_exit: config.login_fail_exit,
        check_updates: config.check_updates,
        proxies: config
            .proxies
            .iter()
            .map(|p| FrpProxyView {
                name: p.name.clone(),
                kind: p.kind.clone(),
                local_ip: p.local_ip.clone(),
                local_port: p.local_port,
                remote_port: p.remote_port,
                custom_domains: p.custom_domains.clone(),
                subdomain: p.subdomain.clone(),
                enabled: p.enabled,
                online: p.enabled && online.contains(&p.name),
            })
            .collect(),
        updated_at: config.updated_at,
    }
}

async fn unit_active() -> bool {
    run_timeout("systemctl", &["is-active", UNIT_NAME], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false)
}

async fn unit_enabled() -> bool {
    run_timeout("systemctl", &["is-enabled", UNIT_NAME], 10)
        .await
        .map(|(_, out, _)| matches!(out.trim(), "enabled" | "enabled-runtime"))
        .unwrap_or(false)
}

async fn current_version() -> String {
    if !bin_path().exists() {
        return String::new();
    }
    let path = bin_path().to_string_lossy().into_owned();
    let Ok((code, out, err)) = run_timeout(&path, &["--version"], 10).await else {
        return String::new();
    };
    if code != 0 {
        let _ = err;
        return String::new();
    }
    out.lines().next().unwrap_or("").trim().trim_start_matches('v').to_string()
}

async fn fetch_running_proxy_names() -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    let url = format!("http://127.0.0.1:{ADMIN_PORT}/api/status");
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_millis(1500))
        .build()
    else {
        return names;
    };
    let Ok(resp) = client.get(url).send().await else {
        return names;
    };
    if !resp.status().is_success() {
        return names;
    }
    let Ok(text) = resp.text().await else {
        return names;
    };
    let Ok(body) = serde_json::from_str::<serde_json::Value>(&text) else {
        return names;
    };
    let Some(groups) = body.as_object() else {
        return names;
    };
    for group in groups.values() {
        let Some(items) = group.as_array() else {
            continue;
        };
        for item in items {
            let name = item.get("name").and_then(|v| v.as_str());
            let status = item.get("status").and_then(|v| v.as_str());
            if let (Some(name), Some(status)) = (name, status)
                && status == "running"
            {
                names.insert(name.to_string());
            }
        }
    }
    names
}

async fn status_snapshot() -> FrpStatus {
    let config = read_config();
    let installed = bin_path().exists();
    let running = installed && unit_active().await;
    let online =
        if running { fetch_running_proxy_names().await } else { std::collections::HashSet::new() };
    let enabled = installed && unit_enabled().await;
    let current_version = if installed { current_version().await } else { String::new() };
    FrpStatus {
        supported: cfg!(target_os = "linux"),
        installed,
        running,
        enabled,
        current_version,
        binary_path: bin_path().to_string_lossy().into_owned(),
        config_path: toml_path().to_string_lossy().into_owned(),
        unit: UNIT_NAME.to_string(),
        config: view_config(&config, &online),
        last_error: String::new(),
    }
}

fn normalize_version(raw: &str) -> Result<String, String> {
    let value = raw.trim().trim_start_matches('v');
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() != 3
        || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return Err("frp 版本必须形如 0.72.1".into());
    }
    Ok(value.to_string())
}

fn version_key(version: &str) -> Vec<u64> {
    version.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect()
}

async fn github_releases() -> Result<Vec<String>, String> {
    let url = format!("https://api.github.com/repos/{FRP_REPO}/releases?per_page=30");
    let (code, out, err) = run_timeout(
        "curl",
        &[
            "-fsSL",
            "-m",
            "30",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: ostium-frp",
            &url,
        ],
        40,
    )
    .await
    .map_err(|e| format!("请求 GitHub Releases 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("请求 GitHub Releases 失败：{detail}"));
    }
    let releases: Vec<serde_json::Value> =
        serde_json::from_str(&out).map_err(|e| format!("解析 GitHub Releases 失败：{e}"))?;
    let mut versions = Vec::new();
    for release in releases {
        if release.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(tag) = release.get("tag_name").and_then(|v| v.as_str()) else {
            continue;
        };
        if let Ok(version) = normalize_version(tag) {
            versions.push(version);
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
    versions.dedup();
    if versions.is_empty() {
        return Err("GitHub 没有返回可用的 frp 版本".into());
    }
    Ok(versions)
}

async fn arch_name() -> Result<&'static str, String> {
    let (_, out, _) =
        run_timeout("uname", &["-m"], 5).await.map_err(|e| format!("读取 CPU 架构失败：{e}"))?;
    Ok(match out.trim() {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        "armv7l" | "armv7" => "arm",
        other => return Err(format!("当前 CPU 架构 {other} 没有官方 frp 二进制")),
    })
}

async fn download_frpc(version: &str) -> Result<(), String> {
    let arch = arch_name().await?;
    let asset = format!("frp_{version}_linux_{arch}.tar.gz");
    let dir = frp_dir().join("download").join(format!("v{version}-{}", now_secs()));
    fs::create_dir_all(&dir).map_err(|e| format!("创建下载目录失败：{e}"))?;
    let tar_path = dir.join(&asset);
    let base = format!("https://github.com/{FRP_REPO}/releases/download/v{version}");
    let url = format!("{base}/{asset}");

    let (code, out, err) = run_timeout(
        "curl",
        &[
            "-fL",
            "--retry",
            "3",
            "--connect-timeout",
            "15",
            "-m",
            "180",
            "-o",
            &tar_path.to_string_lossy(),
            &url,
        ],
        200,
    )
    .await
    .map_err(|e| format!("下载 frpc 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("下载 {asset} 失败：{detail}"));
    }

    let checksum_url = format!("{base}/frp_sha256_checksums.txt");
    let (code, checksums, err) = run_timeout("curl", &["-fsSL", "-m", "30", &checksum_url], 40)
        .await
        .map_err(|e| format!("下载 SHA256 清单失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { checksums.trim() } else { err.trim() };
        return Err(format!("下载 SHA256 清单失败：{detail}"));
    }
    let expected = checksums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let sha = parts.next()?;
            let name = parts.next()?;
            (name == asset && sha.len() == 64).then(|| sha.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("SHA256 清单里没有 {asset}"))?;

    let (code, actual, err) = run_timeout("sha256sum", &[&tar_path.to_string_lossy()], 30)
        .await
        .map_err(|e| format!("计算 SHA256 失败：{e}"))?;
    if code != 0 {
        return Err(format!("计算 SHA256 失败：{}", err.trim()));
    }
    let actual = actual.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if actual != expected {
        return Err(format!("SHA256 不匹配：期望 {expected}，实际 {actual}"));
    }

    let (code, out, err) = run_timeout(
        "tar",
        &["-xzf", &tar_path.to_string_lossy(), "-C", &dir.to_string_lossy()],
        120,
    )
    .await
    .map_err(|e| format!("解压 frpc 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("解压 {asset} 失败：{detail}"));
    }
    let extracted = dir.join(format!("frp_{version}_linux_{arch}")).join("frpc");
    if !extracted.exists() {
        return Err("解压后没有找到 frpc".into());
    }
    let target = bin_path();
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建 bin 目录失败：{e}"))?;
    }
    fs::copy(&extracted, &target).map_err(|e| format!("安装 frpc 失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("设置 frpc 可执行权限失败：{e}"))?;
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

fn unit_body() -> String {
    let bin = bin_path().to_string_lossy().into_owned();
    let conf = toml_path().to_string_lossy().into_owned();
    format!(
        "[Unit]\nDescription=Ostium frp client\nAfter=network-online.target\nWants=network-online.target\n\n[Service]\nType=simple\nExecStart={bin} -c {conf}\nRestart=always\nRestartSec=5\nLimitNOFILE=1048576\n\n[Install]\nWantedBy=multi-user.target\n"
    )
}

async fn write_unit() -> Result<(), String> {
    write_secret(Path::new(UNIT_PATH), &unit_body())?;
    let (code, out, err) = run_timeout("systemctl", &["daemon-reload"], 30)
        .await
        .map_err(|e| format!("systemctl daemon-reload 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("systemctl daemon-reload 失败：{detail}"));
    }
    Ok(())
}

async fn restart_unit() -> Result<(), String> {
    let (code, out, err) = run_timeout("systemctl", &["restart", UNIT_NAME], 60)
        .await
        .map_err(|e| format!("重启 {UNIT_NAME} 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("重启 {UNIT_NAME} 失败：{detail}"));
    }
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    if !unit_active().await {
        let (_, logs, _) = run_timeout(
            "journalctl",
            &["-u", UNIT_NAME, "-n", "20", "--no-pager", "-o", "cat"],
            20,
        )
        .await
        .unwrap_or((0, String::new(), String::new()));
        return Err(format!("{UNIT_NAME} 未进入 active。最近日志：{}", logs.trim()));
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/frp",
    tag = "System Config",
    operation_id = "get_frp",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn get_frp() -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

fn release_source() -> String {
    format!("GitHub Release（{FRP_REPO}）")
}

fn releases_payload(current: String, latest: String, versions: Vec<String>) -> FrpReleaseInfo {
    FrpReleaseInfo {
        current,
        latest,
        versions,
        source: release_source(),
    }
}

#[utoipa::path(
    get,
    path = "/frp/releases",
    tag = "System Config",
    operation_id = "frp_releases",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpReleaseInfo>)))
)]
pub async fn frp_releases() -> LandscapeApiResult<FrpReleaseInfo> {
    let versions = github_releases().await.map_err(LandscapeApiError::Frp)?;
    let latest = versions.first().cloned().unwrap_or_default();
    let current = current_version().await;
    LandscapeApiResp::success(releases_payload(current, latest, versions))
}

#[utoipa::path(
    post,
    path = "/frp/install",
    tag = "System Config",
    operation_id = "install_frp",
    request_body = FrpInstallInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn install_frp(Json(req): Json<FrpInstallInput>) -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    if !cfg!(target_os = "linux") {
        return Err(LandscapeApiError::Frp("frpc 只在 Linux 上安装".into()));
    }
    let version = if req.version.trim().is_empty() {
        github_releases()
            .await
            .map_err(LandscapeApiError::Frp)?
            .first()
            .cloned()
            .ok_or_else(|| LandscapeApiError::Frp("没有可安装的 frp 版本".into()))?
    } else {
        normalize_version(&req.version).map_err(LandscapeApiError::Frp)?
    };
    let was_running = unit_active().await;
    download_frpc(&version).await.map_err(LandscapeApiError::Frp)?;
    write_unit().await.map_err(LandscapeApiError::Frp)?;
    if was_running {
        restart_unit().await.map_err(LandscapeApiError::Frp)?;
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    put,
    path = "/frp/config",
    tag = "System Config",
    operation_id = "save_frp_config",
    request_body = FrpConfigInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn save_frp_config(Json(req): Json<FrpConfigInput>) -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    let previous = read_config();
    let mut next = previous.clone();
    next.server_addr = req.server_addr.trim().to_string();
    next.server_port = req.server_port;
    if req.clear_token {
        next.token.clear();
    } else if let Some(token) = req.token.as_deref()
        && !token.trim().is_empty()
    {
        next.token = token.trim().to_string();
    }
    next.tls_enable = req.tls_enable;
    next.transport = if req.transport.trim().is_empty() {
        "tcp".into()
    } else {
        req.transport.trim().to_string()
    };
    next.login_fail_exit = req.login_fail_exit;
    next.check_updates = req.check_updates;
    next.proxies = req.proxies;
    next.updated_at = now_secs();
    validate_config(&next).map_err(LandscapeApiError::Frp)?;

    let was_running = unit_active().await;
    if was_running && next.server_addr.is_empty() {
        return Err(LandscapeApiError::Frp("运行中的 frpc 不能清空 frps 地址".into()));
    }
    let previous_toml = fs::read_to_string(toml_path()).ok();
    write_toml(&next).map_err(LandscapeApiError::Frp)?;
    if was_running && let Err(err) = restart_unit().await {
        if let Some(old) = previous_toml {
            let _ = write_secret(&toml_path(), &old);
            let _ = restart_unit().await;
        } else {
            let _ = fs::remove_file(toml_path());
        }
        return Err(LandscapeApiError::Frp(err));
    }
    write_json(&next).map_err(LandscapeApiError::Frp)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/frp/start",
    tag = "System Config",
    operation_id = "start_frp",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn start_frp() -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    if !bin_path().exists() {
        return Err(LandscapeApiError::Frp("frpc 尚未安装".into()));
    }
    let config = read_config();
    validate_config(&config).map_err(LandscapeApiError::Frp)?;
    if config.server_addr.trim().is_empty() {
        return Err(LandscapeApiError::Frp("请先填写 frps 地址再启动".into()));
    }
    write_toml(&config).map_err(LandscapeApiError::Frp)?;
    let (code, out, err) = run_timeout("systemctl", &["enable", "--now", UNIT_NAME], 60)
        .await
        .map_err(|e| LandscapeApiError::Frp(format!("启动 {UNIT_NAME} 失败：{e}")))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(LandscapeApiError::Frp(format!("启动 {UNIT_NAME} 失败：{detail}")));
    }
    tk_sleep().await;
    if !unit_active().await {
        let (_, logs, _) = run_timeout(
            "journalctl",
            &["-u", UNIT_NAME, "-n", "20", "--no-pager", "-o", "cat"],
            20,
        )
        .await
        .unwrap_or((0, String::new(), String::new()));
        return Err(LandscapeApiError::Frp(format!(
            "{UNIT_NAME} 未进入 active。最近日志：{}",
            logs.trim()
        )));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

async fn tk_sleep() {
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
}

#[utoipa::path(
    post,
    path = "/frp/stop",
    tag = "System Config",
    operation_id = "stop_frp",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn stop_frp() -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    let (code, out, err) = run_timeout("systemctl", &["stop", UNIT_NAME], 30)
        .await
        .map_err(|e| LandscapeApiError::Frp(format!("停止 {UNIT_NAME} 失败：{e}")))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(LandscapeApiError::Frp(format!("停止 {UNIT_NAME} 失败：{detail}")));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/frp/logs",
    tag = "System Config",
    operation_id = "frp_logs",
    params(("tail" = Option<u32>, Query)),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
pub async fn frp_logs(ApiQuery(q): ApiQuery<FrpLogQuery>) -> LandscapeApiResult<serde_json::Value> {
    let tail = q.tail.unwrap_or(120).clamp(1, 500).to_string();
    let (_, out, err) =
        run_timeout("journalctl", &["-u", UNIT_NAME, "-n", &tail, "--no-pager", "-o", "cat"], 30)
            .await
            .map_err(|e| LandscapeApiError::Frp(format!("读取 frpc 日志失败：{e}")))?;
    LandscapeApiResp::success(serde_json::json!({
        "unit": UNIT_NAME,
        "tail": tail,
        "lines": out,
        "error": err,
    }))
}

/// 面板端口提示：只有用户把 6443 放进代理表时才提醒，不替用户开公网。
#[utoipa::path(
    get,
    path = "/frp/panel-hint",
    tag = "System Config",
    operation_id = "frp_panel_hint",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
pub async fn frp_panel_hint() -> LandscapeApiResult<serde_json::Value> {
    let config = read_config();
    let exposed =
        config.proxies.iter().any(|p| p.local_port == PANEL_PORT || p.name.contains("ostium"));
    LandscapeApiResp::success(serde_json::json!({
        "panel_port": PANEL_PORT,
        "exposed": exposed,
        "hint": format!("面板 {PANEL_PORT} 经 frp 暴露时，只在 frps 的对应 remotePort 放行；必须启用 token 与 TLS，并建议在公网侧加登录失败限流。"),
    }))
}

#[utoipa::path(
    get,
    path = "/frp/config/export",
    tag = "System Config",
    operation_id = "export_frp_config",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
pub async fn export_frp_config() -> LandscapeApiResult<serde_json::Value> {
    let _guard = LOCK.lock().await;
    let config = read_config();
    LandscapeApiResp::success(serde_json::json!({
        "filename": "frpc.toml",
        "content": render_conf(&config),
    }))
}

#[utoipa::path(
    post,
    path = "/frp/reconnect",
    tag = "System Config",
    operation_id = "reconnect_frp",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<FrpStatus>)))
)]
pub async fn reconnect_frp() -> LandscapeApiResult<FrpStatus> {
    let _guard = LOCK.lock().await;
    if !bin_path().exists() {
        return Err(LandscapeApiError::Frp("frpc 尚未安装".into()));
    }
    let config = read_config();
    validate_config(&config).map_err(LandscapeApiError::Frp)?;
    if config.server_addr.trim().is_empty() {
        return Err(LandscapeApiError::Frp("请先填写 frps 地址再重连".into()));
    }
    write_toml(&config).map_err(LandscapeApiError::Frp)?;
    if unit_active().await {
        restart_unit().await.map_err(LandscapeApiError::Frp)?;
    } else {
        let (code, out, err) = run_timeout("systemctl", &["enable", "--now", UNIT_NAME], 60)
            .await
            .map_err(|e| LandscapeApiError::Frp(format!("启动 {UNIT_NAME} 失败：{e}")))?;
        if code != 0 {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            return Err(LandscapeApiError::Frp(format!("启动 {UNIT_NAME} 失败：{detail}")));
        }
        tk_sleep().await;
        if !unit_active().await {
            let (_, logs, _) = run_timeout(
                "journalctl",
                &["-u", UNIT_NAME, "-n", "20", "--no-pager", "-o", "cat"],
                20,
            )
            .await
            .unwrap_or((0, String::new(), String::new()));
            return Err(LandscapeApiError::Frp(format!(
                "{UNIT_NAME} 未进入 active。最近日志：{}",
                logs.trim()
            )));
        }
    }
    LandscapeApiResp::success(status_snapshot().await)
}

pub fn get_frp_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_frp))
        .routes(routes!(frp_releases))
        .routes(routes!(install_frp))
        .routes(routes!(save_frp_config))
        .routes(routes!(start_frp))
        .routes(routes!(stop_frp))
        .routes(routes!(export_frp_config))
        .routes(routes!(reconnect_frp))
        .routes(routes!(frp_logs))
        .routes(routes!(frp_panel_hint))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy(name: &str, kind: &str, remote_port: Option<u16>) -> FrpProxy {
        FrpProxy {
            name: name.into(),
            kind: kind.into(),
            local_ip: "127.0.0.1".into(),
            local_port: 8080,
            remote_port,
            custom_domains: String::new(),
            subdomain: String::new(),
            enabled: true,
        }
    }

    #[test]
    fn validates_proxy_rules() {
        let mut config = FrpConfig {
            server_addr: "frps.example.com".into(),
            server_port: 7000,
            ..Default::default()
        };
        config.proxies = vec![proxy("ssh", "tcp", Some(6000)), proxy("web", "http", None)];
        assert!(validate_config(&config).is_err(), "http 缺域名应该报错");
        config.proxies[1].custom_domains = "a.example.com, b.example.com".into();
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn rejects_duplicate_proxy_names_and_remote_ports() {
        let mut config = FrpConfig {
            proxies: vec![proxy("same", "tcp", Some(6000)), proxy("same", "tcp", Some(6001))],
            ..Default::default()
        };
        assert!(validate_config(&config).is_err());
        config.proxies[1].name = "other".into();
        config.proxies[1].remote_port = Some(6000);
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn renders_tcp_and_http_blocks() {
        let config = FrpConfig {
            server_addr: "frps.example.com".into(),
            server_port: 7000,
            token: "secret".into(),
            tls_enable: true,
            transport: "tcp".into(),
            proxies: vec![
                FrpProxy {
                    name: "ssh".into(),
                    kind: "tcp".into(),
                    local_ip: "127.0.0.1".into(),
                    local_port: 22,
                    remote_port: Some(6000),
                    custom_domains: String::new(),
                    subdomain: String::new(),
                    enabled: true,
                },
                FrpProxy {
                    name: "web".into(),
                    kind: "http".into(),
                    local_ip: "127.0.0.1".into(),
                    local_port: 8080,
                    remote_port: None,
                    custom_domains: "a.example.com,b.example.com".into(),
                    subdomain: String::new(),
                    enabled: true,
                },
            ],
            ..Default::default()
        };
        let text = render_conf(&config);
        assert!(text.contains("serverAddr = \"frps.example.com\""));
        assert!(text.contains("auth.token = \"secret\""));
        assert!(text.contains("transport.tls.enable = true"));
        assert!(text.contains("remotePort = 6000"));
        assert!(text.contains("customDomains = [\"a.example.com\", \"b.example.com\"]"));
    }

    #[test]
    fn skips_disabled_proxies_in_rendered_toml() {
        let mut disabled = proxy("old-rdp", "tcp", Some(23389));
        disabled.enabled = false;
        let config = FrpConfig {
            server_addr: "frps.example.com".into(),
            proxies: vec![proxy("nas-ssh", "tcp", Some(22001)), disabled],
            ..Default::default()
        };
        let text = render_conf(&config);
        assert!(text.contains("name = \"nas-ssh\""));
        assert!(!text.contains("name = \"old-rdp\""));
        assert!(text.contains("webServer.addr = \"127.0.0.1\""));
        assert!(text.contains("webServer.port = 7400"));
    }

    #[test]
    fn normalizes_and_sorts_versions() {
        assert_eq!(normalize_version("v0.72.1").unwrap(), "0.72.1");
        assert!(normalize_version("0.72").is_err());
        assert!(version_key("0.72.1") > version_key("0.61.0"));
    }

    #[test]
    fn frp_releases_expose_github_source() {
        let r = releases_payload("0.61.0".into(), "0.72.1".into(), vec!["0.72.1".into()]);
        assert_eq!(r.current, "0.61.0");
        assert_eq!(r.latest, "0.72.1");
        assert!(r.source.contains("fatedier/frp"));
        assert!(r.source.contains("GitHub Release"));
    }
}
