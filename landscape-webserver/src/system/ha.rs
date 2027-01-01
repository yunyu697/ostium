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
const HEALTH_SCRIPT_PATH: &str = "/etc/keepalived/ostium-health.sh";
const HEALTH_SCRIPT_NAME: &str = "ostium_health";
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
/// 健康检查：`interval` 2–30 秒、`fall` 2–10 次、`rise` 1–10 次；
/// `timeout` 取 `min(3, interval - 1)`，keepalived 要求它必须小于 interval。
const MIN_HEALTH_INTERVAL: u8 = 2;
const MAX_HEALTH_INTERVAL: u8 = 30;
const DEFAULT_HEALTH_INTERVAL: u8 = 5;
const MIN_HEALTH_FALL: u8 = 2;
const MAX_HEALTH_FALL: u8 = 10;
const DEFAULT_HEALTH_FALL: u8 = 3;
const MIN_HEALTH_RISE: u8 = 1;
const MAX_HEALTH_RISE: u8 = 10;
const DEFAULT_HEALTH_RISE: u8 = 2;
const MAX_HEALTH_TIMEOUT: u8 = 3;
/// 单播对端上限：再多就不是「双机」而是小集群，选举语义要重写。
const MAX_UNICAST_PEERS: usize = 3;

fn default_true() -> bool {
    true
}
fn default_health_interval() -> u8 {
    DEFAULT_HEALTH_INTERVAL
}
fn default_health_fall() -> u8 {
    DEFAULT_HEALTH_FALL
}
fn default_health_rise() -> u8 {
    DEFAULT_HEALTH_RISE
}

fn health_timeout(interval: u8) -> u8 {
    interval.saturating_sub(1).clamp(1, MAX_HEALTH_TIMEOUT)
}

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
    /// 健康检查默认开：关掉等于退回 M2 语义（Ostium 挂了 VIP 可能留在本机）。
    #[serde(default = "default_true")]
    pub health_enabled: bool,
    #[serde(default = "default_health_interval")]
    pub health_interval_secs: u8,
    #[serde(default = "default_health_fall")]
    pub health_fall: u8,
    #[serde(default = "default_health_rise")]
    pub health_rise: u8,
    /// 非空即单播模式（应对交换机不放行 VRRP 组播）；两端必须配同一份列表。
    #[serde(default)]
    pub unicast_peers: Vec<String>,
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
    /// 留空按默认开。
    pub health_enabled: Option<bool>,
    /// 留空用默认 5 秒。
    pub health_interval_secs: Option<u8>,
    /// 留空用默认 3 次。
    pub health_fall: Option<u8>,
    /// 留空用默认 2 次。
    pub health_rise: Option<u8>,
    /// 留空或空数组即组播。
    pub unicast_peers: Option<Vec<String>>,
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
    /// 健康脚本最近一次结论：`ok`（succeeded）/ `fail`（failed）/ `unknown`（读不到 journal）。
    /// 与 `role` 是两件事：role 说选举结果，它说本机自检结果。
    pub script_state: String,
    pub health_enabled: bool,
    pub health_interval_secs: u8,
    pub health_fall: u8,
    pub health_rise: u8,
    /// 空数组 = 组播；非空 = 单播对端（两端必须同一份）。
    pub unicast_peers: Vec<String>,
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
    pub min_health_interval_secs: u8,
    pub max_health_interval_secs: u8,
    pub default_health_interval_secs: u8,
    pub min_health_fall: u8,
    pub max_health_fall: u8,
    pub default_health_fall: u8,
    pub min_health_rise: u8,
    pub max_health_rise: u8,
    pub default_health_rise: u8,
    pub max_unicast_peers: usize,
    pub health_script_path: String,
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

/// 裸 IPv4（无前缀）：单播对端用。保留段与组播段直接拒绝——把通告发到 224/4 等于又回到组播，
/// 发到 0/8、127/8 则是发给自己或黑洞。
fn parse_ipv4_plain(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut octets = [0u8; 4];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3 || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        octets[i] = part.parse::<u8>().ok()?;
    }
    if octets[0] == 0 || octets[0] == 127 || octets[0] >= 224 {
        return None;
    }
    Some(format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3]))
}

fn validate_input(input: &HaCreateInput) -> Result<HaCluster, String> {
    if !valid_iface_name(input.interface.trim()) {
        return Err("漂移接口名不合法（1–15 位字母、数字、下划线、短横线、点）".to_string());
    }
    let (vip, addr, _prefix) = parse_vip(&input.vip)?;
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
    let health_enabled = input.health_enabled.unwrap_or(true);
    let health_interval = input.health_interval_secs.unwrap_or(DEFAULT_HEALTH_INTERVAL);
    if !(MIN_HEALTH_INTERVAL..=MAX_HEALTH_INTERVAL).contains(&health_interval) {
        return Err(format!(
            "健康检查间隔必须在 {MIN_HEALTH_INTERVAL}–{MAX_HEALTH_INTERVAL} 秒之间"
        ));
    }
    let health_fall = input.health_fall.unwrap_or(DEFAULT_HEALTH_FALL);
    if !(MIN_HEALTH_FALL..=MAX_HEALTH_FALL).contains(&health_fall) {
        return Err(format!("健康检查失败次数必须在 {MIN_HEALTH_FALL}–{MAX_HEALTH_FALL} 次之间"));
    }
    let health_rise = input.health_rise.unwrap_or(DEFAULT_HEALTH_RISE);
    if !(MIN_HEALTH_RISE..=MAX_HEALTH_RISE).contains(&health_rise) {
        return Err(format!("健康检查恢复次数必须在 {MIN_HEALTH_RISE}–{MAX_HEALTH_RISE} 次之间"));
    }
    let mut peers = Vec::new();
    if let Some(list) = input.unicast_peers.as_ref() {
        for raw in list {
            if raw.trim().is_empty() {
                continue;
            }
            let Some(ip) = parse_ipv4_plain(raw) else {
                return Err(format!(
                    "单播对端 {raw} 不合法：必须是 IPv4，且不能落在 0/8、127/8、224/4、240/4"
                ));
            };
            if ip == addr {
                return Err("单播对端不能是这台机器自己的 VIP 地址".to_string());
            }
            if peers.contains(&ip) {
                return Err(format!("单播对端 {ip} 重复"));
            }
            peers.push(ip);
        }
    }
    if peers.len() > MAX_UNICAST_PEERS {
        return Err(format!("单播对端最多 {MAX_UNICAST_PEERS} 个"));
    }
    Ok(HaCluster {
        interface: input.interface.trim().to_string(),
        vip,
        vrid: input.vrid,
        priority: input.priority,
        auth_pass: auth,
        advert_int_secs: advert,
        health_enabled,
        health_interval_secs: health_interval,
        health_fall,
        health_rise,
        unicast_peers: peers,
        created_at: 0,
    })
}

/// 健康脚本：一条判据，退出码即结论。
/// 首行必须是 shebang：keepalived 用 exec 直跑脚本，没有解释器行会报
/// `error 8: Exec format error`，脚本等于永远无法给出结论。
fn render_health_script() -> String {
    "#!/bin/sh\n\
     # 由 Ostium 生成，改动会在下次保存时被覆盖。\n\
     # 判据只有一条：Ostium 服务在跑。业务端口、WAN、DNS 都不进这里——\n\
     # 换端口或某条 WAN 断都不该让这台机器丢掉 VIP。\n\
     /usr/bin/systemctl is-active --quiet ostium.service\n"
        .to_string()
}

fn render_fragment(cluster: &HaCluster) -> String {
    // 两台都用 BACKUP 起步：让 VRRP 按优先级选举，避免两边都声明 MASTER 时打起来。
    let mut out = String::from("# 由 Ostium 生成，改动会在下次保存时被覆盖\n");
    if cluster.health_enabled {
        // keepalived 2.3 起，执行脚本必须在 global_defs 里开 enable_script_security（关键字名不是
        // script_security，后者只会出现在报错文案里），并显式指定 script_user；
        // 两者缺一就 `keepalived -t` 判 SECURITY VIOLATION 或把 track script 直接摘掉（脚本自身已是 0700 root）。
        out.push_str("global_defs {\n\x20   script_user root\n\x20   enable_script_security\n}\n");
        // vrrp_script 是全局块，必须排在所有 vrrp_instance 之前。
        out.push_str(&format!(
            "vrrp_script {name} {{\n\
             \x20   script \"{path}\"\n\
             \x20   interval {interval}\n\
             \x20   timeout {timeout}\n\
             \x20   fall {fall}\n\
             \x20   rise {rise}\n\
             }}\n",
            name = HEALTH_SCRIPT_NAME,
            path = HEALTH_SCRIPT_PATH,
            interval = cluster.health_interval_secs,
            timeout = health_timeout(cluster.health_interval_secs),
            fall = cluster.health_fall,
            rise = cluster.health_rise,
        ));
    }
    out.push_str(&format!(
        "vrrp_instance OSTIUM {{\n\
         \x20   state BACKUP\n\
         \x20   interface {iface}\n\
         \x20   virtual_router_id {vrid}\n\
         \x20   priority {priority}\n\
         \x20   advert_int {advert}\n\
         \x20   authentication {{\n\
         \x20       auth_type PASS\n\
         \x20       auth_pass {auth}\n\
         \x20   }}\n",
        iface = cluster.interface,
        vrid = cluster.vrid,
        priority = cluster.priority,
        advert = cluster.advert_int_secs,
        auth = cluster.auth_pass,
    ));
    if !cluster.unicast_peers.is_empty() {
        // 单播：通告直接发给对端，绕过交换机对 224.0.0.18 的封锁。
        out.push_str("    unicast_peer {\n");
        for peer in &cluster.unicast_peers {
            out.push_str(&format!("        {peer}\n"));
        }
        out.push_str("    }\n");
    }
    if cluster.health_enabled {
        // 故意不写 weight：带 weight 只降权，对端优先级仍低时死机照样持 VIP；
        // 不带 weight 时脚本失败会让实例进 FAULT，真的让位。
        out.push_str(&format!(
            "    track_script {{\n        {name}\n    }}\n",
            name = HEALTH_SCRIPT_NAME
        ));
    }
    out.push_str(&format!(
        "    virtual_ipaddress {{\n        {vip} dev {iface}\n    }}\n}}\n",
        vip = cluster.vip,
        iface = cluster.interface,
    ));
    out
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

/// 健康脚本结论：journal 里最后一条 `VRRP_Script(ostium_health) succeeded|failed`。
/// 只认脚本自己的行，不拿「unit active」推断——服务活着不等于脚本判过。
fn script_state_from_journal(text: &str) -> &'static str {
    let needle = format!("vrrp_script({})", HEALTH_SCRIPT_NAME.to_lowercase());
    let mut state = "unknown";
    for line in text.lines() {
        let lower = line.to_lowercase();
        if !lower.contains(&needle) {
            continue;
        }
        if lower.contains("succeeded") {
            state = "ok";
        } else if lower.contains("failed") {
            state = "fail";
        }
    }
    state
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

/// `ip -j addr show` 的 JSON 里是否出现该地址（iproute2 紧凑与带空格两种写法都认）。
fn addr_in_ip_json(out: &str, addr: &str) -> bool {
    out.contains(&format!("\"local\":\"{addr}\""))
        || out.contains(&format!("\"local\": \"{addr}\""))
}

/// journal 没给出角色时的兜底：持有 VIP = master；在跑但未持有 = backup；其余 unknown。
fn role_fallback(held: bool, service_state: &str) -> &'static str {
    if held {
        "master"
    } else if service_state == "active" {
        "backup"
    } else {
        "unknown"
    }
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
    addr_in_ip_json(&out, &addr)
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
    code == 0 && addr_in_ip_json(&out, addr)
}

/// 单播对端不能指向本机接口地址：从 `ip -j addr show <iface>` 的 JSON 里挑出命中的对端。
fn local_peer_conflict(peers: &[String], iface_ip_json: &str) -> Option<String> {
    peers.iter().find(|peer| addr_in_ip_json(iface_ip_json, peer)).cloned()
}

async fn local_unicast_conflict(iface: &str, peers: &[String]) -> Option<String> {
    let (code, out, _) = run_capture("ip", &["-j", "addr", "show", iface], 10).await?;
    if code != 0 {
        return None;
    }
    local_peer_conflict(peers, &out)
}

fn parse_iface_ipv4_entry(entry: &serde_json::Value) -> Option<(std::net::Ipv4Addr, u8)> {
    let local = entry.get("local").and_then(|v| v.as_str())?;
    let addr = local.parse::<std::net::Ipv4Addr>().ok()?;
    let prefix = entry.get("prefixlen").and_then(|v| v.as_u64())?;
    if !(1..=32).contains(&prefix) {
        return None;
    }
    Some((addr, prefix as u8))
}

/// 从 `ip -j addr show <iface>` 的 JSON 取接口上的 IPv4 地址与前缀（忽略 IPv6 与坏条目）。
fn iface_ipv4_subnets(out: &str) -> Vec<(std::net::Ipv4Addr, u8)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(out) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    if let Some(items) = value.as_array() {
        for item in items {
            if let Some(addrs) = item.get("addr_info").and_then(|v| v.as_array()) {
                for entry in addrs {
                    if let Some(found) = parse_iface_ipv4_entry(entry) {
                        result.push(found);
                    }
                }
            }
        }
    } else if let Some(addrs) = value.get("addr_info").and_then(|v| v.as_array()) {
        for entry in addrs {
            if let Some(found) = parse_iface_ipv4_entry(entry) {
                result.push(found);
            }
        }
    }
    result
}

/// VIP 必须落在漂移接口某个 IPv4 地址的网段内；接口没有 IPv4 地址或读不到时同样拒。
fn vip_subnet_conflict(
    iface: &str,
    vip: &str,
    vip_addr: &str,
    iface_ip_json: &str,
) -> Option<String> {
    let Ok(vip_ip) = vip_addr.parse::<std::net::Ipv4Addr>() else {
        return None;
    };
    let subnets = iface_ipv4_subnets(iface_ip_json);
    if subnets.is_empty() {
        return Some(format!("接口 {iface} 上没有 IPv4 地址，无法确认 VIP {vip} 与接口同网段"));
    }
    let in_subnet = subnets.iter().any(|(addr, prefix)| {
        let mask = u32::MAX << (32 - *prefix as u32);
        (u32::from(vip_ip) & mask) == (u32::from(*addr) & mask)
    });
    if in_subnet {
        return None;
    }
    Some(format!("VIP {vip} 不在接口 {iface} 的网段内（必须与接口同网段）"))
}

async fn iface_subnet_conflict(iface: &str, vip: &str, vip_addr: &str) -> Option<String> {
    let Some((code, out, _)) = run_capture("ip", &["-j", "addr", "show", iface], 10).await else {
        return Some(format!("读取接口 {iface} 的地址失败，无法确认 VIP {vip} 与接口同网段"));
    };
    if code != 0 {
        return Some(format!("读取接口 {iface} 的地址失败，无法确认 VIP {vip} 与接口同网段"));
    }
    vip_subnet_conflict(iface, vip, vip_addr, &out)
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
    let script_state = if cluster.health_enabled {
        script_state_from_journal(&journal).to_string()
    } else {
        "disabled".to_string()
    };
    let role = match role_from_journal(&journal) {
        Some(role) => role.to_string(),
        // 在跑但没持 VIP：可能是备机，也可能是 FAULT（接口 down、无通告）。
        // 界面文案不能替它下结论，所以这里只给「在跑但未持有」。
        None => role_fallback(held, &service_state).to_string(),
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
        script_state,
        health_enabled: cluster.health_enabled,
        health_interval_secs: cluster.health_interval_secs,
        health_fall: cluster.health_fall,
        health_rise: cluster.health_rise,
        unicast_peers: cluster.unicast_peers.clone(),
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
        min_health_interval_secs: MIN_HEALTH_INTERVAL,
        max_health_interval_secs: MAX_HEALTH_INTERVAL,
        default_health_interval_secs: DEFAULT_HEALTH_INTERVAL,
        min_health_fall: MIN_HEALTH_FALL,
        max_health_fall: MAX_HEALTH_FALL,
        default_health_fall: DEFAULT_HEALTH_FALL,
        min_health_rise: MIN_HEALTH_RISE,
        max_health_rise: MAX_HEALTH_RISE,
        default_health_rise: DEFAULT_HEALTH_RISE,
        max_unicast_peers: MAX_UNICAST_PEERS,
        health_script_path: HEALTH_SCRIPT_PATH.to_string(),
        unit_name: UNIT_NAME.to_string(),
        fragment_path: FRAGMENT_PATH.to_string(),
        events: view_events(),
    })
}

/// 健康脚本要可执行：`write_private` 统一按 0600 落盘，这里补一次 0700。
fn write_health_script_at(path: &Path) -> Result<(), String> {
    write_private(path, render_health_script().as_str())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("设置 {} 权限失败：{e}", path.display()))?;
    }
    Ok(())
}

fn write_health_script() -> Result<(), String> {
    write_health_script_at(Path::new(HEALTH_SCRIPT_PATH))
}

async fn write_unit_and_enable(cluster: &HaCluster) -> Result<(), String> {
    fs::create_dir_all("/etc/keepalived").map_err(|e| format!("创建 /etc/keepalived 失败：{e}"))?;
    if cluster.health_enabled {
        write_health_script()?;
    } else if Path::new(HEALTH_SCRIPT_PATH).exists() {
        // 这次明确关掉了健康检查，旧脚本不能留着被别处的片段引用。
        let _ = fs::remove_file(HEALTH_SCRIPT_PATH);
    }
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
    if Path::new(HEALTH_SCRIPT_PATH).exists() {
        fs::remove_file(HEALTH_SCRIPT_PATH).map_err(|e| format!("删除健康脚本失败：{e}"))?;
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
    if let Some(message) =
        iface_subnet_conflict(cluster.interface.as_str(), &cluster.vip, &addr).await
    {
        return Err(LandscapeApiError::HaInvalid(message));
    }
    if vip_already_present(cluster.interface.as_str(), &addr).await {
        return Err(LandscapeApiError::HaInvalid(format!(
            "接口 {} 上已经有地址 {addr}，VIP 不能与现有地址相同",
            cluster.interface
        )));
    }
    // 单播对端的语义是「把通告发给另一台」，指向自己这台接口地址等于自己跟自己说话。
    if let Some(peer) =
        local_unicast_conflict(cluster.interface.as_str(), &cluster.unicast_peers).await
    {
        return Err(LandscapeApiError::HaInvalid(format!(
            "单播对端 {peer} 是本机接口 {} 上的地址，不能当对端",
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
            "{} 上的 VIP {}（VRID {}，优先级 {}，健康检查{}，通告{}）{}",
            cluster.interface,
            cluster.vip,
            cluster.vrid,
            cluster.priority,
            if cluster.health_enabled {
                format!(
                    "开（{}s / fall {} / rise {}）",
                    cluster.health_interval_secs, cluster.health_fall, cluster.health_rise
                )
            } else {
                "关（Ostium 挂掉 VIP 可能留在本机）".to_string()
            },
            if cluster.unicast_peers.is_empty() {
                "走组播".to_string()
            } else {
                format!("单播 → {}", cluster.unicast_peers.join(", "))
            },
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
        if (Path::new(UNIT_PATH).exists()
            || Path::new(FRAGMENT_PATH).exists()
            || Path::new(HEALTH_SCRIPT_PATH).exists())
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
    // 开了健康检查但脚本丢了，片段里的 script 路径会指空，keepalived 起来只会一直 FAIL——等于假配置。
    let health_ok = !cluster.health_enabled || Path::new(HEALTH_SCRIPT_PATH).exists();
    if fragment_ok && unit_ok && health_ok && unit_state(UNIT_NAME).await == "active" {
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
            health_enabled: None,
            health_interval_secs: None,
            health_fall: None,
            health_rise: None,
            unicast_peers: None,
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

    /// AGENTS §11 硬句 R-3db45907：VIP 持有以 `ip -j addr show` 为准；journal 没角色时
    /// 持有 = master、在跑未持有 = backup、没跑且没持有 = unknown。
    #[test]
    fn vip_held_and_role_fallback_read_ip_json_and_unit_state() {
        let compact = r#"[{"ifindex":3,"ifname":"br-lan","addr_info":[{"family":"inet","local":"192.168.5.100","prefixlen":24,"scope":"global"}]}]"#;
        let spaced = r#"[{"ifindex":3,"ifname":"br-lan","addr_info":[{"local": "192.168.5.100", "prefixlen": 24}]}]"#;
        let other = r#"[{"ifindex":3,"ifname":"br-lan","addr_info":[{"local":"192.168.5.101","prefixlen":24}]}]"#;
        assert!(addr_in_ip_json(compact, "192.168.5.100"));
        assert!(addr_in_ip_json(spaced, "192.168.5.100"));
        assert!(!addr_in_ip_json(other, "192.168.5.100"));
        // 不按前缀糊弄：10.0.0.2 不能命中 10.0.0.20。
        assert!(!addr_in_ip_json(r#"[{"local":"10.0.0.20"}]"#, "10.0.0.2"));

        assert_eq!(role_fallback(true, "active"), "master");
        assert_eq!(role_fallback(true, "inactive"), "master");
        assert_eq!(role_fallback(false, "active"), "backup");
        assert_eq!(role_fallback(false, "inactive"), "unknown");
        assert_eq!(role_fallback(false, "failed"), "unknown");

        // view_of 先取 journal 角色，取不到才走 role_fallback（兜底不被绕过）。
        let src = include_str!("ha.rs");
        let production = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let view = &production[production.find("async fn view_of").unwrap()..];
        let view = &view[..view.find("\n}\n").unwrap()];
        assert!(view.contains("role_from_journal(&journal)"));
        assert!(view.contains("role_fallback(held, &service_state)"));
        assert!(view.contains("let held = vip_held(cluster).await;"));
        assert!(!view.contains("\"backup\".to_string()"), "兜底只能走 role_fallback 一份口径");
    }

    #[test]
    fn health_check_defaults_on_and_bounds_are_enforced() {
        // 默认开：关掉等于退回 M2 语义，不能默默留缺口。
        let cluster = validate_input(&input()).unwrap();
        assert!(cluster.health_enabled);
        assert_eq!(cluster.health_interval_secs, DEFAULT_HEALTH_INTERVAL);
        assert_eq!(cluster.health_fall, DEFAULT_HEALTH_FALL);
        assert_eq!(cluster.health_rise, DEFAULT_HEALTH_RISE);

        let mut fast = input();
        fast.health_interval_secs = Some(1);
        assert!(validate_input(&fast).unwrap_err().contains("2–30"));

        let mut slow = input();
        slow.health_interval_secs = Some(31);
        assert!(validate_input(&slow).is_err());

        let mut fall = input();
        fall.health_fall = Some(1);
        assert!(validate_input(&fall).unwrap_err().contains("2–10"));

        let mut rise = input();
        rise.health_rise = Some(0);
        assert!(validate_input(&rise).unwrap_err().contains("1–10"));

        let mut off = input();
        off.health_enabled = Some(false);
        assert!(!validate_input(&off).unwrap().health_enabled);
    }

    #[test]
    fn health_timeout_stays_below_interval() {
        // keepalived 要求 timeout < interval；写死 3 秒会在 interval=2 时恒超时。
        assert_eq!(health_timeout(2), 1);
        assert_eq!(health_timeout(5), 3);
        assert_eq!(health_timeout(30), 3);
        for interval in MIN_HEALTH_INTERVAL..=MAX_HEALTH_INTERVAL {
            assert!(health_timeout(interval) < interval);
        }
    }

    #[test]
    fn unicast_peers_are_validated() {
        let mut ok = input();
        ok.unicast_peers = Some(vec!["10.0.0.231".into(), " 10.0.0.232 ".into()]);
        let cluster = validate_input(&ok).unwrap();
        assert_eq!(cluster.unicast_peers, vec!["10.0.0.231", "10.0.0.232"]);

        let mut bad = input();
        bad.unicast_peers = Some(vec!["10.0.0.231.5".into()]);
        assert!(validate_input(&bad).unwrap_err().contains("不合法"));

        let mut multicast = input();
        multicast.unicast_peers = Some(vec!["224.0.0.18".into()]);
        assert!(validate_input(&multicast).unwrap_err().contains("不合法"));

        let mut self_vip = input();
        self_vip.unicast_peers = Some(vec!["192.168.5.100".into()]);
        assert!(validate_input(&self_vip).unwrap_err().contains("自己的 VIP"));

        let mut dup = input();
        dup.unicast_peers = Some(vec!["10.0.0.231".into(), "10.0.0.231".into()]);
        assert!(validate_input(&dup).unwrap_err().contains("重复"));

        let mut many = input();
        many.unicast_peers =
            Some(vec!["10.0.0.1".into(), "10.0.0.2".into(), "10.0.0.3".into(), "10.0.0.4".into()]);
        assert!(validate_input(&many).unwrap_err().contains("最多"));

        // 空集合等于组播，不是错误。
        let mut empty = input();
        empty.unicast_peers = Some(vec![]);
        assert!(validate_input(&empty).unwrap().unicast_peers.is_empty());
    }

    /// AGENTS §11 硬句 R-265041c1：单播对端不得等于本机接口地址（含带空格 JSON 与精确地址匹配）。
    #[test]
    fn unicast_peer_cannot_be_local_iface_address() {
        let iface_json = r#"[{"ifname":"br-lan","addr_info":[{"local":"192.168.5.1","prefixlen":24},{"local": "10.0.0.220","prefixlen":24}]}]"#;
        assert_eq!(
            local_peer_conflict(&["10.0.0.231".into(), "10.0.0.232".into()], iface_json),
            None
        );
        assert_eq!(
            local_peer_conflict(&["10.0.0.231".into(), "10.0.0.220".into()], iface_json).as_deref(),
            Some("10.0.0.220")
        );
        assert_eq!(
            local_peer_conflict(&["192.168.5.1".into()], iface_json).as_deref(),
            Some("192.168.5.1")
        );
        // 前缀不误命中：10.0.0.2 不是 10.0.0.220。
        assert_eq!(local_peer_conflict(&["10.0.0.2".into()], iface_json), None);

        let source = include_str!("ha.rs");
        assert!(source.contains(
            "local_unicast_conflict(cluster.interface.as_str(), &cluster.unicast_peers).await"
        ));
        assert!(source.contains("是本机接口 {} 上的地址，不能当对端"));
    }

    /// AGENTS §11 硬句 R-fb7efe1c：VIP 须与接口同网段、不得等于接口现有地址、失败一律 400
    /// `ha.invalid`（不静默截断）。
    #[test]
    fn vip_must_share_interface_subnet_and_reject_with_400_ha_invalid() {
        let iface_json = r#"[{"ifname":"br-lan","addr_info":[{"local":"192.168.5.1","prefixlen":24},{"local": "10.0.0.220","prefixlen":24},{"local":"fe80::1","prefixlen":64}]}]"#;
        assert_eq!(
            vip_subnet_conflict("br-lan", "192.168.5.100/24", "192.168.5.100", iface_json),
            None
        );
        assert_eq!(vip_subnet_conflict("br-lan", "10.0.0.231/24", "10.0.0.231", iface_json), None);
        let outside =
            vip_subnet_conflict("br-lan", "192.168.6.100/24", "192.168.6.100", iface_json)
                .expect("不同网段必须拒");
        assert!(outside.contains("同网段"), "{outside}");
        // 接口没有 IPv4 地址或读不到时也不能放行。
        assert!(
            vip_subnet_conflict(
                "br-lan",
                "192.168.5.100/24",
                "192.168.5.100",
                r#"[{"ifname":"br-lan","addr_info":[]}]"#
            )
            .is_some()
        );
        assert!(
            vip_subnet_conflict("br-lan", "192.168.5.100/24", "192.168.5.100", "not json")
                .is_some()
        );
        // /28 接口：10.0.0.15 在网段内，10.0.0.16 不在。
        let small = r#"[{"addr_info":[{"local":"10.0.0.1","prefixlen":28}]}]"#;
        assert_eq!(vip_subnet_conflict("br-lan", "10.0.0.15/28", "10.0.0.15", small), None);
        assert!(vip_subnet_conflict("br-lan", "10.0.0.16/28", "10.0.0.16", small).is_some());

        // 错误统一映射为 400 ha.invalid；认证口令超长也走同一映射，不截断。
        let err = LandscapeApiError::HaInvalid("VIP 不在接口网段内".into());
        assert_eq!(err.error_id(), "ha.invalid");
        assert_eq!(err.http_status().as_u16(), 400);
        let mut too_long = input();
        too_long.auth_pass = "123456789".into();
        let mapped = validate_input(&too_long).map_err(LandscapeApiError::HaInvalid).unwrap_err();
        assert_eq!(mapped.error_id(), "ha.invalid");
        assert_eq!(mapped.http_status().as_u16(), 400);

        let source = include_str!("ha.rs");
        let handler = source.split("pub async fn create_ha(").nth(1).unwrap();
        let handler = &handler[..handler.find("\n}\n").unwrap()];
        let validate_at =
            handler.find("validate_input(&input).map_err(LandscapeApiError::HaInvalid)?").unwrap();
        let subnet_at = handler
            .find("iface_subnet_conflict(cluster.interface.as_str(), &cluster.vip, &addr).await")
            .unwrap();
        let existing_at =
            handler.find("vip_already_present(cluster.interface.as_str(), &addr).await").unwrap();
        let write_at = handler.find("write_unit_and_enable(&cluster)").unwrap();
        assert!(validate_at < subnet_at && subnet_at < existing_at && existing_at < write_at);
    }

    /// AGENTS §11 硬句 R-12f46e2b：健康脚本写盘 0700、首行 shebang、只判 ostium.service；
    /// 开启时写脚本、关闭时删旧脚本，且都在 keepalived 校验之前。
    #[test]
    fn health_script_file_is_private_executable_and_written_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ostium-health.sh");
        write_health_script_at(&path).unwrap();
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.starts_with("#!/bin/sh\n"), "{body}");
        assert!(body.contains("systemctl is-active --quiet ostium.service"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "健康脚本必须 0700，现在是 {mode:o}");
        }

        let source = include_str!("ha.rs");
        let start = source.find("async fn write_unit_and_enable(").unwrap();
        let rest = &source[start..];
        let fn_body = &rest[..rest.find("\n}\n").unwrap()];
        let write_at =
            fn_body.find("if cluster.health_enabled {\n        write_health_script()?").unwrap();
        let remove_at = fn_body.find("fs::remove_file(HEALTH_SCRIPT_PATH)").unwrap();
        let check_at = fn_body.find("\"-t\"").unwrap();
        assert!(write_at < remove_at && remove_at < check_at);
        assert!(fn_body.contains("else if Path::new(HEALTH_SCRIPT_PATH).exists()"));
        assert!(source.contains("write_health_script_at(Path::new(HEALTH_SCRIPT_PATH))"));
    }

    #[test]
    fn fragment_declares_health_script_before_instance_without_weight() {
        let cluster = validate_input(&input()).unwrap();
        let fragment = render_fragment(&cluster);
        let script_at = fragment.find("vrrp_script ostium_health").expect("要写 vrrp_script");
        let instance_at = fragment.find("vrrp_instance OSTIUM").expect("要写实例");
        // keepalived 解析顺序要求全局 vrrp_script 块在实例之前。
        assert!(script_at < instance_at);
        assert!(fragment.contains("script \"/etc/keepalived/ostium-health.sh\""));
        assert!(fragment.contains("interval 5"));
        assert!(fragment.contains("timeout 3"));
        assert!(fragment.contains("fall 3"));
        assert!(fragment.contains("rise 2"));
        assert!(fragment.contains("track_script {"));
        assert!(fragment.contains("ostium_health\n"));
        // keepalived 2.3 起没有 global_defs 的 enable_script_security 就直接拒跑脚本（-t 即 SECURITY VIOLATION）。
        let security_at =
            fragment.find("enable_script_security\n").expect("要开 enable_script_security");
        assert!(security_at < script_at);
        // 不指定 script_user 时默认用户 keepalived_script 在 220 上不存在，track script 会被摘掉。
        assert!(fragment.contains("script_user root\n"));
        // 不带 weight：带 weight 只降权，死机仍可能持 VIP。
        assert!(!fragment.contains("weight"));
        // 没有对端时不能凭空写 unicast_peer。
        assert!(!fragment.contains("unicast_peer"));
    }

    #[test]
    fn fragment_writes_unicast_peers_and_can_skip_health() {
        let mut with_peers = input();
        with_peers.unicast_peers = Some(vec!["10.0.0.231".into(), "10.0.0.232".into()]);
        let fragment = render_fragment(&validate_input(&with_peers).unwrap());
        assert!(fragment.contains("unicast_peer {"));
        assert!(fragment.contains("        10.0.0.231\n"));
        assert!(fragment.contains("        10.0.0.232\n"));

        let mut no_health = input();
        no_health.health_enabled = Some(false);
        let fragment = render_fragment(&validate_input(&no_health).unwrap());
        assert!(!fragment.contains("vrrp_script"));
        assert!(!fragment.contains("track_script"));
        // 全局脚本安全开关只在要跑脚本时才有意义，关掉健康检查不该留 global_defs 块。
        assert!(!fragment.contains("enable_script_security"));
        // 关掉健康检查不影响 VIP 本身。
        assert!(fragment.contains("192.168.5.100/24 dev br-lan"));
    }

    #[test]
    fn health_script_judges_only_ostium_service() {
        let script = render_health_script();
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("systemctl is-active --quiet ostium.service"));
        // 不判端口、不判 WAN/DNS：换端口或某条 WAN 断都不该丢 VIP。
        assert!(!script.contains("/dev/tcp"));
        assert!(!script.contains("ping"));
    }

    #[test]
    fn script_state_comes_from_script_lines_only() {
        assert_eq!(script_state_from_journal(""), "unknown");
        // 服务在跑不等于脚本判过。
        assert_eq!(
            script_state_from_journal("VRRP_Instance(OSTIUM) Entering MASTER STATE\n"),
            "unknown"
        );
        assert_eq!(script_state_from_journal("VRRP_Script(ostium_health) succeeded\n"), "ok");
        // 真实措辞可能大写成 VRRP_Script、也可能是小写，一律按小写比对。
        assert_eq!(script_state_from_journal("vrrp_script(ostium_health) failed\n"), "fail");
        // 取最后一条：先失败后恢复要报 ok。
        assert_eq!(
            script_state_from_journal(
                "VRRP_Script(ostium_health) failed\nVRRP_Script(ostium_health) succeeded\n"
            ),
            "ok"
        );
        // 别的脚本的结论不能算到 ostium_health 头上。
        assert_eq!(script_state_from_journal("VRRP_Script(check_wan) failed\n"), "unknown");
    }
}
