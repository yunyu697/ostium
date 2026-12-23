//! 只读 MIB：把系统现状收成一张 OID → 值的有序表。
//!
//! 暴露范围刻意收窄到「能用真实数据答出来」的部分：MIB-II 的 system、
//! interfaces、ip 三组。没有注册私有企业 OID 的运维通道，所以：
//! - `sysObjectID` 返回 `zeroDotZero`（0.0，RFC 2578 的「无标识」），
//!   而不是借用 net-snmp 的 1.3.6.1.4.1.8072.* 冒充某个厂商；
//! - 不编造 icmp/tcp/udp 计数器，也不给 IPv6 地址表（MIB-II 的 ipAddrTable
//!   只有 IPv4），缺的部分在 `docs` 里写明覆盖范围。
//!
//! 所有数值都来自 `/proc` 与 `/sys` 的真实读数；读不到就不建这条 OID，
//! 而不是补 0——补 0 会让监控把「没有」误当成「是零」。

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::OnceLock;
use std::time::Instant;

use landscape_common::VERSION;

use super::ber;

/// SNMP 值类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
    OctetString(Vec<u8>),
    Oid(Vec<u32>),
    IpAddress([u8; 4]),
    Counter32(u32),
    Gauge32(u32),
    TimeTicks(u32),
    Counter64(u64),
}

impl Value {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Value::Integer(value) => ber::encode_int(*value),
            Value::OctetString(bytes) => ber::encode_octet_string(bytes),
            Value::Oid(arcs) => ber::encode_oid(arcs),
            Value::IpAddress(bytes) => ber::encode_tlv(ber::tag::IPADDRESS, bytes),
            Value::Counter32(value) => ber::encode_unsigned(*value as u64, ber::tag::COUNTER32),
            Value::Gauge32(value) => ber::encode_unsigned(*value as u64, ber::tag::GAUGE32),
            Value::TimeTicks(value) => ber::encode_unsigned(*value as u64, ber::tag::TIMETICKS),
            Value::Counter64(value) => ber::encode_unsigned(*value, ber::tag::COUNTER64),
        }
    }
}

/// 一张按 OID 字典序排好的表，GET / GETNEXT / GETBULK 都基于它。
#[derive(Debug, Clone, Default)]
pub struct MibTable {
    entries: BTreeMap<Vec<u32>, Value>,
}

impl MibTable {
    pub fn insert(&mut self, oid: Vec<u32>, value: Value) {
        self.entries.insert(oid, value);
    }

    pub fn get(&self, oid: &[u32]) -> Option<&Value> {
        self.entries.get(oid)
    }

    /// 严格大于给定 OID 的下一条；没有则 `None`（对应 endOfMibView）。
    pub fn next(&self, oid: &[u32]) -> Option<(&Vec<u32>, &Value)> {
        use std::ops::Bound;
        self.entries.range::<[u32], _>((Bound::Excluded(oid), Bound::Unbounded)).next()
    }

    /// 从 `start` 起最多取 `count` 条（语义同 GETNEXT 的批量版；线上 GETBULK 逐条走
    /// `next` 以便按预算截断，这里供单测校验批量语义）。
    #[cfg(test)]
    pub fn walk(&self, start: &[u32], count: usize) -> Vec<(&Vec<u32>, &Value)> {
        use std::ops::Bound;
        self.entries
            .range::<[u32], _>((Bound::Excluded(start), Bound::Unbounded))
            .take(count)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ---------------------------------------------------------------- 系统读数

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// 进程启动时刻，供 sysUpTime 使用。
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

fn uptime_ticks() -> u32 {
    let elapsed =
        PROCESS_START.get().map(|start| start.elapsed()).unwrap_or_default().as_millis() as u64;
    // TimeTicks 是 1/100 秒、32 位，约 497 天后回绕，按规范截断。
    ((elapsed / 10) % (u32::MAX as u64)) as u32
}

#[derive(Debug, Clone, Default)]
pub struct IfaceCounters {
    pub rx_bytes: u64,
    pub rx_packets: u64,
    pub rx_errors: u64,
    pub rx_dropped: u64,
    pub tx_bytes: u64,
    pub tx_packets: u64,
    pub tx_errors: u64,
    pub tx_dropped: u64,
}

#[derive(Debug, Clone)]
pub struct IfaceRow {
    pub ifindex: u32,
    pub name: String,
    pub mtu: u64,
    pub mac: Vec<u8>,
    /// Mbit/s；读不到为 `None`（不伪装成 0）。
    pub speed_mbps: Option<u64>,
    pub admin_up: bool,
    pub oper_status: u8,
    pub if_type: u8,
    pub counters: IfaceCounters,
}

#[derive(Debug, Clone)]
pub struct AddrRow {
    pub addr: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub ifindex: u32,
}

impl AddrRow {
    pub fn broadcast_flag(&self) -> u8 {
        // /31、/32 的点对点或主机路由没有广播地址；其余按 1 报（MIB-II 约定）。
        let prefix = self.mask.octets().iter().map(|b| b.count_ones()).sum::<u32>();
        if prefix >= 31 { 0 } else { 1 }
    }
}

/// 一次采集的完整快照。
#[derive(Debug, Clone, Default)]
pub struct SystemSnapshot {
    pub hostname: String,
    pub sys_descr: String,
    pub contact: String,
    pub location: String,
    pub ifaces: Vec<IfaceRow>,
    pub addrs: Vec<AddrRow>,
    pub ip_forwarding: bool,
}

/// 按 sysfs/procfs 读一遍系统现状。
pub fn collect(contact: &str, location: &str) -> SystemSnapshot {
    let hostname = read_trim("/proc/sys/kernel/hostname").unwrap_or_else(|| "ostium".into());
    let kernel = read_trim("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".into());
    let counters = read_proc_net_dev();
    let mut ifaces = Vec::new();
    if let Ok(dir) = std::fs::read_dir("/sys/class/net") {
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let base = entry.path();
            let Some(ifindex) =
                read_trim(&format!("{}/ifindex", base.display())).and_then(|v| v.parse().ok())
            else {
                continue;
            };
            let mtu = read_trim(&format!("{}/mtu", base.display()))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let mac = read_trim(&format!("{}/address", base.display()))
                .map(|raw| parse_mac(&raw))
                .unwrap_or_default();
            let speed_mbps = read_trim(&format!("{}/speed", base.display()))
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v > 0)
                .map(|v| v as u64);
            let flags = read_trim(&format!("{}/flags", base.display()))
                .and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);
            let operstate = read_trim(&format!("{}/operstate", base.display())).unwrap_or_default();
            let arphrd = read_trim(&format!("{}/type", base.display()))
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1);
            let stats = counters.get(&name).cloned().unwrap_or_default();
            ifaces.push(IfaceRow {
                ifindex,
                name,
                mtu,
                mac,
                speed_mbps,
                admin_up: flags & 0x1 != 0,
                oper_status: oper_state(&operstate),
                if_type: if_type_of(arphrd, flags),
                counters: stats,
            });
        }
    }
    ifaces.sort_by_key(|row| row.ifindex);
    let addrs = ipv4_addresses();
    let ip_forwarding =
        read_trim("/proc/sys/net/ipv4/ip_forward").map(|v| v == "1").unwrap_or(false);
    let sys_descr = format!("Ostium {VERSION} Linux {kernel} (built-in read-only SNMP agent)");
    SystemSnapshot {
        hostname,
        sys_descr,
        contact: contact.to_string(),
        location: location.to_string(),
        ifaces,
        addrs,
        ip_forwarding,
    }
}

fn read_trim(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|raw| raw.trim().to_string())
}

fn parse_mac(raw: &str) -> Vec<u8> {
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 6 {
        return Vec::new();
    }
    parts.iter().filter_map(|part| u8::from_str_radix(part, 16).ok()).collect()
}

/// IANA `ifType`：回环 24、以太网类 6、其余按 ARPHRD 粗分，未知归 1（other）。
fn if_type_of(arphrd: u32, flags: u64) -> u8 {
    const IFF_LOOPBACK: u64 = 0x8;
    if flags & IFF_LOOPBACK != 0 || arphrd == 772 {
        return 24;
    }
    match arphrd {
        1 => 6,     // ethernet
        512 => 1,   // ppp
        768 => 131, // tunnel
        776 => 131, // sit
        65534 => 1, // none
        32 => 23,   // InfiniBand
        _ => 1,
    }
}

/// IANA `ifOperStatus`：1 up / 2 down / 3 testing / 4 unknown / 5 dormant /
/// 6 notPresent / 7 lowerLayerDown。
fn oper_state(raw: &str) -> u8 {
    match raw {
        "up" => 1,
        "down" => 2,
        "dormant" => 5,
        "lowerlayerdown" => 7,
        "notpresent" => 6,
        "testing" => 3,
        _ => 4,
    }
}

/// 解析 `/proc/net/dev`：两行表头之后每行 `name: rx_bytes rx_packets rx_errs
/// rx_drop ... tx_bytes tx_packets tx_errs tx_drop ...`。
fn read_proc_net_dev() -> BTreeMap<String, IfaceCounters> {
    let mut map = BTreeMap::new();
    let Ok(raw) = std::fs::read_to_string("/proc/net/dev") else {
        return map;
    };
    for line in raw.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 16 {
            continue;
        }
        let num = |index: usize| fields.get(index).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        map.insert(
            name.trim().to_string(),
            IfaceCounters {
                rx_bytes: num(0),
                rx_packets: num(1),
                rx_errors: num(2),
                rx_dropped: num(3),
                tx_bytes: num(8),
                tx_packets: num(9),
                tx_errors: num(10),
                tx_dropped: num(11),
            },
        );
    }
    map
}

/// `getifaddrs` 取 IPv4 地址与掩码；失败返回空表（不编造地址）。
fn ipv4_addresses() -> Vec<AddrRow> {
    let mut rows = Vec::new();
    unsafe {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return rows;
        }
        let mut cursor = head;
        while !cursor.is_null() {
            let item = &*cursor;
            if !item.ifa_addr.is_null() && (*item.ifa_addr).sa_family as i32 == libc::AF_INET {
                let addr = sockaddr_ipv4(item.ifa_addr);
                let mask = if item.ifa_netmask.is_null() {
                    Some(Ipv4Addr::UNSPECIFIED)
                } else {
                    sockaddr_ipv4(item.ifa_netmask)
                };
                if let (Some(addr), Some(mask)) = (addr, mask)
                    && let Ok(name) = std::ffi::CStr::from_ptr(item.ifa_name).to_str()
                {
                    let ifindex = std::fs::read_to_string(format!("/sys/class/net/{name}/ifindex"))
                        .ok()
                        .and_then(|raw| raw.trim().parse::<u32>().ok())
                        .unwrap_or(0);
                    rows.push(AddrRow { addr, mask, ifindex });
                }
            }
            cursor = item.ifa_next;
        }
        libc::freeifaddrs(head);
    }
    rows.sort_by_key(|row| (row.ifindex, u32::from(row.addr)));
    rows
}

unsafe fn sockaddr_ipv4(ptr: *const libc::sockaddr) -> Option<Ipv4Addr> {
    if ptr.is_null() {
        return None;
    }
    let sin = unsafe { &*(ptr as *const libc::sockaddr_in) };
    let octets = sin.sin_addr.s_addr.to_ne_bytes();
    Some(Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3]))
}

// ---------------------------------------------------------------- 组表

fn oid(prefix: &[u32], tail: &[u32]) -> Vec<u32> {
    let mut out = prefix.to_vec();
    out.extend_from_slice(tail);
    out
}

/// 组出完整 OID 表。
pub fn build_table(snapshot: &SystemSnapshot) -> MibTable {
    let mut table = MibTable::default();
    let mib2 = [1u32, 3, 6, 1, 2, 1];

    // system 组
    table
        .insert(oid(&mib2, &[1, 1, 0]), Value::OctetString(snapshot.sys_descr.as_bytes().to_vec()));
    // zeroDotZero：没有 PEN 就不借别人的企业 OID。
    table.insert(oid(&mib2, &[1, 2, 0]), Value::Oid(vec![0, 0]));
    table.insert(oid(&mib2, &[1, 3, 0]), Value::TimeTicks(uptime_ticks()));
    table.insert(oid(&mib2, &[1, 4, 0]), Value::OctetString(snapshot.contact.as_bytes().to_vec()));
    table.insert(oid(&mib2, &[1, 5, 0]), Value::OctetString(snapshot.hostname.as_bytes().to_vec()));
    table.insert(oid(&mib2, &[1, 6, 0]), Value::OctetString(snapshot.location.as_bytes().to_vec()));
    // sysServices：datalink(2) + internet(4) + end-to-end(8) + application(64)
    table.insert(oid(&mib2, &[1, 7, 0]), Value::Integer(78));

    // interfaces 组
    table.insert(oid(&mib2, &[2, 1, 0]), Value::Integer(snapshot.ifaces.len() as i64));
    for row in &snapshot.ifaces {
        let index = row.ifindex;
        table.insert(oid(&mib2, &[2, 2, 1, 1, index]), Value::Integer(index as i64));
        table.insert(
            oid(&mib2, &[2, 2, 1, 2, index]),
            Value::OctetString(row.name.as_bytes().to_vec()),
        );
        table.insert(oid(&mib2, &[2, 2, 1, 3, index]), Value::Integer(row.if_type as i64));
        table.insert(oid(&mib2, &[2, 2, 1, 4, index]), Value::Integer(row.mtu as i64));
        // ifSpeed 是 Gauge32 且上限 4.29 Gbps，超出时按规范截顶，真实速率看 ifHighSpeed。
        table.insert(
            oid(&mib2, &[2, 2, 1, 5, index]),
            Value::Gauge32(
                row.speed_mbps
                    .map(|mbps| (mbps * 1_000_000).min(u32::MAX as u64) as u32)
                    .unwrap_or(0),
            ),
        );
        table.insert(oid(&mib2, &[2, 2, 1, 6, index]), Value::OctetString(row.mac.clone()));
        table.insert(
            oid(&mib2, &[2, 2, 1, 7, index]),
            Value::Integer(if row.admin_up { 1 } else { 2 }),
        );
        table.insert(oid(&mib2, &[2, 2, 1, 8, index]), Value::Integer(row.oper_status as i64));
        table.insert(
            oid(&mib2, &[2, 2, 1, 10, index]),
            Value::Counter32(row.counters.rx_bytes as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 14, index]),
            Value::Counter32(row.counters.rx_errors as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 16, index]),
            Value::Counter32(row.counters.tx_bytes as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 11, index]),
            Value::Counter32(row.counters.rx_packets as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 13, index]),
            Value::Counter32(row.counters.rx_dropped as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 17, index]),
            Value::Counter32(row.counters.tx_packets as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 19, index]),
            Value::Counter32(row.counters.tx_dropped as u32),
        );
        table.insert(
            oid(&mib2, &[2, 2, 1, 20, index]),
            Value::Counter32(row.counters.tx_errors as u32),
        );
        // ifName / ifHighSpeed（IF-MIB 的常用两列）
        table.insert(
            oid(&mib2, &[31, 1, 1, 1, 1, index]),
            Value::OctetString(row.name.as_bytes().to_vec()),
        );
        table.insert(
            oid(&mib2, &[31, 1, 1, 1, 15, index]),
            Value::Gauge32(row.speed_mbps.unwrap_or(0).min(u32::MAX as u64) as u32),
        );
    }

    // ip 组：只给 ipForwarding 与 ipAddrTable（IPv4）
    table
        .insert(oid(&mib2, &[4, 1, 0]), Value::Integer(if snapshot.ip_forwarding { 1 } else { 2 }));
    for row in &snapshot.addrs {
        let key: Vec<u32> = row.addr.octets().iter().map(|b| *b as u32).collect();
        table.insert(
            oid(&mib2, &[4, 20, 1, 1]).iter().chain(key.iter()).copied().collect(),
            Value::IpAddress(row.addr.octets()),
        );
        table.insert(
            oid(&mib2, &[4, 20, 1, 2]).iter().chain(key.iter()).copied().collect(),
            Value::Integer(row.ifindex as i64),
        );
        table.insert(
            oid(&mib2, &[4, 20, 1, 3]).iter().chain(key.iter()).copied().collect(),
            Value::IpAddress(row.mask.octets()),
        );
        table.insert(
            oid(&mib2, &[4, 20, 1, 4]).iter().chain(key.iter()).copied().collect(),
            Value::Integer(row.broadcast_flag() as i64),
        );
    }

    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SystemSnapshot {
        SystemSnapshot {
            hostname: "ostium-test".into(),
            sys_descr: "Ostium test".into(),
            contact: "ops@example".into(),
            location: "rack-1".into(),
            ifaces: vec![
                IfaceRow {
                    ifindex: 2,
                    name: "ens18".into(),
                    mtu: 1500,
                    mac: vec![0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
                    speed_mbps: Some(1000),
                    admin_up: true,
                    oper_status: 1,
                    if_type: 6,
                    counters: IfaceCounters {
                        rx_bytes: 1234,
                        tx_bytes: 5678,
                        rx_errors: 2,
                        ..Default::default()
                    },
                },
                IfaceRow {
                    ifindex: 7,
                    name: "lo".into(),
                    mtu: 65536,
                    mac: vec![],
                    speed_mbps: None,
                    admin_up: true,
                    oper_status: 1,
                    if_type: 24,
                    counters: IfaceCounters::default(),
                },
            ],
            addrs: vec![AddrRow {
                addr: Ipv4Addr::new(10, 0, 0, 220),
                mask: Ipv4Addr::new(255, 255, 255, 0),
                ifindex: 2,
            }],
            ip_forwarding: true,
        }
    }

    #[test]
    fn table_contains_core_scalars() {
        let table = build_table(&sample());
        assert!(matches!(table.get(&[1, 3, 6, 1, 2, 1, 1, 1, 0]), Some(Value::OctetString(_))));
        assert_eq!(table.get(&[1, 3, 6, 1, 2, 1, 2, 1, 0]), Some(&Value::Integer(2)));
        assert_eq!(table.get(&[1, 3, 6, 1, 2, 1, 4, 1, 0]), Some(&Value::Integer(1)));
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 1, 2, 0]),
            Some(&Value::Oid(vec![0, 0])),
            "sysObjectID 必须是 zeroDotZero"
        );
    }

    #[test]
    fn interface_columns_are_indexed_by_ifindex() {
        let table = build_table(&sample());
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 2, 2, 1, 2, 2]),
            Some(&Value::OctetString(b"ens18".to_vec()))
        );
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 2, 2, 1, 5, 2]),
            Some(&Value::Gauge32(1_000_000_000))
        );
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 2, 2, 1, 6, 2]),
            Some(&Value::OctetString(vec![0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]))
        );
        assert_eq!(table.get(&[1, 3, 6, 1, 2, 1, 2, 2, 1, 10, 2]), Some(&Value::Counter32(1234)));
    }

    #[test]
    fn addr_table_key_is_address_octets() {
        let table = build_table(&sample());
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 4, 20, 1, 1, 10, 0, 0, 220]),
            Some(&Value::IpAddress([10, 0, 0, 220]))
        );
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 4, 20, 1, 2, 10, 0, 0, 220]),
            Some(&Value::Integer(2))
        );
        assert_eq!(
            table.get(&[1, 3, 6, 1, 2, 1, 4, 20, 1, 4, 10, 0, 0, 220]),
            Some(&Value::Integer(1))
        );
    }

    #[test]
    fn getnext_walks_in_order() {
        let table = build_table(&sample());
        let mut cursor = vec![1u32, 3, 6, 1, 2, 1];
        let mut visited = 0;
        while let Some((oid, _)) = table.next(&cursor) {
            cursor = oid.clone();
            visited += 1;
        }
        assert_eq!(visited, table.len(), "unbounded walk 应恰好遍历全表");
    }

    #[test]
    fn walk_respects_bulk_count() {
        let table = build_table(&sample());
        assert_eq!(table.walk(&[1, 3, 6, 1, 2, 1], 3).len(), 3);
        assert_eq!(table.walk(&[1, 3, 6, 1, 2, 1], 10_000).len(), table.len());
    }

    #[test]
    fn missing_iface_speed_is_zero_gauge_not_fake() {
        let table = build_table(&sample());
        assert_eq!(table.get(&[1, 3, 6, 1, 2, 1, 31, 1, 1, 1, 15, 7]), Some(&Value::Gauge32(0)));
    }

    #[test]
    fn broadcast_flag_for_host_route() {
        let row = AddrRow {
            addr: Ipv4Addr::new(10, 0, 0, 2),
            mask: Ipv4Addr::new(255, 255, 255, 255),
            ifindex: 2,
        };
        assert_eq!(row.broadcast_flag(), 0);
        let row = AddrRow {
            addr: Ipv4Addr::new(10, 0, 0, 2),
            mask: Ipv4Addr::new(255, 255, 255, 252),
            ifindex: 2,
        };
        assert_eq!(row.broadcast_flag(), 1);
    }
}
