use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::net::MacAddr;

/// Which direction the traced packet travels.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceDirection {
    /// LAN client -> WAN / proxy / local network.
    #[default]
    LanToWan,
    /// WAN client -> forwarded LAN service (static NAT).
    WanToLan,
}

/// A single read-only rule-chain query. At least one source identity and one
/// destination (IP or domain) must be supplied; the handler rejects an empty
/// query instead of guessing.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RuleTraceRequest {
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false, value_type = String))]
    pub src_ipv4: Option<Ipv4Addr>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false, value_type = String))]
    pub src_ipv6: Option<Ipv6Addr>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>))]
    pub src_mac: Option<MacAddr>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false, value_type = String))]
    pub dst_ipv4: Option<Ipv4Addr>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false, value_type = String))]
    pub dst_ipv6: Option<Ipv6Addr>,
    #[serde(default)]
    pub dst_domain: Option<String>,
    #[serde(default)]
    pub dst_port: Option<u16>,
    /// `tcp` / `udp` / `icmp`; only the TCP/UDP values participate in static
    /// NAT matching (6 / 17).
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub direction: RuleTraceDirection,
    /// Optional WAN link pin for inbound queries; a static NAT mapping bound to
    /// another link will not be reported as a hit.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = true))]
    pub wan_link_id: Option<Uuid>,
}

impl RuleTraceRequest {
    pub fn dst_ip(&self) -> Option<IpAddr> {
        match (self.dst_ipv4, self.dst_ipv6) {
            (Some(v4), _) => Some(IpAddr::V4(v4)),
            (None, Some(v6)) => Some(IpAddr::V6(v6)),
            _ => None,
        }
    }
}

/// Ordered stages of the chain. The order is the datapath order, not a UI
/// decoration: a stage before the blocking one still explains why it passed.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceStage {
    Flow,
    Egress,
    Firewall,
    Nat,
    Dns,
    Proxy,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceStatus {
    /// A configured rule or runtime entry matched and produced this stage's
    /// result.
    Matched,
    /// The stage ran and deliberately let the packet continue (no blocking
    /// rule, direct egress, NAT not applicable).
    Passed,
    /// The stage did not run for this direction/input, with a readable reason.
    Skipped,
    /// The stage terminated the packet.
    Blocked,
    /// No rule exists at this stage; the default behavior applies.
    Missing,
    /// Runtime data was unavailable, so the stage could not be proven.
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RuleTraceStageResult {
    pub stage: RuleTraceStage,
    pub status: RuleTraceStatus,
    /// One-line human-readable conclusion for this stage.
    pub summary: String,
    #[serde(default)]
    pub rule_id: Option<Uuid>,
    #[serde(default)]
    pub rule_name: Option<String>,
    /// Free-form facts that the UI can render as `label: value` rows. Values
    /// are strings so no consumer has to re-implement Rust enums.
    #[serde(default)]
    pub details: Vec<RuleTraceDetail>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RuleTraceDetail {
    pub label: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceVerdict {
    /// Packet leaves through a WAN link or an app netns, unmodified.
    Allow,
    /// A rule terminates the packet (blacklist, DROP mark, inbound reject).
    Block,
    /// Packet is handed to a proxy TUN/netns.
    Proxy,
    /// Packet is delivered to the router itself or a LAN target via static NAT.
    Local,
    /// The inputs were insufficient or runtime maps were unavailable.
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RuleTraceFinal {
    pub verdict: RuleTraceVerdict,
    /// Human-readable final conclusion, e.g. "命中 Flow 7 -> mihomo-tun（代理）".
    pub summary: String,
    #[serde(default)]
    pub egress: Option<String>,
    /// The exact stage/rule that terminated the packet, if any.
    #[serde(default)]
    pub blocked_by: Option<String>,
    /// Things that could not be proven from configuration/runtime data, so the
    /// UI never presents a guess as a verdict.
    #[serde(default)]
    pub unknown_reasons: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RuleTraceResponse {
    pub direction: RuleTraceDirection,
    pub stages: Vec<RuleTraceStageResult>,
    pub final_verdict: RuleTraceFinal,
    /// Diagnostics that do not change the verdict: config/runtime mismatches,
    /// ambiguous duplicate entries, geo keys that the offline parser cannot
    /// expand etc.
    #[serde(default)]
    pub hints: Vec<String>,
}
