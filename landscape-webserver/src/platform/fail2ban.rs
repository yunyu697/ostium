//! 登录防护：fail2ban 安装/版本、三条托管 jail、封禁与解封、审计日志。
//!
//! 硬约束（AGENTS §11「登录防护」）：只做 `fail2ban` 包 + `fail2ban.service`；
//! 托管片段写 `/etc/fail2ban/jail.d/ostium.conf`，过滤器写 `filter.d/`，不覆盖发行版
//! `jail.conf`；Ostium 登录失败与门户上游登录失败写 `/var/log/ostium/auth.log`；
//! 卸载只 `apt remove`，配置与 `/var/lib/fail2ban` 保留。

use std::{
    fs,
    io::Write,
    net::IpAddr,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

use axum::Json;
use chrono::Local;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};

const PACKAGE: &str = "fail2ban";
const UNIT: &str = "fail2ban.service";
const CONFIG_DIR: &str = "/etc/fail2ban/jail.d";
const CONFIG_PATH: &str = "/etc/fail2ban/jail.d/ostium.conf";
const FILTER_DIR: &str = "/etc/fail2ban/filter.d";
const OSTIUM_FILTER_PATH: &str = "/etc/fail2ban/filter.d/ostium-auth.conf";
const MOSQ_FILTER_PATH: &str = "/etc/fail2ban/filter.d/mosquitto-auth.conf";
const AUDIT_PATH: &str = "/var/log/ostium/auth.log";

const JAIL_SSHD: &str = "sshd";
const JAIL_OSTIUM: &str = "ostium-auth";
const JAIL_MOSQ: &str = "mosquitto-auth";
const JAILS: &[&str] = &[JAIL_SSHD, JAIL_OSTIUM, JAIL_MOSQ];

const DEFAULT_IGNORE: &[&str] =
    &["127.0.0.1/8", "::1", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"];

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn err(message: impl Into<String>) -> LandscapeApiError {
    LandscapeApiError::Fail2ban(message.into())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct GuardConfig {
    /// 封禁时长，秒；60–2592000。
    pub bantime: u32,
    /// 失败统计窗口，秒；60–86400。
    pub findtime: u32,
    /// 窗口内允许的失败次数；2–20。
    pub maxretry: u32,
    /// 忽略的 IP / CIDR，空格分隔；禁止 `0.0.0.0/0` 与 `::/0`。
    pub ignoreip: Vec<String>,
    pub sshd: bool,
    pub ostium: bool,
    pub mosquitto: bool,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            bantime: 3600,
            findtime: 600,
            maxretry: 5,
            ignoreip: DEFAULT_IGNORE.iter().map(|v| v.to_string()).collect(),
            sshd: true,
            ostium: true,
            mosquitto: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct GuardJailStatus {
    pub id: String,
    pub name: String,
    pub port: String,
    pub enabled: bool,
    pub active: bool,
    pub currently_failed: u32,
    pub total_failed: u32,
    pub currently_banned: u32,
    pub total_banned: u32,
    pub banned_ips: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct GuardStatus {
    pub supported: bool,
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub health: bool,
    pub current_version: String,
    pub unit: String,
    pub config_path: String,
    pub audit_path: String,
    pub banned_total: u32,
    pub jails: Vec<GuardJailStatus>,
    pub config: GuardConfig,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct GuardReleases {
    pub current: String,
    pub latest: String,
    pub versions: Vec<String>,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct GuardInstallInput {
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct GuardUnbanInput {
    pub jail: String,
    pub ip: String,
}

#[derive(Debug, Default)]
struct AptVersions {
    latest: String,
    versions: Vec<String>,
    source: String,
}

fn config_json_path() -> PathBuf {
    LAND_HOME_PATH.join("platform").join("fail2ban.json")
}

fn read_config() -> GuardConfig {
    let Ok(raw) = fs::read_to_string(config_json_path()) else {
        return GuardConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_config(config: &GuardConfig) -> Result<(), String> {
    let path = config_json_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败：{e}", dir.display()))?;
    }
    let raw = serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败：{e}"))?;
    write_atomic(&path, &raw)
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败：{e}", dir.display()))?;
    }
    let tmp = path.with_extension("ostium-tmp");
    fs::write(&tmp, content).map_err(|e| format!("写入 {} 失败：{e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("替换 {} 失败：{e}", path.display()))
}

fn valid_duration(value: u32, min: u32, max: u32) -> bool {
    (min..=max).contains(&value)
}

fn valid_ignore(raw: &str) -> bool {
    let mut parts = raw.split('/');
    let Some(addr) = parts.next().and_then(|v| IpAddr::from_str(v.trim()).ok()) else {
        return false;
    };
    let Some(prefix) = parts.next() else {
        return true;
    };
    if parts.next().is_some() {
        return false;
    }
    let Ok(prefix) = prefix.parse::<u8>() else {
        return false;
    };
    match addr {
        IpAddr::V4(_) => (1..=32).contains(&prefix),
        IpAddr::V6(_) => (1..=128).contains(&prefix),
    }
}

fn open_ignore(raw: &str) -> bool {
    let raw = raw.trim();
    matches!(raw, "0.0.0.0/0" | "::/0" | "::" | "0.0.0.0")
}

fn validate_config(config: &GuardConfig) -> Result<(), String> {
    if !valid_duration(config.bantime, 60, 2_592_000) {
        return Err("封禁时长需要 60–2592000 秒".into());
    }
    if !valid_duration(config.findtime, 60, 86_400) {
        return Err("统计窗口需要 60–86400 秒".into());
    }
    if !(2..=20).contains(&config.maxretry) {
        return Err("失败次数需要 2–20".into());
    }
    if config.ignoreip.len() > 32 {
        return Err("忽略列表最多 32 条".into());
    }
    for item in &config.ignoreip {
        let item = item.trim();
        if open_ignore(item) {
            return Err(format!("忽略列表不能包含 {item}"));
        }
        if !valid_ignore(item) {
            return Err(format!("忽略项不是合法 IP 或 CIDR：{item}"));
        }
    }
    Ok(())
}

fn ban_action() -> &'static str {
    if Path::new("/etc/fail2ban/action.d/nftables-multiport.conf").exists() {
        "nftables-multiport"
    } else {
        "iptables-multiport"
    }
}

fn render_config(config: &GuardConfig) -> String {
    let ignore = config.ignoreip.join(" ");
    let action = ban_action();
    let mut out = String::from(
        "# Managed by Ostium. Edits are overwritten from the Guard app page.\n[DEFAULT]\n",
    );
    out.push_str(&format!(
        "bantime = {}\nfindtime = {}\nmaxretry = {}\nignoreip = {}\nbanaction = {action}\nbanaction_allports = {}\n\n",
        config.bantime,
        config.findtime,
        config.maxretry,
        ignore,
        if action == "nftables-multiport" { "nftables-allports" } else { "iptables-allports" },
    ));
    out.push_str(&format!(
        "[{JAIL_SSHD}]\nenabled = {}\nbackend = systemd\njournalmatch = _SYSTEMD_UNIT=ssh.service + _SYSTEMD_UNIT=sshd.service + _SYSTEMD_UNIT=sshd@.service\nport = 22\n\n",
        config.sshd
    ));
    out.push_str(&format!(
        "[{JAIL_OSTIUM}]\nenabled = {}\nbackend = polling\nlogpath = {AUDIT_PATH}\nfilter = ostium-auth\nport = 80,443\n\n",
        config.ostium
    ));
    out.push_str(&format!(
        "[{JAIL_MOSQ}]\nenabled = {}\nbackend = systemd\njournalmatch = _SYSTEMD_UNIT=mosquitto.service\nfilter = mosquitto-auth\nport = 1883\n",
        config.mosquitto
    ));
    out
}

fn render_ostium_filter() -> &'static str {
    "[Definition]\nfailregex = ^.*ostium_auth_failed ip=<HOST> .*$\nignoreregex =\n"
}

fn render_mosquitto_filter() -> &'static str {
    // Mosquitto 的认证失败行不带来源 IP，必须回看同一客户端的 New connection 行。
    "[Definition]\nmaxlines = 8\nfailregex = ^.*New connection from <HOST>:\\d+ on port \\d+.*\\n(?:.*\\n){0,7}.*disconnected, not authorised\\.$\nignoreregex =\n"
}

fn ensure_audit_log() -> Result<(), String> {
    ensure_audit_log_at(Path::new(AUDIT_PATH))
}

/// 建审计日志文件并收紧权限：目录 `0700`、文件 `0600`（已存在也重新对齐）。
fn ensure_audit_log_at(path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败：{e}", dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("创建审计日志失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn write_managed_files(config: &GuardConfig) -> Result<(), String> {
    fs::create_dir_all(CONFIG_DIR).map_err(|e| format!("创建 {CONFIG_DIR} 失败：{e}"))?;
    fs::create_dir_all(FILTER_DIR).map_err(|e| format!("创建 {FILTER_DIR} 失败：{e}"))?;
    ensure_audit_log()?;
    write_atomic(Path::new(CONFIG_PATH), &render_config(config))?;
    write_atomic(Path::new(OSTIUM_FILTER_PATH), render_ostium_filter())?;
    write_atomic(Path::new(MOSQ_FILTER_PATH), render_mosquitto_filter())?;
    Ok(())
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

async fn ping() -> bool {
    run_timeout("fail2ban-client", &["ping"], 10)
        .await
        .map(|(code, out, _)| code == 0 && out.to_ascii_lowercase().contains("pong"))
        .unwrap_or(false)
}

async fn wait_health() -> bool {
    for _ in 0..20 {
        if ping().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    false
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

fn audit_tail(lines: usize) -> String {
    let raw = fs::read_to_string(AUDIT_PATH).unwrap_or_default();
    let mut lines_vec: Vec<&str> = raw.lines().collect();
    let start = lines_vec.len().saturating_sub(lines);
    lines_vec.drain(..start);
    lines_vec.join("\n")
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
        .ok_or_else(|| "Debian 软件源没有 fail2ban 可用版本".to_string())?;
    let source = crate::platform::apt::source_label(&madison);
    Ok(AptVersions { latest, versions, source })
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

fn parse_jail_status(raw: &str) -> (u32, u32, u32, u32, Vec<String>) {
    let mut currently_failed = 0;
    let mut total_failed = 0;
    let mut currently_banned = 0;
    let mut total_banned = 0;
    let mut banned_ips = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if let Some((raw_key, value)) = line.split_once(':') {
            let mut key = raw_key.trim();
            if let Some((_, rest)) = key.rsplit_once("|- ") {
                key = rest.trim();
            }
            if let Some((_, rest)) = key.rsplit_once("`- ") {
                key = rest.trim();
            }
            let value = value.trim();
            match key {
                "Currently failed" => currently_failed = value.parse().unwrap_or(0),
                "Total failed" => total_failed = value.parse().unwrap_or(0),
                "Currently banned" => currently_banned = value.parse().unwrap_or(0),
                "Total banned" => total_banned = value.parse().unwrap_or(0),
                "Banned IP list" => {
                    banned_ips = value.split_whitespace().map(str::to_string).collect();
                }
                _ => {}
            }
        }
    }
    (currently_failed, total_failed, currently_banned, total_banned, banned_ips)
}

async fn jail_status(
    config: &GuardConfig,
    id: &'static str,
    name: &'static str,
    port: &str,
) -> GuardJailStatus {
    let enabled = match id {
        JAIL_SSHD => config.sshd,
        JAIL_OSTIUM => config.ostium,
        JAIL_MOSQ => config.mosquitto,
        _ => false,
    };
    let raw = run_timeout("fail2ban-client", &["status", id], 10).await;
    let (active, counts) = match raw {
        Ok((0, out, _)) => (true, parse_jail_status(&out)),
        _ => (false, (0, 0, 0, 0, Vec::new())),
    };
    GuardJailStatus {
        id: id.to_string(),
        name: name.to_string(),
        port: port.to_string(),
        enabled,
        active,
        currently_failed: counts.0,
        total_failed: counts.1,
        currently_banned: counts.2,
        total_banned: counts.3,
        banned_ips: counts.4,
    }
}

async fn status_snapshot() -> GuardStatus {
    let installed = package_installed().await;
    let (running, enabled) = unit_state().await;
    let config = read_config();
    let current_version = if installed { installed_version().await } else { String::new() };
    let health = running && ping().await;
    let jails = vec![
        jail_status(&config, JAIL_SSHD, "SSH", "22").await,
        jail_status(&config, JAIL_OSTIUM, "面板与门户", "80,443").await,
        jail_status(&config, JAIL_MOSQ, "Mosquitto", "1883").await,
    ];
    let banned_total = jails.iter().map(|j| j.currently_banned).sum();
    GuardStatus {
        supported: cfg!(target_os = "linux"),
        installed,
        running,
        enabled,
        health,
        current_version,
        unit: UNIT.to_string(),
        config_path: CONFIG_PATH.to_string(),
        audit_path: AUDIT_PATH.to_string(),
        banned_total,
        jails,
        config,
    }
}

async fn restart() -> Result<(), String> {
    let (code, out, stderr) = run_timeout("systemctl", &["restart", UNIT], 60)
        .await
        .map_err(|e| format!("重启 {UNIT} 失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("重启 {UNIT} 失败：{detail}"));
    }
    if wait_health().await {
        return Ok(());
    }
    let tail = journal_tail(40).await;
    Err(format!("{UNIT} 未就绪：{}", tail.trim()))
}

async fn apply_version(version: &str) -> Result<GuardStatus, String> {
    if !cfg!(target_os = "linux") {
        return Err("登录防护只在 Linux 上安装".into());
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
    validate_config(&config)?;
    write_managed_files(&config)?;

    let spec = format!("{PACKAGE}={target}");
    let (code, out, stderr) = run_timeout(
        "env",
        &[
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
            "--allow-downgrades",
            "--reinstall",
            &spec,
        ],
        300,
    )
    .await
    .map_err(|e| format!("安装 fail2ban 失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("安装 fail2ban {target} 失败：{detail}"));
    }

    let (code, out, stderr) = run_timeout("systemctl", &["enable", "--now", UNIT], 60)
        .await
        .map_err(|e| format!("启用 {UNIT} 失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("启用 {UNIT} 失败：{detail}"));
    }

    // 安装前 action 文件还不存在，安装后按真实可用的 action 重渲染并重启。
    write_managed_files(&config)?;
    if let Err(detail) = restart().await {
        if let Some(old) = old_version.as_deref()
            && old != target
        {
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
            let _ = wait_health().await;
        }
        return Err(detail);
    }

    let actual = installed_version().await;
    if !actual.is_empty() && actual != target {
        return Err(format!("安装完成但版本为 {actual}，与目标 {target} 不一致"));
    }
    Ok(status_snapshot().await)
}

async fn reload() -> Result<(), String> {
    let (code, out, stderr) = run_timeout("fail2ban-client", &["reload"], 60)
        .await
        .map_err(|e| format!("重载 fail2ban 失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("重载 fail2ban 失败：{detail}"));
    }
    Ok(())
}

async fn apply_config(input: GuardConfig) -> Result<GuardStatus, String> {
    validate_config(&input)?;
    let old_raw = fs::read_to_string(CONFIG_PATH).ok();
    let old_filter_ostium = fs::read_to_string(OSTIUM_FILTER_PATH).ok();
    let old_filter_mosq = fs::read_to_string(MOSQ_FILTER_PATH).ok();
    write_managed_files(&input)?;
    let (running, _) = unit_state().await;
    if running && let Err(error) = reload().await {
        if let Some(raw) = old_raw {
            let _ = write_atomic(Path::new(CONFIG_PATH), &raw);
        }
        if let Some(raw) = old_filter_ostium {
            let _ = write_atomic(Path::new(OSTIUM_FILTER_PATH), &raw);
        }
        if let Some(raw) = old_filter_mosq {
            let _ = write_atomic(Path::new(MOSQ_FILTER_PATH), &raw);
        }
        let _ = reload().await;
        return Err(format!("{error}；已恢复旧配置"));
    }
    save_config(&input)?;
    Ok(status_snapshot().await)
}

async fn unban(jail: &str, ip: &str) -> Result<GuardStatus, String> {
    if !JAILS.contains(&jail) {
        return Err(format!("未知 jail：{jail}"));
    }
    let addr = IpAddr::from_str(ip.trim()).map_err(|_| format!("无效 IP：{ip}"))?;
    let (code, out, stderr) =
        run_timeout("fail2ban-client", &["set", jail, "unbanip", &addr.to_string()], 20)
            .await
            .map_err(|e| format!("解封失败：{e}"))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(format!("{jail} 解封 {addr} 失败：{detail}"));
    }
    Ok(status_snapshot().await)
}

/// 审计日志字段清洗：换行/回车/空格压成 `_`，最长 48 字符（防日志注入与超长行）。
fn clean_log_field(raw: &str) -> String {
    raw.replace(['\n', '\r', ' '], "_").chars().take(48).collect()
}

/// 单行审计日志（AGENTS §11 fail2ban 硬句：`<ts> ostium_auth_failed ip=… service=… user=… reason=…`）。
fn auth_log_line(ts: &str, ip: IpAddr, service: &str, user: &str, reason: &str) -> String {
    format!(
        "{ts} ostium_auth_failed ip={ip} service={} user={} reason={}\n",
        clean_log_field(service),
        clean_log_field(user),
        clean_log_field(reason)
    )
}

/// 往指定审计日志文件追加一行登录失败记录；超过 8 MiB 先轮转到 `.1`。
fn append_auth_failure_at(
    path: &Path,
    ts: &str,
    ip: IpAddr,
    service: &str,
    user: &str,
    reason: &str,
) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(meta) = fs::metadata(path)
        && meta.len() > 8 * 1024 * 1024
    {
        let _ = fs::rename(path, path.with_extension("1"));
    }
    let line = auth_log_line(ts, ip, service, user, reason);
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())
}

/// 供 auth / portal 写入 fail2ban 审计日志。字段中的空白会被压成 `_`，不写密码。
pub fn record_auth_failure(ip: IpAddr, service: &str, user: &str, reason: &str) {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let _ = append_auth_failure_at(Path::new(AUDIT_PATH), &ts, ip, service, user, reason);
}

#[utoipa::path(
    get,
    path = "/fail2ban",
    tag = "Platform",
    operation_id = "get_fail2ban",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn get_fail2ban() -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    get,
    path = "/fail2ban/releases",
    tag = "Platform",
    operation_id = "fail2ban_releases",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardReleases>)))
)]
pub async fn fail2ban_releases() -> LandscapeApiResult<GuardReleases> {
    let apt = apt_versions().await.map_err(err)?;
    LandscapeApiResp::success(GuardReleases {
        current: installed_version().await,
        latest: apt.latest,
        versions: apt.versions,
        source: apt.source,
    })
}

#[utoipa::path(
    post,
    path = "/fail2ban/install",
    tag = "Platform",
    operation_id = "install_fail2ban",
    request_body = GuardInstallInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn install_fail2ban(
    Json(req): Json<GuardInstallInput>,
) -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    let status = apply_version(req.version.trim()).await.map_err(err)?;
    LandscapeApiResp::success(status)
}

#[utoipa::path(
    post,
    path = "/fail2ban/start",
    tag = "Platform",
    operation_id = "start_fail2ban",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn start_fail2ban() -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    if !package_installed().await {
        return Err(err("登录防护尚未安装"));
    }
    write_managed_files(&read_config()).map_err(err)?;
    let (code, out, stderr) = run_timeout("systemctl", &["start", UNIT], 60)
        .await
        .map_err(|e| err(format!("启动 {UNIT} 失败：{e}")))?;
    if code != 0 {
        let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
        return Err(err(format!("启动 {UNIT} 失败：{detail}")));
    }
    if !wait_health().await {
        let tail = journal_tail(40).await;
        return Err(err(format!("{UNIT} 未就绪：{}", tail.trim())));
    }
    LandscapeApiResp::success(status_snapshot().await)
}

#[utoipa::path(
    post,
    path = "/fail2ban/stop",
    tag = "Platform",
    operation_id = "stop_fail2ban",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn stop_fail2ban() -> LandscapeApiResult<GuardStatus> {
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
    path = "/fail2ban/uninstall",
    tag = "Platform",
    operation_id = "uninstall_fail2ban",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn uninstall_fail2ban() -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    let _ = run_timeout("systemctl", &["disable", "--now", UNIT], 60).await;
    if package_installed().await {
        let (code, out, stderr) = run_timeout(
            "env",
            &["DEBIAN_FRONTEND=noninteractive", "apt-get", "remove", "-y", PACKAGE],
            300,
        )
        .await
        .map_err(|e| err(format!("卸载 fail2ban 失败：{e}")))?;
        if code != 0 {
            let detail = if stderr.trim().is_empty() { out.trim() } else { stderr.trim() };
            return Err(err(format!("卸载 fail2ban 失败：{detail}")));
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
    path = "/fail2ban/logs",
    tag = "Platform",
    operation_id = "fail2ban_logs",
    params(("tail" = Option<u32>, Query)),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Value>)))
)]
pub async fn fail2ban_logs(ApiQuery(q): ApiQuery<LogQuery>) -> LandscapeApiResult<Value> {
    let tail = q.tail.unwrap_or(120).clamp(1, 500);
    LandscapeApiResp::success(json!({
        "unit": UNIT,
        "logs": journal_tail(tail).await,
        "audit": audit_tail(80),
    }))
}

#[utoipa::path(
    post,
    path = "/fail2ban/config",
    tag = "Platform",
    operation_id = "update_fail2ban_config",
    request_body = GuardConfig,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn update_fail2ban_config(
    Json(input): Json<GuardConfig>,
) -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(apply_config(input).await.map_err(err)?)
}

#[utoipa::path(
    post,
    path = "/fail2ban/unban",
    tag = "Platform",
    operation_id = "unban_fail2ban_ip",
    request_body = GuardUnbanInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<GuardStatus>)))
)]
pub async fn unban_fail2ban_ip(
    Json(input): Json<GuardUnbanInput>,
) -> LandscapeApiResult<GuardStatus> {
    let _guard = LOCK.lock().await;
    LandscapeApiResp::success(unban(&input.jail, &input.ip).await.map_err(err)?)
}

pub fn get_fail2ban_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_fail2ban))
        .routes(routes!(fail2ban_releases))
        .routes(routes!(install_fail2ban))
        .routes(routes!(start_fail2ban))
        .routes(routes!(stop_fail2ban))
        .routes(routes!(uninstall_fail2ban))
        .routes(routes!(fail2ban_logs))
        .routes(routes!(update_fail2ban_config))
        .routes(routes!(unban_fail2ban_ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_durations_and_ignore_list() {
        let mut config = GuardConfig::default();
        assert!(validate_config(&config).is_ok());
        config.bantime = 30;
        assert!(validate_config(&config).is_err());
        config.bantime = 3600;
        config.findtime = 90_000;
        assert!(validate_config(&config).is_err());
        config.findtime = 600;
        config.maxretry = 1;
        assert!(validate_config(&config).is_err());
        config.maxretry = 5;
        assert!(valid_ignore("192.168.5.0/24"));
        assert!(valid_ignore("2001:db8::/32"));
        assert!(!valid_ignore("192.168.5.0/33"));
        assert!(!valid_ignore("not-an-ip"));
        config.ignoreip.push("0.0.0.0/0".into());
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn resolves_apt_versions() {
        let versions = vec!["1.1.0-1".to_string(), "1.0.2-1".to_string()];
        assert_eq!(resolve_version("1.1.0", &versions).unwrap(), "1.1.0-1");
        assert_eq!(resolve_version("v1.0.2-1", &versions).unwrap(), "1.0.2-1");
        assert!(resolve_version("9.9.9", &versions).is_err());
    }

    #[test]
    fn renders_three_jails_and_filters() {
        let config = GuardConfig::default();
        let raw = render_config(&config);
        assert!(raw.contains("[sshd]"));
        assert!(raw.contains("[ostium-auth]"));
        assert!(raw.contains("[mosquitto-auth]"));
        assert!(raw.contains("ignoreip = 127.0.0.1/8 ::1"));
        assert!(raw.contains("banaction ="));
        assert!(!raw.contains("0.0.0.0/0"));
        assert!(render_ostium_filter().contains("ostium_auth_failed ip=<HOST>"));
        assert!(render_mosquitto_filter().contains("New connection from <HOST>"));
    }

    #[test]
    fn parses_jail_status_output() {
        let raw = "Status for the jail: sshd\n|- Filter\n|  |- Currently failed:\t2\n\
                   |  |- Total failed:\t7\n|  `- File list:\t/var/log/auth.log\n\
                   `- Actions\n   |- Currently banned:\t1\n   |- Total banned:\t3\n\
                   `- Banned IP list:\t203.0.113.5 198.51.100.7\n";
        let counts = parse_jail_status(raw);
        assert_eq!(counts.0, 2);
        assert_eq!(counts.1, 7);
        assert_eq!(counts.2, 1);
        assert_eq!(counts.3, 3);
        assert_eq!(counts.4, vec!["203.0.113.5", "198.51.100.7"]);
    }

    /// AGENTS §11 硬句 R-cb81df26（固定三条 jail 与端口、默认开启、可独立启停）。
    #[test]
    fn renders_three_fixed_jails_with_ports_and_independent_switches() {
        assert_eq!(JAILS, &[JAIL_SSHD, JAIL_OSTIUM, JAIL_MOSQ]);
        let defaults = GuardConfig::default();
        assert!(defaults.sshd && defaults.ostium && defaults.mosquitto);
        let raw = render_config(&defaults);
        assert!(raw.contains("[sshd]\nenabled = true\nbackend = systemd"));
        assert!(raw.contains("\nport = 22\n\n"));
        assert!(raw.contains("[ostium-auth]\nenabled = true\nbackend = polling"));
        assert!(raw.contains("\nport = 80,443\n\n"));
        assert!(raw.contains("[mosquitto-auth]\nenabled = true\nbackend = systemd"));
        assert!(raw.contains("\nport = 1883\n"));
        // 只关一条：其余两条保持开启，且被关的那条写 enabled = false。
        let only_mosq_off = GuardConfig { mosquitto: false, ..GuardConfig::default() };
        let raw = render_config(&only_mosq_off);
        assert!(raw.contains("[mosquitto-auth]\nenabled = false\n"));
        assert!(raw.contains("[sshd]\nenabled = true\n"));
        assert!(raw.contains("[ostium-auth]\nenabled = true\n"));
    }

    /// AGENTS §11 硬句 R-7b137cb9（ignoreip 默认含 loopback 与 RFC1918，禁 0.0.0.0/0，不含 CGNAT）。
    #[test]
    fn default_ignoreip_covers_loopback_and_rfc1918_only() {
        let defaults = GuardConfig::default();
        let raw = render_config(&defaults);
        for cidr in ["127.0.0.1/8", "::1", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"] {
            assert!(DEFAULT_IGNORE.contains(&cidr), "DEFAULT_IGNORE 缺 {cidr}");
            assert!(raw.contains(cidr), "render_config 的 ignoreip 缺 {cidr}");
        }
        assert!(!defaults.ignoreip.iter().any(|c| c == "0.0.0.0/0"));
        assert!(!defaults.ignoreip.iter().any(|c| c.contains("100.64")));
        assert!(!raw.contains("0.0.0.0/0"));
        assert!(!raw.contains("100.64.0.0/10"));
        // 禁把 0.0.0.0/0 塞进忽略表。
        let mut bad = GuardConfig::default();
        bad.ignoreip.push("0.0.0.0/0".into());
        assert!(validate_config(&bad).is_err());
    }

    /// AGENTS §11 硬句 R-c9acaaed（auth.log 单行格式、字段清洗、截断 48 字符）。
    #[test]
    fn formats_auth_log_line_sanitized() {
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        let line = auth_log_line("2026-12-31 12:00:00", ip, "portal", "admin", "bad_password");
        assert_eq!(
            line,
            "2026-12-31 12:00:00 ostium_auth_failed ip=192.168.1.9 service=portal user=admin reason=bad_password\n"
        );
        // 换行 / 回车 / 空格压成 `_`，结果仍是单行（仅结尾一个换行）。
        let dirty = auth_log_line(
            "2026-12-31 12:00:00",
            ip,
            "ostium\nauth",
            "ad\r\nmin x",
            "line1\nline2 reason",
        );
        assert_eq!(dirty.matches('\n').count(), 1);
        assert!(dirty.ends_with('\n'));
        assert!(dirty.contains("service=ostium_auth "));
        assert!(dirty.contains("user=ad__min_x "));
        assert!(dirty.contains("reason=line1_line2_reason"));
        // 超长字段截到 48 字符。
        let long = "x".repeat(200);
        let truncated = clean_log_field(&long);
        assert_eq!(truncated.chars().count(), 48);
        assert_eq!(truncated, "x".repeat(48));
    }

    /// AGENTS §11 硬句 R-c9acaaed（后半）：auth.log 目录 0700、文件 0600；登录失败一行行追加且不回传密码。
    #[test]
    fn auth_log_file_is_private_and_records_failures_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let log_dir = dir.path().join("ostium");
        let log = log_dir.join("auth.log");
        // 先放一个权限宽松的旧目录与旧文件：建/对齐之后必须收成 0700 / 0600。
        fs::create_dir_all(&log_dir).unwrap();
        fs::write(&log, "old\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&log_dir, fs::Permissions::from_mode(0o755)).unwrap();
            fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
        }
        ensure_audit_log_at(&log).unwrap();
        assert!(log.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let d = fs::metadata(&log_dir).unwrap().permissions().mode() & 0o777;
            let f = fs::metadata(&log).unwrap().permissions().mode() & 0o777;
            assert_eq!(d, 0o700, "目录权限应为 0700，实际 {d:o}");
            assert_eq!(f, 0o600, "文件权限应为 0600，实际 {f:o}");
        }

        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        append_auth_failure_at(
            &log,
            "2026-12-31 12:00:00",
            ip,
            "portal/adguard",
            "admin",
            "upstream-login",
        )
        .unwrap();
        append_auth_failure_at(
            &log,
            "2026-12-31 12:00:05",
            ip,
            "ostium",
            "root",
            "invalid-credentials",
        )
        .unwrap();
        let raw = fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = raw.lines().collect();
        assert_eq!(
            lines,
            vec![
                "old",
                "2026-12-31 12:00:00 ostium_auth_failed ip=192.168.1.9 service=portal/adguard user=admin reason=upstream-login",
                "2026-12-31 12:00:05 ostium_auth_failed ip=192.168.1.9 service=ostium user=root reason=invalid-credentials",
            ]
        );
        assert!(!raw.contains("password"));

        // 建文件（ensure_audit_log_at）仍由 write_managed_files 在安装/启动/保存配置前调用。
        let src = include_str!("fail2ban.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let managed = &production[production.find("fn write_managed_files").unwrap()..];
        let managed = &managed[..managed.find("\n}\n").unwrap()];
        assert!(managed.contains("ensure_audit_log()?"));
        assert!(managed.contains("render_config(config)"));
    }

    #[test]
    fn parses_apt_madison_versions() {
        let raw = "fail2ban | 1.1.0-8 | http://mirrors.ustc.edu.cn/debian trixie/main amd64 Packages\n\
                   fail2ban | 1.1.0-8 | http://mirrors.ustc.edu.cn/debian trixie/main amd64 Packages\n";
        assert_eq!(parse_madison(raw), vec!["1.1.0-8"]);
    }

    #[test]
    fn fail2ban_versions_only_come_from_apt_cache_madison() {
        let src = include_str!("fail2ban.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let start = production.find("async fn apt_versions").unwrap();
        let end = production[start + 10..]
            .find("\nasync fn ")
            .or_else(|| production[start + 10..].find("\nfn "))
            .map(|i| start + 10 + i)
            .unwrap_or(production.len());
        let body = &production[start..end];
        assert!(body.contains("run_timeout(\"apt-cache\", &[\"madison\", PACKAGE], 30)"));
        assert!(body.contains("let versions = parse_madison(&madison);"));
        assert!(!body.contains("github.com"));
    }

    /// AGENTS §11 硬句 R-cb81df26：固定三条 jail 各自独立启停；任意配置错误只会在写入前被拒，
    /// 或重载失败时恢复旧三份文件并重新加载旧配置，不得让 fail2ban 整服务起不来。
    #[test]
    fn jail_switches_are_independent_and_bad_config_never_breaks_service() {
        // 8 种开关组合：三条 jail 始终保留，只有 enabled 随各自开关变；全局参数组合都过校验。
        for mask in 0..8u8 {
            let config = GuardConfig {
                sshd: mask & 1 != 0,
                ostium: mask & 2 != 0,
                mosquitto: mask & 4 != 0,
                ..GuardConfig::default()
            };
            assert!(validate_config(&config).is_ok());
            let raw = render_config(&config);
            for (jail, enabled) in [
                (JAIL_SSHD, mask & 1 != 0),
                (JAIL_OSTIUM, mask & 2 != 0),
                (JAIL_MOSQ, mask & 4 != 0),
            ] {
                let marker = format!("[{jail}]\nenabled = {enabled}\n");
                assert!(raw.contains(&marker), "组合 {mask:#05b} 缺 {marker}");
            }
            assert!(raw.contains("\nport = 22\n\n"));
            assert!(raw.contains("\nport = 80,443\n\n"));
            assert!(raw.contains("\nport = 1883\n"));
        }

        // 错误配置必须在任何文件写入前被拒（不会写出让 fail2ban 解析失败的文件）。
        let bad = GuardConfig { maxretry: 1, ..GuardConfig::default() };
        assert!(validate_config(&bad).is_err());

        // 运行中 reload 失败必须恢复旧 config 与两份 filter，再 reload 旧配置，最后返回错误。
        let src = include_str!("fail2ban.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let apply = &production[production.find("async fn apply_config(").unwrap()..];
        let apply = &apply[..apply.find("\nasync fn unban(").unwrap()];
        let validate_at = apply.find("validate_config(&input)?;").unwrap();
        let old_config_at = apply.find("fs::read_to_string(CONFIG_PATH).ok()").unwrap();
        let old_ostium_at = apply.find("fs::read_to_string(OSTIUM_FILTER_PATH).ok()").unwrap();
        let old_mosq_at = apply.find("fs::read_to_string(MOSQ_FILTER_PATH).ok()").unwrap();
        let write_at = apply.find("write_managed_files(&input)?;").unwrap();
        let reload_at = apply.find("if running && let Err(error) = reload().await {").unwrap();
        assert!(validate_at < old_config_at);
        assert!(old_config_at < write_at && old_ostium_at < write_at && old_mosq_at < write_at);
        assert!(write_at < reload_at);
        let rollback = &apply[reload_at..];
        assert!(rollback.contains("write_atomic(Path::new(CONFIG_PATH), &raw)"));
        assert!(rollback.contains("write_atomic(Path::new(OSTIUM_FILTER_PATH), &raw)"));
        assert!(rollback.contains("write_atomic(Path::new(MOSQ_FILTER_PATH), &raw)"));
        assert!(rollback.contains("let _ = reload().await;"));
        assert!(rollback.contains("已恢复旧配置"));

        let managed = &production[production.find("fn write_managed_files(").unwrap()..];
        let managed = &managed[..managed.find("\nasync fn package_installed").unwrap()];
        let ensure_at = managed.find("ensure_audit_log()?;").unwrap();
        let write_config_at = managed.find("write_atomic(Path::new(CONFIG_PATH)").unwrap();
        assert!(ensure_at < write_config_at);
    }
}
