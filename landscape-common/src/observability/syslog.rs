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
const SELF_TARGET_PREFIX: &str = "landscape_common::observability";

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
            if let Err(error) = deliver(&record).await {
                STATS.failed.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut guard) = LAST_ERROR.lock() {
                    *guard = (Some(error), Some(super::now_secs()));
                }
                continue;
            }
            STATS.sent.fetch_add(1, Ordering::Relaxed);
            LAST_SENT_AT.store(super::now_secs(), Ordering::Relaxed);
        }
    });
    true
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
            let socket = tokio::net::UdpSocket::bind("0.0.0.0:0")
                .await
                .map_err(|error| format!("创建 UDP socket 失败：{error}"))?;
            match tokio::time::timeout(SEND_TIMEOUT, socket.send_to(&payload, &target)).await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => Err(format!("UDP 发送到 {target} 失败：{error}")),
                Err(_) => Err(format!("UDP 发送到 {target} 超时")),
            }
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
}
