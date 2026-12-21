use std::collections::{HashMap, HashSet};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::service::controller::ConfigStoreFlowController;
use landscape_common::{
    config::ConfigId, config::FlowId, flow::FlowTarget, service::controller::ConfigStoreController,
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use landscape_common::flow::FlowRuleError;
use landscape_common::flow::{FlowEntryMatchMode, FlowEntryRule};

use crate::LandscapeApp;
use crate::api::{ApiPath, JsonBody};
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

use landscape_common::flow::api::ApiFlowConfig;

pub fn get_flow_rule_config_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_flow_rules, add_flow_rule))
        .routes(routes!(get_flow_rule, del_flow_rule))
        .routes(routes!(get_flow_rule_by_flow_id))
        .routes(routes!(get_flow_rule_hits))
        .routes(routes!(audit_flow_rules))
}

/// `FlowTarget::Interface` is a reference into `wan_links`. A link id that is
/// not a configured WAN link would resolve to no route slots, dropping every
/// packet of the flow; in practice pointing a flow at an app TUN also takes the
/// management plane down with it. Reject such saves instead of persisting a
/// target that cannot work.
fn ensure_targets_are_configured_wan_links(
    flow: &landscape_common::flow::config::FlowConfig,
    known_link_ids: &HashSet<Uuid>,
) -> Result<(), FlowRuleError> {
    for target in &flow.flow_targets {
        if let FlowTarget::Interface { link_id, .. } = &target.target
            && !known_link_ids.contains(link_id)
        {
            return Err(FlowRuleError::UnknownLinkTarget(*link_id));
        }
    }
    Ok(())
}

/// A target that cannot land today: either the `wan_links` row it points at is
/// gone, or the row exists but its egress device is not on this host (a TUN
/// that nothing created). Read-only — the audit never rewrites a flow; a
/// dangling flow that silently swallows traffic is a thing to show, not to fix
/// behind the operator's back.
#[derive(Debug, Serialize, ToSchema)]
pub struct FlowTargetIssue {
    pub flow_id: FlowId,
    pub name: String,
    /// `interface` — `netns` targets are counted, not judged (no registry yet).
    pub kind: String,
    pub label: String,
    pub link_id: Option<Uuid>,
    /// `unknown_link` | `iface_absent`
    pub reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlowAuditResp {
    pub flows: usize,
    /// Targets this audit cannot judge yet. `Netns` has no registry to check
    /// against, so saying "ok" would be a claim we cannot back.
    pub unchecked_targets: usize,
    pub dangling: Vec<FlowTargetIssue>,
}

/// Split out of the handler so the judgement can be tested without a host.
/// `links` maps link id → egress device name; `iface_present` answers whether
/// that device exists right now.
fn audit_flow_targets(
    flow: &landscape_common::flow::config::FlowConfig,
    links: &HashMap<Uuid, String>,
    iface_present: &dyn Fn(&str) -> bool,
    out: &mut Vec<FlowTargetIssue>,
) -> usize {
    let mut unchecked = 0;
    for target in &flow.flow_targets {
        match &target.target {
            FlowTarget::Interface { link_id, name } => {
                let reason = match links.get(link_id) {
                    None => Some(("unknown_link", name.clone())),
                    Some(iface) if !iface_present(iface) => Some(("iface_absent", iface.clone())),
                    Some(_) => None,
                };
                if let Some((reason, label)) = reason {
                    out.push(FlowTargetIssue {
                        flow_id: flow.flow_id,
                        name: flow.name.clone(),
                        kind: "interface".to_string(),
                        label,
                        link_id: Some(*link_id),
                        reason: reason.to_string(),
                    });
                }
            }
            FlowTarget::Netns { .. } => unchecked += 1,
        }
    }
    unchecked
}

#[utoipa::path(
    get,
    path = "/rules/audit",
    tag = "Flow Rules",
    operation_id = "audit_flow_rules",
    responses((status = 200, description = "Success", body = CommonApiResp<FlowAuditResp>))
)]
async fn audit_flow_rules(State(state): State<LandscapeApp>) -> LandscapeApiResult<FlowAuditResp> {
    let flows = state.managed.flow_rule_service.list().await?;
    let links = state.managed.wan_link_service.list().await.map_err(FlowRuleError::from)?;
    let by_id: HashMap<Uuid, String> =
        links.iter().map(|link| (link.id, link.section_iface_name().to_string())).collect();
    let iface_present = |iface: &str| -> bool {
        !iface.is_empty() && std::path::Path::new("/sys/class/net").join(iface).exists()
    };

    let mut dangling = Vec::new();
    let mut unchecked_targets = 0;
    for flow in &flows {
        unchecked_targets += audit_flow_targets(flow, &by_id, &iface_present, &mut dangling);
    }
    LandscapeApiResp::success(FlowAuditResp { flows: flows.len(), unchecked_targets, dangling })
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
    ApiPath(id): ApiPath<FlowId>,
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
    ApiPath(id): ApiPath<FlowId>,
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
    ApiPath(id): ApiPath<ConfigId>,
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
    let wan_links = state.managed.wan_link_service.list().await.map_err(FlowRuleError::from)?;
    let known_link_ids: HashSet<Uuid> = wan_links.iter().map(|link| link.id).collect();
    ensure_targets_are_configured_wan_links(&flow, &known_link_ids)?;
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
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<()> {
    state.managed.flow_rule_service.delete_flow_cascade(id).await?;
    LandscapeApiResp::success(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::flow::{config::FlowConfig, config::WeightedFlowTarget};

    fn flow_with(target: FlowTarget) -> FlowConfig {
        FlowConfig {
            id: Uuid::nil(),
            enable: true,
            flow_id: 1,
            flow_match_rules: vec![],
            flow_targets: vec![WeightedFlowTarget::new(target, 1)],
            name: "test".to_string(),
            remark: "test".to_string(),
            update_at: 0.0,
        }
    }

    #[test]
    fn configured_wan_link_target_is_accepted() {
        let link_id = Uuid::new_v4();
        let flow = flow_with(FlowTarget::Interface { link_id, name: "wan0".to_string() });
        let known = HashSet::from([link_id]);
        assert!(ensure_targets_are_configured_wan_links(&flow, &known).is_ok());
    }

    #[test]
    fn unknown_link_target_is_rejected() {
        let link_id = Uuid::new_v4();
        let flow = flow_with(FlowTarget::Interface { link_id, name: "mihomo-tun".to_string() });
        let known = HashSet::from([Uuid::new_v4()]);
        let error = ensure_targets_are_configured_wan_links(&flow, &known).unwrap_err();
        assert!(matches!(error, FlowRuleError::UnknownLinkTarget(id) if id == link_id));
    }

    #[test]
    fn netns_targets_are_not_subject_to_link_validation() {
        let flow = flow_with(FlowTarget::Netns { container_name: "svc".to_string() });
        let known = HashSet::new();
        assert!(ensure_targets_are_configured_wan_links(&flow, &known).is_ok());
    }

    fn audit_one(
        flow: &FlowConfig,
        links: &HashMap<Uuid, String>,
        present: bool,
    ) -> (Vec<FlowTargetIssue>, usize) {
        let mut out = Vec::new();
        let unchecked = audit_flow_targets(flow, links, &|_: &str| present, &mut out);
        (out, unchecked)
    }

    #[test]
    fn audit_flags_link_that_no_longer_exists() {
        let link_id = Uuid::new_v4();
        let flow = flow_with(FlowTarget::Interface { link_id, name: "mihomo-tun".to_string() });
        let (issues, unchecked) = audit_one(&flow, &HashMap::new(), true);
        assert_eq!(unchecked, 0);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].reason, "unknown_link");
        assert_eq!(issues[0].label, "mihomo-tun");
        assert_eq!(issues[0].link_id, Some(link_id));
    }

    #[test]
    fn audit_flags_configured_link_whose_device_is_absent() {
        let link_id = Uuid::new_v4();
        let flow = flow_with(FlowTarget::Interface { link_id, name: "mihomo-tun".to_string() });
        let links = HashMap::from([(link_id, "mihomo-tun".to_string())]);
        let (issues, _) = audit_one(&flow, &links, false);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].reason, "iface_absent");
    }

    #[test]
    fn audit_stays_quiet_when_the_device_is_there() {
        let link_id = Uuid::new_v4();
        let flow = flow_with(FlowTarget::Interface { link_id, name: "ppp0".to_string() });
        let links = HashMap::from([(link_id, "ppp0".to_string())]);
        let (issues, unchecked) = audit_one(&flow, &links, true);
        assert!(issues.is_empty());
        assert_eq!(unchecked, 0);
    }

    #[test]
    fn audit_counts_netns_targets_as_unchecked() {
        let flow = flow_with(FlowTarget::Netns { container_name: "svc".to_string() });
        let (issues, unchecked) = audit_one(&flow, &HashMap::new(), true);
        assert!(issues.is_empty());
        assert_eq!(unchecked, 1);
    }
}
