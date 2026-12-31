//! D1 全链路规则解释器（只读）。
//!
//! It answers one question: *for this packet, which configured rules actually
//! decide the path, and which ones did not match?* It never writes config and
//! never publishes maps; it reads the same DB services and pinned eBPF trace
//! helpers the datapath uses.
//!
//! The chain is reported in datapath order:
//! Flow -> egress -> firewall -> NAT -> DNS -> proxy.
//! A stage that did not run (e.g. inbound DNS) is reported as `skipped` with a
//! reason instead of being silently omitted, so the UI can show a complete
//! chain even when it is short.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::config_service::enrolled_device::EnrolledDevice;
use landscape_common::config_service::static_nat::config4::{
    StaticNatMappingV4Config, StaticNatV4Target, parse_ipv4_cidr,
};
use landscape_common::dns::domain::normalize_domain_string;
use landscape_common::dns::rule::{DNSRuleConfig, RuleSource};
use landscape_common::flow::api::ApiFlowTarget;
use landscape_common::flow::config::{FlowConfig, FlowEntryMatchMode};
use landscape_common::flow::mark::{FlowMark, FlowMarkAction};
use landscape_common::flow::rule_trace::{
    RuleTraceDetail, RuleTraceDirection, RuleTraceFinal, RuleTraceRequest, RuleTraceResponse,
    RuleTraceStage, RuleTraceStageResult, RuleTraceStatus, RuleTraceVerdict,
};
use landscape_common::flow::trace::{
    FlowMatchRequest, FlowMatchResult, FlowMatchSource, FlowVerdictRequest, FlowVerdictResult,
};
use landscape_common::service::ServiceConfigError;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::wan_link::{
    MIHOMO_TUN_IFACE, MIHOMO_TUN_LINK_ID, SINGBOX_TUN_IFACE, SINGBOX_TUN_LINK_ID, WanLinkConfig,
    WanLinkV4Model, virtual_link_name,
};
use landscape_common::wan_service::firewall::blacklist::{
    FirewallBlacklistConfig, FirewallBlacklistSource,
};
use landscape_core::geo_cache::DomainMatcher;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::api::JsonBody;
use crate::apps::wiring::default_lan_flow_targets;
use crate::{LandscapeApp, api::LandscapeApiResp, error::LandscapeApiResult};

pub fn get_rule_trace_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(trace_rule_chain))
}

#[utoipa::path(
    post,
    path = "/routing/trace/rule_chain",
    tag = "Route",
    request_body = RuleTraceRequest,
    responses((status = 200, description = "Success", body = CommonApiResp<RuleTraceResponse>))
)]
async fn trace_rule_chain(
    State(state): State<LandscapeApp>,
    JsonBody(req): JsonBody<RuleTraceRequest>,
) -> LandscapeApiResult<RuleTraceResponse> {
    validate_request(&req)?;

    let snapshot = load_snapshot(&state, &req).await?;
    LandscapeApiResp::success(evaluate(&snapshot, &req))
}

fn validate_request(req: &RuleTraceRequest) -> Result<(), ServiceConfigError> {
    let has_source = req.src_ipv4.is_some() || req.src_ipv6.is_some() || req.src_mac.is_some();
    if !has_source {
        return Err(ServiceConfigError::InvalidConfig {
            reason: "src_ipv4 / src_ipv6 / src_mac 至少提供一个".to_string(),
        });
    }

    match req.direction {
        RuleTraceDirection::LanToWan => {
            if req.dst_ipv4.is_none() && req.dst_ipv6.is_none() && req.dst_domain.is_none() {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: "dst_ipv4 / dst_ipv6 / dst_domain 至少提供一个".to_string(),
                });
            }
        }
        RuleTraceDirection::WanToLan => {
            if req.dst_ipv4.is_none() {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: "入向解释目前只支持 IPv4 静态 NAT，请提供 dst_ipv4".to_string(),
                });
            }
            if req.dst_port.is_none() {
                return Err(ServiceConfigError::InvalidConfig {
                    reason: "入向端口转发的命中必须提供 dst_port".to_string(),
                });
            }
        }
    }

    if let Some(port) = req.dst_port
        && port == 0
    {
        return Err(ServiceConfigError::InvalidConfig {
            reason: "dst_port 必须为 1-65535".to_string(),
        });
    }

    Ok(())
}

#[derive(Clone)]
struct RuleTraceSnapshot {
    flows: Vec<FlowConfig>,
    default_targets: Vec<landscape_common::flow::api::ApiWeightedFlowTarget>,
    links: Vec<WanLinkConfig>,
    blacklists: Vec<FirewallBlacklistConfig>,
    static_nat4: Vec<StaticNatMappingV4Config>,
    dns_rules: Vec<DNSRuleConfig>,
    upstreams: Vec<landscape_common::dns::config::DnsUpstreamConfig>,
    devices: Vec<EnrolledDevice>,
    runtime_match: Option<FlowMatchResult>,
    runtime_verdict: Option<FlowVerdictResult>,
    now: f64,
}

async fn load_snapshot(
    state: &LandscapeApp,
    req: &RuleTraceRequest,
) -> Result<RuleTraceSnapshot, crate::error::LandscapeApiError> {
    let flows = state.managed.flow_rule_service.list().await?;
    let default_targets = default_lan_flow_targets().await;
    let links = state.managed.wan_link_service.list().await?;
    let blacklists = state.managed.firewall_blacklist_service.list().await?;
    let static_nat4 = state.managed.static_nat4_mapping_service.list().await?;
    let dns_rules = state.managed.dns_rule_service.list().await?;
    let upstreams = state.managed.dns_upstream_service.list().await?;
    let devices = state.managed.enrolled_device_service.list().await;

    let runtime_match = if state.ebpf_paths.flow_match_map.exists() {
        Some(landscape_ebpf::maps::route::trace_flow_match(
            &state.ebpf_paths,
            FlowMatchRequest {
                src_ipv4: req.src_ipv4,
                src_ipv6: req.src_ipv6,
                src_mac: req.src_mac,
            },
        ))
    } else {
        None
    };

    let runtime_verdict = if runtime_match.is_some() {
        let dst_ips = req.dst_ip().into_iter().collect::<Vec<_>>();
        if dst_ips.is_empty() {
            None
        } else {
            let flow_id = runtime_match
                .as_ref()
                .map(|m| {
                    if req.src_ipv4.is_some() {
                        m.effective_flow_id_v4
                    } else if req.src_ipv6.is_some() {
                        m.effective_flow_id_v6
                    } else {
                        m.effective_flow_id
                    }
                })
                .unwrap_or(0);
            Some(landscape_ebpf::maps::route::trace_flow_verdict(
                &state.ebpf_paths,
                FlowVerdictRequest {
                    flow_id,
                    src_ipv4: req.src_ipv4,
                    src_ipv6: req.src_ipv6,
                    dst_ips,
                },
            ))
        }
    } else {
        None
    };

    Ok(RuleTraceSnapshot {
        flows,
        default_targets,
        links,
        blacklists,
        static_nat4,
        dns_rules,
        upstreams,
        devices,
        runtime_match,
        runtime_verdict,
        now: now_secs(),
    })
}

fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn detail(label: &str, value: impl Into<String>) -> RuleTraceDetail {
    RuleTraceDetail { label: label.to_string(), value: value.into() }
}

fn stage(
    stage: RuleTraceStage,
    status: RuleTraceStatus,
    summary: impl Into<String>,
) -> RuleTraceStageResult {
    RuleTraceStageResult {
        stage,
        status,
        summary: summary.into(),
        rule_id: None,
        rule_name: None,
        details: Vec::new(),
    }
}

fn ipv4_prefix_match(ip: Ipv4Addr, net: Ipv4Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    if prefix > 32 {
        return false;
    }
    let mask = u32::MAX << (32 - prefix);
    (u32::from(ip) & mask) == (u32::from(net) & mask)
}

fn ipv6_prefix_match(ip: Ipv6Addr, net: Ipv6Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    if prefix > 128 {
        return false;
    }
    let mask = u128::MAX << (128 - prefix);
    (u128::from(ip) & mask) == (u128::from(net) & mask)
}

#[derive(Debug, Clone)]
struct FlowCandidate {
    flow_id: u32,
    flow_name: String,
    mode: String,
    rule_index: usize,
    prefix_len: Option<u8>,
}

impl FlowCandidate {
    fn rank(&self) -> (u8, u8) {
        // Datapath: IP (longest prefix) beats exact MAC; default has no candidate.
        let kind = if self.prefix_len.is_some() { 2 } else { 1 };
        (kind, self.prefix_len.unwrap_or(0))
    }
}

fn device_matches(
    device: &EnrolledDevice,
    src_ipv4: Option<Ipv4Addr>,
    src_ipv6: Option<Ipv6Addr>,
    src_mac: Option<landscape_common::net::MacAddr>,
) -> bool {
    if src_mac.is_some_and(|mac| mac == device.mac) {
        return true;
    }
    if let (Some(ip), Some(dev_ip)) = (src_ipv4, device.ipv4)
        && ip == dev_ip
    {
        return true;
    }
    if let (Some(ip), Some(dev_ip)) = (src_ipv6, device.ipv6)
        && ip == dev_ip
    {
        return true;
    }
    false
}

fn flow_display_name(flow: &FlowConfig) -> String {
    if !flow.name.trim().is_empty() {
        flow.name.clone()
    } else if !flow.remark.trim().is_empty() {
        flow.remark.clone()
    } else {
        format!("Flow {}", flow.flow_id)
    }
}

fn collect_flow_candidates(
    snapshot: &RuleTraceSnapshot,
    req: &RuleTraceRequest,
) -> Vec<FlowCandidate> {
    let mut out = Vec::new();
    for flow in &snapshot.flows {
        if !flow.enable {
            continue;
        }
        for (rule_index, rule) in flow.flow_match_rules.iter().enumerate() {
            match &rule.mode {
                FlowEntryMatchMode::Mac { mac_addr } => {
                    // A MAC rule still applies when IPv4/IPv6 are also given;
                    // the rank below lets an IP rule win like the datapath.
                    if req.src_mac.is_some_and(|mac| mac == *mac_addr) {
                        out.push(FlowCandidate {
                            flow_id: flow.flow_id,
                            flow_name: flow_display_name(flow),
                            mode: format!("MAC {mac_addr}"),
                            rule_index,
                            prefix_len: None,
                        });
                    }
                }
                FlowEntryMatchMode::Ip { ip, prefix_len } => {
                    let matched = match (ip, req.src_ipv4, req.src_ipv6) {
                        (IpAddr::V4(net), Some(src), _) => {
                            ipv4_prefix_match(src, *net, *prefix_len)
                        }
                        (IpAddr::V6(net), _, Some(src)) => {
                            ipv6_prefix_match(src, *net, *prefix_len)
                        }
                        _ => false,
                    };
                    if matched {
                        out.push(FlowCandidate {
                            flow_id: flow.flow_id,
                            flow_name: flow_display_name(flow),
                            mode: format!("IP {ip}/{prefix_len}"),
                            rule_index,
                            prefix_len: Some(*prefix_len),
                        });
                    }
                }
                FlowEntryMatchMode::Device { device_id } => {
                    let matched =
                        snapshot.devices.iter().find(|d| d.id == *device_id).is_some_and(|d| {
                            device_matches(d, req.src_ipv4, req.src_ipv6, req.src_mac)
                        });
                    if matched {
                        out.push(FlowCandidate {
                            flow_id: flow.flow_id,
                            flow_name: flow_display_name(flow),
                            mode: format!("设备 {device_id}"),
                            rule_index,
                            prefix_len: None,
                        });
                    }
                }
            }
        }
    }
    out
}

fn pick_config_flow(candidates: &[FlowCandidate]) -> Option<FlowCandidate> {
    candidates
        .iter()
        .max_by(|a, b| {
            a.rank()
                .cmp(&b.rank())
                // Tie: lowest flow id wins, matching "first configured" rather
                // than insertion order which is not observable here.
                .then(b.flow_id.cmp(&a.flow_id))
        })
        .cloned()
}

fn runtime_source_label(source: FlowMatchSource) -> &'static str {
    match source {
        FlowMatchSource::Default => "默认",
        FlowMatchSource::Mac => "MAC",
        FlowMatchSource::Ipv4 => "IPv4",
        FlowMatchSource::Ipv6 => "IPv6",
    }
}

fn mark_action_label(action: FlowMarkAction) -> &'static str {
    match action {
        FlowMarkAction::KeepGoing => "keep_going（继续当前 Flow）",
        FlowMarkAction::Direct => "direct（跳过 Flow 转发）",
        FlowMarkAction::Drop => "drop（丢弃）",
        FlowMarkAction::Redirect => "redirect（转发到指定 Flow）",
    }
}

fn target_label(snapshot: &RuleTraceSnapshot, target: &ApiFlowTarget) -> String {
    match target {
        ApiFlowTarget::Interface { link_id } => {
            if let Some(name) = virtual_link_name(link_id) {
                return format!("{name}（应用 TUN）");
            }
            if let Some(link) = snapshot.links.iter().find(|l| l.id == *link_id) {
                if link.name.trim().is_empty() {
                    link.attach_iface_name.clone()
                } else {
                    format!("{}（{}）", link.name, link.attach_iface_name)
                }
            } else {
                format!("link {link_id}（未在 wan_links 表中）")
            }
        }
        ApiFlowTarget::Netns { container_name } => {
            format!("netns {container_name}")
        }
    }
}

fn target_is_proxy(target: &ApiFlowTarget) -> bool {
    match target {
        ApiFlowTarget::Interface { link_id } => {
            *link_id == MIHOMO_TUN_LINK_ID || *link_id == SINGBOX_TUN_LINK_ID
        }
        ApiFlowTarget::Netns { container_name } => {
            container_name == MIHOMO_TUN_IFACE || container_name == SINGBOX_TUN_IFACE
        }
    }
}

fn target_link_id(target: &ApiFlowTarget) -> Option<Uuid> {
    match target {
        ApiFlowTarget::Interface { link_id } => Some(*link_id),
        ApiFlowTarget::Netns { .. } => None,
    }
}

fn target_is_proxy_label(label: &str) -> bool {
    label.starts_with("mihomo-tun") || label.starts_with("singbox-tun")
}

fn flow_targets(snapshot: &RuleTraceSnapshot, flow_id: u32) -> Vec<ApiFlowTarget> {
    if flow_id == 0 {
        return snapshot.default_targets.iter().map(|t| t.target.clone()).collect();
    }
    snapshot
        .flows
        .iter()
        .find(|f| f.flow_id == flow_id && f.enable)
        .map(|f| f.flow_targets.iter().map(|t| ApiFlowTarget::from(t.target.clone())).collect())
        .unwrap_or_default()
}

fn blacklist_matches(config: &FirewallBlacklistConfig, dst: IpAddr, now: f64) -> bool {
    if !config.enable || config.is_expired_at(now) {
        return false;
    }
    config.source.iter().any(|source| match source {
        FirewallBlacklistSource::Config(ip_config) => match (ip_config.ip, dst) {
            (IpAddr::V4(net), IpAddr::V4(dst)) => {
                ipv4_prefix_match(dst, net, ip_config.prefix.min(32) as u8)
            }
            (IpAddr::V6(net), IpAddr::V6(dst)) => {
                ipv6_prefix_match(dst, net, ip_config.prefix.min(128) as u8)
            }
            _ => false,
        },
        // GeoKey blacklist expansion is not available to the read-only parser;
        // the runtime blacklist map remains the authority for those entries.
        FirewallBlacklistSource::GeoKey(_) => false,
    })
}

fn blacklist_has_unexpanded_geo_key(config: &FirewallBlacklistConfig, now: f64) -> bool {
    config.enable
        && !config.is_expired_at(now)
        && config.source.iter().any(|s| matches!(s, FirewallBlacklistSource::GeoKey(_)))
}

fn dns_rule_matches_manual(rule: &DNSRuleConfig, domain: &str) -> (bool, bool) {
    // Returns (matched, geo_only). Empty source = match all, same as the
    // builder's `match_all_if_empty` for resolve rules.
    if rule.source.is_empty() {
        return (true, false);
    }
    let manual = rule
        .source
        .iter()
        .filter_map(|source| match source {
            RuleSource::Config(config) => Some(config.clone()),
            RuleSource::GeoKey(_) => None,
        })
        .collect::<Vec<_>>();
    let geo_only = manual.is_empty();
    if manual.is_empty() {
        return (false, geo_only);
    }
    (DomainMatcher::new(manual).is_match_normalized(domain), geo_only)
}

fn upstream_label(snapshot: &RuleTraceSnapshot, id: Uuid) -> String {
    snapshot
        .upstreams
        .iter()
        .find(|u| u.id == id)
        .map(|u| {
            if let Some(name) = &u.name
                && !name.trim().is_empty()
            {
                name.clone()
            } else {
                format!(
                    "{}:{}",
                    u.ips.first().map(|ip| ip.to_string()).unwrap_or_default(),
                    u.port.unwrap_or(53)
                )
            }
        })
        .unwrap_or_else(|| format!("upstream {id}"))
}

fn nat_target_label(snapshot: &RuleTraceSnapshot, target: &StaticNatV4Target) -> String {
    match target {
        StaticNatV4Target::Address { ipv4 } => ipv4.to_string(),
        StaticNatV4Target::Local => "本机".to_string(),
        StaticNatV4Target::Device { device_id } => snapshot
            .devices
            .iter()
            .find(|d| d.id == *device_id)
            .map(|d| {
                d.ipv4
                    .map(|ip| format!("{}（{}）", d.name, ip))
                    .unwrap_or_else(|| format!("{}（无固定 IPv4）", d.name))
            })
            .unwrap_or_else(|| format!("设备 {device_id}")),
    }
}

fn protocol_code(req: &RuleTraceRequest) -> Option<u8> {
    match req.protocol.as_deref().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("tcp") => Some(6),
        Some("udp") => Some(17),
        _ => None,
    }
}

fn static_nat_hit<'a>(
    snapshot: &'a RuleTraceSnapshot,
    req: &RuleTraceRequest,
) -> Option<&'a StaticNatMappingV4Config> {
    let dst = req.dst_ipv4?;
    let dst_port = req.dst_port?;
    let proto = protocol_code(req);

    snapshot.static_nat4.iter().find(|mapping| {
        if !mapping.enable {
            return false;
        }
        if let Some(link_id) = req.wan_link_id
            && mapping.wan_link_id != Some(link_id)
        {
            return false;
        }
        if let Some(proto) = proto
            && !mapping.l4_protocols.contains(&proto)
        {
            return false;
        }
        let port_hit = mapping.mapping_pair_ports.iter().any(|p| p.wan_port == dst_port);
        if !port_hit {
            return false;
        }
        // The WAN source CIDR is a policy check reported by the firewall stage;
        // it must not hide the mapping itself, otherwise a rejected source
        // would be reported as "no mapping" instead of "blocked by
        // source_cidr".
        // Bind to the WAN link's static address when the mapping declares one;
        // DHCP/PPPoE links have no static address and are matched by port only.
        if let Some(link_id) = mapping.wan_link_id
            && let Some(link) = snapshot.links.iter().find(|l| l.id == link_id)
            && let WanLinkV4Model::Static { ipv4: Some(ip), .. } = &link.v4.model
        {
            return *ip == dst;
        }
        true
    })
}

fn evaluate(snapshot: &RuleTraceSnapshot, req: &RuleTraceRequest) -> RuleTraceResponse {
    match req.direction {
        RuleTraceDirection::LanToWan => evaluate_lan_to_wan(snapshot, req),
        RuleTraceDirection::WanToLan => evaluate_wan_to_lan(snapshot, req),
    }
}

fn evaluate_lan_to_wan(snapshot: &RuleTraceSnapshot, req: &RuleTraceRequest) -> RuleTraceResponse {
    let mut stages = Vec::new();
    let mut hints = Vec::new();
    let candidates = collect_flow_candidates(snapshot, req);
    let config_pick = pick_config_flow(&candidates);

    let runtime_flow_id = snapshot.runtime_match.as_ref().map(|m| {
        if req.src_ipv4.is_some() {
            m.effective_flow_id_v4
        } else if req.src_ipv6.is_some() {
            m.effective_flow_id_v6
        } else {
            m.effective_flow_id
        }
    });
    let effective_flow_id =
        runtime_flow_id.unwrap_or_else(|| config_pick.as_ref().map(|c| c.flow_id).unwrap_or(0));

    let runtime_source = snapshot.runtime_match.as_ref().map(|m| {
        if req.src_ipv4.is_some() {
            m.effective_flow_source_v4
        } else if req.src_ipv6.is_some() {
            m.effective_flow_source_v6
        } else {
            m.effective_flow_source
        }
    });

    let matched_candidate = candidates.iter().find(|c| c.flow_id == effective_flow_id).cloned();
    let flow_name = snapshot
        .flows
        .iter()
        .find(|f| f.flow_id == effective_flow_id && f.enable)
        .map(flow_display_name)
        .or_else(|| matched_candidate.as_ref().map(|c| c.flow_name.clone()));

    let mut flow_stage = if effective_flow_id == 0 {
        stage(
            RuleTraceStage::Flow,
            RuleTraceStatus::Missing,
            "未命中任何 Flow 入口规则，使用默认 Flow 0",
        )
    } else {
        stage(
            RuleTraceStage::Flow,
            RuleTraceStatus::Matched,
            format!(
                "命中 Flow {effective_flow_id}{}",
                flow_name.as_ref().map(|n| format!("（{n}）")).unwrap_or_default()
            ),
        )
    };
    if let Some(name) = flow_name {
        flow_stage.rule_name = Some(name);
    }
    if let Some(c) = &matched_candidate {
        flow_stage.details.push(detail("匹配项", c.mode.clone()));
        flow_stage.details.push(detail("规则序号", (c.rule_index + 1).to_string()));
    } else if effective_flow_id != 0 {
        flow_stage
            .details
            .push(detail("配置", "运行时命中，但配置中找不到该 Flow（可能未下发/已删除）"));
    }
    if let Some(source) = runtime_source {
        flow_stage.details.push(detail("运行时命中方式", runtime_source_label(source).to_string()));
    }
    if !candidates.is_empty() {
        let listed = candidates
            .iter()
            .map(|c| format!("Flow {} · {}", c.flow_id, c.mode))
            .collect::<Vec<_>>()
            .join("；");
        flow_stage.details.push(detail("候选入口规则", listed));
    }
    if snapshot.runtime_match.is_none() {
        flow_stage.details.push(detail("运行时", "eBPF flow_match_map 不可读，按配置推导"));
    }
    if let (Some(runtime), Some(pick)) = (runtime_flow_id, config_pick.as_ref())
        && runtime != pick.flow_id
    {
        hints.push(format!(
            "运行时命中 Flow {runtime}，配置推导为 Flow {}（配置可能未下发或存在重复入口）",
            pick.flow_id
        ));
    }
    if candidates
        .iter()
        .filter(|c| c.rank() == config_pick.as_ref().map(|p| p.rank()).unwrap_or((0, 0)))
        .count()
        > 1
    {
        hints.push(
            "存在同优先级的多条 Flow 入口规则，实际以 eBPF 最长前缀/最后写入为准".to_string(),
        );
    }
    stages.push(flow_stage);

    let targets = flow_targets(snapshot, effective_flow_id);
    let target_labels = targets.iter().map(|t| target_label(snapshot, t)).collect::<Vec<_>>();
    let is_proxy = targets.iter().any(target_is_proxy)
        || target_labels.iter().any(|l| target_is_proxy_label(l));

    let mut egress_stage = if targets.is_empty() {
        stage(
            RuleTraceStage::Egress,
            RuleTraceStatus::Missing,
            if effective_flow_id == 0 {
                "默认 Flow 没有出口：default_lan scope 未激活或未选择出口"
            } else {
                "该 Flow 没有配置出口目标"
            },
        )
    } else {
        stage(
            RuleTraceStage::Egress,
            RuleTraceStatus::Matched,
            format!("出口：{}", target_labels.join("、")),
        )
    };
    if !target_labels.is_empty() {
        egress_stage
            .details
            .push(detail("出口类型", if is_proxy { "代理 TUN" } else { "直连链路/netns" }));
        egress_stage.details.push(detail("权重", targets.len().to_string()));
    }
    stages.push(egress_stage);

    // Firewall (LAN -> WAN): only destination blacklists are represented in
    // config. nft's default forward policy is not config-readable here; the
    // final verdict says so rather than pretending it was evaluated.
    let dst_ip = req.dst_ip();
    let blacklist_hit = dst_ip.and_then(|dst| {
        snapshot.blacklists.iter().find(|b| blacklist_matches(b, dst, snapshot.now))
    });
    let blacklist_geo_unknown = blacklist_hit.is_none()
        && dst_ip.is_some()
        && snapshot.blacklists.iter().any(|b| blacklist_has_unexpanded_geo_key(b, snapshot.now));
    let firewall_stage = if let Some(hit) = blacklist_hit {
        let mut s = stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Blocked,
            format!(
                "目的 IP {} 命中防火墙黑名单{}",
                dst_ip.map(|i| i.to_string()).unwrap_or_default(),
                hit.name.as_ref().map(|n| format!("「{n}」")).unwrap_or_default()
            ),
        );
        s.rule_id = Some(hit.id);
        s.rule_name = hit.name.clone();
        s.details.push(detail("规则 ID", hit.id.to_string()));
        s.details.push(detail(
            "过期",
            hit.expires_at.map(|e| e.to_string()).unwrap_or_else(|| "永久".to_string()),
        ));
        s
    } else if blacklist_geo_unknown {
        stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Unknown,
            format!(
                "目的 IP {} 是否命中 GeoKey 黑名单无法离线展开",
                dst_ip.map(|i| i.to_string()).unwrap_or_default()
            ),
        )
    } else if dst_ip.is_some() {
        stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Passed,
            "未命中防火墙黑名单；LAN→WAN 出向未配置其他阻断规则",
        )
    } else {
        stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Skipped,
            "只提供了域名，未做目的 IP 黑名单判定",
        )
    };
    stages.push(firewall_stage);

    // NAT (outbound).
    let nat_stage = if blacklist_hit.is_some() {
        stage(RuleTraceStage::Nat, RuleTraceStatus::Skipped, "已被防火墙阻断，不再进入 NAT")
    } else if is_proxy {
        stage(RuleTraceStage::Nat, RuleTraceStatus::Skipped, "代理 TUN 出口不做 WAN NAT")
    } else if targets.is_empty() {
        stage(RuleTraceStage::Nat, RuleTraceStatus::Skipped, "无出口，不做 NAT")
    } else {
        let link_id = targets.iter().find_map(target_link_id);
        let link = link_id.and_then(|id| snapshot.links.iter().find(|l| l.id == id));
        match link {
            Some(link) if link.nat.enable => {
                let mut s = stage(
                    RuleTraceStage::Nat,
                    RuleTraceStatus::Matched,
                    format!("出口 {} 启用 NAT（SNAT/MASQUERADE）", link.attach_iface_name),
                );
                s.details.push(detail(
                    "WAN link",
                    if link.name.trim().is_empty() {
                        link.attach_iface_name.clone()
                    } else {
                        format!("{}（{}）", link.name, link.attach_iface_name)
                    },
                ));
                s
            }
            Some(link) => stage(
                RuleTraceStage::Nat,
                RuleTraceStatus::Passed,
                format!("出口 {} 未启用 NAT，按路由直出", link.attach_iface_name),
            ),
            None => stage(
                RuleTraceStage::Nat,
                RuleTraceStatus::Unknown,
                "出口不是 wan_links 中的物理链路，无法判定 NAT",
            ),
        }
    };
    stages.push(nat_stage);

    // DNS stage + proxy stage.
    let mut dns_mark: Option<FlowMark> = None;
    let mut dns_geo_unknown = false;
    let mut dns_stage = if let Some(domain_raw) = req.dst_domain.as_deref() {
        let domain = normalize_domain_string(domain_raw.to_string());
        let mut rules = snapshot
            .dns_rules
            .iter()
            .filter(|r| r.enable && r.flow_id == effective_flow_id)
            .cloned()
            .collect::<Vec<_>>();
        if rules.is_empty() && effective_flow_id != 0 {
            rules =
                snapshot.dns_rules.iter().filter(|r| r.enable && r.flow_id == 0).cloned().collect();
        }
        rules.sort_by_key(|r| r.index);

        let mut geo_only_rule = None;
        let mut matched_rule = None;
        for rule in &rules {
            let (matched, geo_only) = dns_rule_matches_manual(rule, &domain);
            if matched {
                matched_rule = Some(rule.clone());
                break;
            }
            if geo_only {
                geo_only_rule.get_or_insert(rule.id);
            }
        }

        if let Some(rule) = matched_rule {
            dns_mark = Some(rule.mark);
            let mut s = stage(
                RuleTraceStage::Dns,
                RuleTraceStatus::Matched,
                format!(
                    "域名 {domain} 命中 DNS 规则 #{}「{}」 -> 上游 {}",
                    rule.index,
                    rule.name,
                    upstream_label(snapshot, rule.upstream_id)
                ),
            );
            s.rule_id = Some(rule.id);
            s.rule_name = Some(rule.name.clone());
            s.details.push(detail("匹配类型", "手工域名规则".to_string()));
            s.details.push(detail("mark", mark_action_label(rule.mark.action())));
            s
        } else if let Some(rule_id) = geo_only_rule {
            dns_geo_unknown = true;
            let mut s = stage(
                RuleTraceStage::Dns,
                RuleTraceStatus::Unknown,
                "只命中 GeoKey DNS 规则，离线解释器未展开 GeoKey",
            );
            s.rule_id = Some(rule_id);
            s
        } else {
            stage(
                RuleTraceStage::Dns,
                RuleTraceStatus::Missing,
                format!("域名 {domain} 未命中 DNS 规则，沿用默认上游/直连"),
            )
        }
    } else if let Some(verdict) = snapshot.runtime_verdict.as_ref() {
        let dst = req.dst_ip();
        let single = dst.and_then(|d| verdict.verdicts.iter().find(|v| v.dst_ip == d));
        match single {
            Some(v) if v.dns_rule_match.is_some() => {
                dns_mark = Some(v.effective_mark);
                let mut s = stage(
                    RuleTraceStage::Dns,
                    RuleTraceStatus::Matched,
                    format!("目的 IP {} 的运行时判定来自 DNS 规则命中", v.dst_ip),
                );
                s.details.push(detail("mark", mark_action_label(v.effective_mark.action())));
                s.details.push(detail("expected_cache_mark", v.expected_cache_mark.to_string()));
                s
            }
            Some(v) if v.ip_rule_match.is_some() => {
                dns_mark = Some(v.effective_mark);
                let mut s = stage(
                    RuleTraceStage::Dns,
                    RuleTraceStatus::Passed,
                    format!("无 DNS 规则直接命中；目的 IP {} 命中 IP 规则", v.dst_ip),
                );
                s.details.push(detail("mark", mark_action_label(v.effective_mark.action())));
                s
            }
            Some(v) => {
                dns_mark = Some(v.effective_mark);
                stage(
                    RuleTraceStage::Dns,
                    RuleTraceStatus::Missing,
                    format!("目的 IP {} 无 DNS/IP 规则命中，按 Flow 出口", v.dst_ip),
                )
            }
            None => stage(
                RuleTraceStage::Dns,
                RuleTraceStatus::Unknown,
                "运行时没有返回该目的 IP 的判定",
            ),
        }
    } else {
        stage(
            RuleTraceStage::Dns,
            RuleTraceStatus::Skipped,
            "未提供域名，且 eBPF 判定不可读，跳过 DNS/IP 规则解释",
        )
    };
    if blacklist_hit.is_some() {
        dns_stage = stage(
            RuleTraceStage::Dns,
            RuleTraceStatus::Skipped,
            "已被防火墙阻断，不再进入 DNS/代理",
        );
    }
    stages.push(dns_stage);

    // Final mark may come from DNS rule (domain query) or runtime verdict (IP).
    let effective_mark = dns_mark.or_else(|| {
        let dst = req.dst_ip()?;
        snapshot
            .runtime_verdict
            .as_ref()?
            .verdicts
            .iter()
            .find(|v| v.dst_ip == dst)
            .map(|v| v.effective_mark)
    });

    let redirect_flow = effective_mark
        .filter(|m| m.action() == FlowMarkAction::Redirect)
        .map(|m| m.flow_id() as u32);
    let redirect_targets =
        redirect_flow.map(|flow_id| flow_targets(snapshot, flow_id)).unwrap_or_default();
    let redirect_labels =
        redirect_targets.iter().map(|t| target_label(snapshot, t)).collect::<Vec<_>>();
    let redirect_is_proxy = redirect_targets.iter().any(target_is_proxy);

    let proxy_stage = if blacklist_hit.is_some() {
        stage(RuleTraceStage::Proxy, RuleTraceStatus::Skipped, "已被防火墙阻断")
    } else if effective_mark.is_some_and(|m| m.action() == FlowMarkAction::Drop) {
        stage(
            RuleTraceStage::Proxy,
            RuleTraceStatus::Blocked,
            "DNS/IP 规则 mark=drop，数据包被丢弃",
        )
    } else if is_proxy {
        stage(
            RuleTraceStage::Proxy,
            RuleTraceStatus::Matched,
            format!("流量交给代理出口：{}", target_labels.join("、")),
        )
    } else if let Some(redirect_flow) = redirect_flow {
        if redirect_is_proxy {
            stage(
                RuleTraceStage::Proxy,
                RuleTraceStatus::Matched,
                format!(
                    "mark=redirect -> Flow {redirect_flow}（代理出口：{}）",
                    redirect_labels.join("、")
                ),
            )
        } else {
            stage(
                RuleTraceStage::Proxy,
                RuleTraceStatus::Passed,
                format!(
                    "mark=redirect -> Flow {redirect_flow}（非代理出口：{}）",
                    redirect_labels.join("、")
                ),
            )
        }
    } else {
        stage(RuleTraceStage::Proxy, RuleTraceStatus::Passed, "未命中代理规则，按出口直连")
    };
    stages.push(proxy_stage);

    let mut unknown_reasons = Vec::new();
    if snapshot.runtime_match.is_none() {
        unknown_reasons.push("eBPF flow_match_map 不可读：Flow 命中为配置推导".to_string());
    }
    if blacklist_geo_unknown {
        unknown_reasons
            .push("防火墙黑名单含未展开的 GeoKey 规则：目的 IP 是否命中未证明".to_string());
    }
    if dns_geo_unknown {
        unknown_reasons.push(format!(
            "域名 {} 只命中未展开的 GeoKey DNS 规则：是否命中及 mark 未证明",
            req.dst_domain.as_deref().unwrap_or("").trim()
        ));
    }
    if req.dst_domain.is_some() && dst_ip.is_none() {
        unknown_reasons
            .push("只给了域名，未解析出目的 IP：DNS 后的路由与代理判定未覆盖".to_string());
    }
    if snapshot.runtime_verdict.is_none() && dst_ip.is_some() {
        unknown_reasons.push("eBPF verdict 不可读：目的 IP 的 mark/cache 一致性未证明".to_string());
    }
    if req.dst_ipv4.is_some() || req.dst_ipv6.is_some() {
        unknown_reasons
            .push("nft 默认 forward 策略不来自配置：本解释器只判定黑名单阻断".to_string());
    }

    let verdict = if blacklist_hit.is_some()
        || effective_mark.is_some_and(|m| m.action() == FlowMarkAction::Drop)
    {
        RuleTraceVerdict::Block
    } else if blacklist_geo_unknown || dns_geo_unknown {
        RuleTraceVerdict::Unknown
    } else if is_proxy || redirect_is_proxy {
        RuleTraceVerdict::Proxy
    } else if targets.is_empty() {
        RuleTraceVerdict::Unknown
    } else {
        RuleTraceVerdict::Allow
    };

    let blocked_by = if blacklist_hit.is_some() {
        Some("firewall.blacklist".to_string())
    } else if effective_mark.is_some_and(|m| m.action() == FlowMarkAction::Drop) {
        Some("dns_or_ip_rule.drop".to_string())
    } else {
        None
    };

    let summary = match verdict {
        RuleTraceVerdict::Block => {
            format!("阻断：{}", blocked_by.clone().unwrap_or_else(|| "规则命中".to_string()))
        }
        RuleTraceVerdict::Proxy => format!(
            "代理：{}",
            if (redirect_is_proxy || target_labels.is_empty()) && !redirect_labels.is_empty() {
                redirect_labels.join("、")
            } else {
                target_labels.join("、")
            }
        ),
        RuleTraceVerdict::Allow => {
            format!("放行：Flow {effective_flow_id} -> {}", target_labels.join("、"))
        }
        RuleTraceVerdict::Local => "本机投递".to_string(),
        RuleTraceVerdict::Unknown => "无法给出确定结论（见 unknown_reasons）".to_string(),
    };

    let egress = if redirect_is_proxy && !redirect_labels.is_empty() {
        redirect_labels.first().cloned()
    } else {
        target_labels.first().cloned().or_else(|| redirect_labels.first().cloned())
    };
    RuleTraceResponse {
        direction: req.direction,
        stages,
        final_verdict: RuleTraceFinal {
            verdict,
            summary,
            egress,
            blocked_by,
            unknown_reasons,
        },
        hints,
    }
}

fn evaluate_wan_to_lan(snapshot: &RuleTraceSnapshot, req: &RuleTraceRequest) -> RuleTraceResponse {
    let mut stages = Vec::new();
    let mut hints = Vec::new();

    stages.push(stage(
        RuleTraceStage::Flow,
        RuleTraceStatus::Skipped,
        "入向连接不经过 Flow 入口匹配",
    ));
    stages.push(stage(
        RuleTraceStage::Egress,
        RuleTraceStatus::Skipped,
        "入向出口由静态 NAT/端口转发决定",
    ));

    let mapping = static_nat_hit(snapshot, req);
    let source_rejected = mapping.is_some_and(|m| {
        if let Some(raw) = m.source_cidr.as_deref()
            && !raw.trim().is_empty()
            && let Some((net, prefix)) = parse_ipv4_cidr(raw)
            && let Some(src) = req.src_ipv4
        {
            return !ipv4_prefix_match(src, net, prefix);
        }
        false
    });

    let firewall_stage = if mapping.is_none() {
        stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Skipped,
            "未命中端口转发，无入向来源限制可判定",
        )
    } else if source_rejected {
        stage(
            RuleTraceStage::Firewall,
            RuleTraceStatus::Blocked,
            format!(
                "来源 {} 不在该转发规则允许的 source_cidr 内",
                req.src_ipv4.map(|i| i.to_string()).unwrap_or_else(|| "未知".to_string())
            ),
        )
    } else {
        stage(RuleTraceStage::Firewall, RuleTraceStatus::Passed, "来源未被端口转发的来源限制拒绝")
    };
    stages.push(firewall_stage);

    let mut target_ip: Option<Ipv4Addr> = None;
    let nat_stage = if req.dst_ipv6.is_some() {
        stage(
            RuleTraceStage::Nat,
            RuleTraceStatus::Unknown,
            "目的为 IPv6：IPv6 静态 NAT 未纳入本解释器，入向映射未证明",
        )
    } else if let Some(mapping) = mapping {
        let dst_port = req.dst_port.unwrap_or(0);
        let pair = mapping.mapping_pair_ports.iter().find(|p| p.wan_port == dst_port);
        let pair_text = pair
            .map(|p| format!("WAN {} -> LAN {}", p.wan_port, p.lan_port))
            .unwrap_or_else(|| "端口配对缺失".to_string());
        let target_text = mapping
            .lan_target
            .as_ref()
            .map(|t| nat_target_label(snapshot, t))
            .unwrap_or_else(|| "未配置 LAN 目标".to_string());
        if let Some(StaticNatV4Target::Address { ipv4 }) = &mapping.lan_target {
            target_ip = Some(*ipv4);
        } else if let Some(StaticNatV4Target::Device { device_id }) = &mapping.lan_target {
            target_ip = snapshot.devices.iter().find(|d| d.id == *device_id).and_then(|d| d.ipv4);
        }
        let mut s = stage(
            RuleTraceStage::Nat,
            RuleTraceStatus::Matched,
            format!(
                "命中静态 NAT「{}」：{pair_text} -> {target_text}",
                mapping.name.clone().unwrap_or_default()
            ),
        );
        s.rule_id = Some(mapping.id);
        s.rule_name = mapping.name.clone();
        s.details.push(detail(
            "WAN link",
            mapping.wan_link_id.map(|id| id.to_string()).unwrap_or_else(|| "未绑定".to_string()),
        ));
        s.details
            .push(detail("协议", req.protocol.clone().unwrap_or_else(|| "未指定".to_string())));
        s
    } else {
        stage(
            RuleTraceStage::Nat,
            RuleTraceStatus::Missing,
            "未命中静态 NAT 端口转发，入向连接没有 DNAT 目标",
        )
    };
    stages.push(nat_stage);
    stages.push(stage(RuleTraceStage::Dns, RuleTraceStatus::Skipped, "入向连接不经过 DNS 规则"));
    stages.push(stage(RuleTraceStage::Proxy, RuleTraceStatus::Skipped, "入向连接不经过代理出口"));

    if mapping.is_none() {
        hints.push(
            "未命中端口转发不等于一定丢弃：目的可能是面板/本机服务，需结合 nft input 链判定"
                .to_string(),
        );
    }

    let verdict = if source_rejected {
        RuleTraceVerdict::Block
    } else if mapping.is_some() {
        RuleTraceVerdict::Local
    } else {
        RuleTraceVerdict::Unknown
    };
    let summary = match verdict {
        RuleTraceVerdict::Block => "阻断：来源不满足端口转发的来源限制".to_string(),
        RuleTraceVerdict::Local => format!(
            "本机投递：静态 NAT 转发到 {}",
            target_ip.map(|i| i.to_string()).unwrap_or_else(|| "LAN 目标（未解析）".to_string())
        ),
        RuleTraceVerdict::Unknown => "未命中端口转发，无法确定入向投递目标".to_string(),
        _ => String::new(),
    };
    let mut unknown_reasons = Vec::new();
    if req.dst_ipv6.is_some() {
        unknown_reasons.push(
            "目的为 IPv6：IPv6 静态 NAT 未纳入本解释器（只匹配 IPv4 静态 NAT），入向映射未证明"
                .to_string(),
        );
    }
    if mapping.is_some() && target_ip.is_none() {
        unknown_reasons.push("静态 NAT 的 LAN 目标未能解析出 IPv4".to_string());
    } else if mapping.is_none() && req.dst_ipv6.is_none() {
        unknown_reasons
            .push("入向默认策略（nft input/forward）不来自配置，未在本解释器内判定".to_string());
    }

    RuleTraceResponse {
        direction: req.direction,
        stages,
        final_verdict: RuleTraceFinal {
            verdict,
            summary,
            egress: target_ip.map(|i| i.to_string()),
            blocked_by: source_rejected.then(|| "static_nat.source_cidr".to_string()),
            unknown_reasons,
        },
        hints,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::config_service::static_nat::config4::NatRuleOwner;
    use landscape_common::dns::config::DnsUpstreamConfig;
    use landscape_common::dns::rule::{DomainConfig, DomainMatchType};
    use landscape_common::flow::api::ApiWeightedFlowTarget;
    use landscape_common::flow::config::{FlowEntryRule, FlowTarget, WeightedFlowTarget};
    use landscape_common::net::MacAddr;
    use landscape_common::wan_link::WanLinkNatConfig;
    use landscape_common::wan_service::firewall::blacklist::FirewallBlacklistConfig;

    fn mac() -> MacAddr {
        MacAddr(0xbc, 0x24, 0x11, 0xde, 0x6f, 0x30)
    }

    fn link(id: Uuid, name: &str, iface: &str, nat: bool) -> WanLinkConfig {
        WanLinkConfig {
            id,
            name: name.to_string(),
            isp: String::new(),
            rated_mbps: 0,
            attach_iface_name: iface.to_string(),
            link_chain_id: 1,
            kind: Default::default(),
            v4: Default::default(),
            pd: Default::default(),
            nat: WanLinkNatConfig { enable: nat, ..Default::default() },
            firewall: Default::default(),
            mss: Default::default(),
            health_check: Default::default(),
            update_at: 0.0,
        }
    }

    fn flow(flow_id: u32, rules: Vec<FlowEntryRule>, target: Uuid) -> FlowConfig {
        FlowConfig {
            id: Uuid::new_v4(),
            enable: true,
            flow_id,
            flow_match_rules: rules,
            flow_targets: vec![WeightedFlowTarget::new(
                FlowTarget::Interface { link_id: target, name: String::new() },
                1,
            )],
            name: format!("flow-{flow_id}"),
            remark: String::new(),
            update_at: 0.0,
        }
    }

    fn snapshot(flows: Vec<FlowConfig>, links: Vec<WanLinkConfig>) -> RuleTraceSnapshot {
        RuleTraceSnapshot {
            flows,
            default_targets: vec![ApiWeightedFlowTarget {
                target: ApiFlowTarget::Interface { link_id: MIHOMO_TUN_LINK_ID },
                weight: 1,
            }],
            links,
            blacklists: vec![],
            static_nat4: vec![],
            dns_rules: vec![],
            upstreams: vec![],
            devices: vec![],
            runtime_match: None,
            runtime_verdict: None,
            now: 1_000.0,
        }
    }

    fn request(
        src_mac: Option<MacAddr>,
        src_v4: Option<Ipv4Addr>,
        dst: Ipv4Addr,
    ) -> RuleTraceRequest {
        RuleTraceRequest {
            src_ipv4: src_v4,
            src_ipv6: None,
            src_mac,
            dst_ipv4: Some(dst),
            dst_ipv6: None,
            dst_domain: None,
            dst_port: None,
            protocol: None,
            direction: RuleTraceDirection::LanToWan,
            wan_link_id: None,
        }
    }

    fn runtime_match(flow_id: u32) -> FlowMatchResult {
        FlowMatchResult {
            flow_id_by_mac: None,
            flow_id_by_ip: Some(flow_id),
            flow_id_by_ipv4: Some(flow_id),
            flow_id_by_ipv6: Some(flow_id),
            effective_flow_id: flow_id,
            effective_flow_id_v4: flow_id,
            effective_flow_id_v6: flow_id,
            effective_flow_source: FlowMatchSource::Ipv4,
            effective_flow_source_v4: FlowMatchSource::Ipv4,
            effective_flow_source_v6: FlowMatchSource::Ipv4,
        }
    }

    #[test]
    fn mac_flow_beats_default_and_reports_wan_egress() {
        let wan = Uuid::new_v4();
        let flows = vec![flow(
            7,
            vec![FlowEntryRule {
                qos: None,
                mode: FlowEntryMatchMode::Mac { mac_addr: mac() },
            }],
            wan,
        )];
        let snap = snapshot(flows, vec![link(wan, "WAN", "ens18", true)]);
        let resp = evaluate(&snap, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Allow);
        assert_eq!(resp.stages[0].status, RuleTraceStatus::Matched);
        assert_eq!(resp.stages[0].rule_name.as_deref(), Some("flow-7"));
        assert!(resp.stages[0].summary.contains("Flow 7"));
        assert_eq!(resp.stages[1].status, RuleTraceStatus::Matched);
        assert_eq!(resp.stages[3].status, RuleTraceStatus::Matched); // NAT
    }

    #[test]
    fn ip_prefix_beats_mac_and_honours_longest_prefix() {
        let wan = Uuid::new_v4();
        let flows = vec![
            flow(
                3,
                vec![FlowEntryRule {
                    qos: None,
                    mode: FlowEntryMatchMode::Ip {
                        ip: IpAddr::V4("192.168.0.0".parse().unwrap()),
                        prefix_len: 16,
                    },
                }],
                wan,
            ),
            flow(
                9,
                vec![FlowEntryRule {
                    qos: None,
                    mode: FlowEntryMatchMode::Ip {
                        ip: IpAddr::V4("192.168.5.0".parse().unwrap()),
                        prefix_len: 24,
                    },
                }],
                wan,
            ),
            flow(
                11,
                vec![FlowEntryRule {
                    qos: None,
                    mode: FlowEntryMatchMode::Mac { mac_addr: mac() },
                }],
                wan,
            ),
        ];
        let snap = snapshot(flows, vec![link(wan, "WAN", "ens18", false)]);
        let resp = evaluate(
            &snap,
            &request(
                Some(mac()),
                Some("192.168.5.35".parse().unwrap()),
                "1.1.1.1".parse().unwrap(),
            ),
        );
        assert!(resp.stages[0].summary.contains("Flow 9"));
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Allow);
        assert_eq!(resp.stages[3].status, RuleTraceStatus::Passed); // NAT disabled
    }

    #[test]
    fn blacklist_blocks_before_nat_and_dns() {
        let mut snap = snapshot(vec![], vec![]);
        snap.blacklists = vec![FirewallBlacklistConfig {
            id: Uuid::new_v4(),
            name: Some("test".to_string()),
            enable: true,
            source: vec![FirewallBlacklistSource::Config(
                landscape_common::flow::ip_mark::IpConfig {
                    ip: IpAddr::V4("203.0.113.0".parse().unwrap()),
                    prefix: 24,
                },
            )],
            remark: String::new(),
            update_at: 0.0,
            expires_at: None,
        }];
        let resp = evaluate(&snap, &request(Some(mac()), None, "203.0.113.9".parse().unwrap()));
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Block);
        assert_eq!(resp.stages[2].status, RuleTraceStatus::Blocked);
        assert_eq!(resp.stages[2].rule_name.as_deref(), Some("test"));
        assert_eq!(resp.stages[3].status, RuleTraceStatus::Skipped); // NAT
        assert_eq!(resp.stages[4].status, RuleTraceStatus::Skipped); // DNS
    }

    #[test]
    fn inbound_nat_hits_and_resolves_device_target() {
        let wan = Uuid::new_v4();
        let device_id = Uuid::new_v4();
        let mut snap = snapshot(vec![], vec![link(wan, "WAN", "ens18", true)]);
        snap.devices = vec![EnrolledDevice {
            id: device_id,
            update_at: 0.0,
            iface_name: Some("br-lan".to_string()),
            name: "debian".to_string(),
            fake_name: None,
            remark: None,
            hostname: Some("debian".to_string()),
            mac: mac(),
            ipv4: Some("192.168.5.35".parse().unwrap()),
            ipv6: None,
            tag: vec![],
            dhcp_custom_options: vec![],
            dhcp_filter_options: vec![],
        }];
        snap.static_nat4 = vec![StaticNatMappingV4Config {
            id: Uuid::new_v4(),
            name: Some("web".to_string()),
            enable: true,
            remark: String::new(),
            wan_link_id: Some(wan),
            wan_iface_name: None,
            mapping_pair_ports: vec![
                landscape_common::config_service::static_nat::config::StaticMapPair {
                    wan_port: 18080,
                    lan_port: 80,
                },
            ],
            lan_target: Some(StaticNatV4Target::Device { device_id }),
            l4_protocols: vec![6],
            source_cidr: None,
            owner: NatRuleOwner::Manual,
            full_port: false,
            update_at: 0.0,
        }];
        let mut req = request(None, None, "10.0.0.220".parse().unwrap());
        req.direction = RuleTraceDirection::WanToLan;
        req.dst_port = Some(18080);
        req.protocol = Some("tcp".to_string());
        req.wan_link_id = Some(wan);
        let resp = evaluate(&snap, &req);
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Local);
        assert_eq!(resp.final_verdict.egress.as_deref(), Some("192.168.5.35"));
        assert_eq!(resp.stages[2].status, RuleTraceStatus::Passed); // firewall
        assert_eq!(resp.stages[3].status, RuleTraceStatus::Matched); // nat
        assert_eq!(resp.stages[3].rule_name.as_deref(), Some("web"));
        assert_eq!(resp.stages[0].status, RuleTraceStatus::Skipped); // flow
        assert_eq!(resp.stages[1].status, RuleTraceStatus::Skipped); // egress
        assert_eq!(resp.stages[4].status, RuleTraceStatus::Skipped); // dns
        assert_eq!(resp.stages[5].status, RuleTraceStatus::Skipped); // proxy
    }

    #[test]
    fn inbound_source_cidr_rejects_outsider() {
        let wan = Uuid::new_v4();
        let mut snap = snapshot(vec![], vec![link(wan, "WAN", "ens18", true)]);
        snap.static_nat4 = vec![StaticNatMappingV4Config {
            id: Uuid::new_v4(),
            name: Some("web".to_string()),
            enable: true,
            remark: String::new(),
            wan_link_id: Some(wan),
            wan_iface_name: None,
            mapping_pair_ports: vec![
                landscape_common::config_service::static_nat::config::StaticMapPair {
                    wan_port: 18080,
                    lan_port: 80,
                },
            ],
            lan_target: Some(StaticNatV4Target::Address { ipv4: "192.168.5.35".parse().unwrap() }),
            l4_protocols: vec![6],
            source_cidr: Some("198.51.100.0/24".to_string()),
            owner: NatRuleOwner::Manual,
            full_port: false,
            update_at: 0.0,
        }];
        let mut req = request(
            Some(mac()),
            Some("203.0.113.5".parse().unwrap()),
            "10.0.0.220".parse().unwrap(),
        );
        req.direction = RuleTraceDirection::WanToLan;
        req.dst_port = Some(18080);
        req.protocol = Some("tcp".to_string());
        req.wan_link_id = Some(wan);
        let resp = evaluate(&snap, &req);
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Block);
        assert_eq!(resp.final_verdict.blocked_by.as_deref(), Some("static_nat.source_cidr"));
        assert_eq!(resp.stages[2].status, RuleTraceStatus::Blocked);
        assert_eq!(resp.stages[3].status, RuleTraceStatus::Matched); // NAT stays matched
        assert_eq!(resp.stages[3].rule_name.as_deref(), Some("web"));
    }

    #[test]
    fn domain_dns_rule_matches_and_redirects_to_proxy() {
        let wan = Uuid::new_v4();
        let proxy_flow = 5;
        let dns_rule_id = Uuid::new_v4();
        let upstream_id = Uuid::new_v4();
        let mut snap = snapshot(
            vec![flow(proxy_flow, vec![], MIHOMO_TUN_LINK_ID)],
            vec![link(wan, "WAN", "ens18", true)],
        );
        snap.default_targets = vec![];
        snap.dns_rules = vec![DNSRuleConfig {
            id: dns_rule_id,
            name: "proxy-domain".to_string(),
            index: 1,
            enable: true,
            filter: Default::default(),
            upstream_id,
            mark: FlowMark::new(FlowMarkAction::Redirect, proxy_flow as u8, false),
            source: vec![RuleSource::Config(DomainConfig {
                match_type: DomainMatchType::Domain,
                value: "example.com".to_string(),
            })],
            flow_id: 0,
            update_at: 0.0,
        }];
        snap.upstreams = vec![DnsUpstreamConfig {
            id: upstream_id,
            name: Some("up".to_string()),
            remark: String::new(),
            mode: Default::default(),
            ips: vec!["1.1.1.1".parse().unwrap()],
            port: None,
            enable_ip_validation: None,
            use_experimental_pool: None,
            bind_config: Default::default(),
            update_at: 0.0,
        }];
        let mut req = request(Some(mac()), None, "1.1.1.1".parse().unwrap());
        req.dst_ipv4 = None;
        req.dst_domain = Some("sub.example.com".to_string());
        let resp = evaluate(&snap, &req);
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Proxy);
        let dns = &resp.stages[4];
        assert_eq!(dns.status, RuleTraceStatus::Matched);
        assert_eq!(dns.rule_name.as_deref(), Some("proxy-domain"));
        assert!(dns.summary.contains("proxy-domain"));
        assert!(resp.final_verdict.summary.contains("mihomo-tun"));
        assert_eq!(resp.final_verdict.egress.as_deref(), Some("mihomo-tun（应用 TUN）"));
        assert_eq!(resp.stages[5].status, RuleTraceStatus::Matched);
    }

    #[test]
    fn default_flow_without_scope_egress_is_unknown_not_allow() {
        let mut snap = snapshot(vec![], vec![]);
        snap.default_targets = vec![];
        let resp = evaluate(&snap, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        assert_eq!(resp.final_verdict.verdict, RuleTraceVerdict::Unknown);
        assert_eq!(resp.stages[0].status, RuleTraceStatus::Missing);
        assert_eq!(resp.stages[1].status, RuleTraceStatus::Missing);
    }

    #[test]
    fn stage_order_and_direction_skip_semantics() {
        let snap = snapshot(vec![], vec![]);
        let outbound = evaluate(&snap, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        let stages = outbound.stages.iter().map(|s| s.stage).collect::<Vec<_>>();
        assert_eq!(
            stages,
            vec![
                RuleTraceStage::Flow,
                RuleTraceStage::Egress,
                RuleTraceStage::Firewall,
                RuleTraceStage::Nat,
                RuleTraceStage::Dns,
                RuleTraceStage::Proxy,
            ]
        );

        let mut req = request(None, None, "10.0.0.220".parse().unwrap());
        req.direction = RuleTraceDirection::WanToLan;
        req.dst_port = Some(18080);
        req.protocol = Some("tcp".to_string());
        let inbound = evaluate(&snap, &req);
        let got = inbound.stages.iter().map(|s| (s.stage, s.status)).collect::<Vec<_>>();
        assert_eq!(
            got,
            vec![
                (RuleTraceStage::Flow, RuleTraceStatus::Skipped),
                (RuleTraceStage::Egress, RuleTraceStatus::Skipped),
                (RuleTraceStage::Firewall, RuleTraceStatus::Skipped),
                (RuleTraceStage::Nat, RuleTraceStatus::Missing),
                (RuleTraceStage::Dns, RuleTraceStatus::Skipped),
                (RuleTraceStage::Proxy, RuleTraceStatus::Skipped),
            ]
        );
    }

    #[test]
    fn same_prefix_prefers_lower_flow_id_and_default_flow_uses_scope_targets() {
        let wan_a = Uuid::new_v4();
        let wan_b = Uuid::new_v4();
        let prefix_rule = || FlowEntryRule {
            qos: None,
            mode: FlowEntryMatchMode::Ip {
                ip: IpAddr::V4("192.168.5.0".parse().unwrap()),
                prefix_len: 24,
            },
        };
        let flows = vec![flow(12, vec![prefix_rule()], wan_b), flow(5, vec![prefix_rule()], wan_a)];
        let snap = snapshot(
            flows,
            vec![link(wan_a, "WAN-A", "ens18", false), link(wan_b, "WAN-B", "ens19", false)],
        );
        let resp = evaluate(
            &snap,
            &request(
                Some(mac()),
                Some("192.168.5.35".parse().unwrap()),
                "1.1.1.1".parse().unwrap(),
            ),
        );
        assert!(resp.stages[0].summary.contains("Flow 5"));
        assert_eq!(resp.stages[0].rule_name.as_deref(), Some("flow-5"));
        assert!(resp.stages[1].summary.contains("WAN-A（ens18）"));

        let snap_default = snapshot(vec![], vec![]);
        let out = evaluate(&snap_default, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        assert_eq!(out.stages[0].status, RuleTraceStatus::Missing);
        assert_eq!(out.stages[1].status, RuleTraceStatus::Matched);
        assert!(out.stages[1].summary.contains("mihomo-tun（应用 TUN）"));
        assert_eq!(out.final_verdict.verdict, RuleTraceVerdict::Proxy);
    }

    #[test]
    fn runtime_effective_flow_overrides_config_and_reports_hint() {
        let wan = Uuid::new_v4();
        let flows = vec![
            flow(
                7,
                vec![FlowEntryRule {
                    qos: None,
                    mode: FlowEntryMatchMode::Mac { mac_addr: mac() },
                }],
                wan,
            ),
            flow(9, vec![], wan),
        ];
        let mut snap = snapshot(flows, vec![link(wan, "WAN", "ens18", false)]);
        snap.runtime_match = Some(runtime_match(9));
        let out = evaluate(&snap, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        assert!(out.stages[0].summary.contains("Flow 9"));
        assert_eq!(out.stages[0].rule_name.as_deref(), Some("flow-9"));
        assert!(out.hints.iter().any(|h| h.contains("运行时命中 Flow 9，配置推导为 Flow 7")));
        assert!(out.stages[0].details.iter().any(|d| d.label.contains("运行时命中方式")));
        assert!(!out.stages[0].details.iter().any(|d| d.value.contains("按配置推导")));
    }

    #[test]
    fn unreadable_runtime_marks_config_derivation_not_fact() {
        let wan = Uuid::new_v4();
        let flows = vec![flow(
            7,
            vec![FlowEntryRule {
                qos: None,
                mode: FlowEntryMatchMode::Mac { mac_addr: mac() },
            }],
            wan,
        )];
        let snap = snapshot(flows, vec![link(wan, "WAN", "ens18", false)]);
        let out = evaluate(&snap, &request(Some(mac()), None, "1.1.1.1".parse().unwrap()));
        assert!(out.stages[0].details.iter().any(|d| d.value.contains("按配置推导")));
        assert!(
            out.final_verdict.unknown_reasons.iter().any(|r| r.contains("flow_match_map 不可读"))
        );
        assert!(!out.hints.iter().any(|h| h.contains("运行时命中 Flow")));
    }

    fn geo_key() -> landscape_common::config_service::geo::config::GeoConfigKey {
        landscape_common::config_service::geo::config::GeoConfigKey {
            name: "geoip".to_string(),
            key: "cn".to_string(),
            inverse: false,
            attribute_key: None,
        }
    }

    #[test]
    fn unexpanded_geo_key_blacklist_is_unknown_not_miss() {
        let mut snap = snapshot(vec![], vec![]);
        snap.blacklists = vec![FirewallBlacklistConfig {
            id: Uuid::new_v4(),
            name: Some("geo-block".to_string()),
            enable: true,
            source: vec![FirewallBlacklistSource::GeoKey(geo_key())],
            remark: String::new(),
            update_at: 0.0,
            expires_at: None,
        }];
        let out = evaluate(&snap, &request(Some(mac()), None, "1.2.3.4".parse().unwrap()));
        assert_eq!(out.stages[2].status, RuleTraceStatus::Unknown);
        assert_eq!(out.final_verdict.verdict, RuleTraceVerdict::Unknown);
        assert!(out.final_verdict.unknown_reasons.iter().any(|r| r.contains("GeoKey")));
    }

    #[test]
    fn unexpanded_geo_key_dns_rule_is_unknown_with_reason() {
        let rule_id = Uuid::new_v4();
        let mut snap = snapshot(vec![], vec![]);
        snap.dns_rules = vec![DNSRuleConfig {
            id: rule_id,
            name: "geo-dns".to_string(),
            index: 1,
            enable: true,
            filter: Default::default(),
            upstream_id: Uuid::new_v4(),
            mark: FlowMark::new(FlowMarkAction::Redirect, 5, false),
            source: vec![RuleSource::GeoKey(geo_key())],
            flow_id: 0,
            update_at: 0.0,
        }];
        let mut req = request(Some(mac()), None, "1.1.1.1".parse().unwrap());
        req.dst_ipv4 = None;
        req.dst_domain = Some("example.org".to_string());
        let out = evaluate(&snap, &req);
        assert_eq!(out.stages[4].status, RuleTraceStatus::Unknown);
        assert_eq!(out.stages[4].rule_id, Some(rule_id));
        assert_eq!(out.final_verdict.verdict, RuleTraceVerdict::Unknown);
        assert!(out.final_verdict.unknown_reasons.iter().any(|r| r.contains("GeoKey DNS")));
        assert!(out.final_verdict.unknown_reasons.iter().any(|r| r.contains("只给了域名")));
    }

    #[test]
    fn inbound_ipv6_marks_static_nat_v6_uncovered_in_unknown_reasons() {
        let snap = snapshot(vec![], vec![]);
        let mut req = request(None, None, "10.0.0.220".parse().unwrap());
        req.direction = RuleTraceDirection::WanToLan;
        req.dst_ipv4 = None;
        req.dst_ipv6 = Some("2001:db8::220".parse().unwrap());
        req.dst_port = Some(18080);
        req.protocol = Some("tcp".to_string());
        let out = evaluate(&snap, &req);
        assert_eq!(out.stages[3].status, RuleTraceStatus::Unknown);
        assert_eq!(out.final_verdict.verdict, RuleTraceVerdict::Unknown);
        assert!(out.final_verdict.unknown_reasons.iter().any(|r| r.contains("IPv6 静态 NAT")));
    }
}
