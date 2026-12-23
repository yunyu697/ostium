//! UPnP 面板接口（Bearer 鉴权，挂在 `/api/v1/upnp`）。
//!
//! 这里的写操作只动「开关、保留端口、删映射」，不提供「手工加映射」——
//! 手工加的映射属于端口转发页，owner 是 manual，两条通道不要混。

use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use landscape_common::config_service::static_nat::config4::{
    NatRuleOwner, StaticNatMappingV4Config,
};

use crate::LandscapeApp;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::service::controller::ConfigStoreController;

use crate::api::{ApiPath, ApiQuery, JsonBody, LandscapeApiResp};
use crate::error::LandscapeApiResult;
use crate::upnp::service::UpnpService;
use crate::upnp::{UpnpConfig, now_secs_f64};

const DEFAULT_AUDIT_LINES: usize = 100;

pub fn get_upnp_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_upnp_status, update_upnp_config))
        .routes(routes!(list_upnp_mappings))
        .routes(routes!(delete_upnp_mapping))
        .routes(routes!(get_upnp_audit))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UpnpMappingView {
    pub rule_id: String,
    pub client_ip: String,
    pub external_port: u16,
    pub internal_port: u16,
    pub protocol: String,
    pub description: String,
    pub lease_secs: u32,
    pub created_at: f64,
    /// `null` = 永久映射。
    pub expires_at: Option<f64>,
    /// 剩余租约秒数；永久映射为 `null`。
    pub remaining_secs: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UpnpStatusView {
    pub enabled: bool,
    pub allow_natpmp: bool,
    pub wan_link_id: Option<String>,
    pub default_lease_secs: u32,
    pub max_lease_secs: u32,
    pub reserved_ports: Vec<u16>,
    /// 当前识别到的 LAN 网段；空表示还没拿到网段，此时任何映射都会被拒。
    pub lan_cidrs: Vec<String>,
    pub mappings: Vec<UpnpMappingView>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpnpConfigUpdate {
    pub enabled: bool,
    #[serde(default)]
    pub allow_natpmp: bool,
    #[serde(default)]
    pub wan_link_id: Option<String>,
    #[serde(default)]
    pub default_lease_secs: Option<u32>,
    #[serde(default)]
    pub max_lease_secs: Option<u32>,
    /// 保留端口白名单；`None` 保留现值（默认 22 / 80 / 443）。
    #[serde(default)]
    pub reserved_ports: Option<Vec<u16>>,
}

#[utoipa::path(
    get,
    path = "/status",
    tag = "UPnP",
    responses((status = 200, description = "Success", body = CommonApiResp<UpnpStatusView>))
)]
async fn get_upnp_status(State(state): State<LandscapeApp>) -> LandscapeApiResult<UpnpStatusView> {
    LandscapeApiResp::success(upnp_status(&state).await)
}

#[utoipa::path(
    put,
    path = "/config",
    tag = "UPnP",
    request_body = UpnpConfigUpdate,
    responses((status = 200, description = "Success", body = CommonApiResp<UpnpStatusView>))
)]
async fn update_upnp_config(
    State(state): State<LandscapeApp>,
    JsonBody(update): JsonBody<UpnpConfigUpdate>,
) -> LandscapeApiResult<UpnpStatusView> {
    let current = state.upnp.config().await;
    let mut config = UpnpConfig {
        enabled: update.enabled,
        allow_natpmp: update.allow_natpmp,
        wan_link_id: update
            .wan_link_id
            .as_deref()
            .and_then(|raw| raw.parse().ok())
            .or(current.wan_link_id),
        default_lease_secs: update.default_lease_secs.unwrap_or(current.default_lease_secs),
        max_lease_secs: update.max_lease_secs.unwrap_or(current.max_lease_secs),
        reserved_ports: current.reserved_ports,
        udn: current.udn,
    };
    if let Some(ports) = update.reserved_ports {
        config.reserved_ports = ports.into_iter().collect();
    }
    state.upnp.set_config(config).await?;
    LandscapeApiResp::success(upnp_status(&state).await)
}

#[utoipa::path(
    get,
    path = "/mappings",
    tag = "UPnP",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<UpnpMappingView>>))
)]
async fn list_upnp_mappings(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<UpnpMappingView>> {
    let now = now_secs_f64();
    let mappings = state
        .upnp
        .mappings()
        .await
        .into_iter()
        .map(|mapping| UpnpMappingView {
            rule_id: mapping.rule_id.to_string(),
            client_ip: mapping.client_ip.to_string(),
            external_port: mapping.external_port,
            internal_port: mapping.internal_port,
            protocol: mapping.protocol.as_str().to_string(),
            description: mapping.description.clone(),
            lease_secs: mapping.lease_secs,
            created_at: mapping.created_at,
            expires_at: mapping.expires_at,
            remaining_secs: mapping.remaining_secs(now),
        })
        .collect();
    LandscapeApiResp::success(mappings)
}

#[utoipa::path(
    delete,
    path = "/mappings/{rule_id}",
    tag = "UPnP",
    params(("rule_id" = String, Path, description = "Static NAT4 rule id backing this mapping")),
    responses(
        (status = 200, description = "Success"),
        (status = 404, description = "Not found")
    )
)]
async fn delete_upnp_mapping(
    State(state): State<LandscapeApp>,
    ApiPath(rule_id): ApiPath<String>,
) -> LandscapeApiResult<()> {
    let rule_id: uuid::Uuid = rule_id
        .parse()
        .map_err(|_| crate::error::LandscapeApiError::Upnp("rule_id 不是合法 UUID".into()))?;
    let service = state.managed.static_nat4_mapping_service.clone();
    let outcome = state
        .upnp
        .remove_mapping(rule_id, move |id| {
            let service = service.clone();
            async move { service.delete(id).await.map(|_| ()).map_err(|e| e.to_string()) }
        })
        .await;
    match outcome {
        Ok(()) => LandscapeApiResp::success(()),
        Err(detail) if detail == "mapping not found" => {
            Err(crate::error::LandscapeApiError::Upnp("该映射不存在（可能已被租约回收）".into()))?
        }
        Err(detail) => Err(crate::error::LandscapeApiError::Upnp(detail))?,
    }
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UpnpAuditView {
    pub ts: f64,
    pub outcome: String,
    pub client_ip: Option<String>,
    pub external_port: Option<u16>,
    pub internal_port: Option<u16>,
    pub protocol: Option<String>,
    pub description: String,
    pub detail: String,
}

#[utoipa::path(
    get,
    path = "/audit",
    tag = "UPnP",
    params(("limit" = Option<usize>, Query, description = "Max lines, newest first (default 100, cap 500)")),
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<UpnpAuditView>>))
)]
async fn get_upnp_audit(
    State(state): State<LandscapeApp>,
    ApiQuery(query): ApiQuery<AuditQuery>,
) -> LandscapeApiResult<Vec<UpnpAuditView>> {
    let limit = query.limit.unwrap_or(DEFAULT_AUDIT_LINES);
    let entries = state
        .upnp
        .audit(limit)
        .await
        .into_iter()
        .map(|entry| UpnpAuditView {
            ts: entry.ts,
            outcome: match entry.outcome {
                crate::upnp::audit::AuditOutcome::Accepted => "accepted",
                crate::upnp::audit::AuditOutcome::Rejected => "rejected",
                crate::upnp::audit::AuditOutcome::Deleted => "deleted",
                crate::upnp::audit::AuditOutcome::Expired => "expired",
            }
            .to_string(),
            client_ip: entry.client_ip.map(|ip| ip.to_string()),
            external_port: entry.external_port,
            internal_port: entry.internal_port,
            protocol: entry.protocol.map(|proto| proto.as_str().to_string()),
            description: entry.description,
            detail: entry.detail,
        })
        .collect();
    LandscapeApiResp::success(entries)
}

async fn upnp_status(state: &LandscapeApp) -> UpnpStatusView {
    let service: &UpnpService = &state.upnp;
    let config = service.config().await;
    let now = now_secs_f64();
    let mappings = service
        .mappings()
        .await
        .into_iter()
        .map(|mapping| UpnpMappingView {
            rule_id: mapping.rule_id.to_string(),
            client_ip: mapping.client_ip.to_string(),
            external_port: mapping.external_port,
            internal_port: mapping.internal_port,
            protocol: mapping.protocol.as_str().to_string(),
            description: mapping.description.clone(),
            lease_secs: mapping.lease_secs,
            created_at: mapping.created_at,
            expires_at: mapping.expires_at,
            remaining_secs: mapping.remaining_secs(now),
        })
        .collect();

    let lan_cidrs = state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .into_iter()
        .map(|(network, prefix)| format!("{network}/{prefix}"))
        .collect();

    UpnpStatusView {
        enabled: config.enabled,
        allow_natpmp: config.allow_natpmp,
        wan_link_id: config.wan_link_id.map(|id| id.to_string()),
        default_lease_secs: config.default_lease_secs,
        max_lease_secs: config.max_lease_secs,
        reserved_ports: config.reserved_ports.into_iter().collect(),
        lan_cidrs,
        mappings,
    }
}

/// 给 IGD 侧用的「手工规则」快照：UPnP 不能占掉用户自己配的端口。
pub(crate) async fn manual_rules(
    state: &LandscapeApp,
) -> Result<Vec<StaticNatMappingV4Config>, crate::error::LandscapeApiError> {
    let rules = state.managed.static_nat4_mapping_service.list().await?;
    Ok(rules.into_iter().filter(|rule| rule.owner == NatRuleOwner::Manual).collect())
}
