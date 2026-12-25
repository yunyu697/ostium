//! 跨 VLAN mDNS 反射（L1）。
//!
//! mDNS 只在本广播域有效，访客 VLAN 里的手机看不到 LAN 的 AirPlay / 打印机。本模块把
//! 用户点过名的 mDNS 报文从一段搬到另一段，口径见 `docs/design/mdns-reflect-2026-12-25.md`：
//!
//! 1. **默认关闭**：没配置 / 配置坏了 / 白名单空 / 接口不足两个，都等于不反射；
//! 2. **只反射白名单服务**：报文里出现的每一个服务类型都要在白名单里，才转发；
//! 3. **不抢 5353**：不 bind、不 listen `0.0.0.0:5353`，只用 `AF_PACKET` 旁路收帧，
//!    本机已有的 avahi / mDNSResponder 照旧独占端口。
//!
//! 解析、白名单判定、去重都做成纯函数，套接字是唯一副作用，便于单测覆盖协议面。

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::CString;
use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{JsonBody, LandscapeApiResp};
use crate::error::{LandscapeApiError, LandscapeApiResult};

/// mDNS 固定端口与服务组播组（RFC 6762）。
const MDNS_PORT: u16 = 5353;
const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
/// IPv6 的 mDNS 组播组 `ff02::fb`（链路本地范围）。
const MDNS_GROUP_V6: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 0x00fb);
const ETH_P_IP: u16 = 0x0800;
const ETH_P_IPV6: u16 = 0x86dd;
/// 采集套接字按 `ETH_P_ALL` 收，IPv4/IPv6 在解析层分流；单开两个套接字会让
/// poll 表与 fd 生命周期翻倍，而这条路径上的多余帧只是被快速丢掉。
const ETH_P_ALL: u16 = 0x0003;
const ETH_P_8021Q: u16 = 0x8100;
/// mDNS 报文里的组播 TTL 固定 255，反射时保持同值。
const MDNS_TTL: i32 = 255;
/// `PACKET_OUTGOING`：本机自己发出去的帧。不丢它会在出口上再收一次，形成回环。
const PACKET_OUTGOING: u8 = 4;
/// `PACKET_IGNORE_OUTGOING`：让内核干脆不要把这些帧递给我们。
const PACKET_IGNORE_OUTGOING: libc::c_int = 23;

const STORE_VERSION: u32 = 1;
/// 参与反射的接口上限（一段一对就够用，不做全网状轰炸）。
const MAX_IFACES: usize = 8;
/// 白名单条目上限。
const MAX_WHITELIST: usize = 32;
/// 源设备允许列表条目上限。
const MAX_SOURCE_ACL: usize = 32;
/// 被来源 ACL 拒掉的的事件节流窗口：同一来源在这段时间内只记一条，
/// 否则一台不该反射的设备每秒几十条查询就能把 20 条日志占满。
const DENIED_LOG_SECS: u64 = 60;
const MAX_DENIED_LOG: usize = 128;
/// 去重窗口上限（秒）。
const MAX_CACHE_TTL_SECS: u64 = 60;
const DEFAULT_CACHE_TTL_SECS: u8 = 5;
/// 去重缓存表上限，超出按过期时间清最旧。
const MAX_CACHE_ENTRIES: usize = 2048;
/// 跨接口环路抑制窗口（秒）与表上限：窗口固定，不受 `cache_ttl_secs` 影响。
const LOOP_GUARD_SECS: u64 = 2;
const MAX_LOOP_ENTRIES: usize = 1024;
/// 设置页日志保留条数：只留最近这么多条，多的挤掉最旧的。
/// 「服务类型没被点名」和「去重命中」只计数不记事件，否则一个忙碌网段会把日志刷满。
const MAX_EVENTS: usize = 20;
/// supervisor 的对齐间隔：保存后最多 1 秒生效。
const RECONCILE_SECS: u64 = 1;
const MAX_PACKET: usize = 9000;
/// 单个套接字一次最多排空多少帧，避免一条忙口饿死其它口。
const DRAIN_PER_ROUND: usize = 32;

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// 口径：服务类型与白名单判定（纯函数）
// ---------------------------------------------------------------------------

/// 反射判定的结果。`Reflect` 之外的三态都要计入各自的统计口径。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// 报文里所有服务类型都在白名单里。
    Reflect,
    /// 报文里没有任何服务类型（普通 A/AAAA、主机名查询等），不在反射范围。
    NoService,
    /// 有服务类型没被点过名，整条丢弃。
    NotAllowed(Vec<String>),
}

/// 从一条已小写、无尾点的域名里认出服务类型：`_ipp._tcp`。
///
/// 只认「`_tcp` / `_udp` 前面一个标签 + 后面紧跟 `local`」这一种形态；
/// 子类型 `_printer._sub._ipp._tcp.local` 归到 `_ipp._tcp`，不要求用户再列子类型。
pub fn service_type_of(name: &str) -> Option<String> {
    let labels: Vec<&str> = name.split('.').collect();
    for i in 0..labels.len() {
        let label = labels[i];
        if label != "_tcp" && label != "_udp" {
            continue;
        }
        if i == 0 {
            continue;
        }
        let service = labels[i - 1];
        if !service.starts_with('_') || service.len() < 2 {
            continue;
        }
        // 后缀必须是 `local`，否则是 `_tcp.example.com` 这类普通域名，不当作 mDNS 服务类型。
        if labels.get(i + 1).copied() != Some("local") {
            continue;
        }
        return Some(format!("{service}.{label}"));
    }
    None
}

/// 报文里出现过的所有服务类型（去重、升序）。
pub fn service_types(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = names.iter().filter_map(|n| service_type_of(n)).collect();
    out.sort();
    out.dedup();
    out
}

/// 白名单条目归一化：`_AirPlay._TCP.local` → `_airplay._tcp`。
pub fn normalize_whitelist_entry(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    for i in 0..labels.len() {
        let label = labels[i];
        if label != "_tcp" && label != "_udp" {
            continue;
        }
        if i == 0 {
            continue;
        }
        let service = labels[i - 1];
        if !service.starts_with('_') || service.len() < 2 {
            return None;
        }
        // 允许带 `.local` 后缀，别的一律拒绝（`_x._tcp.example.com` 不是服务类型）。
        if labels.len() > i + 2 {
            return None;
        }
        if labels.len() == i + 2 && labels[i + 1] != "local" {
            return None;
        }
        return Some(format!("{service}.{label}"));
    }
    None
}

/// MAC 归一化：`AA-BB-CC-DD-EE-FF` / `aabb.ccdd.eeff` / `aabbccddeeff` → `aa:bb:cc:dd:ee:ff`。
///
/// 全零与广播不是合法的源地址，直接拒绝——它们只可能来自伪造或链路异常，
/// 收进来做「允许列表」只会让人以为放行了某台真实设备。
pub fn normalize_mac(raw: &str) -> Option<String> {
    let mut hex = String::with_capacity(12);
    for ch in raw.trim().chars() {
        match ch {
            ':' | '-' | '.' | ' ' => continue,
            c if c.is_ascii_hexdigit() => hex.push(c.to_ascii_lowercase()),
            _ => return None,
        }
    }
    if hex.len() != 12 {
        return None;
    }
    let octets: Vec<u8> = (0..6)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16))
        .collect::<Result<_, _>>()
        .ok()?;
    if octets.iter().all(|b| *b == 0) || octets.iter().all(|b| *b == 0xff) {
        return None;
    }
    Some(octets.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"))
}

/// 源设备准入模式。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceAclMode {
    /// 不按来源过滤（默认）。
    #[default]
    Open,
    /// 只反射允许列表内 MAC 发来的报文，其余整条丢弃。
    Allowlist,
}

impl SourceAclMode {
    /// 从线上字符串解析。**刻意不用 serde 枚举反序列化**：反序列化失败走的是
    /// 框架的 `request.invalid_body`（422 + 英文内部措辞），保存接口的非法取值
    /// 应当统一回 `mdns_reflect.invalid`（400 + 中文可读原因）。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "allowlist" => Some(Self::Allowlist),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Allowlist => "allowlist",
        }
    }
}

/// 源设备准入。`entries` 恒为归一化后的小写 MAC，`mode` 恒为 `open`/`allowlist`。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct SourceAcl {
    #[serde(default = "default_source_acl_mode")]
    pub mode: String,
    #[serde(default)]
    pub entries: Vec<String>,
}

fn default_source_acl_mode() -> String {
    SourceAclMode::Open.as_str().to_string()
}

impl Default for SourceAcl {
    fn default() -> Self {
        Self {
            mode: default_source_acl_mode(),
            entries: Vec::new(),
        }
    }
}

impl SourceAcl {
    /// 这台来源能不能进。`mac` 为 `None`（链路层头读不到源地址）时严格按拒处理。
    pub fn allows(&self, mac: Option<&[u8; 6]>) -> bool {
        match SourceAclMode::parse(&self.mode).unwrap_or_default() {
            SourceAclMode::Open => true,
            SourceAclMode::Allowlist => match mac {
                Some(bytes) => {
                    let key =
                        bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":");
                    self.entries.iter().any(|e| e == &key)
                }
                None => false,
            },
        }
    }
}

/// 白名单判定：报文里的每一个服务类型都在白名单里才放行。
pub fn decide(names: &[String], whitelist: &[String]) -> Decision {
    let services = service_types(names);
    if services.is_empty() {
        return Decision::NoService;
    }
    let allowed: HashSet<&str> = whitelist.iter().map(|s| s.as_str()).collect();
    let blocked: Vec<String> =
        services.iter().filter(|s| !allowed.contains(s.as_str())).cloned().collect();
    if blocked.is_empty() { Decision::Reflect } else { Decision::NotAllowed(blocked) }
}

// ---------------------------------------------------------------------------
// DNS 报文解析
// ---------------------------------------------------------------------------

/// 读一个域名（支持压缩指针），返回（小写无尾点名字，原始位置上名字之后的偏移）。
fn read_name(packet: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut pos = start;
    let mut after: Option<usize> = None;
    let mut jumps = 0usize;
    let mut total = 0usize;
    loop {
        let len = *packet.get(pos)? as usize;
        if len == 0 {
            pos += 1;
            if after.is_none() {
                after = Some(pos);
            }
            break;
        }
        if len & 0xc0 == 0xc0 {
            let second = *packet.get(pos + 1)? as usize;
            let pointer = ((len & 0x3f) << 8) | second;
            if after.is_none() {
                after = Some(pos + 2);
            }
            jumps += 1;
            // 恶意/坏报文可能自指，给跳转次数一个上限。
            if jumps > 32 {
                return None;
            }
            pos = pointer;
            continue;
        }
        if len & 0xc0 != 0 {
            return None;
        }
        let end = pos.checked_add(1 + len)?;
        let slice = packet.get(pos + 1..end)?;
        let label = String::from_utf8_lossy(slice).to_ascii_lowercase();
        total += label.len() + 1;
        if total > 255 {
            return None;
        }
        labels.push(label);
        pos = end;
    }
    Some((labels.join("."), after.unwrap_or(pos)))
}

/// 抽出报文里所有域名：问题名 + 各记录的 owner 名 + PTR/NS/CNAME/SRV 指向的目标名。
pub fn extract_names(packet: &[u8]) -> Option<Vec<String>> {
    if packet.len() < 12 {
        return None;
    }
    let qd = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let an = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let ns = u16::from_be_bytes([packet[8], packet[9]]) as usize;
    let ar = u16::from_be_bytes([packet[10], packet[11]]) as usize;
    // 超出这个规模的 mDNS 报文本来就是异常，直接不解析。
    if qd > 64 || an + ns + ar > 128 {
        return None;
    }
    let mut names = Vec::new();
    let mut pos = 12;
    for _ in 0..qd {
        let (name, after) = read_name(packet, pos)?;
        names.push(name);
        pos = after.checked_add(4)?;
        if pos > packet.len() {
            return None;
        }
    }
    for _ in 0..(an + ns + ar) {
        let (name, after) = read_name(packet, pos)?;
        names.push(name);
        let fixed = packet.get(after..after + 10)?;
        let rtype = u16::from_be_bytes([fixed[0], fixed[1]]);
        let rdlen = u16::from_be_bytes([fixed[8], fixed[9]]) as usize;
        let rdata = after + 10;
        let end = rdata.checked_add(rdlen)?;
        if end > packet.len() {
            return None;
        }
        match rtype {
            // NS / CNAME / PTR 的 rdata 本身就是域名。
            2 | 5 | 12 => {
                if let Some((target, _)) = read_name(packet, rdata) {
                    names.push(target);
                }
            }
            // SRV：prio(2) weight(2) port(2) 之后是目标主机名。
            33 => {
                if rdlen > 6
                    && let Some((target, _)) = read_name(packet, rdata + 6)
                {
                    names.push(target);
                }
            }
            _ => {}
        }
        pos = end;
    }
    Some(names)
}

/// 报文所属地址族。事件与去重键都要带它：同一条载荷在 v4 与 v6 上各来一次是两件事。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MdnsFamily {
    V4,
    V6,
}

impl MdnsFamily {
    pub fn as_str(self) -> &'static str {
        match self {
            MdnsFamily::V4 => "v4",
            MdnsFamily::V6 => "v6",
        }
    }
}

/// 从以太网帧里取出 mDNS 载荷：IPv4 / IPv6 + UDP，目的端口 5353。
pub fn mdns_payload(frame: &[u8]) -> Option<(&[u8], MdnsFamily)> {
    if frame.len() < 14 {
        return None;
    }
    let mut ethertype = u16::from_be_bytes([frame[12], frame[13]]);
    let mut offset = 14usize;
    if ethertype == ETH_P_8021Q {
        if frame.len() < 18 {
            return None;
        }
        ethertype = u16::from_be_bytes([frame[16], frame[17]]);
        offset = 18;
    }
    match ethertype {
        ETH_P_IP => payload_v4(frame.get(offset..)?).map(|p| (p, MdnsFamily::V4)),
        ETH_P_IPV6 => payload_v6(frame.get(offset..)?).map(|p| (p, MdnsFamily::V6)),
        _ => None,
    }
}

fn payload_v4(ip: &[u8]) -> Option<&[u8]> {
    if ip.len() < 20 || ip[0] >> 4 != 4 {
        return None;
    }
    let ihl = ((ip[0] & 0x0f) as usize) * 4;
    if ihl < 20 || ip.len() < ihl + 8 || ip[9] != libc::IPPROTO_UDP as u8 {
        return None;
    }
    let total_len = u16::from_be_bytes([ip[2], ip[3]]) as usize;
    let udp = ip.get(ihl..)?;
    if u16::from_be_bytes([udp[2], udp[3]]) != MDNS_PORT {
        return None;
    }
    let declared = (u16::from_be_bytes([udp[4], udp[5]]) as usize).checked_sub(8)?;
    // 以太网最小帧会补零，截到 IP 总长与 UDP 声明长度里较小的那个。
    let capped = total_len.saturating_sub(ihl).saturating_sub(8).min(udp.len() - 8);
    let len = declared.min(capped);
    if len == 0 {
        return None;
    }
    Some(&udp[8..8 + len])
}

/// IPv6：固定 40 字节头。扩展头（逐跳、路由、分片）一律不处理——mDNS 不走它们，
/// 认到非 UDP 的 next header 就当场放弃，不做「尽力猜偏移」。
fn payload_v6(ip: &[u8]) -> Option<&[u8]> {
    if ip.len() < 40 || ip[0] >> 4 != 6 {
        return None;
    }
    if ip[6] != libc::IPPROTO_UDP as u8 {
        return None;
    }
    let payload_len = u16::from_be_bytes([ip[4], ip[5]]) as usize;
    if payload_len < 8 {
        return None;
    }
    let udp = ip.get(40..)?.get(..payload_len.min(ip.len() - 40))?;
    if u16::from_be_bytes([udp[2], udp[3]]) != MDNS_PORT {
        return None;
    }
    let declared = (u16::from_be_bytes([udp[4], udp[5]]) as usize).checked_sub(8)?;
    let capped = payload_len.saturating_sub(8).min(udp.len() - 8);
    let len = declared.min(capped);
    if len == 0 {
        return None;
    }
    Some(&udp[8..8 + len])
}

// ---------------------------------------------------------------------------
// 配置与存储
// ---------------------------------------------------------------------------

/// 反射配置。默认全空 = 关闭。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct MdnsReflectConfig {
    /// 总开关，默认关闭。
    pub enabled: bool,
    /// 参与反射的接口（≥2 才能开启）。
    pub ifaces: Vec<String>,
    /// 服务类型白名单，形如 `_airplay._tcp`；开启时不能为空。
    pub whitelist: Vec<String>,
    /// 去重窗口（秒，0–60，0 = 不去重）。
    pub cache_ttl_secs: u8,
    /// 源设备准入：默认不过滤；改成允许列表后只有列表内设备会被反射。
    #[serde(default)]
    pub source_acl: SourceAcl,
}

impl Default for MdnsReflectConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            ifaces: Vec::new(),
            whitelist: Vec::new(),
            cache_ttl_secs: DEFAULT_CACHE_TTL_SECS,
            source_acl: SourceAcl::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConfigFile {
    version: u32,
    #[serde(default)]
    config: MdnsReflectConfig,
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            version: STORE_VERSION,
            config: MdnsReflectConfig::default(),
        }
    }
}

fn config_path(home_path: &Path) -> PathBuf {
    home_path.join("mdns_reflect.json")
}

fn load_state(path: &Path) -> ConfigFile {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<ConfigFile>(&bytes) {
            Ok(mut file) => {
                file.version = STORE_VERSION;
                file
            }
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "mdns reflect config is invalid; starting disabled");
                ConfigFile::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ConfigFile::default(),
        Err(error) => {
            tracing::error!(%error, path = %path.display(), "read mdns reflect config failed");
            ConfigFile::default()
        }
    }
}

fn persist(path: &Path, config: &MdnsReflectConfig) -> Result<(), LandscapeApiError> {
    let Some(dir) = path.parent() else {
        return Err(LandscapeApiError::MdnsReflectStore("配置路径没有父目录".into()));
    };
    std::fs::create_dir_all(dir)
        .map_err(|e| LandscapeApiError::MdnsReflectStore(format!("创建配置目录失败：{e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let file = ConfigFile { version: STORE_VERSION, config: config.clone() };
    let bytes = serde_json::to_vec_pretty(&file)
        .map_err(|e| LandscapeApiError::MdnsReflectStore(format!("序列化配置失败：{e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| LandscapeApiError::MdnsReflectStore(format!("写临时配置失败：{e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
        .map_err(|e| LandscapeApiError::MdnsReflectStore(format!("替换配置失败：{e}")))?;
    Ok(())
}

/// 读一眼内核当前有哪些网卡（校验接口名用；单测可注入）。
fn live_ifaces() -> Vec<String> {
    match std::fs::read_dir("/sys/class/net") {
        Ok(entries) => entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

/// 接口链路状态：只有 `up` 的接口才可能真的收发，其余原样回给界面。
fn iface_operstate(name: &str) -> String {
    match std::fs::read_to_string(format!("/sys/class/net/{name}/operstate")) {
        Ok(text) => {
            let state = text.trim();
            if state.is_empty() { "unknown".to_string() } else { state.to_string() }
        }
        Err(_) => "unknown".to_string(),
    }
}

/// 候选接口清单：给设置页选参与反射的接口，只读展示，不参与判定。
fn candidates_view(config: &MdnsReflectConfig, ifaces: &[IfaceRuntime]) -> Vec<MdnsIfaceCandidate> {
    let mut names = live_ifaces();
    // 已配置但当前内核里没有的接口也要出现，否则界面会「悄悄少一项」。
    for name in &config.ifaces {
        if !names.iter().any(|n| n == name) {
            names.push(name.clone());
        }
    }
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| MdnsIfaceCandidate {
            selected: config.ifaces.iter().any(|n| n == &name),
            capturing: ifaces.iter().any(|i| i.name == name && i.fd >= 0),
            ipv4: iface_ipv4(&name).map(|ip| ip.to_string()),
            ipv6: iface_ipv6(&name).map(|ip| ip.to_string()),
            state: iface_operstate(&name),
            name,
        })
        .collect()
}

type IfaceLister = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// 配置仓库：校验 + 原子落盘 + 版本号（供反射线程对齐）。
pub struct MdnsReflectStore {
    path: PathBuf,
    config: RwLock<MdnsReflectConfig>,
    generation: AtomicU64,
    iface_lister: IfaceLister,
}

impl MdnsReflectStore {
    pub fn new(home_path: PathBuf) -> Self {
        Self::with_iface_lister(home_path, Arc::new(live_ifaces))
    }

    pub fn with_iface_lister(home_path: PathBuf, iface_lister: IfaceLister) -> Self {
        let path = config_path(&home_path);
        let file = load_state(&path);
        Self {
            path,
            config: RwLock::new(file.config),
            generation: AtomicU64::new(1),
            iface_lister,
        }
    }

    pub fn config(&self) -> MdnsReflectConfig {
        match self.config.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// 校验并保存配置，成功后立刻让反射线程按新配置对齐。
    pub fn apply(&self, input: MdnsReflectConfig) -> Result<MdnsReflectConfig, LandscapeApiError> {
        let config = self.validate(input)?;
        persist(&self.path, &config)?;
        {
            let mut guard = match self.config.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *guard = config.clone();
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        Ok(config)
    }

    /// 校验口径都写在这里，API 与单测共用一份。
    pub fn validate(
        &self,
        input: MdnsReflectConfig,
    ) -> Result<MdnsReflectConfig, LandscapeApiError> {
        if input.cache_ttl_secs as u64 > MAX_CACHE_TTL_SECS {
            return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                "去重窗口只能是 0–{MAX_CACHE_TTL_SECS} 秒"
            )));
        }

        let known: HashSet<String> = (self.iface_lister)().into_iter().collect();
        let mut ifaces: Vec<String> = Vec::new();
        for raw in &input.ifaces {
            let name = raw.trim().to_string();
            if name.is_empty() {
                continue;
            }
            if name == "lo" {
                return Err(LandscapeApiError::MdnsReflectInvalid(
                    "loopback 不参与 mDNS 反射".into(),
                ));
            }
            if name.len() > 32 || name.chars().any(|c| c.is_control() || c == '/') {
                return Err(LandscapeApiError::MdnsReflectInvalid(format!("接口名不合法：{name}")));
            }
            if !known.is_empty() && !known.contains(&name) {
                return Err(LandscapeApiError::MdnsReflectInvalid(format!("接口不存在：{name}")));
            }
            if !ifaces.contains(&name) {
                ifaces.push(name);
            }
        }
        if ifaces.len() > MAX_IFACES {
            return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                "参与反射的接口最多 {MAX_IFACES} 个"
            )));
        }

        let mut whitelist: Vec<String> = Vec::new();
        for raw in &input.whitelist {
            if raw.trim().is_empty() {
                continue;
            }
            let Some(entry) = normalize_whitelist_entry(raw) else {
                return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                    "白名单条目 {raw} 不是服务类型，应形如 _airplay._tcp"
                )));
            };
            if !whitelist.contains(&entry) {
                whitelist.push(entry);
            }
        }
        if whitelist.len() > MAX_WHITELIST {
            return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                "白名单最多 {MAX_WHITELIST} 条"
            )));
        }

        let Some(mode) = SourceAclMode::parse(&input.source_acl.mode) else {
            return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                "来源设备模式只支持 open / allowlist，收到 {}",
                input.source_acl.mode
            )));
        };
        let mut source_acl = SourceAcl {
            mode: mode.as_str().to_string(),
            entries: Vec::new(),
        };
        for raw in &input.source_acl.entries {
            if raw.trim().is_empty() {
                continue;
            }
            let Some(entry) = normalize_mac(raw) else {
                return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                    "来源设备 {raw} 不是 MAC 地址，应形如 aa:bb:cc:dd:ee:ff"
                )));
            };
            if !source_acl.entries.contains(&entry) {
                source_acl.entries.push(entry);
            }
        }
        if source_acl.entries.len() > MAX_SOURCE_ACL {
            return Err(LandscapeApiError::MdnsReflectInvalid(format!(
                "来源设备最多 {MAX_SOURCE_ACL} 条"
            )));
        }
        // 允许列表为空等于「谁都不放行」，与其让人在日志里找原因，不如保存时就拒绝。
        if mode == SourceAclMode::Allowlist && source_acl.entries.is_empty() {
            return Err(LandscapeApiError::MdnsReflectInvalid(
                "只允许列表内设备时至少要有一台，否则不会有任何报文被反射".into(),
            ));
        }

        if input.enabled {
            if ifaces.len() < 2 {
                return Err(LandscapeApiError::MdnsReflectInvalid(
                    "开启反射至少要选两个接口（一进一出）".into(),
                ));
            }
            if whitelist.is_empty() {
                return Err(LandscapeApiError::MdnsReflectInvalid(
                    "开启反射至少要选一个服务类型，否则不会反射任何报文".into(),
                ));
            }
        }

        Ok(MdnsReflectConfig {
            enabled: input.enabled,
            ifaces,
            whitelist,
            cache_ttl_secs: input.cache_ttl_secs,
            source_acl,
        })
    }
}

// ---------------------------------------------------------------------------
// 运行态
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MdnsIfaceState {
    pub name: String,
    /// 采集套接字是否已建立。
    pub capturing: bool,
    /// 从该接口收到的 mDNS 报文条数。
    pub packets: u64,
    /// 该接口作为出口时的 IPv4 地址（没有 IPv4 时为空）。
    pub ipv4: Option<String>,
    /// 该接口的 IPv6 地址，优先链路本地（`ff02::fb` 靠它出去）；没有则为空。
    pub ipv6: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct MdnsReflectStats {
    /// 收到的 mDNS 报文总数（IPv4 + IPv6）。
    pub seen: u64,
    /// 其中 IPv6 的条数；`seen - seen_ipv6` 即 IPv4。
    pub seen_ipv6: u64,
    /// 实际转发出去的报文条数（一帧转发给 N 个出口算 N）。
    pub reflected: u64,
    /// 其中经 IPv6 发出去的条数。
    pub reflected_ipv6: u64,
    pub dropped_no_service: u64,
    pub dropped_not_allowed: u64,
    /// 来源不在允许列表（仅 `source_acl.mode=allowlist` 时会增长）。
    pub dropped_source: u64,
    pub dropped_cache: u64,
    pub dropped_parse: u64,
    pub dropped_send: u64,
    pub last_reflected_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MdnsReflectView {
    pub config: MdnsReflectConfig,
    /// 至少有一个采集套接字在建。
    pub running: bool,
    /// 恒定 false：本模块从不 bind 5353，只旁路收帧。
    pub binds_5353: bool,
    /// 恒定 true：IPv4（`224.0.0.251`）与 IPv6（`ff02::fb`）两族都反射。
    pub ipv6_reflect: bool,
    pub ifaces: Vec<MdnsIfaceState>,
    pub stats: MdnsReflectStats,
    /// 最近事件（新的在前，最多 20 条）。
    pub events: Vec<MdnsReflectEvent>,
    /// 内核当前可选的接口，给设置页做候选清单，省得前端另拉一套接口表。
    pub candidates: Vec<MdnsIfaceCandidate>,
    pub notes: Vec<String>,
    pub collected_at: i64,
}

/// 一条最近事件。`kind` 用固定字符串，前端按 kind 决定文案与语气。
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, Eq)]
pub struct MdnsReflectEvent {
    /// `reflected` / `not_allowed` / `denied_source` / `parse_error` / `send_error` / `iface_error`。
    pub kind: String,
    /// 发生时间（Unix 秒）。
    pub at: i64,
    /// 入接口（出错事件里是出错的那个接口）。
    pub iface: String,
    /// 入包的地址族：`v4` / `v6`。接口类错误没有报文，记 `-`。
    pub family: String,
    /// 服务类型（逗号分隔）或错误原文；`reflected` 时是被搬的服务类型。
    pub detail: String,
    /// 实际转发到的出口接口。
    pub targets: Vec<String>,
}

impl MdnsReflectEvent {
    fn new(
        kind: &str,
        at: i64,
        iface: &str,
        family: &str,
        detail: String,
        targets: Vec<String>,
    ) -> Self {
        Self {
            kind: kind.to_string(),
            at,
            iface: iface.to_string(),
            family: family.to_string(),
            detail,
            targets,
        }
    }
}

/// 接口候选：设置页只读展示，不参与反射判定。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MdnsIfaceCandidate {
    pub name: String,
    /// `up` / `down` / `unknown`，取自 `/sys/class/net/<name>/operstate`。
    pub state: String,
    pub ipv4: Option<String>,
    /// 该接口的 IPv6 地址（优先链路本地）；没有则为空，可作 v4 出口但作不了 v6 出口。
    pub ipv6: Option<String>,
    /// 已经在反射配置里的接口。
    pub selected: bool,
    /// 已经是采集口。
    pub capturing: bool,
}

struct IfaceRuntime {
    name: String,
    fd: libc::c_int,
    /// 接口索引：IPv6 组播的出口与 scope 都要它。
    index: u32,
    ipv4: Option<Ipv4Addr>,
    /// 优先链路本地地址；`ff02::fb` 没有 scope 出不去。
    ipv6: Option<Ipv6Addr>,
    packets: u64,
    last_error: Option<String>,
}

/// 一个转发出口。v4 用源地址选接口，v6 用 ifindex（链路本地组播离不开 scope）。
enum Exit {
    V4(Ipv4Addr),
    V6(u32),
}

/// 跨接口环路抑制：同一份载荷在一个固定窗口内只转发一次。
///
/// 按接口计键的 `cache` 拦不住环路——自己转出去的帧从另一张网卡再进来时
/// 入口 fd 已经变了，键也就变了。两个接口互连（veth 对、软件网桥成环）时
/// 会变成自己吃自己的播storm；这个窗口与用户可调的 `cache_ttl_secs`
/// 无关，所以窗口设成 0 也炸不了。
struct LoopGuard {
    seen: HashMap<u64, Instant>,
    window: Duration,
}

impl LoopGuard {
    fn new(window: Duration) -> Self {
        Self { seen: HashMap::new(), window }
    }

    /// 窗口内没见过就放行并记账，见过就拒。
    fn allow(&mut self, key: u64, now: Instant) -> bool {
        if self.seen.len() >= MAX_LOOP_ENTRIES {
            let window = self.window;
            self.prune(now, window, true);
        }
        match self.seen.get(&key) {
            Some(at) if now.duration_since(*at) < self.window => false,
            _ => {
                self.seen.insert(key, now);
                true
            }
        }
    }

    fn prune(&mut self, now: Instant, window: Duration, force: bool) {
        self.seen.retain(|_, at| now.duration_since(*at) < window);
        if force && self.seen.len() >= MAX_LOOP_ENTRIES {
            // 全是窗口内的活条目时按时间戳丢一半，保证有界。
            let mut stamps: Vec<Instant> = self.seen.values().copied().collect();
            stamps.sort_unstable();
            let cutoff = stamps[stamps.len() / 2];
            self.seen.retain(|_, at| *at > cutoff);
        }
    }
}

struct Inner {
    generation: u64,
    enabled: bool,
    ifaces: Vec<IfaceRuntime>,
    stats: MdnsReflectStats,
    cache: HashMap<u64, Instant>,
    loop_guard: LoopGuard,
    send_fd: libc::c_int,
    send_fd_v6: libc::c_int,
    last_error: Option<String>,
    /// 最近事件环形缓冲，新的在前。
    events: VecDeque<MdnsReflectEvent>,
    /// 被来源 ACL 拒掉的来源 → 上次记事件的时刻（节流用，有界）。
    denied_log: HashMap<[u8; 6], Instant>,
}

impl Inner {
    fn new() -> Self {
        Self {
            generation: 0,
            enabled: false,
            ifaces: Vec::new(),
            stats: MdnsReflectStats::default(),
            cache: HashMap::new(),
            loop_guard: LoopGuard::new(Duration::from_secs(LOOP_GUARD_SECS)),
            send_fd: -1,
            send_fd_v6: -1,
            last_error: None,
            events: VecDeque::new(),
            denied_log: HashMap::new(),
        }
    }

    /// 这个来源这次该不该记一条拒收事件：窗口内见过就只计数不记事件。
    fn should_log_denied(&mut self, mac: Option<&[u8; 6]>, now: Instant) -> bool {
        let window = Duration::from_secs(DENIED_LOG_SECS);
        if self.denied_log.len() >= MAX_DENIED_LOG {
            self.denied_log.retain(|_, at| now.duration_since(*at) < window);
            if self.denied_log.len() >= MAX_DENIED_LOG {
                // 全在窗口内（一台扫描器瞬间换了 128 个源 MAC）：按时间戳丢最旧的一半。
                let mut stamps: Vec<Instant> = self.denied_log.values().copied().collect();
                stamps.sort_unstable();
                let cutoff = stamps[stamps.len() / 2];
                self.denied_log.retain(|_, at| *at > cutoff);
            }
        }
        let key = mac.copied().unwrap_or([0u8; 6]);
        match self.denied_log.get(&key) {
            Some(at) if now.duration_since(*at) < window => false,
            _ => {
                self.denied_log.insert(key, now);
                true
            }
        }
    }

    /// 记一条最近事件；超出上限时丢最旧的。只记「有信息量」的结果，
    /// 「没点名」与「去重命中」只进计数，避免刷满日志。
    fn push_event(&mut self, event: MdnsReflectEvent) {
        self.events.push_front(event);
        while self.events.len() > MAX_EVENTS {
            self.events.pop_back();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        for iface in &self.ifaces {
            unsafe { libc::close(iface.fd) };
        }
        if self.send_fd >= 0 {
            unsafe { libc::close(self.send_fd) };
        }
        if self.send_fd_v6 >= 0 {
            unsafe { libc::close(self.send_fd_v6) };
        }
    }
}

/// 反射服务：一个 supervisor 线程负责「配置 → 套接字」对齐与收包转发。
pub struct MdnsReflectService {
    store: Arc<MdnsReflectStore>,
    inner: Arc<Mutex<Inner>>,
    started: AtomicBool,
}

impl MdnsReflectService {
    pub fn new(store: Arc<MdnsReflectStore>) -> Self {
        Self {
            store,
            inner: Arc::new(Mutex::new(Inner::new())),
            started: AtomicBool::new(false),
        }
    }

    /// 保存配置并立刻对齐一次，返回保存后的状态视图。
    pub fn save(&self, config: MdnsReflectConfig) -> Result<MdnsReflectView, LandscapeApiError> {
        self.store.apply(config)?;
        self.reconcile();
        Ok(self.view())
    }

    pub fn view(&self) -> MdnsReflectView {
        let config = self.store.config();
        let guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut ifaces: Vec<MdnsIfaceState> = guard
            .ifaces
            .iter()
            .map(|i| MdnsIfaceState {
                name: i.name.clone(),
                capturing: i.fd >= 0,
                packets: i.packets,
                ipv4: i.ipv4.map(|ip| ip.to_string()),
                ipv6: i.ipv6.map(|ip| ip.to_string()),
                last_error: i.last_error.clone(),
            })
            .collect();
        ifaces.sort_by(|a, b| a.name.cmp(&b.name));

        let mut notes = Vec::new();
        if !config.enabled {
            notes.push("反射已关闭（默认关闭，不会转发任何 mDNS 报文）".to_string());
        }
        if config.whitelist.is_empty() {
            notes.push("白名单为空：任何服务类型都不会被反射".to_string());
        }
        if config.ifaces.len() < 2 {
            notes.push("参与接口少于两个，无法跨网段反射".to_string());
        }
        if SourceAclMode::parse(&config.source_acl.mode) == Some(SourceAclMode::Allowlist) {
            notes.push(format!(
                "只反射允许列表内的 {} 台设备，其余来源整条丢弃",
                config.source_acl.entries.len()
            ));
        }
        if config.ifaces.iter().any(|name| {
            guard.ifaces.iter().find(|i| &i.name == name).map(|i| i.ipv4.is_none()).unwrap_or(true)
        }) {
            notes.push("有接口没有 IPv4 地址，只能收不能发".to_string());
        }
        if config.ifaces.iter().any(|name| {
            guard.ifaces.iter().find(|i| &i.name == name).map(|i| i.ipv6.is_none()).unwrap_or(true)
        }) {
            notes.push("有接口没有 IPv6 地址，只能收不能发（IPv6）".to_string());
        }
        if let Some(err) = &guard.last_error {
            notes.push(format!("最近一次错误：{err}"));
        }

        let candidates = candidates_view(&config, &guard.ifaces);
        let events: Vec<MdnsReflectEvent> = guard.events.iter().cloned().collect();

        MdnsReflectView {
            config,
            running: guard.ifaces.iter().any(|i| i.fd >= 0),
            binds_5353: false,
            ipv6_reflect: true,
            ifaces,
            stats: guard.stats.clone(),
            events,
            candidates,
            notes,
            collected_at: now_secs(),
        }
    }

    /// 清空最近事件，返回清空后的视图（不动计数，计数器是累计值）。
    pub fn clear_events(&self) -> MdnsReflectView {
        {
            let mut guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.events.clear();
        }
        self.view()
    }

    /// 起 supervisor 线程（重复调用无副作用）。
    pub fn start(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let service = Arc::clone(self);
        std::thread::Builder::new()
            .name("mdns-reflect".to_string())
            .spawn(move || service.run())
            .ok();
    }

    fn run(&self) {
        loop {
            self.reconcile();
            self.pump();
        }
    }

    /// 让套接字与配置对齐：开关、接口集合、出口地址。配置没变就什么都不做。
    fn reconcile(&self) {
        let config = self.store.config();
        let generation = self.store.generation();
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let desired: Vec<String> = if config.enabled { config.ifaces.clone() } else { Vec::new() };
        let current: Vec<String> = guard.ifaces.iter().map(|i| i.name.clone()).collect();
        if guard.generation == generation && current == desired {
            // 配置没变也要看一眼地址：接口晚于配置拿到 IPv4（DHCP 还没回、网桥刚起）时，
            // 不能要求用户再保存一次才肯当出口。地址变了就地更新，不重建套接字。
            for iface in guard.ifaces.iter_mut() {
                let live = iface_ipv4(&iface.name);
                if live != iface.ipv4 {
                    iface.ipv4 = live;
                }
                let live6 = iface_ipv6(&iface.name);
                if live6 != iface.ipv6 {
                    iface.ipv6 = live6;
                }
            }
            return;
        }
        for iface in guard.ifaces.drain(..) {
            unsafe { libc::close(iface.fd) };
        }
        if guard.send_fd >= 0 {
            unsafe { libc::close(guard.send_fd) };
            guard.send_fd = -1;
        }
        if guard.send_fd_v6 >= 0 {
            unsafe { libc::close(guard.send_fd_v6) };
            guard.send_fd_v6 = -1;
        }
        guard.enabled = config.enabled;
        guard.generation = generation;
        guard.last_error = None;

        if !config.enabled {
            return;
        }
        match open_send_socket() {
            Ok(fd) => guard.send_fd = fd,
            Err(err) => {
                guard.last_error = Some(err.clone());
                guard.push_event(MdnsReflectEvent::new(
                    "iface_error",
                    now_secs(),
                    "",
                    "-",
                    format!("发送套接字建立失败：{err}"),
                    Vec::new(),
                ));
            }
        }
        match open_send_socket_v6() {
            Ok(fd) => guard.send_fd_v6 = fd,
            Err(err) => {
                guard.last_error = Some(err.clone());
                guard.push_event(MdnsReflectEvent::new(
                    "iface_error",
                    now_secs(),
                    "",
                    "-",
                    format!("IPv6 发送套接字建立失败：{err}"),
                    Vec::new(),
                ));
            }
        }
        for name in &desired {
            let ipv4 = iface_ipv4(name);
            let ipv6 = iface_ipv6(name);
            match open_capture_socket(name) {
                Ok(fd) => guard.ifaces.push(IfaceRuntime {
                    name: name.clone(),
                    fd,
                    index: iface_index(name).unwrap_or(0),
                    ipv4,
                    ipv6,
                    packets: 0,
                    last_error: None,
                }),
                Err(err) => {
                    tracing::warn!(iface = %name, %err, "mdns reflect capture socket failed");
                    guard.push_event(MdnsReflectEvent::new(
                        "iface_error",
                        now_secs(),
                        name,
                        "-",
                        err.clone(),
                        Vec::new(),
                    ));
                    guard.ifaces.push(IfaceRuntime {
                        name: name.clone(),
                        fd: -1,
                        index: iface_index(name).unwrap_or(0),
                        ipv4,
                        ipv6,
                        packets: 0,
                        last_error: Some(err),
                    });
                }
            }
        }
    }

    /// 一轮收包：poll 等 1 秒，把就绪的接口排空，按口径决定是否转发。
    fn pump(&self) {
        let mut fds: Vec<libc::pollfd> = Vec::new();
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for iface in &guard.ifaces {
                if iface.fd >= 0 {
                    fds.push(libc::pollfd { fd: iface.fd, events: libc::POLLIN, revents: 0 });
                }
            }
        }
        if fds.is_empty() {
            std::thread::sleep(Duration::from_secs(RECONCILE_SECS));
            return;
        }
        let ready = unsafe {
            libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, (RECONCILE_SECS * 1000) as i32)
        };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                return;
            }
            let mut guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.last_error = Some(format!("poll 失败：{err}"));
            std::thread::sleep(Duration::from_secs(RECONCILE_SECS));
            return;
        }
        if ready == 0 {
            self.prune_cache();
            return;
        }
        let mut buf = vec![0u8; MAX_PACKET];
        for slot in &fds {
            if slot.revents & libc::POLLIN == 0 {
                continue;
            }
            for _ in 0..DRAIN_PER_ROUND {
                if !self.read_one(slot.fd, &mut buf) {
                    break;
                }
            }
        }
        self.prune_cache();
    }

    /// 收一帧并处理。返回 false 表示这个套接字这一轮读完了。
    fn read_one(&self, fd: libc::c_int, buf: &mut [u8]) -> bool {
        let mut addr: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
        let mut addr_len = std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t;
        let n = unsafe {
            libc::recvfrom(
                fd,
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
                0,
                &mut addr as *mut libc::sockaddr_ll as *mut libc::sockaddr,
                &mut addr_len,
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            // 超时 / 被打断都是正常节拍；真错误留给下一轮 reconcile 观察。
            if err.raw_os_error() == Some(libc::EAGAIN)
                || err.raw_os_error() == Some(libc::EWOULDBLOCK)
                || err.raw_os_error() == Some(libc::EINTR)
            {
                return false;
            }
            return false;
        }
        // 本机自己发出去的帧不能当输入，否则每反射一次就在出口上再收一次。
        if addr.sll_pkttype == PACKET_OUTGOING {
            return true;
        }
        // 链路层源地址只有 `AF_PACKET` 这一层拿得到，IPv4/IPv6 头里都没有；
        // 读不到（`sll_halen` 不足 6）时来源 ACL 一律按拒处理，不猜。
        let mac: Option<[u8; 6]> = if addr.sll_halen as usize >= 6 {
            let mut bytes = [0u8; 6];
            bytes.copy_from_slice(&addr.sll_addr[..6]);
            Some(bytes)
        } else {
            None
        };
        self.handle_frame(fd, &buf[..n as usize], mac);
        true
    }

    fn handle_frame(&self, fd: libc::c_int, frame: &[u8], src_mac: Option<[u8; 6]>) {
        let Some((payload, family)) = mdns_payload(frame) else {
            return;
        };
        let config = self.store.config();
        let family_label = family.as_str();
        let key = frame_key(fd, family, payload);
        let cache_ttl = Duration::from_secs(config.cache_ttl_secs as u64);

        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.stats.seen += 1;
        if family == MdnsFamily::V6 {
            guard.stats.seen_ipv6 += 1;
        }
        if let Some(entry) = guard.ifaces.iter_mut().find(|i| i.fd == fd) {
            entry.packets += 1;
        }
        if !config.enabled {
            return;
        }
        let in_iface =
            guard.ifaces.iter().find(|i| i.fd == fd).map(|i| i.name.clone()).unwrap_or_default();
        let at = now_secs();

        // 来源准入放在最前面：没被允许的设备连解析都不做，一台乱发查询的设备
        // 也不会用它自己的报文把日志挤满（同一来源 60 秒最多一条事件）。
        if !config.source_acl.allows(src_mac.as_ref()) {
            guard.stats.dropped_source += 1;
            if guard.should_log_denied(src_mac.as_ref(), Instant::now()) {
                let detail = match src_mac {
                    Some(mac) => {
                        mac.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")
                    }
                    None => "来源地址读不到".to_string(),
                };
                if let Some(entry) = guard.ifaces.iter_mut().find(|i| i.fd == fd) {
                    entry.last_error = Some(format!("来源不在允许列表：{detail}"));
                }
                guard.push_event(MdnsReflectEvent::new(
                    "denied_source",
                    at,
                    &in_iface,
                    family_label,
                    detail,
                    Vec::new(),
                ));
            }
            return;
        }

        let Some(names) = extract_names(payload) else {
            guard.stats.dropped_parse += 1;
            guard.push_event(MdnsReflectEvent::new(
                "parse_error",
                at,
                &in_iface,
                family_label,
                "报文无法解析出服务名".to_string(),
                Vec::new(),
            ));
            return;
        };
        match decide(&names, &config.whitelist) {
            Decision::Reflect => {}
            Decision::NoService => {
                guard.stats.dropped_no_service += 1;
                return;
            }
            Decision::NotAllowed(services) => {
                guard.stats.dropped_not_allowed += 1;
                let detail = services.join(", ");
                if let Some(entry) = guard.ifaces.iter_mut().find(|i| i.fd == fd) {
                    entry.last_error = Some(format!("未在白名单：{detail}"));
                }
                guard.push_event(MdnsReflectEvent::new(
                    "not_allowed",
                    at,
                    &in_iface,
                    family_label,
                    detail,
                    Vec::new(),
                ));
                return;
            }
        }

        if !cache_ttl.is_zero() {
            let now = Instant::now();
            if let Some(seen_at) = guard.cache.get(&key)
                && now.duration_since(*seen_at) < cache_ttl
            {
                guard.stats.dropped_cache += 1;
                return;
            }
            if guard.cache.len() >= MAX_CACHE_ENTRIES {
                guard.prune_expired(cache_ttl);
            }
            guard.cache.insert(key, now);
        }

        // 跨接口环路抑制：自己转出去的帧从另一张网卡回来时入口 fd 变了，
        // cache 的键跟着变，拦不住；这里按「地址族 + 载荷」认帧，窗口固定。
        // cache_ttl_secs 设成 0 时也得拦，否则两接口互连会变成自我放大的风暴。
        if !guard.loop_guard.allow(payload_fingerprint(family, payload), Instant::now()) {
            guard.stats.dropped_cache += 1;
            return;
        }

        // 出口只在同族之间找：v4 报文走 v4 组播，v6 报文走 v6 组播。
        // 两族各有一套发送套接字，缺哪一套就只少那一族，不牵连另一族。
        let (send_fd, targets): (libc::c_int, Vec<(String, Exit)>) = match family {
            MdnsFamily::V4 => (
                guard.send_fd,
                guard
                    .ifaces
                    .iter()
                    .filter(|i| i.fd != fd)
                    .filter_map(|i| i.ipv4.map(|ip| (i.name.clone(), Exit::V4(ip))))
                    .collect(),
            ),
            MdnsFamily::V6 => (
                guard.send_fd_v6,
                guard
                    .ifaces
                    .iter()
                    .filter(|i| i.fd != fd)
                    .filter_map(|i| {
                        // 链路本地地址本身带不出接口信息，出口靠 ifindex + scope 指定，
                        // 这里只需要「这个接口确实有 IPv6 地址」这一个事实。
                        i.ipv6.map(|_| (i.name.clone(), Exit::V6(i.index)))
                    })
                    .collect(),
            ),
        };
        if send_fd < 0 {
            guard.stats.dropped_send += 1;
            let detail = format!("{} 发送套接字未建立", family_label);
            guard.last_error = Some(detail.clone());
            guard.push_event(MdnsReflectEvent::new(
                "send_error",
                at,
                &in_iface,
                family_label,
                detail,
                Vec::new(),
            ));
            return;
        }
        if targets.is_empty() {
            guard.stats.dropped_send += 1;
            guard.push_event(MdnsReflectEvent::new(
                "send_error",
                at,
                &in_iface,
                family_label,
                format!("没有可作为 {} 出口的接口地址", family_label),
                Vec::new(),
            ));
            return;
        }
        let mut sent = 0u64;
        let mut first_error: Option<String> = None;
        let mut sent_to: Vec<String> = Vec::new();
        for (name, exit) in &targets {
            let result = match exit {
                Exit::V4(ip) => send_multicast(send_fd, *ip, payload),
                Exit::V6(index) => send_multicast_v6(send_fd, *index, payload),
            };
            match result {
                Ok(()) => {
                    sent += 1;
                    sent_to.push(name.clone());
                }
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(format!("向 {name} 转发失败：{err}"));
                    }
                }
            }
        }
        guard.stats.reflected += sent;
        if family == MdnsFamily::V6 {
            guard.stats.reflected_ipv6 += sent;
        }
        let services = service_types(&names).join(", ");
        if sent > 0 {
            guard.stats.last_reflected_at = Some(now_secs());
            guard.last_error = None;
            guard.push_event(MdnsReflectEvent::new(
                "reflected",
                at,
                &in_iface,
                family_label,
                services,
                sent_to,
            ));
        } else if let Some(err) = first_error {
            guard.stats.dropped_send += 1;
            guard.last_error = Some(err.clone());
            guard.push_event(MdnsReflectEvent::new(
                "send_error",
                at,
                &in_iface,
                family_label,
                err,
                Vec::new(),
            ));
        }
    }

    fn prune_cache(&self) {
        let ttl = Duration::from_secs(self.store.config().cache_ttl_secs as u64);
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.prune_expired(ttl);
    }
}

impl Inner {
    fn prune_expired(&mut self, ttl: Duration) {
        if self.cache.is_empty() {
            return;
        }
        if ttl.is_zero() {
            self.cache.clear();
            return;
        }
        let now = Instant::now();
        let before = self.cache.len();
        self.cache.retain(|_, at| now.duration_since(*at) < ttl);
        if self.cache.len() == before && before >= MAX_CACHE_ENTRIES {
            // 全都还在窗口内：按最旧的一批清，保证表有界。
            let mut ages: Vec<(u64, Instant)> =
                self.cache.iter().map(|(k, at)| (*k, *at)).collect();
            ages.sort_by_key(|(_, at)| *at);
            for (key, _) in ages.into_iter().take(before / 2) {
                self.cache.remove(&key);
            }
        }
    }
}

fn frame_key(fd: libc::c_int, family: MdnsFamily, payload: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    fd.hash(&mut hasher);
    family.hash(&mut hasher);
    payload.hash(&mut hasher);
    hasher.finish()
}

/// 环路抑制的键：**不含入口 fd**，所以同一份载荷从哪张网卡进来都算同一帧。
fn payload_fingerprint(family: MdnsFamily, payload: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    family.hash(&mut hasher);
    payload.hash(&mut hasher);
    hasher.finish()
}

// ---------------------------------------------------------------------------
// 套接字
// ---------------------------------------------------------------------------

fn iface_index(name: &str) -> Option<u32> {
    let cstr = CString::new(name).ok()?;
    let index = unsafe { libc::if_nametoindex(cstr.as_ptr()) };
    (index > 0).then_some(index)
}

fn iface_ipv4(name: &str) -> Option<Ipv4Addr> {
    unsafe {
        let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut addrs) != 0 {
            return None;
        }
        let mut cursor = addrs;
        let mut found = None;
        while !cursor.is_null() {
            let entry = &*cursor;
            if !entry.ifa_addr.is_null()
                && (*entry.ifa_addr).sa_family as libc::c_int == libc::AF_INET
                && !entry.ifa_name.is_null()
            {
                let cname = std::ffi::CStr::from_ptr(entry.ifa_name);
                if cname.to_bytes() == name.as_bytes() {
                    let sin = &*(entry.ifa_addr as *const libc::sockaddr_in);
                    // s_addr 在内存里就是网络序字节，按本机字节序还原成四段地址。
                    found = Some(Ipv4Addr::from(sin.sin_addr.s_addr.to_ne_bytes()));
                    break;
                }
            }
            cursor = entry.ifa_next;
        }
        libc::freeifaddrs(addrs);
        found
    }
}

fn iface_ipv6(name: &str) -> Option<Ipv6Addr> {
    unsafe {
        let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut addrs) != 0 {
            return None;
        }
        let mut cursor = addrs;
        let mut link_local: Option<Ipv6Addr> = None;
        let mut global: Option<Ipv6Addr> = None;
        while !cursor.is_null() {
            let entry = &*cursor;
            if !entry.ifa_addr.is_null()
                && (*entry.ifa_addr).sa_family as libc::c_int == libc::AF_INET6
                && !entry.ifa_name.is_null()
            {
                let cname = std::ffi::CStr::from_ptr(entry.ifa_name);
                if cname.to_bytes() == name.as_bytes() {
                    let sin6 = &*(entry.ifa_addr as *const libc::sockaddr_in6);
                    let ip = Ipv6Addr::from(sin6.sin6_addr.s6_addr);
                    // `ff02::fb` 是链路本地组播：有链路本地地址就用它当出口源，
                    // 没有才退到全局地址（组播出口仍由 ifindex 指定）。
                    if ip.is_unicast_link_local() {
                        if link_local.is_none() {
                            link_local = Some(ip);
                        }
                    } else if !ip.is_loopback() && global.is_none() {
                        global = Some(ip);
                    }
                }
            }
            cursor = entry.ifa_next;
        }
        libc::freeifaddrs(addrs);
        link_local.or(global)
    }
}

/// 打开采集套接字：`AF_PACKET` + `ETH_P_ALL`，只绑这一个接口。
///
/// 注意这里**不碰 5353**：套接字在链路层收帧，端口是后面解析出来的。avahi 之类
/// 继续独占 5353，互不影响。IPv4/IPv6 都在同一个套接字上收，由 `mdns_payload`
/// 按以太网类型分流——每接口只留一个 fd，poll 表长度与接口数一一对应。
fn open_capture_socket(iface: &str) -> Result<libc::c_int, String> {
    let index = iface_index(iface).ok_or_else(|| format!("接口不存在：{iface}"))?;
    unsafe {
        let fd = libc::socket(
            libc::AF_PACKET,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::c_int::from(ETH_P_ALL.to_be()),
        );
        if fd < 0 {
            return Err(format!("创建 AF_PACKET 套接字失败：{}", std::io::Error::last_os_error()));
        }
        // 不要自己的回声；老内核不认这个选项就退回 pkttype 判断。
        let ignore: libc::c_int = 1;
        libc::setsockopt(
            fd,
            libc::SOL_PACKET,
            PACKET_IGNORE_OUTGOING,
            &ignore as *const libc::c_int as *const libc::c_void,
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_ll = std::mem::zeroed();
        addr.sll_family = libc::AF_PACKET as u16;
        addr.sll_protocol = ETH_P_ALL.to_be();
        addr.sll_ifindex = index as i32;
        if libc::bind(
            fd,
            &addr as *const libc::sockaddr_ll as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
        ) != 0
        {
            let err = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(format!("绑定接口 {iface} 失败：{err}"));
        }
        let timeout = libc::timeval { tv_sec: RECONCILE_SECS as libc::time_t, tv_usec: 0 };
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &timeout as *const libc::timeval as *const libc::c_void,
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
        Ok(fd)
    }
}

/// 转发用的 UDP 套接字：不 bind（尤其不 bind 5353），出口由 `IP_MULTICAST_IF` 指定。
fn open_send_socket() -> Result<libc::c_int, String> {
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if fd < 0 {
            return Err(format!("创建 UDP 套接字失败：{}", std::io::Error::last_os_error()));
        }
        Ok(fd)
    }
}

fn send_multicast(fd: libc::c_int, src: Ipv4Addr, payload: &[u8]) -> Result<(), String> {
    unsafe {
        let mreq = libc::in_addr { s_addr: u32::from_ne_bytes(src.octets()) };
        if libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            libc::IP_MULTICAST_IF,
            &mreq as *const libc::in_addr as *const libc::c_void,
            std::mem::size_of::<libc::in_addr>() as libc::socklen_t,
        ) != 0
        {
            return Err(format!("设置出口地址失败：{}", std::io::Error::last_os_error()));
        }
        let ttl: libc::c_int = MDNS_TTL;
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            libc::IP_MULTICAST_TTL,
            &ttl as *const libc::c_int as *const libc::c_void,
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        addr.sin_family = libc::AF_INET as u16;
        addr.sin_port = MDNS_PORT.to_be();
        addr.sin_addr = libc::in_addr { s_addr: u32::from_ne_bytes(MDNS_GROUP.octets()) };
        let sent = libc::sendto(
            fd,
            payload.as_ptr() as *const libc::c_void,
            payload.len(),
            0,
            &addr as *const libc::sockaddr_in as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        );
        if sent < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}

/// IPv6 转发套接字：只做 IPv6（`IPV6_V6ONLY`），不 bind 5353。
fn open_send_socket_v6() -> Result<libc::c_int, String> {
    unsafe {
        let fd = libc::socket(libc::AF_INET6, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if fd < 0 {
            return Err(format!("创建 IPv6 UDP 套接字失败：{}", std::io::Error::last_os_error()));
        }
        let only: libc::c_int = 1;
        libc::setsockopt(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_V6ONLY,
            &only as *const libc::c_int as *const libc::c_void,
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        Ok(fd)
    }
}

/// 向 `ff02::fb` 发一帧。出口由 `IPV6_MULTICAST_IF`（ifindex）+ `sin6_scope_id` 共同指定：
/// 链路本地组播没有 scope 就出不去，光设组播接口在部分内核上仍会 EINVAL。
fn send_multicast_v6(fd: libc::c_int, index: u32, payload: &[u8]) -> Result<(), String> {
    unsafe {
        if libc::setsockopt(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_MULTICAST_IF,
            &index as *const u32 as *const libc::c_void,
            std::mem::size_of::<u32>() as libc::socklen_t,
        ) != 0
        {
            return Err(format!("设置 IPv6 出口接口失败：{}", std::io::Error::last_os_error()));
        }
        let hops: libc::c_int = MDNS_TTL as libc::c_int;
        libc::setsockopt(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_MULTICAST_HOPS,
            &hops as *const libc::c_int as *const libc::c_void,
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_in6 = std::mem::zeroed();
        addr.sin6_family = libc::AF_INET6 as u16;
        addr.sin6_port = MDNS_PORT.to_be();
        addr.sin6_addr = libc::in6_addr { s6_addr: MDNS_GROUP_V6.octets() };
        addr.sin6_scope_id = index;
        let sent = libc::sendto(
            fd,
            payload.as_ptr() as *const libc::c_void,
            payload.len(),
            0,
            &addr as *const libc::sockaddr_in6 as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
        );
        if sent < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// API
// ---------------------------------------------------------------------------

#[utoipa::path(
    get,
    path = "/mdns-reflect",
    tag = "System Config",
    operation_id = "get_mdns_reflect",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MdnsReflectView>)))
)]
pub async fn get_mdns_reflect(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<MdnsReflectView> {
    LandscapeApiResp::success(app.mdns_reflect.view())
}

#[utoipa::path(
    put,
    path = "/mdns-reflect",
    tag = "System Config",
    operation_id = "save_mdns_reflect",
    request_body = MdnsReflectConfig,
    responses(
        (status = 200, description = "Success", body = inline(CommonApiResp<MdnsReflectView>)),
        (status = 400, description = "配置不合法")
    )
)]
pub async fn save_mdns_reflect(
    State(app): State<LandscapeApp>,
    JsonBody(payload): JsonBody<MdnsReflectConfig>,
) -> LandscapeApiResult<MdnsReflectView> {
    LandscapeApiResp::success(app.mdns_reflect.save(payload)?)
}

/// 清空「最近事件」。计数器不清：累计值归零会让界面读不出真实总量。
#[utoipa::path(
    post,
    path = "/mdns-reflect/events/clear",
    tag = "System Config",
    operation_id = "clear_mdns_reflect_events",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<MdnsReflectView>)))
)]
pub async fn clear_mdns_reflect_events(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<MdnsReflectView> {
    LandscapeApiResp::success(app.mdns_reflect.clear_events())
}

pub fn get_mdns_reflect_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(
        get_mdns_reflect,
        save_mdns_reflect,
        clear_mdns_reflect_events
    ))
}

// ---------------------------------------------------------------------------
// 单测
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一条真格式的 mDNS 查询/应答报文（不带压缩指针，便于断言）。
    fn build_packet(questions: &[(&str, u16)], answers: &[(&str, u16, &[u8])]) -> Vec<u8> {
        fn encode(name: &str) -> Vec<u8> {
            let mut out = Vec::new();
            for label in name.split('.').filter(|l| !l.is_empty()) {
                out.push(label.len() as u8);
                out.extend_from_slice(label.as_bytes());
            }
            out.push(0);
            out
        }
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_be_bytes()); // id
        out.extend_from_slice(&0u16.to_be_bytes()); // flags
        out.extend_from_slice(&(questions.len() as u16).to_be_bytes());
        out.extend_from_slice(&(answers.len() as u16).to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes()); // ns
        out.extend_from_slice(&0u16.to_be_bytes()); // ar
        for (name, qtype) in questions {
            out.extend(encode(name));
            out.extend_from_slice(&qtype.to_be_bytes());
            out.extend_from_slice(&1u16.to_be_bytes()); // IN
        }
        for (name, rtype, rdata) in answers {
            out.extend(encode(name));
            out.extend_from_slice(&rtype.to_be_bytes());
            out.extend_from_slice(&1u16.to_be_bytes()); // class IN，不置 cache-flush
            out.extend_from_slice(&120u32.to_be_bytes()); // ttl
            out.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
            out.extend_from_slice(rdata);
        }
        out
    }

    fn encode_name(name: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for label in name.split('.').filter(|l| !l.is_empty()) {
            out.push(label.len() as u8);
            out.extend_from_slice(label.as_bytes());
        }
        out.push(0);
        out
    }

    fn airplay_query() -> Vec<u8> {
        build_packet(&[("_airplay._tcp.local", 12)], &[])
    }

    /// 把 mDNS 载荷包成一条真的以太网帧（IPv4 + UDP/5353）。
    fn ethernet_frame(payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0u8; 14];
        frame[12..14].copy_from_slice(&ETH_P_IP.to_be_bytes());
        let mut ip = vec![0u8; 20];
        ip[0] = 0x45;
        ip[2..4].copy_from_slice(&((20 + 8 + payload.len()) as u16).to_be_bytes());
        ip[9] = libc::IPPROTO_UDP as u8;
        let mut udp = vec![0u8; 8];
        udp[0..2].copy_from_slice(&5353u16.to_be_bytes());
        udp[2..4].copy_from_slice(&MDNS_PORT.to_be_bytes());
        udp[4..6].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
        frame.extend(ip);
        frame.extend(udp);
        frame.extend_from_slice(payload);
        frame
    }

    /// 同一份载荷包成 IPv6 以太网帧（`ff02::fb` + UDP/5353）。
    fn ethernet_frame_v6(payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0u8; 14];
        frame[12..14].copy_from_slice(&ETH_P_IPV6.to_be_bytes());
        let mut ip = vec![0u8; 40];
        ip[0] = 0x60;
        ip[4..6].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
        ip[6] = libc::IPPROTO_UDP as u8;
        ip[7] = 255;
        ip[8..24].copy_from_slice(&Ipv6Addr::LOCALHOST.octets());
        ip[24..40].copy_from_slice(&MDNS_GROUP_V6.octets());
        let mut udp = vec![0u8; 8];
        udp[0..2].copy_from_slice(&5353u16.to_be_bytes());
        udp[2..4].copy_from_slice(&MDNS_PORT.to_be_bytes());
        udp[4..6].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
        frame.extend(ip);
        frame.extend(udp);
        frame.extend_from_slice(payload);
        frame
    }

    #[test]
    fn frame_path_reflects_whitelisted_service_and_drops_others() {
        let whitelist = vec!["_airplay._tcp".to_string()];

        let frame = ethernet_frame(&airplay_query());
        let (payload, family) = mdns_payload(&frame).expect("payload");
        assert_eq!(family, MdnsFamily::V4);
        let names = extract_names(payload).expect("names");
        assert_eq!(decide(&names, &whitelist), Decision::Reflect);

        // 同一条链路上换成 _raop 的查询：白名单没点名，不搬。
        let frame = ethernet_frame(&build_packet(&[("_raop._tcp.local", 12)], &[]));
        let (payload, _) = mdns_payload(&frame).expect("payload");
        let names = extract_names(payload).expect("names");
        assert!(matches!(decide(&names, &whitelist), Decision::NotAllowed(_)));

        // 主机名 A 查询不属于任何服务，也不搬。
        let frame = ethernet_frame(&build_packet(&[("appletv.local", 1)], &[]));
        let (payload, _) = mdns_payload(&frame).expect("payload");
        let names = extract_names(payload).expect("names");
        assert_eq!(decide(&names, &whitelist), Decision::NoService);
    }

    #[test]
    fn ipv6_frame_yields_same_payload_and_family() {
        let packet = build_packet(&[("_airplay._tcp.local", 12)], &[]);
        let frame = ethernet_frame_v6(&packet);
        let (payload, family) = mdns_payload(&frame).expect("v6 payload");
        assert_eq!(family, MdnsFamily::V6);
        assert_eq!(payload, &packet[..]);

        // 同一份载荷在两族上是两条独立报文：去重键必须不同，否则一边会把另一边吃掉。
        assert_ne!(frame_key(7, MdnsFamily::V4, &packet), frame_key(7, MdnsFamily::V6, &packet));
        // 入口 fd 不同也是两条：不同接口上的同名查询不该互相压制。
        assert_ne!(frame_key(7, MdnsFamily::V6, &packet), frame_key(8, MdnsFamily::V6, &packet));
    }

    #[test]
    fn ipv6_frame_rejects_non_udp_and_wrong_port() {
        let packet = build_packet(&[("_airplay._tcp.local", 12)], &[]);

        // next header 不是 UDP（这里换成 TCP）：不在扩展头上猜偏移，直接放弃。
        let mut tcp = ethernet_frame_v6(&packet);
        tcp[14 + 6] = libc::IPPROTO_TCP as u8;
        assert_eq!(mdns_payload(&tcp), None);

        // 目的端口不是 5353（SSDP / DHCPv6 之类）不搬。
        let mut other = ethernet_frame_v6(&packet);
        let udp_off = 14 + 40;
        other[udp_off + 2..udp_off + 4].copy_from_slice(&1900u16.to_be_bytes());
        assert_eq!(mdns_payload(&other), None);

        // 载荷长度为 0 的报文没有可搬的内容。
        let mut empty = ethernet_frame_v6(&[]);
        empty[14 + 4..14 + 6].copy_from_slice(&8u16.to_be_bytes());
        let udp_off = 14 + 40;
        empty[udp_off + 4..udp_off + 6].copy_from_slice(&8u16.to_be_bytes());
        assert_eq!(mdns_payload(&empty), None);
    }

    #[test]
    fn extract_names_reads_question_and_ptr_target() {
        let ptr = encode_name("Living Room._airplay._tcp.local");
        let packet = build_packet(
            &[("_services._dns-sd._udp.local", 12)],
            &[("_services._dns-sd._udp.local", 12, &ptr)],
        );
        let names = extract_names(&packet).expect("parse");
        assert!(names.contains(&"_services._dns-sd._udp.local".to_string()));
        assert!(names.contains(&"living room._airplay._tcp.local".to_string()));
        // 标签保留空格，只做小写化；服务类型从这里认出来。
        assert_eq!(
            service_types(&names),
            vec!["_airplay._tcp".to_string(), "_dns-sd._udp".to_string()]
        );
    }

    #[test]
    fn service_type_maps_subtype_to_parent_service() {
        assert_eq!(service_type_of("_printer._sub._ipp._tcp.local").as_deref(), Some("_ipp._tcp"));
        assert_eq!(service_type_of("_googlecast._tcp.local").as_deref(), Some("_googlecast._tcp"));
        // 不是 mDNS 服务类型：后缀不是 local，或者根本没有 _tcp/_udp 标签。
        assert_eq!(service_type_of("_tcp.example.com"), None);
        assert_eq!(service_type_of("appletv.local"), None);
    }

    #[test]
    fn decide_reflects_only_when_every_service_is_whitelisted() {
        let whitelist = vec!["_airplay._tcp".to_string()];
        let airplay = vec!["_airplay._tcp.local".to_string(), "appletv.local".to_string()];
        assert_eq!(decide(&airplay, &whitelist), Decision::Reflect);

        let mixed = vec!["_airplay._tcp.local".to_string(), "_raop._tcp.local".to_string()];
        match decide(&mixed, &whitelist) {
            Decision::NotAllowed(blocked) => assert_eq!(blocked, vec!["_raop._tcp".to_string()]),
            other => panic!("expected NotAllowed, got {other:?}"),
        }
    }

    #[test]
    fn decide_drops_packets_without_any_service_type() {
        // 纯主机名 A 查询不属于任何服务，不该在 VLAN 之间搬。
        let names = vec!["nas.local".to_string()];
        assert_eq!(decide(&names, &["_airplay._tcp".to_string()]), Decision::NoService);
    }

    #[test]
    fn whitelist_entry_normalization_accepts_local_suffix_and_case() {
        assert_eq!(
            normalize_whitelist_entry("_AirPlay._TCP.local").as_deref(),
            Some("_airplay._tcp")
        );
        assert_eq!(normalize_whitelist_entry(" _ipp._tcp ").as_deref(), Some("_ipp._tcp"));
        assert_eq!(normalize_whitelist_entry("_ipp._tcp.example.com"), None);
        assert_eq!(normalize_whitelist_entry("airplay"), None);
        assert_eq!(normalize_whitelist_entry(""), None);
    }

    #[test]
    fn mdns_payload_requires_udp_5353_and_ipv4() {
        let mut frame = vec![0u8; 14];
        frame[12..14].copy_from_slice(&ETH_P_IP.to_be_bytes());
        let mut ip = vec![0u8; 20];
        ip[0] = 0x45;
        ip[2..4].copy_from_slice(&(20u16 + 8 + 4).to_be_bytes());
        ip[9] = libc::IPPROTO_UDP as u8;
        let mut udp = vec![0u8; 8];
        udp[0..2].copy_from_slice(&5353u16.to_be_bytes());
        udp[2..4].copy_from_slice(&MDNS_PORT.to_be_bytes());
        udp[4..6].copy_from_slice(&(8u16 + 4).to_be_bytes());
        frame.extend(ip);
        frame.extend(udp);
        frame.extend_from_slice(b"test");
        assert_eq!(mdns_payload(&frame), Some((&b"test"[..], MdnsFamily::V4)));

        // 目的端口不是 5353 就不是 mDNS：别把 DHCP / SSDP 一起搬过去。
        let mut other = frame.clone();
        other[14 + 20 + 2..14 + 20 + 4].copy_from_slice(&1900u16.to_be_bytes());
        assert_eq!(mdns_payload(&other), None);
    }

    fn temp_store(tag: &str) -> (PathBuf, MdnsReflectStore) {
        let dir = std::env::temp_dir().join(format!("ostium-mdns-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = MdnsReflectStore::with_iface_lister(
            dir.clone(),
            Arc::new(|| vec!["lan0".to_string(), "guest100".to_string()]),
        );
        (dir, store)
    }

    fn config(ifaces: &[&str], whitelist: &[&str]) -> MdnsReflectConfig {
        MdnsReflectConfig {
            enabled: true,
            ifaces: ifaces.iter().map(|s| s.to_string()).collect(),
            whitelist: whitelist.iter().map(|s| s.to_string()).collect(),
            cache_ttl_secs: DEFAULT_CACHE_TTL_SECS,
            source_acl: SourceAcl::default(),
        }
    }

    #[test]
    fn store_defaults_to_disabled_and_rejects_bad_config() {
        let (dir, store) = temp_store("defaults");
        assert!(!store.config().enabled);
        assert_eq!(store.config().cache_ttl_secs, DEFAULT_CACHE_TTL_SECS);

        // 一个接口开不起来：一进一出才有意义。
        assert!(matches!(
            store.validate(config(&["lan0"], &["_airplay._tcp"])),
            Err(LandscapeApiError::MdnsReflectInvalid(_))
        ));
        // 空白名单 = 什么都不反射，不允许以「已开启」的状态存在。
        assert!(matches!(
            store.validate(config(&["lan0", "guest100"], &[])),
            Err(LandscapeApiError::MdnsReflectInvalid(_))
        ));
        // 不存在的接口、loopback、坏白名单、越界 TTL 都要在这里拦下。
        assert!(store.validate(config(&["lan0", "eth9"], &["_ipp._tcp"])).is_err());
        assert!(store.validate(config(&["lo", "lan0"], &["_ipp._tcp"])).is_err());
        assert!(store.validate(config(&["lan0", "guest100"], &["ipp"])).is_err());
        let mut slow = config(&["lan0", "guest100"], &["_ipp._tcp"]);
        slow.cache_ttl_secs = 90;
        assert!(store.validate(slow).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn store_persists_deduped_config_and_survives_broken_file() {
        let (dir, store) = temp_store("persist");
        let saved = store
            .apply(MdnsReflectConfig {
                enabled: true,
                ifaces: vec!["lan0".to_string(), " guest100 ".to_string(), "lan0".to_string()],
                whitelist: vec!["_AirPlay._TCP".to_string(), "_airplay._tcp.local".to_string()],
                cache_ttl_secs: 10,
                source_acl: SourceAcl::default(),
            })
            .expect("save");
        assert_eq!(saved.ifaces, vec!["lan0".to_string(), "guest100".to_string()]);
        assert_eq!(saved.whitelist, vec!["_airplay._tcp".to_string()]);
        assert_eq!(store.generation(), 2);

        let reloaded = MdnsReflectStore::with_iface_lister(
            dir.clone(),
            Arc::new(|| vec!["lan0".to_string(), "guest100".to_string()]),
        );
        assert!(reloaded.config().enabled);
        assert_eq!(reloaded.config().cache_ttl_secs, 10);

        // 坏文件按「默认关闭」启动，不阻塞进程。
        std::fs::write(config_path(&dir), b"{ not json").unwrap();
        let broken = MdnsReflectStore::with_iface_lister(dir.clone(), Arc::new(Vec::new));
        assert!(!broken.config().enabled);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn inner_cache_is_bounded_and_prunes_expired() {
        let mut inner = Inner::new();
        for i in 0..MAX_CACHE_ENTRIES as u64 + 16 {
            inner.cache.insert(i, Instant::now());
        }
        inner.prune_expired(Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(5));
        inner.prune_expired(Duration::from_millis(1));
        assert!(inner.cache.len() <= MAX_CACHE_ENTRIES);
        // ttl=0 等于不去重：整表清掉，下一帧一定转发。
        inner.cache.insert(1, Instant::now());
        inner.prune_expired(Duration::ZERO);
        assert!(inner.cache.is_empty());
    }

    #[test]
    fn loop_guard_blocks_same_payload_regardless_of_ingress() {
        let mut guard = LoopGuard::new(Duration::from_secs(2));
        let payload = airplay_query();
        let now = Instant::now();
        // 第一次放行。
        assert!(guard.allow(payload_fingerprint(MdnsFamily::V6, &payload), now));
        // 同一载荷立刻从另一张网卡回来：入口 fd 变了也不放行。
        assert!(!guard.allow(payload_fingerprint(MdnsFamily::V6, &payload), now));
        // 换地址族是另一条通道，单独计。
        assert!(guard.allow(payload_fingerprint(MdnsFamily::V4, &payload), now));
        // 窗口之外重新放行。
        assert!(
            guard
                .allow(payload_fingerprint(MdnsFamily::V6, &payload), now + Duration::from_secs(3))
        );
    }

    #[test]
    fn loop_guard_stays_bounded_and_drops_oldest_half() {
        let mut guard = LoopGuard::new(Duration::from_secs(60));
        let now = Instant::now();
        for i in 0..MAX_LOOP_ENTRIES as u64 + 8 {
            guard.allow(i, now + Duration::from_millis(i));
        }
        assert!(guard.seen.len() <= MAX_LOOP_ENTRIES);
        // 刚记过的那几条仍在窗口里，还得拦住；表本身不会无界增长。
        assert!(!guard.allow(MAX_LOOP_ENTRIES as u64 + 7, now + Duration::from_secs(59)));
    }

    #[test]
    fn events_keep_newest_and_stay_bounded() {
        let mut inner = Inner::new();
        for i in 0..(MAX_EVENTS + 5) {
            inner.push_event(MdnsReflectEvent::new(
                "reflected",
                i as i64,
                "lan0",
                "v4",
                "_airplay._tcp".to_string(),
                vec!["guest100".to_string()],
            ));
        }
        assert_eq!(inner.events.len(), MAX_EVENTS);
        // 新的在最前，最旧的已经被挤掉。
        assert_eq!(inner.events.front().map(|e| e.at), Some((MAX_EVENTS + 4) as i64));
        assert_eq!(inner.events.back().map(|e| e.at), Some(5));
        assert!(inner.events.front().is_some_and(|e| e.kind == "reflected"));
    }

    #[test]
    fn clear_events_keeps_counters() {
        let dir = std::env::temp_dir().join(format!("ostium-mdns-events-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = Arc::new(MdnsReflectStore::with_iface_lister(dir.clone(), Arc::new(Vec::new)));
        let service = MdnsReflectService::new(store);
        {
            let mut guard = service.inner.lock().unwrap();
            guard.stats.reflected = 7;
            guard.push_event(MdnsReflectEvent::new(
                "not_allowed",
                1,
                "lan0",
                "v4",
                "_raop._tcp".to_string(),
                Vec::new(),
            ));
        }
        let view = service.clear_events();
        assert!(view.events.is_empty());
        // 清日志不动累计计数，界面上的「已转发」不应因为点了一下清空就归零。
        assert_eq!(view.stats.reflected, 7);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mac_is_normalized_from_common_notations() {
        // 四种常见写法归一成同一个小写冒号形式；大小写、分隔符都吃掉。
        for raw in ["AA:BB:CC:DD:EE:FF", "aa-bb-cc-dd-ee-ff", "aabb.ccdd.eeff", "AABBCCDDEEFF"] {
            assert_eq!(normalize_mac(raw).as_deref(), Some("aa:bb:cc:dd:ee:ff"), "{raw}");
        }
        // 全零、广播、位数不对、非十六进制都不是可用的源地址。
        assert!(normalize_mac("00:00:00:00:00:00").is_none());
        assert!(normalize_mac("FF:FF:FF:FF:FF:FF").is_none());
        assert!(normalize_mac("aa:bb:cc:dd:ee").is_none());
        assert!(normalize_mac("aa:bb:cc:dd:ee:ff:11").is_none());
        assert!(normalize_mac("gg:bb:cc:dd:ee:ff").is_none());
        assert!(normalize_mac("  ").is_none());
    }

    #[test]
    fn source_acl_open_allows_everything_and_allowlist_needs_its_mac() {
        let mac = [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff];
        let other = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];

        // 默认 open：连「读不到来源」都放行，行为与 L3 完全一致。
        let open = SourceAcl::default();
        assert!(open.allows(Some(&mac)));
        assert!(open.allows(None));

        let allow = SourceAcl {
            mode: "allowlist".to_string(),
            entries: vec![normalize_mac("AA:BB:CC:DD:EE:FF").unwrap()],
        };
        assert!(allow.allows(Some(&mac)));
        assert!(!allow.allows(Some(&other)));
        // 拿不到来源时严格按拒处理：拿不到就没法证明它在列表里。
        assert!(!allow.allows(None));
    }

    #[test]
    fn store_validates_and_dedupes_source_acl() {
        let (dir, store) = temp_store("acl");
        // 只允许列表却一条都不填 = 谁都不放行，保存时就该拒绝，而不是让人去日志里找原因。
        let mut empty = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        empty.source_acl.mode = "allowlist".to_string();
        assert!(store.validate(empty).is_err());

        // 坏 MAC 拦在这里，并且报错里带上原始输入，便于前端提示。
        let mut bad = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        bad.source_acl = SourceAcl {
            mode: "allowlist".to_string(),
            entries: vec!["not-a-mac".into()],
        };
        assert!(store.validate(bad).is_err());

        // 不同写法 + 重复 + 空串：归一后去重，空串直接忽略，不占条目。
        let mut messy = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        messy.source_acl = SourceAcl {
            mode: "allowlist".to_string(),
            entries: vec![
                "AA-BB-CC-DD-EE-FF".into(),
                "aa:bb:cc:dd:ee:ff".into(),
                "  ".into(),
                "aabb.ccdd.eeff".into(),
            ],
        };
        let saved = store.validate(messy).expect("normalized");
        assert_eq!(saved.source_acl.entries, vec!["aa:bb:cc:dd:ee:ff".to_string()]);

        // 条目上限。
        let mut full = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        full.source_acl.mode = "allowlist".to_string();
        full.source_acl.entries =
            (0..=MAX_SOURCE_ACL).map(|i| format!("02:00:00:00:00:{i:02x}")).collect();
        assert!(store.validate(full).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_source_acl_mode_is_a_domain_error_not_a_body_parse_error() {
        let (dir, store) = temp_store("acl-mode");
        // 任意字符串都能进反序列化——否则会走框架的 `request.invalid_body`（422 + 英文
        // 内部措辞 `unknown variant`），保存接口的非法取值应当一律回 `mdns_reflect.invalid`。
        let parsed: SourceAcl =
            serde_json::from_str(r#"{"mode":"bogus","entries":[]}"#).expect("mode is a string");
        assert_eq!(parsed.mode, "bogus");
        let mut cfg = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        cfg.source_acl = parsed;
        let err = store.validate(cfg).expect_err("unknown mode rejected");
        assert!(format!("{:?}", err).contains("只支持 open / allowlist"));

        // 大小写与空白容忍，存回去的是规范值。
        let mut mixed = config(&["lan0", "guest100"], &["_airplay._tcp"]);
        mixed.source_acl = SourceAcl {
            mode: "  AllowList ".into(),
            entries: vec!["aa:bb:cc:dd:ee:ff".into()],
        };
        let saved = store.validate(mixed).expect("normalized mode");
        assert_eq!(saved.source_acl.mode, "allowlist");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn denied_source_events_are_throttled_per_mac() {
        let mut inner = Inner::new();
        let mac = [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0x01];
        let now = Instant::now();
        // 第一帧记一条，同一来源窗口内连发只计数不刷日志。
        assert!(inner.should_log_denied(Some(&mac), now));
        assert!(!inner.should_log_denied(Some(&mac), now + Duration::from_secs(1)));
        // 另一个来源单独计。
        let other = [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0x02];
        assert!(inner.should_log_denied(Some(&other), now + Duration::from_secs(1)));
        // 窗口之外重新放进来。
        assert!(
            inner.should_log_denied(Some(&mac), now + Duration::from_secs(DENIED_LOG_SECS + 1))
        );
        // 表本身不会无界增长。
        for i in 0..(MAX_DENIED_LOG as u64 * 2) {
            let key = [0x02, 0, 0, 0, (i >> 8) as u8, i as u8];
            inner.should_log_denied(Some(&key), now + Duration::from_secs(2));
        }
        assert!(inner.denied_log.len() <= MAX_DENIED_LOG);
    }
}
