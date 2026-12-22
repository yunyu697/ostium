use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::config::ConfigId;
use landscape_common::config_service::static_nat::config::PortConflictCheckResponse;
use landscape_common::config_service::static_nat::config4::{
    CreateStaticNatMappingV4Config, NatRuleOwner, StaticNatMappingV4Config,
    StaticNatMappingV4ConfigView, UpdateStaticNatMappingV4Config,
};
use landscape_common::config_service::static_nat::error::StaticNatError;
use landscape_common::service::controller::ConfigStoreController;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiPath, ApiQuery, JsonBody};
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

pub fn get_static_nat_mapping_v4_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_static_nat_mappings_v4, add_static_nat_mapping_v4))
        .routes(routes!(
            get_static_nat_mapping_v4,
            update_static_nat_mapping_v4,
            del_static_nat_mapping_v4
        ))
        .routes(routes!(add_many_static_nat_mappings_v4))
        .routes(routes!(check_static_nat_v4_conflict))
}

#[derive(serde::Deserialize)]
struct StaticNatListQuery {
    /// Include rules materialised by the UPnP IGD / DMZ services.
    /// Default `false`: the port-forwarding page only shows what a human created.
    #[serde(default)]
    include_auto: bool,
}

#[utoipa::path(
    get,
    path = "/static_mappings/v4",
    tag = "Static NAT Mappings",
    params(("include_auto" = Option<bool>, Query, description = "Include UPnP / DMZ materialised rules")),
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<StaticNatMappingV4ConfigView>>))
)]
async fn get_static_nat_mappings_v4(
    State(state): State<LandscapeApp>,
    ApiQuery(query): ApiQuery<StaticNatListQuery>,
) -> LandscapeApiResult<Vec<StaticNatMappingV4ConfigView>> {
    let result: Vec<StaticNatMappingV4ConfigView> = visible_to_port_page(
        state.managed.static_nat4_mapping_service.list().await?,
        query.include_auto,
    )
    .into_iter()
    .map(Into::into)
    .collect();
    LandscapeApiResp::success(result)
}

/// Rules the port-forwarding page shows: manual rules only, unless the caller
/// explicitly asks for the machine-generated UPnP / DMZ rows.
fn visible_to_port_page(
    configs: Vec<StaticNatMappingV4Config>,
    include_auto: bool,
) -> Vec<StaticNatMappingV4Config> {
    configs
        .into_iter()
        .filter(|config| include_auto || config.owner == NatRuleOwner::Manual)
        .collect()
}

#[utoipa::path(
    get,
    path = "/static_mappings/v4/{id}",
    tag = "Static NAT Mappings",
    params(("id" = Uuid, Path, description = "Static NAT mapping v4 ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<StaticNatMappingV4ConfigView>),
        (status = 404, description = "Not found")
    )
)]
async fn get_static_nat_mapping_v4(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<StaticNatMappingV4ConfigView> {
    let result = state.managed.static_nat4_mapping_service.find_by_id(id).await?;
    if let Some(config) = result {
        LandscapeApiResp::success(config.into())
    } else {
        Err(StaticNatError::NotFound(id))?
    }
}

#[utoipa::path(
    post,
    path = "/static_mappings/v4",
    tag = "Static NAT Mappings",
    request_body = CreateStaticNatMappingV4Config,
    responses((status = 200, description = "Success", body = CommonApiResp<StaticNatMappingV4ConfigView>))
)]
async fn add_static_nat_mapping_v4(
    State(state): State<LandscapeApp>,
    JsonBody(config): JsonBody<CreateStaticNatMappingV4Config>,
) -> LandscapeApiResult<StaticNatMappingV4ConfigView> {
    // A rule created through the API is always a manual rule. `owner` is
    // server-only so a client cannot smuggle in an `upnp` / `dmz` row that the
    // lease reaper would then delete underneath it.
    let mut config: StaticNatMappingV4Config = config.into();
    config.owner = NatRuleOwner::Manual;
    let result = state.managed.static_nat4_mapping_service.checked_set(config).await?;
    LandscapeApiResp::success(result.into())
}

#[utoipa::path(
    put,
    path = "/static_mappings/v4/{id}",
    tag = "Static NAT Mappings",
    params(("id" = Uuid, Path, description = "Static NAT mapping v4 ID")),
    request_body = UpdateStaticNatMappingV4Config,
    responses(
        (status = 200, description = "Success", body = CommonApiResp<StaticNatMappingV4ConfigView>),
        (status = 404, description = "Not found")
    )
)]
async fn update_static_nat_mapping_v4(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
    JsonBody(body): JsonBody<UpdateStaticNatMappingV4Config>,
) -> LandscapeApiResult<StaticNatMappingV4ConfigView> {
    if state.managed.static_nat4_mapping_service.find_by_id(id).await?.is_none() {
        Err(StaticNatError::NotFound(id))?;
    }
    // Path id wins; update_at must echo the client's last-seen version.
    let mut config: StaticNatMappingV4Config = body.into();
    config.id = id;
    config.owner = NatRuleOwner::Manual;
    let result = state.managed.static_nat4_mapping_service.checked_set(config).await?;
    LandscapeApiResp::success(result.into())
}

#[utoipa::path(
    post,
    path = "/static_mappings/v4/batch",
    tag = "Static NAT Mappings",
    request_body = Vec<CreateStaticNatMappingV4Config>,
    responses((status = 200, description = "Success"))
)]
async fn add_many_static_nat_mappings_v4(
    State(state): State<LandscapeApp>,
    JsonBody(configs): JsonBody<Vec<CreateStaticNatMappingV4Config>>,
) -> LandscapeApiResult<()> {
    let configs: Vec<StaticNatMappingV4Config> = configs
        .into_iter()
        .map(|config| {
            let mut config: StaticNatMappingV4Config = config.into();
            config.owner = NatRuleOwner::Manual;
            config
        })
        .collect();
    state.managed.static_nat4_mapping_service.checked_set_list(configs).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    delete,
    path = "/static_mappings/v4/{id}",
    tag = "Static NAT Mappings",
    params(("id" = Uuid, Path, description = "Static NAT mapping v4 ID")),
    responses(
        (status = 200, description = "Success"),
        (status = 404, description = "Not found")
    )
)]
async fn del_static_nat_mapping_v4(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<()> {
    state.managed.static_nat4_mapping_service.delete(id).await?;
    LandscapeApiResp::success(())
}

#[derive(serde::Deserialize)]
struct CheckConflictQuery {
    wan_port: u16,
    protocols: String,
}

#[utoipa::path(
    get,
    path = "/static_mappings/v4/check-conflict",
    tag = "Static NAT Mappings",
    params(
        ("wan_port" = u16, Query, description = "WAN port to check for dynamic range conflict"),
        ("protocols" = String, Query, description = "Comma-separated protocol numbers (6=TCP, 17=UDP)")
    ),
    responses((status = 200, description = "Success", body = CommonApiResp<PortConflictCheckResponse>))
)]
async fn check_static_nat_v4_conflict(
    State(state): State<LandscapeApp>,
    ApiQuery(params): ApiQuery<CheckConflictQuery>,
) -> LandscapeApiResult<PortConflictCheckResponse> {
    let protocols: Vec<u8> =
        params.protocols.split(',').filter_map(|s| s.trim().parse().ok()).collect();

    match state
        .managed
        .static_nat4_mapping_service
        .check_port_conflict(params.wan_port, &protocols)
        .await?
    {
        Some(StaticNatError::PortConflict { port, iface_name, protocol, start, end }) => {
            LandscapeApiResp::success(PortConflictCheckResponse {
                conflict: true,
                port: Some(port),
                protocol: Some(protocol),
                iface_name: Some(iface_name),
                start: Some(start),
                end: Some(end),
            })
        }
        _ => LandscapeApiResp::success(PortConflictCheckResponse {
            conflict: false,
            port: None,
            protocol: None,
            iface_name: None,
            start: None,
            end: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(port: u16, owner: &str) -> StaticNatMappingV4Config {
        serde_json::from_value(serde_json::json!({
            "id": uuid::Uuid::new_v4(),
            "name": null,
            "enable": true,
            "remark": "",
            "wan_link_id": null,
            "wan_iface_name": null,
            "mapping_pair_ports": [{ "wan_port": port, "lan_port": port }],
            "lan_target": { "t": "local" },
            "l4_protocols": [6],
            "source_cidr": null,
            "owner": owner,
            "update_at": 0.0
        }))
        .unwrap()
    }

    #[test]
    fn port_page_hides_machine_generated_rules_by_default() {
        let rules = vec![rule(8080, "manual"), rule(8081, "upnp"), rule(8082, "dmz")];

        let visible = visible_to_port_page(rules.clone(), false);

        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].owner, NatRuleOwner::Manual);
        assert_eq!(visible_to_port_page(rules, true).len(), 3);
    }
}
