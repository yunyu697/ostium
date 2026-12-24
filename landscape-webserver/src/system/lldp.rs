//! LLDP 被动邻居发现（K1）。
//!
//! 只做“听”：在 LAN 侧接口上挂 `AF_PACKET`（`ETH_P_LLDP`）套接字收 802.3 帧，
//! 解析 LLDP TLV 得到对端机箱 / 端口 / 系统名 / 管理地址，按 TTL 过期剔除。
//! 不主动发 LLDP，不改任何数据面，不写配置——本轮只回答“这根线另一头是谁”。
//!
//! 解析与存储都是纯函数 / 纯数据，套接字是唯一副作用，便于单测覆盖协议面。

use std::collections::HashMap;
use std::ffi::CString;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::LandscapeApiResp;
use crate::error::LandscapeApiResult;

/// 以太网类型：LLDP（IEEE 802.1AB）。
const ETH_P_LLDP: u16 = 0x88cc;
/// 单个邻居条目在没有刷新时的最长保留时间；TTL 再大也不超过它，避免对端拔线后条目永不消失。
const MAX_KEEP_SECS: i64 = 3600;
/// 接口重扫间隔：新加的 VLAN / 网桥最多这么久之后开始收。
const RESCAN_SECS: u64 = 60;
/// 收包超时：让监听线程定期醒来检查停止标志，而不是永久阻塞在 recv 上。
const RECV_TIMEOUT_SECS: i64 = 5;
const MAX_NEIGHBORS: usize = 256;
/// 收包中断后的重连退避：2、4、8、16、30 秒封顶。
const RETRY_MIN_SECS: u64 = 2;
const RETRY_MAX_SECS: u64 = 30;

/// 第 `attempt` 次重连前要等多久。`attempt` 从 1 开始。
fn retry_delay(attempt: u32) -> Duration {
    let shift = attempt.saturating_sub(1).min(4);
    let secs = RETRY_MIN_SECS.saturating_mul(1u64 << shift).min(RETRY_MAX_SECS);
    Duration::from_secs(secs)
}

/// `SO_RCVTIMEO` 到期与信号打断都是正常节拍，不算「收包失败」。
fn recv_is_heartbeat(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::WouldBlock
        || matches!(err.raw_os_error(), Some(libc::EAGAIN) | Some(libc::EINTR))
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// 解析出来的 LLDP 报文（只保留本页面要展示的字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLldp {
    pub chassis_id: String,
    pub chassis_kind: String,
    pub port_id: String,
    pub port_kind: String,
    pub ttl_secs: u16,
    pub port_desc: Option<String>,
    pub system_name: Option<String>,
    pub system_desc: Option<String>,
    pub mgmt_addr: Option<String>,
}

/// 从以太网帧里取出 LLDP 负载。
///
/// 只接受 802.3 帧 + `0x88CC`；带 VLAN 标签（`0x8100`）的帧按单层剥离后再判。
pub fn lldp_payload(frame: &[u8]) -> Result<&[u8], String> {
    if frame.len() < 14 {
        return Err(format!("帧长度不足 14 字节（实际 {}）", frame.len()));
    }
    let mut offset = 12;
    let mut ethertype = u16::from_be_bytes([frame[offset], frame[offset + 1]]);
    if ethertype == 0x8100 {
        // 802.1Q：跳过 4 字节标签头再看内层类型。
        if frame.len() < 18 {
            return Err("VLAN 标签被截断".to_string());
        }
        offset += 4;
        ethertype = u16::from_be_bytes([frame[offset], frame[offset + 1]]);
    }
    if ethertype != ETH_P_LLDP {
        return Err(format!("不是 LLDP 帧（EtherType=0x{ethertype:04x}）"));
    }
    let start = offset + 2;
    if frame.len() <= start {
        return Err("LLDP 帧没有负载".to_string());
    }
    Ok(&frame[start..])
}

fn hex_mac(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end_matches('\0').trim().to_string()
}

/// 机箱 / 端口 ID 的公共解：子类型字节 + 值。
///
/// 子类型 4 是 MAC，7 是本地自定义字符串——这两类是现场最常见的；其余按十六进制原样给出，
/// 不用“猜成字符串”来把二进制糊成乱码。
fn decode_id(bytes: &[u8]) -> Result<(String, String), String> {
    let Some((&subtype, value)) = bytes.split_first() else {
        return Err("TLV 值为空".to_string());
    };
    let kind = match subtype {
        1 => "chassis_component",
        2 => "interface_alias",
        3 => "port_component",
        4 => "mac",
        5 => "network_address",
        6 => "interface_name",
        7 => "locally_assigned",
        _ => "reserved",
    }
    .to_string();
    let rendered = match subtype {
        4 if value.len() == 6 => hex_mac(value),
        _ => {
            let as_text = text(value);
            if !as_text.is_empty() && as_text.chars().all(|c| !c.is_control()) {
                as_text
            } else {
                value.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("")
            }
        }
    };
    Ok((rendered, kind))
}

fn decode_mgmt_addr(bytes: &[u8]) -> Option<String> {
    // addr_string_len 包含 subtype 自身，所以整段至少 2 字节。
    let (&len, rest) = bytes.split_first()?;
    let len = len as usize;
    if len < 2 || rest.len() + 1 < len {
        return None;
    }
    let subtype = rest[0];
    // addr_string_len 把 subtype 自己算在内，所以地址是 `rest[1..len]`。
    let addr = &rest[1..len];
    match (subtype, addr.len()) {
        (1, 4) => Some(Ipv4Addr::new(addr[0], addr[1], addr[2], addr[3]).to_string()),
        (2, 16) => {
            let mut buf = [0u8; 16];
            buf.copy_from_slice(addr);
            Some(Ipv6Addr::from(buf).to_string())
        }
        _ => Some(addr.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("")),
    }
}

/// 解析 LLDP TLV 序列。
pub fn parse_lldp_tlvs(payload: &[u8]) -> Result<ParsedLldp, String> {
    let mut chassis: Option<(String, String)> = None;
    let mut port: Option<(String, String)> = None;
    let mut ttl: Option<u16> = None;
    let mut port_desc = None;
    let mut system_name = None;
    let mut system_desc = None;
    let mut mgmt_addr = None;

    let mut offset = 0usize;
    while offset + 2 <= payload.len() {
        let header = u16::from_be_bytes([payload[offset], payload[offset + 1]]);
        let tlv_type = (header >> 9) as u8;
        let len = (header & 0x01ff) as usize;
        offset += 2;
        if tlv_type == 0 {
            break;
        }
        let end = offset + len;
        if end > payload.len() {
            return Err(format!(
                "TLV {tlv_type} 长度 {len} 超出报文（剩余 {} 字节）",
                payload.len() - offset
            ));
        }
        let value = &payload[offset..end];
        match tlv_type {
            1 => chassis = Some(decode_id(value)?),
            2 => port = Some(decode_id(value)?),
            3 if value.len() >= 2 => ttl = Some(u16::from_be_bytes([value[0], value[1]])),
            4 => port_desc = Some(text(value)),
            5 => system_name = Some(text(value)),
            6 => system_desc = Some(text(value)),
            8 => mgmt_addr = mgmt_addr.or_else(|| decode_mgmt_addr(value)),
            _ => {}
        }
        offset = end;
    }

    let (chassis_id, chassis_kind) = chassis.ok_or_else(|| "缺少 chassis ID TLV".to_string())?;
    let (port_id, port_kind) = port.ok_or_else(|| "缺少 port ID TLV".to_string())?;
    let ttl_secs = ttl.ok_or_else(|| "缺少 TTL TLV".to_string())?;
    Ok(ParsedLldp {
        chassis_id,
        chassis_kind,
        port_id,
        port_kind,
        ttl_secs,
        port_desc: port_desc.filter(|v| !v.is_empty()),
        system_name: system_name.filter(|v| !v.is_empty()),
        system_desc: system_desc.filter(|v| !v.is_empty()),
        mgmt_addr,
    })
}

/// 邻居条目（对外视图）。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LldpNeighbor {
    /// 收到该邻居的本地接口。
    pub iface: String,
    pub chassis_id: String,
    pub chassis_kind: String,
    pub port_id: String,
    pub port_kind: String,
    pub port_desc: Option<String>,
    pub system_name: Option<String>,
    pub system_desc: Option<String>,
    pub mgmt_addr: Option<String>,
    pub ttl_secs: u16,
    pub first_seen: i64,
    pub last_seen: i64,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LldpIfaceState {
    pub name: String,
    pub listening: bool,
    pub frames: u64,
    pub last_frame_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LldpSnapshot {
    /// 平台是否支持被动监听（非 Linux 恒 false）。
    pub supported: bool,
    /// 正在监听的接口数。
    pub listening: usize,
    pub ifaces: Vec<LldpIfaceState>,
    pub neighbors: Vec<LldpNeighbor>,
    /// 累计收到的合法 LLDP 帧。
    pub frames_total: u64,
    /// 累计丢弃的坏帧（长度/TLV 错误）。
    pub malformed_total: u64,
    pub last_error: Option<String>,
    pub collected_at: i64,
}

#[derive(Default)]
struct LldpInner {
    ifaces: HashMap<String, LldpIfaceState>,
    neighbors: HashMap<(String, String, String), LldpNeighbor>,
    frames_total: u64,
    malformed_total: u64,
    last_error: Option<String>,
}

impl LldpInner {
    fn record_frame(&mut self, iface: &str, parsed: ParsedLldp, at: i64) {
        self.frames_total += 1;
        if let Some(state) = self.ifaces.get_mut(iface) {
            state.frames += 1;
            state.last_frame_at = Some(at);
        }
        let key = (iface.to_string(), parsed.chassis_id.clone(), parsed.port_id.clone());
        let keep = parsed.ttl_secs as i64;
        let expires_at = at + keep.clamp(1, MAX_KEEP_SECS);
        match self.neighbors.get_mut(&key) {
            Some(existing) => {
                existing.last_seen = at;
                existing.expires_at = expires_at;
                existing.ttl_secs = parsed.ttl_secs;
                existing.chassis_kind = parsed.chassis_kind;
                existing.port_kind = parsed.port_kind;
                existing.port_desc = parsed.port_desc;
                existing.system_name = parsed.system_name;
                existing.system_desc = parsed.system_desc;
                existing.mgmt_addr = parsed.mgmt_addr;
            }
            None => {
                if self.neighbors.len() >= MAX_NEIGHBORS {
                    self.last_error = Some(format!("邻居数已达上限 {MAX_NEIGHBORS}，新条目被忽略"));
                    return;
                }
                self.neighbors.insert(
                    key,
                    LldpNeighbor {
                        iface: iface.to_string(),
                        chassis_id: parsed.chassis_id,
                        chassis_kind: parsed.chassis_kind,
                        port_id: parsed.port_id,
                        port_kind: parsed.port_kind,
                        port_desc: parsed.port_desc,
                        system_name: parsed.system_name,
                        system_desc: parsed.system_desc,
                        mgmt_addr: parsed.mgmt_addr,
                        ttl_secs: parsed.ttl_secs,
                        first_seen: at,
                        last_seen: at,
                        expires_at,
                    },
                );
            }
        }
    }

    /// TTL 到期即剔除。对端拔线后不会再发包，只能靠过期，不能靠“看不到就保留”。
    fn prune_expired(&mut self, now: i64) -> usize {
        let before = self.neighbors.len();
        self.neighbors.retain(|_, n| n.expires_at > now);
        before - self.neighbors.len()
    }

    /// 接口本身没了（拔掉网卡、删掉临时口）：挂在它上面的邻居立刻作废。
    ///
    /// 只靠 TTL 会把「接口已经不在了」的邻居继续显示到最长 3600 秒，UI 上就变成
    /// 一行指向不存在的本地口，而且 `local_of` 查不到设备会把它当独立口、标成 down——
    /// 看起来像「有台设备接着但线断了」，与事实相反。状态真相在后端，就地清掉。
    fn retire_missing_ifaces(&mut self, present: &[String]) -> usize {
        let before = self.neighbors.len();
        self.neighbors.retain(|(iface, _, _), _| present.iter().any(|p| p == iface));
        self.ifaces.retain(|name, _| present.iter().any(|p| p == name));
        before - self.neighbors.len()
    }

    fn snapshot(&mut self) -> LldpSnapshot {
        let now = now_secs();
        self.prune_expired(now);
        let mut ifaces: Vec<LldpIfaceState> = self.ifaces.values().cloned().collect();
        ifaces.sort_by(|a, b| a.name.cmp(&b.name));
        let mut neighbors: Vec<LldpNeighbor> = self.neighbors.values().cloned().collect();
        neighbors.sort_by(|a, b| {
            a.iface
                .cmp(&b.iface)
                .then_with(|| a.system_name.cmp(&b.system_name))
                .then_with(|| a.chassis_id.cmp(&b.chassis_id))
        });
        // 接口级错误优先：口恢复了错误跟着消失，不会像全局字段那样一直挂着旧红字。
        let last_error =
            ifaces.iter().find_map(|i| i.last_error.clone()).or_else(|| self.last_error.clone());
        LldpSnapshot {
            supported: cfg!(target_os = "linux"),
            listening: ifaces.iter().filter(|i| i.listening).count(),
            ifaces,
            neighbors,
            frames_total: self.frames_total,
            malformed_total: self.malformed_total,
            last_error,
            collected_at: now,
        }
    }
}

/// 邻居采集服务。`start()` 幂等：重复调用不会起第二套监听。
#[derive(Clone)]
pub struct LldpService {
    inner: Arc<Mutex<LldpInner>>,
    started: Arc<Mutex<bool>>,
}

impl Default for LldpService {
    fn default() -> Self {
        Self::new()
    }
}

impl LldpService {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LldpInner::default())),
            started: Arc::new(Mutex::new(false)),
        }
    }

    /// 起监听：立刻扫一遍接口，之后每 `RESCAN_SECS` 秒补扫新出现的接口。
    pub fn start(&self) {
        if !cfg!(target_os = "linux") {
            return;
        }
        {
            let mut started = self.started.lock().unwrap_or_else(|e| e.into_inner());
            if *started {
                return;
            }
            *started = true;
        }
        let inner = self.inner.clone();
        std::thread::Builder::new()
            .name("lldp-supervisor".to_string())
            .spawn(move || {
                let mut started_ifaces: Vec<String> = Vec::new();
                loop {
                    let present = list_candidate_ifaces();
                    {
                        // 先处置消失的接口，再补起新接口：删了口不该再把它的邻居留着。
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.retire_missing_ifaces(&present);
                    }
                    started_ifaces.retain(|name| present.contains(name));
                    for name in present {
                        if started_ifaces.contains(&name) {
                            continue;
                        }
                        started_ifaces.push(name.clone());
                        spawn_listener(name, inner.clone());
                    }
                    std::thread::sleep(Duration::from_secs(RESCAN_SECS));
                }
            })
            .ok();
    }

    pub fn snapshot(&self) -> LldpSnapshot {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.snapshot()
    }
}

/// 候选接口：`/sys/class/net` 下除 `lo` 之外、ARPHRD_ETHER（type=1）的接口。
/// 容器 / 虚拟机接线（veth、docker、virbr、lxcbr）不是真实邻接，跳过以免白起线程。
/// 读不到 sysfs 时返回空集——宁可不监听，也不去猜接口名。
/// 容器 / 虚拟机接线（veth、docker、virbr、lxcbr）不是真实邻接，跳过以免白起线程。
const SKIP_PREFIX: [&str; 4] = ["veth", "docker", "virbr", "lxcbr"];

fn is_candidate_name(name: &str) -> bool {
    name != "lo" && !SKIP_PREFIX.iter().any(|p| name.starts_with(p))
}

fn list_candidate_ifaces() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/net") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_candidate_name(&name) {
            continue;
        }
        let ty = std::fs::read_to_string(entry.path().join("type"))
            .ok()
            .and_then(|v| v.trim().parse::<i64>().ok());
        if ty == Some(1) {
            out.push(name);
        }
    }
    out.sort();
    out
}

fn set_iface_state(
    inner: &Arc<Mutex<LldpInner>>,
    iface: &str,
    listening: bool,
    last_error: Option<String>,
) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.ifaces.entry(iface.to_string()).or_insert_with(|| LldpIfaceState {
        name: iface.to_string(),
        listening: false,
        frames: 0,
        last_frame_at: None,
        last_error: None,
    });
    entry.listening = listening;
    entry.last_error = last_error;
}

fn spawn_listener(iface: String, inner: Arc<Mutex<LldpInner>>) {
    std::thread::Builder::new()
        .name(format!("lldp-{iface}"))
        .spawn(move || listen_forever(&iface, &inner))
        .ok();
}

/// 单接口监听循环：**断了要重连，不能一错判死**。
///
/// 收包失败不等于这个口废了——网桥口被 `master br-lan` 收编的瞬间、网桥拓扑变化、
/// 无线口重新上电，都会短暂 `ENETDOWN`。旧实现遇到任何非超时错误就 `return` 收掉线程，
/// 于是这个口此后永不收包，UI 上留一行「收包失败」红字直到进程重启（220 实测在
/// `br-lan` 的从站口上必然复现，而 Ostium 的 LAN 全是桥口）。
/// 现在：收包中断 → 关套接字 → 退避（2/4/8/16/30 秒）→ 重开；接口 down 时先等链路，
/// 恢复后自行清掉错误。接口真没了（`ifindex` 查不到）才退出，收尾交给 supervisor。
fn listen_forever(iface: &str, inner: &Arc<Mutex<LldpInner>>) {
    let mut attempt: u32 = 0;
    let mut buf = vec![0u8; 4096];
    loop {
        if ifindex_of(iface).is_none() {
            // 口已经不存在：状态由 supervisor 的 retire_missing_ifaces 清理。
            return;
        }
        if iface_operstate(iface).as_deref() == Some("down") {
            attempt = attempt.saturating_add(1);
            set_iface_state(
                inner,
                iface,
                false,
                Some("接口未启用（down），等链路恢复后自动重连".to_string()),
            );
            std::thread::sleep(retry_delay(attempt));
            continue;
        }
        let Some(ifindex) = ifindex_of(iface) else { return };
        let fd = match open_lldp_socket(ifindex) {
            Ok(fd) => fd,
            Err(err) => {
                attempt = attempt.saturating_add(1);
                let delay = retry_delay(attempt);
                set_iface_state(
                    inner,
                    iface,
                    false,
                    Some(format!("监听未建立：{err}，{} 秒后重试", delay.as_secs())),
                );
                std::thread::sleep(delay);
                continue;
            }
        };
        set_iface_state(inner, iface, true, None);
        attempt = 0;

        let reason = loop {
            let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0) };
            if n < 0 {
                let err = std::io::Error::last_os_error();
                if recv_is_heartbeat(&err) {
                    continue;
                }
                break err.to_string();
            }
            let frame = &buf[..n as usize];
            match lldp_payload(frame).and_then(parse_lldp_tlvs) {
                Ok(parsed) => {
                    let at = now_secs();
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.record_frame(iface, parsed, at);
                }
                Err(err) => {
                    // 不是 LLDP（协议过滤没拦住时可能是别的 802.3 帧）不计坏帧，
                    // 只有确认是 LLDP 但内容坏了才算，避免把噪声算成解析失败。
                    let is_lldp = frame.len() >= 14
                        && matches!(u16::from_be_bytes([frame[12], frame[13]]), ETH_P_LLDP);
                    if is_lldp {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.malformed_total += 1;
                        guard.last_error = Some(format!("接口 {iface} 丢弃坏帧：{err}"));
                    }
                }
            }
        };

        // 收包中断：关掉旧套接字，退避后重开。接口真没了下一轮开头就退出。
        unsafe { libc::close(fd) };
        attempt = attempt.saturating_add(1);
        let delay = retry_delay(attempt);
        set_iface_state(
            inner,
            iface,
            false,
            Some(format!("收包中断：{reason}，{} 秒后重连", delay.as_secs())),
        );
        std::thread::sleep(delay);
    }
}

/// `operstate` 为 `down` 说明链路没起来，此时开套接字只会立刻 `ENETDOWN`。
fn iface_operstate(iface: &str) -> Option<String> {
    std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate"))
        .ok()
        .map(|v| v.trim().to_string())
}

fn ifindex_of(iface: &str) -> Option<u32> {
    let cstr = CString::new(iface).ok()?;
    let index = unsafe { libc::if_nametoindex(cstr.as_ptr()) };
    (index > 0).then_some(index)
}

fn open_lldp_socket(ifindex: u32) -> Result<libc::c_int, String> {
    unsafe {
        let fd = libc::socket(
            libc::AF_PACKET,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::c_int::from(ETH_P_LLDP.to_be()),
        );
        if fd < 0 {
            return Err(format!("创建 AF_PACKET 套接字失败：{}", std::io::Error::last_os_error()));
        }
        let mut addr: libc::sockaddr_ll = std::mem::zeroed();
        addr.sll_family = libc::AF_PACKET as u16;
        addr.sll_protocol = ETH_P_LLDP.to_be();
        addr.sll_ifindex = ifindex as i32;
        if libc::bind(
            fd,
            &addr as *const libc::sockaddr_ll as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_ll>() as u32,
        ) != 0
        {
            let err = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(format!("绑定接口失败：{err}"));
        }
        let timeout = libc::timeval { tv_sec: RECV_TIMEOUT_SECS, tv_usec: 0 };
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &timeout as *const libc::timeval as *const libc::c_void,
            std::mem::size_of::<libc::timeval>() as u32,
        );
        Ok(fd)
    }
}

#[utoipa::path(
    get,
    path = "/lldp",
    tag = "System Config",
    operation_id = "get_lldp_neighbors",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<LldpSnapshot>)))
)]
pub async fn get_lldp_neighbors(
    State(app): State<LandscapeApp>,
) -> LandscapeApiResult<LldpSnapshot> {
    LandscapeApiResp::success(app.lldp.snapshot())
}

pub fn get_lldp_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(get_lldp_neighbors))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 现场实际发往 `01:80:c2:00:00:0e`（nearest bridge）；测试帧按同样的目的地址构造。
    const LLDP_DST: [u8; 6] = [0x01, 0x80, 0xc2, 0x00, 0x00, 0x0e];

    fn tlv(t: u8, value: &[u8]) -> Vec<u8> {
        let header = ((t as u16) << 9) | (value.len() as u16 & 0x01ff);
        let mut out = header.to_be_bytes().to_vec();
        out.extend_from_slice(value);
        out
    }

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&LLDP_DST);
        out.extend_from_slice(&[0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        out.extend_from_slice(&ETH_P_LLDP.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn sample_payload() -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend(tlv(1, &[4, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]));
        payload.extend(tlv(2, &[7, b'e', b't', b'h', b'0']));
        payload.extend(tlv(3, &[0, 120]));
        payload.extend(tlv(5, b"sw-core-1"));
        payload.extend(tlv(8, &[5, 1, 192, 168, 5, 2, 2, 0, 0, 0, 0, 0]));
        payload.extend(tlv(0, &[]));
        payload
    }

    #[test]
    fn parses_chassis_port_ttl_and_system_name() {
        let parsed = parse_lldp_tlvs(&sample_payload()).expect("应能解析");
        assert_eq!(parsed.chassis_id, "aa:bb:cc:dd:ee:ff");
        assert_eq!(parsed.chassis_kind, "mac");
        assert_eq!(parsed.port_id, "eth0");
        assert_eq!(parsed.port_kind, "locally_assigned");
        assert_eq!(parsed.ttl_secs, 120);
        assert_eq!(parsed.system_name.as_deref(), Some("sw-core-1"));
        assert_eq!(parsed.mgmt_addr.as_deref(), Some("192.168.5.2"));
    }

    #[test]
    fn rejects_truncated_tlv_instead_of_guessing() {
        let mut payload = tlv(1, &[4, 1, 2, 3, 4, 5, 6]);
        payload.extend_from_slice(&[0x12, 0x20]); // 声称 288 字节，实际没有
        let err = parse_lldp_tlvs(&payload).unwrap_err();
        assert!(err.contains("超出报文"), "{err}");
    }

    #[test]
    fn requires_chassis_port_and_ttl() {
        let mut only_ttl = Vec::new();
        only_ttl.extend(tlv(3, &[0, 120]));
        let err = parse_lldp_tlvs(&only_ttl).unwrap_err();
        assert!(err.contains("chassis"), "{err}");

        let mut no_ttl = Vec::new();
        no_ttl.extend(tlv(1, &[4, 1, 2, 3, 4, 5, 6]));
        no_ttl.extend(tlv(2, &[7, b'p']));
        let err = parse_lldp_tlvs(&no_ttl).unwrap_err();
        assert!(err.contains("TTL"), "{err}");
    }

    #[test]
    fn rejects_non_lldp_frames() {
        let mut f = frame(&sample_payload());
        f[12] = 0x08;
        f[13] = 0x00;
        let err = lldp_payload(&f).unwrap_err();
        assert!(err.contains("不是 LLDP"), "{err}");

        let short = lldp_payload(&[0u8; 10]).unwrap_err();
        assert!(short.contains("不足"), "{short}");
    }

    #[test]
    fn strips_single_vlan_tag_before_parsing() {
        let payload = sample_payload();
        let mut f = Vec::new();
        f.extend_from_slice(&LLDP_DST);
        f.extend_from_slice(&[0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        f.extend_from_slice(&0x8100u16.to_be_bytes());
        f.extend_from_slice(&[0x00, 0x64]); // VLAN 100
        f.extend_from_slice(&ETH_P_LLDP.to_be_bytes());
        f.extend_from_slice(&payload);
        let parsed = parse_lldp_tlvs(lldp_payload(&f).unwrap()).unwrap();
        assert_eq!(parsed.chassis_id, "aa:bb:cc:dd:ee:ff");
    }

    #[test]
    fn frame_is_received_and_expires_after_ttl() {
        let mut inner = LldpInner::default();
        inner.ifaces.insert(
            "br-lan".to_string(),
            LldpIfaceState {
                name: "br-lan".to_string(),
                listening: true,
                frames: 0,
                last_frame_at: None,
                last_error: None,
            },
        );
        let parsed = parse_lldp_tlvs(&sample_payload()).unwrap();
        // 用“现在”作基准：过期剔除按当前时间算，随便挑个历史时间戳会被当成早已过期。
        let at = now_secs();
        inner.record_frame("br-lan", parsed.clone(), at);
        assert_eq!(inner.snapshot().neighbors.len(), 1);

        // 同一对端再发一次：不新增条目，只刷新 last_seen / expires_at。
        inner.record_frame("br-lan", parsed, at + 60);
        let snap = inner.snapshot();
        assert_eq!(snap.neighbors.len(), 1);
        assert_eq!(snap.neighbors[0].last_seen, at + 60);
        assert_eq!(snap.neighbors[0].first_seen, at);
        assert_eq!(snap.neighbors[0].expires_at, at + 180);
        assert_eq!(snap.ifaces[0].frames, 2);
    }

    #[test]
    fn candidate_ifaces_skip_loopback_and_container_wiring() {
        assert!(is_candidate_name("br-lan"));
        assert!(is_candidate_name("ens18"));
        assert!(!is_candidate_name("lo"));
        assert!(!is_candidate_name("veth12ab34"));
        assert!(!is_candidate_name("docker0"));
        assert!(!is_candidate_name("virbr0"));
        assert!(!is_candidate_name("lxcbr0"));
    }

    #[test]
    fn expired_neighbor_disappears_from_snapshot() {
        let mut inner = LldpInner::default();
        let parsed = parse_lldp_tlvs(&sample_payload()).unwrap();
        let at = now_secs() - 10_000;
        inner.record_frame("br-lan", parsed, at);
        // 记录时按 TTL 算过期时间，早已过期 → 快照里必须为空，不能靠“上次见过”留着。
        assert_eq!(inner.snapshot().neighbors.len(), 0);
    }

    #[test]
    fn neighbor_goes_away_with_its_interface() {
        let mut inner = LldpInner::default();
        for name in ["br-lan", "ens19"] {
            inner.ifaces.insert(
                name.to_string(),
                LldpIfaceState {
                    name: name.to_string(),
                    listening: true,
                    frames: 0,
                    last_frame_at: None,
                    last_error: None,
                },
            );
        }
        let parsed = parse_lldp_tlvs(&sample_payload()).unwrap();
        let at = now_secs();
        inner.record_frame("br-lan", parsed.clone(), at);
        inner.record_frame("ens19", parsed, at);
        assert_eq!(inner.snapshot().neighbors.len(), 2);

        // ens19 被删掉（拔线/删临时口）：它的邻居要立刻作废，不能等 TTL 到期。
        inner.retire_missing_ifaces(&["br-lan".to_string()]);
        let snap = inner.snapshot();
        assert_eq!(snap.neighbors.len(), 1);
        assert_eq!(snap.neighbors[0].iface, "br-lan");
        assert_eq!(snap.ifaces.len(), 1);

        // 同一次调用重复跑不误删：接口还在的邻居保持不动。
        inner.retire_missing_ifaces(&["br-lan".to_string()]);
        assert_eq!(inner.snapshot().neighbors.len(), 1);
    }

    /// 重连退避必须单调递增并封顶，否则桥口抖动时会把 CPU 打满或长期不再尝试。
    #[test]
    fn retry_delay_backs_off_and_caps() {
        let secs: Vec<u64> = (1..=7).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(secs, vec![2, 4, 8, 16, 30, 30, 30]);
        assert!(secs.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(retry_delay(u32::MAX).as_secs(), RETRY_MAX_SECS);
    }

    /// 收包超时与信号打断要按正常节拍放过，其余错误才算中断（要重连）。
    #[test]
    fn only_timeout_and_signal_are_heartbeat() {
        use std::io::{Error, ErrorKind};
        assert!(recv_is_heartbeat(&Error::from(ErrorKind::WouldBlock)));
        assert!(recv_is_heartbeat(&Error::from_raw_os_error(libc::EAGAIN)));
        assert!(recv_is_heartbeat(&Error::from_raw_os_error(libc::EINTR)));
        // 220 桥口实测：收编进 br-lan 时 recv 会返回 ENETDOWN，这个必须走重连。
        assert!(!recv_is_heartbeat(&Error::from_raw_os_error(libc::ENETDOWN)));
        assert!(!recv_is_heartbeat(&Error::from_raw_os_error(libc::EBADF)));
    }

    /// 接口错误要能自愈：重连成功后 `listening` 与 `last_error` 一起清掉，
    /// 否则 UI 会一直挂着「收包中断」红字。
    #[test]
    fn iface_error_clears_after_reconnect() {
        let inner = Arc::new(Mutex::new(LldpInner::default()));
        set_iface_state(&inner, "br-lan", true, Some("收包中断：Network is down".to_string()));
        {
            let mut guard = inner.lock().unwrap();
            let state = guard.ifaces.get_mut("br-lan").unwrap();
            state.frames = 7;
            state.last_frame_at = Some(123);
        }
        assert!(inner.lock().unwrap().snapshot().last_error.is_some());

        set_iface_state(&inner, "br-lan", true, None);
        let snap = inner.lock().unwrap().snapshot();
        let state = snap.ifaces.iter().find(|i| i.name == "br-lan").unwrap();
        assert!(state.listening);
        assert!(state.last_error.is_none());
        // 重连不清计数：否则「此口收到过几帧」会随抖动归零。
        assert_eq!(state.frames, 7);
        assert_eq!(state.last_frame_at, Some(123));
        assert_eq!(snap.last_error, None);
    }
}
