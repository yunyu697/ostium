use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use landscape_common::api_response::LandscapeApiResp as CommonLandscapeApiResp;
use landscape_common::cert::CertError;
use landscape_common::config::InitConfigError;
use landscape_common::config_service::enrolled_device::EnrolledDeviceError;
use landscape_common::config_service::geo::GeoError;
use landscape_common::config_service::iface::IfaceError;
use landscape_common::config_service::static_nat::error::StaticNatError;
use landscape_common::ddns::DdnsError;
use landscape_common::dns::error::DnsServiceError;
use landscape_common::dns::provider_profile::DnsProviderProfileError;
use landscape_common::dns::redirect::DnsRedirectError;
use landscape_common::dns::rule::DnsRuleError;
use landscape_common::dns::upstream::DnsUpstreamError;
use landscape_common::error::LdApiErrorInfo;
use landscape_common::flow::FlowRuleError;
use landscape_common::flow::ip_mark::DstIpRuleError;
use landscape_common::lan_service::lan_dhcpv4::DhcpError;
use landscape_common::lan_service::lan_ipv6::LanIPv6Error;
use landscape_common::service::ServiceConfigError;
use landscape_common::sys_config::{ConfigUpdateError, LanHostnameError};
use landscape_common::sys_service::gateway::GatewayError;
use landscape_common::sys_service::time_sync::TimeSyncError;
use landscape_common::wan_service::firewall::FirewallError;
use landscape_common::wan_service::nat::error::NatServiceError;

use crate::api::LandscapeApiResp;
use crate::auth::error::AuthError;
use crate::docker::error::DockerError;
use landscape_common::database::error::DbError;

#[derive(thiserror::Error, Debug)]
pub enum LandscapeApiError {
    #[error(transparent)]
    ConfigUpdate(#[from] ConfigUpdateError),
    // Domain errors — each carries its own error_id and HTTP status
    #[error(transparent)]
    Cert(#[from] CertError),
    #[error(transparent)]
    DnsRule(#[from] DnsRuleError),
    #[error(transparent)]
    DnsCheck(#[from] DnsServiceError),
    #[error(transparent)]
    DnsUpstream(#[from] DnsUpstreamError),
    #[error(transparent)]
    DnsRedirect(#[from] DnsRedirectError),
    #[error(transparent)]
    DnsProviderProfile(#[from] DnsProviderProfileError),
    #[error(transparent)]
    Ddns(#[from] DdnsError),
    #[error(transparent)]
    FlowRule(#[from] FlowRuleError),
    #[error(transparent)]
    Firewall(#[from] FirewallError),
    #[error(transparent)]
    Dhcp(#[from] DhcpError),
    #[error(transparent)]
    LanIPv6(#[from] LanIPv6Error),
    #[error(transparent)]
    Geo(#[from] GeoError),
    #[error(transparent)]
    StaticNat(#[from] StaticNatError),
    #[error(transparent)]
    NatService(#[from] NatServiceError),
    #[error(transparent)]
    DstIpRule(#[from] DstIpRuleError),
    #[error(transparent)]
    EnrolledDevice(#[from] EnrolledDeviceError),
    #[error(transparent)]
    Iface(#[from] IfaceError),
    #[error(transparent)]
    ServiceConfig(#[from] ServiceConfigError),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Docker(#[from] DockerError),
    #[error(transparent)]
    Gateway(#[from] GatewayError),
    #[error(transparent)]
    LanHostname(#[from] LanHostnameError),
    #[error(transparent)]
    TimeSync(#[from] TimeSyncError),
    #[error(transparent)]
    InitConfig(#[from] InitConfigError),
    #[error(transparent)]
    Database(#[from] DbError),

    #[error("interface {iface_name} is managed by app wiring")]
    AppWiringReadonly { iface_name: String },
    #[error("app wiring store unavailable: {0}")]
    AppWiringStore(String),
    /// 改区会让当前面板会话立刻断掉：判据来自内核地址前缀，不来自前端自报。
    #[error("interface {iface_name} carries the current panel session from {peer}")]
    IfaceZoneChangeWouldLockout { iface_name: String, peer: String },
    /// 停用 / 删除 / 换上级同样可能切断当前会话：服务端一律拒绝，不能靠前端自觉。
    #[error("interface {iface_name} carries the current panel session from {peer}")]
    IfaceChangeWouldLockout { iface_name: String, peer: String },
    #[error("management access whitelist invalid: {0}")]
    ManagementAccessValidation(String),
    #[error("management access change would lock out the current source: {0}")]
    ManagementAccessConflict(String),
    #[error("management access enforcement failed: {0}")]
    ManagementAccessApply(String),
    #[error("panel access ports invalid: {0}")]
    WebAccessValidation(String),
    #[error("port probe failed: {0}")]
    PortProbe(String),
    #[error("update failed: {0}")]
    Update(String),
    #[error("update conflict: {0}")]
    UpdateConflict(String),
    #[error("update unsupported: {0}")]
    UpdateUnsupported(String),
    #[error("sqm failed: {0}")]
    Sqm(String),
    #[error("sqm conflict: {0}")]
    SqmConflict(String),
    #[error("wol failed: {0}")]
    Wol(String),
    #[error("wol conflict: {0}")]
    WolConflict(String),
    #[error("wol not found: {0}")]
    WolNotFound(String),
    #[error("guest network failed: {0}")]
    Guest(String),
    #[error("guest network conflict: {0}")]
    GuestConflict(String),
    #[error("guest network not found: {0}")]
    GuestNotFound(String),
    #[error("wan quality invalid: {0}")]
    WanQuality(String),
    #[error("wan quality apply failed: {0}")]
    WanQualityApply(String),
    #[error("wan quality target not found: {0}")]
    WanQualityNotFound(String),
    #[error("wan failover invalid: {0}")]
    WanFailover(String),
    #[error("wan failover apply failed: {0}")]
    WanFailoverApply(String),
    #[error("power health invalid: {0}")]
    PowerHealth(String),
    #[error("power health apply failed: {0}")]
    PowerHealthApply(String),
    #[error("observability invalid: {0}")]
    Observability(String),
    #[error("observability apply failed: {0}")]
    ObservabilityApply(String),
    #[error("speedtest failed: {0}")]
    Speedtest(String),
    #[error("speedtest conflict: {0}")]
    SpeedtestConflict(String),
    #[error("wireguard failed: {0}")]
    WireGuard(String),
    #[error("wireguard conflict: {0}")]
    WireGuardConflict(String),
    #[error("wireguard not found: {0}")]
    WireGuardNotFound(String),
    #[error("frp failed: {0}")]
    Frp(String),
    #[error("capture failed: {0}")]
    Capture(String),
    #[error("adguard failed: {0}")]
    Adguard(String),
    #[error("mosquitto failed: {0}")]
    Mosquitto(String),
    #[error("fail2ban failed: {0}")]
    Fail2ban(String),
    #[error("config revision invalid: {0}")]
    ConfigRevisionInvalid(String),
    #[error("config revision not found: {0}")]
    ConfigRevisionNotFound(String),
    #[error("safe mode failed: {0}")]
    SafeMode(String),
    #[error("safe mode conflict: {0}")]
    SafeModeConflict(String),
    #[error("alert failed: {0}")]
    Alert(String),
    #[error("alert not found: {0}")]
    AlertNotFound(String),
    #[error("upnp failed: {0}")]
    Upnp(String),
    #[error("device guard conflict: {0}")]
    DeviceGuardConflict(String),
    #[error("device guard apply failed: {0}")]
    DeviceGuardApply(String),
    #[error("device guard target not found: {0}")]
    DeviceGuardNotFound(String),
    #[error("peer claim invalid: {0}")]
    PeerClaimInvalid(String),
    #[error("peer claim conflict: {0}")]
    PeerClaimConflict(String),
    #[error("peer claim not found: {0}")]
    PeerClaimNotFound(String),
    #[error("peer claim store failed: {0}")]
    PeerClaimStore(String),
    #[error("mdns reflect invalid: {0}")]
    MdnsReflectInvalid(String),
    #[error("mdns reflect store failed: {0}")]
    MdnsReflectStore(String),
    #[error("bonding invalid: {0}")]
    BondingInvalid(String),
    #[error("bonding conflict: {0}")]
    BondingConflict(String),
    #[error("bonding apply failed: {0}")]
    BondingApplyFailed(String),
    #[error("bonding store failed: {0}")]
    BondingStore(String),
    #[error("ha invalid: {0}")]
    HaInvalid(String),
    #[error("ha conflict: {0}")]
    HaConflict(String),
    #[error("ha apply failed: {0}")]
    HaApplyFailed(String),
    #[error("ha store failed: {0}")]
    HaStore(String),

    // Generic errors
    #[error("Invalid JSON: {0}")]
    JsonError(#[from] serde_json::Error),
    #[error("Invalid request body: {0}")]
    JsonRejection(JsonRejection),
    /// 路径参数解析失败。框架原文只进日志，不透给客户端。
    #[error("Invalid path parameters")]
    PathRejection(PathRejection),
    /// 查询参数解析失败。与路径参数同理：只给领域码与可读话术，不透框架原文。
    #[error("Invalid query parameters")]
    QueryRejection(QueryRejection),
}

impl LandscapeApiError {
    pub fn error_id(&self) -> &str {
        match self {
            Self::Cert(e) => e.error_id(),
            Self::DnsRule(e) => e.error_id(),
            Self::DnsCheck(e) => e.error_id(),
            Self::DnsUpstream(e) => e.error_id(),
            Self::DnsRedirect(e) => e.error_id(),
            Self::DnsProviderProfile(e) => e.error_id(),
            Self::Ddns(e) => e.error_id(),
            Self::FlowRule(e) => e.error_id(),
            Self::Firewall(e) => e.error_id(),
            Self::Dhcp(e) => e.error_id(),
            Self::LanIPv6(e) => e.error_id(),
            Self::Geo(e) => e.error_id(),
            Self::StaticNat(e) => e.error_id(),
            Self::NatService(e) => e.error_id(),
            Self::DstIpRule(e) => e.error_id(),
            Self::EnrolledDevice(e) => e.error_id(),
            Self::Iface(e) => e.error_id(),
            Self::ServiceConfig(e) => e.error_id(),
            Self::Auth(e) => e.error_id(),
            Self::Docker(e) => e.error_id(),
            Self::Gateway(e) => e.error_id(),
            Self::LanHostname(e) => e.error_id(),
            Self::TimeSync(e) => e.error_id(),
            Self::ConfigUpdate(e) => e.error_id(),
            Self::InitConfig(e) => e.error_id(),
            Self::Database(e) => e.error_id(),
            Self::AppWiringReadonly { .. } => "wiring.interface_readonly",
            Self::AppWiringStore(_) => "wiring.store_unavailable",
            Self::IfaceZoneChangeWouldLockout { .. } => "iface.zone_change_would_lockout",
            Self::IfaceChangeWouldLockout { .. } => "iface.change_would_lockout",
            Self::ManagementAccessValidation(_) => "management_access.invalid",
            Self::ManagementAccessConflict(_) => "management_access.would_lock_out",
            Self::ManagementAccessApply(_) => "management_access.apply_failed",
            Self::WebAccessValidation(_) => "web_access.invalid",
            Self::PortProbe(_) => "ports.probe_failed",
            Self::Update(_) => "update.failed",
            Self::UpdateConflict(_) => "update.conflict",
            Self::UpdateUnsupported(_) => "update.unsupported",
            Self::Sqm(_) => "sqm.failed",
            Self::SqmConflict(_) => "sqm.conflict",
            Self::Wol(_) => "wol.failed",
            Self::WolConflict(_) => "wol.conflict",
            Self::WolNotFound(_) => "wol.not_found",
            Self::Guest(_) => "guest_network.failed",
            Self::GuestConflict(_) => "guest_network.conflict",
            Self::GuestNotFound(_) => "guest_network.not_found",
            Self::WanQuality(_) => "wan_quality.invalid",
            Self::WanQualityApply(_) => "wan_quality.apply_failed",
            Self::WanQualityNotFound(_) => "wan_quality.not_found",
            Self::WanFailover(_) => "wan_failover.invalid",
            Self::WanFailoverApply(_) => "wan_failover.apply_failed",
            Self::PowerHealth(_) => "power_health.invalid",
            Self::PowerHealthApply(_) => "power_health.apply_failed",
            Self::Observability(_) => "observability.invalid",
            Self::ObservabilityApply(_) => "observability.apply_failed",
            Self::Speedtest(_) => "speedtest.failed",
            Self::SpeedtestConflict(_) => "speedtest.conflict",
            Self::WireGuard(_) => "wireguard.failed",
            Self::WireGuardConflict(_) => "wireguard.conflict",
            Self::WireGuardNotFound(_) => "wireguard.not_found",
            Self::Frp(_) => "frp.failed",
            Self::Capture(_) => "capture.failed",
            Self::Adguard(_) => "adguard.failed",
            Self::Mosquitto(_) => "mosquitto.failed",
            Self::Fail2ban(_) => "fail2ban.failed",
            Self::ConfigRevisionInvalid(_) => "config_revision.invalid",
            Self::ConfigRevisionNotFound(_) => "config_revision.not_found",
            Self::SafeMode(_) => "safe_mode.failed",
            Self::SafeModeConflict(_) => "safe_mode.conflict",
            Self::Alert(_) => "alert.failed",
            Self::AlertNotFound(_) => "alert.not_found",
            Self::Upnp(_) => "upnp.failed",
            Self::DeviceGuardConflict(_) => "device_guard.conflict",
            Self::DeviceGuardApply(_) => "device_guard.apply_failed",
            Self::DeviceGuardNotFound(_) => "device_guard.not_found",
            Self::PeerClaimInvalid(_) => "lldp_claim.invalid",
            Self::PeerClaimConflict(_) => "lldp_claim.conflict",
            Self::PeerClaimNotFound(_) => "lldp_claim.not_found",
            Self::PeerClaimStore(_) => "lldp_claim.store_failed",
            Self::MdnsReflectInvalid(_) => "mdns_reflect.invalid",
            Self::MdnsReflectStore(_) => "mdns_reflect.store_failed",
            Self::BondingInvalid(_) => "bonding.invalid",
            Self::BondingConflict(_) => "bonding.conflict",
            Self::BondingApplyFailed(_) => "bonding.apply_failed",
            Self::BondingStore(_) => "bonding.store_failed",
            Self::HaInvalid(_) => "ha.invalid",
            Self::HaConflict(_) => "ha.conflict",
            Self::HaApplyFailed(_) => "ha.apply_failed",
            Self::HaStore(_) => "ha.store_failed",
            Self::JsonError(_) => "request.invalid_json",
            Self::JsonRejection(_) => "request.invalid_body",
            Self::PathRejection(_) => "request.invalid_path",
            Self::QueryRejection(_) => "request.invalid_query",
        }
    }

    pub fn http_status(&self) -> StatusCode {
        match self {
            Self::Cert(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DnsRule(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DnsCheck(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DnsUpstream(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DnsRedirect(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DnsProviderProfile(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Ddns(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::FlowRule(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Firewall(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Dhcp(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::LanIPv6(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Geo(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::StaticNat(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::NatService(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::DstIpRule(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::EnrolledDevice(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Iface(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::ServiceConfig(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Auth(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Docker(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Gateway(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::LanHostname(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::TimeSync(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::ConfigUpdate(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::InitConfig(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::Database(e) => StatusCode::from_u16(e.http_status_code()).unwrap(),
            Self::AppWiringReadonly { .. } => StatusCode::CONFLICT,
            Self::AppWiringStore(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::IfaceZoneChangeWouldLockout { .. } => StatusCode::CONFLICT,
            Self::IfaceChangeWouldLockout { .. } => StatusCode::CONFLICT,
            Self::ManagementAccessValidation(_) => StatusCode::BAD_REQUEST,
            Self::ManagementAccessConflict(_) => StatusCode::CONFLICT,
            Self::ManagementAccessApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::WebAccessValidation(_) => StatusCode::BAD_REQUEST,
            Self::PortProbe(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Update(_) => StatusCode::BAD_REQUEST,
            Self::UpdateConflict(_) => StatusCode::CONFLICT,
            Self::UpdateUnsupported(_) => StatusCode::NOT_IMPLEMENTED,
            Self::Sqm(_) => StatusCode::BAD_REQUEST,
            Self::SqmConflict(_) => StatusCode::CONFLICT,
            Self::Wol(_) => StatusCode::BAD_REQUEST,
            Self::WolConflict(_) => StatusCode::CONFLICT,
            Self::WolNotFound(_) => StatusCode::NOT_FOUND,
            Self::Guest(_) => StatusCode::BAD_REQUEST,
            Self::GuestConflict(_) => StatusCode::CONFLICT,
            Self::GuestNotFound(_) => StatusCode::NOT_FOUND,
            Self::WanQuality(_) => StatusCode::BAD_REQUEST,
            Self::WanQualityApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::WanQualityNotFound(_) => StatusCode::NOT_FOUND,
            Self::WanFailover(_) => StatusCode::BAD_REQUEST,
            Self::WanFailoverApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::PowerHealth(_) => StatusCode::BAD_REQUEST,
            Self::PowerHealthApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Observability(_) => StatusCode::BAD_REQUEST,
            Self::ObservabilityApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Speedtest(_) => StatusCode::BAD_REQUEST,
            Self::SpeedtestConflict(_) => StatusCode::CONFLICT,
            Self::WireGuard(_) => StatusCode::BAD_REQUEST,
            Self::WireGuardConflict(_) => StatusCode::CONFLICT,
            Self::WireGuardNotFound(_) => StatusCode::NOT_FOUND,
            Self::Frp(_) => StatusCode::BAD_REQUEST,
            Self::Capture(_) => StatusCode::BAD_REQUEST,
            Self::Adguard(_) => StatusCode::BAD_REQUEST,
            Self::Mosquitto(_) => StatusCode::BAD_REQUEST,
            Self::Fail2ban(_) => StatusCode::BAD_REQUEST,
            Self::ConfigRevisionInvalid(_) => StatusCode::BAD_REQUEST,
            Self::ConfigRevisionNotFound(_) => StatusCode::NOT_FOUND,
            Self::SafeMode(_) => StatusCode::BAD_REQUEST,
            Self::SafeModeConflict(_) => StatusCode::CONFLICT,
            Self::Alert(_) => StatusCode::BAD_REQUEST,
            Self::AlertNotFound(_) => StatusCode::NOT_FOUND,
            Self::Upnp(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::DeviceGuardConflict(_) => StatusCode::CONFLICT,
            Self::DeviceGuardApply(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::DeviceGuardNotFound(_) => StatusCode::NOT_FOUND,
            Self::PeerClaimInvalid(_) => StatusCode::BAD_REQUEST,
            Self::PeerClaimConflict(_) => StatusCode::CONFLICT,
            Self::PeerClaimNotFound(_) => StatusCode::NOT_FOUND,
            Self::PeerClaimStore(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::MdnsReflectInvalid(_) => StatusCode::BAD_REQUEST,
            Self::MdnsReflectStore(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::BondingInvalid(_) => StatusCode::BAD_REQUEST,
            Self::BondingConflict(_) => StatusCode::CONFLICT,
            Self::BondingApplyFailed(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::BondingStore(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::HaInvalid(_) => StatusCode::BAD_REQUEST,
            Self::HaConflict(_) => StatusCode::CONFLICT,
            Self::HaApplyFailed(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::HaStore(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::JsonError(_) => StatusCode::BAD_REQUEST,
            Self::JsonRejection(r) => r.status(),
            Self::PathRejection(_) => StatusCode::BAD_REQUEST,
            Self::QueryRejection(_) => StatusCode::BAD_REQUEST,
        }
    }

    pub fn error_args(&self) -> serde_json::Value {
        match self {
            Self::Cert(e) => e.error_args(),
            Self::DnsRule(e) => e.error_args(),
            Self::DnsCheck(e) => e.error_args(),
            Self::DnsUpstream(e) => e.error_args(),
            Self::DnsRedirect(e) => e.error_args(),
            Self::DnsProviderProfile(e) => e.error_args(),
            Self::Ddns(e) => e.error_args(),
            Self::FlowRule(e) => e.error_args(),
            Self::Firewall(e) => e.error_args(),
            Self::Dhcp(e) => e.error_args(),
            Self::LanIPv6(e) => e.error_args(),
            Self::Geo(e) => e.error_args(),
            Self::StaticNat(e) => e.error_args(),
            Self::NatService(e) => e.error_args(),
            Self::DstIpRule(e) => e.error_args(),
            Self::EnrolledDevice(e) => e.error_args(),
            Self::Iface(e) => e.error_args(),
            Self::ServiceConfig(e) => e.error_args(),
            Self::Auth(e) => e.error_args(),
            Self::Docker(e) => e.error_args(),
            Self::Gateway(e) => e.error_args(),
            Self::LanHostname(e) => e.error_args(),
            Self::TimeSync(e) => e.error_args(),
            Self::ConfigUpdate(e) => e.error_args(),
            Self::InitConfig(e) => e.error_args(),
            Self::Database(e) => e.error_args(),
            Self::AppWiringReadonly { iface_name } => {
                serde_json::json!({ "iface_name": iface_name })
            }
            Self::AppWiringStore(_) => serde_json::json!({}),
            Self::IfaceZoneChangeWouldLockout { iface_name, peer }
            | Self::IfaceChangeWouldLockout { iface_name, peer } => {
                serde_json::json!({ "iface_name": iface_name, "source": peer })
            }
            Self::ManagementAccessValidation(_)
            | Self::ManagementAccessConflict(_)
            | Self::ManagementAccessApply(_) => serde_json::json!({}),
            Self::WebAccessValidation(_) | Self::PortProbe(_) => serde_json::json!({}),
            Self::Update(_) | Self::UpdateConflict(_) | Self::UpdateUnsupported(_) => {
                serde_json::json!({})
            }
            Self::Sqm(_) | Self::SqmConflict(_) => serde_json::json!({}),
            Self::Wol(_) | Self::WolConflict(_) | Self::WolNotFound(_) => serde_json::json!({}),
            Self::Guest(_)
            | Self::GuestConflict(_)
            | Self::GuestNotFound(_)
            | Self::WanQuality(_)
            | Self::WanQualityApply(_)
            | Self::WanQualityNotFound(_)
            | Self::WanFailover(_)
            | Self::WanFailoverApply(_)
            | Self::PowerHealth(_)
            | Self::PowerHealthApply(_)
            | Self::Observability(_)
            | Self::ObservabilityApply(_) => {
                serde_json::json!({})
            }
            Self::Speedtest(_) | Self::SpeedtestConflict(_) => serde_json::json!({}),
            Self::WireGuard(_) | Self::WireGuardConflict(_) | Self::WireGuardNotFound(_) => {
                serde_json::json!({})
            }
            Self::Frp(_) => serde_json::json!({}),
            Self::Capture(_) => serde_json::json!({}),
            Self::Adguard(_) => serde_json::json!({}),
            Self::Mosquitto(_) => serde_json::json!({}),
            Self::Fail2ban(_) => serde_json::json!({}),
            Self::ConfigRevisionInvalid(_) | Self::ConfigRevisionNotFound(_) => {
                serde_json::json!({})
            }
            Self::SafeMode(_) | Self::SafeModeConflict(_) => serde_json::json!({}),
            Self::PeerClaimInvalid(_)
            | Self::PeerClaimConflict(_)
            | Self::PeerClaimNotFound(_)
            | Self::PeerClaimStore(_) => serde_json::json!({}),
            Self::MdnsReflectInvalid(_) | Self::MdnsReflectStore(_) => serde_json::json!({}),
            Self::BondingInvalid(_)
            | Self::BondingConflict(_)
            | Self::BondingApplyFailed(_)
            | Self::BondingStore(_) => serde_json::json!({}),
            Self::HaInvalid(_)
            | Self::HaConflict(_)
            | Self::HaApplyFailed(_)
            | Self::HaStore(_) => serde_json::json!({}),
            Self::Alert(_) | Self::AlertNotFound(_) => serde_json::json!({}),
            Self::Upnp(_) => serde_json::json!({}),
            Self::DeviceGuardConflict(_)
            | Self::DeviceGuardApply(_)
            | Self::DeviceGuardNotFound(_) => serde_json::json!({}),
            Self::JsonError(_) | Self::JsonRejection(_) => {
                serde_json::json!({})
            }
            Self::PathRejection(_) => serde_json::json!({}),
            Self::QueryRejection(_) => serde_json::json!({}),
        }
    }

    /// Public-safe message: database errors only get a generic hint, full details go to logs.
    /// Domain errors forward to their own `to_public_message` so transparently-wrapped
    /// `DbError`s keep their redaction (e.g. nested `DbError::Database`).
    pub fn to_public_message(&self) -> String {
        match self {
            Self::Cert(e) => e.to_public_message(),
            Self::DnsRule(e) => e.to_public_message(),
            Self::DnsCheck(e) => e.to_public_message(),
            Self::DnsUpstream(e) => e.to_public_message(),
            Self::DnsRedirect(e) => e.to_public_message(),
            Self::DnsProviderProfile(e) => e.to_public_message(),
            Self::Ddns(e) => e.to_public_message(),
            Self::FlowRule(e) => e.to_public_message(),
            Self::Firewall(e) => e.to_public_message(),
            Self::Dhcp(e) => e.to_public_message(),
            Self::LanIPv6(e) => e.to_public_message(),
            Self::Geo(e) => e.to_public_message(),
            Self::StaticNat(e) => e.to_public_message(),
            Self::NatService(e) => e.to_public_message(),
            Self::DstIpRule(e) => e.to_public_message(),
            Self::EnrolledDevice(e) => e.to_public_message(),
            Self::Iface(e) => e.to_public_message(),
            Self::ServiceConfig(e) => e.to_public_message(),
            Self::Auth(e) => e.to_public_message(),
            Self::Docker(e) => e.to_public_message(),
            Self::Gateway(e) => e.to_public_message(),
            Self::LanHostname(e) => e.to_public_message(),
            Self::TimeSync(e) => e.to_public_message(),
            Self::ConfigUpdate(e) => e.to_public_message(),
            Self::InitConfig(e) => e.to_public_message(),
            Self::Database(e) => e.to_public_message(),
            Self::AppWiringReadonly { iface_name } => {
                format!("接口 {iface_name} 由应用接线托管，不能直接改区域或上级")
            }
            Self::AppWiringStore(_) => "应用接线库尚未初始化".to_string(),
            Self::IfaceZoneChangeWouldLockout { iface_name, peer } => {
                format!("接口 {iface_name} 正承载当前面板连接（{peer}），改区会立刻断线")
            }
            Self::IfaceChangeWouldLockout { iface_name, peer } => {
                format!("接口 {iface_name} 正承载当前面板连接（{peer}），这项改动会立刻断线")
            }
            Self::ManagementAccessValidation(message)
            | Self::ManagementAccessConflict(message)
            | Self::ManagementAccessApply(message) => message.clone(),
            Self::WebAccessValidation(message) | Self::PortProbe(message) => message.clone(),
            Self::Update(message)
            | Self::UpdateConflict(message)
            | Self::UpdateUnsupported(message) => message.clone(),
            Self::Sqm(message) | Self::SqmConflict(message) => message.clone(),
            Self::Wol(message) | Self::WolConflict(message) | Self::WolNotFound(message) => {
                message.clone()
            }
            Self::Guest(message) | Self::GuestConflict(message) | Self::GuestNotFound(message) => {
                message.clone()
            }
            Self::WanQuality(message)
            | Self::WanQualityApply(message)
            | Self::WanQualityNotFound(message) => message.clone(),
            Self::WanFailover(message) | Self::WanFailoverApply(message) => message.clone(),
            Self::PowerHealth(message) | Self::PowerHealthApply(message) => message.clone(),
            Self::Observability(message) | Self::ObservabilityApply(message) => message.clone(),
            Self::Speedtest(message) | Self::SpeedtestConflict(message) => message.clone(),
            Self::WireGuard(message)
            | Self::WireGuardConflict(message)
            | Self::WireGuardNotFound(message) => message.clone(),
            Self::Frp(message) => message.clone(),
            Self::Capture(message) => message.clone(),
            Self::Adguard(message) => message.clone(),
            Self::Mosquitto(message) => message.clone(),
            Self::Fail2ban(message) => message.clone(),
            Self::ConfigRevisionInvalid(message) | Self::ConfigRevisionNotFound(message) => {
                message.clone()
            }
            Self::SafeMode(message) | Self::SafeModeConflict(message) => message.clone(),
            Self::Alert(message) | Self::AlertNotFound(message) | Self::Upnp(message) => {
                message.clone()
            }
            Self::DeviceGuardConflict(message)
            | Self::DeviceGuardApply(message)
            | Self::DeviceGuardNotFound(message) => message.clone(),
            Self::PeerClaimInvalid(message)
            | Self::PeerClaimConflict(message)
            | Self::PeerClaimNotFound(message)
            | Self::PeerClaimStore(message) => message.clone(),
            Self::MdnsReflectInvalid(message) | Self::MdnsReflectStore(message) => message.clone(),
            Self::BondingInvalid(message)
            | Self::BondingConflict(message)
            | Self::BondingApplyFailed(message)
            | Self::BondingStore(message) => message.clone(),
            Self::HaInvalid(message)
            | Self::HaConflict(message)
            | Self::HaApplyFailed(message)
            | Self::HaStore(message) => message.clone(),
            Self::JsonError(_) | Self::JsonRejection(_) => self.to_string(),
            // 路径参数的取值错误属于调用方问题，给一句能照着改的话，别把框架内部措辞透出去。
            Self::PathRejection(rejection) => {
                tracing::debug!("path parameter rejected: {rejection}");
                "请求路径参数格式不正确，请检查取值".to_string()
            }
            // 查询参数同理：`?limit=abc` 这类不该把 `Failed to deserialize query string` 抛给界面。
            Self::QueryRejection(rejection) => {
                tracing::debug!("query parameter rejected: {rejection}");
                "请求查询参数格式不正确，请检查取值".to_string()
            }
        }
    }
}

impl IntoResponse for LandscapeApiError {
    fn into_response(self) -> axum::response::Response {
        let status = self.http_status();
        let args = self.error_args();
        let resp = CommonLandscapeApiResp::<()>::error_with_args(
            self.error_id(),
            self.to_public_message(),
            args,
        );
        (status, Json(resp)).into_response()
    }
}

pub type LandscapeApiResult<T> = Result<LandscapeApiResp<T>, LandscapeApiError>;

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::config_service::static_nat::error::StaticNatError;
    use landscape_common::database::error::DbError;
    use landscape_common::ddns::DdnsError;
    use landscape_common::dns::provider_profile::DnsProviderProfileError;
    use landscape_common::flow::FlowRuleError;
    use landscape_common::lan_service::lan_ipv6::LanIPv6Error;
    use sea_orm::DbErr;

    #[tokio::test]
    async fn unsupported_gateway_preserves_http_error_contract() {
        let error = LandscapeApiError::from(GatewayError::Unsupported);
        assert_eq!(error.error_id(), "gateway.unsupported_target");
        assert_eq!(error.http_status(), StatusCode::NOT_IMPLEMENTED);
        assert_eq!(error.error_args(), serde_json::json!({}));
        assert_eq!(
            error.to_public_message(),
            "gateway is not supported on this target architecture"
        );
        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "data": null,
                "error_id": "gateway.unsupported_target",
                "message": "gateway is not supported on this target architecture",
            })
        );
    }

    #[tokio::test]
    async fn gateway_stop_timeout_preserves_http_error_contract() {
        let error = LandscapeApiError::from(GatewayError::StopTimeout { timeout_ms: 10_000 });
        assert_eq!(error.error_id(), "gateway.stop_timeout");
        assert_eq!(error.http_status(), StatusCode::GATEWAY_TIMEOUT);
        assert_eq!(error.error_args(), serde_json::json!({ "timeout_ms": 10_000 }));

        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "data": null,
                "error_id": "gateway.stop_timeout",
                "message": "Gateway did not stop within 10000ms; the previous server is still retained",
                "args": { "timeout_ms": 10_000 },
            })
        );
    }

    #[tokio::test]
    async fn gateway_stop_failure_preserves_http_error_contract() {
        let error = LandscapeApiError::from(GatewayError::StopFailed {
            reason: "completion channel closed".to_string(),
        });
        assert_eq!(error.error_id(), "gateway.stop_failed");
        assert_eq!(error.http_status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            error.error_args(),
            serde_json::json!({ "reason": "completion channel closed" })
        );

        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "data": null,
                "error_id": "gateway.stop_failed",
                "message": "Failed to stop gateway: completion channel closed",
                "args": { "reason": "completion channel closed" },
            })
        );
    }

    #[tokio::test]
    async fn invalid_stored_gateway_rule_preserves_safe_http_error_contract() {
        let id = landscape_common::config::ConfigId::from_u128(1);
        let reason = "invalid 'upstream' configuration";
        let error = LandscapeApiError::from(GatewayError::InvalidStoredRule {
            id,
            reason: reason.to_string(),
        });
        assert_eq!(error.error_id(), "gateway.invalid_stored_rule");
        assert_eq!(error.http_status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(error.error_args(), serde_json::json!({ "id": id, "reason": reason }));

        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        // Expose the row ID and column diagnostic without any stored JSON payload.
        assert_eq!(
            body,
            serde_json::json!({
                "data": null,
                "error_id": "gateway.invalid_stored_rule",
                "message": format!("Stored gateway rule '{id}' is invalid: {reason}"),
                "args": { "id": id, "reason": reason },
            })
        );
    }

    #[test]
    fn app_wiring_readonly_is_409_and_names_the_iface() {
        let e = LandscapeApiError::AppWiringReadonly { iface_name: "mihomo-tun".to_string() };
        assert_eq!(e.error_id(), "wiring.interface_readonly");
        assert_eq!(e.http_status(), StatusCode::CONFLICT);
        assert_eq!(e.error_args(), serde_json::json!({ "iface_name": "mihomo-tun" }));
        assert_eq!(e.to_public_message(), "接口 mihomo-tun 由应用接线托管，不能直接改区域或上级");
    }

    #[test]
    fn zone_change_lockout_is_409_and_carries_source() {
        let e = LandscapeApiError::IfaceZoneChangeWouldLockout {
            iface_name: "br-lan".to_string(),
            peer: "10.0.0.23".to_string(),
        };
        assert_eq!(e.error_id(), "iface.zone_change_would_lockout");
        assert_eq!(e.http_status(), StatusCode::CONFLICT);
        assert_eq!(
            e.error_args(),
            serde_json::json!({ "iface_name": "br-lan", "source": "10.0.0.23" })
        );
        assert_eq!(
            e.to_public_message(),
            "接口 br-lan 正承载当前面板连接（10.0.0.23），改区会立刻断线"
        );
    }

    #[test]
    fn missing_iface_on_write_is_404_not_silent_success() {
        let e = LandscapeApiError::from(IfaceError::NotFound {
            iface_name: "NoSuchIface0".to_string(),
        });
        assert_eq!(e.error_id(), "iface.not_found");
        assert_eq!(e.http_status(), StatusCode::NOT_FOUND);
        assert_eq!(e.error_args(), serde_json::json!({ "iface_name": "NoSuchIface0" }));
        assert_eq!(e.to_public_message(), "interface 'NoSuchIface0' not found");
    }

    /// R1-F1：设备层属性（wifi 模式 / XPS-RPS）没写进内核时必须返 500 + 具名 id，
    /// 不能再落成 200，也不许只留在日志里。
    #[test]
    fn device_attribute_apply_failure_is_500_and_names_the_attr() {
        let e = LandscapeApiError::from(IfaceError::ApplyFailed {
            iface_name: "wlan0".to_string(),
            attr: "wifi_mode".to_string(),
        });
        assert_eq!(e.error_id(), "iface.apply_failed");
        assert_eq!(e.http_status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            e.error_args(),
            serde_json::json!({ "iface_name": "wlan0", "attr": "wifi_mode" })
        );
        assert_eq!(e.to_public_message(), "failed to apply wifi_mode on interface 'wlan0'");
    }

    #[test]
    fn direct_db_error_conflict_maps_to_409_conflict() {
        let e = LandscapeApiError::Database(DbError::Conflict);
        assert_eq!(e.error_id(), "config.conflict");
        assert_eq!(e.http_status(), StatusCode::CONFLICT);
        assert_eq!(
            e.to_public_message(),
            "Configuration has been modified by others. Please refresh and try again."
        );
    }

    #[test]
    fn nested_db_error_conflict_delegates_id_status_and_message() {
        for e in [
            LandscapeApiError::Ddns(DdnsError::Internal(DbError::Conflict)),
            LandscapeApiError::FlowRule(FlowRuleError::Internal(DbError::Conflict)),
            LandscapeApiError::StaticNat(StaticNatError::Internal(DbError::Conflict)),
            LandscapeApiError::LanIPv6(LanIPv6Error::Internal(DbError::Conflict)),
            LandscapeApiError::DnsProviderProfile(DnsProviderProfileError::Internal(
                DbError::Conflict,
            )),
        ] {
            assert_eq!(e.error_id(), "config.conflict");
            assert_eq!(e.http_status(), StatusCode::CONFLICT);
            assert_eq!(
                e.to_public_message(),
                "Configuration has been modified by others. Please refresh and try again."
            );
        }
    }

    #[test]
    fn nested_db_error_database_is_redacted() {
        let db_err = DbError::Database(DbErr::Custom("secret constraint detail".to_string()));
        let e = LandscapeApiError::Ddns(DdnsError::Internal(db_err));
        assert_eq!(e.error_id(), "database.error");
        assert_eq!(e.http_status(), StatusCode::INTERNAL_SERVER_ERROR);
        let msg = e.to_public_message();
        assert!(!msg.contains("secret"));
        assert_eq!(msg, "Database operation failed, please try again later");
    }

    #[test]
    fn nested_db_error_conflict_response_is_409() {
        let e = LandscapeApiError::Ddns(DdnsError::Internal(DbError::Conflict));
        let resp = e.into_response();
        assert_eq!(resp.status(), StatusCode::CONFLICT);
    }
    #[test]
    fn config_update_errors_preserve_domain_and_storage_metadata() {
        let dns =
            LandscapeApiError::from(ConfigUpdateError::from(DnsServiceError::DohPortConflict {
                port: 53,
            }));
        assert_eq!(dns.error_id(), "dns_service.doh_port_conflict");
        assert_eq!(dns.http_status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(dns.error_args()["port"], 53);
        let metric = LandscapeApiError::from(ConfigUpdateError::from(
            landscape_common::metric::MetricError::InvalidCleanupTimeBudget { value: 61 },
        ));
        assert_eq!(metric.error_id(), "metric.invalid_cleanup_time_budget");
        assert_eq!(metric.http_status(), StatusCode::UNPROCESSABLE_ENTITY);
        let conflict = LandscapeApiError::from(ConfigUpdateError::from(DbError::Conflict));
        assert_eq!(conflict.error_id(), "config.conflict");
        assert_eq!(conflict.http_status(), StatusCode::CONFLICT);
    }
}
