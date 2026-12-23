//! 可观测性导出：SNMP 只读 agent、远程 syslog、NetFlow v5 导出。
//!
//! 三条通路的共同约束（写进代码而不是文档里）：
//! - **默认全关**。`ObservabilityConfig::default()` 三段都是 `enabled = false`，
//!   开关必须由运维显式打开。
//! - **只读**。SNMP 只应答 GetRequest / GetNextRequest / GetBulkRequest，
//!   收到 SetRequest 一律回 `noAccess`；flow 导出只读内存里的连接表，
//!   不参与任何转发决策，导出失败不影响数据面。
//! - **凭据不进日志、不回显**。`community` / `v3_auth_secret` / `v3_priv_secret`
//!   只落 0600 的 `observability.json`，对外视图只给「是否已配置」。
//!
//! 配置落 `LAND_HOME_PATH/observability.json`（目录 0700、文件 0600、原子替换）。
//! 与 TOML 系统配置分开：这里含明文凭据，且需要随运行时开关热生效，
//! 走 `ArcSwap` + `watch` 广播，不经过 `SystemConfigEditor` 的 hash 乐观锁。

pub mod syslog;

use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use arc_swap::ArcSwap;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

use crate::args::LAND_HOME_PATH;

pub const OBSERVABILITY_FILE: &str = "observability.json";

pub const DEFAULT_SNMP_PORT: u16 = 161;
pub const DEFAULT_SYSLOG_PORT: u16 = 514;
pub const DEFAULT_FLOW_PORT: u16 = 2055;
pub const DEFAULT_FLOW_INTERVAL_SECS: u64 = 30;

/// SNMPv3 认证协议。`None` 表示 noAuthNoPriv 会话。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SnmpAuthProtocol {
    #[default]
    None,
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
}

impl SnmpAuthProtocol {
    /// USM `usmUserAuthProtocol` 的协议标识（RFC 3414 / RFC 7860）。
    pub fn oid_suffix(&self) -> &'static str {
        match self {
            SnmpAuthProtocol::None => "0",
            SnmpAuthProtocol::Md5 => "1",
            SnmpAuthProtocol::Sha1 => "2",
            SnmpAuthProtocol::Sha224 => "3",
            SnmpAuthProtocol::Sha256 => "4",
            SnmpAuthProtocol::Sha384 => "5",
            SnmpAuthProtocol::Sha512 => "6",
        }
    }

    /// 认证摘要截断长度（字节）。
    pub fn mac_len(&self) -> usize {
        match self {
            SnmpAuthProtocol::None => 0,
            SnmpAuthProtocol::Md5 | SnmpAuthProtocol::Sha1 => 12,
            SnmpAuthProtocol::Sha224 => 16,
            SnmpAuthProtocol::Sha256 => 24,
            SnmpAuthProtocol::Sha384 => 32,
            SnmpAuthProtocol::Sha512 => 48,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SnmpAuthProtocol::None => "none",
            SnmpAuthProtocol::Md5 => "md5",
            SnmpAuthProtocol::Sha1 => "sha1",
            SnmpAuthProtocol::Sha224 => "sha224",
            SnmpAuthProtocol::Sha256 => "sha256",
            SnmpAuthProtocol::Sha384 => "sha384",
            SnmpAuthProtocol::Sha512 => "sha512",
        }
    }
}

/// SNMPv3 加密协议。`None` 表示 authPriv 之外的会话（noPriv）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SnmpPrivProtocol {
    #[default]
    None,
    /// CBC-DES（RFC 3414），保留兼容老监控系统。
    Des,
    /// AES-128-CFB（RFC 3826），推荐。
    Aes128,
}

impl SnmpPrivProtocol {
    pub fn oid_suffix(&self) -> &'static str {
        match self {
            SnmpPrivProtocol::None => "0",
            SnmpPrivProtocol::Des => "2",
            SnmpPrivProtocol::Aes128 => "4",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SnmpPrivProtocol::None => "none",
            SnmpPrivProtocol::Des => "des",
            SnmpPrivProtocol::Aes128 => "aes128",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SnmpConfig {
    pub enabled: bool,
    pub port: u16,
    /// v2c 只读 community；空串表示 v2c 关闭。
    pub v2c_enabled: bool,
    pub community: String,
    pub v3_enabled: bool,
    /// 16 进制字符串（如 `8000000004aabbccddeeff`），首次保存时自动生成后不再变。
    pub v3_engine_id: String,
    /// RFC 3414 要求每次引擎重启自增，用于对端识别重启。
    pub v3_engine_boots: u32,
    pub v3_username: String,
    pub v3_auth_protocol: SnmpAuthProtocol,
    pub v3_auth_secret: String,
    pub v3_priv_protocol: SnmpPrivProtocol,
    pub v3_priv_secret: String,
    /// 允许查询的来源，CIDR 或单地址；空列表表示拒绝所有来源。
    pub allowed_sources: Vec<String>,
    pub sys_contact: String,
    pub sys_location: String,
}

impl Default for SnmpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_SNMP_PORT,
            v2c_enabled: false,
            community: String::new(),
            v3_enabled: false,
            v3_engine_id: String::new(),
            v3_engine_boots: 0,
            v3_username: String::new(),
            v3_auth_protocol: SnmpAuthProtocol::None,
            v3_auth_secret: String::new(),
            v3_priv_protocol: SnmpPrivProtocol::None,
            v3_priv_secret: String::new(),
            allowed_sources: Vec::new(),
            sys_contact: String::new(),
            sys_location: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SyslogTransport {
    #[default]
    Udp,
    Tcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SyslogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
}

impl SyslogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            SyslogLevel::Error => "error",
            SyslogLevel::Warn => "warn",
            SyslogLevel::Info => "info",
            SyslogLevel::Debug => "debug",
        }
    }

    /// 本级别是否放行 `level`（更严重的级别总能通过）。
    pub fn allows(&self, level: &str) -> bool {
        let rank = |name: &str| match name {
            "error" => 1,
            "warn" => 2,
            "info" => 3,
            "debug" | "trace" => 4,
            _ => 3,
        };
        rank(level) <= rank(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SyslogConfig {
    pub enabled: bool,
    /// 远端接收端地址（主机名或 IP）。
    pub target: String,
    pub port: u16,
    pub transport: SyslogTransport,
    /// syslog facility 数值（0–23），默认 16 = local0。
    pub facility: u8,
    pub min_level: SyslogLevel,
}

impl Default for SyslogConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target: String::new(),
            port: DEFAULT_SYSLOG_PORT,
            transport: SyslogTransport::Udp,
            facility: 16,
            min_level: SyslogLevel::Info,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct FlowExportConfig {
    pub enabled: bool,
    /// NetFlow v5 收集器地址。
    pub collector: String,
    pub port: u16,
    /// 采样间隔；每个间隔把这一段时间内的增量打成一个 v5 报文发出。
    pub interval_secs: u64,
    pub engine_id: u8,
}

impl Default for FlowExportConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            collector: String::new(),
            port: DEFAULT_FLOW_PORT,
            interval_secs: DEFAULT_FLOW_INTERVAL_SECS,
            engine_id: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ObservabilityConfig {
    pub snmp: SnmpConfig,
    pub syslog: SyslogConfig,
    pub flow: FlowExportConfig,
}

pub fn config_path() -> PathBuf {
    LAND_HOME_PATH.join(OBSERVABILITY_FILE)
}

/// 启动期读盘：解析失败只记原因，不 panic、不重置文件。
pub fn load_from_disk() -> (ObservabilityConfig, Option<String>) {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return (ObservabilityConfig::default(), None);
    };
    match serde_json::from_str::<ObservabilityConfig>(&raw) {
        Ok(config) => (config, None),
        Err(error) => {
            (ObservabilityConfig::default(), Some(format!("{} 解析失败：{error}", path.display())))
        }
    }
}

/// 原子落盘：目录 0700、文件 0600，先写 `json.tmp` 再 rename。
pub async fn save_to_disk(config: &ObservabilityConfig) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    let path = config_path();
    let Some(dir) = path.parent() else {
        return Err("配置路径没有父目录".into());
    };
    tokio::fs::create_dir_all(dir).await.map_err(|error| format!("创建配置目录失败：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let bytes =
        serde_json::to_vec_pretty(config).map_err(|error| format!("序列化失败：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut handle =
        options.open(&tmp).await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    handle.write_all(&bytes).await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    handle.flush().await.map_err(|error| format!("写入临时文件失败：{error}"))?;
    drop(handle);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    tokio::fs::rename(&tmp, &path).await.map_err(|error| format!("替换文件失败：{error}"))
}

static RUNTIME: Lazy<ArcSwap<ObservabilityConfig>> =
    Lazy::new(|| ArcSwap::from_pointee(load_from_disk().0));

/// 当前生效配置；子系统每次取样都用它，避免各自缓存。
pub fn current() -> Arc<ObservabilityConfig> {
    RUNTIME.load_full()
}

/// 保存成功后由调用方推送：更新运行态并唤醒 syslog 转发器。
pub fn apply(config: ObservabilityConfig) {
    syslog::apply(&config.syslog);
    RUNTIME.store(Arc::new(config));
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------------------------------------------------------------- 目标测试

/// 目标测试的结论。刻意分三档而不是布尔：
/// - `ok`：拿到了对端的确定性证据（TCP 建连成功、SNMP 有回包）；
/// - `unconfirmed`：本端确实把报文发出去了，但这条协议本身没有回执
///   （UDP syslog / NetFlow），既不能证明送达，也不能判定不可达；
/// - `failed`：有失败证据（连接被拒、超时、ICMP 端口不可达）。
///
/// 只有 `failed` 才允许说「不可达」——把 `unconfirmed` 当绿会让黑洞目标看起来正常。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ProbeState {
    Ok,
    Unconfirmed,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ProbeOutcome {
    /// `snmp` / `syslog` / `flow`
    pub target: String,
    pub state: ProbeState,
    /// 给人看的一句话结论，直接显示在设置页。
    pub detail: String,
    pub elapsed_ms: u64,
}

impl ProbeOutcome {
    pub fn ok(target: &str, detail: impl Into<String>, started: std::time::Instant) -> Self {
        Self::new(target, ProbeState::Ok, detail, started)
    }

    pub fn unconfirmed(
        target: &str,
        detail: impl Into<String>,
        started: std::time::Instant,
    ) -> Self {
        Self::new(target, ProbeState::Unconfirmed, detail, started)
    }

    pub fn failed(target: &str, detail: impl Into<String>, started: std::time::Instant) -> Self {
        Self::new(target, ProbeState::Failed, detail, started)
    }

    fn new(
        target: &str,
        state: ProbeState,
        detail: impl Into<String>,
        started: std::time::Instant,
    ) -> Self {
        Self {
            target: target.to_string(),
            state,
            detail: detail.into(),
            elapsed_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
        }
    }
}

/// 一次 UDP 探测的结果：`None` 表示「已发出但没有回执」。
pub enum UdpProbe {
    Replied(usize),
    NoReply,
}

/// 把「UDP 发出去了但没回执」与「ICMP 端口不可达」分开。
///
/// 关键在于先用 `connect` 绑定对端再收：Linux 会把 ICMP port unreachable
/// 以 `ECONNREFUSED` 抛给下一条读取，这样本机 / 同网段的目标不可达是可判的，
/// 跨网段被防火墙黑洞时则只能落到 `NoReply`。
pub async fn udp_probe(
    target: &str,
    payload: &[u8],
    wait: std::time::Duration,
) -> Result<UdpProbe, String> {
    use tokio::net::UdpSocket;
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|error| format!("创建 UDP socket 失败：{error}"))?;
    socket.connect(target).await.map_err(|error| format!("连接 {target} 失败：{error}"))?;
    socket.send(payload).await.map_err(|error| format!("发送到 {target} 失败：{error}"))?;
    let mut buffer = [0u8; 1024];
    match tokio::time::timeout(wait, socket.recv(&mut buffer)).await {
        Ok(Ok(len)) => Ok(UdpProbe::Replied(len)),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
            Err(format!("{target} 端口没有监听（收到 ICMP 端口不可达）"))
        }
        Ok(Err(error)) => Err(format!("等待 {target} 回执出错：{error}")),
        Err(_) => Ok(UdpProbe::NoReply),
    }
}

// ---------------------------------------------------------------- 校验

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.len().is_multiple_of(2) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// 一个极简的 CIDR 匹配器：只认 `a.b.c.d/len`、`v6/len` 和单地址。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpNet {
    addr: IpAddr,
    prefix: u8,
}

impl IpNet {
    pub fn parse(raw: &str) -> Result<IpNet, String> {
        let text = raw.trim();
        let (addr_part, prefix_part) = match text.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (text, None),
        };
        let addr: IpAddr =
            addr_part.parse().map_err(|_| format!("来源「{text}」不是合法 IP 或 CIDR"))?;
        let max = match addr {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        let prefix = match prefix_part {
            Some(prefix) => prefix
                .parse::<u8>()
                .map_err(|_| format!("来源「{text}」的掩码不是 0–{max} 的整数"))?,
            None => max,
        };
        if prefix > max {
            return Err(format!("来源「{text}」的掩码超过 {max}"));
        }
        Ok(IpNet { addr, prefix })
    }

    pub fn contains(&self, candidate: IpAddr) -> bool {
        match (self.addr, candidate) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = if self.prefix == 0 { 0 } else { u32::MAX << (32 - self.prefix as u32) };
                (u32::from(net) & mask) == (u32::from(ip) & mask)
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask =
                    if self.prefix == 0 { 0 } else { u128::MAX << (128 - self.prefix as u32) };
                (u128::from(net) & mask) == (u128::from(ip) & mask)
            }
            _ => false,
        }
    }
}

fn check_secret(label: &str, value: &str) -> Result<(), String> {
    if !(8..=64).contains(&value.chars().count()) {
        return Err(format!("{label}长度须在 8–64 个字符之间"));
    }
    if !value.chars().all(|c| c.is_ascii_graphic()) {
        return Err(format!("{label}只允许可打印 ASCII 字符"));
    }
    Ok(())
}

impl SnmpConfig {
    /// 校验并把首尾空白、端口等归一化；不合格直接拒绝保存。
    pub fn validate(&self) -> Result<(), String> {
        if self.enabled && !self.v2c_enabled && !self.v3_enabled {
            return Err("SNMP 已开启，但 v2c 与 v3 同时关闭——至少留一个可用版本".into());
        }
        if self.port == 0 {
            return Err("SNMP 端口不能为 0".into());
        }
        if self.v2c_enabled {
            if self.community.is_empty() {
                return Err("v2c 已开启，必须设置 community".into());
            }
            check_secret("community", &self.community)?;
        }
        if self.v3_enabled {
            let name = self.v3_username.trim();
            if name.is_empty() {
                return Err("v3 已开启，必须设置用户名".into());
            }
            if name.len() > 32 {
                return Err("v3 用户名不得超过 32 个字符".into());
            }
            if self.v3_auth_protocol != SnmpAuthProtocol::None {
                check_secret("v3 认证口令", &self.v3_auth_secret)?;
            } else if !self.v3_auth_secret.is_empty() {
                return Err("v3 认证协议为 none 时不应设置认证口令".into());
            }
            match self.v3_priv_protocol {
                SnmpPrivProtocol::None => {
                    if !self.v3_priv_secret.is_empty() {
                        return Err("未启用加密时不应设置加密口令".into());
                    }
                }
                _ => {
                    if self.v3_auth_protocol == SnmpAuthProtocol::None {
                        return Err(
                            "启用加密必须同时启用认证（只能 authPriv，不能 noAuthPriv）".into()
                        );
                    }
                    check_secret("v3 加密口令", &self.v3_priv_secret)?;
                }
            }
            if !self.v3_engine_id.is_empty() && !is_hex(&self.v3_engine_id) {
                return Err("v3 engine_id 必须是偶数长度十六进制串".into());
            }
        }
        if self.allowed_sources.len() > 32 {
            return Err("允许来源最多 32 条".into());
        }
        for source in &self.allowed_sources {
            IpNet::parse(source)?;
        }
        if self.sys_contact.len() > 255 || self.sys_location.len() > 255 {
            return Err("sysContact / sysLocation 不得超过 255 个字符".into());
        }
        Ok(())
    }

    /// 首尾空白归一化（社区名、用户名、OID 文本都按去除空白处理）。
    pub fn normalized(mut self) -> SnmpConfig {
        self.community = self.community.trim().to_string();
        self.v3_username = self.v3_username.trim().to_string();
        self.v3_engine_id = self.v3_engine_id.trim().to_ascii_lowercase();
        self.sys_contact = self.sys_contact.trim().to_string();
        self.sys_location = self.sys_location.trim().to_string();
        self.allowed_sources = self
            .allowed_sources
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self
    }

    /// 来源白名单判定；空列表 = 拒绝所有来源（默认关闭时的正确行为）。
    pub fn source_allowed(&self, addr: IpAddr) -> bool {
        self.allowed_sources
            .iter()
            .filter_map(|s| IpNet::parse(s).ok())
            .any(|net| net.contains(addr))
    }
}

impl SyslogConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.enabled {
            if self.target.trim().is_empty() {
                return Err("已开启远程 syslog，必须填写接收端地址".into());
            }
            if self.port == 0 {
                return Err("syslog 端口不能为 0".into());
            }
            if self.facility > 23 {
                return Err("syslog facility 须在 0–23 之间".into());
            }
        }
        if self.target.trim().len() > 253 {
            return Err("接收端地址过长".into());
        }
        Ok(())
    }

    pub fn normalized(mut self) -> SyslogConfig {
        self.target = self.target.trim().to_string();
        self
    }
}

impl FlowExportConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.enabled {
            if self.collector.trim().is_empty() {
                return Err("已开启 flow 导出，必须填写收集器地址".into());
            }
            if self.port == 0 {
                return Err("收集器端口不能为 0".into());
            }
            if !(10..=300).contains(&self.interval_secs) {
                return Err("采样间隔须在 10–300 秒之间".into());
            }
        }
        Ok(())
    }

    pub fn normalized(mut self) -> FlowExportConfig {
        self.collector = self.collector.trim().to_string();
        self
    }
}

impl ObservabilityConfig {
    pub fn validate(&self) -> Result<(), String> {
        self.snmp.validate()?;
        self.syslog.validate()?;
        self.flow.validate()
    }

    pub fn normalized(mut self) -> ObservabilityConfig {
        self.snmp = self.snmp.clone().normalized();
        self.syslog = self.syslog.clone().normalized();
        self.flow = self.flow.clone().normalized();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_disabled() {
        let config = ObservabilityConfig::default();
        assert!(!config.snmp.enabled);
        assert!(!config.syslog.enabled);
        assert!(!config.flow.enabled);
        assert_eq!(config.snmp.port, 161);
        assert_eq!(config.syslog.port, 514);
        assert_eq!(config.flow.port, 2055);
    }

    #[test]
    fn cidr_match() {
        let net = IpNet::parse("10.0.0.0/24").unwrap();
        assert!(net.contains("10.0.0.50".parse().unwrap()));
        assert!(!net.contains("10.0.1.50".parse().unwrap()));
        let host = IpNet::parse("192.168.5.1").unwrap();
        assert!(host.contains("192.168.5.1".parse().unwrap()));
        assert!(!host.contains("192.168.5.2".parse().unwrap()));
        let v6 = IpNet::parse("fd00::/8").unwrap();
        assert!(v6.contains("fd00::1".parse().unwrap()));
        assert!(!v6.contains("fe80::1".parse().unwrap()));
        assert!(IpNet::parse("10.0.0.0/33").is_err());
        assert!(IpNet::parse("nope").is_err());
    }

    #[test]
    fn v3_priv_without_auth_rejected() {
        let config = ObservabilityConfig {
            snmp: SnmpConfig {
                enabled: true,
                v3_enabled: true,
                v3_username: "monitor".into(),
                v3_priv_protocol: SnmpPrivProtocol::Aes128,
                v3_priv_secret: "privsecret".into(),
                allowed_sources: vec!["10.0.0.0/24".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        let error = config.validate().unwrap_err();
        assert!(error.contains("加密必须同时启用认证"), "{error}");
    }

    #[test]
    fn snmp_enabled_without_version_rejected() {
        let config = ObservabilityConfig {
            snmp: SnmpConfig { enabled: true, ..Default::default() },
            ..Default::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn short_community_rejected() {
        let config = ObservabilityConfig {
            snmp: SnmpConfig {
                enabled: true,
                v2c_enabled: true,
                community: "public".into(),
                allowed_sources: vec!["10.0.0.0/24".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn syslog_level_filter() {
        assert!(SyslogLevel::Info.allows("error"));
        assert!(SyslogLevel::Info.allows("info"));
        assert!(!SyslogLevel::Info.allows("debug"));
        assert!(!SyslogLevel::Warn.allows("info"));
        assert!(SyslogLevel::Error.allows("error"));
    }

    #[test]
    fn seedless_snmp_defaults_reject_every_source() {
        let config = SnmpConfig::default();
        assert!(!config.source_allowed("10.0.0.50".parse().unwrap()));
    }
}
