//! UPnP IGD / NAT-PMP 的映射表与白名单。
//!
//! 为什么不用 nft：入向包在 netfilter 之前就被 TC/eBPF 的 NAT4 阶段接管，
//! 另起一条 nft DNAT 链是个不会执行的假开关。所以每一次 AddPortMapping 都写成
//! `owner = upnp` 的静态 NAT 规则，由 NAT4 阶段统一下发；租约到期就把那条规则删掉。
//!
//! 这里只放纯逻辑（白名单判定、租约计算、落盘），网络侧（SSDP / SOAP / NAT-PMP）
//! 在兄弟模块里，便于单测覆盖判定口径而不碰 socket。

use std::collections::BTreeSet;
use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path as FsPath, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use landscape_common::config_service::static_nat::config4::StaticNatMappingV4Config;

use crate::error::LandscapeApiError;

pub mod api;
pub mod audit;
pub mod desc;
pub mod igd;
pub mod listener;
pub mod service;
pub mod soap;
pub mod ssdp;

pub const UPNP_DIR: &str = "upnp";
const CONFIG_FILE: &str = "config.json";
const STORE_FILE: &str = "mappings.json";

/// IGD 默认租约，与多数固件一致。
pub const DEFAULT_LEASE_SECS: u32 = 3600;
/// 允许客户端申请的最长租约（7 天）。想永久就要显式租约 0，且受白名单约束。
pub const MAX_LEASE_SECS: u32 = 604_800;
/// 1024 以下不开放：这些都是系统/服务端口，交给 UPnP 客户端就等于把面板和 SSH 递出去。
pub const MIN_EXTERNAL_PORT: u16 = 1024;

fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpnpConfig {
    /// 默认关闭：UPnP 的语义就是「让局域网里的程序自己开洞」，默认开等于默认暴露公网。
    pub enabled: bool,
    pub allow_natpmp: bool,
    /// 映射落到哪条上行；`None` 时按默认出口选。
    pub wan_link_id: Option<Uuid>,
    pub default_lease_secs: u32,
    pub max_lease_secs: u32,
    /// 永不允许被 UPnP 占用的外部端口（面板、SSH 等）。
    pub reserved_ports: BTreeSet<u16>,
    /// 设备 UDN（`uuid:...`）。首次启动生成并落盘，之后不变——
    /// 换了 UDN 客户端会当成一台新设备，映射缓存全丢。
    #[serde(default)]
    pub udn: Option<String>,
}

impl Default for UpnpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_natpmp: false,
            wan_link_id: None,
            default_lease_secs: DEFAULT_LEASE_SECS,
            max_lease_secs: MAX_LEASE_SECS,
            reserved_ports: default_reserved_ports(),
            udn: None,
        }
    }
}

/// 面板与 SSH 的端口不能被客户端抢走，否则一次 AddPortMapping 就能把管理面顶掉。
pub fn default_reserved_ports() -> BTreeSet<u16> {
    [22u16, 80, 443].into_iter().collect()
}

impl UpnpConfig {
    pub fn effective_max_lease(&self) -> u32 {
        self.max_lease_secs.clamp(60, MAX_LEASE_SECS)
    }

    pub fn effective_default_lease(&self) -> u32 {
        self.default_lease_secs.clamp(60, self.effective_max_lease())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpnpProtocol {
    Tcp,
    Udp,
}

impl UpnpProtocol {
    pub fn from_igd(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "TCP" => Some(Self::Tcp),
            "UDP" => Some(Self::Udp),
            _ => None,
        }
    }

    pub fn l4_protocol(self) -> u8 {
        match self {
            Self::Tcp => 6,
            Self::Udp => 17,
        }
    }

    pub fn as_igd(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpnpMapping {
    /// 对应的静态 NAT4 规则 id；删规则就按这个找。
    pub rule_id: Uuid,
    pub client_ip: Ipv4Addr,
    pub external_port: u16,
    pub internal_port: u16,
    pub protocol: UpnpProtocol,
    pub description: String,
    pub lease_secs: u32,
    pub created_at: f64,
    /// `None` = 永久映射（客户端申请租约 0）。永久映射照样受白名单约束。
    pub expires_at: Option<f64>,
}

impl UpnpMapping {
    pub fn is_expired(&self, now: f64) -> bool {
        matches!(self.expires_at, Some(expires) if expires <= now)
    }

    pub fn remaining_secs(&self, now: f64) -> Option<u32> {
        self.expires_at.map(|expires| (expires - now).max(0.0).round() as u32)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UpnpStore {
    pub mappings: Vec<UpnpMapping>,
}

#[derive(Clone, Debug)]
pub struct MappingRequest {
    pub client_ip: Ipv4Addr,
    pub external_port: u16,
    pub internal_port: u16,
    pub protocol: UpnpProtocol,
    pub description: String,
    pub lease_secs: u32,
}

/// 拒绝原因直接映射到 IGD 的错误码：客户端看到的是 718/606 这类标准值，
/// 而不是我们内部的类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpnpReject {
    /// 606 Action not authorized
    Disabled,
    /// 606：端口是保留端口（面板 / SSH / 显式映射占用）
    ReservedPort,
    /// 606：来源不在 LAN 网段
    NotLanClient,
    /// 402 InvalidArgs
    InvalidArgs,
    /// 725 OnlyPermanentLeasesSupported
    LeaseTooLong,
    /// 718 ConflictInMappingEntry
    Conflict,
}

impl UpnpReject {
    pub fn igd_code(self) -> u16 {
        match self {
            Self::Disabled | Self::ReservedPort | Self::NotLanClient => 606,
            Self::InvalidArgs => 402,
            Self::LeaseTooLong => 725,
            Self::Conflict => 718,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Disabled => "UPnP is disabled",
            Self::ReservedPort => "External port is reserved",
            Self::NotLanClient => "Client is not on the LAN",
            Self::InvalidArgs => "Invalid arguments",
            Self::LeaseTooLong => "Requested lease is too long",
            Self::Conflict => "ConflictInMappingEntry",
        }
    }
}

/// 判断 `ip` 是否落在 `network/prefix` 里。
pub fn ipv4_in_cidr(ip: Ipv4Addr, network: Ipv4Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    let prefix = prefix.min(32);
    let mask = u32::MAX << (32 - prefix);
    (u32::from(ip) & mask) == (u32::from(network) & mask)
}

pub struct ValidationContext<'a> {
    pub config: &'a UpnpConfig,
    /// LAN 网段，`None` 表示还没拿到（此时一律拒绝：宁可不映射，也不猜网段）。
    pub lan_cidr: Option<(Ipv4Addr, u8)>,
    pub manual_rules: &'a [StaticNatMappingV4Config],
    pub store: &'a UpnpStore,
}

/// 白名单判定。顺序有讲究：先看开关，再看端口是否保留，再看来源与冲突。
pub fn validate_mapping(
    request: &MappingRequest,
    ctx: &ValidationContext<'_>,
) -> Result<(), UpnpReject> {
    if !ctx.config.enabled {
        return Err(UpnpReject::Disabled);
    }
    if request.external_port < MIN_EXTERNAL_PORT
        || ctx.config.reserved_ports.contains(&request.external_port)
    {
        return Err(UpnpReject::ReservedPort);
    }
    if request.internal_port == 0 {
        return Err(UpnpReject::InvalidArgs);
    }
    let (network, prefix) = ctx.lan_cidr.ok_or(UpnpReject::NotLanClient)?;
    if !ipv4_in_cidr(request.client_ip, network, prefix) {
        return Err(UpnpReject::NotLanClient);
    }
    if request.lease_secs > ctx.config.effective_max_lease() {
        return Err(UpnpReject::LeaseTooLong);
    }

    let l4 = request.protocol.l4_protocol();
    // 手工规则优先：客户端不能把用户自己配的端口顶掉。
    let clashes_manual = ctx.manual_rules.iter().any(|rule| {
        rule.enable
            && rule.l4_protocols.contains(&l4)
            && rule.mapping_pair_ports.iter().any(|pair| pair.wan_port == request.external_port)
    });
    if clashes_manual {
        return Err(UpnpReject::Conflict);
    }

    // 同一个外部端口被另一个客户端占用才算冲突；同一客户端重复申请视为续租。
    let clashes_upnp = ctx.store.mappings.iter().any(|mapping| {
        mapping.external_port == request.external_port
            && mapping.protocol == request.protocol
            && mapping.client_ip != request.client_ip
    });
    if clashes_upnp {
        return Err(UpnpReject::Conflict);
    }

    Ok(())
}

/// 租约 0 表示永久。返回值是绝对过期时刻。
pub fn lease_expiry(now: f64, lease_secs: u32) -> Option<f64> {
    if lease_secs == 0 { None } else { Some(now + f64::from(lease_secs)) }
}

/// 清掉过期映射，返回需要从静态 NAT 里删掉的规则 id。
pub fn prune_expired(store: &mut UpnpStore, now: f64) -> Vec<Uuid> {
    let mut removed = Vec::new();
    store.mappings.retain(|mapping| {
        if mapping.is_expired(now) {
            removed.push(mapping.rule_id);
            false
        } else {
            true
        }
    });
    removed
}

/// 回收到期映射：**先删静态 NAT 规则，删成功才从表里摘掉**。
/// 反过来的话，删除失败就会留下一条用户看不见、却还在转发的规则。
/// 返回值带上每条规则的处理结果，交给审计日志。
pub async fn reap_expired<F, Fut>(
    store: &mut UpnpStore,
    now: f64,
    mut delete_rule: F,
) -> Vec<(Uuid, Result<(), String>)>
where
    F: FnMut(Uuid) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let expired: Vec<Uuid> = store
        .mappings
        .iter()
        .filter(|mapping| mapping.is_expired(now))
        .map(|m| m.rule_id)
        .collect();

    let mut results = Vec::new();
    for rule_id in expired {
        let outcome = delete_rule(rule_id).await;
        if outcome.is_ok() {
            store.mappings.retain(|mapping| mapping.rule_id != rule_id);
        }
        results.push((rule_id, outcome));
    }
    results
}

pub fn upnp_dir(home: &FsPath) -> PathBuf {
    home.join(UPNP_DIR)
}

fn write_json_atomic<T: Serialize>(
    dir: &FsPath,
    name: &str,
    value: &T,
) -> Result<(), LandscapeApiError> {
    fs::create_dir_all(dir)
        .map_err(|e| LandscapeApiError::Upnp(format!("创建 UPnP 目录失败：{e}")))?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    let body = serde_json::to_vec_pretty(value).map_err(LandscapeApiError::JsonError)?;
    let target = dir.join(name);
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .map_err(|e| LandscapeApiError::Upnp(format!("创建临时文件失败：{e}")))?;
    std::io::Write::write_all(&mut temp, &body)
        .map_err(|e| LandscapeApiError::Upnp(format!("写入 UPnP 文件失败：{e}")))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| LandscapeApiError::Upnp(format!("同步 UPnP 文件失败：{e}")))?;
    temp.persist(&target)
        .map_err(|e| LandscapeApiError::Upnp(format!("替换 UPnP 文件失败：{}", e.error)))?;
    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o600));
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &FsPath) -> Result<Option<T>, LandscapeApiError> {
    if !path.exists() {
        return Ok(None);
    }
    let body =
        fs::read(path).map_err(|e| LandscapeApiError::Upnp(format!("读取 UPnP 文件失败：{e}")))?;
    let value = serde_json::from_slice(&body)
        .map_err(|e| LandscapeApiError::Upnp(format!("解析 UPnP 文件失败：{e}")))?;
    Ok(Some(value))
}

pub fn load_config(home: &FsPath) -> Result<UpnpConfig, LandscapeApiError> {
    Ok(read_json(&upnp_dir(home).join(CONFIG_FILE))?.unwrap_or_default())
}

pub fn save_config(home: &FsPath, config: &UpnpConfig) -> Result<(), LandscapeApiError> {
    write_json_atomic(&upnp_dir(home), CONFIG_FILE, config)
}

pub fn load_store(home: &FsPath) -> Result<UpnpStore, LandscapeApiError> {
    Ok(read_json(&upnp_dir(home).join(STORE_FILE))?.unwrap_or_default())
}

pub fn save_store(home: &FsPath, store: &UpnpStore) -> Result<(), LandscapeApiError> {
    write_json_atomic(&upnp_dir(home), STORE_FILE, store)
}

pub fn default_lease(config: &UpnpConfig) -> u32 {
    config.effective_default_lease()
}

pub fn now_secs_f64() -> f64 {
    now_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::config_service::static_nat::config::StaticMapPair;
    use landscape_common::config_service::static_nat::config4::{NatRuleOwner, StaticNatV4Target};

    fn enabled_config() -> UpnpConfig {
        UpnpConfig { enabled: true, ..Default::default() }
    }

    fn mapping_request(external_port: u16) -> MappingRequest {
        MappingRequest {
            client_ip: "192.168.5.20".parse().unwrap(),
            external_port,
            internal_port: 8080,
            protocol: UpnpProtocol::Tcp,
            description: "test".to_string(),
            lease_secs: 3600,
        }
    }

    fn lan() -> Option<(Ipv4Addr, u8)> {
        Some(("192.168.5.0".parse().unwrap(), 24))
    }

    fn manual_rule(wan_port: u16, proto: u8) -> StaticNatMappingV4Config {
        StaticNatMappingV4Config {
            id: Uuid::new_v4(),
            name: None,
            enable: true,
            remark: String::new(),
            wan_link_id: None,
            wan_iface_name: None,
            mapping_pair_ports: vec![StaticMapPair { wan_port, lan_port: wan_port }],
            lan_target: Some(StaticNatV4Target::Local),
            l4_protocols: vec![proto],
            source_cidr: None,
            owner: NatRuleOwner::Manual,
            update_at: 0.0,
        }
    }

    #[test]
    fn disabled_upnp_rejects_every_request() {
        let config = UpnpConfig::default();
        let store = UpnpStore::default();
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &[],
            store: &store,
        };

        assert_eq!(validate_mapping(&mapping_request(50000), &ctx), Err(UpnpReject::Disabled));
    }

    #[test]
    fn reserved_ports_cannot_be_mapped() {
        let config = enabled_config();
        let store = UpnpStore::default();
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &[],
            store: &store,
        };

        assert_eq!(validate_mapping(&mapping_request(80), &ctx), Err(UpnpReject::ReservedPort));
        assert_eq!(validate_mapping(&mapping_request(1023), &ctx), Err(UpnpReject::ReservedPort));
        assert!(validate_mapping(&mapping_request(1024), &ctx).is_ok());
    }

    #[test]
    fn client_outside_the_lan_is_rejected() {
        let config = enabled_config();
        let store = UpnpStore::default();
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &[],
            store: &store,
        };
        let mut request = mapping_request(50000);
        request.client_ip = "10.9.9.9".parse().unwrap();

        assert_eq!(validate_mapping(&request, &ctx), Err(UpnpReject::NotLanClient));
    }

    #[test]
    fn unknown_lan_cidr_rejects_instead_of_guessing() {
        let config = enabled_config();
        let store = UpnpStore::default();
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: None,
            manual_rules: &[],
            store: &store,
        };

        assert_eq!(validate_mapping(&mapping_request(50000), &ctx), Err(UpnpReject::NotLanClient));
    }

    #[test]
    fn lease_longer_than_the_cap_is_rejected() {
        let config = enabled_config();
        let store = UpnpStore::default();
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &[],
            store: &store,
        };
        let mut request = mapping_request(50000);
        request.lease_secs = MAX_LEASE_SECS + 1;

        assert_eq!(validate_mapping(&request, &ctx), Err(UpnpReject::LeaseTooLong));
    }

    #[test]
    fn manual_rule_wins_over_upnp_on_the_same_port() {
        let config = enabled_config();
        let store = UpnpStore::default();
        let rules = vec![manual_rule(50000, 6)];
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &rules,
            store: &store,
        };

        assert_eq!(validate_mapping(&mapping_request(50000), &ctx), Err(UpnpReject::Conflict));
        // A different protocol is a different port underneath.
        let mut udp = mapping_request(50000);
        udp.protocol = UpnpProtocol::Udp;
        assert!(validate_mapping(&udp, &ctx).is_ok());
    }

    #[test]
    fn another_client_cannot_take_over_an_existing_mapping() {
        let config = enabled_config();
        let store = UpnpStore {
            mappings: vec![UpnpMapping {
                rule_id: Uuid::new_v4(),
                client_ip: "192.168.5.21".parse().unwrap(),
                external_port: 50000,
                internal_port: 8080,
                protocol: UpnpProtocol::Tcp,
                description: "other".to_string(),
                lease_secs: 3600,
                created_at: 0.0,
                expires_at: Some(3600.0),
            }],
        };
        let ctx = ValidationContext {
            config: &config,
            lan_cidr: lan(),
            manual_rules: &[],
            store: &store,
        };

        assert_eq!(validate_mapping(&mapping_request(50000), &ctx), Err(UpnpReject::Conflict));
    }

    #[test]
    fn zero_lease_is_permanent_and_never_pruned() {
        let mut store = UpnpStore {
            mappings: vec![UpnpMapping {
                rule_id: Uuid::new_v4(),
                client_ip: "192.168.5.20".parse().unwrap(),
                external_port: 50001,
                internal_port: 8080,
                protocol: UpnpProtocol::Tcp,
                description: "permanent".to_string(),
                lease_secs: 0,
                created_at: 0.0,
                expires_at: lease_expiry(0.0, 0),
            }],
        };
        assert_eq!(store.mappings[0].expires_at, None);

        let removed = prune_expired(&mut store, 10_000.0);
        assert!(removed.is_empty());
        assert_eq!(store.mappings.len(), 1);
    }

    #[test]
    fn expired_mapping_is_pruned_and_its_rule_returned() {
        let rule_id = Uuid::new_v4();
        let mut store = UpnpStore {
            mappings: vec![UpnpMapping {
                rule_id,
                client_ip: "192.168.5.20".parse().unwrap(),
                external_port: 50002,
                internal_port: 8080,
                protocol: UpnpProtocol::Tcp,
                description: "leased".to_string(),
                lease_secs: 60,
                created_at: 100.0,
                expires_at: lease_expiry(100.0, 60),
            }],
        };

        assert!(prune_expired(&mut store, 159.0).is_empty());
        assert_eq!(prune_expired(&mut store, 160.0), vec![rule_id]);
        assert!(store.mappings.is_empty());
    }

    fn leased_mapping(rule_id: Uuid, expires_at: f64) -> UpnpMapping {
        UpnpMapping {
            rule_id,
            client_ip: "192.168.5.20".parse().unwrap(),
            external_port: 50003,
            internal_port: 8080,
            protocol: UpnpProtocol::Tcp,
            description: "leased".to_string(),
            lease_secs: 60,
            created_at: 0.0,
            expires_at: Some(expires_at),
        }
    }

    #[tokio::test]
    async fn reaper_deletes_the_rule_before_dropping_the_record() {
        let rule_id = Uuid::new_v4();
        let mut store = UpnpStore { mappings: vec![leased_mapping(rule_id, 100.0)] };
        let deleted = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = deleted.clone();

        let results = reap_expired(&mut store, 100.0, |id| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push(id);
                Ok(())
            }
        })
        .await;

        assert_eq!(results.len(), 1);
        assert!(results[0].1.is_ok());
        assert_eq!(*deleted.lock().unwrap(), vec![rule_id]);
        assert!(store.mappings.is_empty());
    }

    #[tokio::test]
    async fn reaper_keeps_the_record_when_rule_deletion_fails() {
        let rule_id = Uuid::new_v4();
        let mut store = UpnpStore { mappings: vec![leased_mapping(rule_id, 100.0)] };

        let results =
            reap_expired(&mut store, 200.0, |_id| async move { Err("nft busy".to_string()) }).await;

        assert_eq!(results.len(), 1);
        assert!(results[0].1.is_err());
        assert_eq!(store.mappings.len(), 1, "a failed delete must not lose the mapping record");
    }
}
