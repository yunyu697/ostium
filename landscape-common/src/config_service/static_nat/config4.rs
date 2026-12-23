use landscape_macro::{LdCreate, LdUpdate, LdView};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use uuid::Uuid;

use crate::database::repository::LandscapeDBStore;
use crate::service::ServiceConfigError;
use crate::utils::id::gen_database_uuid;
use crate::utils::time::get_f64_timestamp;
use crate::wan_service::nat::config::NatConfig;

use super::config::StaticMapPair;
pub use super::runtime::RuntimeStaticNatMappingV4Config;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "t")]
#[serde(rename_all = "snake_case")]
pub enum StaticNatV4Target {
    Address {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        ipv4: Ipv4Addr,
    },
    Local,
    Device {
        device_id: Uuid,
    },
}

impl StaticNatV4Target {
    pub fn address(ipv4: Ipv4Addr) -> Self {
        Self::Address { ipv4 }
    }
}

/// Which subsystem created a static NAT4 rule.
///
/// Inbound forwarding has exactly one dataplane path (the NAT4 static stage),
/// so UPnP IGD and DMZ rules are materialised as static NAT rows instead of a
/// second nft DNAT chain that the eBPF pipeline would never consult. The owner
/// keeps those machine-generated rows distinguishable from manual ones.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum NatRuleOwner {
    /// Created from the port-forwarding page (or the CLI config dump).
    #[default]
    Manual,
    /// Created by the UPnP IGD / NAT-PMP service, bound to a lease.
    Upnp,
    /// The single catch-all DMZ rule.
    Dmz,
}

impl NatRuleOwner {
    pub fn as_str(self) -> &'static str {
        match self {
            NatRuleOwner::Manual => "manual",
            NatRuleOwner::Upnp => "upnp",
            NatRuleOwner::Dmz => "dmz",
        }
    }

    /// Unknown values degrade to `Manual` so a future owner does not make the
    /// whole rule unreadable.
    pub fn from_stored(raw: &str) -> Self {
        match raw {
            "upnp" => NatRuleOwner::Upnp,
            "dmz" => NatRuleOwner::Dmz,
            _ => NatRuleOwner::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, LdCreate, LdUpdate, LdView)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StaticNatMappingV4Config {
    #[serde(default = "gen_database_uuid")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub id: Uuid,
    pub name: Option<String>,
    pub enable: bool,
    pub remark: String,
    /// Reference key into `wan_links`; `None` = unbound.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = true, value_type = Option<String>))]
    pub wan_link_id: Option<Uuid>,
    /// Net-iface name mirror, re-derived from `wan_link_id` on every save.
    /// CLEAN when 1.0.0 (dropped with the legacy name-keyed format).
    #[ld(internal)]
    pub wan_iface_name: Option<String>,
    pub mapping_pair_ports: Vec<StaticMapPair>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub lan_target: Option<StaticNatV4Target>,
    pub l4_protocols: Vec<u8>,
    /// Optional WAN source restriction for this forwarding rule.
    /// Empty/`None` = accept any source. Format: IPv4 CIDR, e.g. `198.51.100.0/24`.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = true))]
    pub source_cidr: Option<String>,
    /// Server-only: set by the service that created the rule, never by the API.
    #[serde(default)]
    #[ld(internal)]
    pub owner: NatRuleOwner,
    /// 全端口转发（一键 DMZ）：把 WAN 上所有未被显式规则占用的端口转到
    /// `lan_target`。只有 `owner = dmz` 的行会带这个标记，且最多一条。
    #[serde(default)]
    #[ld(internal)]
    pub full_port: bool,
    #[serde(default = "get_f64_timestamp")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub update_at: f64,
}

impl crate::database::validator::ValidatableConfig for StaticNatMappingV4Config {
    fn validate(&self) -> Result<(), ServiceConfigError> {
        if self.full_port {
            // 全端口规则的语义就是「端口全给这台机器」，所以不能带端口对，
            // 也不能指向 Local/Device：DMZ 只允许单目标，且必须是明确的地址。
            if !self.mapping_pair_ports.is_empty() {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: "a full-port (DMZ) rule must not carry mapping_pair_ports".to_string(),
                });
            }
            match self.lan_target.as_ref() {
                Some(StaticNatV4Target::Address { ipv4 }) if !ipv4.is_unspecified() => {}
                _ => {
                    return Err(ServiceConfigError::InvalidConfig {
                        reason: "a full-port (DMZ) rule needs exactly one explicit IPv4 target"
                            .to_string(),
                    });
                }
            }
            if self.l4_protocols.is_empty() {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: "a full-port (DMZ) rule needs at least one L4 protocol".to_string(),
                });
            }
        }
        if self.enable && self.mapping_pair_ports.is_empty() && !self.full_port {
            return Err(ServiceConfigError::InvalidConfig {
                reason: "mapping_pair_ports must not be empty when enabled".to_string(),
            });
        }

        if self.enable {
            match self.lan_target.as_ref() {
                None => {
                    return Err(ServiceConfigError::InvalidConfig {
                        reason: "enabled static NAT mapping must define a LAN target".to_string(),
                    });
                }
                Some(StaticNatV4Target::Device { device_id }) if device_id.is_nil() => {
                    return Err(ServiceConfigError::InvalidConfig {
                        reason: "device target must select a valid enrolled device".to_string(),
                    });
                }
                _ => {}
            }
        }

        for (i, pair) in self.mapping_pair_ports.iter().enumerate() {
            if pair.wan_port == 0 {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: format!("mapping_pair_ports[{i}].wan_port must not be 0"),
                });
            }
            if pair.lan_port == 0 {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: format!("mapping_pair_ports[{i}].lan_port must not be 0"),
                });
            }
            if self.mapping_pair_ports[..i].iter().any(|prev| prev.wan_port == pair.wan_port) {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: format!(
                        "mapping_pair_ports[{i}].wan_port {} is duplicated",
                        pair.wan_port
                    ),
                });
            }
        }

        for (i, &proto) in self.l4_protocols.iter().enumerate() {
            if proto != 6 && proto != 17 {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: format!("l4_protocols[{i}] ({proto}) must be 6 (TCP) or 17 (UDP)"),
                });
            }
        }

        if let Some(raw) = self.source_cidr.as_deref()
            && !raw.trim().is_empty()
            && parse_ipv4_cidr(raw).is_none()
        {
            return Err(ServiceConfigError::InvalidConfig {
                reason: format!("source_cidr '{raw}' must be an IPv4 CIDR such as 198.51.100.0/24"),
            });
        }

        Ok(())
    }
}

/// Parse `a.b.c.d/prefix` into the network address and prefix length.
/// `None` also covers malformed input; callers validate before using it.
pub fn parse_ipv4_cidr(raw: &str) -> Option<(Ipv4Addr, u8)> {
    let raw = raw.trim();
    let (ip, prefix) = raw.split_once('/').unwrap_or((raw, "32"));
    let ip: Ipv4Addr = ip.parse().ok()?;
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    Some((ip, prefix))
}

impl StaticNatMappingV4Config {
    pub fn validate_no_dynamic_port_overlap(
        &self,
        nat_config: &NatConfig,
    ) -> Result<(), ServiceConfigError> {
        if !self.enable || self.mapping_pair_ports.is_empty() || self.l4_protocols.is_empty() {
            return Ok(());
        }
        for proto in &self.l4_protocols {
            let range = match *proto {
                6 => &nat_config.tcp_range,
                17 => &nat_config.udp_range,
                _ => continue,
            };
            for pair in &self.mapping_pair_ports {
                if pair.wan_port >= range.start && pair.wan_port <= range.end {
                    return Err(ServiceConfigError::InvalidConfig {
                        reason: format!(
                            "wan_port {} ({}) overlaps the NAT dynamic port range {}..={}",
                            pair.wan_port,
                            if *proto == 6 { "TCP" } else { "UDP" },
                            range.start,
                            range.end
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

impl LandscapeDBStore<Uuid> for StaticNatMappingV4Config {
    fn get_id(&self) -> Uuid {
        self.id
    }
    fn get_update_at(&self) -> f64 {
        self.update_at
    }
    fn set_update_at(&mut self, ts: f64) {
        self.update_at = ts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::validator::ValidatableConfig as _;

    fn base_config() -> StaticNatMappingV4Config {
        StaticNatMappingV4Config {
            id: Uuid::nil(),
            name: None,
            enable: true,
            remark: String::new(),
            wan_link_id: None,
            wan_iface_name: Some("eth0".to_string()),
            mapping_pair_ports: vec![StaticMapPair { wan_port: 22, lan_port: 22 }],
            lan_target: Some(StaticNatV4Target::Local),
            l4_protocols: vec![6],
            source_cidr: None,
            owner: NatRuleOwner::Manual,
            full_port: false,
            update_at: 0.0,
        }
    }

    #[test]
    fn duplicate_wan_port_within_a_mapping_is_rejected() {
        let mut config = base_config();
        config.mapping_pair_ports.push(StaticMapPair { wan_port: 22, lan_port: 8080 });

        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("is duplicated"));
    }

    #[test]
    fn repeated_lan_port_across_pairs_is_allowed() {
        let mut config = base_config();
        config.mapping_pair_ports.push(StaticMapPair { wan_port: 8080, lan_port: 22 });

        assert!(config.validate().is_ok());
    }

    #[test]
    fn same_wan_port_across_mappings_is_out_of_scope() {
        let mut config = base_config();
        config.mapping_pair_ports = vec![
            StaticMapPair { wan_port: 22, lan_port: 22 },
            StaticMapPair { wan_port: 6443, lan_port: 16443 },
        ];

        assert!(config.validate().is_ok());
    }

    #[test]
    fn wan_port_inside_nat_dynamic_range_is_rejected() {
        let mut config = base_config();
        config.mapping_pair_ports = vec![StaticMapPair { wan_port: 40000, lan_port: 22 }];

        let err = config.validate_no_dynamic_port_overlap(&NatConfig::default()).unwrap_err();
        assert!(err.to_string().contains("overlaps the NAT dynamic port range"));
    }

    #[test]
    fn wan_port_below_dynamic_range_is_allowed() {
        let config = base_config();

        assert!(config.validate_no_dynamic_port_overlap(&NatConfig::default()).is_ok());
    }

    #[test]
    fn dynamic_range_check_is_protocol_aware() {
        let mut config = base_config();
        config.l4_protocols = vec![17];
        config.mapping_pair_ports = vec![StaticMapPair { wan_port: 40000, lan_port: 22 }];

        let nat_config = NatConfig {
            tcp_range: 60000..65535,
            udp_range: 32768..65535,
            ..Default::default()
        };

        assert!(config.validate_no_dynamic_port_overlap(&nat_config).is_err());

        let nat_config = NatConfig {
            tcp_range: 32768..65535,
            udp_range: 40000..65535,
            ..Default::default()
        };
        config.mapping_pair_ports = vec![StaticMapPair { wan_port: 33000, lan_port: 22 }];

        assert!(config.validate_no_dynamic_port_overlap(&nat_config).is_ok());
    }

    #[test]
    fn invalid_source_cidr_is_rejected() {
        let mut config = base_config();
        config.source_cidr = Some("198.51.100.0/33".to_string());

        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("source_cidr"));
    }

    #[test]
    fn valid_source_cidr_is_accepted() {
        let mut config = base_config();
        config.source_cidr = Some("198.51.100.0/24".to_string());

        assert!(config.validate().is_ok());
        assert_eq!(parse_ipv4_cidr("198.51.100.0/24"), Some(("198.51.100.0".parse().unwrap(), 24)));
    }

    #[test]
    fn dynamic_range_check_skips_disabled_mappings() {
        let mut config = base_config();
        config.enable = false;
        config.mapping_pair_ports = vec![StaticMapPair { wan_port: 40000, lan_port: 22 }];

        assert!(config.validate_no_dynamic_port_overlap(&NatConfig::default()).is_ok());
    }

    #[test]
    fn legacy_row_without_owner_is_read_as_manual() {
        // Rows written before the `owner` column existed must not become
        // invisible to the port-forwarding page.
        let raw = r#"{
            "name": null,
            "enable": true,
            "remark": "",
            "mapping_pair_ports": [{"wan_port": 8080, "lan_port": 80}],
            "l4_protocols": [6],
            "update_at": 0.0
        }"#;

        let config: StaticNatMappingV4Config = serde_json::from_str(raw).unwrap();

        assert_eq!(config.owner, NatRuleOwner::Manual);
    }

    #[test]
    fn owner_serializes_as_a_stable_tag() {
        let mut config = base_config();
        config.owner = NatRuleOwner::Upnp;

        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["owner"], serde_json::json!("upnp"));
        assert_eq!(NatRuleOwner::from_stored("upnp"), NatRuleOwner::Upnp);
        assert_eq!(NatRuleOwner::from_stored("dmz"), NatRuleOwner::Dmz);
        // An owner written by a newer build degrades to manual instead of
        // wiping the rule out of every list.
        assert_eq!(NatRuleOwner::from_stored("future"), NatRuleOwner::Manual);
    }
}
