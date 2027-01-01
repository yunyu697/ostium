//! Ostium 自身更新通道。
//!
//! 这条链路和应用内「升级内核」刻意分开：应用更新换的是 mihomo/sing-box/tailscale/zerotier
//! 的二进制，这里换的是 Ostium 自己。安装动作由短命 shell 脚本完成，因为进程重启会
//! 把正在处理请求的服务器一起带走；脚本负责两槽位替换、systemd 重启、健康探活和失败回滚。

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::Json;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use landscape_common::{VERSION, args::LAND_HOME_PATH};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::process::Command;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::LandscapeApp;
use crate::api::{ApiQuery, LandscapeApiResp};
use crate::error::{LandscapeApiError, LandscapeApiResult};

const REPO: &str = "yunyu697/ostium";
const MANIFEST_ASSET: &str = "ostium-update.json";
const MANIFEST_SCHEMA: u32 = 1;
const CHECK_TTL_SECS: u64 = 10 * 60;

/// 发布清单签名公钥（Ed25519 raw 32 bytes）。
/// 私钥不进仓库，只放在发布机与 CI secret `OSTIUM_UPDATE_SIGNING_KEY`。
const UPDATE_PUBKEY_HEX: &str = "9be2e80cfa6f4112d20ffb809d0e7bd941df65560f04911025ba910b6685dc42";

#[derive(Clone)]
struct UpdateCtx {
    web_root: PathBuf,
    web_port: u16,
    service: String,
}

static CTX: OnceLock<UpdateCtx> = OnceLock::new();

/// 在启动装配阶段调用；handler 不依赖 `LandscapeApp`，因为更新会重启进程。
pub fn init(web_root: PathBuf, web_port: u16) {
    let service =
        std::env::var("OSTIUM_UPDATE_SERVICE").unwrap_or_else(|_| "ostium.service".into());
    let _ = CTX.set(UpdateCtx { web_root, web_port, service });
}

fn ctx() -> UpdateCtx {
    CTX.get().cloned().unwrap_or_else(|| UpdateCtx {
        web_root: LAND_HOME_PATH.join("static"),
        web_port: 443,
        service: "ostium.service".into(),
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn update_dir() -> PathBuf {
    LAND_HOME_PATH.join("update")
}

fn jobs_dir() -> PathBuf {
    update_dir().join("jobs")
}

fn state_path() -> PathBuf {
    update_dir().join("state.json")
}

fn ensure_dirs() -> std::io::Result<()> {
    fs::create_dir_all(jobs_dir())?;
    fs::create_dir_all(update_dir().join("staging"))?;
    fs::create_dir_all(update_dir().join("backup"))
}

fn arch_name() -> String {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64".into(),
        "aarch64" => "aarch64".into(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateState {
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default = "default_notify")]
    pub notify: bool,
    #[serde(default)]
    pub last_check_at: Option<u64>,
    #[serde(default)]
    pub last_known: Option<UpdateSummary>,
    #[serde(default)]
    pub last_error: Option<String>,
}

fn default_channel() -> String {
    "stable".into()
}

fn default_notify() -> bool {
    true
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            channel: default_channel(),
            notify: true,
            last_check_at: None,
            last_known: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateTarget {
    pub arch: String,
    pub binary: UpdateAsset,
    pub static_zip: UpdateAsset,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateManifest {
    pub schema: u32,
    pub tag: String,
    pub version: String,
    pub channel: String,
    pub published_at: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub targets: Vec<UpdateTarget>,
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateSummary {
    pub version: String,
    pub tag: String,
    pub channel: String,
    pub published_at: String,
    pub notes: Option<String>,
    pub prerelease: bool,
    pub has_manifest: bool,
    pub update_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateStatus {
    pub current_version: String,
    pub git: String,
    pub channel: String,
    pub notify: bool,
    pub last_check_at: Option<u64>,
    pub latest: Option<UpdateSummary>,
    pub last_error: Option<String>,
    pub install_supported: bool,
    pub install_reason: Option<String>,
    pub rollback: Option<RollbackInfo>,
    pub pending_job: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RollbackInfo {
    pub version: String,
    pub backed_up_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckResp {
    pub current_version: String,
    pub channel: String,
    pub checked_at: u64,
    pub latest: Option<UpdateSummary>,
    pub update_available: bool,
    pub from_cache: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SettingsReq {
    pub channel: Option<String>,
    pub notify: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckReq {
    pub channel: Option<String>,
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InstallReq {
    pub version: Option<String>,
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JobReq {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct JobState {
    pub id: String,
    pub action: String,
    pub version: Option<String>,
    pub phase: String,
    pub message: String,
    pub ok: Option<bool>,
    pub started_at: u64,
    pub updated_at: u64,
    pub log_tail: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ReleaseDoc {
    tag: String,
    prerelease: bool,
    published_at: String,
    body: Option<String>,
    manifest_url: Option<String>,
}

fn read_state() -> UpdateState {
    fs::read_to_string(state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_state(state: &UpdateState) -> Result<(), String> {
    ensure_dirs().map_err(|e| e.to_string())?;
    let body = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    fs::write(state_path(), body).map_err(|e| format!("写入更新状态失败：{e}"))
}

fn write_atomic(path: &Path, body: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("tmp-{}", now()));
    fs::write(&tmp, body).map_err(|e| format!("写入 {} 失败：{e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("替换 {} 失败：{e}", path.display()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn valid_version(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.len() <= 64
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

fn valid_job_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn normalize_version(v: &str) -> String {
    v.trim().trim_start_matches('v').to_string()
}

fn version_key(v: &str) -> Option<(Vec<u64>, bool)> {
    let v = normalize_version(v);
    let core = v.split(['-', '+']).next()?;
    let mut nums = Vec::new();
    for part in core.split('.') {
        nums.push(part.parse::<u64>().ok()?);
    }
    Some((nums, v.contains('-') || v.contains('+')))
}

fn is_newer(candidate: &str, current: &str) -> bool {
    match (version_key(candidate), version_key(current)) {
        (Some((a, a_pre)), Some((b, b_pre))) => {
            let mut i = 0;
            loop {
                match (a.get(i), b.get(i)) {
                    (None, None) => return !a_pre && b_pre,
                    (None, Some(_)) => return false,
                    (Some(_), None) => return true,
                    (Some(x), Some(y)) if x != y => return x > y,
                    _ => i += 1,
                }
            }
        }
        _ => candidate != current,
    }
}

fn summary(manifest: &UpdateManifest, current: &str, prerelease: bool) -> UpdateSummary {
    UpdateSummary {
        version: manifest.version.clone(),
        tag: manifest.tag.clone(),
        channel: manifest.channel.clone(),
        published_at: manifest.published_at.clone(),
        notes: manifest.notes.clone(),
        prerelease,
        has_manifest: true,
        update_available: is_newer(&manifest.version, current),
    }
}

fn signing_payload(m: &UpdateManifest) -> String {
    let mut out = format!("v1\n{}\n{}\n{}\n{}\n", m.tag, m.version, m.channel, m.published_at);
    let mut targets = m.targets.clone();
    targets.sort_by(|a, b| a.arch.cmp(&b.arch));
    for t in targets {
        out.push_str(&format!(
            "{}:{}:{}:{}:{}\n",
            t.arch, t.binary.name, t.binary.sha256, t.static_zip.name, t.static_zip.sha256
        ));
    }
    out
}

fn verify_manifest(m: &UpdateManifest) -> Result<(), String> {
    if m.schema != MANIFEST_SCHEMA {
        return Err(format!("更新清单 schema={} 不受支持", m.schema));
    }
    if !valid_version(&m.version) || !valid_version(&m.tag) {
        return Err("更新清单版本号格式不合法".into());
    }
    if m.channel != "stable" && m.channel != "beta" {
        return Err(format!("更新清单通道不合法：{}", m.channel));
    }
    let target = m.targets.iter().find(|t| t.arch == arch_name());
    if target.is_none() {
        return Err(format!("更新清单没有 {} 的产物", arch_name()));
    }
    for t in &m.targets {
        for asset in [&t.binary, &t.static_zip] {
            if asset.sha256.len() != 64 || !asset.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{} 的 sha256 不合法", asset.name));
            }
            if asset.url.trim().is_empty() {
                return Err(format!("{} 缺少下载地址", asset.name));
            }
        }
    }
    let unsigned_ok = std::env::var("OSTIUM_UPDATE_ALLOW_UNSIGNED").ok().as_deref() == Some("1");
    match m.signature.as_deref() {
        Some(sig) if !sig.trim().is_empty() => {
            let key = hex_to_bytes(UPDATE_PUBKEY_HEX)?;
            let sig = B64.decode(sig.trim()).map_err(|e| format!("签名不是合法 base64：{e}"))?;
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &key)
                .verify(signing_payload(m).as_bytes(), &sig)
                .map_err(|_| "更新清单签名校验失败".to_string())?;
        }
        _ if unsigned_ok => {}
        _ => {
            return Err(
                "更新清单没有签名，已拒绝安装（可用 OSTIUM_UPDATE_ALLOW_UNSIGNED=1 只限本地测试）"
                    .into(),
            );
        }
    }
    Ok(())
}

fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    if !hex.len().is_multiple_of(2) {
        return Err("公钥 hex 长度不是偶数".into());
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

async fn fetch_json_url(url: &str) -> Result<String, String> {
    let candidates = url_candidates(url);
    let mut last = String::from("没有可用下载通道");
    for u in candidates {
        match crate::apps::runtime::curl_text(&u, 30).await {
            Ok(body)
                if body.trim_start().starts_with('{') || body.trim_start().starts_with('[') =>
            {
                return Ok(body);
            }
            Ok(body) => {
                last =
                    format!("{} 返回的不是 JSON：{}", u, body.chars().take(80).collect::<String>())
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn url_candidates(url: &str) -> Vec<String> {
    if url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") {
        vec![url.to_string()]
    } else {
        vec![
            url.to_string(),
            format!("https://gh-proxy.com/{url}"),
            format!("https://ghfast.top/{url}"),
        ]
    }
}

/// 发布列表地址：源固定 `github.com/yunyu697/ostium`；stable 取 latest 正式版，beta 取列表再筛 prerelease。
fn release_list_url(channel: &str) -> String {
    if channel == "stable" {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    } else {
        format!("https://api.github.com/repos/{REPO}/releases?per_page=30")
    }
}

fn parse_release_list(channel: &str, value: serde_json::Value) -> Result<Vec<ReleaseDoc>, String> {
    if let Some(msg) = value["message"].as_str() {
        return Err(format!("GitHub：{msg}"));
    }
    let items: Vec<serde_json::Value> = if value.is_array() {
        serde_json::from_value(value).unwrap_or_default()
    } else {
        vec![value]
    };
    let mut out = Vec::new();
    for v in items {
        if v["draft"].as_bool().unwrap_or(false) {
            continue;
        }
        let tag = v["tag_name"].as_str().unwrap_or_default().to_string();
        if tag.is_empty() {
            continue;
        }
        let prerelease = v["prerelease"].as_bool().unwrap_or(false);
        if channel == "stable" && prerelease {
            continue;
        }
        if channel == "beta" && !prerelease {
            continue;
        }
        let manifest_url = v["assets"]
            .as_array()
            .and_then(|arr| arr.iter().find(|a| a["name"].as_str() == Some(MANIFEST_ASSET)))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_string);
        out.push(ReleaseDoc {
            tag,
            prerelease,
            published_at: v["published_at"].as_str().unwrap_or_default().to_string(),
            body: v["body"].as_str().map(str::to_string),
            manifest_url,
        });
    }
    Ok(out)
}

async fn fetch_release_list(channel: &str) -> Result<Vec<ReleaseDoc>, String> {
    if std::env::var("OSTIUM_UPDATE_MANIFEST_URL").is_ok() {
        let raw = fetch_manifest_raw().await?;
        let m: UpdateManifest =
            serde_json::from_str(&raw).map_err(|e| format!("解析本地更新清单失败：{e}"))?;
        return Ok(vec![ReleaseDoc {
            tag: m.tag.clone(),
            prerelease: m.channel == "beta",
            published_at: m.published_at.clone(),
            body: m.notes.clone(),
            manifest_url: None,
        }]);
    }
    let body = crate::apps::runtime::curl_text(&release_list_url(channel), 30).await?;
    let value: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 GitHub release 失败：{e}"))?;
    parse_release_list(channel, value)
}

async fn fetch_manifest_for_tag(tag: &str) -> Result<UpdateManifest, String> {
    if std::env::var("OSTIUM_UPDATE_MANIFEST_URL").is_ok() {
        let raw = fetch_manifest_raw().await?;
        let m: UpdateManifest =
            serde_json::from_str(&raw).map_err(|e| format!("解析本地更新清单失败：{e}"))?;
        if normalize_version(&m.tag) != normalize_version(tag)
            && m.version != normalize_version(tag)
        {
            return Err(format!("本地清单只有 {}，不是 {tag}", m.version));
        }
        verify_manifest(&m)?;
        return Ok(m);
    }
    let body = crate::apps::runtime::curl_text(
        &format!("https://api.github.com/repos/{REPO}/releases/tags/{}", normalize_tag(tag)),
        30,
    )
    .await?;
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 release 失败：{e}"))?;
    if let Some(msg) = v["message"].as_str() {
        return Err(format!("GitHub：{msg}"));
    }
    let url = v["assets"]
        .as_array()
        .and_then(|arr| arr.iter().find(|a| a["name"].as_str() == Some(MANIFEST_ASSET)))
        .and_then(|a| a["browser_download_url"].as_str())
        .ok_or_else(|| format!("{tag} 没有 {MANIFEST_ASSET}，无法自更新"))?;
    let raw = fetch_json_url(url).await?;
    let m: UpdateManifest =
        serde_json::from_str(&raw).map_err(|e| format!("解析更新清单失败：{e}"))?;
    verify_manifest(&m)?;
    Ok(m)
}

fn normalize_tag(tag: &str) -> String {
    let t = tag.trim();
    if t.starts_with('v') { t.to_string() } else { format!("v{t}") }
}

async fn fetch_manifest_raw() -> Result<String, String> {
    let url = std::env::var("OSTIUM_UPDATE_MANIFEST_URL")
        .map_err(|_| "没有配置 OSTIUM_UPDATE_MANIFEST_URL".to_string())?;
    fetch_json_url(&url).await
}

async fn fetch_latest_manifest(channel: &str) -> Result<(ReleaseDoc, UpdateManifest), String> {
    let releases = fetch_release_list(channel).await?;
    let release =
        releases.into_iter().next().ok_or_else(|| format!("上游没有 {} 通道的发布", channel))?;
    let manifest = if std::env::var("OSTIUM_UPDATE_MANIFEST_URL").is_ok() {
        fetch_manifest_for_tag(&release.tag).await?
    } else {
        let url = release
            .manifest_url
            .as_deref()
            .ok_or_else(|| format!("{} 没有 {MANIFEST_ASSET}，无法自更新", release.tag))?;
        let raw = fetch_json_url(url).await?;
        let m: UpdateManifest =
            serde_json::from_str(&raw).map_err(|e| format!("解析更新清单失败：{e}"))?;
        verify_manifest(&m)?;
        m
    };
    Ok((release, manifest))
}

fn install_support() -> (bool, Option<String>) {
    if !cfg!(target_os = "linux") {
        return (false, Some("当前构建不是 Linux，自更新只在设备上可用".into()));
    }
    if !Path::new("/run/systemd/system").exists() {
        return (false, Some("当前环境没有 systemd，无法安全重启 Ostium".into()));
    }
    let exe = std::env::current_exe().ok();
    if let Some(exe) = exe {
        if !exe.exists() {
            return (false, Some("找不到当前运行的可执行文件".into()));
        }
    } else {
        return (false, Some("找不到当前运行的可执行文件".into()));
    }
    (true, None)
}

fn rollback_info() -> Option<RollbackInfo> {
    let dir = update_dir().join("backup").join("previous");
    let version = fs::read_to_string(dir.join("version")).ok()?.trim().to_string();
    if version.is_empty() {
        return None;
    }
    let backed_up_at = fs::metadata(dir.join("ostium-webserver"))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(RollbackInfo { version, backed_up_at })
}

fn pending_job() -> Option<String> {
    let p = update_dir().join("install.lock");
    let id = fs::read_to_string(&p).ok()?.trim().to_string();
    if !valid_job_id(&id) {
        return None;
    }
    let meta = jobs_dir().join(format!("{id}.json"));
    if !meta.exists() {
        let _ = fs::remove_file(&p);
        return None;
    }
    let st = read_job(&id).ok()?;
    if st.phase == "success" || st.phase == "failed" {
        let _ = fs::remove_file(&p);
        None
    } else {
        Some(id)
    }
}

fn read_job(id: &str) -> Result<JobState, String> {
    if !valid_job_id(id) {
        return Err("任务编号不合法".into());
    }
    let meta = fs::read_to_string(jobs_dir().join(format!("{id}.json")))
        .map_err(|_| "找不到这个更新任务".to_string())?;
    let mut job: JobState =
        serde_json::from_str(&meta).map_err(|e| format!("解析任务状态失败：{e}"))?;
    if let Ok(text) = fs::read_to_string(jobs_dir().join(format!("{id}.result"))) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("phase=") {
                job.phase = v.to_string();
            } else if let Some(v) = line.strip_prefix("message=") {
                job.message = v.to_string();
            } else if let Some(v) = line.strip_prefix("ok=") {
                if v == "1" || v == "0" {
                    job.ok = Some(v == "1");
                }
            } else if let Some(v) = line.strip_prefix("at=") {
                job.updated_at = v.parse().unwrap_or(job.updated_at);
            }
        }
    }
    let log = jobs_dir().join(format!("{id}.log"));
    job.log_tail = fs::read_to_string(log).ok().map(|s| {
        s.lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(job)
}

fn write_job(job: &JobState) -> Result<(), String> {
    ensure_dirs().map_err(|e| e.to_string())?;
    let body = serde_json::to_vec_pretty(job).map_err(|e| e.to_string())?;
    write_atomic(&jobs_dir().join(format!("{}.json", job.id)), &body)
}

fn update_job_phase(id: &str, phase: &str, message: &str) {
    let path = jobs_dir().join(format!("{id}.json"));
    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(mut job) = serde_json::from_str::<JobState>(&raw)
    {
        job.phase = phase.into();
        job.message = message.into();
        job.updated_at = now();
        let _ = write_job(&job);
    }
}

async fn download_to(url: &str, dest: &Path) -> Result<(), String> {
    let mut last = String::from("没有可用下载通道");
    for u in url_candidates(url) {
        let mut cmd = Command::new("curl");
        cmd.args(["-fL", "--retry", "2", "--connect-timeout", "20", "--max-time", "900", "-o"]);
        cmd.arg(dest);
        if u.starts_with("http://127.0.0.1") || u.starts_with("http://localhost") {
            cmd.arg("--noproxy").arg("*");
        }
        cmd.arg(&u);
        match cmd.output().await {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                last = format!(
                    "{} 下载失败：{}",
                    u,
                    String::from_utf8_lossy(&o.stderr).chars().take(160).collect::<String>()
                )
            }
            Err(e) => last = format!("运行 curl 失败：{e}"),
        }
    }
    Err(last)
}

fn write_update_script(
    id: &str,
    action: &str,
    version: &str,
    new_bin: &Path,
    new_static: &Path,
) -> Result<PathBuf, String> {
    let c = ctx();
    let dir = update_dir();
    let job_dir = jobs_dir();
    let bin = std::env::current_exe().map_err(|e| format!("找不到当前可执行文件：{e}"))?;
    let backup = dir.join("backup").join("previous");
    let script = job_dir.join(format!("{id}.sh"));
    let body = format!(
        r#"#!/bin/sh
set -u
ID={id_q}
ACTION={action_q}
VERSION={version_q}
BIN={bin_q}
WEB={web_q}
NEW_BIN={newbin_q}
NEW_STATIC={newstatic_q}
BACKUP={backup_q}
SERVICE={service_q}
PORT={port}
JOB_DIR={jobdir_q}
RESULT="$JOB_DIR/$ID.result"
LOG="$JOB_DIR/$ID.log"
exec >>"$LOG" 2>&1
phase() {{
  printf 'phase=%s\nmessage=%s\nok=%s\nat=%s\n' "$1" "$2" "$3" "$(date +%s)" > "$RESULT.tmp"
  mv -f "$RESULT.tmp" "$RESULT"
}}
fail() {{
  phase failed "$1" 0
  rm -f "$JOB_DIR/../install.lock"
  exit 1
}}
restart_and_wait() {{
  systemctl restart "$SERVICE" || return 1
  expected="$1"
  i=0
  while [ "$i" -lt 60 ]; do
    sleep 1
    body="$(curl -ks --max-time 3 "https://127.0.0.1:$PORT/api/version" 2>/dev/null || true)"
    started="$(printf '%s' "$body" | sed -n 's/.*"started_at":\([0-9]*\).*/\1/p')"
    version="$(printf '%s' "$body" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p')"
    if [ -n "$started" ] && [ "$started" != "$OLD_STARTED" ] && [ "$version" = "$expected" ]; then
      return 0
    fi
    i=$((i+1))
  done
  return 1
}}
OLD_STARTED="$(curl -ks --max-time 4 "https://127.0.0.1:$PORT/api/version" 2>/dev/null | sed -n 's/.*"started_at":\([0-9]*\).*/\1/p' || true)"
if [ "$ACTION" = "rollback" ]; then
  phase applying "正在还原上一版本" ""
  [ -x "$BACKUP/ostium-webserver" ] || fail "没有可回滚的二进制"
  cp -a "$BACKUP/ostium-webserver" "$BIN.next" || fail "写入回滚二进制失败"
  chmod 755 "$BIN.next"
  mv -f "$BIN.next" "$BIN"
  rm -rf "$WEB.next"
  cp -a "$BACKUP/static" "$WEB.next" || fail "写入回滚前端失败"
  rm -rf "$WEB.previous"
  mv "$WEB" "$WEB.previous"
  mv "$WEB.next" "$WEB"
  phase restarting "正在重启并检查旧版本" ""
  restart_and_wait "$VERSION" || fail "回滚后探活失败，需人工检查"
  rm -rf "$WEB.previous"
  phase success "已回滚到 $VERSION" 1
  rm -f "$JOB_DIR/../install.lock"
  exit 0
fi
phase applying "正在替换二进制与前端" ""
mkdir -p "$BACKUP"
rm -rf "$BACKUP/static"
cp -a "$BIN" "$BACKUP/ostium-webserver" || fail "备份当前二进制失败"
cp -a "$WEB" "$BACKUP/static" || fail "备份当前前端失败"
printf '%s' "$(cat "$JOB_DIR/$ID.from_version" 2>/dev/null || true)" > "$BACKUP/version"
printf '%s' "$VERSION" > "$BACKUP/to_version"
[ -f "$NEW_BIN" ] || fail "新二进制不存在"
cp "$NEW_BIN" "$BIN.next" || fail "写入新二进制失败"
chmod 755 "$BIN.next"
mv -f "$BIN.next" "$BIN"
rm -rf "$WEB.next"
cp -a "$NEW_STATIC" "$WEB.next" || fail "写入新前端失败"
rm -rf "$WEB.previous"
mv "$WEB" "$WEB.previous"
mv "$WEB.next" "$WEB"
phase restarting "正在重启并检查新版本" ""
if restart_and_wait "$VERSION"; then
  rm -rf "$WEB.previous"
  phase success "已更新到 $VERSION" 1
  rm -f "$JOB_DIR/../install.lock"
  exit 0
fi
phase rollback "新版本探活失败，自动回滚" 0
cp -a "$BACKUP/ostium-webserver" "$BIN.next" || fail "回滚二进制失败"
chmod 755 "$BIN.next"
mv -f "$BIN.next" "$BIN"
rm -rf "$WEB.next"
cp -a "$BACKUP/static" "$WEB.next" || fail "回滚前端失败"
rm -rf "$WEB.previous"
mv "$WEB" "$WEB.previous"
mv "$WEB.next" "$WEB"
systemctl restart "$SERVICE" || true
phase failed "更新失败，已回退旧版本" 0
rm -f "$JOB_DIR/../install.lock"
exit 1
"#,
        id_q = sh_quote(id),
        action_q = sh_quote(action),
        version_q = sh_quote(version),
        bin_q = sh_quote(&bin.to_string_lossy()),
        web_q = sh_quote(&c.web_root.to_string_lossy()),
        newbin_q = sh_quote(&new_bin.to_string_lossy()),
        newstatic_q = sh_quote(&new_static.to_string_lossy()),
        backup_q = sh_quote(&backup.to_string_lossy()),
        service_q = sh_quote(&c.service),
        port = c.web_port,
        jobdir_q = sh_quote(&job_dir.to_string_lossy()),
    );
    fs::write(&script, body).map_err(|e| format!("写入更新脚本失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script, fs::Permissions::from_mode(0o700));
    }
    Ok(script)
}

fn spawn_script(script: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        // 必须脱离 ostium.service 的 cgroup：脚本里会 systemctl restart 自己所属的服务，
        // 只 setsid 仍留在同一 cgroup，restart 时会被同时杀掉，探活与回滚逻辑不会执行。
        let id = script
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "更新脚本文件名不合法".to_string())?;
        let unit = format!("ostium-update-{id}");
        let out = std::process::Command::new("systemd-run")
            .args([
                "--unit",
                &unit,
                "--collect",
                "--property=Type=oneshot",
                "--property=StandardOutput=null",
                "--property=StandardError=null",
                "/bin/sh",
            ])
            .arg(script)
            .output()
            .map_err(|e| format!("启动更新单元失败：{e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if detail.is_empty() {
            Err(format!("启动更新单元失败：systemd-run 退出码 {}", out.status))
        } else {
            Err(format!("启动更新单元失败：{detail}"))
        }
    }
    #[cfg(not(unix))]
    {
        let _ = script;
        Err("自更新只在 Linux 设备上可用".into())
    }
}

fn stage_paths(id: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = update_dir().join("staging").join(id);
    (base.clone(), base.join("ostium-webserver"), base.join("static.zip"))
}

async fn prepare_install(id: &str, version: &str, manifest: &UpdateManifest) -> Result<(), String> {
    let target = manifest
        .targets
        .iter()
        .find(|t| t.arch == arch_name())
        .ok_or_else(|| format!("清单没有 {} 产物", arch_name()))?;
    let (base, bin, zip) = stage_paths(id);
    fs::create_dir_all(&base).map_err(|e| format!("创建暂存目录失败：{e}"))?;
    update_job_phase(id, "downloading", "正在下载二进制");
    download_to(&target.binary.url, &bin).await?;
    let got = sha256_file(&bin)?;
    if !got.eq_ignore_ascii_case(&target.binary.sha256) {
        return Err(format!("二进制 sha256 不符：期望 {}，实际 {got}", target.binary.sha256));
    }
    update_job_phase(id, "downloading", "正在下载前端");
    download_to(&target.static_zip.url, &zip).await?;
    let got = sha256_file(&zip)?;
    if !got.eq_ignore_ascii_case(&target.static_zip.sha256) {
        return Err(format!("前端 sha256 不符：期望 {}，实际 {got}", target.static_zip.sha256));
    }
    update_job_phase(id, "verifying", "校验通过");
    let web_dir = base.join("web");
    fs::create_dir_all(&web_dir).map_err(|e| format!("创建解包目录失败：{e}"))?;
    let out = Command::new("unzip")
        .args(["-q", "-o"])
        .arg(&zip)
        .arg("-d")
        .arg(&web_dir)
        .output()
        .await
        .map_err(|e| format!("运行 unzip 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!("解包前端失败：{}", String::from_utf8_lossy(&out.stderr)));
    }
    let unpacked = web_dir.join("static");
    if !unpacked.is_dir() {
        return Err("前端包里没有 static/ 目录".into());
    }
    let job_dir = jobs_dir();
    fs::write(job_dir.join(format!("{id}.from_version")), VERSION).map_err(|e| e.to_string())?;
    let script = write_update_script(id, "install", version, &bin, &unpacked)?;
    update_job_phase(id, "applying", "正在应用更新");
    spawn_script(&script)
}

async fn prepare_rollback(id: &str, version: &str) -> Result<(), String> {
    let script = write_update_script(id, "rollback", version, Path::new(""), Path::new(""))?;
    update_job_phase(id, "applying", "正在回滚");
    spawn_script(&script)
}

// ---------------------------------------------------------------- handlers

#[utoipa::path(
    get,
    path = "/update/status",
    tag = "System Update",
    operation_id = "get_update_status",
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn get_update_status() -> LandscapeApiResult<UpdateStatus> {
    let state = read_state();
    let (supported, reason) = install_support();
    let latest = state.last_known.clone().map(|mut s| {
        s.update_available = is_newer(&s.version, VERSION);
        s
    });
    LandscapeApiResp::success(UpdateStatus {
        current_version: VERSION.into(),
        git: option_env!("LANDSCAPE_GIT_SHA").unwrap_or("unknown").into(),
        channel: state.channel,
        notify: state.notify,
        last_check_at: state.last_check_at,
        latest,
        last_error: state.last_error,
        install_supported: supported,
        install_reason: reason,
        rollback: rollback_info(),
        pending_job: pending_job(),
    })
}

#[utoipa::path(
    post,
    path = "/update/check",
    tag = "System Update",
    operation_id = "check_update",
    request_body = CheckReq,
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn check_update(Json(req): Json<CheckReq>) -> LandscapeApiResult<CheckResp> {
    let mut state = read_state();
    let channel = req.channel.unwrap_or_else(|| state.channel.clone());
    if channel != "stable" && channel != "beta" {
        return Err(LandscapeApiError::Update("更新通道不合法".into()));
    }
    state.channel = channel.clone();
    let fresh =
        state.last_check_at.map(|t| now().saturating_sub(t) < CHECK_TTL_SECS).unwrap_or(false);
    if !req.refresh
        && fresh
        && let Some(latest) = state.last_known.clone()
        && latest.channel == channel
    {
        return LandscapeApiResp::success(CheckResp {
            current_version: VERSION.into(),
            channel,
            checked_at: state.last_check_at.unwrap_or(now()),
            update_available: is_newer(&latest.version, VERSION),
            latest: Some(latest),
            from_cache: true,
            error: None,
        });
    }
    match fetch_latest_manifest(&channel).await {
        Ok((rel, manifest)) => {
            let latest = summary(&manifest, VERSION, rel.prerelease);
            state.last_check_at = Some(now());
            state.last_known = Some(latest.clone());
            state.last_error = None;
            if let Err(e) = write_state(&state) {
                tracing::warn!("保存更新状态失败：{e}");
            }
            LandscapeApiResp::success(CheckResp {
                current_version: VERSION.into(),
                channel,
                checked_at: now(),
                update_available: latest.update_available,
                latest: Some(latest),
                from_cache: false,
                error: None,
            })
        }
        Err(e) => {
            state.last_error = Some(e.clone());
            let _ = write_state(&state);
            Err(LandscapeApiError::Update(e))
        }
    }
}

#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionsQuery {
    pub channel: Option<String>,
}

#[utoipa::path(
    get,
    path = "/update/versions",
    tag = "System Update",
    operation_id = "list_update_versions",
    params(("channel" = Option<String>, Query, description = "stable 或 beta")),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn list_update_versions(
    ApiQuery(q): ApiQuery<VersionsQuery>,
) -> LandscapeApiResult<Vec<UpdateSummary>> {
    let channel = q.channel.unwrap_or_else(|| read_state().channel);
    if channel != "stable" && channel != "beta" {
        return Err(LandscapeApiError::Update("更新通道不合法".into()));
    }
    let releases = fetch_release_list(&channel).await.map_err(LandscapeApiError::Update)?;
    let mut out = Vec::new();
    for r in releases {
        let has_manifest =
            r.manifest_url.is_some() || std::env::var("OSTIUM_UPDATE_MANIFEST_URL").is_ok();
        out.push(UpdateSummary {
            version: normalize_version(&r.tag),
            tag: r.tag,
            channel: if r.prerelease { "beta" } else { "stable" }.into(),
            published_at: r.published_at,
            notes: r.body,
            prerelease: r.prerelease,
            has_manifest,
            update_available: false,
        });
    }
    if out.is_empty() {
        return Err(LandscapeApiError::Update(format!("上游没有 {channel} 通道的发布")));
    }
    LandscapeApiResp::success(out)
}

#[utoipa::path(
    post,
    path = "/update/install",
    tag = "System Update",
    operation_id = "install_update",
    request_body = InstallReq,
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn install_update(Json(req): Json<InstallReq>) -> LandscapeApiResult<JobState> {
    let (supported, reason) = install_support();
    if !supported {
        return Err(LandscapeApiError::UpdateUnsupported(
            reason.unwrap_or_else(|| "当前环境不支持自更新".into()),
        ));
    }
    if let Some(id) = pending_job() {
        return Err(LandscapeApiError::UpdateConflict(format!("已有更新任务正在进行：{id}")));
    }
    let state = read_state();
    let channel = req.channel.unwrap_or(state.channel);
    if channel != "stable" && channel != "beta" {
        return Err(LandscapeApiError::Update("更新通道不合法".into()));
    }
    let manifest = match req.version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => {
            if !valid_version(v) {
                return Err(LandscapeApiError::Update("指定版本号不合法".into()));
            }
            fetch_manifest_for_tag(v).await.map_err(LandscapeApiError::Update)?
        }
        None => fetch_latest_manifest(&channel).await.map_err(LandscapeApiError::Update)?.1,
    };
    let target_version = manifest.version.clone();
    if !is_newer(&target_version, VERSION) && req.version.is_none() {
        return Err(LandscapeApiError::Update(format!("当前已是最新版本 {VERSION}")));
    }
    ensure_dirs().map_err(|e| LandscapeApiError::Update(e.to_string()))?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let job = JobState {
        id: id.clone(),
        action: "install".into(),
        version: Some(target_version.clone()),
        phase: "queued".into(),
        message: "已创建更新任务".into(),
        ok: None,
        started_at: now(),
        updated_at: now(),
        log_tail: None,
    };
    write_job(&job).map_err(LandscapeApiError::Update)?;
    fs::write(update_dir().join("install.lock"), &id)
        .map_err(|e| LandscapeApiError::Update(e.to_string()))?;
    let job_id = id.clone();
    let manifest = manifest.clone();
    tokio::spawn(async move {
        if let Err(e) = prepare_install(&job_id, &target_version, &manifest).await {
            update_job_phase(&job_id, "failed", &e);
            let _ = fs::remove_file(update_dir().join("install.lock"));
        }
    });
    LandscapeApiResp::success(job)
}

#[utoipa::path(
    post,
    path = "/update/rollback",
    tag = "System Update",
    operation_id = "rollback_update",
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn rollback_update() -> LandscapeApiResult<JobState> {
    let (supported, reason) = install_support();
    if !supported {
        return Err(LandscapeApiError::UpdateUnsupported(
            reason.unwrap_or_else(|| "当前环境不支持自更新".into()),
        ));
    }
    if let Some(id) = pending_job() {
        return Err(LandscapeApiError::UpdateConflict(format!("已有更新任务正在进行：{id}")));
    }
    let info =
        rollback_info().ok_or_else(|| LandscapeApiError::Update("没有可回滚的上一版本".into()))?;
    ensure_dirs().map_err(|e| LandscapeApiError::Update(e.to_string()))?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let job = JobState {
        id: id.clone(),
        action: "rollback".into(),
        version: Some(info.version.clone()),
        phase: "queued".into(),
        message: "已创建回滚任务".into(),
        ok: None,
        started_at: now(),
        updated_at: now(),
        log_tail: None,
    };
    write_job(&job).map_err(LandscapeApiError::Update)?;
    fs::write(update_dir().join("install.lock"), &id)
        .map_err(|e| LandscapeApiError::Update(e.to_string()))?;
    let job_id = id.clone();
    let version = info.version;
    tokio::spawn(async move {
        if let Err(e) = prepare_rollback(&job_id, &version).await {
            update_job_phase(&job_id, "failed", &e);
            let _ = fs::remove_file(update_dir().join("install.lock"));
        }
    });
    LandscapeApiResp::success(job)
}

#[utoipa::path(
    get,
    path = "/update/job",
    tag = "System Update",
    operation_id = "get_update_job",
    params(("id" = String, Query, description = "任务编号")),
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn get_update_job(ApiQuery(q): ApiQuery<JobReq>) -> LandscapeApiResult<JobState> {
    let job = read_job(&q.id).map_err(LandscapeApiError::Update)?;
    LandscapeApiResp::success(job)
}

#[utoipa::path(
    post,
    path = "/update/settings",
    tag = "System Update",
    operation_id = "update_settings",
    request_body = SettingsReq,
    responses((status = 200, description = "Success", body = inline(serde_json::Value)))
    )]
pub async fn update_settings(Json(req): Json<SettingsReq>) -> LandscapeApiResult<UpdateState> {
    let mut state = read_state();
    if let Some(ch) = req.channel {
        if ch != "stable" && ch != "beta" {
            return Err(LandscapeApiError::Update("更新通道不合法".into()));
        }
        state.channel = ch;
    }
    if let Some(n) = req.notify {
        state.notify = n;
    }
    write_state(&state).map_err(LandscapeApiError::Update)?;
    LandscapeApiResp::success(state)
}

pub fn get_update_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_update_status))
        .routes(routes!(check_update))
        .routes(routes!(list_update_versions))
        .routes(routes!(install_update))
        .routes(routes!(rollback_update))
        .routes(routes!(get_update_job))
        .routes(routes!(update_settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = include_str!("update.rs");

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

    fn sample() -> UpdateManifest {
        UpdateManifest {
            schema: 1,
            tag: "v26.2.0".into(),
            version: "26.2.0".into(),
            channel: "stable".into(),
            published_at: "2026-12-16T10:00:00Z".into(),
            notes: None,
            targets: vec![UpdateTarget {
                arch: "x86_64".into(),
                binary: UpdateAsset {
                    name: "ostium-webserver-x86_64".into(),
                    url: "https://example.com/bin".into(),
                    size: 1,
                    sha256: "a".repeat(64),
                },
                static_zip: UpdateAsset {
                    name: "static.zip".into(),
                    url: "https://example.com/static.zip".into(),
                    size: 1,
                    sha256: "b".repeat(64),
                },
            }],
            signature: None,
        }
    }

    /// AGENTS §11 硬句 R-65d0ec8a：更新源固定 github.com/yunyu697/ostium；
    /// stable 取 latest 正式版，beta 取 prerelease，清单资产只认 ostium-update.json。
    #[test]
    fn release_list_uses_fixed_github_repo_and_filters_stable_beta() {
        assert_eq!(REPO, "yunyu697/ostium");
        assert_eq!(MANIFEST_ASSET, "ostium-update.json");
        assert_eq!(
            release_list_url("stable"),
            "https://api.github.com/repos/yunyu697/ostium/releases/latest"
        );
        assert_eq!(
            release_list_url("beta"),
            "https://api.github.com/repos/yunyu697/ostium/releases?per_page=30"
        );

        let payload = serde_json::json!([
            {
                "tag_name": "v26.2.0",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-01-01T00:00:00Z",
                "body": "stable notes",
                "assets": [
                    {"name": "other", "browser_download_url": "https://example.com/other"},
                    {"name": "ostium-update.json", "browser_download_url": "https://example.com/v26.2.0/ostium-update.json"}
                ]
            },
            {"tag_name": "v26.3.0-beta1", "draft": false, "prerelease": true, "published_at": "2026-02-01T00:00:00Z", "assets": []},
            {"tag_name": "v26.4.0", "draft": true, "prerelease": false, "assets": []},
            {"tag_name": "", "draft": false, "prerelease": false, "assets": []}
        ]);
        let stable = parse_release_list("stable", payload.clone()).unwrap();
        assert_eq!(stable.len(), 1);
        assert_eq!(stable[0].tag, "v26.2.0");
        assert!(!stable[0].prerelease);
        assert_eq!(stable[0].body.as_deref(), Some("stable notes"));
        assert_eq!(
            stable[0].manifest_url.as_deref(),
            Some("https://example.com/v26.2.0/ostium-update.json")
        );

        let beta = parse_release_list("beta", payload).unwrap();
        assert_eq!(beta.len(), 1);
        assert_eq!(beta[0].tag, "v26.3.0-beta1");
        assert!(beta[0].prerelease);

        // latest 接口返回的是单个对象而不是数组。
        let single = serde_json::json!({
            "tag_name": "v26.2.0",
            "draft": false,
            "prerelease": false,
            "assets": []
        });
        assert_eq!(parse_release_list("stable", single).unwrap().len(), 1);
        let err =
            parse_release_list("stable", serde_json::json!({"message": "API rate limit exceeded"}))
                .unwrap_err();
        assert!(err.contains("API rate limit exceeded"), "{err}");

        // 拉列表必须走 release_list_url，不另拼地址。
        assert_order(
            function_body("fetch_release_list"),
            &["curl_text(&release_list_url(channel), 30)", "parse_release_list(channel, value)"],
        );
    }

    #[test]
    fn version_order_handles_prerelease() {
        assert!(is_newer("26.2.0", "26.1.0"));
        assert!(is_newer("26.2.0-beta1", "26.1.0"));
        assert!(!is_newer("26.1.0", "26.1.0"));
        assert!(!is_newer("26.2.0-beta1", "26.2.0"));
    }

    #[test]
    fn manifest_rejects_bad_sha_and_unknown_arch() {
        let mut m = sample();
        m.targets[0].binary.sha256 = "xyz".into();
        assert!(verify_manifest(&m).is_err());
        let mut m = sample();
        m.targets[0].arch = "mips".into();
        if arch_name() != "mips" {
            assert!(verify_manifest(&m).is_err());
        }
    }

    #[test]
    fn signing_payload_is_stable() {
        let m = sample();
        assert!(signing_payload(&m).starts_with("v1\nv26.2.0\n26.2.0\nstable\n"));
    }

    #[test]
    fn shell_quote_escapes_single_quote() {
        assert_eq!(sh_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn signature_matches_release_script_payload() {
        if arch_name() != "x86_64" {
            return;
        }
        let mut m = sample();
        m.published_at = "2026-12-16T00:00:00Z".into();
        m.targets[0].binary.sha256 = "a".repeat(64);
        m.targets[0].binary.name = "ostium-webserver-x86_64".into();
        m.targets[0].static_zip.sha256 = "b".repeat(64);
        m.signature = Some(
            "AzHurK4gMj5V1ZUwZo6tbjE1xf4nAUKLUk5NqwbLgc6ISYmNjxX6MvIxMKXkLYbv4nWCysdvwYfwqdPJ0JXvBQ=="
                .into(),
        );
        assert!(verify_manifest(&m).is_ok());
        m.targets[0].binary.sha256 = "c".repeat(64);
        assert!(verify_manifest(&m).is_err());
    }

    /// AGENTS §11 硬句 R-b898c269：更新/回滚脚本按「写 .next → 校验/赋权 → 原子 mv 到位 → 旧槽位换出」顺序替换。
    #[test]
    fn update_script_replaces_two_slots_atomically_in_order() {
        let body = function_body("write_update_script");
        let manual_start =
            body.find("if [ \"$ACTION\" = \"rollback\" ]; then").expect("manual rollback branch");
        let apply_start =
            body.find("phase applying \"正在替换二进制与前端\"").expect("apply branch");
        let restart_start =
            body.find("phase restarting \"正在重启并检查新版本\"").expect("restart phase");
        let rollback_start =
            body.find("phase rollback \"新版本探活失败，自动回滚\"").expect("auto rollback branch");

        let manual = &body[manual_start..apply_start];
        assert_order(
            manual,
            &[
                "cp -a \"$BACKUP/ostium-webserver\" \"$BIN.next\" || fail \"写入回滚二进制失败\"",
                "chmod 755 \"$BIN.next\"",
                "mv -f \"$BIN.next\" \"$BIN\"",
                "rm -rf \"$WEB.next\"",
                "cp -a \"$BACKUP/static\" \"$WEB.next\" || fail \"写入回滚前端失败\"",
                "rm -rf \"$WEB.previous\"",
                "mv \"$WEB\" \"$WEB.previous\"",
                "mv \"$WEB.next\" \"$WEB\"",
            ],
        );

        let apply = &body[apply_start..restart_start];
        assert_order(
            apply,
            &[
                "cp -a \"$BIN\" \"$BACKUP/ostium-webserver\" || fail \"备份当前二进制失败\"",
                "cp -a \"$WEB\" \"$BACKUP/static\" || fail \"备份当前前端失败\"",
                "cp \"$NEW_BIN\" \"$BIN.next\" || fail \"写入新二进制失败\"",
                "chmod 755 \"$BIN.next\"",
                "mv -f \"$BIN.next\" \"$BIN\"",
                "rm -rf \"$WEB.next\"",
                "cp -a \"$NEW_STATIC\" \"$WEB.next\" || fail \"写入新前端失败\"",
                "rm -rf \"$WEB.previous\"",
                "mv \"$WEB\" \"$WEB.previous\"",
                "mv \"$WEB.next\" \"$WEB\"",
            ],
        );

        let auto_rollback = &body[rollback_start..];
        assert_order(
            auto_rollback,
            &[
                "cp -a \"$BACKUP/ostium-webserver\" \"$BIN.next\" || fail \"回滚二进制失败\"",
                "chmod 755 \"$BIN.next\"",
                "mv -f \"$BIN.next\" \"$BIN\"",
                "rm -rf \"$WEB.next\"",
                "cp -a \"$BACKUP/static\" \"$WEB.next\" || fail \"回滚前端失败\"",
                "rm -rf \"$WEB.previous\"",
                "mv \"$WEB\" \"$WEB.previous\"",
                "mv \"$WEB.next\" \"$WEB\"",
            ],
        );
    }
    /// AGENTS §11 硬句 R-971197c9：更新脚本必须由独立 systemd transient unit 承载，
    /// 失败回退不能落回 setsid（仍留在 ostium.service cgroup），且所有失败出口都要清 install.lock。
    #[test]
    fn update_script_uses_transient_unit_and_clears_lock_on_failure() {
        let spawn = function_body("spawn_script");
        for needle in [
            "Command::new(\"systemd-run\")",
            "\"--unit\"",
            "\"--collect\"",
            "\"--property=Type=oneshot\"",
            "\"--property=StandardOutput=null\"",
            "\"--property=StandardError=null\"",
            "\"/bin/sh\"",
        ] {
            assert!(spawn.contains(needle), "spawn_script missing {needle}");
        }
        assert!(!spawn.contains("Command::new(\"setsid\")"), "不得回退 setsid 留在原 cgroup");
        assert!(!spawn.contains("cmd.spawn()"));
        assert!(!spawn.contains("Stdio::null()"));

        let body = function_body("write_update_script");
        assert!(body.contains(
            "fail() {{\n  phase failed \"$1\" 0\n  rm -f \"$JOB_DIR/../install.lock\"\n  exit 1\n}}"
        ));
        assert!(
            body.contains("restart_and_wait \"$VERSION\" || fail \"回滚后探活失败，需人工检查\"")
        );
        assert!(!body.contains("phase failed \"回滚后探活失败，需人工检查\" 0"));
        let fail_start = body
            .find("phase failed \"更新失败，已回退旧版本\" 0")
            .expect("auto rollback failed phase");
        let fail_tail = &body[fail_start..];
        let lock_at = fail_tail
            .find("rm -f \"$JOB_DIR/../install.lock\"")
            .expect("auto rollback failure must clear install.lock");
        let exit_at = fail_tail.find("exit 1").expect("auto rollback failure exit");
        assert!(lock_at < exit_at, "auto rollback failure must clear lock before exit");
    }
}
