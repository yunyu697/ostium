//! 双机 HA（keepalived / VRRP）。
//!
//! 这一层只接管一层：虚拟 IP 的漂移。配置同步、会话同步、eBPF/Flow 状态同步都不做，
//! 边界写在 `docs/design/ha-2026-12-26.md`。
//!
//! 为什么要自己写一个 unit：发行版的 `keepalived.service` 只读 `/etc/keepalived/keepalived.conf`，
//! 而那个文件是用户的地盘（他可能已经有一条自己写的实例）。改成「托管片段
//! `/etc/keepalived/ostium.conf` + 自己的 `ostium-keepalived.service`（`-f` 指向片段）」，
//! 两块都不碰用户已有的配置；系统自带服务正在跑时直接拒绝，避免两条实例抢同一个 `vrid`。
//!
//! 界面上每个字段都要能从系统读到：服务状态读 `systemctl is-active`，VIP 是否在本机读
//! `ip -j addr`，角色读本机 unit 的 journal。读不到就是 `unknown`，不拿配置猜。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::args::LAND_HOME_PATH;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::apps::runtime::run_timeout;
use crate::error::{LandscapeApiError, LandscapeApiResult};
use crate::{LandscapeApp, api::LandscapeApiResp};

const CONFIG_FILE: &str = "ha.json";
const EVENTS_FILE: &str = "ha_events.json";
const UNIT_NAME: &str = "ostium-keepalived.service";
const UNIT_PATH: &str = "/etc/systemd/system/ostium-keepalived.service";
const FRAGMENT_PATH: &str = "/etc/keepalived/ostium.conf";
const DISTRO_UNIT: &str = "keepalived.service";
const KEEPALIVED_BIN: &str = "/usr/sbin/keepalived";

const MIN_VRID: u8 = 1;
const MAX_VRID: u8 = 255;
const MIN_PRIORITY: u8 = 1;
const MAX_PRIORITY: u8 = 254;
const MIN_ADVERT_SECS: u8 = 1;
const MAX_ADVERT_SECS: u8 = 10;
const DEFAULT_ADVERT_SECS: u8 = 1;
const MAX_AUTH_LEN: usize = 8;
const MAX_IFACE_NAME: usize = 15;
const MAX_EVENTS: usize = 100;
const VIEW_EVENTS: usize = 5;
const VIP_HOLD_WAIT_MS: u64 = 3200;

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HaConfig {
    pub ha: Option<HaCluster>,
}

/// 落盘形态：`vip` 存 `地址/前缀` 字符串，读的时候再校验，避免 serde 拒绝时吐英文措辞。
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct HaCluster {
    pub interface: String,
    /// `a.b.c.d/len`。
    pub vip: String,
    pub vrid: u8,
    pub priority: u8,
    pub auth_pass: String,
    pub advert_int_secs: u8,
    pub created_at: u64,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct HaCreateInput {
    pub interface: String,
    pub vip: String,
    pub vrid: u8,
    pub priority: u8,
    /// VRRP v2 的 AH 认证头只有 8 字节，超过一律拒绝，不静默截断。
    pub auth_pass: String,
    /// 留空用默认 1 秒。
    pub advert_int_secs: Option<u8>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct HaEventView {
    pub seq: u64,
    pub at: u64,
    pub kind: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct HaEvent {
    seq: u64,
    at: u64,
    kind: String,
    detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct HaEvents {
    events: Vec<HaEvent>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct HaView {
    pub interface: String,
    pub vip: String,
    pub vrid: u8,
    pub priority: u8,
    pub advert_int_secs: u8,
    /// 永远打码，真实口令不出服务端。
    pub auth_pass_masked: String,
    pub created_at: u64,
    /// `active` / `inactive` / `failed` / `unknown`，取自 `systemctl is-active`。
    pub service_state: String,
    /// `master`（持有 VIP）/ `backup`（在跑但没持 VIP）/ `fault` / `unknown`。
    pub role: String,
    /// VIP 现在是否真在本机：读 `ip -j addr`，不是从配置推断。
    pub vip_held: bool,
    /// `observed`（journal 里出现过「降为 BACKUP」，说明收到别的节点的通告）/ `unobserved` / `unknown`。
    pub peer: String,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct HaSnapshot {
    pub ha: Option<HaView>,
    pub supported: bool,
    pub unsupported_reason: Option<String>,
    /// 漂移接口候选：以太网口与桥，按名字排序。
    pub iface_candidates: Vec<String>,
    pub keepalived_version: Option<String>,
    pub min_vrid: u8,
    pub max_vrid: u8,
    pub min_priority: u8,
    pub max_priority: u8,
    pub min_advert_secs: u8,
    pub max_advert_secs: u8,
    pub max_auth_len: u8,
    pub default_advert_secs: u8,
    pub unit_name: String,
    pub fragment_path: String,
    pub events: Vec<HaEventView>,
}

fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(CONFIG_FILE)
}

fn events_path() -> PathBuf {
    LAND_HOME_PATH.join(EVENTS_FILE)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_config() -> HaConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_private(path: &Path, body: &str) -> Result<(), String> {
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

fn write_config(config: &HaConfig) -> Result<(), String> {
    let body = serde_json::to_string_pretty(config).map_err(|e| format!("序列化失败：{e}"))?;
    write_private(&config_path(), &body)
}

fn load_events() -> HaEvents {
    fs::read_to_string(events_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn push_event(kind: &str, detail: impl Into<String>) {
    let mut store = load_events();
    let seq = store.events.iter().map(|e| e.seq).max().unwrap_or(0) + 1;
    store.events.push(HaEvent {
        seq,
        at: now_secs(),
        kind: kind.to_string(),
        detail: detail.into(),
    });
    if store.events.len() > MAX_EVENTS {
        let drop = store.events.len() - MAX_EVENTS;
        store.events.drain(0..drop);
    }
    if let Ok(body) = serde_json::to_string_pretty(&store)
        && let Err(error) = write_private(&events_path(), &body)
    {
        tracing::warn!("failed to persist ha event: {error}");
    }
}

fn view_events() -> Vec<HaEventView> {
    let mut events: Vec<HaEventView> = load_events()
        .events
        .into_iter()
        .map(|e| HaEventView {
            seq: e.seq,
            at: e.at,
            kind: e.kind,
            detail: e.detail,
        })
        .collect();
    if events.len() > VIEW_EVENTS {
        events = events.split_off(events.len() - VIEW_EVENTS);
    }
    events.reverse();
    events
}

fn valid_iface_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IFACE_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn parse_vip(raw: &str) -> Result<(String, String, u8), String> {
    let trimmed = raw.trim();
    let (addr_part, prefix_part) = trimmed
        .split_once('/')
        .ok_or_else(|| "VIP 要写成「地址/前缀」，例如 192.168.5.100/24".to_string())?;
    let octets: Vec<&str> = addr_part.split('.').collect();
    if octets.len() != 4 {
        return Err("VIP 必须是 IPv4 地址".to_string());
    }
    let mut addr = [0u8; 4];
    for (i, part) in octets.iter().enumerate() {
        if part.is_empty() || part.len() > 3 || !part.chars().all(|c| c.is_ascii_digit()) {
            return Err("VIP 必须是 IPv4 地址".to_string());
        }
        addr[i] = part.parse::<u8>().map_err(|_| "VIP 的每一段都在 0–255 之间".to_string())?;
    }
    let prefix: u8 =
        prefix_part.trim().parse().map_err(|_| "VIP 前缀必须是 8–30 之间的数字".to_string())?;
    if !(8..=30).contains(&prefix) {
        return Err("VIP 前缀必须是 8–30 之间的数字".to_string());
    }
    // 保留段与组播段不能当 VIP：漂过去也没人能连。
    let reserved = matches!(addr[0], 0 | 127) || addr[0] >= 224;
    if reserved {
        return Err("VIP 不能落在保留段或组播段（0/8、127/8、224/4、240/4）".to_string());
    }
    // 网络地址与广播地址也不能当 VIP：主机位全 0 / 全 1 的地址写进 virtual_ipaddress，
    // 对端只当它是网段标记，漂过去谁都不认。
    let ip = u32::from_be_bytes(addr);
    let mask = u32::MAX << (32 - prefix as u32);
    if ip & mask == ip {
        return Err("VIP 不能是网络地址（主机位全 0）".to_string());
    }
    if ip | mask == u32::MAX {
        return Err("VIP 不能是广播地址（主机位全 1）".to_string());
    }
    let normalized = format!("{}.{}.{}.{}/{}", addr[0], addr[1], addr[2], addr[3], prefix);
    Ok((normalized, format!("{}.{}.{}.{}", addr[0], addr[1], addr[2], addr[3]), prefix))
}

fn validate_input(input: &HaCreateInput) -> Result<HaCluster, String> {
    if !valid_iface_name(input.interface.trim()) {
        return Err("漂移接口名不合法（1–15 位字母、数字、下划线、短横线、点）".to_string());
    }
    let (vip, _addr, _prefix) = parse_vip(&input.vip)?;
    if !(MIN_VRID..=MAX_VRID).contains(&input.vrid) {
        return Err("VRID 必须在 1–255 之间".to_string());
    }
    if !(MIN_PRIORITY..=MAX_PRIORITY).contains(&input.priority) {
        return Err("优先级必须在 1–254 之间".to_string());
    }
    let auth = input.auth_pass.trim().to_string();
    if auth.is_empty() || auth.len() > MAX_AUTH_LEN {
        return Err(format!("认证口令必须是 1–{MAX_AUTH_LEN} 位（VRRP v2 的认证头就是 8 字节）"));
    }
    if !auth.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("认证口令只允许字母与数字".to_string());
    }
    let advert = input.advert_int_secs.unwrap_or(DEFAULT_ADVERT_SECS);
    if !(MIN_ADVERT_SECS..=MAX_ADVERT_SECS).contains(&advert) {
        return Err(format!("通告间隔必须在 {MIN_ADVERT_SECS}–{MAX_ADVERT_SECS} 秒之间"));
    }
    Ok(HaCluster {
        interface: input.interface.trim().to_string(),
        vip,
        vrid: input.vrid,
        priority: input.priority,
        auth_pass: auth,
        advert_int_secs: advert,
        created_at: 0,
    })
}

fn render_fragment(cluster: &HaCluster) -> String {
    // 两台都用 BACKUP 起步：让 VRRP 按优先级选举，避免两边都声明 MASTER 时打起来。
    format!(
        "# 由 Ostium 生成，改动会在下次保存时被覆盖\n\
         vrrp_instance OSTIUM {{\n\
         \x20   state BACKUP\n\
         \x20   interface {iface}\n\
         \x20   virtual_router_id {vrid}\n\
         \x20   priority {priority}\n\
         \x20   advert_int {advert}\n\
         \x20   authentication {{\n\
         \x20       auth_type PASS\n\
         \x20       auth_pass {auth}\n\
         \x20   }}\n\
         \x20   virtual_ipaddress {{\n\
         \x20       {vip} dev {iface}\n\
         \x20   }}\n\
         }}\n",
        iface = cluster.interface,
        vrid = cluster.vrid,
        priority = cluster.priority,
        advert = cluster.advert_int_secs,
        auth = cluster.auth_pass,
        vip = cluster.vip,
    )
}

fn render_unit() -> String {
    format!(
        "[Unit]\n\
         Description=Ostium 双机 HA（keepalived VRRP）\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStartPre={bin} -t -f {fragment}\n\
         ExecStart={bin} -f {fragment} --vrrp -n --log-console\n\
         ExecReload=/bin/kill -HUP $MAINPID\n\
         Restart=on-failure\n\
         RestartSec=5s\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        bin = KEEPALIVED_BIN,
        fragment = FRAGMENT_PATH,
    )
}

/// journal 里最后一条状态迁移；读不到返回 `None`，不猜。
/// keepalived 自己的措辞并不统一：MASTER/BACKUP 是 `Entering MASTER STATE`，
/// FAULT 是 `entering FAULT state (interface … down)`——大小写混用，一律按小写比对。
fn role_from_journal(text: &str) -> Option<&'static str> {
    let mut role = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("entering master state") {
            role = Some("master");
        } else if lower.contains("entering backup state") {
            role = Some("backup");
        } else if lower.contains("entering fault state") {
            role = Some("fault");
        }
    }
    role
}

/// 「先当上 MASTER、又降回 BACKUP」才算见过对端：片段里写的是 `state BACKUP`，
/// 所以单机自己启动时也会先记一条 BACKUP 再进 MASTER，只看 BACKUP 会把自己的开机行
/// 当成对端证据，界面就把单机说成双机。
fn journal_saw_takeover(text: &str) -> bool {
    let mut saw_master = false;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("entering master state") {
            saw_master = true;
        } else if lower.contains("entering backup state") && saw_master {
            return true;
        }
    }
    false
}

fn tail_lines(raw: &str, keep: usize) -> String {
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(keep);
    lines[start..].join(" / ")
}

async fn run_capture(program: &str, args: &[&str], secs: u64) -> Option<(i32, String, String)> {
    match run_timeout(program, args, secs).await {
        Ok(v) => Some(v),
        Err(error) => {
            tracing::debug!("run {program} failed: {error}");
            None
        }
    }
}

async fn keepalived_version() -> Option<String> {
    if !Path::new(KEEPALIVED_BIN).exists() {
        return None;
    }
    let (code, out, err) = run_capture(KEEPALIVED_BIN, &["--version"], 10).await?;
    if code != 0 {
        return None;
    }
    let raw = if out.trim().is_empty() { err } else { out };
    raw.lines().next().map(|line| line.trim().to_string()).filter(|s| !s.is_empty())
}

fn unit_active_from(raw: &str) -> String {
    let value = raw.trim();
    match value {
        "active" => "active".to_string(),
        "inactive" => "inactive".to_string(),
        "failed" => "failed".to_string(),
        "" => "unknown".to_string(),
        other => other.to_string(),
    }
}

async fn unit_state(unit: &str) -> String {
    match run_capture("systemctl", &["is-active", unit], 10).await {
        Some((_, out, err)) => {
            let raw = if out.trim().is_empty() { err } else { out };
            unit_active_from(&raw)
        }
        None => "unknown".to_string(),
    }
    // 注意：systemctl is-active 对未运行的 unit 返回非 0，但 stdout 仍有一行状态词，
    // 所以这里不看退出码，只看那一行。
}

/// `--since` 的取值：有本次启动时刻就从它算，拿不到才退回「最近 15 分钟」。
fn since_arg(start_epoch: Option<u64>) -> String {
    match start_epoch {
        Some(epoch) => format!("@{epoch}"),
        None => "-15 min".to_string(),
    }
}

/// `systemctl show` 里没有 `ActiveEnterTimestampUSec` 这个属性（systemd 257 上实测输出空），
/// 只能用 `ActiveEnterTimestamp` 配 `--timestamp=unix` 拿 `@<秒>`；解析不出就返回 `None`。
fn epoch_from_unix_stamp(raw: &str) -> Option<u64> {
    let value = raw.trim();
    let seconds = value.strip_prefix('@').unwrap_or(value).trim();
    seconds.parse::<u64>().ok().filter(|v| *v > 0)
}

async fn unit_start_epoch(unit: &str) -> Option<u64> {
    let (_, out, _) = run_capture(
        "systemctl",
        &["show", "-p", "ActiveEnterTimestamp", "--value", "--timestamp=unix", unit],
        10,
    )
    .await?;
    epoch_from_unix_stamp(&out)
}

/// 只读**本次 unit 启动之后**的 journal：上一次配置、上一次重启留下的状态行不算证据，
/// 否则刚重建完集群，界面就会把历史里的 BACKUP 当成「对端已观测到」。
async fn journal_text(unit: &str) -> Option<String> {
    let since = since_arg(unit_start_epoch(unit).await);
    let (_, out, err) =
        run_capture("journalctl", &["-u", unit, "-n", "300", "--no-pager", "--since", &since], 15)
            .await?;
    let raw = if out.trim().is_empty() { err } else { out };
    Some(raw)
}

/// VIP 是否真在本机：读 `ip -j addr show <iface>` 的 JSON，不做字符串猜测以外的推断。
async fn vip_held(cluster: &HaCluster) -> bool {
    let Ok((_, addr, _)) = parse_vip(&cluster.vip) else {
        return false;
    };
    let Some((code, out, _)) =
        run_capture("ip", &["-j", "addr", "show", cluster.interface.as_str()], 10).await
    else {
        return false;
    };
    if code != 0 {
        return false;
    }
    out.contains(&format!("\"local\":\"{addr}\""))
        || out.contains(&format!("\"local\": \"{addr}\""))
}

fn iface_present(name: &str) -> bool {
    Path::new("/sys/class/net").join(name).exists()
}

async fn iface_candidates() -> Vec<String> {
    let mut names = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return names;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name == "lo" {
            continue;
        }
        // 只要以太网口、桥与聚合口：这是 VIP 能漂的接口类型。
        let is_bridge = entry.path().join("bridge").is_dir();
        let is_bond = entry.path().join("bonding").is_dir();
        let is_ether = fs::read_to_string(entry.path().join("type"))
            .ok()
            .and_then(|raw| raw.trim().parse::<u32>().ok())
            == Some(1);
        if is_bridge || is_bond || is_ether {
            // 无载波的接口不列：keepalived 会直接进 FAULT（「interface … down」），
            // 配上去也拿不到 VIP，摆进候选只会让人配出一个永远不生效的集群。
            let carrier = fs::read_to_string(entry.path().join("carrier"))
                .ok()
                .map(|raw| raw.trim() == "1")
                .unwrap_or(false);
            if carrier {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

async fn distro_service_running() -> bool {
    matches!(unit_state(DISTRO_UNIT).await.as_str(), "active" | "reloading")
}

/// `ip -j addr` 里已经挂着同地址：写进 VIP 会变成两个持有者，先拒。
async fn vip_already_present(iface: &str, addr: &str) -> bool {
    let Some((code, out, _)) = run_capture("ip", &["-j", "addr", "show", iface], 10).await else {
        return false;
    };
    code == 0 && out.contains(&format!("\"local\":\"{addr}\""))
}

async fn snapshot_supported() -> (bool, Option<String>) {
    if !cfg!(target_os = "linux") {
        return (false, Some("双机 HA 只在 Linux 主机上提供".to_string()));
    }
    if !Path::new(KEEPALIVED_BIN).exists() {
        return (false, Some("未安装 keepalived（apt-get install keepalived 后再试）".to_string()));
    }
    if run_capture("systemctl", &["--version"], 10).await.is_none() {
        return (false, Some("主机没有 systemd，无法托管 keepalived".to_string()));
    }
    (true, None)
}

async fn view_of(cluster: &HaCluster, last_error: Option<String>) -> HaView {
    let service_state = unit_state(UNIT_NAME).await;
    let held = vip_held(cluster).await;
    let journal = journal_text(UNIT_NAME).await.unwrap_or_default();
    let role = match role_from_journal(&journal) {
        Some(role) => role.to_string(),
        None => {
            if held {
                "master".to_string()
            } else if service_state == "active" {
                // 在跑但没持 VIP：可能是备机，也可能是 FAULT（接口 down、无通告）。
                // 界面文案不能替它下结论，所以这里只给「在跑但未持有」。
                "backup".to_string()
            } else {
                "unknown".to_string()
            }
        }
    };
    let peer = if service_state != "active" {
        "unknown".to_string()
    } else if journal_saw_takeover(&journal) {
        "observed".to_string()
    } else {
        "unobserved".to_string()
    };
    HaView {
        interface: cluster.interface.clone(),
        vip: cluster.vip.clone(),
        vrid: cluster.vrid,
        priority: cluster.priority,
        advert_int_secs: cluster.advert_int_secs,
        auth_pass_masked: "********".to_string(),
        created_at: cluster.created_at,
        service_state,
        role,
        vip_held: held,
        peer,
        last_error,
    }
}

#[utoipa::path(
    get,
    path = "/ha",
    tag = "System Config",
    operation_id = "get_ha",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<HaSnapshot>)))
)]
pub async fn get_ha() -> LandscapeApiResult<HaSnapshot> {
    let config = load_config();
    let (supported, unsupported_reason) = snapshot_supported().await;
    let candidates = if cfg!(target_os = "linux") { iface_candidates().await } else { Vec::new() };
    let version = keepalived_version().await;
    let view = match config.ha.as_ref() {
        Some(cluster) => Some(view_of(cluster, None).await),
        None => None,
    };
    LandscapeApiResp::success(HaSnapshot {
        ha: view,
        supported,
        unsupported_reason,
        iface_candidates: candidates,
        keepalived_version: version,
        min_vrid: MIN_VRID,
        max_vrid: MAX_VRID,
        min_priority: MIN_PRIORITY,
        max_priority: MAX_PRIORITY,
        min_advert_secs: MIN_ADVERT_SECS,
        max_advert_secs: MAX_ADVERT_SECS,
        max_auth_len: MAX_AUTH_LEN as u8,
        default_advert_secs: DEFAULT_ADVERT_SECS,
        unit_name: UNIT_NAME.to_string(),
        fragment_path: FRAGMENT_PATH.to_string(),
        events: view_events(),
    })
}

async fn write_unit_and_enable(cluster: &HaCluster) -> Result<(), String> {
    fs::create_dir_all("/etc/keepalived").map_err(|e| format!("创建 /etc/keepalived 失败：{e}"))?;
    let tmp_fragment = format!("{FRAGMENT_PATH}.tmp");
    fs::write(&tmp_fragment, render_fragment(cluster))
        .map_err(|e| format!("写临时配置失败：{e}"))?;
    // 先做配置校验再落地：不合法的配置不该出现在磁盘上，更不该让服务起不来。
    if let Some((code, out, err)) =
        run_capture(KEEPALIVED_BIN, &["-t", "-f", tmp_fragment.as_str()], 15).await
        && code != 0
    {
        let _ = fs::remove_file(&tmp_fragment);
        let raw = if out.trim().is_empty() { err } else { out };
        return Err(format!("keepalived 配置校验未通过：{}", tail_lines(&raw, 3)));
    }
    fs::rename(&tmp_fragment, FRAGMENT_PATH).map_err(|e| format!("替换托管片段失败：{e}"))?;
    fs::write(UNIT_PATH, render_unit()).map_err(|e| format!("写 unit 失败：{e}"))?;
    let _ = run_capture("systemctl", &["daemon-reload"], 30).await;
    let (code, out, err) = run_capture("systemctl", &["enable", "--now", UNIT_NAME], 40)
        .await
        .unwrap_or((-1, String::new(), String::new()));
    if code != 0 {
        let raw = if out.trim().is_empty() { err } else { out };
        return Err(format!("启动 {UNIT_NAME} 失败：{}", tail_lines(&raw, 3)));
    }
    Ok(())
}

async fn wait_for_vip(cluster: &HaCluster) -> bool {
    let mut waited = 0u64;
    while waited < VIP_HOLD_WAIT_MS {
        if vip_held(cluster).await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        waited += 400;
    }
    vip_held(cluster).await
}

async fn stop_and_remove_unit() -> Result<(), String> {
    let _ = run_capture("systemctl", &["disable", "--now", UNIT_NAME], 40).await;
    if Path::new(UNIT_PATH).exists() {
        fs::remove_file(UNIT_PATH).map_err(|e| format!("删除 unit 失败：{e}"))?;
    }
    let _ = run_capture("systemctl", &["daemon-reload"], 30).await;
    if Path::new(FRAGMENT_PATH).exists() {
        fs::remove_file(FRAGMENT_PATH).map_err(|e| format!("删除托管片段失败：{e}"))?;
    }
    Ok(())
}

#[utoipa::path(
    post,
    path = "/ha",
    tag = "System Config",
    operation_id = "create_ha",
    request_body = HaCreateInput,
    responses((status = 200, description = "Success", body = inline(CommonApiResp<HaView>)))
)]
pub async fn create_ha(
    State(_app): State<LandscapeApp>,
    Json(input): Json<HaCreateInput>,
) -> LandscapeApiResult<HaView> {
    let mut cluster = validate_input(&input).map_err(LandscapeApiError::HaInvalid)?;
    let (supported, reason) = snapshot_supported().await;
    if !supported {
        return Err(LandscapeApiError::HaInvalid(
            reason.unwrap_or_else(|| "当前主机不支持双机 HA".into()),
        ));
    }
    if distro_service_running().await {
        return Err(LandscapeApiError::HaConflict(
            "系统自带的 keepalived.service 正在运行，两条实例会抢同一个 VRID；先停掉它或把它的配置合并进来"
                .to_string(),
        ));
    }
    let _guard = LOCK.lock().await;
    let config = load_config();
    if config.ha.is_some() {
        return Err(LandscapeApiError::HaConflict(
            "已经配置了双机 HA，先关闭旧配置再重新配置".to_string(),
        ));
    }
    if !iface_present(cluster.interface.as_str()) {
        return Err(LandscapeApiError::HaInvalid(format!("接口 {} 不存在", cluster.interface)));
    }
    if Path::new(FRAGMENT_PATH).exists() {
        return Err(LandscapeApiError::HaConflict(format!(
            "{FRAGMENT_PATH} 已存在（可能上次没拆干净），先关闭旧配置"
        )));
    }
    let Ok((_, addr, _)) = parse_vip(&cluster.vip) else {
        return Err(LandscapeApiError::HaInvalid("VIP 解析失败".to_string()));
    };
    if vip_already_present(cluster.interface.as_str(), &addr).await {
        return Err(LandscapeApiError::HaInvalid(format!(
            "接口 {} 上已经有地址 {addr}，VIP 不能与现有地址相同",
            cluster.interface
        )));
    }

    if let Err(error) = write_unit_and_enable(&cluster).await {
        // 起不来就把刚写下的文件收回去，别留一份「半开」的配置。
        let _ = stop_and_remove_unit().await;
        return Err(LandscapeApiError::HaApplyFailed(error));
    }
    let held = wait_for_vip(&cluster).await;
    cluster.created_at = now_secs();
    let mut next = config;
    next.ha = Some(cluster.clone());
    if let Err(error) = write_config(&next) {
        let _ = stop_and_remove_unit().await;
        return Err(LandscapeApiError::HaStore(error));
    }
    push_event(
        "create",
        format!(
            "{} 上的 VIP {}（VRID {}，优先级 {}{}）",
            cluster.interface,
            cluster.vip,
            cluster.vrid,
            cluster.priority,
            if held { "" } else { "；启动后 3 秒内 VIP 未出现" }
        ),
    );
    LandscapeApiResp::success(view_of(&cluster, None).await)
}

#[utoipa::path(
    delete,
    path = "/ha",
    tag = "System Config",
    operation_id = "delete_ha",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<Vec<String>>)))
)]
pub async fn delete_ha(State(_app): State<LandscapeApp>) -> LandscapeApiResult<Vec<String>> {
    let _guard = LOCK.lock().await;
    let mut config = load_config();
    let Some(cluster) = config.ha.clone() else {
        // 重复关闭也算成功：网络重试不该换来 400。顺手把残留单元与片段清掉。
        let mut swept = Vec::new();
        if (Path::new(UNIT_PATH).exists() || Path::new(FRAGMENT_PATH).exists())
            && stop_and_remove_unit().await.is_ok()
        {
            swept.push(UNIT_NAME.to_string());
        }
        return LandscapeApiResp::success(swept);
    };
    stop_and_remove_unit().await.map_err(LandscapeApiError::HaApplyFailed)?;
    config.ha = None;
    write_config(&config).map_err(LandscapeApiError::HaStore)?;
    push_event("delete", format!("关闭 {} 上的 VIP {}", cluster.interface, cluster.vip));
    LandscapeApiResp::success(vec![cluster.interface, cluster.vip])
}

/// 启动时按落盘配置重建。失败只记日志：一份坏配置不能把面板挡在门外。
pub async fn apply_persisted_ha() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    let config = load_config();
    let Some(cluster) = config.ha else {
        return Ok(());
    };
    if !Path::new(KEEPALIVED_BIN).exists() {
        return Err("未安装 keepalived，跳过双机 HA 重建".into());
    }
    if distro_service_running().await {
        return Err("系统自带 keepalived.service 正在运行，跳过重建".into());
    }
    let fragment_ok = fs::read_to_string(FRAGMENT_PATH)
        .ok()
        .map(|raw| raw.contains("vrrp_instance"))
        .unwrap_or(false);
    let unit_ok = Path::new(UNIT_PATH).exists();
    if fragment_ok && unit_ok && unit_state(UNIT_NAME).await == "active" {
        return Ok(());
    }
    write_unit_and_enable(&cluster).await
}

pub fn get_ha_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_ha))
        .routes(routes!(create_ha))
        .routes(routes!(delete_ha))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> HaCreateInput {
        HaCreateInput {
            interface: "br-lan".into(),
            vip: "192.168.5.100/24".into(),
            vrid: 51,
            priority: 150,
            auth_pass: "ostium12".into(),
            advert_int_secs: None,
        }
    }

    #[test]
    fn vip_must_be_ipv4_cidr() {
        let mut bad = input();
        bad.vip = "192.168.5.100".into();
        assert!(validate_input(&bad).unwrap_err().contains("地址/前缀"));

        let mut v6 = input();
        v6.vip = "2001:db8::1/64".into();
        assert!(validate_input(&v6).unwrap_err().contains("IPv4"));

        let mut prefix = input();
        prefix.vip = "192.168.5.100/31".into();
        assert!(validate_input(&prefix).unwrap_err().contains("8–30"));

        let mut broadcast = input();
        broadcast.vip = "224.0.0.18/24".into();
        assert!(validate_input(&broadcast).unwrap_err().contains("保留段"));
    }

    #[test]
    fn vip_must_not_be_network_or_broadcast_address() {
        // 主机位全 0 / 全 1 的地址写进 virtual_ipaddress，对端只当网段标记。
        let mut network = input();
        network.vip = "192.168.5.0/24".into();
        assert!(validate_input(&network).unwrap_err().contains("网络地址"));

        let mut bcast = input();
        bcast.vip = "192.168.5.255/24".into();
        assert!(validate_input(&bcast).unwrap_err().contains("广播地址"));

        // 同一网段的普通地址不受影响。
        let mut ok = input();
        ok.vip = "192.168.5.100/24".into();
        assert!(validate_input(&ok).is_ok());

        // 前缀越小越容易撞到 0/255 段的边界，取 /8 的 128.0.0.0 也是网络地址。
        let mut wide = input();
        wide.vip = "128.0.0.0/8".into();
        assert!(validate_input(&wide).unwrap_err().contains("网络地址"));
    }

    #[test]
    fn vrid_priority_and_advert_have_bounds() {
        let mut vrid = input();
        vrid.vrid = 0;
        assert!(validate_input(&vrid).is_err());

        let mut priority = input();
        priority.priority = 255;
        assert!(validate_input(&priority).is_err());

        let mut advert = input();
        advert.advert_int_secs = Some(11);
        assert!(validate_input(&advert).is_err());

        assert_eq!(validate_input(&input()).unwrap().advert_int_secs, DEFAULT_ADVERT_SECS);
    }

    #[test]
    fn auth_pass_is_eight_alnum_and_not_truncated() {
        let mut too_long = input();
        too_long.auth_pass = "123456789".into();
        assert!(validate_input(&too_long).unwrap_err().contains("1–8"));

        let mut symbol = input();
        symbol.auth_pass = "pa-ss".into();
        assert!(validate_input(&symbol).unwrap_err().contains("字母与数字"));

        let mut empty = input();
        empty.auth_pass = "  ".into();
        assert!(validate_input(&empty).is_err());

        assert!(validate_input(&input()).is_ok());
    }

    #[test]
    fn iface_name_is_constrained() {
        let mut bad = input();
        bad.interface = "br lan".into();
        assert!(validate_input(&bad).unwrap_err().contains("不合法"));

        let mut long = input();
        long.interface = "a".repeat(16);
        assert!(validate_input(&long).is_err());
    }

    #[test]
    fn fragment_declares_backup_state_and_single_vip() {
        let cluster = validate_input(&input()).unwrap();
        let fragment = render_fragment(&cluster);
        assert!(fragment.contains("state BACKUP"));
        assert!(fragment.contains("interface br-lan"));
        assert!(fragment.contains("virtual_router_id 51"));
        assert!(fragment.contains("priority 150"));
        assert!(fragment.contains("advert_int 1"));
        assert!(fragment.contains("auth_pass ostium12"));
        assert!(fragment.contains("192.168.5.100/24 dev br-lan"));
        // 只允许一个实例、一个 VIP：多实例会让状态页变成说不清的矩阵。
        assert_eq!(fragment.matches("vrrp_instance").count(), 1);
        assert_eq!(fragment.matches("virtual_ipaddress").count(), 1);
    }

    #[test]
    fn unit_runs_foreground_with_config_test() {
        let unit = render_unit();
        assert!(
            unit.contains("ExecStartPre=/usr/sbin/keepalived -t -f /etc/keepalived/ostium.conf")
        );
        assert!(unit.contains("-f /etc/keepalived/ostium.conf --vrrp -n --log-console"));
        assert!(unit.contains("Type=simple"));
    }

    #[test]
    fn role_follows_last_transition_in_journal() {
        let text = "VRRP_Instance(OSTIUM) Entering BACKUP STATE\nVRRP_Instance(OSTIUM) Entering MASTER STATE\n";
        assert_eq!(role_from_journal(text), Some("master"));

        let text = "VRRP_Instance(OSTIUM) Entering MASTER STATE\nVRRP_Instance(OSTIUM) Entering BACKUP STATE\n";
        assert_eq!(role_from_journal(text), Some("backup"));

        let text = "VRRP_Instance(OSTIUM) Entering FAULT STATE\n";
        assert_eq!(role_from_journal(text), Some("fault"));

        // keepalived 2.3.3 的真实措辞是这句小写：entering FAULT state (interface br-lan down)。
        let real =
            "Keepalived_vrrp[1480373]: (OSTIUM): entering FAULT state (interface br-lan down)\n";
        assert_eq!(role_from_journal(real), Some("fault"));

        // FAULT 之后恢复成 MASTER，按最后一条算。
        let text = "(OSTIUM) entering FAULT state (interface br-lan down)\n(OSTIUM) Entering MASTER STATE\n";
        assert_eq!(role_from_journal(text), Some("master"));

        assert_eq!(role_from_journal("nothing here"), None);
    }

    #[test]
    fn journal_window_starts_at_this_runs_boot() {
        // 有本次启动时刻就只读它之后的行；拿不到才退回 15 分钟窗口。
        assert_eq!(since_arg(Some(1798275972)), "@1798275972");
        assert_eq!(since_arg(None), "-15 min");
        // 断点：`ActiveEnterTimestampUSec` 在 systemd 257 上是空输出，只能解 `@<秒>`。
        assert_eq!(epoch_from_unix_stamp("@1798275972\n"), Some(1798275972));
        assert_eq!(epoch_from_unix_stamp("1798275972"), Some(1798275972));
        assert_eq!(epoch_from_unix_stamp("  "), None);
        assert_eq!(epoch_from_unix_stamp("Sat 2026-12-26 19:45:33 CST"), None);
        assert_eq!(epoch_from_unix_stamp("@0"), None);
    }

    #[test]
    fn peer_is_observed_only_after_a_real_takeover() {
        // 单机开机：片段写 state BACKUP，先记 BACKUP 再进 MASTER，这一对不算对端证据。
        assert!(!journal_saw_takeover(
            "VRRP_Instance(OSTIUM) Entering BACKUP STATE\nVRRP_Instance(OSTIUM) Entering MASTER STATE\n"
        ));
        assert!(!journal_saw_takeover("VRRP_Instance(OSTIUM) Entering MASTER STATE\n"));
        // 当上 MASTER 之后又被降回 BACKUP，才是收到了更高优先级的通告。
        assert!(journal_saw_takeover(
            "VRRP_Instance(OSTIUM) Entering BACKUP STATE\nVRRP_Instance(OSTIUM) Entering MASTER STATE\nVRRP_Instance(OSTIUM) Entering BACKUP STATE\n"
        ));
    }

    #[test]
    fn unit_state_words_are_mapped() {
        assert_eq!(unit_active_from("active\n"), "active");
        assert_eq!(unit_active_from("inactive\n"), "inactive");
        assert_eq!(unit_active_from("failed\n"), "failed");
        assert_eq!(unit_active_from("  "), "unknown");
    }
}
