//! NetFlow v5 导出。
//!
//! 数据来源是 eBPF 侧的**累计字节/报文计数**（`MetricService::flow_totals`），
//! 这里只做差值与打包——不用速率反推字节，避免把丢包和采样抖动放大成假流量。
//!
//! 三条口径写死在这里：
//! - NetFlow v5 只有 IPv4 字段，IPv6 连接直接跳过并计数，不塞进 u32 地址字段；
//! - 每条连接拆成两条**单向**记录（正向 / 反向），符合 v5 的单向语义，
//!   也让标准收集端（nfdump / ntopng）能按方向统计；
//! - 首次见到的连接把它已有的累计量作为一条记录发出（first = 连接创建时刻），
//!   之后每轮只发增量；连接消失时再发最后一段增量。这样字节总数守恒，
//!   220 上可以拿 eBPF 侧累计值和收集端汇总对账。

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use landscape::metric::MetricService;
use landscape_common::observability::{FlowExportConfig, current as current_config};
use once_cell::sync::Lazy;
use serde::Serialize;
use tokio::net::UdpSocket;

/// 一个报文最多 30 条记录（v5 约定，避免超过常见 MTU）。
const MAX_RECORDS_PER_PACKET: usize = 30;
const RECORD_LEN: usize = 48;
const HEADER_LEN: usize = 24;
const SEND_TIMEOUT: Duration = Duration::from_secs(2);
/// 目标测试里等 ICMP 端口不可达的时长（UDP 收集器本身不回包）。
const PROBE_WAIT: Duration = Duration::from_millis(400);
/// 已在失败态时，每轮导出后等 ICMP 差错的时长：UDP 发送成功只说明包出了本机，
/// 不等这一下，「收集器早停了」就会被成功计数盖掉。
const VERIFY_WAIT: Duration = Duration::from_millis(150);

#[derive(Debug, Default, Clone, Serialize, utoipa::ToSchema)]
pub struct FlowExportStatus {
    pub enabled: bool,
    pub collector: String,
    pub port: u16,
    pub interval_secs: u64,
    pub tracked_flows: usize,
    pub records_sent: u64,
    pub packets_sent: u64,
    pub skipped_ipv6: u64,
    pub skipped_zero: u64,
    /// 连续失败的导出轮数；成功一轮即归零。告警判据用它，而不是累计失败。
    pub consecutive_failures: u64,
    pub last_error: Option<String>,
    pub last_export_at: Option<u64>,
}

#[derive(Default)]
struct Counters {
    records_sent: AtomicU64,
    packets_sent: AtomicU64,
    skipped_ipv6: AtomicU64,
    skipped_zero: AtomicU64,
    tracked_flows: AtomicU64,
    last_export_at: AtomicU64,
    consecutive_failures: AtomicU64,
}

static COUNTERS: Lazy<Counters> = Lazy::new(Counters::default);
static LAST_ERROR: Lazy<std::sync::Mutex<Option<String>>> =
    Lazy::new(|| std::sync::Mutex::new(None));
static START: Lazy<Instant> = Lazy::new(Instant::now);
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

pub fn status(config: &FlowExportConfig) -> FlowExportStatus {
    let last = COUNTERS.last_export_at.load(Ordering::Relaxed);
    FlowExportStatus {
        enabled: config.enabled,
        collector: config.collector.clone(),
        port: config.port,
        interval_secs: config.interval_secs,
        tracked_flows: COUNTERS.tracked_flows.load(Ordering::Relaxed) as usize,
        records_sent: COUNTERS.records_sent.load(Ordering::Relaxed),
        packets_sent: COUNTERS.packets_sent.load(Ordering::Relaxed),
        skipped_ipv6: COUNTERS.skipped_ipv6.load(Ordering::Relaxed),
        skipped_zero: COUNTERS.skipped_zero.load(Ordering::Relaxed),
        consecutive_failures: COUNTERS.consecutive_failures.load(Ordering::Relaxed),
        last_error: LAST_ERROR.lock().ok().and_then(|guard| guard.clone()),
        last_export_at: if last == 0 { None } else { Some(last) },
    }
}

/// 连接标识：五元组 + 入接口。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlowKey {
    pub src_ip: IpAddr,
    pub dst_ip: IpAddr,
    pub src_port: u16,
    pub dst_port: u16,
    pub l4_proto: u8,
    pub ifindex: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Counters4 {
    ingress_bytes: u64,
    egress_bytes: u64,
    ingress_packets: u64,
    egress_packets: u64,
    /// 这条流在导出器时基里的起点；一旦确定就不再变，后续记录沿用。
    first_uptime_ms: u64,
}

/// 一条待发出的单向记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub src_ip: [u8; 4],
    pub dst_ip: [u8; 4],
    pub input: u16,
    pub output: u16,
    pub packets: u32,
    pub octets: u32,
    pub first_ms: u32,
    pub last_ms: u32,
    pub src_port: u16,
    pub dst_port: u16,
    pub proto: u8,
    pub tcp_flags: u8,
}

fn uptime_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

fn now_secs() -> u64 {
    landscape_common::observability::now_secs()
}

/// 导出器主循环。配置关闭时只休眠，不做任何采集。
pub async fn run_exporter(metric: MetricService) {
    let mut previous: HashMap<FlowKey, Counters4> = HashMap::new();
    loop {
        let config = current_config().flow.clone();
        if !config.enabled {
            previous.clear();
            COUNTERS.tracked_flows.store(0, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }
        let interval = config.interval_secs.clamp(10, 300);
        tokio::time::sleep(Duration::from_secs(interval)).await;
        // 睡眠期间可能被关掉：醒来再确认一次，避免关闭后仍往外发。
        let config = current_config().flow.clone();
        if !config.enabled {
            previous.clear();
            continue;
        }
        let totals = metric.flow_totals().await;
        let (records, next_previous) =
            collect_records(&totals, &previous, uptime_ms(), interval * 1000);
        previous = next_previous;
        COUNTERS.tracked_flows.store(previous.len() as u64, Ordering::Relaxed);
        if records.is_empty() {
            continue;
        }
        match send_records(&config, &records).await {
            Ok(packets) => {
                COUNTERS.packets_sent.fetch_add(packets as u64, Ordering::Relaxed);
                COUNTERS.records_sent.fetch_add(records.len() as u64, Ordering::Relaxed);
                COUNTERS.last_export_at.store(now_secs(), Ordering::Relaxed);
                COUNTERS.consecutive_failures.store(0, Ordering::Relaxed);
                if let Ok(mut guard) = LAST_ERROR.lock() {
                    *guard = None;
                }
            }
            Err(error) => {
                COUNTERS.consecutive_failures.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut guard) = LAST_ERROR.lock() {
                    *guard = Some(error);
                }
            }
        }
    }
}

/// 把「连接创建时刻」（Unix 毫秒）换算成导出器时基里的起点。
///
/// NetFlow v5 的 first/last 是 `sysUptime` 毫秒，不是墙上时间，所以要减掉进程
/// 已经跑了多久。`create_ms` 明显不是 Unix 毫秒时（比如某些内核路径给的是
/// 单调时钟），不猜，直接按「本轮之前一个采样间隔」处理，并在文档里写明这是近似。
fn first_uptime_ms(now_uptime_ms: u64, create_ms: u64, interval_ms: u64, now_unix_ms: u64) -> u64 {
    const UNIX_MS_FLOOR: u64 = 1_600_000_000_000;
    if create_ms >= UNIX_MS_FLOOR && now_unix_ms > create_ms {
        let age = now_unix_ms - create_ms;
        return now_uptime_ms.saturating_sub(age);
    }
    now_uptime_ms.saturating_sub(interval_ms)
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
/// 纯函数：把累计计数快照换算成本轮要发的记录。抽出来是为了能单测。
pub(crate) fn collect_records(
    totals: &[landscape::metric::FlowTotal],
    previous: &HashMap<FlowKey, Counters4>,
    uptime_ms: u64,
    interval_ms: u64,
) -> (Vec<Record>, HashMap<FlowKey, Counters4>) {
    let mut records = Vec::new();
    let now_unix = now_unix_ms();
    let mut next: HashMap<FlowKey, Counters4> = HashMap::with_capacity(totals.len());
    for total in totals {
        let key = FlowKey {
            src_ip: total.src_ip,
            dst_ip: total.dst_ip,
            src_port: total.src_port,
            dst_port: total.dst_port,
            l4_proto: total.l4_proto,
            ifindex: total.ifindex,
        };
        // 首次见到的连接：起点按连接创建时刻折算；之后的轮次沿用已定的起点。
        let first_uptime_ms = match previous.get(&key) {
            Some(base) => base.first_uptime_ms,
            None => first_uptime_ms(uptime_ms, total.create_time_ms, interval_ms, now_unix),
        };
        let current = Counters4 {
            ingress_bytes: total.ingress_bytes,
            egress_bytes: total.egress_bytes,
            ingress_packets: total.ingress_packets,
            egress_packets: total.egress_packets,
            first_uptime_ms,
        };
        let base = previous.get(&key).copied().unwrap_or(Counters4 {
            ingress_bytes: 0,
            egress_bytes: 0,
            ingress_packets: 0,
            egress_packets: 0,
            first_uptime_ms,
        });
        let delta_in_bytes = current.ingress_bytes.saturating_sub(base.ingress_bytes);
        let delta_out_bytes = current.egress_bytes.saturating_sub(base.egress_bytes);
        let delta_in_pkts = current.ingress_packets.saturating_sub(base.ingress_packets);
        let delta_out_pkts = current.egress_packets.saturating_sub(base.egress_packets);
        let first_ms = first_uptime_ms.min(uptime_ms) as u32;
        // IPv6 在 v5 里没有地址空间，跳过并计数。
        let (IpAddr::V4(src4), IpAddr::V4(dst4)) = (total.src_ip, total.dst_ip) else {
            COUNTERS.skipped_ipv6.fetch_add(1, Ordering::Relaxed);
            next.insert(key, current);
            continue;
        };
        if delta_in_bytes == 0 && delta_out_bytes == 0 {
            COUNTERS.skipped_zero.fetch_add(1, Ordering::Relaxed);
            next.insert(key, current);
            continue;
        }
        if delta_in_bytes > 0 {
            records.push(Record {
                src_ip: src4.octets(),
                dst_ip: dst4.octets(),
                input: u16::try_from(total.ifindex).unwrap_or(0),
                output: 0,
                packets: delta_in_pkts.min(u32::MAX as u64) as u32,
                octets: delta_in_bytes.min(u32::MAX as u64) as u32,
                first_ms,
                last_ms: uptime_ms as u32,
                src_port: total.src_port,
                dst_port: total.dst_port,
                proto: total.l4_proto,
                tcp_flags: 0,
            });
        }
        if delta_out_bytes > 0 {
            records.push(Record {
                src_ip: dst4.octets(),
                dst_ip: src4.octets(),
                input: 0,
                output: u16::try_from(total.ifindex).unwrap_or(0),
                packets: delta_out_pkts.min(u32::MAX as u64) as u32,
                octets: delta_out_bytes.min(u32::MAX as u64) as u32,
                first_ms,
                last_ms: uptime_ms as u32,
                src_port: total.dst_port,
                dst_port: total.src_port,
                proto: total.l4_proto,
                tcp_flags: 0,
            });
        }
        if total.finalized {
            // 已结束的流不再进入下一轮基线，避免重复计数。
            continue;
        }
        next.insert(key, current);
    }
    (records, next)
}

/// NetFlow v5 报文：头 24 字节 + 每条记录 48 字节。
pub fn encode_packet(records: &[Record], sequence: u32, engine_id: u8, uptime_ms: u64) -> Vec<u8> {
    let count = records.len().min(MAX_RECORDS_PER_PACKET);
    let unix = now_secs();
    let mut out = Vec::with_capacity(HEADER_LEN + count * RECORD_LEN);
    out.extend_from_slice(&5u16.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&(uptime_ms as u32).to_be_bytes());
    out.extend_from_slice(&(unix as u32).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // unix_nsecs
    out.extend_from_slice(&sequence.to_be_bytes());
    out.push(0); // engine_type
    out.push(engine_id);
    out.extend_from_slice(&0u16.to_be_bytes()); // sampling_interval
    for record in records.iter().take(count) {
        out.extend_from_slice(&record.src_ip);
        out.extend_from_slice(&record.dst_ip);
        out.extend_from_slice(&0u32.to_be_bytes()); // next_hop
        out.extend_from_slice(&record.input.to_be_bytes());
        out.extend_from_slice(&record.output.to_be_bytes());
        out.extend_from_slice(&record.packets.to_be_bytes());
        out.extend_from_slice(&record.octets.to_be_bytes());
        out.extend_from_slice(&record.first_ms.to_be_bytes());
        out.extend_from_slice(&record.last_ms.to_be_bytes());
        out.extend_from_slice(&record.src_port.to_be_bytes());
        out.extend_from_slice(&record.dst_port.to_be_bytes());
        out.push(0); // pad1
        out.push(record.tcp_flags);
        out.push(record.proto);
        out.push(0); // tos
        out.extend_from_slice(&0u16.to_be_bytes()); // src_as
        out.extend_from_slice(&0u16.to_be_bytes()); // dst_as
        out.push(0); // src_mask
        out.push(0); // dst_mask
        out.extend_from_slice(&0u16.to_be_bytes()); // pad2
    }
    out
}

/// 常连接的 UDP 出口，理由同 syslog：每轮新建未连接 socket 去 `send_to`，
/// ICMP 端口不可达永远收不到，收集器早停了 `failed` 还是 0，连续失败告警
/// 就永远不会开。连接态 socket 会把差错记在身上，下一轮 `send` 直接报
/// `ECONNREFUSED`。
struct UdpSink {
    endpoint: String,
    socket: UdpSocket,
    /// 新连的 socket 上首包一定「发送成功」，却可能撞上死收集器；首包必须校验
    /// 一次，否则「要失败过才校验、要校验才会失败」成死锁。
    fresh: bool,
}

fn udp_sink() -> &'static tokio::sync::Mutex<Option<UdpSink>> {
    static SLOT: std::sync::OnceLock<tokio::sync::Mutex<Option<UdpSink>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| tokio::sync::Mutex::new(None))
}

async fn send_records(config: &FlowExportConfig, records: &[Record]) -> Result<usize, String> {
    let target = format!("{}:{}", config.collector.trim_matches(['[', ']']), config.port);
    let slot = udp_sink();
    let mut guard = slot.lock().await;
    if guard.as_ref().is_none_or(|sink| sink.endpoint != target) {
        let socket = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|error| format!("创建 UDP socket 失败：{error}"))?;
        socket
            .connect(&target)
            .await
            .map_err(|error| format!("连接收集器 {target} 失败：{error}"))?;
        *guard = Some(UdpSink { endpoint: target.clone(), socket, fresh: true });
    }
    let mut sent = 0usize;
    let mut failure: Option<String> = None;
    {
        let sink = match guard.as_mut() {
            Some(sink) => sink,
            None => return Err(format!("UDP socket 未就绪：{target}")),
        };
        // 已经在连续失败态时，不能再把「发送成功」当证据：UDP 发送成功只说明
        // 包出了本机。等一小会儿，看内核有没有把 ICMP 端口不可达排上来。
        // 新 socket 的首包同样要校验一次，否则死收集器永远停在成功计数里。
        let mut verify = sink.fresh;
        for chunk in records.chunks(MAX_RECORDS_PER_PACKET) {
            let sequence = SEQUENCE.fetch_add(chunk.len() as u64, Ordering::Relaxed) as u32;
            let packet = encode_packet(chunk, sequence, config.engine_id, uptime_ms());
            match tokio::time::timeout(SEND_TIMEOUT, sink.socket.send(&packet)).await {
                Ok(Ok(_)) => {
                    if verify {
                        let mut buf = [0u8; 64];
                        if let Ok(Err(error)) =
                            tokio::time::timeout(VERIFY_WAIT, sink.socket.recv(&mut buf)).await
                        {
                            failure = Some(format!("收集器 {target} 不接受投递：{error}"));
                            break;
                        }
                        verify = COUNTERS.consecutive_failures.load(Ordering::Relaxed) > 0;
                    }
                    sent += 1;
                }
                Ok(Err(error)) => {
                    failure = Some(format!("发送到 {target} 失败：{error}"));
                    break;
                }
                Err(_) => {
                    failure = Some(format!("发送到 {target} 超时"));
                    break;
                }
            }
        }
        // 这一轮已经校验过，后续每包不再付等待。
        sink.fresh = false;
    }
    if failure.is_some() {
        // 差错状态留在连接上，扔掉重连，下一轮从干净 socket 开始。
        *guard = None;
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(sent),
    }
}

/// 目标测试：发一个 `count = 0` 的 v5 报文头到收集器。
///
/// 收集端收到只有一个头的报文是正常行为（等于「本轮没有流量」），因此这条探测
/// 不会污染它的统计；而本端能借 ICMP 端口不可达判断「收集器根本没在听」。
pub async fn probe(config: &FlowExportConfig) -> landscape_common::observability::ProbeOutcome {
    use landscape_common::observability::{ProbeOutcome, UdpProbe, udp_probe};

    let started = std::time::Instant::now();
    let collector = config.collector.trim().trim_matches(['[', ']']).to_string();
    if collector.is_empty() {
        return ProbeOutcome::failed("flow", "收集器地址为空，先填地址再测试", started);
    }
    let target = format!("{collector}:{}", config.port);
    // 空记录集的报文：header 里 count = 0、采样字段照常填。
    let packet =
        encode_packet(&[], SEQUENCE.load(Ordering::Relaxed) as u32, config.engine_id, uptime_ms());
    match udp_probe(&target, &packet, PROBE_WAIT).await {
        Ok(UdpProbe::Replied(len)) => {
            ProbeOutcome::ok("flow", format!("空报文已发往 {target}，对方回了 {len} 字节"), started)
        }
        Ok(UdpProbe::NoReply) => ProbeOutcome::unconfirmed(
            "flow",
            format!("空 NetFlow 报文已发往 {target}；UDP 无回执，收集器未列出模板时也算正常"),
            started,
        ),
        Err(error) => ProbeOutcome::failed("flow", error, started),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    /// 目标测试发的报文必须等于「本轮没有流量」：只有 24 字节头、count = 0，
    /// 这样收集器不会把它记成假流量。
    #[test]
    fn probe_packet_is_header_only() {
        let packet = encode_packet(&[], 0, 7, 1_234);
        assert_eq!(packet.len(), HEADER_LEN);
        assert_eq!(&packet[0..2], &5u16.to_be_bytes(), "version = 5");
        assert_eq!(&packet[2..4], &0u16.to_be_bytes(), "count = 0");
        assert_eq!(packet[20], 0, "engine_type");
        assert_eq!(packet[21], 7, "engine_id 从配置透传");
        assert_eq!(&packet[22..24], &0u16.to_be_bytes(), "sampling_interval");
    }

    fn total(
        src: Ipv4Addr,
        dst: Ipv4Addr,
        ingress: u64,
        egress: u64,
        ingress_pkts: u64,
        egress_pkts: u64,
    ) -> landscape::metric::FlowTotal {
        landscape::metric::FlowTotal {
            src_ip: IpAddr::V4(src),
            dst_ip: IpAddr::V4(dst),
            src_port: 12345,
            dst_port: 443,
            l4_proto: 6,
            l3_proto: 4,
            ifindex: 2,
            create_time_ms: 1_000,
            last_report_time: 2_000,
            ingress_bytes: ingress,
            egress_bytes: egress,
            ingress_packets: ingress_pkts,
            egress_packets: egress_pkts,
            finalized: false,
        }
    }

    #[test]
    fn first_sighting_emits_accumulated_totals() {
        let totals =
            vec![total(Ipv4Addr::new(192, 168, 5, 20), Ipv4Addr::new(1, 1, 1, 1), 500, 900, 4, 5)];
        let (records, next) = collect_records(&totals, &HashMap::new(), 10_000, 15_000);
        assert_eq!(records.len(), 2, "双向各一条单向记录");
        let forward = records.iter().find(|r| r.src_ip == [192, 168, 5, 20]).unwrap();
        assert_eq!(forward.octets, 500);
        assert_eq!(forward.packets, 4);
        assert_eq!(forward.dst_port, 443);
        assert_eq!(forward.input, 2);
        let backward = records.iter().find(|r| r.src_ip == [1, 1, 1, 1]).unwrap();
        assert_eq!(backward.octets, 900);
        assert_eq!(backward.src_port, 443);
        assert_eq!(backward.dst_port, 12345);
        assert_eq!(next.len(), 1);
    }

    #[test]
    fn second_round_only_emits_delta() {
        let totals =
            vec![total(Ipv4Addr::new(192, 168, 5, 20), Ipv4Addr::new(1, 1, 1, 1), 500, 900, 4, 5)];
        let (_, baseline) = collect_records(&totals, &HashMap::new(), 10_000, 15_000);
        let totals =
            vec![total(Ipv4Addr::new(192, 168, 5, 20), Ipv4Addr::new(1, 1, 1, 1), 800, 900, 7, 5)];
        let (records, _) = collect_records(&totals, &baseline, 20_000, 15_000);
        assert_eq!(records.len(), 1, "只有正向有增量");
        assert_eq!(records[0].octets, 300);
        assert_eq!(records[0].packets, 3);
    }

    #[test]
    fn no_delta_emits_nothing() {
        let totals =
            vec![total(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(8, 8, 8, 8), 100, 200, 1, 2)];
        let (_, baseline) = collect_records(&totals, &HashMap::new(), 1_000, 15_000);
        let (records, _) = collect_records(&totals, &baseline, 2_000, 15_000);
        assert!(records.is_empty());
    }

    #[test]
    fn finalized_flow_leaves_baseline() {
        let mut flow = total(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(8, 8, 8, 8), 100, 200, 1, 2);
        flow.finalized = true;
        let (records, next) = collect_records(&[flow.clone()], &HashMap::new(), 5_000, 15_000);
        assert_eq!(records.len(), 2);
        assert!(next.is_empty(), "结束的流不能留在基线里，否则会重复计数");
    }

    #[test]
    fn ipv6_flow_is_skipped_but_counted() {
        let before = COUNTERS.skipped_ipv6.load(Ordering::Relaxed);
        let mut flow = total(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(8, 8, 8, 8), 10, 10, 1, 1);
        flow.src_ip = "fd00::1".parse().unwrap();
        flow.dst_ip = "fd00::2".parse().unwrap();
        let (records, _) = collect_records(&[flow], &HashMap::new(), 5_000, 15_000);
        assert!(records.is_empty());
        assert!(COUNTERS.skipped_ipv6.load(Ordering::Relaxed) > before);
    }

    #[test]
    fn packet_layout_matches_v5() {
        let record = Record {
            src_ip: [192, 168, 5, 20],
            dst_ip: [1, 1, 1, 1],
            input: 2,
            output: 0,
            packets: 7,
            octets: 1500,
            first_ms: 100,
            last_ms: 200,
            src_port: 40000,
            dst_port: 443,
            proto: 6,
            tcp_flags: 0,
        };
        let packet = encode_packet(&[record], 42, 3, 999);
        assert_eq!(packet.len(), HEADER_LEN + RECORD_LEN);
        assert_eq!(u16::from_be_bytes([packet[0], packet[1]]), 5);
        assert_eq!(u16::from_be_bytes([packet[2], packet[3]]), 1);
        assert_eq!(u32::from_be_bytes([packet[4], packet[5], packet[6], packet[7]]), 999);
        assert_eq!(u32::from_be_bytes([packet[16], packet[17], packet[18], packet[19]]), 42);
        assert_eq!(packet[20], 0, "engine_type");
        assert_eq!(packet[21], 3, "engine_id 必须落位");
        let record = &packet[HEADER_LEN..];
        assert_eq!(&record[0..4], &[192, 168, 5, 20]);
        assert_eq!(&record[4..8], &[1, 1, 1, 1]);
        assert_eq!(u16::from_be_bytes([record[12], record[13]]), 2, "input ifindex");
        assert_eq!(u32::from_be_bytes([record[16], record[17], record[18], record[19]]), 7);
        assert_eq!(u32::from_be_bytes([record[20], record[21], record[22], record[23]]), 1500);
        assert_eq!(u16::from_be_bytes([record[32], record[33]]), 40000);
        assert_eq!(u16::from_be_bytes([record[34], record[35]]), 443);
        assert_eq!(record[38], 6, "proto");
    }

    #[test]
    fn chunks_at_thirty_records() {
        let records: Vec<Record> = (0..61)
            .map(|index| Record {
                src_ip: [10, 0, 0, index as u8],
                dst_ip: [10, 0, 1, index as u8],
                input: 2,
                output: 0,
                packets: 1,
                octets: 60,
                first_ms: 0,
                last_ms: 1,
                src_port: 1,
                dst_port: 2,
                proto: 17,
                tcp_flags: 0,
            })
            .collect();
        let packet = encode_packet(&records, 1, 0, 100);
        assert_eq!(packet.len(), HEADER_LEN + MAX_RECORDS_PER_PACKET * RECORD_LEN);
        assert_eq!(u16::from_be_bytes([packet[2], packet[3]]), 30);
    }
}
