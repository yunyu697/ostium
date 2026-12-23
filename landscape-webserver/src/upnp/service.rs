//! UPnP 服务的运行时状态：配置 + 映射表 + 审计。
//!
//! 这里把「判定 → 落一条 `owner = upnp` 的静态 NAT 规则 → 记账 → 写审计」串起来。
//! 真正的规则写入由调用方以闭包注入（webserver 里就是 static_nat4_mapping_service），
//! 这样判定链可以脱离数据库单测，也不会让本模块依赖 config store 的类型。

use std::future::Future;
use std::net::Ipv4Addr;
use std::path::PathBuf;

use tokio::sync::Mutex;
use uuid::Uuid;

use landscape_common::config_service::static_nat::config::StaticMapPair;
use landscape_common::config_service::static_nat::config4::{
    NatRuleOwner, StaticNatMappingV4Config, StaticNatV4Target,
};

use super::audit::{self, AuditEntry, AuditOutcome};
use super::{
    MappingRequest, UpnpConfig, UpnpMapping, UpnpReject, UpnpStore, ValidationContext,
    ipv4_in_cidr, lease_expiry, load_config, load_store, now_secs_f64, save_config, save_store,
    validate_mapping,
};

use crate::error::LandscapeApiError;

/// 新增映射的失败：要么被白名单/冲突拒掉（有 IGD 错误码），
/// 要么底层规则写入失败（对客户端只能是 501 Action Failed）。
#[derive(Debug)]
pub enum AddMappingError {
    Rejected(UpnpReject),
    Internal(String),
}

impl AddMappingError {
    pub fn igd_code(&self) -> u16 {
        match self {
            Self::Rejected(reject) => reject.igd_code(),
            Self::Internal(_) => 501,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Rejected(reject) => reject.message().to_string(),
            Self::Internal(detail) => detail.clone(),
        }
    }
}

pub struct UpnpService {
    home: PathBuf,
    /// 稳定的设备 UDN：由 home 派生，重启后客户端不会认为换了一台设备。
    udn: String,
    inner: Mutex<Inner>,
}

struct Inner {
    config: UpnpConfig,
    store: UpnpStore,
}

impl UpnpService {
    pub fn load(home: PathBuf) -> Result<Self, LandscapeApiError> {
        let mut config = load_config(&home)?;
        let store = load_store(&home)?;
        let udn = match config.udn.clone() {
            Some(udn) => udn,
            None => {
                // 首次启动生成并落盘：UDN 一变，客户端就当换了一台设备。
                let udn = format!("uuid:{}", Uuid::new_v4());
                config.udn = Some(udn.clone());
                save_config(&home, &config)?;
                udn
            }
        };
        Ok(Self {
            home,
            udn,
            inner: Mutex::new(Inner { config, store }),
        })
    }

    /// 设备 UDN，rootDesc 与 SSDP 应答共用。
    pub fn udn(&self) -> String {
        self.udn.clone()
    }

    pub async fn config(&self) -> UpnpConfig {
        self.inner.lock().await.config.clone()
    }

    pub async fn mappings(&self) -> Vec<UpnpMapping> {
        self.inner.lock().await.store.mappings.clone()
    }

    pub async fn audit(&self, limit: usize) -> Vec<AuditEntry> {
        audit::tail(&self.home, limit)
    }

    /// 改配置。租约上限会被夹到硬上限内，避免有人把 max 写成 10 年。
    pub async fn set_config(&self, config: UpnpConfig) -> Result<UpnpConfig, LandscapeApiError> {
        let mut inner = self.inner.lock().await;
        let mut config = config;
        // UDN 不随面板保存而变，否则客户端会当成新设备。
        config.udn = inner.config.udn.clone();
        config.max_lease_secs = config.effective_max_lease();
        config.default_lease_secs = config.effective_default_lease();
        save_config(&self.home, &config)?;
        inner.config = config.clone();
        Ok(config)
    }

    /// 客户端申请映射。成功时返回记账条目（含 `rule_id`）。
    pub async fn add_mapping<C, CF, D, DF>(
        &self,
        request: MappingRequest,
        lan_cidrs: &[(Ipv4Addr, u8)],
        manual_rules: &[StaticNatMappingV4Config],
        create_rule: C,
        delete_rule: D,
    ) -> Result<UpnpMapping, AddMappingError>
    where
        C: FnOnce(StaticNatMappingV4Config) -> CF,
        CF: Future<Output = Result<(), String>>,
        D: FnOnce(Uuid) -> DF,
        DF: Future<Output = Result<(), String>>,
    {
        let mut inner = self.inner.lock().await;

        // 来源必须落在某个 LAN 网段里；拿不到网段就不映射（不猜）。
        let lan_cidr = lan_cidrs
            .iter()
            .copied()
            .find(|(network, prefix)| ipv4_in_cidr(request.client_ip, *network, *prefix));

        let validation = validate_mapping(
            &request,
            &ValidationContext {
                config: &inner.config,
                lan_cidr,
                manual_rules,
                store: &inner.store,
            },
        );
        if let Err(reject) = validation {
            self.record(&request, AuditOutcome::Rejected, reject.message());
            return Err(AddMappingError::Rejected(reject));
        }

        // 同一客户端重复申请同一端口 = 续租：先撤旧规则，再建新的，
        // 否则两条静态规则抢同一个外部端口。
        let renewing = inner
            .store
            .mappings
            .iter()
            .find(|mapping| {
                mapping.client_ip == request.client_ip
                    && mapping.external_port == request.external_port
                    && mapping.protocol == request.protocol
            })
            .map(|mapping| mapping.rule_id);
        if let Some(rule_id) = renewing {
            if let Err(err) = delete_rule(rule_id).await {
                let detail = format!("撤销旧映射失败：{err}");
                self.record(&request, AuditOutcome::Rejected, &detail);
                return Err(AddMappingError::Internal(detail));
            }
            inner.store.mappings.retain(|mapping| mapping.rule_id != rule_id);
        }

        let now = now_secs_f64();
        let mapping = UpnpMapping {
            rule_id: Uuid::new_v4(),
            client_ip: request.client_ip,
            external_port: request.external_port,
            internal_port: request.internal_port,
            protocol: request.protocol,
            description: request.description.clone(),
            lease_secs: request.lease_secs,
            created_at: now,
            expires_at: lease_expiry(now, request.lease_secs),
        };

        if let Err(err) = create_rule(rule_from_mapping(&mapping, &inner.config)).await {
            // 规则没落下就不能记账，否则面板里会有一条根本不转发的映射。
            let detail = format!("写入静态 NAT 规则失败：{err}");
            self.record(&request, AuditOutcome::Rejected, &detail);
            return Err(AddMappingError::Internal(detail));
        }

        inner.store.mappings.push(mapping.clone());
        if let Err(err) = save_store(&self.home, &inner.store) {
            tracing::warn!("UPnP 映射表落盘失败：{err}");
        }
        self.record(&request, AuditOutcome::Accepted, "");
        Ok(mapping)
    }

    /// 删除一条映射（客户端 DeletePortMapping 或面板手工删）。
    pub async fn remove_mapping<D, DF>(&self, rule_id: Uuid, delete_rule: D) -> Result<(), String>
    where
        D: FnOnce(Uuid) -> DF,
        DF: Future<Output = Result<(), String>>,
    {
        let mut inner = self.inner.lock().await;
        let Some(mapping) = inner.store.mappings.iter().find(|m| m.rule_id == rule_id).cloned()
        else {
            return Err("mapping not found".to_string());
        };

        delete_rule(rule_id).await?;
        inner.store.mappings.retain(|m| m.rule_id != rule_id);
        if let Err(err) = save_store(&self.home, &inner.store) {
            tracing::warn!("UPnP 映射表落盘失败：{err}");
        }
        audit::append(
            &self.home,
            &AuditEntry {
                ts: now_secs_f64(),
                outcome: AuditOutcome::Deleted,
                client_ip: Some(mapping.client_ip),
                external_port: Some(mapping.external_port),
                internal_port: Some(mapping.internal_port),
                protocol: Some(mapping.protocol),
                description: mapping.description.clone(),
                detail: String::new(),
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 回收过期映射。规则删成功才从表里摘掉，并各记一条到期日志。
    pub async fn reap<D, DF>(&self, now: f64, mut delete_rule: D) -> Vec<(Uuid, Result<(), String>)>
    where
        D: FnMut(Uuid) -> DF,
        DF: Future<Output = Result<(), String>>,
    {
        let mut inner = self.inner.lock().await;
        let mut results = Vec::new();

        let expired: Vec<UpnpMapping> =
            inner.store.mappings.iter().filter(|m| m.is_expired(now)).cloned().collect();

        for mapping in expired {
            let outcome = delete_rule(mapping.rule_id).await;
            if outcome.is_ok() {
                inner.store.mappings.retain(|m| m.rule_id != mapping.rule_id);
            }
            audit::append(
                &self.home,
                &AuditEntry {
                    ts: now,
                    outcome: AuditOutcome::Expired,
                    client_ip: Some(mapping.client_ip),
                    external_port: Some(mapping.external_port),
                    internal_port: Some(mapping.internal_port),
                    protocol: Some(mapping.protocol),
                    description: mapping.description.clone(),
                    detail: match &outcome {
                        Ok(()) => String::new(),
                        Err(err) => format!("删除规则失败：{err}"),
                    },
                },
            )
            .ok();
            results.push((mapping.rule_id, outcome));
        }

        if !results.is_empty()
            && let Err(err) = save_store(&self.home, &inner.store)
        {
            tracing::warn!("UPnP 映射表落盘失败：{err}");
        }
        results
    }

    fn record(&self, request: &MappingRequest, outcome: AuditOutcome, detail: &str) {
        let entry = AuditEntry {
            ts: now_secs_f64(),
            outcome,
            client_ip: Some(request.client_ip),
            external_port: Some(request.external_port),
            internal_port: Some(request.internal_port),
            protocol: Some(request.protocol),
            description: request.description.clone(),
            detail: detail.to_string(),
        };
        if let Err(err) = audit::append(&self.home, &entry) {
            tracing::warn!("写 UPnP 审计日志失败：{err}");
        }
    }
}

/// 把一条 UPnP 映射翻译成静态 NAT4 规则：外部端口 → 客户端 IP 的该端口。
pub fn rule_from_mapping(mapping: &UpnpMapping, config: &UpnpConfig) -> StaticNatMappingV4Config {
    StaticNatMappingV4Config {
        id: mapping.rule_id,
        name: Some(format!(
            "UPnP {}:{}/{}",
            mapping.external_port,
            mapping.internal_port,
            mapping.protocol.as_str()
        )),
        enable: true,
        remark: mapping.description.clone(),
        wan_link_id: config.wan_link_id,
        wan_iface_name: None,
        mapping_pair_ports: vec![StaticMapPair {
            wan_port: mapping.external_port,
            lan_port: mapping.internal_port,
        }],
        lan_target: Some(StaticNatV4Target::Address { ipv4: mapping.client_ip }),
        l4_protocols: vec![mapping.protocol.l4_protocol()],
        source_cidr: None,
        owner: NatRuleOwner::Upnp,
        full_port: false,
        update_at: mapping.created_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upnp::UpnpProtocol;
    use std::sync::{Arc, Mutex as StdMutex};

    fn temp_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ostium-upnp-svc-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn enabled(home: &std::path::Path) -> UpnpService {
        let service = UpnpService::load(home.to_path_buf()).unwrap();
        service.set_config(UpnpConfig { enabled: true, ..Default::default() }).await.unwrap();
        service
    }

    fn request(port: u16) -> MappingRequest {
        MappingRequest {
            client_ip: "192.168.5.20".parse().unwrap(),
            external_port: port,
            internal_port: 8080,
            protocol: UpnpProtocol::Tcp,
            description: "qbittorrent".to_string(),
            lease_secs: 3600,
        }
    }

    fn lan() -> Vec<(Ipv4Addr, u8)> {
        vec![("192.168.5.1".parse().unwrap(), 24)]
    }

    #[tokio::test]
    async fn accepted_mapping_creates_an_upnp_owned_rule() {
        let home = temp_home();
        let service = enabled(&home).await;
        let created: Arc<StdMutex<Vec<StaticNatMappingV4Config>>> = Arc::default();
        let sink = created.clone();

        let mapping = service
            .add_mapping(
                request(50000),
                &lan(),
                &[],
                move |rule| {
                    sink.lock().unwrap().push(rule);
                    async { Ok(()) }
                },
                |_id| async { Ok(()) },
            )
            .await
            .unwrap();

        {
            let rules = created.lock().unwrap();
            assert_eq!(rules.len(), 1);
            assert_eq!(rules[0].owner, NatRuleOwner::Upnp);
            assert_eq!(rules[0].id, mapping.rule_id);
            assert_eq!(rules[0].mapping_pair_ports[0].wan_port, 50000);
            assert_eq!(rules[0].mapping_pair_ports[0].lan_port, 8080);
            assert_eq!(rules[0].l4_protocols, vec![6]);
            assert!(matches!(
                rules[0].lan_target,
                Some(StaticNatV4Target::Address { ipv4 }) if ipv4.to_string() == "192.168.5.20"
            ));
        }
        assert_eq!(service.mappings().await.len(), 1);
        assert_eq!(service.audit(10).await[0].outcome, AuditOutcome::Accepted);
    }

    #[tokio::test]
    async fn reserved_port_is_rejected_before_any_rule_is_written() {
        let home = temp_home();
        let service = enabled(&home).await;
        let wrote = Arc::new(StdMutex::new(false));
        let flag = wrote.clone();

        let error = service
            .add_mapping(
                request(443),
                &lan(),
                &[],
                move |_rule| {
                    *flag.lock().unwrap() = true;
                    async { Ok(()) }
                },
                |_id| async { Ok(()) },
            )
            .await
            .unwrap_err();

        assert!(matches!(error, AddMappingError::Rejected(UpnpReject::ReservedPort)));
        assert!(!*wrote.lock().unwrap(), "a rejected request must not touch the dataplane");
        assert!(service.mappings().await.is_empty());
        assert_eq!(service.audit(10).await[0].outcome, AuditOutcome::Rejected);
    }

    #[tokio::test]
    async fn renewal_replaces_the_previous_rule() {
        let home = temp_home();
        let service = enabled(&home).await;
        let deleted: Arc<StdMutex<Vec<Uuid>>> = Arc::default();
        let log = deleted.clone();

        let first = service
            .add_mapping(
                request(50001),
                &lan(),
                &[],
                |_rule| async { Ok(()) },
                |_id| async { Ok(()) },
            )
            .await
            .unwrap();

        let second = service
            .add_mapping(
                request(50001),
                &lan(),
                &[],
                |_rule| async { Ok(()) },
                move |id| {
                    log.lock().unwrap().push(id);
                    async { Ok(()) }
                },
            )
            .await
            .unwrap();

        assert_eq!(*deleted.lock().unwrap(), vec![first.rule_id]);
        assert_ne!(first.rule_id, second.rule_id);
        let mappings = service.mappings().await;
        assert_eq!(mappings.len(), 1);
        assert_eq!(mappings[0].rule_id, second.rule_id);
    }

    #[tokio::test]
    async fn a_failed_rule_write_leaves_no_mapping_behind() {
        let home = temp_home();
        let service = enabled(&home).await;

        let error = service
            .add_mapping(
                request(50002),
                &lan(),
                &[],
                |_rule| async { Err("eBPF busy".to_string()) },
                |_id| async { Ok(()) },
            )
            .await
            .unwrap_err();

        assert!(matches!(error, AddMappingError::Internal(_)));
        assert_eq!(error.igd_code(), 501);
        assert!(service.mappings().await.is_empty());
    }

    #[tokio::test]
    async fn client_outside_lan_is_rejected_without_a_lan_guess() {
        let home = temp_home();
        let service = enabled(&home).await;
        let mut request = request(50003);
        request.client_ip = "10.9.9.9".parse().unwrap();

        let error = service
            .add_mapping(request, &lan(), &[], |_rule| async { Ok(()) }, |_id| async { Ok(()) })
            .await
            .unwrap_err();

        assert!(matches!(error, AddMappingError::Rejected(UpnpReject::NotLanClient)));
    }

    #[tokio::test]
    async fn reaping_expired_mappings_deletes_rules_and_audits() {
        let home = temp_home();
        let service = enabled(&home).await;
        let mut request = request(50004);
        request.lease_secs = 60;
        let mapping = service
            .add_mapping(request, &lan(), &[], |_rule| async { Ok(()) }, |_id| async { Ok(()) })
            .await
            .unwrap();

        let deleted: Arc<StdMutex<Vec<Uuid>>> = Arc::default();
        let log = deleted.clone();
        let results = service
            .reap(mapping.created_at + 120.0, move |id| {
                log.lock().unwrap().push(id);
                async { Ok(()) }
            })
            .await;

        assert_eq!(results.len(), 1);
        assert_eq!(*deleted.lock().unwrap(), vec![mapping.rule_id]);
        assert!(service.mappings().await.is_empty());
        assert_eq!(service.audit(10).await[0].outcome, AuditOutcome::Expired);
    }

    #[tokio::test]
    async fn reaper_keeps_the_record_when_rule_deletion_fails() {
        let home = temp_home();
        let service = enabled(&home).await;
        let mut request = request(50005);
        request.lease_secs = 60;
        let mapping = service
            .add_mapping(request, &lan(), &[], |_rule| async { Ok(()) }, |_id| async { Ok(()) })
            .await
            .unwrap();

        let results = service
            .reap(mapping.created_at + 120.0, |_id| async { Err("stage busy".to_string()) })
            .await;

        assert_eq!(results.len(), 1);
        assert!(results[0].1.is_err());
        assert_eq!(
            service.mappings().await.len(),
            1,
            "a failed rule delete must not drop the mapping record: nobody could find it again"
        );
    }
}
