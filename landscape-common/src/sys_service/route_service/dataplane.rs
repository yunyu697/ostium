//! System route table sync: push LAN prefixes and per-flow WAN target
//! slots into the eBPF route maps, sync the kernel default route, and
//! invalidate verdict caches.

use std::net::{Ipv4Addr, Ipv6Addr};

use crate::config::FlowId;

use super::{LanRouteInfo, RouteTargetInfo, WanRouteTarget};

/// 读取内核 IPv4 默认路由的下一跳集合（`via` 网关可为空，点对点链路只写 `dev`）。
/// 命令失败返回 `None`，调用方按「内核状态未知」处理。
pub(crate) async fn read_kernel_default_ipv4() -> Option<Vec<(Option<Ipv4Addr>, String)>> {
    let output = tokio::process::Command::new("ip")
        .args(["-4", "route", "show", "default"])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(parse_kernel_default_ipv4(&String::from_utf8_lossy(&output.stdout)))
}

/// 解析 `ip -4 route show default`：单下一跳是
/// `default via G dev I proto static metric 100`，多下一跳是
/// `default proto static nexthop via G1 dev I1 weight 1 nexthop via G2 dev I2 weight 1`。
pub(crate) fn parse_kernel_default_ipv4(text: &str) -> Vec<(Option<Ipv4Addr>, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        // 只认默认路由行：`ip route show default` 理论上只吐这一种，但过滤掉别的
        // 行才不至于把 `10.0.0.0/24 dev ens18` 当成默认路由。
        if !line.trim_start().starts_with("default") {
            continue;
        }
        for segment in line.split("nexthop") {
            let tokens: Vec<&str> = segment.split_whitespace().collect();
            let mut gateway = None;
            let mut dev = None;
            let mut index = 0;
            while index < tokens.len() {
                match tokens[index] {
                    "via" => {
                        gateway = tokens.get(index + 1).and_then(|value| value.parse().ok());
                        index += 2;
                    }
                    "dev" => {
                        dev = tokens.get(index + 1).map(|value| value.to_string());
                        index += 2;
                    }
                    _ => index += 1,
                }
            }
            if let Some(dev) = dev {
                out.push((gateway, dev));
            }
        }
    }
    out
}

/// eBPF capability for the IP route service.
#[async_trait::async_trait]
pub trait RouteTableDataplane: Send + Sync {
    /// Add or update a LAN route entry (also invalidates the LAN
    /// verdict cache when the entry changes).
    fn add_lan_route(&self, info: LanRouteInfo);

    /// Remove a LAN route entry.
    fn del_lan_route(&self, info: LanRouteInfo);

    /// Replace the IPv4 WAN target slots of `flow_id` with the weighted
    /// `targets`.
    fn replace_wan_slots_v4(&self, flow_id: FlowId, targets: &[(WanRouteTarget, u32)]);

    /// Replace the IPv6 WAN target slots of `flow_id`.
    fn replace_wan_slots_v6(&self, flow_id: FlowId, targets: &[(WanRouteTarget, u32)]);

    /// Drop all IPv4 WAN target slots of `flow_id`.
    fn del_wan_slots_v4(&self, flow_id: FlowId);

    /// Drop all IPv6 WAN target slots of `flow_id`.
    fn del_wan_slots_v6(&self, flow_id: FlowId);

    /// Replace the LAN-only default slots. Only `tc_lan_ingress` consults
    /// these; WAN egress keeps using `replace_wan_slots_v4(0, ..)`.
    fn replace_lan_default_slots_v4(&self, _targets: &[(WanRouteTarget, u32)]) {}

    /// Drop the LAN-only default slots, falling back to the normal flow-0
    /// target.
    fn del_lan_default_slots_v4(&self) {}

    /// Arm (`true`) or disarm (`false`) the deliberate LAN break switch: while
    /// armed, LAN-originated flow-0 traffic is dropped instead of following
    /// any WAN target. Used by scopes whose `fallback_action=drop`.
    ///
    /// `allow_v4` / `allow_v6` are the router's own LAN addresses: those packets
    /// never reach a WAN and stay reachable while the switch is armed, so the
    /// panel and DNS remain usable to undo the dark scope. Both families get
    /// their own exemption set, because a v6-only client cannot fall back to
    /// the v4 list.
    fn set_lan_default_drop(&self, _on: bool, _allow_v4: &[Ipv4Addr], _allow_v6: &[Ipv6Addr]) {}

    /// Replace the kernel IPv4 default route with the weighted nexthops
    /// derived from the WAN route state; an empty slice leaves the kernel
    /// default route untouched (landscape never deletes a route it may not
    /// own). Returns `false` when the sync failed and should be retried.
    async fn sync_kernel_default_ipv4(&self, nexthops: &[RouteTargetInfo]) -> bool;

    /// Read back the kernel IPv4 default route as `(via gateway, dev)` pairs.
    ///
    /// The cache in `IpRouteService` records what was last written, not what is
    /// there now: an external `ip route del default` leaves the cache equal to
    /// the desired state, so a cached hit must be confirmed against the kernel
    /// before it can be trusted. `None` means the read failed and the caller
    /// must treat the kernel state as unknown.
    async fn read_kernel_default_ipv4(&self) -> Option<Vec<(Option<std::net::Ipv4Addr>, String)>> {
        read_kernel_default_ipv4().await
    }

    /// Recreate the LAN verdict-cache inner maps (invalidate all cached
    /// verdicts).
    fn invalidate_lan_cache(&self);
}

/// No-op implementation for tests.
pub struct NoopRouteTableDataplane;

#[async_trait::async_trait]
impl RouteTableDataplane for NoopRouteTableDataplane {
    fn add_lan_route(&self, _info: LanRouteInfo) {}

    fn del_lan_route(&self, _info: LanRouteInfo) {}

    fn replace_wan_slots_v4(&self, _flow_id: FlowId, _targets: &[(WanRouteTarget, u32)]) {}

    fn replace_wan_slots_v6(&self, _flow_id: FlowId, _targets: &[(WanRouteTarget, u32)]) {}

    fn del_wan_slots_v4(&self, _flow_id: FlowId) {}

    fn del_wan_slots_v6(&self, _flow_id: FlowId) {}

    async fn sync_kernel_default_ipv4(&self, _nexthops: &[RouteTargetInfo]) -> bool {
        true
    }

    fn invalidate_lan_cache(&self) {}
}

#[cfg(test)]
mod kernel_default_parse_tests {
    use super::parse_kernel_default_ipv4;
    use std::net::Ipv4Addr;

    #[test]
    fn parses_single_default_with_gateway() {
        let text = "default via 10.0.0.1 dev ens18 proto static metric 100\n";
        assert_eq!(
            parse_kernel_default_ipv4(text),
            vec![(Some("10.0.0.1".parse::<Ipv4Addr>().unwrap()), "ens18".to_string())]
        );
    }

    #[test]
    fn parses_multipath_defaults_into_all_nexthops() {
        let text = "default proto static metric 100 \
nexthop via 10.0.0.1 dev ens18 weight 1 \
nexthop via 192.168.9.1 dev ens19 weight 1\n";
        let parsed = parse_kernel_default_ipv4(text);
        assert_eq!(parsed.len(), 2);
        assert!(parsed.contains(&(Some("10.0.0.1".parse().unwrap()), "ens18".to_string())));
        assert!(parsed.contains(&(Some("192.168.9.1".parse().unwrap()), "ens19".to_string())));
    }

    #[test]
    fn dev_only_nexthop_has_no_gateway() {
        let text = "default dev pppoe-wan scope link\n";
        assert_eq!(parse_kernel_default_ipv4(text), vec![(None, "pppoe-wan".to_string())]);
    }

    #[test]
    fn unrelated_output_yields_nothing() {
        assert!(parse_kernel_default_ipv4("").is_empty());
        assert!(parse_kernel_default_ipv4("10.0.0.0/24 dev ens18 scope link\n").is_empty());
    }
}
