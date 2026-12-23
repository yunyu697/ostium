//! 一键 DMZ：把 WAN 上剩下的端口全给一台 LAN 主机。
//!
//! 实现上就是静态 NAT4 表里唯一一条 `owner = dmz` + `full_port = true` 的行，
//! 数据面在 WAN 入向 lookup miss 时兜底（见 `landscape-ebpf/src/bpf/nat_v4/dmz.h`）。
//! 这里只负责「一条规则的增删改」与「目标地址必须可信」这两件事：
//! 目标必须是本机 LAN 网段内的单播地址，不能是路由器自己 —— 指向自己的 DMZ
//! 会把入向包交给本机协议栈，表现是「开关打开了但外面连不进来」且没有任何报错。

use std::net::Ipv4Addr;

use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use landscape_common::config_service::static_nat::config4::{
    NatRuleOwner, StaticNatMappingV4Config, StaticNatV4Target,
};
use landscape_common::config_service::static_nat::error::StaticNatError;
use landscape_common::service::controller::ConfigStoreController;
use landscape_common::utils::id::gen_database_uuid;
use landscape_common::utils::time::get_f64_timestamp;

use crate::LandscapeApp;
use crate::api::{JsonBody, LandscapeApiResp};
use crate::error::LandscapeApiResult;
use crate::upnp::ipv4_in_cidr;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;

/// DMZ 不接管的端口下界：1024 以下是路由器自己的管理面（80/443/22/DNS/DHCP…）。
const DMZ_EXCLUDED_BELOW: u16 = 1024;

pub fn get_dmz_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(get_dmz, put_dmz, delete_dmz))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DmzView {
    pub enabled: bool,
    /// 当前 DMZ 目标；`None` = 未启用。
    pub target_ip: Option<String>,
    /// 背后那条静态 NAT4 规则的 id；`None` = 没有规则行。
    pub rule_id: Option<String>,
    /// 明确不转发的端口下界（< 该值的端口属于路由器自身）。
    pub excluded_below: u16,
    /// 显式规则占用的端口也会被排除，这里给出数量方便界面说明。
    pub excluded_by_rules: usize,
}

impl DmzView {
    fn from_rule(rule: Option<StaticNatMappingV4Config>, excluded_by_rules: usize) -> Self {
        let target_ip = rule.as_ref().and_then(|rule| match rule.lan_target.as_ref() {
            Some(StaticNatV4Target::Address { ipv4 }) if rule.enable => Some(ipv4.to_string()),
            _ => None,
        });
        Self {
            enabled: target_ip.is_some(),
            target_ip,
            rule_id: rule.as_ref().map(|rule| rule.id.to_string()),
            excluded_below: DMZ_EXCLUDED_BELOW,
            excluded_by_rules,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DmzUpdate {
    pub enabled: bool,
    /// `enabled = true` 时必填；关闭时忽略。
    #[serde(default)]
    pub target_ip: Option<String>,
}

#[utoipa::path(
    get,
    path = "/dmz",
    tag = "UPnP",
    responses((status = 200, description = "Success", body = CommonApiResp<DmzView>))
)]
async fn get_dmz(State(state): State<LandscapeApp>) -> LandscapeApiResult<DmzView> {
    LandscapeApiResp::success(dmz_view(&state).await?)
}

#[utoipa::path(
    put,
    path = "/dmz",
    tag = "UPnP",
    request_body = DmzUpdate,
    responses(
        (status = 200, description = "Success", body = CommonApiResp<DmzView>),
        (status = 422, description = "Target is not a usable LAN host address")
    )
)]
async fn put_dmz(
    State(state): State<LandscapeApp>,
    JsonBody(update): JsonBody<DmzUpdate>,
) -> LandscapeApiResult<DmzView> {
    let service = state.managed.static_nat4_mapping_service.clone();
    let existing = dmz_rules(&state).await?;

    if !update.enabled {
        for rule in existing {
            service.delete(rule.id).await?;
        }
        return LandscapeApiResp::success(dmz_view(&state).await?);
    }

    let raw =
        update.target_ip.as_deref().map(str::trim).filter(|raw| !raw.is_empty()).ok_or_else(
            || StaticNatError::InvalidTarget("DMZ 需要指定一个目标 IPv4 地址".into()),
        )?;
    let target: Ipv4Addr = raw
        .parse()
        .map_err(|_| StaticNatError::InvalidTarget(format!("`{raw}` 不是合法的 IPv4 地址")))?;
    validate_target(&state, target).await?;

    // 一条就够：拿到既有行就原地改目标，没有就建一条。
    let mut config = match existing.into_iter().next() {
        Some(rule) => rule,
        None => new_dmz_rule(),
    };
    config.lan_target = Some(StaticNatV4Target::address(target));
    config.enable = true;
    // 刻意不动 `update_at`：`checked_set` 是乐观锁，要拿库里那一版的版本号回写。
    // 这里如果自己盖一个新时间戳，第二次「改目标」必然被判 `config.conflict`，
    // 表现为 DMZ 只能开第一次、之后怎么点都 409。

    service.checked_set(config).await?;
    LandscapeApiResp::success(dmz_view(&state).await?)
}

#[utoipa::path(
    delete,
    path = "/dmz",
    tag = "UPnP",
    responses((status = 200, description = "Success", body = CommonApiResp<DmzView>))
)]
async fn delete_dmz(State(state): State<LandscapeApp>) -> LandscapeApiResult<DmzView> {
    let service = state.managed.static_nat4_mapping_service.clone();
    for rule in dmz_rules(&state).await? {
        service.delete(rule.id).await?;
    }
    LandscapeApiResp::success(dmz_view(&state).await?)
}

fn new_dmz_rule() -> StaticNatMappingV4Config {
    StaticNatMappingV4Config {
        id: gen_database_uuid(),
        name: Some("DMZ".to_string()),
        enable: true,
        remark: "one-key DMZ: every WAN port not claimed elsewhere".to_string(),
        wan_link_id: None,
        wan_iface_name: None,
        mapping_pair_ports: Vec::new(),
        lan_target: None,
        // 入向只有 TCP/UDP 有意义；ICMP 仍然归路由器自己。
        l4_protocols: vec![6, 17],
        source_cidr: None,
        owner: NatRuleOwner::Dmz,
        full_port: true,
        update_at: get_f64_timestamp(),
    }
}

async fn dmz_rules(
    state: &LandscapeApp,
) -> Result<Vec<StaticNatMappingV4Config>, crate::error::LandscapeApiError> {
    let rules = state.managed.static_nat4_mapping_service.list().await?;
    Ok(rules.into_iter().filter(|rule| rule.owner == NatRuleOwner::Dmz).collect())
}

async fn dmz_view(state: &LandscapeApp) -> Result<DmzView, crate::error::LandscapeApiError> {
    let all = state.managed.static_nat4_mapping_service.list().await?;
    let excluded_by_rules = all
        .iter()
        .filter(|rule| rule.owner != NatRuleOwner::Dmz)
        .map(|rule| rule.mapping_pair_ports.len())
        .sum();
    let rule = all.into_iter().find(|rule| rule.owner == NatRuleOwner::Dmz);
    Ok(DmzView::from_rule(rule, excluded_by_rules))
}

/// 目标必须是本机 LAN 网段里的单播主机地址。
async fn validate_target(
    state: &LandscapeApp,
    target: Ipv4Addr,
) -> Result<(), crate::error::LandscapeApiError> {
    if target.is_unspecified()
        || target.is_loopback()
        || target.is_multicast()
        || target.is_link_local()
        || target == Ipv4Addr::BROADCAST
    {
        return Err(StaticNatError::InvalidTarget(format!("{target} 不是可用的单播地址")).into());
    }

    let cidrs = state.route_service.get_ipv4_lan_cidrs().await;
    if cidrs.is_empty() {
        return Err(StaticNatError::InvalidTarget(
            "还没有识别到 LAN 网段，无法确认目标属于内网".to_string(),
        )
        .into());
    }

    let Some((network, prefix)) =
        cidrs.iter().copied().find(|(net, prefix)| ipv4_in_cidr(target, *net, *prefix))
    else {
        return Err(StaticNatError::InvalidTarget(format!(
            "{target} 不在任何 LAN 网段内（{}）",
            cidrs
                .iter()
                .map(|(net, prefix)| format!("{net}/{prefix}"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
        .into());
    };

    if prefix <= 30 {
        let mask = u32::MAX << (32 - prefix);
        let network_addr = Ipv4Addr::from(u32::from(network) & mask);
        let broadcast = Ipv4Addr::from(u32::from(network_addr) | !mask);
        if target == network_addr || target == broadcast {
            return Err(StaticNatError::InvalidTarget(format!(
                "{target} 是网段地址或广播地址，不能作为 DMZ 目标"
            ))
            .into());
        }
    }

    // 指向路由器自己 = 入向包被本机收下，外部永远连不到那台设备。
    let own = state.route_service.get_ipv4_lan_hosts().await;
    if own.contains(&target) {
        return Err(StaticNatError::InvalidTarget(format!(
            "{target} 是路由器自己的 LAN 地址，DMZ 必须指向内网中的另一台设备"
        ))
        .into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rule_is_a_single_full_port_dmz_row() {
        let rule = new_dmz_rule();
        assert_eq!(rule.owner, NatRuleOwner::Dmz);
        assert!(rule.full_port);
        assert!(rule.mapping_pair_ports.is_empty());
        assert_eq!(rule.l4_protocols, vec![6, 17]);
    }

    #[test]
    fn view_reports_disabled_without_a_rule() {
        let view = DmzView::from_rule(None, 3);
        assert!(!view.enabled);
        assert!(view.target_ip.is_none());
        assert!(view.rule_id.is_none());
        assert_eq!(view.excluded_by_rules, 3);
    }

    #[test]
    fn view_reports_the_target_of_an_enabled_rule() {
        let mut rule = new_dmz_rule();
        rule.lan_target = Some(StaticNatV4Target::address(Ipv4Addr::new(192, 168, 1, 20)));
        let view = DmzView::from_rule(Some(rule), 0);
        assert!(view.enabled);
        assert_eq!(view.target_ip.as_deref(), Some("192.168.1.20"));
    }
}
