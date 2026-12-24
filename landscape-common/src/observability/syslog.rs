//! 远程 syslog：把 daemon 的结构化日志以 RFC 5424 单向转发到远端接收端。
//!
//! 设计取舍：
//! - 作为 `tracing` 的 **附加 Layer** 常驻在 registry 里，而不是按配置在启动时
//!   增删 Layer——`tracing_subscriber` 的 registry 只能在初始化时组装一次，
//!   而开关必须能在运行时改。所以 Layer 永远挂着，投递前先看运行时开关。
//! - 投递走有界队列 + 独立转发任务：日志线程只做 `try_send`，队列满就丢最旧
//!   并计数，**绝不阻塞业务线程**。远端不可达导致的失败只记在统计里，
//!   不写回日志（否则远端挂掉会把日志量放大）。
//! - 转发器自身的事件直接跳过，避免自己给自己当日志源。

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arc_swap::ArcSwap;
use once_cell::sync::Lazy;
use tokio::io::AsyncWriteExt as _;
use tokio::sync::mpsc;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use super::{SyslogConfig, SyslogLevel, SyslogTransport};

const QUEUE_CAPACITY: usize = 1024;
const APP_NAME: &str = "ostium";
/// 每条消息的发送超时；远端黑洞时不能让转发器卡住。
const SEND_TIMEOUT: Duration = Duration::from_secs(3);
/// 单条记录的退避重试间隔：首次失败后再试两次（200ms、1s）。
/// 重试发生在转发任务里，业务线程只做 `try_send`，所以等待不会波及调用方；
/// 最坏情况是三次发送都撞满 3 秒超时再加 1.2 秒退避（约 10 秒），队列满时
/// 仍按「丢最旧」处理，不会无限堆积。
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(200), Duration::from_secs(1)];
/// 目标测试里等 UDP 回执的时长：只等 ICMP 端口不可达，不等业务回包。
const PROBE_WAIT: Duration = Duration::from_millis(400);
/// 已在失败态时，每条 UDP 投递后等 ICMP 差错的时长。UDP 发送成功只说明
/// 包出了本机；不等这一下，「接收端早没了」就会被成功计数盖掉。
const VERIFY_WAIT: Duration = Duration::from_millis(150);
const SELF_TARGET_PREFIX: &str = "landscape_common::observability";

/// UDP 转发用的常连接口。**必须 connect 且复用**：
/// 每次新建一个未连接的 socket 去 `send_to`，ICMP 端口不可达永远回不到我们手里
/// （差错落在已经扔掉的 socket 上），于是接收端早就没了、`failed` 还是 0，
/// 连续失败告警永远不会开。连接态 socket 会把差错记在自己身上，下一次 `send`
/// 直接返回 `ECONNREFUSED`——这才是「目标不通」能被看见的原因。
struct UdpSink {
    endpoint: String,
    socket: tokio::net::UdpSocket,
    /// 这个 socket 上还没校验过 UDP 回执。新连的 socket 首条投递一定「发送成功」
    /// 却可能撞上死目标，所以首条必须校验一次再放行。
    fresh: bool,
}

fn udp_sink() -> &'static tokio::sync::Mutex<Option<UdpSink>> {
    static SLOT: Lazy<tokio::sync::Mutex<Option<UdpSink>>> =
        Lazy::new(|| tokio::sync::Mutex::new(None));
    &SLOT
}

#[derive(Clone, Debug)]
struct Runtime {
    enabled: bool,
    facility: u8,
    min_level: SyslogLevel,
}

static RUNTIME: Lazy<ArcSwap<Runtime>> = Lazy::new(|| {
    let (config, _) = super::load_from_disk();
    ArcSwap::from_pointee(Runtime {
        enabled: config.syslog.enabled,
        facility: config.syslog.facility,
        min_level: config.syslog.min_level,
    })
});

static STATS: Lazy<SyslogStats> = Lazy::new(SyslogStats::default);

#[derive(Default)]
struct SyslogStats {
    queued: AtomicU64,
    sent: AtomicU64,
    failed: AtomicU64,
    dropped: AtomicU64,
    dropped_disabled: AtomicU64,
    /// 发生过的重试次数（一条记录最多 2 次），用于区分「偶发抖动」与「一直不通」。
    retried: AtomicU64,
    /// 当前连续失败条数；成功一条即归零。告警熔断判据用它，而不是累计 failed。
    consecutive_failures: AtomicU64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SyslogRuntimeStatus {
    pub enabled: bool,
    pub queued: u64,
    pub sent: u64,
    pub failed: u64,
    pub dropped: u64,
    pub dropped_disabled: u64,
    pub retried: u64,
    pub consecutive_failures: u64,
    pub last_error: Option<String>,
    pub last_error_at: Option<u64>,
    pub last_sent_at: Option<u64>,
}

static LAST_ERROR: Lazy<std::sync::Mutex<(Option<String>, Option<u64>)>> =
    Lazy::new(|| std::sync::Mutex::new((None, None)));
static LAST_SENT_AT: AtomicU64 = AtomicU64::new(0);

pub fn status(config: &SyslogConfig) -> SyslogRuntimeStatus {
    let (last_error, last_error_at) =
        LAST_ERROR.lock().map(|guard| guard.clone()).unwrap_or((None, None));
    let sent_at = LAST_SENT_AT.load(Ordering::Relaxed);
    SyslogRuntimeStatus {
        enabled: config.enabled,
        queued: STATS.queued.load(Ordering::Relaxed),
        sent: STATS.sent.load(Ordering::Relaxed),
        failed: STATS.failed.load(Ordering::Relaxed),
        dropped: STATS.dropped.load(Ordering::Relaxed),
        dropped_disabled: STATS.dropped_disabled.load(Ordering::Relaxed),
        retried: STATS.retried.load(Ordering::Relaxed),
        consecutive_failures: STATS.consecutive_failures.load(Ordering::Relaxed),
        last_error,
        last_error_at,
        last_sent_at: if sent_at == 0 { None } else { Some(sent_at) },
    }
}

/// 配置保存后调用：更新投递侧运行时视图（接收端地址由转发器按当前配置读）。
pub fn apply(config: &SyslogConfig) {
    RUNTIME.store(Arc::new(Runtime {
        enabled: config.enabled,
        facility: config.facility,
        min_level: config.min_level,
    }));
}

// ---------------------------------------------------------------- 队列

#[derive(Debug)]
struct Record {
    text: String,
}

/// 有界队列：发送端常驻在 Layer 里，接收端在转发任务里被取走一次。
/// 发送端常驻 Layer、接收端只让转发任务取一次。
type Channel = (mpsc::Sender<Record>, std::sync::Mutex<Option<mpsc::Receiver<Record>>>);

static CHANNEL: Lazy<Channel> = Lazy::new(|| {
    let (tx, rx) = mpsc::channel(QUEUE_CAPACITY);
    (tx, std::sync::Mutex::new(Some(rx)))
});

/// 启动转发任务；重复调用只会有一个消费者（第二次返回 None）。
pub fn spawn_forwarder() -> bool {
    let receiver = CHANNEL.1.lock().ok().and_then(|mut guard| guard.take());
    let Some(mut receiver) = receiver else {
        return false;
    };
    tokio::spawn(async move {
        while let Some(record) = receiver.recv().await {
            if record.text.is_empty() {
                continue;
            }
            match deliver_with_retry(&record).await {
                Ok(()) => {
                    STATS.sent.fetch_add(1, Ordering::Relaxed);
                    STATS.consecutive_failures.store(0, Ordering::Relaxed);
                    LAST_SENT_AT.store(super::now_secs(), Ordering::Relaxed);
                }
                Err(error) => {
                    STATS.failed.fetch_add(1, Ordering::Relaxed);
                    STATS.consecutive_failures.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut guard) = LAST_ERROR.lock() {
                        *guard = (Some(error), Some(super::now_secs()));
                    }
                }
            }
        }
    });
    true
}

/// 带退避重试的投递：首次即失败时按 `RETRY_DELAYS` 再试两次，仍失败才计入
/// `failed`。重试次数单独计数，用来区分「偶发抖动」和「接收端一直不通」。
async fn deliver_with_retry(record: &Record) -> Result<(), String> {
    let mut last_error = String::new();
    for delay in std::iter::once(Duration::ZERO).chain(RETRY_DELAYS) {
        if !delay.is_zero() {
            STATS.retried.fetch_add(1, Ordering::Relaxed);
            tokio::time::sleep(delay).await;
        }
        match deliver(record).await {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// 目标测试：用给定配置发一条探针日志，并尽量给出确定性结论。
///
/// TCP 会真建连并写入，连不上就是 `failed`；UDP 没有回执，能确认的只有
/// 「ICMP 说端口没人听」这一种失败，其余只能算 `unconfirmed`。
pub async fn probe(config: &SyslogConfig) -> super::ProbeOutcome {
    use super::{ProbeOutcome, UdpProbe, udp_probe};

    let started = std::time::Instant::now();
    let target = config.target.trim().to_string();
    if target.is_empty() {
        return ProbeOutcome::failed("syslog", "接收端地址为空，先填地址再测试", started);
    }
    let endpoint = format!("{target}:{}", config.port);
    let line = format_message(
        config.facility,
        6,
        "ostium::observability-probe",
        "observability target probe",
        SystemTime::now(),
    );
    let payload = line.into_bytes();
    match config.transport {
        SyslogTransport::Tcp => {
            let connect = tokio::net::TcpStream::connect(&endpoint);
            let mut stream = match tokio::time::timeout(SEND_TIMEOUT, connect).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => {
                    return ProbeOutcome::failed(
                        "syslog",
                        format!("TCP 连接 {endpoint} 失败：{error}"),
                        started,
                    );
                }
                Err(_) => {
                    return ProbeOutcome::failed(
                        "syslog",
                        format!("TCP 连接 {endpoint} 超时（{} 秒）", SEND_TIMEOUT.as_secs()),
                        started,
                    );
                }
            };
            let write = async {
                stream.write_all(&payload).await?;
                stream.write_all(b"\n").await?;
                stream.flush().await
            };
            match tokio::time::timeout(SEND_TIMEOUT, write).await {
                Ok(Ok(())) => ProbeOutcome::ok(
                    "syslog",
                    format!("已与 {endpoint} 建立 TCP 连接并写入 1 条测试日志"),
                    started,
                ),
                Ok(Err(error)) => ProbeOutcome::failed(
                    "syslog",
                    format!("TCP 已连上 {endpoint} 但写入失败：{error}"),
                    started,
                ),
                Err(_) => ProbeOutcome::failed(
                    "syslog",
                    format!("写入 {endpoint} 超时（{} 秒）", SEND_TIMEOUT.as_secs()),
                    started,
                ),
            }
        }
        SyslogTransport::Udp => match udp_probe(&endpoint, &payload, PROBE_WAIT).await {
            Ok(UdpProbe::Replied(len)) => ProbeOutcome::ok(
                "syslog",
                format!("已发出测试日志并从 {endpoint} 收到 {len} 字节回包"),
                started,
            ),
            Ok(UdpProbe::NoReply) => ProbeOutcome::unconfirmed(
                "syslog",
                format!(
                    "测试日志已发往 {endpoint}；UDP 没有回执，无法确认对端是否收到（换 TCP 可得到确定性结论）"
                ),
                started,
            ),
            Err(error) => ProbeOutcome::failed("syslog", error, started),
        },
    }
}

/// UDP 没有回执，但内核会把 ICMP 端口不可达排在连接态 socket 上，`recv`
/// 会拿到 `ECONNREFUSED`。一旦已经处于连续失败状态，就不能再把「发送成功」
/// 当证据：UDP 的发送成功只说明包出了本机。这里每条都多等一小会儿看有没有
/// 差错回来。
///
/// `force` 用于新建 socket 后的首条投递：此时 `consecutive_failures` 还是 0，
/// 若只按失败态决定是否校验，就成了「要失败过才校验、要校验才会失败」的死锁
/// ——死目标永远停在成功计数里。首条校验一次，失败即进失败态，后续靠失败态
/// 继续校验；正常跑仍然只在每次重连付一次 150ms。
async fn verify_udp_delivery(sink: &UdpSink, target: &str, force: bool) -> Result<(), String> {
    if !force && STATS.consecutive_failures.load(Ordering::Relaxed) == 0 {
        return Ok(());
    }
    let mut buf = [0u8; 64];
    match tokio::time::timeout(VERIFY_WAIT, sink.socket.recv(&mut buf)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => Err(format!("UDP 目标 {target} 不接受投递：{error}")),
        Err(_) => Ok(()),
    }
}

async fn deliver(record: &Record) -> Result<(), String> {
    let config = super::current().syslog.clone();
    if !config.enabled || config.target.is_empty() {
        STATS.dropped_disabled.fetch_add(1, Ordering::Relaxed);
        return Ok(());
    }
    let endpoint = format!("{}:{}", config.target, config.port);
    let payload = record.text.as_bytes().to_vec();
    match config.transport {
        SyslogTransport::Udp => {
            let target = format!("{}:{}", config.target.trim_matches(['[', ']']), config.port);
            let slot = udp_sink();
            let mut guard = slot.lock().await;
            let needs_rebind = guard.as_ref().is_none_or(|sink| sink.endpoint != target);
            if needs_rebind {
                let socket = tokio::net::UdpSocket::bind("0.0.0.0:0")
                    .await
                    .map_err(|error| format!("创建 UDP socket 失败：{error}"))?;
                socket
                    .connect(&target)
                    .await
                    .map_err(|error| format!("UDP 连接 {target} 失败：{error}"))?;
                *guard = Some(UdpSink { endpoint: target.clone(), socket, fresh: true });
            }
            let outcome =
                match guard.as_mut() {
                    Some(sink) => {
                        let fresh = sink.fresh;
                        let result =
                            match tokio::time::timeout(SEND_TIMEOUT, sink.socket.send(&payload))
                                .await
                            {
                                Ok(Ok(_)) => verify_udp_delivery(sink, &target, fresh).await,
                                Ok(Err(error)) => Err(format!("UDP 发送到 {target} 失败：{error}")),
                                Err(_) => Err(format!("UDP 发送到 {target} 超时")),
                            };
                        sink.fresh = false;
                        result
                    }
                    None => Err(format!("UDP socket 未就绪：{target}")),
                };
            if outcome.is_err() {
                // 差错状态留在连接上，扔掉重连，下一次从干净 socket 开始。
                *guard = None;
            }
            outcome
        }
        SyslogTransport::Tcp => {
            let connect = tokio::net::TcpStream::connect(&endpoint);
            let mut stream = match tokio::time::timeout(SEND_TIMEOUT, connect).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => return Err(format!("TCP 连接 {endpoint} 失败：{error}")),
                Err(_) => return Err(format!("TCP 连接 {endpoint} 超时")),
            };
            let write = async {
                stream.write_all(&payload).await?;
                stream.write_all(b"\n").await?;
                stream.flush().await
            };
            match tokio::time::timeout(SEND_TIMEOUT, write).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(error)) => Err(format!("TCP 发送到 {endpoint} 失败：{error}")),
                Err(_) => Err(format!("TCP 发送到 {endpoint} 超时")),
            }
        }
    }
}

// ---------------------------------------------------------------- Layer

/// 追加到 registry 的远程 syslog Layer。构造零成本，是否投递由运行时开关决定。
#[derive(Default, Clone, Copy)]
pub struct SyslogLayer;

impl SyslogLayer {
    pub fn new() -> Self {
        SyslogLayer
    }
}

impl<S: Subscriber> Layer<S> for SyslogLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let runtime = RUNTIME.load();
        if !runtime.enabled {
            STATS.dropped_disabled.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let metadata = event.metadata();
        if !runtime.min_level.allows(metadata.level().as_str().to_ascii_lowercase().as_str()) {
            return;
        }
        if metadata.target().starts_with(SELF_TARGET_PREFIX) {
            return;
        }
        let mut visitor = TextVisitor::default();
        event.record(&mut visitor);
        if visitor.message.is_empty() && visitor.fields.is_empty() {
            return;
        }
        let mut body = visitor.message;
        if !visitor.fields.is_empty() {
            if !body.is_empty() {
                body.push(' ');
            }
            body.push_str(&visitor.fields);
        }
        let text = format_message(
            runtime.facility,
            severity_of(metadata.level().as_str()),
            metadata.target(),
            &body,
            SystemTime::now(),
        );
        let record = Record { text };
        STATS.queued.fetch_add(1, Ordering::Relaxed);
        Lazy::force(&CHANNEL);
        match CHANNEL.0.try_send(record) {
            Ok(()) => {}
            Err(error) => {
                // 队列满（或转发器尚未启动的瞬间）就丢，绝不阻塞业务线程。
                let _ = error;
                STATS.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn severity_of(level: &str) -> u8 {
    match level.to_ascii_lowercase().as_str() {
        "error" => 3,
        "warn" => 4,
        "info" => 6,
        "debug" | "trace" => 7,
        _ => 6,
    }
}

#[derive(Default)]
struct TextVisitor {
    message: String,
    fields: String,
}

impl Visit for TextVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let rendered = format!("{value:?}");
        if field.name() == "message" {
            self.message = rendered;
        } else {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            self.fields.push_str(field.name());
            self.fields.push('=');
            self.fields.push_str(&rendered);
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            self.fields.push_str(field.name());
            self.fields.push('=');
            self.fields.push_str(value);
        }
    }
}

/// RFC 5424 行：`<PRI>1 TS HOST APP PROCID MSGID SD MSG`。
/// PRI = facility * 8 + severity；SD 用 `-`（本系统没有结构化数据字段）。
pub fn format_message(
    facility: u8,
    severity: u8,
    target: &str,
    body: &str,
    now: SystemTime,
) -> String {
    let pri = (facility.min(23) as u16) * 8 + severity.min(7) as u16;
    let hostname = local_hostname();
    let body = body.replace(['\r', '\n'], " ");
    format!(
        "<{pri}>1 {timestamp} {hostname} {APP_NAME} {procid} {target} - {body}",
        timestamp = rfc3339_utc(now),
        procid = std::process::id(),
    )
}

fn local_hostname() -> String {
    hostname::get().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|_| "-".into())
}

/// 不引 chrono：把 Unix 时间转成 RFC 3339（UTC，秒精度）。
pub fn rfc3339_utc(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 days→(y,m,d) 算法，处理 1970-01-01 起的正日数。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn rfc5424_line_shape() {
        let now = UNIX_EPOCH + Duration::from_secs(1_766_462_400); // 2025-12-23T04:00:00Z
        let line = format_message(16, 6, "ostium::test", "hello world", now);
        assert!(line.starts_with("<134>1 "), "{line}");
        assert!(line.contains(" 2025-12-23T04:00:00Z "), "{line}");
        assert!(line.contains(" ostium "), "{line}");
        assert!(line.contains(" ostium::test - hello world"), "{line}");
    }

    #[test]
    fn newlines_are_flattened() {
        let now = UNIX_EPOCH + Duration::from_secs(0);
        let line = format_message(16, 6, "t", "a\nb\r\nc", now);
        assert!(!line.contains('\n'));
        assert!(line.contains("a b  c"), "{line}");
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_454), (2026, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
    }

    #[test]
    fn severity_mapping() {
        assert_eq!(severity_of("ERROR"), 3);
        assert_eq!(severity_of("WARN"), 4);
        assert_eq!(severity_of("INFO"), 6);
        assert_eq!(severity_of("TRACE"), 7);
    }

    #[test]
    fn retry_budget_is_bounded() {
        // 每条最多投递 1 + RETRY_DELAYS 次：偶发抖动吃掉重试，真不通就快速失败，
        // 不能让一条坏目标把队列堵死。
        assert_eq!(RETRY_DELAYS.len(), 2);
        assert!(RETRY_DELAYS[0] < RETRY_DELAYS[1], "退避必须递增");
    }

    /// 本机 UDP 打一个确定没监听的端口：Linux 会把 ICMP 端口不可达以
    /// `ConnectionRefused` 抛回来，探测必须据此判「不可达」而不是「已发出」。
    #[tokio::test]
    async fn udp_probe_reports_connection_refused() {
        let listener = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener); // 立刻释放，端口回到无人监听状态
        let result = super::super::udp_probe(
            &format!("127.0.0.1:{port}"),
            b"probe",
            std::time::Duration::from_millis(300),
        )
        .await;
        match result {
            Err(message) => assert!(message.contains("没有监听"), "{message}"),
            Ok(super::super::UdpProbe::NoReply) => {
                panic!("本机端口已关闭却没拿到 ICMP 端口不可达，探测会把不可达误判成已发出")
            }
            Ok(super::super::UdpProbe::Replied(_)) => panic!("没人监听的端口不应有回包"),
        }
    }

    /// 转发侧的同一条规矩：UDP 必须用**连接态** socket，否则接收端早停了
    /// `failed` 也是 0（ICMP 差错落在已经扔掉的临时 socket 上）。
    /// 连接态下第一次发送照常返回 Ok，差错在下一次发送时以 `ECONNREFUSED` 抛回。
    #[tokio::test]
    async fn connected_udp_surfaces_dead_receiver_on_next_send() {
        let listener = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        socket.connect(("127.0.0.1", port)).await.expect("connect");
        let _ = socket.send(b"first").await.expect("首次发送一般能成功");
        tokio::time::sleep(Duration::from_millis(80)).await;
        let error = socket
            .send(b"second")
            .await
            .expect_err("接收端没人听时，连接态 socket 的下一次发送必须报错");
        assert_eq!(std::io::ErrorKind::ConnectionRefused, error.kind(), "{error}");
    }

    /// 新建 socket 的首条投递必须校验：此时还没有失败记录，若按失败态决定是否
    /// 校验，「要失败过才校验、要校验才会失败」就成死锁——220 上实测 `failed`
    /// 一直 0、`streak` 不涨、告警永不开，就是这个环。
    #[tokio::test]
    async fn fresh_socket_verification_detects_dead_target_without_prior_failure() {
        let listener = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        socket.connect(("127.0.0.1", port)).await.expect("connect");
        let _ = socket.send(b"first").await.expect("首次发送一般能成功");
        tokio::time::sleep(Duration::from_millis(80)).await;
        let sink = UdpSink {
            endpoint: format!("127.0.0.1:{port}"),
            socket,
            fresh: true,
        };
        STATS.consecutive_failures.store(0, Ordering::Relaxed);
        let error = verify_udp_delivery(&sink, &sink.endpoint, sink.fresh)
            .await
            .expect_err("首条投递也要校验，否则死目标永远进不了失败态");
        assert!(error.contains("不接受投递"), "{error}");
    }
}
