use axum::extract::{Path, State};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::service::controller::ConfigStoreFlowController;
use landscape_common::{
    config::ConfigId, config::FlowId, service::controller::ConfigStoreController,
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use landscape_common::flow::FlowRuleError;
use landscape_common::flow::{FlowEntryMatchMode, FlowEntryRule};

use crate::LandscapeApp;
use crate::api::JsonBody;
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

use landscape_common::flow::api::ApiFlowConfig;

pub fn get_flow_rule_config_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_flow_rules, add_flow_rule))
        .routes(routes!(get_flow_rule, del_flow_rule))
        .routes(routes!(get_flow_rule_by_flow_id))
        .routes(routes!(get_flow_rule_hits))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlowHitEntry {
    /// Position in `flow_match_rules`; the frontend joins by this index.
    pub index: usize,
    pub kind: String,
    pub match_value: String,
    /// `None` means the data plane cannot key this rule (device UUID rules),
    /// or the counter map was unreadable.
    pub hits: Option<u64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlowHitsResp {
    pub available: bool,
    /// Packets resolved to this flow at TC LAN ingress, all rule types.
    pub total: u64,
    /// Sum of entry-rule counters; `other = total - entry_total`.
    pub entry_total: u64,
    pub other: u64,
    pub entries: Vec<FlowHitEntry>,
}

#[utoipa::path(
    get,
    path = "/rules",
    tag = "Flow Rules",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<ApiFlowConfig>>))
)]
async fn get_flow_rules(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<ApiFlowConfig>> {
    let mut result: Vec<ApiFlowConfig> =
        state.managed.flow_rule_service.list().await?.into_iter().map(Into::into).collect();
    result.sort_by_key(|a| a.flow_id);
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/rules/flow_id/{id}",
    tag = "Flow Rules",
    params(("id" = u32, Path, description = "Flow ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ApiFlowConfig>),
        (status = 404, description = "Not found")
    )
)]
async fn get_flow_rule_by_flow_id(
    State(state): State<LandscapeApp>,
    Path(id): Path<FlowId>,
) -> LandscapeApiResult<ApiFlowConfig> {
    if id == 0 {
        return LandscapeApiResp::success(default_flow_config().await);
    }
    let result = state.managed.flow_rule_service.list_flow_configs(id).await?;
    if let Some(config) = result.into_iter().next() {
        LandscapeApiResp::success(config.into())
    } else {
        Err(FlowRuleError::NotFound(Default::default()))?
    }
}

/// `flow_id = 0` is the implicit "everything else" Flow. It has no config row
/// and no entry rules; its only target follows the active `default_lan` scope.
async fn default_flow_config() -> ApiFlowConfig {
    ApiFlowConfig {
        id: uuid::Uuid::nil(),
        enable: true,
        flow_id: 0,
        flow_match_rules: Vec::new(),
        flow_targets: crate::apps::wiring::default_lan_flow_targets().await,
        name: "默认 Flow".to_string(),
        remark: "未命中任何自定义 Flow 的流量走这里；出口跟随默认作用域".to_string(),
        update_at: 0.0,
    }
}

#[utoipa::path(
    get,
    path = "/rules/flow_id/{id}/hits",
    tag = "Flow Rules",
    params(("id" = u32, Path, description = "Flow ID")),
    responses((status = 200, description = "Success", body = CommonApiResp<FlowHitsResp>))
)]
async fn get_flow_rule_hits(
    State(state): State<LandscapeApp>,
    Path(id): Path<FlowId>,
) -> LandscapeApiResult<FlowHitsResp> {
    if id == 0 {
        let counters = landscape_ebpf::maps::flow::hits::read_flow_hit_counters(&state.ebpf_paths);
        let available = counters.is_ok();
        let (_, total_hits) = counters.unwrap_or_default();
        let total = total_hits.get(&0).copied().unwrap_or(0);
        return LandscapeApiResp::success(FlowHitsResp {
            available,
            total,
            entry_total: 0,
            other: total,
            entries: Vec::new(),
        });
    }

    let config = state
        .managed
        .flow_rule_service
        .list_flow_configs(id)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| FlowRuleError::NotFound(Default::default()))?;

    let counters = landscape_ebpf::maps::flow::hits::read_flow_hit_counters(&state.ebpf_paths);
    let available = counters.is_ok();
    let (entry_hits, total_hits) = counters.unwrap_or_default();

    let mut entries = Vec::with_capacity(config.flow_match_rules.len());
    let mut entry_total = 0u64;
    for (index, rule) in config.flow_match_rules.iter().enumerate() {
        let (kind, match_value) = entry_label(rule);
        let hits = entry_hits.get(&(id, index as u32)).copied().filter(|_| available);
        if let Some(n) = hits {
            entry_total = entry_total.saturating_add(n);
        }
        entries.push(FlowHitEntry { index, kind, match_value, hits });
    }

    let total = total_hits.get(&id).copied().unwrap_or(0);
    LandscapeApiResp::success(FlowHitsResp {
        available,
        total,
        entry_total,
        other: total.saturating_sub(entry_total),
        entries,
    })
}

fn entry_label(rule: &FlowEntryRule) -> (String, String) {
    match &rule.mode {
        FlowEntryMatchMode::Mac { mac_addr } => ("MAC".to_string(), mac_addr.to_string()),
        FlowEntryMatchMode::Ip { ip, prefix_len } => {
            ("CIDR".to_string(), format!("{ip}/{prefix_len}"))
        }
        FlowEntryMatchMode::Device { device_id } => ("DEVICE".to_string(), device_id.to_string()),
    }
}

#[utoipa::path(
    get,
    path = "/rules/{id}",
    tag = "Flow Rules",
    params(("id" = Uuid, Path, description = "Flow rule config ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ApiFlowConfig>),
        (status = 404, description = "Not found")
    )
)]
async fn get_flow_rule(
    State(state): State<LandscapeApp>,
    Path(id): Path<ConfigId>,
) -> LandscapeApiResult<ApiFlowConfig> {
    let result = state.managed.flow_rule_service.find_by_id(id).await?;
    if let Some(config) = result {
        LandscapeApiResp::success(config.into())
    } else {
        Err(FlowRuleError::NotFound(id))?
    }
}

#[utoipa::path(
    post,
    path = "/rules",
    tag = "Flow Rules",
    request_body = ApiFlowConfig,
    responses((status = 200, description = "Success", body = CommonApiResp<ApiFlowConfig>))
)]
async fn add_flow_rule(
    State(state): State<LandscapeApp>,
    JsonBody(flow_rule): JsonBody<ApiFlowConfig>,
) -> LandscapeApiResult<ApiFlowConfig> {
    let flow: landscape_common::flow::config::FlowConfig = flow_rule.into();
    // `flow_id = 0` is never a valid stored id (the default flow owns it).
    // Treat it as an explicit request for the shared allocator instead of
    // making callers guess the next free slot.
    let result = if flow.flow_id == 0 {
        state.managed.flow_rule_service.create_with_allocated_flow_id(flow).await?
    } else {
        state.managed.flow_rule_service.checked_set(flow).await?
    };
    LandscapeApiResp::success(result.into())
}

#[utoipa::path(
    delete,
    path = "/rules/{id}",
    tag = "Flow Rules",
    params(("id" = Uuid, Path, description = "Flow rule config ID")),
    responses(
        (status = 200, description = "Success"),
        (status = 404, description = "Not found")
    )
)]
async fn del_flow_rule(
    State(state): State<LandscapeApp>,
    Path(id): Path<ConfigId>,
) -> LandscapeApiResult<()> {
    state.managed.flow_rule_service.delete_flow_cascade(id).await?;
    LandscapeApiResp::success(())
}
