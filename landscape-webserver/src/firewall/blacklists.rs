use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::config::ConfigId;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::wan_service::firewall::blacklist::FirewallBlacklistConfig;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use landscape_common::wan_service::firewall::FirewallError;

use crate::LandscapeApp;
use crate::api::{ApiPath, JsonBody};
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FirewallBlacklistStat {
    pub id: uuid::Uuid,
    pub packets: u64,
    /// Seconds since the last drop, derived from `bpf_ktime_get_ns` (uptime).
    pub last_hit_ago_secs: Option<f64>,
}

pub fn get_firewall_blacklist_config_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_firewall_blacklists, add_firewall_blacklist))
        .routes(routes!(get_firewall_blacklist, del_firewall_blacklist))
        .routes(routes!(get_firewall_blacklist_stats))
}

#[utoipa::path(
    get,
    path = "/blacklists",
    tag = "Firewall Blacklists",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<FirewallBlacklistConfig>>))
)]
async fn get_firewall_blacklists(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<FirewallBlacklistConfig>> {
    let result = state.managed.firewall_blacklist_service.list().await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/blacklists/{id}",
    tag = "Firewall Blacklists",
    params(("id" = Uuid, Path, description = "Firewall blacklist ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<FirewallBlacklistConfig>),
        (status = 404, description = "Not found")
    )
)]
async fn get_firewall_blacklist(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<FirewallBlacklistConfig> {
    let result = state.managed.firewall_blacklist_service.find_by_id(id).await?;
    if let Some(config) = result {
        LandscapeApiResp::success(config)
    } else {
        Err(FirewallError::BlacklistNotFound(id))?
    }
}

#[utoipa::path(
    post,
    path = "/blacklists",
    tag = "Firewall Blacklists",
    request_body = FirewallBlacklistConfig,
    responses((status = 200, description = "Success", body = CommonApiResp<FirewallBlacklistConfig>))
)]
async fn add_firewall_blacklist(
    State(state): State<LandscapeApp>,
    JsonBody(config): JsonBody<FirewallBlacklistConfig>,
) -> LandscapeApiResult<FirewallBlacklistConfig> {
    let result = state.managed.firewall_blacklist_service.checked_set(config).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    delete,
    path = "/blacklists/{id}",
    tag = "Firewall Blacklists",
    params(("id" = Uuid, Path, description = "Firewall blacklist ID")),
    responses(
        (status = 200, description = "Success"),
        (status = 404, description = "Not found")
    )
)]
async fn del_firewall_blacklist(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<()> {
    state.managed.firewall_blacklist_service.delete(id).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    get,
    path = "/blacklists/stats",
    tag = "Firewall Blacklists",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<FirewallBlacklistStat>>))
)]
async fn get_firewall_blacklist_stats(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<FirewallBlacklistStat>> {
    let configs = state.managed.firewall_blacklist_service.list().await?;
    let hits = state.managed.firewall_blacklist_service.blacklist_hits();
    let uptime_ns = read_uptime_ns();
    let result = configs
        .into_iter()
        .map(|config| {
            let stat = hits.get(&config.rule_slot()).copied().unwrap_or_default();
            FirewallBlacklistStat {
                id: config.id,
                packets: stat.packets,
                last_hit_ago_secs: (stat.last_hit_ns > 0 && uptime_ns > stat.last_hit_ns)
                    .then_some((uptime_ns - stat.last_hit_ns) as f64 / 1e9),
            }
        })
        .collect();
    LandscapeApiResp::success(result)
}

fn read_uptime_ns() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|raw| raw.split_whitespace().next().and_then(|secs| secs.parse::<f64>().ok()))
        .map(|secs| (secs * 1e9) as u64)
        .unwrap_or_default()
}
