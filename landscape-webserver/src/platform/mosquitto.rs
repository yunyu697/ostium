//! Mosquitto：Debian 包安装、指定版本更新/降级、监听与认证配置、密码用户、启停与日志。
//!
//! 硬约束（AGENTS §11 / 平台层）：只做 `mosquitto` 包 + `mosquitto.service`；
//! 托管配置写到 `/etc/mosquitto/conf.d/ostium.conf`，不覆盖发行版主配置；
//! 密码用户只存 `mosquitto_passwd` 生成的哈希文件，Ostium 不回传密码；
//! 卸载只 `apt remove`，配置、用户库与 `/var/lib/mosquitto` 数据全部保留。

use std::{
    fs,
    path::{Path, PathBuf},
};

use axum::{Json, extract::Path as AxumPath};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const PACKAGE: &str = "mosquitto";
/// 读 `$SYS/broker/subscriptions/count` 要用 `mosquitto_sub`，而主包不带客户端工具。
/// 安装时同批装上，否则「订阅数」这一行永远只能不出数。
const CLIENTS_PACKAGE: &str = "mosquitto-clients";
const UNIT: &str = "mosquitto.service";
const CONFIG_PATH: &str = "/etc/mosquitto/conf.d/ostium.conf";
const PASSWD_PATH: &str = "/etc/mosquitto/passwd";

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn config_path() -> PathBuf {
    Path::new(CONFIG_PATH).to_path_buf()
}

fn passwd_path() -> PathBuf {
    Path::new(PASSWD_PATH).to_path_buf()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MosquittoConfig {
    pub port: u16,
    pub bind_address: String,
    pub allow_anonymous: bool,
    pub persistence: bool,
}

impl Default for MosquittoConfig {
    fn default() -> Self {
        Self {
            port: 1883,
            bind_address: "0.0.0.0".into(),
            allow_anonymous: true,
            persistence: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct MosquittoStatus {
    pub supported: bool,
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub health: bool,
    pub current_version: String,
    pub config_path: String,
    pub passwd_path: String,
    pub unit: String,
    #[serde(flatten)]
    pub config: MosquittoConfig,
    pub users: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct MosquittoReleases {
    pub current: String,
    pub latest: String,
    pub versions: Vec<String>,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct MosquittoInstallInput {
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct MosquittoUserInput {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Default)]
struct AptVersions {
    latest: String,
    versions: Vec<String>,
    source: String,
}

fn err(message: impl Into<String>) -> LandscapeApiError {
    LandscapeApiError::Mosquitto(message.into())
}

async fn package_installed() -> bool {
    run_timeout("dpkg-query", &["-W", "-f=${Status}", PACKAGE], 10)
        .await
        .map(|(code, out, _)| code == 0 && out.contains("install ok installed"))
        .unwrap_or(false)
}

async fn installed_version() -> String {
    run_timeout("dpkg-query", &["-W", "-f=${Version}", PACKAGE], 10)
        .await
        .map(|(code, out, _)| if code == 0 { out.trim().to_string() } else { String::new() })
        .unwrap_or_default()
}

async fn unit_state() -> (bool, bool) {
    let running = run_timeout("systemctl", &["is-active", UNIT], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false);
    let enabled = run_timeout("systemctl", &["is-enabled", UNIT], 10)
        .await
        .map(|(_, out, _)| matches!(out.trim(), "enabled" | "enabled-runtime"))
        .unwrap_or(false);
    (running, enabled)
}

async fn port_open(port: u16) -> bool {
    tokio::time::timeout(
        std::time::Duration::from_millis(800),
        TcpStream::connect(("127.0.0.1", port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

fn read_users() -> Vec<String> {
    let raw = fs::read_to_string(passwd_path()).unwrap_or_default();
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split(':').next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

fn read_config() -> MosquittoConfig {
    let mut config = MosquittoConfig::default();
    let Ok(raw) = fs::read_to_string(config_path()) else {
        return config;
    };
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["listener", port, bind, ..] => {
                if let Ok(value) = port.parse::<u16>() {
                    config.port = value;
                    config.bind_address = (*bind).to_string();
                }
            }
            ["allow_anonymous", value, ..] => config.allow_anonymous = *value == "true",
            ["persistence", value, ..] => config.persistence = *value == "true",
            _ => {}
        }
    }
    config
}

fn render_config(config: &MosquittoConfig, has_users: bool) -> String {
    let mut out =
        String::from("# Managed by Ostium. Edits are overwritten from the Mosquitto app page.\n");
    // persistence_location 由发行版主配置给出（Debian 固定 /var/lib/mosquitto/）；
    // Mosquitto 拒绝重复值，托管片段重复写会让服务直接起不来。
    out.push_str(&format!(
        "listener {} {}\nallow_anonymous {}\npersistence {}\n",
        config.port, config.bind_address, config.allow_anonymous, config.persistence
    ));
    if has_users {
        out.push_str(&format!("password_file {PASSWD_PATH}\n"));
    }
    out
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败：{e}", dir.display()))?;
    }
    let tmp = path.with_extension("ostium-tmp");
    fs::write(&tmp, content).map_err(|e| format!("写入 {} 失败：{e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("替换 {} 失败：{e}", path.display()))
}

fn write_config(config: &MosquittoConfig, users: &[String]) -> Result<(), String> {
    write_atomic(&config_path(), &render_config(config, !users.is_empty()))
}

fn valid_bind(raw: &str) -> bool {
    matches!(raw, "0.0.0.0" | "127.0.0.1")
}

fn valid_port(port: u16) -> bool {
    port >= 1024 && !matches!(port, 80 | 443 | 3000 | 5353 | 9993 | 9994 | 41641)
}

/// 关闭匿名访问前必须至少有一个密码用户（AGENTS 硬句 R-61446d12）。
fn anonymous_switch_allowed(allow_anonymous: bool, user_count: usize) -> bool {
    allow_anonymous || user_count > 0
}

/// 删除最后一个用户时若匿名已关闭必须拒绝（AGENTS 硬句 R-61446d12）。
fn user_removal_allowed(allow_anonymous: bool, user_count: usize) -> bool {
    allow_anonymous || user_count > 1
}

fn valid_username(raw: &str) -> bool {
    let name = raw.trim();
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn valid_password(raw: &str) -> bool {
    (4..=128).contains(&raw.len()) && !raw.contains('\n') && !raw.contains('\r')
}

fn valid_version_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '~' | ':' | '-')
}

fn resolve_version(raw: &str, versions: &[String]) -> Result<String, String> {
    let value = raw.trim().trim_start_matches('v');
    if value.is_empty() || !value.chars().all(valid_version_char) {
        return Err(format!("无效的版本号：{raw}"));
    }
    if versions.iter().any(|v| v == value) {
        return Ok(value.to_string());
    }
    let prefix = format!("{value}-");
    let mut hits = versions.iter().filter(|v| v.starts_with(&prefix));
    if let (Some(first), None) = (hits.next(), hits.next()) {
        return Ok(first.clone());
    }
    Err(format!("软件源里没有版本 {value}；可选：{}", versions.join(", ")))
}

fn parse_madison(raw: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.lines()
        .filter_map(|line| line.split('|').nth(1))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .filter(|v| seen.insert((*v).to_string()))
        .map(str::to_string)
        .collect()
}

fn parse_candidate(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let line = line.trim().replace('：', ":");
        if (line.starts_with("Candidate") || line.starts_with("候选"))
            && let Some((_, value)) = line.split_once(':')
        {
            let value = value.trim();
            if !value.is_empty() && value != "(none)" {
                return Some(value.to_string());
            }
        }
    }
    None
}

async fn apt_versions() -> Result<AptVersions, String> {
    let (code, madison, stderr) = run_timeout("apt-cache", &["madison", PACKAGE], 30).await?;
    if code != 0 {
        return Err(format!("读取 apt 版本列表失败：{}", stderr.trim()));
    }
    let versions = parse_madison(&madison);
    let (_, policy, _) = run_timeout("apt-cache", &["policy", PACKAGE], 30).await?;
    let latest = parse_candidate(&policy)
        .or_else(|| versions.first().cloned())
        .ok_or_else(|| "Debian 软件源没有 mosquitto 可用版本".to_string())?;
    let source = crate::platform::apt::source_label(&madison);
    Ok(AptVersions { latest, versions, source })
}

async fn process_on_port(port: u16) -> Option<String> {
    let (code, out, _) = run_timeout("ss", &["-H", "-lntup"], 10).await.ok()?;
    if code != 0 {
        return None;
    }
    for line in out.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        let Some(local_port) = cols[4].rsplit(':').next().and_then(|v| v.parse::<u16>().ok())
        else {
            continue;
        };
        if local_port != port {
            continue;
        }
        let users = cols[5..].join(" ");
        let mut names = Vec::new();
        let mut rest = users.as_str();
        while let Some(pos) = rest.find("(\"") {
            let after = &rest[pos + 2..];
            let Some(end) = after.find('"') else { break };
            let name = &after[..end];
            if !name.is_empty() && !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
            rest = &after[end + 1..];
        }
        if !names.is_empty() {
            return Some(names.join(" / "));
        }
        return Some("unknown".into());
    }
    None
}

fn owned_by_mosquitto(owner: &str) -> bool {
    owner.split(" / ").any(|name| name == "mosquitto")
}

async fn ensure_port_free(port: u16) -> Result<(), String> {
    if !port_open(port).await {
        return Ok(());
    }
    if let Some(owner) = process_on_port(port).await {
        if owned_by_mosquitto(&owner) {
            return Ok(());
        }
        return Err(format!("端口 {port} 已被 {owner} 占用"));
    }
    Err(format!("端口 {port} 已被占用"))
}

async fn journal_tail(lines: u32) -> String {
    run_timeout(
        "journalctl",
        &["-u", UNIT, "-n", &lines.to_string(), "--no-pager", "-o", "cat"],
        20,
    )
    .await
    .map(|(_, out, err)| if out.trim().is_empty() { err } else { out })
    .unwrap_or_default()
}

async fn wait_health(port: u16) -> bool {
    for _ in 0..12 {
        let (running, _) = unit_state().await;
        if running && port_open(port).await {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    false
}

async fn restart(port: u16) -> Result<(), String> {
    let (code, out, stderr) = run_timeout("systemctl", &["restart", UNIT], 60)
        .await
        .map_err(|e| format!("重启 {UNIT} 失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("重启 {UNIT} 失败：{detail}"));
    }
    if wait_health(port).await {
        return Ok(());
    }
    let tail = journal_tail(30).await;
    Err(format!("{UNIT} 没有在端口 {port} 上就绪：{}", tail.trim()))
}

pub(crate) async fn status_snapshot() -> MosquittoStatus {
    let installed = package_installed().await;
    let (running, enabled) = unit_state().await;
    let config = read_config();
    let users = read_users();
    let current_version = if installed { installed_version().await } else { String::new() };
    let health = running && port_open(config.port).await;
    MosquittoStatus {
        supported: cfg!(target_os = "linux"),
        installed,
        running,
        enabled,
        health,
        current_version,
        config_path: CONFIG_PATH.to_string(),
        passwd_path: PASSWD_PATH.to_string(),
        unit: UNIT.to_string(),
        config,
        users,
    }
}

pub(crate) fn ensure_default_config() -> Result<(), String> {
    let config = read_config();
    let users = read_users();
    write_config(&config, &users)
}

fn rollback_target<'a>(old_version: Option<&'a str>, target: &str) -> Option<&'a str> {
    old_version.filter(|old| !old.is_empty() && *old != target)
}

async fn rollback_package(old_version: Option<&str>, target: &str, port: u16) {
    let Some(old) = rollback_target(old_version, target) else {
        return;
    };
    let old_spec = format!("{PACKAGE}={old}");
    let _ = run_timeout(
        "env",
        &[
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
            "--allow-downgrades",
            &old_spec,
        ],
        300,
    )
    .await;
    let _ = run_timeout("systemctl", &["enable", "--now", UNIT], 60).await;
    let _ = wait_health(port).await;
}

async fn apply_version(version: &str) -> Result<MosquittoStatus, String> {
    if !cfg!(target_os = "linux") {
        return Err("Mosquitto 只在 Linux 上安装".into());
    }
    let apt = apt_versions().await?;
    let target = if version.trim().is_empty() {
        apt.latest.clone()
    } else {
        resolve_version(version, &apt.versions)?
    };
    let was_installed = package_installed().await;
    let old_version = if was_installed { Some(installed_version().await) } else { None };
    let config = read_config();
    if !was_installed {
        ensure_port_free(config.port).await?;
    }
    ensure_default_config()?;

    let spec = format!("{PACKAGE}={target}");
    let installed = run_timeout(
        "env",
        &[
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
            "--allow-downgrades",
            "--reinstall",
            &spec,
            CLIENTS_PACKAGE,
        ],
        300,
    )
    .await;
    match installed {
        Ok((0, _, _)) => {}
        Ok((_, out, stderr)) => {
            let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
            rollback_package(old_version.as_deref(), &target, config.port).await;
            return Err(format!("安装 Mosquitto {target} 失败：{detail}"));
        }
        Err(error) => {
            rollback_package(old_version.as_deref(), &target, config.port).await;
            return Err(format!("安装 Mosquitto 失败：{error}"));
        }
    }

    let enabled = run_timeout("systemctl", &["enable", "--now", UNIT], 60).await;
    match enabled {
        Ok((0, _, _)) => {}
        Ok((_, out, stderr)) => {
            let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
            rollback_package(old_version.as_deref(), &target, config.port).await;
            return Err(format!("启用 {UNIT} 失败：{detail}"));
        }
        Err(error) => {
            rollback_package(old_version.as_deref(), &target, config.port).await;
            return Err(format!("启用 {UNIT} 失败：{error}"));
        }
    }

    if !wait_health(config.port).await {
        let tail = journal_tail(30).await;
        rollback_package(old_version.as_deref(), &target, config.port).await;
        return Err(format!(
            "Mosquitto {target} 启动后未在端口 {} 就绪：{}",
            config.port,
            tail.trim()
        ));
    }

    let actual = installed_version().await;
    if !actual.is_empty() && actual != target {
        rollback_package(old_version.as_deref(), &target, config.port).await;
        return Err(format!("安装完成但版本为 {actual}，与目标 {target} 不一致"));
    }
    Ok(status_snapshot().await)
}

async fn apply_config(input: MosquittoConfig) -> Result<MosquittoStatus, String> {
    if !package_installed().await {
        return Err("Mosquitto 尚未安装".into());
    }
    if !valid_port(input.port) {
        return Err(format!("端口 {} 不可用；请选 1024–65535 且避开面板与 DNS 端口", input.port));
    }
    if !valid_bind(&input.bind_address) {
        return Err(format!("监听地址只支持 0.0.0.0 或 127.0.0.1：{}", input.bind_address));
    }
    let users = read_users();
    if !anonymous_switch_allowed(input.allow_anonymous, users.len()) {
        return Err("关闭匿名访问前必须先添加至少一个密码用户".into());
    }

    let old = read_config();
    let old_raw = fs::read_to_string(config_path()).ok();
    if old.port != input.port {
        ensure_port_free(input.port).await?;
    }
    let desired = render_config(&input, !users.is_empty());
    if old_raw.as_deref() == Some(desired.as_str()) {
        return Ok(status_snapshot().await);
    }

    write_config(&input, &users)?;
    let (running, _) = unit_state().await;
    if !running {
        return Ok(status_snapshot().await);
    }
    if let Err(error) = restart(input.port).await {
        if let Some(raw) = old_raw {
            let _ = write_atomic(&config_path(), &raw);
        } else {
            let _ = fs::remove_file(config_path());
        }
        let _ = restart(old.port).await;
        return Err(format!("{error}；已恢复旧配置"));
    }
    Ok(status_snapshot().await)
}

async fn apply_user_change() -> Result<MosquittoStatus, String> {
    let users = read_users();
    let config = read_config();
    write_config(&config, &users)?;
    let (running, _) = unit_state().await;
    if running {
        restart(config.port).await?;
    }
    Ok(status_snapshot().await)
}

async fn add_user(username: &str, password: &str) -> Result<MosquittoStatus, String> {
    if !package_installed().await {
        return Err("Mosquitto 尚未安装".into());
    }
    if !valid_username(username) {
        return Err("用户名只允许字母、数字、点、下划线与短横线，最长 32 位".into());
    }
    if !valid_password(password) {
        return Err("密码需要 4–128 位，且不能包含换行".into());
    }
    let args: Vec<&str> = if passwd_path().is_file() {
        vec!["-b", PASSWD_PATH, username.trim(), password]
    } else {
        // mosquitto_passwd 不会自动创建密码文件，首个用户必须带 -c。
        vec!["-c", "-b", PASSWD_PATH, username.trim(), password]
    };
    let (code, out, stderr) = run_timeout("mosquitto_passwd", &args, 30)
        .await
        .map_err(|e| format!("写入 Mosquitto 用户失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("写入 Mosquitto 用户失败：{detail}"));
    }
    let (code, out, stderr) = run_timeout("chmod", &["640", PASSWD_PATH], 10)
        .await
        .map_err(|e| format!("设置 Mosquitto 密码库权限失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("设置 Mosquitto 密码库权限失败：{detail}"));
    }
    let (code, out, stderr) = run_timeout("chown", &["root:mosquitto", PASSWD_PATH], 10)
        .await
        .map_err(|e| format!("设置 Mosquitto 密码库属主失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("设置 Mosquitto 密码库属主失败：{detail}"));
    }
    apply_user_change().await
}

async fn remove_user(username: &str) -> Result<MosquittoStatus, String> {
    if !valid_username(username) {
        return Err("用户名不合法".into());
    }
    let users = read_users();
    if !users.iter().any(|name| name == username) {
        return Err(format!("用户 {username} 不存在"));
    }
    if !user_removal_allowed(read_config().allow_anonymous, users.len()) {
        return Err("关闭匿名访问时不能删除最后一个用户".into());
    }
    let (code, out, stderr) = run_timeout("mosquitto_passwd", &["-D", PASSWD_PATH, username], 30)
        .await
        .map_err(|e| format!("删除 Mosquitto 用户失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("删除 Mosquitto 用户失败：{detail}"));
    }
    apply_user_change().await
}

/// `/apps` 的一条：Mosquitto 由 platform 域安装维护，不在 `AppId` 闭集里。
/// 帧 f-t2 的「应用」组有这一行，`/apps` 不补就少一行，订阅数也没有落点。
pub(crate) async fn apps_entry() -> serde_json::Value {
    let st = status_snapshot().await;
    serde_json::json!({
        "kind": "mosquitto",
        "name": "Mosquitto",
        "summary": "MQTT 消息代理",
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
    path = "/mosquitto",
    tag = "Platform",
    operation_id = "get_mosquitto",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn get_mosquitto() -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/mosquitto/releases",
    tag = "Platform",
    operation_id = "mosquitto_releases",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoReleases>)))
)]
pub async fn mosquitto_releases() -> LandscapeApiResult<MosquittoReleases> {
    let apt = apt_versions().await.map_err(err)?;
    LandscapeApiResp::success(MosquittoReleases {
        current: installed_version().await,
        latest: apt.latest,
        versions: apt.versions,
        source: apt.source,
    })
}

#[utoipa::path(
    post,
    path = "/mosquitto/install",
    tag = "Platform",
    operation_id = "install_mosquitto",
    request_body = MosquittoInstallInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn install_mosquitto(
    Json(req): Json<MosquittoInstallInput>,
) -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    let status = apply_version(req.version.trim()).await.map_err(err)?;
    LandscapeApiResp::success(status)
}

#[utoipa::path(
    post,
    path = "/mosquitto/start",
    tag = "Platform",
    operation_id = "start_mosquitto",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn start_mosquitto() -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    if !package_installed().await {
        return Err(err("Mosquitto 尚未安装"));
    }
    ensure_default_config().map_err(err)?;
    let config = read_config();
    ensure_port_free(config.port).await.map_err(err)?;
    let (code, out, stderr) = run_timeout("systemctl", &["start", UNIT], 60)
        .await
        .map_err(|e| err(format!("启动 {UNIT} 失败：{e}")))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(err(format!("启动 {UNIT} 失败：{detail}")));
    }
    if !wait_health(config.port).await {
        let tail = journal_tail(30).await;
        return Err(err(format!("{UNIT} 没有在端口 {} 上就绪：{}", config.port, tail.trim())));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/mosquitto/stop",
    tag = "Platform",
    operation_id = "stop_mosquitto",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn stop_mosquitto() -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    let (code, out, stderr) = run_timeout("systemctl", &["stop", UNIT], 60)
        .await
        .map_err(|e| err(format!("停止 {UNIT} 失败：{e}")))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(err(format!("停止 {UNIT} 失败：{detail}")));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/mosquitto/uninstall",
    tag = "Platform",
    operation_id = "uninstall_mosquitto",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn uninstall_mosquitto() -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    let _ = run_timeout("systemctl", &["disable", "--now", UNIT], 60).await;
    if package_installed().await {
        let (code, out, stderr) = run_timeout(
            "env",
            &["DEBIAN_FRONTEND=noninteractive", "apt-get", "remove", "-y", PACKAGE],
            300,
        )
        .await
        .map_err(|e| err(format!("卸载 Mosquitto 失败：{e}")))?;
        if code != 0 {
            let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
            return Err(err(format!("卸载 Mosquitto 失败：{detail}")));
        }
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[derive(Debug, Deserialize)]
pub struct LogQuery {
    tail: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/mosquitto/logs",
    tag = "Platform",
    operation_id = "mosquitto_logs",
    params(("tail" = Option<u32>, Query)),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Value>)))
)]
pub async fn mosquitto_logs(ApiQuery(q): ApiQuery<LogQuery>) -> LandscapeApiResult<Value> {
    let tail = q.tail.unwrap_or(120).clamp(1, 500);
    LandscapeApiResp::success(json!({
        "unit": UNIT,
        "logs": journal_tail(tail).await,
    }))
}

#[utoipa::path(
    post,
    path = "/mosquitto/config",
    tag = "Platform",
    operation_id = "update_mosquitto_config",
    request_body = MosquittoConfig,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn update_mosquitto_config(
    Json(input): Json<MosquittoConfig>,
) -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(apply_config(input).await.map_err(err)?)
}

#[utoipa::path(
    post,
    path = "/mosquitto/users",
    tag = "Platform",
    operation_id = "add_mosquitto_user",
    request_body = MosquittoUserInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn add_mosquitto_user(
    Json(input): Json<MosquittoUserInput>,
) -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(
        add_user(input.username.trim(), input.password.as_str()).await.map_err(err)?,
    )
}

#[utoipa::path(
    delete,
    path = "/mosquitto/users/{username}",
    tag = "Platform",
    operation_id = "remove_mosquitto_user",
    params(("username" = String, Path)),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoStatus>)))
)]
pub async fn remove_mosquitto_user(
    AxumPath(username): AxumPath<String>,
) -> LandscapeApiResult<MosquittoStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(remove_user(&username).await.map_err(err)?)
}

/// 当前订阅数：读 broker 自己发布的 `$SYS/broker/subscriptions/count`。
///
/// 只用 `mosquitto_sub`（主包不带它，安装时同批装 `mosquitto-clients`）。
/// 关闭匿名访问时没有可用于连 broker 的明文口令（`passwd` 文件里只有哈希），
/// 这时返回 `available: false` 与一句原因——不猜，也不拿账号数冒充订阅数。
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct MosquittoSubscriptions {
    pub available: bool,
    /// 当前订阅数（含系统主题自身的订阅）。读不到给 `None`。
    pub count: Option<u64>,
    /// 读不到时的一句话，读到了就是空串。
    pub note: String,
}

#[utoipa::path(
    get,
    path = "/mosquitto/subscriptions",
    tag = "Platform",
    operation_id = "mosquitto_subscriptions",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MosquittoSubscriptions>)))
)]
pub async fn mosquitto_subscriptions() -> LandscapeApiResult<MosquittoSubscriptions> {
    let note =
        |s: &str| MosquittoSubscriptions { available: false, count: None, note: s.to_string() };
    if !package_installed().await {
        return LandscapeApiResp::success(note("Mosquitto 还没安装"));
    }
    let (running, _) = unit_state().await;
    if !running {
        return LandscapeApiResp::success(note("Mosquitto 没在运行"));
    }
    let config = read_config();
    if !config.allow_anonymous {
        return LandscapeApiResp::success(note("匿名访问已关闭，没有可用于读 $SYS 的口令"));
    }
    let port = config.port.to_string();
    let result = run_timeout(
        "mosquitto_sub",
        &[
            "-h",
            "127.0.0.1",
            "-p",
            &port,
            "-t",
            "$SYS/broker/subscriptions/count",
            "-C",
            "1",
            "-W",
            "3",
        ],
        8,
    )
    .await;
    match result {
        Ok((0, out, _)) => {
            let raw = out.trim();
            match raw.parse::<u64>() {
                Ok(count) => LandscapeApiResp::success(MosquittoSubscriptions {
                    available: true,
                    count: Some(count),
                    note: String::new(),
                }),
                Err(_) => LandscapeApiResp::success(note(&format!("返回的不是数字：{raw}"))),
            }
        }
        Ok((code, out, by_err)) => {
            let detail = if by_err.trim().is_empty() { out.trim() } else { by_err.trim() };
            LandscapeApiResp::success(note(&format!("mosquitto_sub 返回 {code}：{detail}")))
        }
        Err(e) => LandscapeApiResp::success(note(&format!("mosquitto_sub 无法执行：{e}"))),
    }
}

pub fn get_mosquitto_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_mosquitto))
        .routes(routes!(mosquitto_releases))
        .routes(routes!(install_mosquitto))
        .routes(routes!(start_mosquitto))
        .routes(routes!(stop_mosquitto))
        .routes(routes!(uninstall_mosquitto))
        .routes(routes!(mosquitto_logs))
        .routes(routes!(update_mosquitto_config))
        .routes(routes!(add_mosquitto_user))
        .routes(routes!(remove_mosquitto_user))
        .routes(routes!(mosquitto_subscriptions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_exact_and_suffixed_versions() {
        let list = vec!["2.0.21-1".to_string(), "2.0.18-1".to_string()];
        assert_eq!(resolve_version("2.0.21-1", &list).unwrap(), "2.0.21-1");
        assert_eq!(resolve_version("v2.0.21-1", &list).unwrap(), "2.0.21-1");
        assert_eq!(resolve_version("2.0.18", &list).unwrap(), "2.0.18-1");
        assert!(resolve_version("2.0.19", &list).is_err());
        assert!(resolve_version("2.0.21;rm", &list).is_err());
    }

    #[test]
    fn parses_apt_madison_and_candidate() {
        let raw = "mosquitto | 2.0.21-1 | http://mirrors.ustc.edu.cn/debian trixie/main amd64 Packages\n\
                   mosquitto | 2.0.21-1 | http://mirrors.ustc.edu.cn/debian trixie/main amd64 Packages\n";
        assert_eq!(parse_madison(raw), vec!["2.0.21-1"]);
        assert_eq!(crate::platform::apt::source_label(raw), "中科大镜像（mirrors.ustc.edu.cn）");
        let policy =
            "mosquitto:\n  已安装：(无)\n  候选： 2.0.21-1\n  版本列表：\n     2.0.21-1 500\n";
        assert_eq!(parse_candidate(policy).as_deref(), Some("2.0.21-1"));
    }

    #[test]
    fn renders_and_parses_managed_config() {
        let config = MosquittoConfig {
            port: 1884,
            bind_address: "127.0.0.1".into(),
            allow_anonymous: false,
            persistence: false,
        };
        let text = render_config(&config, true);
        assert!(text.contains("listener 1884 127.0.0.1"));
        assert!(text.contains("allow_anonymous false"));
        assert!(text.contains("password_file /etc/mosquitto/passwd"));
        assert!(text.contains("persistence false"));
        assert!(!text.contains("persistence_location"));

        let persisted = MosquittoConfig { persistence: true, ..config };
        assert!(!render_config(&persisted, false).contains("persistence_location"));
    }

    #[test]
    fn validates_inputs() {
        assert!(valid_port(1883));
        assert!(!valid_port(53));
        assert!(!valid_port(443));
        assert!(valid_bind("0.0.0.0"));
        assert!(valid_bind("127.0.0.1"));
        assert!(!valid_bind("::"));
        assert!(valid_username("esp32.kitchen_1"));
        assert!(!valid_username("bad name"));
        assert!(!valid_username("-bad"));
        assert!(valid_password("secret123"));
        assert!(!valid_password("a\nb"));
    }

    /// AGENTS §11 硬句 R-61446d12：端口 1024–65535 且避开面板/DNS/AdGuard 端口、绑定白名单、
    /// 关闭匿名前须有密码用户、删最后一个用户时匿名关闭须拒。
    #[test]
    fn enforces_port_range_bind_whitelist_and_anonymous_guards() {
        assert!(!valid_port(1023));
        assert!(valid_port(1024));
        assert!(valid_port(65535));
        // 保留端口：面板 80/443/3000、DNS 53/5353、AdGuard 等（9993/9994 WireGuard/ZeroTier、41641 tailscale）。
        for reserved in [53u16, 80, 443, 3000, 5353, 9993, 9994, 41641] {
            assert!(!valid_port(reserved), "端口 {reserved} 应被保留");
        }
        assert!(valid_bind("0.0.0.0"));
        assert!(valid_bind("127.0.0.1"));
        for bad in ["::", "::1", "192.168.1.1", "localhost", ""] {
            assert!(!valid_bind(bad), "绑定 {bad:?} 应被拒");
        }
        // 关匿名且无用户 → 拒；有用户 → 允。
        assert!(!anonymous_switch_allowed(false, 0));
        assert!(anonymous_switch_allowed(false, 1));
        assert!(anonymous_switch_allowed(true, 0));
        // 匿名关闭时删最后一个用户 → 拒；还有别人或匿名开着 → 允。
        assert!(!user_removal_allowed(false, 1));
        assert!(user_removal_allowed(false, 2));
        assert!(user_removal_allowed(true, 1));
    }

    #[test]
    fn versions_only_come_from_apt_cache_madison() {
        let src = include_str!("mosquitto.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let start = production.find("async fn apt_versions").unwrap();
        let end = production[start + 10..]
            .find("\nasync fn ")
            .map(|i| start + 10 + i)
            .unwrap_or(production.len());
        let body = &production[start..end];
        assert!(body.contains("run_timeout(\"apt-cache\", &[\"madison\", PACKAGE], 30)"));
        assert!(body.contains("let versions = parse_madison(&madison);"));
        assert!(!body.contains("github.com"));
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

    /// AGENTS §11 硬句 R-23ddcd20：托管片段固定落 /etc/mosquitto/conf.d/ostium.conf，
    /// 不覆盖发行版主配置且不重复写 persistence_location；密码库固定 /etc/mosquitto/passwd，
    /// 首用户 -c -b 建文件、随后 640 + root:mosquitto，只经 mosquitto_passwd 存哈希，不回显明文。
    #[test]
    fn managed_config_and_password_file_contract() {
        assert_eq!(config_path(), PathBuf::from("/etc/mosquitto/conf.d/ostium.conf"));
        assert_eq!(passwd_path(), PathBuf::from("/etc/mosquitto/passwd"));
        let text = render_config(&MosquittoConfig::default(), true);
        assert!(text.contains("password_file /etc/mosquitto/passwd"));
        assert!(!text.contains("persistence_location"));

        let src = include_str!("mosquitto.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let add_user = between(production, "async fn add_user", "async fn remove_user");
        assert!(add_user.contains("if passwd_path().is_file()"));
        assert!(add_user.contains("vec![\"-c\", \"-b\", PASSWD_PATH, username.trim(), password]"));
        assert!(add_user.contains("vec![\"-b\", PASSWD_PATH, username.trim(), password]"));
        assert!(!add_user.contains("fs::write"));
        assert!(!add_user.contains("OpenOptions"));
        assert_order(
            add_user,
            &[
                "run_timeout(\"mosquitto_passwd\", &args, 30)",
                "run_timeout(\"chmod\", &[\"640\", PASSWD_PATH], 10)",
                "run_timeout(\"chown\", &[\"root:mosquitto\", PASSWD_PATH], 10)",
                "apply_user_change().await",
            ],
        );
        let status_struct =
            between(production, "pub struct MosquittoStatus", "pub struct MosquittoReleases");
        assert!(!status_struct.contains("password"));
        assert!(!status_struct.contains("hash"));
        let status = MosquittoStatus {
            supported: true,
            installed: true,
            running: true,
            enabled: true,
            health: true,
            current_version: "2.0.21-1".into(),
            config_path: CONFIG_PATH.into(),
            passwd_path: PASSWD_PATH.into(),
            unit: UNIT.into(),
            config: MosquittoConfig::default(),
            users: vec!["alice".into()],
        };
        let json = serde_json::to_string(&status).unwrap();
        assert!(!json.contains("password"));
        assert!(!json.contains("hash"));
        assert_eq!(json.matches("alice").count(), 1);
    }

    /// AGENTS §11 硬句 R-7eb68781：配置写入走同目录临时文件 + rename 原子替换；
    /// 运行中重启失败恢复旧配置（或删除新建片段）并重启旧端口；安装/版本切换失败都尝试回滚原版本。
    #[test]
    fn config_write_is_atomic_and_failures_roll_back() {
        let stamp =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("ostium-mosq-{}-{stamp}", std::process::id()));
        let path = dir.join("ostium.conf");
        write_atomic(&path, "first\n").expect("first write");
        write_atomic(&path, "second\n").expect("replace write");
        assert_eq!(fs::read_to_string(&path).unwrap(), "second\n");
        assert!(!path.with_extension("ostium-tmp").exists());
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(rollback_target(Some("2.0.18-1"), "2.0.21-1"), Some("2.0.18-1"));
        assert_eq!(rollback_target(Some("2.0.21-1"), "2.0.21-1"), None);
        assert_eq!(rollback_target(Some(""), "2.0.21-1"), None);
        assert_eq!(rollback_target(None, "2.0.21-1"), None);

        let src = include_str!("mosquitto.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let atomic = between(production, "fn write_atomic", "fn write_config");
        assert_order(
            atomic,
            &[
                "let tmp = path.with_extension(\"ostium-tmp\");",
                "fs::write(&tmp, content)",
                "fs::rename(&tmp, path)",
            ],
        );

        let apply_config =
            between(production, "async fn apply_config", "async fn apply_user_change");
        assert_order(
            apply_config,
            &[
                "let old = read_config();",
                "let old_raw = fs::read_to_string(config_path()).ok();",
                "write_config(&input, &users)?;",
                "if let Err(error) = restart(input.port).await {",
                "if let Some(raw) = old_raw {",
                "let _ = write_atomic(&config_path(), &raw);",
                "let _ = fs::remove_file(config_path());",
                "let _ = restart(old.port).await;",
                "return Err(format!(\"{error}；已恢复旧配置\"));",
            ],
        );

        let apply_version = between(production, "async fn apply_version", "async fn apply_config");
        let rollback = "rollback_package(old_version.as_deref(), &target, config.port).await;";
        let after_install = &apply_version[apply_version.find("let spec = format!").unwrap()..];
        assert_eq!(after_install.matches(rollback).count(), 6);
        assert_order(
            after_install,
            &[
                rollback,
                "return Err(format!(\"安装 Mosquitto {target} 失败：{detail}\"));",
                rollback,
                "return Err(format!(\"安装 Mosquitto 失败：{error}\"));",
                rollback,
                "return Err(format!(\"启用 {UNIT} 失败：{detail}\"));",
                rollback,
                "return Err(format!(\"启用 {UNIT} 失败：{error}\"));",
                rollback,
                "return Err(format!(",
                rollback,
                "return Err(format!(\"安装完成但版本为 {actual}，与目标 {target} 不一致\"));",
            ],
        );
        let rollback_body =
            between(production, "async fn rollback_package", "async fn apply_version");
        assert_order(
            rollback_body,
            &[
                "let Some(old) = rollback_target(old_version, target) else {",
                "let old_spec = format!(\"{PACKAGE}={old}\");",
                "\"apt-get\"",
                "\"install\"",
                "\"--allow-downgrades\"",
                "&old_spec",
                "run_timeout(\"systemctl\", &[\"enable\", \"--now\", UNIT], 60)",
                "wait_health(port)",
            ],
        );
    }
}
