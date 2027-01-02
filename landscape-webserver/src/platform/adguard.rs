//! AdGuard Home：官方 Release 安装、指定版本更新/降级、回滚与启停。
//!
//! 硬约束（AGENTS §11）：只监听 `127.0.0.1:5353`（DNS）与 `127.0.0.1:3000`
//! （Web），不碰 53；只认官方 `checksums.txt`；数据目录保留在卸载之后。

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::Json;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const REPO: &str = "AdguardTeam/AdGuardHome";
const UNIT_NAME: &str = "adguardhome.service";
const UNIT_PATH: &str = "/etc/systemd/system/adguardhome.service";
const BIN_DIR: &str = "/opt/AdGuardHome";
const DATA_DIR: &str = "/var/lib/adguardhome";
const DNS_PORT: u16 = 5353;
const WEB_PORT: u16 = 3000;
const DEFAULT_UPSTREAM: &str = "223.5.5.5";
static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn bin_path() -> PathBuf {
    Path::new(BIN_DIR).join("AdGuardHome")
}
fn config_path() -> PathBuf {
    Path::new(DATA_DIR).join("AdGuardHome.yaml")
}
fn manifest_path() -> PathBuf {
    Path::new(DATA_DIR).join("ostium-manifest.json")
}
fn next_bin() -> PathBuf {
    Path::new(BIN_DIR).join(".AdGuardHome.next")
}
fn backup_bin() -> PathBuf {
    Path::new(BIN_DIR).join(".AdGuardHome.prev")
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Manifest {
    version: String,
    tag: String,
    sha256: String,
    source: String,
    upstream: String,
    installed_at: u64,
    /// 首次安装时生成的管理员明文密码，只落在 `ostium-manifest.json`（root 可读），
    /// 不外露到任何 API。读拦截率要拿它做 Basic Auth：没有别的通道能把密码再取回。
    #[serde(default)]
    admin_password: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardStatus {
    pub supported: bool,
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub current_version: String,
    pub binary_path: String,
    pub config_path: String,
    pub unit: String,
    pub dns_port: u16,
    pub web_port: u16,
    pub upstream: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardReleases {
    pub current: String,
    pub latest: String,
    pub versions: Vec<String>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardInstallResult {
    #[serde(flatten)]
    pub status: AdguardStatus,
    pub version: String,
    pub admin_password: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct AdguardInstallInput {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub upstream: String,
}

fn valid_upstream(raw: &str) -> bool {
    let value = raw.trim();
    !value.is_empty()
        && value.len() <= 255
        && !value.contains("127.0.0.1")
        && !value.contains("localhost")
        && !value.ends_with(":53")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '/' | '-' | '_'))
}

fn normalize_version(raw: &str) -> Result<String, String> {
    let value = raw.trim().trim_start_matches('v');
    if value.is_empty()
        || !value.starts_with(|c: char| c.is_ascii_digit())
        || !value.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'b'))
    {
        return Err("AdGuard Home 版本必须形如 0.107.71".into());
    }
    Ok(value.to_string())
}

async fn unit_state() -> (bool, bool) {
    let running = run_timeout("systemctl", &["is-active", UNIT_NAME], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false);
    let enabled = run_timeout("systemctl", &["is-enabled", UNIT_NAME], 10)
        .await
        .map(|(_, out, _)| matches!(out.trim(), "enabled" | "enabled-runtime"))
        .unwrap_or(false);
    (running, enabled)
}

async fn current_version() -> String {
    if !bin_path().is_file() {
        return String::new();
    }
    let path = bin_path().to_string_lossy().into_owned();
    let Ok((code, out, _)) = run_timeout(&path, &["--version"], 10).await else {
        return String::new();
    };
    if code != 0 {
        return String::new();
    }
    extract_version(&out).unwrap_or_default()
}

fn verify_version_label(expected: &str, actual: &str) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("期望 {expected}，实际 {}", if actual.is_empty() { "未知" } else { actual }))
    }
}

fn ensure_installed_version(expected: &str, actual: &str) -> Result<(), String> {
    verify_version_label(expected, actual)
        .map_err(|detail| format!("AdGuard Home 重启后 --version 校验失败：{detail}"))
}

fn format_install_failure(error: &str, rollback: Result<(), String>) -> String {
    match rollback {
        Ok(()) => format!("{error}（已回滚）"),
        Err(detail) => format!("{error}（回滚失败：{detail}）"),
    }
}

fn extract_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-'))
        .map(|t| t.trim_start_matches('v'))
        .find(|t| {
            t.starts_with(|c: char| c.is_ascii_digit())
                && t.contains('.')
                && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'b'))
        })
        .map(str::to_string)
}

async fn port_open(port: u16) -> bool {
    tokio::time::timeout(
        std::time::Duration::from_millis(700),
        tokio::net::TcpStream::connect(("127.0.0.1", port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

fn read_manifest() -> Manifest {
    fs::read_to_string(manifest_path())
        .ok()
        .and_then(|body| serde_json::from_str(&body).ok())
        .unwrap_or_default()
}

fn write_manifest(m: &Manifest) -> Result<(), String> {
    let body = serde_json::to_string_pretty(m).map_err(|e| format!("序列化清单失败：{e}"))?;
    fs::write(manifest_path(), body).map_err(|e| format!("写入清单失败：{e}"))
}

pub(crate) async fn status_snapshot() -> AdguardStatus {
    let installed = bin_path().is_file();
    let (running, enabled) = if installed { unit_state().await } else { (false, false) };
    let version = if installed { current_version().await } else { String::new() };
    let manifest = read_manifest();
    let upstream =
        if manifest.upstream.is_empty() { DEFAULT_UPSTREAM.to_string() } else { manifest.upstream };
    AdguardStatus {
        supported: cfg!(target_os = "linux"),
        installed,
        running,
        enabled,
        current_version: version,
        binary_path: bin_path().to_string_lossy().into_owned(),
        config_path: config_path().to_string_lossy().into_owned(),
        unit: UNIT_NAME.to_string(),
        dns_port: DNS_PORT,
        web_port: WEB_PORT,
        upstream,
    }
}

async fn github_releases() -> Result<Vec<String>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=40");
    let (code, out, err) = run_timeout(
        "curl",
        &[
            "-fsSL",
            "-m",
            "30",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: ostium-adguard",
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
    let releases: Vec<Value> =
        serde_json::from_str(&out).map_err(|e| format!("解析 GitHub Releases 失败：{e}"))?;
    let mut versions: Vec<String> = Vec::new();
    for release in releases {
        if release.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag) = release.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        if let Ok(v) = normalize_version(tag)
            && !versions.contains(&v)
        {
            versions.push(v);
        }
    }
    if versions.is_empty() {
        return Err("GitHub 没有返回可用的 AdGuard Home 版本".into());
    }
    Ok(versions)
}

async fn arch_name() -> Result<&'static str, String> {
    let (_, out, _) =
        run_timeout("uname", &["-m"], 5).await.map_err(|e| format!("读取 CPU 架构失败：{e}"))?;
    Ok(match out.trim() {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        "armv7l" | "armv7" => "armv7",
        "armv6l" | "armv6" => "armv6",
        "i386" | "i686" | "x86" => "386",
        other => return Err(format!("当前 CPU 架构 {other} 没有官方 AdGuard Home 包")),
    })
}

fn url_candidates(url: &str) -> Vec<String> {
    vec![
        format!("https://gh-proxy.com/{url}"),
        format!("https://ghfast.top/{url}"),
        url.to_string(),
    ]
}

async fn fetch_text(url: &str, limit_secs: u64) -> Result<String, String> {
    let mut last = String::from("没有可用下载通道");
    for candidate in url_candidates(url) {
        let (code, out, err) = run_timeout(
            "curl",
            &["-fsSL", "-m", &limit_secs.to_string(), &candidate],
            limit_secs + 10,
        )
        .await
        .map_err(|e| format!("请求 {candidate} 失败：{e}"))?;
        if code == 0 && !out.trim().is_empty() {
            return Ok(out);
        }
        let detail =
            if err.trim().is_empty() { out.trim().to_string() } else { err.trim().to_string() };
        last = format!("{candidate}：{detail}");
    }
    Err(last)
}

async fn download_to(url: &str, dest: &Path) -> Result<(), String> {
    let mut last = String::from("没有可用下载通道");
    for candidate in url_candidates(url) {
        let (code, out, err) = run_timeout(
            "curl",
            &[
                "-fsSL",
                "--retry",
                "2",
                "--connect-timeout",
                "10",
                "-m",
                "280",
                "-o",
                &dest.to_string_lossy(),
                &candidate,
            ],
            300,
        )
        .await
        .map_err(|e| format!("下载 {candidate} 失败：{e}"))?;
        if code == 0 && dest.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(());
        }
        let detail =
            if err.trim().is_empty() { out.trim().to_string() } else { err.trim().to_string() };
        last = format!("{candidate}：{detail}");
    }
    Err(last)
}

fn checksum_for(list: &str, asset: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let sha = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        let name = name.trim_start_matches("./");
        (name == asset && sha.len() == 64).then(|| sha.to_ascii_lowercase())
    })
}

async fn download_release(version: &str) -> Result<(String, String), String> {
    let arch = arch_name().await?;
    let asset = format!("AdGuardHome_linux_{arch}.tar.gz");
    let dir = Path::new(DATA_DIR).join("download").join(format!("v{version}-{}", now_secs()));
    fs::create_dir_all(&dir).map_err(|e| format!("创建下载目录失败：{e}"))?;
    let tar_path = dir.join(&asset);
    let base = format!("https://github.com/{REPO}/releases/download/v{version}");
    let url = format!("{base}/{asset}");
    download_to(&url, &tar_path).await.map_err(|e| format!("下载 {asset} 失败：{e}"))?;

    let checksum_url = format!("{base}/checksums.txt");
    let checksums =
        fetch_text(&checksum_url, 30).await.map_err(|e| format!("下载 checksums.txt 失败：{e}"))?;
    let expected =
        checksum_for(&checksums, &asset).ok_or_else(|| format!("checksums.txt 里没有 {asset}"))?;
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
    .map_err(|e| format!("解压 {asset} 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("解压 {asset} 失败：{detail}"));
    }
    let extracted = dir.join("AdGuardHome").join("AdGuardHome");
    if !extracted.is_file() {
        return Err("解压后没有找到 AdGuardHome 可执行文件".into());
    }
    fs::create_dir_all(BIN_DIR).map_err(|e| format!("创建 {BIN_DIR} 失败：{e}"))?;
    fs::copy(&extracted, next_bin()).map_err(|e| format!("安装二进制失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(next_bin(), fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("设置可执行权限失败：{e}"))?;
    }
    let verify = next_bin().to_string_lossy().into_owned();
    let (code, out, err) = run_timeout(&verify, &["--version"], 15)
        .await
        .map_err(|e| format!("校验新二进制失败：{e}"))?;
    if code != 0 || extract_version(&out).is_none() {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("新二进制无法运行：{detail}"));
    }
    let downloaded_version = extract_version(&out).unwrap_or_default();
    verify_version_label(version, &downloaded_version)
        .map_err(|detail| format!("新二进制版本不符：{detail}"))?;
    let _ = fs::remove_dir_all(&dir);
    Ok((actual, format!("github/{asset}")))
}

fn write_secret(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    fs::write(path, body).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn initial_config(password_hash: &str, upstream: &str) -> String {
    format!(
        "http:\n  address: 127.0.0.1:{WEB_PORT}\nusers:\n  - name: admin\n    password: \"{password_hash}\"\ndns:\n  bind_hosts:\n    - 127.0.0.1\n  port: {DNS_PORT}\n  upstream_dns:\n    - \"{upstream}\"\n  cache_size: 0\nfiltering:\n  protection_enabled: true\n  filtering_enabled: true\nschema_version: 27\n"
    )
}

fn unit_body() -> String {
    format!(
        "[Unit]\nDescription=AdGuard Home\nAfter=network-online.target\nWants=network-online.target\n\n[Service]\nType=simple\nExecStart={BIN_DIR}/AdGuardHome --no-check-update -c {}\nWorkingDirectory={DATA_DIR}\nRestart=always\nRestartSec=5\nLimitNOFILE=1048576\n\n[Install]\nWantedBy=multi-user.target\n",
        config_path().display()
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

async fn logs_tail(lines: &str) -> String {
    run_timeout("journalctl", &["-u", UNIT_NAME, "-n", lines, "--no-pager", "-o", "cat"], 20)
        .await
        .map(|(_, out, _)| out.trim().to_string())
        .unwrap_or_default()
}

async fn verify_service_running() -> Result<(), String> {
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    if !unit_state().await.0 {
        return Err(format!("{UNIT_NAME} 未进入 active。最近日志：{}", logs_tail("20").await));
    }
    let mut ready = false;
    for _ in 0..20 {
        if port_open(WEB_PORT).await && port_open(DNS_PORT).await {
            ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    if !ready {
        return Err(format!(
            "AdGuard Home 没有同时监听 {WEB_PORT}/{DNS_PORT}。最近日志：{}",
            logs_tail("20").await
        ));
    }
    Ok(())
}

async fn verify_running(expected_version: &str) -> Result<(), String> {
    verify_service_running().await?;
    let actual = current_version().await;
    ensure_installed_version(expected_version, &actual)
}

async fn rollback_failed_install(had_old: bool) -> Result<(), String> {
    let (code, out, err) = run_timeout("systemctl", &["stop", UNIT_NAME], 30)
        .await
        .map_err(|e| format!("回滚时停止 {UNIT_NAME} 失败：{e}"))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(format!("回滚时停止 {UNIT_NAME} 失败：{detail}"));
    }
    if had_old {
        fs::copy(backup_bin(), bin_path()).map_err(|e| format!("恢复旧二进制失败：{e}"))?;
        let (code, out, err) = run_timeout("systemctl", &["start", UNIT_NAME], 60)
            .await
            .map_err(|e| format!("回滚后启动 {UNIT_NAME} 失败：{e}"))?;
        if code != 0 {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            return Err(format!("回滚后启动 {UNIT_NAME} 失败：{detail}"));
        }
        verify_service_running().await.map_err(|e| format!("回滚后探活失败：{e}"))?;
    } else {
        fs::remove_file(bin_path()).map_err(|e| format!("删除新安装二进制失败：{e}"))?;
    }
    Ok(())
}

fn random_password() -> String {
    use rand::RngExt as _;
    rand::rng().sample_iter(rand::distr::Alphanumeric).take(16).map(char::from).collect()
}

async fn apply_version(version: &str, upstream: &str) -> Result<AdguardInstallResult, String> {
    let first_install = !bin_path().is_file();
    if first_install && (port_open(WEB_PORT).await || port_open(DNS_PORT).await) {
        return Err(format!("端口 {WEB_PORT}/{DNS_PORT} 已被占用，不能安装 AdGuard Home"));
    }

    let (sha256, source) = download_release(version).await?;

    let mut password = None;
    if first_install || !config_path().is_file() {
        if !valid_upstream(upstream) {
            let _ = fs::remove_file(next_bin());
            return Err(format!("无效的 AdGuard 上游 DNS：{upstream}"));
        }
        let plain = random_password();
        let hash = bcrypt::hash(&plain, 10).map_err(|e| format!("生成管理员密码失败：{e}"))?;
        write_secret(&config_path(), &initial_config(&hash, upstream.trim()))?;
        password = Some(plain);
    }

    if first_install {
        write_unit().await?;
    }

    let was_running = unit_state().await.0;
    if was_running {
        let (code, out, err) = run_timeout("systemctl", &["stop", UNIT_NAME], 60)
            .await
            .map_err(|e| format!("停止 {UNIT_NAME} 失败：{e}"))?;
        if code != 0 {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            return Err(format!("停止 {UNIT_NAME} 失败：{detail}"));
        }
    }

    let had_old = bin_path().is_file();
    if had_old {
        fs::copy(bin_path(), backup_bin()).map_err(|e| format!("备份旧二进制失败：{e}"))?;
    }
    if let Err(e) = fs::rename(next_bin(), bin_path()) {
        let _ = fs::remove_file(next_bin());
        return Err(format!("替换 AdGuard 二进制失败：{e}"));
    }

    let start_result = async {
        let args = if first_install {
            vec!["enable", "--now", UNIT_NAME]
        } else {
            vec!["start", UNIT_NAME]
        };
        let (code, out, err) = run_timeout("systemctl", &args, 60)
            .await
            .map_err(|e| format!("启动 {UNIT_NAME} 失败：{e}"))?;
        if code != 0 {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            return Err(format!("启动 {UNIT_NAME} 失败：{detail}"));
        }
        verify_running(version).await
    }
    .await;

    if let Err(error) = start_result {
        let rollback = rollback_failed_install(had_old).await;
        return Err(format_install_failure(&error, rollback));
    }
    let _ = fs::remove_file(backup_bin());
    // 升级 / 降级不重新生成密码，但清单里那一份必须留着：统计接口的 Basic Auth
    // 全靠它，写没了就再也读不到拦截率，只能重装一次才恢复。
    let prev = read_manifest();
    write_manifest(&Manifest {
        version: version.to_string(),
        tag: format!("v{version}"),
        sha256,
        source,
        upstream: upstream.trim().to_string(),
        installed_at: now_secs(),
        admin_password: password.clone().or_else(|| prev.admin_password.clone()),
    })?;

    Ok(AdguardInstallResult {
        status: status_snapshot().await,
        version: version.to_string(),
        admin_password: password,
    })
}

/// `/apps` 的一条：AdGuard Home 由 platform 域安装维护，不在 `AppId` 闭集里。
/// 帧 f-t2 的「应用」组有这一行，`/apps` 不补，左栏与 `/apps/manage` 就永远少一行，
/// 拦截率（`/platform/adguard/stats`）也没有落点。这里只给状态字段，读数仍走 stats。
pub(crate) async fn apps_entry() -> serde_json::Value {
    let st = status_snapshot().await;
    serde_json::json!({
        "kind": "adguard",
        "name": "AdGuard Home",
        "summary": "DNS 过滤上游，不接管 53 端口",
        "configured": st.installed,
        "ready": st.installed,
        "enabled": st.enabled,
        "installed": st.installed,
        "running": st.running,
        "listening": st.running,
        "version": st.current_version,
        "resource": serde_json::Value::Null,
        "minimal": false,
        "probes": Vec::<serde_json::Value>::new(),
    })
}

#[utoipa::path(
    get,
    path = "/adguard",
    tag = "Platform",
    operation_id = "get_adguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardStatus>)))
)]
pub async fn get_adguard() -> LandscapeApiResult<AdguardStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

fn release_source() -> String {
    format!("GitHub Release（{REPO}）")
}

fn releases_payload(current: String, latest: String, versions: Vec<String>) -> AdguardReleases {
    AdguardReleases {
        current,
        latest,
        versions,
        source: release_source(),
    }
}

#[utoipa::path(
    get,
    path = "/adguard/releases",
    tag = "Platform",
    operation_id = "adguard_releases",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardReleases>)))
)]
pub async fn adguard_releases() -> LandscapeApiResult<AdguardReleases> {
    let versions = github_releases().await.map_err(LandscapeApiError::Adguard)?;
    let latest =
        versions.iter().find(|v| !v.contains('-')).cloned().unwrap_or_else(|| versions[0].clone());
    LandscapeApiResp::success(releases_payload(current_version().await, latest, versions))
}

#[utoipa::path(
    post,
    path = "/adguard/install",
    tag = "Platform",
    operation_id = "install_adguard",
    request_body = AdguardInstallInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardInstallResult>)))
)]
pub async fn install_adguard(
    Json(req): Json<AdguardInstallInput>,
) -> LandscapeApiResult<AdguardInstallResult> {
    let _guard = LOCK.lock().await;
    if !cfg!(target_os = "linux") {
        return Err(LandscapeApiError::Adguard("AdGuard Home 只在 Linux 上安装".into()));
    }
    let version = if req.version.trim().is_empty() {
        let versions = github_releases().await.map_err(LandscapeApiError::Adguard)?;
        versions.iter().find(|v| !v.contains('-')).cloned().unwrap_or_else(|| versions[0].clone())
    } else {
        normalize_version(&req.version).map_err(LandscapeApiError::Adguard)?
    };
    let upstream = if req.upstream.trim().is_empty() {
        let manifest = read_manifest();
        if manifest.upstream.is_empty() { DEFAULT_UPSTREAM.to_string() } else { manifest.upstream }
    } else {
        req.upstream.trim().to_string()
    };
    if !valid_upstream(&upstream) {
        return Err(LandscapeApiError::Adguard(format!("无效的 AdGuard 上游 DNS：{upstream}")));
    }
    let result = apply_version(&version, &upstream).await.map_err(LandscapeApiError::Adguard)?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    post,
    path = "/adguard/start",
    tag = "Platform",
    operation_id = "start_adguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardStatus>)))
)]
pub async fn start_adguard() -> LandscapeApiResult<AdguardStatus> {
    let _guard = LOCK.lock().await;
    if !bin_path().is_file() {
        return Err(LandscapeApiError::Adguard("AdGuard Home 尚未安装".into()));
    }
    let (code, out, err) = run_timeout("systemctl", &["start", UNIT_NAME], 60)
        .await
        .map_err(|e| LandscapeApiError::Adguard(format!("启动 {UNIT_NAME} 失败：{e}")))?;
    if code != 0 {
        let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
        return Err(LandscapeApiError::Adguard(format!("启动 {UNIT_NAME} 失败：{detail}")));
    }
    verify_service_running().await.map_err(LandscapeApiError::Adguard)?;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/adguard/stop",
    tag = "Platform",
    operation_id = "stop_adguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardStatus>)))
)]
pub async fn stop_adguard() -> LandscapeApiResult<AdguardStatus> {
    let _guard = LOCK.lock().await;
    let (code, _, stderr) = run_timeout("systemctl", &["stop", UNIT_NAME], 60)
        .await
        .map_err(|e| LandscapeApiError::Adguard(format!("停止 {UNIT_NAME} 失败：{e}")))?;
    if code != 0 {
        return Err(LandscapeApiError::Adguard(format!(
            "停止 {UNIT_NAME} 失败：{}",
            stderr.trim()
        )));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/adguard/uninstall",
    tag = "Platform",
    operation_id = "uninstall_adguard",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardStatus>)))
)]
pub async fn uninstall_adguard() -> LandscapeApiResult<AdguardStatus> {
    let _guard = LOCK.lock().await;
    let _ = run_timeout("systemctl", &["stop", UNIT_NAME], 60).await;
    let _ = run_timeout("systemctl", &["disable", UNIT_NAME], 60).await;
    let _ = fs::remove_file(UNIT_PATH);
    let _ = fs::remove_file(bin_path());
    let _ = run_timeout("systemctl", &["daemon-reload"], 30).await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/adguard/logs",
    tag = "Platform",
    operation_id = "adguard_logs",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Value>)))
)]
pub async fn adguard_logs() -> LandscapeApiResult<Value> {
    LandscapeApiResp::success(json!({ "logs": logs_tail("120").await }))
}

/// 拦截统计：AdGuard 自己的 `/control/stats`，要 Basic Auth。
///
/// 用户名固定 `admin`（初始配置写死），密码是首次安装生成、随安装结果返回一次并落进
/// 清单的那一个。读不到一律 `available: false` + 一句原因，界面据此不出数——
/// 「0 条拦截」与「拿不到拦截」是两回事，不能糊成同一个 0。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardStats {
    pub available: bool,
    /// 累计 DNS 查询数（AdGuard 的计数器，本接口不自己算）。
    pub queries: u64,
    pub blocked: u64,
    /// 拦截率百分比（0–100，一位小数）。查询数为 0 时给 `None`：分母为 0 不是 0%。
    pub blocked_percent: Option<f64>,
    /// 今日（服务器本地时间 0 点起）的查询数，来自 `/control/stats` 的小时桶。
    pub today_queries: Option<u64>,
    /// AdGuard 进程本次已运行天数，来自 `/control/status` 的 `start_time`。
    pub uptime_days: Option<u64>,
    /// 读不到时的一句话，读到了就是空串。
    pub note: String,
}

/// 最近记录里的一行：DNS 查询日志与 journald 服务事件按时间倒序合并。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardRecentRow {
    /// 服务器本地时间 `HH:MM`。
    pub time: String,
    /// `dns` / `upstream` / `service`。
    pub kind: String,
    /// 仅 `dns` 行有意义：是否被过滤拦截。
    pub blocked: bool,
    /// 域名（DNS 行）或日志正文（服务/上游行）。
    pub text: String,
    /// 仅 DNS 查询带耗时（毫秒）。
    pub elapsed_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AdguardRecent {
    pub available: bool,
    pub rows: Vec<AdguardRecentRow>,
    pub note: String,
}

fn stats_unavailable(note: &str) -> AdguardStats {
    AdguardStats {
        available: false,
        queries: 0,
        blocked: 0,
        blocked_percent: None,
        today_queries: None,
        uptime_days: None,
        note: note.to_string(),
    }
}

async fn control_get(password: &str, path: &str) -> Result<String, String> {
    let url = format!("http://127.0.0.1:{WEB_PORT}{path}");
    let cred = format!("admin:{password}");
    match run_timeout("curl", &["-s", "-S", "-m", "5", "-u", &cred, &url], 10).await {
        Ok((0, out, _)) if !out.trim().is_empty() => Ok(out),
        Ok((code, out, err)) => {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            Err(format!("接口返回 {code}：{detail}"))
        }
        Err(e) => Err(format!("curl 无法执行：{e}")),
    }
}

fn parse_hhmm(value: &str) -> String {
    value.get(11..16).filter(|s| s.as_bytes().get(2) == Some(&b':')).unwrap_or("—").to_string()
}

fn parse_elapsed_ms(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    if let Some(ms) = value.as_u64() {
        return Some(ms);
    }
    let ms = value.as_str()?.trim().parse::<f64>().ok()?;
    if ms.is_finite() && ms >= 0.0 { Some(ms.round() as u64) } else { None }
}

/// `/control/stats` 的 `dns_queries` 是截至当前小时的 24 个小时桶；从尾部取
/// `hour + 1` 个即本地时间今天 0 点以来的查询数。时间单位不是小时时不出数。
fn today_queries_from_stats(stats: &Value, hour: u32) -> Option<u64> {
    if stats.get("time_units").and_then(Value::as_str) != Some("hours") {
        return None;
    }
    let buckets = stats.get("dns_queries")?.as_array()?;
    if buckets.is_empty() {
        return None;
    }
    let take = (hour as usize + 1).min(buckets.len());
    Some(buckets.iter().rev().take(take).filter_map(Value::as_u64).sum())
}

fn uptime_days_from_status(status: &Value, now_ms: u64) -> Option<u64> {
    let start = status.get("start_time")?.as_f64()?;
    if start <= 0.0 || start > now_ms as f64 {
        return None;
    }
    Some(((now_ms as f64 - start) / 86_400_000.0).floor() as u64)
}

fn parse_querylog_rows(body: &Value) -> Vec<(String, AdguardRecentRow)> {
    let Some(entries) = body.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let raw_time = entry.get("time").and_then(Value::as_str)?;
            let domain = entry
                .get("question")
                .and_then(|q| q.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("—")
                .to_string();
            let reason = entry.get("reason").and_then(Value::as_str).unwrap_or("");
            let blocked = reason.starts_with("Filtered");
            let row = AdguardRecentRow {
                time: parse_hhmm(raw_time),
                kind: "dns".to_string(),
                blocked,
                text: domain,
                elapsed_ms: parse_elapsed_ms(entry.get("elapsedMs")),
            };
            Some((raw_time.to_string(), row))
        })
        .collect()
}

fn parse_journal_rows(text: &str) -> Vec<(String, AdguardRecentRow)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (stamp, rest) = line.split_once(' ')?;
            if stamp.len() < 16 || stamp.as_bytes().get(10) != Some(&b'T') {
                return None;
            }
            let body = rest.split_once("]: ").map(|(_, body)| body).unwrap_or(rest);
            let body = body.trim();
            let (level, message) = match body.find('[') {
                Some(open) => match body[open..].find(']') {
                    Some(close) => (&body[open + 1..open + close], body[open + close + 1..].trim()),
                    None => ("", body),
                },
                None => ("", body),
            };
            if message.is_empty() || level.eq_ignore_ascii_case("debug") {
                return None;
            }
            let lower = message.to_ascii_lowercase();
            let kind = if lower.contains("dnsproxy")
                && (lower.contains("error")
                    || lower.contains("fail")
                    || lower.contains("timeout")
                    || lower.contains("too slow"))
            {
                "upstream"
            } else {
                "service"
            };
            let row = AdguardRecentRow {
                time: parse_hhmm(stamp),
                kind: kind.to_string(),
                blocked: false,
                text: message.to_string(),
                elapsed_ms: None,
            };
            Some((stamp.to_string(), row))
        })
        .collect()
}

fn recent_unavailable(note: &str) -> AdguardRecent {
    AdguardRecent {
        available: false,
        rows: Vec::new(),
        note: note.to_string(),
    }
}

#[utoipa::path(
    get,
    path = "/adguard/stats",
    tag = "Platform",
    operation_id = "adguard_stats",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardStats>)))
)]
pub async fn adguard_stats() -> LandscapeApiResult<AdguardStats> {
    if !bin_path().is_file() {
        return LandscapeApiResp::success(stats_unavailable("AdGuard 还没安装"));
    }
    let (running, _) = unit_state().await;
    if !running {
        return LandscapeApiResp::success(stats_unavailable("AdGuard 没在运行"));
    }
    let Some(password) = read_manifest().admin_password else {
        // 老装实例（升级前装的）清单里没有密码，只能重装一次；这里不猜、不试。
        return LandscapeApiResp::success(stats_unavailable(
            "安装时没保存管理员密码，重装一次 AdGuard 即可读到拦截率",
        ));
    };
    let body = match control_get(&password, "/control/stats").await {
        Ok(body) => body,
        Err(e) => return LandscapeApiResp::success(stats_unavailable(&format!("统计{e}"))),
    };
    let value: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return LandscapeApiResp::success(stats_unavailable(&format!("统计不是 JSON：{e}")));
        }
    };
    let queries = value.get("num_dns_queries").and_then(|x| x.as_u64()).unwrap_or(0);
    let blocked = value.get("num_blocked_filtering").and_then(|x| x.as_u64()).unwrap_or(0);
    let percent = if queries > 0 {
        Some(((blocked as f64) * 100.0 / (queries as f64) * 10.0).round() / 10.0)
    } else {
        None
    };
    let hour = chrono::Timelike::hour(&chrono::Local::now());
    let today_queries = today_queries_from_stats(&value, hour);
    let uptime_days = match control_get(&password, "/control/status").await {
        Ok(status) => serde_json::from_str::<Value>(&status)
            .ok()
            .and_then(|v| uptime_days_from_status(&v, now_secs().saturating_mul(1000))),
        Err(_) => None,
    };
    LandscapeApiResp::success(AdguardStats {
        available: true,
        queries,
        blocked,
        blocked_percent: percent,
        today_queries,
        uptime_days,
        note: String::new(),
    })
}

#[utoipa::path(
    get,
    path = "/adguard/recent",
    tag = "Platform",
    operation_id = "adguard_recent",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<AdguardRecent>)))
)]
pub async fn adguard_recent() -> LandscapeApiResult<AdguardRecent> {
    if !bin_path().is_file() {
        return LandscapeApiResp::success(recent_unavailable("AdGuard 还没安装"));
    }
    let (running, _) = unit_state().await;
    if !running {
        return LandscapeApiResp::success(recent_unavailable("AdGuard 没在运行"));
    }
    let Some(password) = read_manifest().admin_password else {
        return LandscapeApiResp::success(recent_unavailable(
            "安装时没保存管理员密码，重装一次 AdGuard 即可读到查询日志",
        ));
    };
    let body = match control_get(&password, "/control/querylog?limit=20").await {
        Ok(body) => body,
        Err(e) => return LandscapeApiResp::success(recent_unavailable(&format!("查询日志{e}"))),
    };
    let value: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return LandscapeApiResp::success(recent_unavailable(&format!(
                "查询日志不是 JSON：{e}"
            )));
        }
    };
    let mut rows = parse_querylog_rows(&value);
    if let Ok((_, logs, _)) = run_timeout(
        "journalctl",
        &["-u", UNIT_NAME, "-n", "20", "--no-pager", "-o", "short-iso"],
        20,
    )
    .await
    {
        rows.extend(parse_journal_rows(&logs));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.truncate(5);
    LandscapeApiResp::success(AdguardRecent {
        available: true,
        rows: rows.into_iter().map(|(_, row)| row).collect(),
        note: String::new(),
    })
}

/// 过滤缓存清理：`POST /control/cache/clear`（AGENTS §11 硬句 R-98432ae6）。
///
/// 生成的配置写死 `cache_size: 0`，缓存默认关闭；一旦开启，scope 切换与失效切换
/// 必须清一次，否则换出口前解析出来的地址还会被复用。清理是尽力而为：没装、
/// 没运行、清单里没有管理员密码都直接跳过；返回 `()`，失败只在本地记日志，
/// 调用方不得因此阻断切换。
pub async fn clear_cache(reason: &str) {
    if !bin_path().is_file() {
        return;
    }
    let (running, _) = unit_state().await;
    if !running {
        return;
    }
    let Some(password) = read_manifest().admin_password else {
        tracing::warn!(reason, "清单里没有 AdGuard 管理员密码，跳过过滤缓存清理");
        return;
    };
    let cred = format!("admin:{password}");
    let args = clear_cache_args(&cred);
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    match run_timeout("curl", &argv, 10).await {
        Ok((0, _, _)) => tracing::debug!(reason, "AdGuard 过滤缓存已清理"),
        Ok((code, out, err)) => {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            tracing::warn!(
                reason,
                code,
                detail,
                "清理 AdGuard 过滤缓存失败（只记日志，不阻断切换）"
            );
        }
        Err(e) => tracing::warn!(reason, %e, "curl 无法执行，跳过 AdGuard 过滤缓存清理"),
    }
}

/// `curl` 参数单独成函数：门禁与单测按它判 `POST /control/cache/clear`，不去真跑 curl。
fn clear_cache_args(cred: &str) -> Vec<String> {
    vec![
        "-s".to_string(),
        "-S".to_string(),
        "-m".to_string(),
        "5".to_string(),
        "-X".to_string(),
        "POST".to_string(),
        "-u".to_string(),
        cred.to_string(),
        format!("http://127.0.0.1:{WEB_PORT}/control/cache/clear"),
    ]
}

pub fn get_adguard_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_adguard))
        .routes(routes!(adguard_releases))
        .routes(routes!(install_adguard))
        .routes(routes!(start_adguard))
        .routes(routes!(stop_adguard))
        .routes(routes!(uninstall_adguard))
        .routes(routes!(adguard_logs))
        .routes(routes!(adguard_stats))
        .routes(routes!(adguard_recent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_versions() {
        assert_eq!(normalize_version("v0.107.71").unwrap(), "0.107.71");
        assert_eq!(normalize_version("0.108.0-b.68").unwrap(), "0.108.0-b.68");
        assert!(normalize_version("latest").is_err());
        assert!(normalize_version("0.107.71;rm").is_err());
    }

    #[test]
    fn extracts_version_from_banner() {
        assert_eq!(extract_version("AdGuard Home, version v0.107.71"), Some("0.107.71".into()));
        assert_eq!(extract_version("0.107.71"), Some("0.107.71".into()));
        assert_eq!(extract_version("no version"), None);
    }

    #[test]
    fn finds_checksum_for_asset() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let list = format!(
            "{a}  ./AdGuardHome_linux_amd64.tar.gz\n{b}  *./AdGuardHome_linux_arm64.tar.gz"
        );
        assert_eq!(
            checksum_for(&list, "AdGuardHome_linux_amd64.tar.gz").as_deref(),
            Some(a.as_str())
        );
        assert_eq!(
            checksum_for(&list, "AdGuardHome_linux_arm64.tar.gz").as_deref(),
            Some(b.as_str())
        );
        assert!(checksum_for(&list, "AdGuardHome_linux_armv6.tar.gz").is_none());
    }

    #[test]
    fn validates_upstream() {
        assert!(valid_upstream("223.5.5.5"));
        assert!(valid_upstream("https://dns.example/dns-query"));
        assert!(!valid_upstream("127.0.0.1:53"));
        assert!(!valid_upstream("bad; rm -rf"));
    }

    /// AGENTS §11 硬句 R-bcf53d81：AdGuard 固定 127.0.0.1:5353 / 127.0.0.1:3000，只听回环，
    /// 不占 53/80/443，不监听 0.0.0.0。
    #[test]
    fn initial_config_pins_loopback_5353_and_3000() {
        assert_eq!(DNS_PORT, 5353);
        assert_eq!(WEB_PORT, 3000);
        let cfg = initial_config("hash123", DEFAULT_UPSTREAM);
        assert!(cfg.contains("address: 127.0.0.1:3000\n"));
        assert!(cfg.contains("bind_hosts:\n    - 127.0.0.1\n"));
        assert!(cfg.contains("port: 5353\n"));
        assert!(cfg.contains(&format!("- \"{DEFAULT_UPSTREAM}\"\n")));
        assert!(!cfg.contains("0.0.0.0"));
        assert!(!cfg.contains("port: 53\n"));
        assert!(!cfg.contains("address: 127.0.0.1:80"));
        assert!(!cfg.contains("address: 127.0.0.1:443"));
        assert!(!cfg.contains("127.0.0.1:53\n"));
    }

    /// AGENTS §11 硬句 R-bcf53d81：「AdGuard 不替代内置 DNS。53 永远归 Ostium」——
    /// 内置 DNS 监听端口固定 53；AdGuard 过滤跳端口不得等于 53 或低于 1024（挡 53/80/443），
    /// DoH 也不得占 53；AdGuard 只作内置 DNS 的 127.0.0.1:5353 过滤跳，默认关闭，不写内置 DNS 配置。
    #[test]
    fn builtin_dns_keeps_53_and_adguard_is_only_a_filter_hop() {
        assert_eq!(landscape_common::DNS_LISTEN_PORT, 53);
        let common_lib = include_str!("../../../landscape-common/src/lib.rs");
        assert!(common_lib.contains("pub const DNS_LISTEN_PORT: u16 = 53;"));
        let common = include_str!("../../../landscape-common/src/sys_config/dns/runtime.rs");
        assert!(common.contains("if port == crate::DNS_LISTEN_PORT || port < 1024"));
        assert!(common.contains("adguard_filter: self.adguard_filter.unwrap_or(false)"));
        assert!(common.contains(
            "if port == crate::DNS_LISTEN_PORT {\n        Err(DnsServiceError::DohPortConflict { port })"
        ));
        let chain = include_str!("../../../landscape-dns/src/resolve/chain.rs");
        assert!(chain.contains("config.adguard_filter.then_some(config.adguard_port)"));
        let decision = include_str!("../../../docs/design/adguard-home-decision.md");
        assert!(decision.contains("不能替代内置 DNS"));
        assert!(decision.contains("内置 DNS 继续独占 53"));
        let production = include_str!("adguard.rs");
        let production = production.split("#[cfg(test)]").next().unwrap_or(production);
        assert!(!production.contains("listen_port"), "AdGuard 不得改内置 DNS 的监听端口");
        // 既有行为锁：只监听回环 5353/3000。
        assert_eq!(DNS_PORT, 5353);
        assert_eq!(WEB_PORT, 3000);
        let cfg = initial_config("hash123", DEFAULT_UPSTREAM);
        assert!(cfg.contains("bind_hosts:\n    - 127.0.0.1\n"));
        assert!(cfg.contains("port: 5353\n"));
        assert!(!cfg.contains("0.0.0.0"));
    }

    /// AGENTS §11 硬句 R-98432ae6：缓存默认关闭（生成的配置写 `cache_size: 0`）；
    /// 开启后清理只能走 `POST /control/cache/clear`，鉴权与统计接口同一份管理员口令。
    #[test]
    fn cache_clear_posts_control_cache_clear_and_cache_is_off_by_default() {
        let cfg = initial_config("hash123", DEFAULT_UPSTREAM);
        assert!(cfg.contains("cache_size: 0\n"), "缓存必须默认关闭");

        let args = clear_cache_args("admin:pw");
        let method = args.iter().position(|a| a == "-X").expect("缺 -X");
        assert_eq!(args[method + 1], "POST", "清理必须是 POST");
        assert_eq!(
            args.last().map(String::as_str),
            Some(format!("http://127.0.0.1:{WEB_PORT}/control/cache/clear").as_str()),
            "清理只打回环的 /control/cache/clear"
        );
        assert!(
            args.windows(2).any(|w| w[0] == "-u" && w[1] == "admin:pw"),
            "要带管理员 Basic Auth"
        );
    }

    /// 清理失败不得把切换带崩：函数签名是 `()`，错误只在内部 `tracing::warn!` 落地。
    #[test]
    fn cache_clear_swallows_failures() {
        let production = include_str!("adguard.rs");
        let body = production
            .split("pub async fn clear_cache(reason: &str) {")
            .nth(1)
            .expect("缺 clear_cache");
        let body = body.split("\n}\n").next().unwrap_or(body);
        assert!(!body.contains("-> Result"), "清理不得把错误往外抛");
        assert!(body.contains("tracing::warn!"), "失败只记日志");
        assert!(
            body.contains("/control/cache/clear") || production.contains("clear_cache_args(&cred)")
        );
    }

    /// AGENTS §11 硬句 R-3f1a70f0（后半）：AdGuard 上游禁止指向 127.0.0.1:53 或 <LAN IP>:53。
    #[test]
    fn rejects_upstream_pointing_at_builtin_dns() {
        for bad in
            ["127.0.0.1:53", "192.168.1.1:53", "10.0.0.1:53", "localhost:53", "172.16.5.1:53"]
        {
            assert!(!valid_upstream(bad), "上游 {bad} 应被拒");
        }
        assert!(valid_upstream("223.5.5.5"));
        assert!(valid_upstream("https://dns.example/dns-query"));
    }

    #[test]
    fn adguard_releases_expose_github_source() {
        let r = releases_payload("0.107.0".into(), "0.108.0".into(), vec!["0.108.0".into()]);
        assert_eq!(r.current, "0.107.0");
        assert_eq!(r.latest, "0.108.0");
        assert!(r.source.contains("AdguardTeam/AdGuardHome"));
        assert!(r.source.contains("GitHub Release"));
    }
    /// AGENTS §11 硬句 R-6ae6919a：指定版本更新/降级按 下载→官方 sha256/二进制版本校验→备份→
    /// 原子替换→重启→--version 对目标版本复验 执行，失败走真实回滚并如实报告结果。
    #[test]
    fn targeted_version_update_verifies_running_version_and_reports_real_rollback() {
        assert!(verify_version_label("0.107.71", "0.107.71").is_ok());
        assert!(verify_version_label("0.107.71", "0.107.70").unwrap_err().contains("0.107.70"));
        assert!(verify_version_label("0.107.71", "").unwrap_err().contains("未知"));
        assert!(
            ensure_installed_version("0.107.71", "0.107.70")
                .unwrap_err()
                .contains("重启后 --version 校验失败")
        );

        let failed = format_install_failure("启动失败", Err("恢复旧二进制失败：denied".into()));
        assert!(failed.contains("启动失败"));
        assert!(failed.contains("回滚失败：恢复旧二进制失败：denied"));
        assert!(!failed.contains("已回滚"));
        assert_eq!(format_install_failure("启动失败", Ok(())), "启动失败（已回滚）");

        let src = include_str!("adguard.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let download = between(production, "async fn download_release", "fn write_secret");
        assert_order(
            download,
            &[
                "download_to(&url, &tar_path)",
                "fetch_text(&checksum_url",
                "run_timeout(\"sha256sum\"",
                "actual != expected",
                "\"tar\"",
                "fs::copy(&extracted, next_bin())",
                "run_timeout(&verify, &[\"--version\"]",
                "verify_version_label(version, &downloaded_version)",
            ],
        );
        let verify =
            between(production, "async fn verify_running", "async fn rollback_failed_install");
        assert_order(
            verify,
            &[
                "verify_service_running().await?",
                "current_version().await",
                "ensure_installed_version(expected_version, &actual)",
            ],
        );
        let rollback =
            between(production, "async fn rollback_failed_install", "fn random_password");
        assert!(rollback.contains("fs::copy(backup_bin(), bin_path())"));
        assert!(rollback.contains("run_timeout(\"systemctl\", &[\"start\", UNIT_NAME], 60)"));
        assert!(rollback.contains("verify_service_running().await"));
        assert!(!rollback.contains("let _ ="));

        let apply = between(production, "async fn apply_version", "pub(crate) async fn apps_entry");
        assert_order(
            apply,
            &[
                "download_release(version)",
                "fs::copy(bin_path(), backup_bin())",
                "fs::rename(next_bin(), bin_path())",
                "run_timeout(\"systemctl\", &args, 60)",
                "verify_running(version).await",
                "if let Err(error) = start_result",
                "rollback_failed_install(had_old).await",
                "format_install_failure(&error, rollback)",
                "fs::remove_file(backup_bin())",
                "write_manifest",
            ],
        );
        assert!(!apply.contains("let _ = fs::copy(backup_bin()"));
        assert!(!apply.contains("let _ = run_timeout(\"systemctl\", &[\"start\""));
    }

    #[test]
    fn today_queries_uses_local_hour_buckets() {
        let mut buckets = vec![0u64; 24];
        buckets[22] = 10;
        buckets[23] = 7;
        let stats = json!({ "time_units": "hours", "dns_queries": buckets });
        assert_eq!(today_queries_from_stats(&stats, 23), Some(17));
        assert_eq!(today_queries_from_stats(&stats, 0), Some(7));
        assert_eq!(today_queries_from_stats(&json!({ "time_units": "days" }), 23), None);
    }

    #[test]
    fn uptime_days_reads_start_time() {
        let now = 1_000_000_000_000u64;
        let status = json!({ "start_time": (now as f64) - 2.5 * 86_400_000.0 });
        assert_eq!(uptime_days_from_status(&status, now), Some(2));
        assert_eq!(uptime_days_from_status(&json!({ "start_time": now as f64 + 1.0 }), now), None);
    }

    #[test]
    fn querylog_rows_mark_filtered_as_blocked_and_parse_elapsed() {
        let body = json!({
            "data": [
                {
                    "time": "2027-01-02T23:44:19.179614245+08:00",
                    "question": { "name": "ads.example.net" },
                    "reason": "FilteredBlackList",
                    "elapsedMs": "1.2"
                },
                {
                    "time": "2027-01-02T23:43:19+08:00",
                    "question": { "name": "github.com" },
                    "reason": "NotFilteredNotFound",
                    "elapsedMs": "18.4"
                }
            ]
        });
        let rows = parse_querylog_rows(&body);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1.time, "23:44");
        assert!(rows[0].1.blocked);
        assert_eq!(rows[0].1.elapsed_ms, Some(1));
        assert!(!rows[1].1.blocked);
        assert_eq!(rows[1].1.elapsed_ms, Some(18));
    }

    #[test]
    fn journal_rows_map_dnsproxy_failure_to_upstream_and_skip_debug() {
        let text = "\
2027-01-02T23:43:42+08:00 host AdGuardHome[1]: 2027/01/02 23:43:42.4 [info] dnsproxy: exchanging with 223.5.5.5:53 is too slow
2027-01-02T23:43:41+08:00 host AdGuardHome[1]: 2027/01/02 23:43:41.1 [debug] debug line
2027-01-02T23:43:40+08:00 host AdGuardHome[1]: 2027/01/02 23:43:40.1 [info] filtering: filter updated id=1";
        let rows = parse_journal_rows(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1.kind, "upstream");
        assert_eq!(rows[0].1.time, "23:43");
        assert!(rows[0].1.elapsed_ms.is_none());
        assert_eq!(rows[1].1.kind, "service");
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
