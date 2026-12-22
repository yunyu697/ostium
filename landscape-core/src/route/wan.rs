//! WAN route state: one active [`RouteTargetInfo`] per owner (link or
//! container), default-router resolution, and change broadcasting.

use std::net::{IpAddr, Ipv4Addr};

use landscape_common::{
    ddns::IpFamily,
    sys_service::route_service::{
        LanRouteMode, RouteOwner, RouteTargetInfo, WanRouteTarget, dataplane::RouteTableDataplane,
    },
    wan_link::{
        MIHOMO_TUN_IFACE, MIHOMO_TUN_IFACE_LEGACY, SINGBOX_TUN_IFACE, SINGBOX_TUN_IFACE_LEGACY,
    },
};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::{IpRouteService, WanRoutesByOwner, clone_locked_state};

enum WanRouteUpdate {
    Noop,
    Changed { refresh_default_router: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WanRouteEventKind {
    Upserted,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WanRouteEvent {
    pub owner: RouteOwner,
    pub family: IpFamily,
    pub kind: WanRouteEventKind,
}

fn reconcile_wan_route(
    routes: &mut WanRoutesByOwner,
    owner: &RouteOwner,
    target: WanRouteTarget,
) -> WanRouteUpdate {
    match routes.get(owner) {
        // The whole entry (info + link_chain_id) participates in the
        // comparison: a chain change must re-trigger the flow-target join
        // so the eBPF slot values pick up the new chain.
        Some(old) if old == &target => WanRouteUpdate::Noop,
        _ => {
            let mut refresh_default_router =
                target.info.default_route || target.info.lan_only_default;
            if let Some(old_target) = routes.insert(owner.clone(), target) {
                refresh_default_router = refresh_default_router
                    || old_target.info.default_route
                    || old_target.info.lan_only_default;
            }
            WanRouteUpdate::Changed { refresh_default_router }
        }
    }
}

fn sync_default_ipv4_wan_route(
    dataplane: &dyn RouteTableDataplane,
    default_route: Option<WanRouteTarget>,
) {
    if let Some(route) = default_route {
        let default_target = [(route, 1)];
        dataplane.replace_wan_slots_v4(0, &default_target);
    } else {
        dataplane.del_wan_slots_v4(0);
    }
    dataplane.invalidate_lan_cache();
}

fn sync_default_ipv6_wan_route(
    dataplane: &dyn RouteTableDataplane,
    default_route: Option<WanRouteTarget>,
) {
    if let Some(route) = default_route {
        let default_target = [(route, 1)];
        dataplane.replace_wan_slots_v6(0, &default_target);
    } else {
        dataplane.del_wan_slots_v6(0);
    }
    dataplane.invalidate_lan_cache();
}

/// Pick the LAN-only default target. App TUNs use it to carry LAN traffic
/// without joining the kernel default-route set.
pub(crate) fn lan_only_default_route(routes: &WanRoutesByOwner) -> Option<WanRouteTarget> {
    routes.values().find(|entry| entry.info.lan_only_default).cloned()
}

const LAN_DEFAULT_TUN_IFACES: [&str; 4] =
    [MIHOMO_TUN_IFACE, MIHOMO_TUN_IFACE_LEGACY, SINGBOX_TUN_IFACE, SINGBOX_TUN_IFACE_LEGACY];

/// Docker-owned interfaces are not LAN clients: `docker0`, the
/// `docker_gwbridge`, ephemeral `veth*`, and per-network `br-<12 hex>`.
/// Keep them out of the forward-accept set, and actively delete any rule
/// an older build may have inserted for them.
fn is_docker_iface(name: &str) -> bool {
    name == "docker0"
        || name == "docker_gwbridge"
        || name.starts_with("veth")
        || (name.len() == 15
            && name.starts_with("br-")
            && name[3..].bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Enumerate the `iptables` forward rules that must exist for the current
/// default LAN egress. The TUN→LAN direction is the return half of a
/// `lan_default_redirect`; Docker's legacy `FORWARD policy DROP` otherwise
/// drops every SYN-ACK after the packet has already entered the TUN.
fn forward_accept_rules(
    active: Option<&str>,
    lan_ifaces: &[String],
) -> Vec<(String, String, bool)> {
    let mut tuns: Vec<&str> = LAN_DEFAULT_TUN_IFACES.to_vec();
    if let Some(name) = active
        && !tuns.contains(&name)
    {
        tuns.push(name);
    }

    tuns.into_iter()
        .flat_map(|tun| {
            lan_ifaces.iter().map(move |lan| {
                (tun.to_string(), lan.clone(), active == Some(tun) && !is_docker_iface(lan))
            })
        })
        .collect()
}

async fn sync_forward_accept_rule(tun: &str, lan: &str, enable: bool) {
    let args = ["-i", tun, "-o", lan, "-j", "ACCEPT"];

    if enable {
        let present = tokio::process::Command::new("iptables")
            .args(["-w", "2", "-C", "FORWARD"])
            .args(args)
            .output()
            .await;
        match present {
            Ok(out) if out.status.success() => return,
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                // Exit 1 is "no matching rule"; anything else (missing
                // chain, xtables lock contention) means we cannot safely
                // insert a second copy — retry on the next tick instead.
                if !stderr.contains("does a matching rule exist") && !stderr.contains("Bad rule") {
                    tracing::debug!(
                        tun,
                        lan,
                        stderr = %stderr.trim(),
                        "cannot check TUN→LAN forward rule"
                    );
                    return;
                }
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(tun, lan, error = %e, "cannot check TUN→LAN forward rule");
                }
                return;
            }
        }

        let out = tokio::process::Command::new("iptables")
            .args(["-w", "2", "-I", "FORWARD", "1"])
            .args(args)
            .output()
            .await;
        match out {
            Ok(out) if out.status.success() => {}
            Ok(out) => tracing::warn!(
                tun,
                lan,
                stderr = %String::from_utf8_lossy(&out.stderr).trim(),
                "failed to insert TUN→LAN forward rule"
            ),
            Err(e) => tracing::warn!(tun, lan, error = %e, "failed to run iptables"),
        }
        return;
    }

    let out = tokio::process::Command::new("iptables")
        .args(["-w", "2", "-D", "FORWARD"])
        .args(args)
        .output()
        .await;
    match out {
        Ok(out) if out.status.success() => {}
        // Exit 1 is the normal "rule not present" answer; don't turn every
        // refresh into a warning on hosts that never had the rule.
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!(tun, lan, error = %e, "failed to remove TUN→LAN forward rule"),
    }
}

/// Stable ordering key for a WAN route owner. `WanRoutesByOwner` is a hash
/// map, so "the first default" must never come from its iteration order:
/// v4 and v6 both need the same owner to win across restarts and rebuilds.
fn owner_sort_key(owner: &RouteOwner) -> (u8, String) {
    match owner {
        RouteOwner::Link(id) => (0, id.to_string()),
        RouteOwner::Netns(name) => (1, name.clone()),
    }
}

/// Pick the default target of one IP family, optionally constrained by a G2
/// WAN failover selection. A selection whose owners currently have no default
/// route falls back to the unselected set: enforcing a policy must never
/// leave the host with no default route at all.
///
/// The unselected fallback is ordered by [`owner_sort_key`], not by hash-map
/// order, so "which WAN gets the default" is reproducible and identical for
/// IPv4 and IPv6 on the same link set.
pub(crate) fn default_route_for(
    routes: &WanRoutesByOwner,
    selection: Option<&[RouteOwner]>,
) -> Option<WanRouteTarget> {
    if let Some(owners) = selection {
        for owner in owners {
            if let Some(entry) = routes.get(owner)
                && entry.info.default_route
            {
                return Some(entry.clone());
            }
        }
    }
    let mut defaults: Vec<(&RouteOwner, &WanRouteTarget)> =
        routes.iter().filter(|(_, entry)| entry.info.default_route).collect();
    defaults.sort_by(|(left, left_route), (right, right_route)| {
        owner_sort_key(left)
            .cmp(&owner_sort_key(right))
            .then(left_route.info.iface_name.cmp(&right_route.info.iface_name))
    });
    defaults.first().map(|(_, entry)| (*entry).clone())
}

fn selected_candidates<'a>(
    routes: &'a WanRoutesByOwner,
    selection: Option<&[RouteOwner]>,
) -> Vec<(&'a RouteOwner, &'a WanRouteTarget)> {
    let all: Vec<(&RouteOwner, &WanRouteTarget)> =
        routes.iter().filter(|(_, entry)| entry.info.default_route).collect();
    let Some(owners) = selection else {
        return all;
    };
    let selected: Vec<(&RouteOwner, &WanRouteTarget)> = all
        .iter()
        .filter(|(owner, _)| owners.iter().any(|selected| selected == *owner))
        .copied()
        .collect();
    if selected.is_empty() { all } else { selected }
}

/// Collect the kernel IPv4 default-route nexthops from the WAN route
/// state: default targets with a usable IPv4 gateway (or a dev-only
/// point-to-point nexthop), deduplicated and sorted so consecutive
/// refreshes compare equal. Unspecified gateways and zero weights are
/// skipped/clamped, and fields that never reach the `ip` arguments are
/// normalized.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn kernel_default_nexthops(routes: &WanRoutesByOwner) -> Vec<RouteTargetInfo> {
    kernel_default_nexthops_filtered(routes, None)
}

pub(crate) fn kernel_default_nexthops_filtered(
    routes: &WanRoutesByOwner,
    selection: Option<&[RouteOwner]>,
) -> Vec<RouteTargetInfo> {
    let mut candidates: Vec<RouteTargetInfo> = selected_candidates(routes, selection)
        .into_iter()
        .filter(|(_, entry)| {
            entry.info.dev_only_nexthop
                || matches!(entry.info.gateway_ip, IpAddr::V4(gateway) if gateway != Ipv4Addr::UNSPECIFIED)
        })
        .map(|(_, entry)| {
            let mut nexthop = entry.info.clone();
            nexthop.weight = nexthop.weight.max(1);
            nexthop.ifindex = 0;
            nexthop.mac = None;
            nexthop.iface_ip = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
            nexthop
        })
        .collect();

    candidates.sort_by(|a, b| {
        a.iface_name
            .cmp(&b.iface_name)
            .then(a.gateway_ip.cmp(&b.gateway_ip))
            .then(a.weight.cmp(&b.weight))
    });
    candidates.dedup_by(|a, b| {
        a.iface_name == b.iface_name
            && a.gateway_ip == b.gateway_ip
            && a.weight == b.weight
            && a.dev_only_nexthop == b.dev_only_nexthop
    });

    candidates
}

/// 期望的下一跳集合：与 `kernel_default_ipv4_args` 写出去的形状保持一致。
pub(super) fn expected_kernel_default_ipv4(
    defaults: &[RouteTargetInfo],
) -> Vec<(Option<Ipv4Addr>, String)> {
    defaults
        .iter()
        .map(|target| {
            let gateway = match target.gateway_ip {
                IpAddr::V4(ip) if !target.dev_only_nexthop && ip != Ipv4Addr::UNSPECIFIED => {
                    Some(ip)
                }
                _ => None,
            };
            (gateway, target.iface_name.clone())
        })
        .collect()
}

impl IpRouteService {
    pub(crate) async fn clone_ipv4_wan_infos(&self) -> WanRoutesByOwner {
        clone_locked_state(&self.ipv4_wan_ifaces).await
    }

    pub(crate) async fn clone_ipv6_wan_infos(&self) -> WanRoutesByOwner {
        clone_locked_state(&self.ipv6_wan_ifaces).await
    }

    fn notify_wan_route_change(
        &self,
        owner: &RouteOwner,
        family: IpFamily,
        kind: WanRouteEventKind,
    ) {
        let _ = self.wan_route_events.send(WanRouteEvent { owner: owner.clone(), family, kind });
    }

    async fn apply_ipv4_wan_route_update(&self, update: WanRouteUpdate) {
        if let WanRouteUpdate::Changed { refresh_default_router: true } = update {
            self.refresh_default_router().await;
        }
    }

    async fn apply_ipv6_wan_route_update(&self, update: WanRouteUpdate) {
        if let WanRouteUpdate::Changed { refresh_default_router: true } = update {
            self.refresh_default_router().await;
        }
    }

    async fn apply_removed_ipv4_wan_route(&self, removed: Option<WanRouteTarget>) {
        if let Some(entry) = removed
            && (entry.info.default_route || entry.info.lan_only_default)
        {
            self.refresh_default_router().await;
        }
    }

    async fn apply_removed_ipv6_wan_route(&self, removed: Option<WanRouteTarget>) {
        if let Some(entry) = removed
            && entry.info.default_route
        {
            self.refresh_default_router().await;
        }
    }

    pub async fn insert_ipv4_wan_route(&self, owner: &RouteOwner, target: WanRouteTarget) {
        let update = {
            let mut lock = self.ipv4_wan_ifaces.write().await;
            reconcile_wan_route(&mut lock, owner, target)
        };
        let changed = !matches!(update, WanRouteUpdate::Noop);

        self.apply_ipv4_wan_route_update(update).await;
        if changed {
            self.notify_wan_route_change(owner, IpFamily::Ipv4, WanRouteEventKind::Upserted);
        }
    }

    pub async fn insert_ipv6_wan_route(&self, owner: &RouteOwner, target: WanRouteTarget) {
        let update = {
            let mut lock = self.ipv6_wan_ifaces.write().await;
            reconcile_wan_route(&mut lock, owner, target)
        };
        let changed = !matches!(update, WanRouteUpdate::Noop);

        self.apply_ipv6_wan_route_update(update).await;
        if changed {
            self.notify_wan_route_change(owner, IpFamily::Ipv6, WanRouteEventKind::Upserted);
        }
    }

    pub async fn remove_ipv4_wan_route(&self, owner: &RouteOwner) {
        let removed = self.ipv4_wan_ifaces.write().await.remove(owner);
        let had_removed = removed.is_some();
        self.apply_removed_ipv4_wan_route(removed).await;
        // A link without its v4 WAN route has nothing to probe; its health
        // verdict is stale.
        if let RouteOwner::Link(link_id) = owner {
            self.clear_link_health(*link_id).await;
        }
        if had_removed {
            self.notify_wan_route_change(owner, IpFamily::Ipv4, WanRouteEventKind::Removed);
        }
    }

    pub async fn remove_ipv6_wan_route(&self, owner: &RouteOwner) {
        let removed = self.ipv6_wan_ifaces.write().await.remove(owner);
        let had_removed = removed.is_some();
        self.apply_removed_ipv6_wan_route(removed).await;
        if had_removed {
            self.notify_wan_route_change(owner, IpFamily::Ipv6, WanRouteEventKind::Removed);
        }
    }

    pub async fn insert_ipv4_link_route(&self, link_id: Uuid, target: WanRouteTarget) {
        self.insert_ipv4_wan_route(&RouteOwner::Link(link_id), target).await;
    }

    pub async fn insert_ipv6_link_route(&self, link_id: Uuid, target: WanRouteTarget) {
        self.insert_ipv6_wan_route(&RouteOwner::Link(link_id), target).await;
    }

    pub async fn remove_ipv4_link_route(&self, link_id: Uuid) {
        self.remove_ipv4_wan_route(&RouteOwner::Link(link_id)).await;
    }

    pub async fn remove_ipv6_link_route(&self, link_id: Uuid) {
        self.remove_ipv6_wan_route(&RouteOwner::Link(link_id)).await;
    }

    pub async fn get_ipv4_wan_route(&self, owner: &RouteOwner) -> Option<RouteTargetInfo> {
        self.ipv4_wan_ifaces.read().await.get(owner).map(|entry| entry.info.clone())
    }

    pub async fn get_ipv6_wan_route(&self, owner: &RouteOwner) -> Option<RouteTargetInfo> {
        self.ipv6_wan_ifaces.read().await.get(owner).map(|entry| entry.info.clone())
    }

    pub async fn get_all_ipv4_wan_routes(&self) -> WanRoutesByOwner {
        self.clone_ipv4_wan_infos().await
    }

    pub async fn get_all_ipv6_wan_routes(&self) -> WanRoutesByOwner {
        self.clone_ipv6_wan_infos().await
    }

    pub fn subscribe_wan_route_events(&self) -> broadcast::Receiver<WanRouteEvent> {
        self.wan_route_events.subscribe()
    }

    /// Arm/disarm the deliberate LAN break switch (`fallback_action=drop`).
    /// Idempotent: safe to call on every successful publish.
    ///
    /// The exemption list is rebuilt from the current LAN host addresses on
    /// every call, so a scope that goes dark still leaves the panel / DNS / SSH
    /// on the router's own LAN address reachable — over IPv4 and over IPv6.
    pub async fn set_lan_default_drop(&self, on: bool) {
        let (allow_v4, allow_v6) = self.lan_host_addrs().await;
        self.dataplane.set_lan_default_drop(on, &allow_v4, &allow_v6);
    }

    /// Addresses the router itself owns on LAN ingress interfaces, per family.
    /// Frames addressed here end at the router (panel 443, DNS 53, SSH 22) and
    /// must not be treated as a WAN leak. `WanReachable` entries are the
    /// management uplink published as "lan", not a LAN ingress surface, so they
    /// are skipped for the same reason `get_ipv4_lan_cidrs` skips them.
    ///
    /// IPv6 keeps link-local (`fe80::/64`) addresses: they are the only address
    /// a SLAAC-only client is guaranteed to reach the router on, and they never
    /// leave the link. Unspecified and loopback are dropped, and duplicates
    /// collapse because several LAN interfaces can publish the same host IID.
    ///
    /// Note that the eBPF entry already returns `TC_ACT_UNSPEC` for any
    /// `fe80::/10` destination (`is_broadcast_ip6`), so link-local reaches the
    /// local stack even with the switch armed — the table's real job is the
    /// configured LAN global addresses below.
    async fn lan_host_addrs(&self) -> (Vec<std::net::Ipv4Addr>, Vec<std::net::Ipv6Addr>) {
        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        {
            let routes = self.ipv4_lan_ifaces.read().await;
            let mut seen = std::collections::HashSet::new();
            for route in routes.values().flatten() {
                if route.mode == LanRouteMode::WanReachable {
                    continue;
                }
                let IpAddr::V4(ip) = route.iface_ip else { continue };
                if ip.is_unspecified() || ip.is_loopback() {
                    continue;
                }
                if seen.insert(ip) {
                    v4.push(ip);
                }
            }
        }
        {
            let routes = self.ipv6_lan_ifaces.read().await;
            let mut seen = std::collections::HashSet::new();
            for route in routes.values() {
                if route.mode == LanRouteMode::WanReachable {
                    continue;
                }
                let IpAddr::V6(ip) = route.iface_ip else { continue };
                if ip.is_unspecified() || ip.is_loopback() {
                    continue;
                }
                if seen.insert(ip) {
                    v6.push(ip);
                }
            }
        }
        (v4, v6)
    }

    pub async fn refresh_default_router(&self) {
        let selection = self.wan_default_selection.read().await.clone();
        // Take each family's snapshot in its own scope: no read lock is held
        // while another one is acquired, and neither family's state can leak
        // into the other's decision.
        let (lan_only_default, ipv4_default) = {
            let routes = self.ipv4_wan_ifaces.read().await;
            let lan_only = lan_only_default_route(&routes);
            let kernel = default_route_for(&routes, selection.as_deref());
            (lan_only, kernel)
        };
        let ipv6_default = {
            let routes = self.ipv6_wan_ifaces.read().await;
            default_route_for(&routes, selection.as_deref())
        };

        // Flow 0 in the normal slot map stays on the physical WAN. The
        // LAN-only map is a separate lookup used exclusively by
        // `tc_lan_ingress`, so host egress (management plane included) never
        // follows the app TUN.
        if let Some(route) = lan_only_default {
            let targets = [(route, 1)];
            self.dataplane.replace_lan_default_slots_v4(&targets);
        } else {
            self.dataplane.del_lan_default_slots_v4();
        }
        sync_default_ipv4_wan_route(&*self.dataplane, ipv4_default);
        sync_default_ipv6_wan_route(&*self.dataplane, ipv6_default);
        self.reconcile_lan_default_forward().await;

        // The kernel IPv4 default route is owned by the single-writer
        // reconcile loop: ring its doorbell instead of writing here.
        self.kernel_default_notify.notify_one();
    }

    /// Keep the return half of a `lan_default_redirect` open.
    ///
    /// The LAN→TUN half is eBPF; the TUN→LAN half goes through the kernel
    /// forward hook, where Docker's legacy `FORWARD policy DROP` would
    /// otherwise drop every SYN-ACK. The rule is idempotent and only covers
    /// the active app TUN toward real LAN interfaces.
    async fn reconcile_lan_default_forward(&self) {
        let active = {
            let routes = self.ipv4_wan_ifaces.read().await;
            lan_only_default_route(&routes).map(|route| route.info.iface_name)
        };
        let lan_ifaces = self.get_ipv4_lan_iface_names().await;
        if lan_ifaces.is_empty() {
            return;
        }

        for (tun, lan, enable) in forward_accept_rules(active.as_deref(), &lan_ifaces) {
            sync_forward_accept_rule(&tun, &lan, enable).await;
        }
    }

    /// Install or clear a G2 WAN failover selection. `None` restores the
    /// legacy behaviour where every `default_route` link participates.
    pub async fn set_wan_default_selection(&self, selection: Option<Vec<RouteOwner>>) {
        let changed = {
            let mut guard = self.wan_default_selection.write().await;
            let changed = guard.as_ref() != selection.as_ref();
            *guard = selection;
            changed
        };
        if changed {
            self.refresh_default_router().await;
        }
    }

    pub async fn get_wan_default_selection(&self) -> Option<Vec<RouteOwner>> {
        self.wan_default_selection.read().await.clone()
    }

    /// Reconcile the kernel IPv4 default route with the current WAN route
    /// state. Snapshots the state right before writing, so a stale view
    /// can never be committed; a failed sync leaves the cache `None` so
    /// the next pass retries.
    ///
    /// 缓存只记「上次写进内核的内容」，不能代表内核现状：外部把默认路由
    /// 删掉后缓存仍然相等，`if cache == defaults { return }` 会把整机留在
    /// 无默认路由的状态里（探测走 probe_host/32，看不出来）。所以命中缓存
    /// 之后还要回读内核核对一次。
    pub(crate) async fn reconcile_kernel_default_ipv4(&self) {
        let defaults = {
            let routes = self.ipv4_wan_ifaces.read().await;
            let selection = self.wan_default_selection.read().await;
            kernel_default_nexthops_filtered(&routes, selection.as_deref())
        };
        let kernel_matches = self.kernel_default_ipv4_matches(&defaults).await;
        let mut cache = self.kernel_default_ipv4_cache.write().await;
        if *cache == Some(defaults.clone()) && kernel_matches {
            return;
        }
        if self.dataplane.sync_kernel_default_ipv4(&defaults).await {
            *cache = Some(defaults);
        } else {
            *cache = None;
        }
    }

    /// 当前选择的内核默认路由是否真的存在于内核里。
    ///
    /// 探测链路（`probe_host/32 via 网关`）不依赖默认路由，所以「默认路由被
    /// 删掉」在探测上是无感的，只有直连内核才能发现。这里按「选择」算期望
    /// 集合，再与 `ip -4 route show default` 的实际下一跳比对。
    pub async fn kernel_default_ipv4_consistent(&self) -> bool {
        let defaults = {
            let routes = self.ipv4_wan_ifaces.read().await;
            let selection = self.wan_default_selection.read().await;
            kernel_default_nexthops_filtered(&routes, selection.as_deref())
        };
        // 没有 WAN 默认出口时内核默认路由不归本服务管，不算不一致。
        if defaults.is_empty() {
            return true;
        }
        self.kernel_default_ipv4_matches(&defaults).await
    }

    async fn kernel_default_ipv4_matches(&self, defaults: &[RouteTargetInfo]) -> bool {
        if defaults.is_empty() {
            return true;
        }
        let Some(actual) = self.dataplane.read_kernel_default_ipv4().await else {
            return false;
        };
        let mut actual = actual;
        actual.sort();
        actual.dedup();
        let mut expected = expected_kernel_default_ipv4(defaults);
        expected.sort();
        actual == expected
    }

    /// Spawn the kernel-default-route reconcile loop: it wakes up right
    /// after every WAN route change (`notify_one` permit) and on a
    /// periodic safety-net tick. The ticker's first tick fires
    /// immediately, forcing a startup reconcile that pushes the current
    /// WAN default set; when there is none, the kernel default route is
    /// left untouched.
    pub fn spawn_kernel_default_sync_loop(&self) {
        const KERNEL_DEFAULT_SYNC_INTERVAL_SECS: u64 = 30;
        let service = self.clone();
        landscape_common::concurrency::spawn_task(
            landscape_common::concurrency::task_label::task::ROUTE_KERNEL_DEFAULT_SYNC,
            async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(
                    KERNEL_DEFAULT_SYNC_INTERVAL_SECS,
                ));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    tokio::select! {
                        _ = service.kernel_default_notify.notified() => {}
                        _ = ticker.tick() => {}
                    }
                    service.reconcile_kernel_default_ipv4().await;
                    service.reconcile_lan_default_forward().await;
                }
            },
        );
    }

    /// Drop every docker-owned WAN route, refresh the default router, and
    /// notify subscribers about each removal.
    pub async fn remove_all_wan_docker(&self) {
        let mut removed_ipv4_owners = Vec::new();
        {
            let mut lock = self.ipv4_wan_ifaces.write().await;
            lock.retain(|key, value| {
                if value.info.is_docker {
                    removed_ipv4_owners.push(key.clone());
                }
                !value.info.is_docker
            });
        }

        let mut removed_ipv6_owners = Vec::new();
        {
            let mut lock = self.ipv6_wan_ifaces.write().await;
            lock.retain(|key, value| {
                if value.info.is_docker {
                    removed_ipv6_owners.push(key.clone());
                }
                !value.info.is_docker
            });
        }

        if removed_ipv4_owners.is_empty() && removed_ipv6_owners.is_empty() {
            return;
        }

        self.refresh_default_router().await;
        for owner in removed_ipv4_owners {
            self.notify_wan_route_change(&owner, IpFamily::Ipv4, WanRouteEventKind::Removed);
        }
        for owner in removed_ipv6_owners {
            self.notify_wan_route_change(&owner, IpFamily::Ipv6, WanRouteEventKind::Removed);
        }
    }

    pub async fn print_wan_ifaces(&self) {
        {
            let lock = self.ipv4_wan_ifaces.read().await;
            tracing::info!("ipv4 wan ifaces: {:?}", lock)
        }

        {
            let lock = self.ipv6_wan_ifaces.read().await;
            tracing::info!("ipv6 wan ifaces: {:?}", lock)
        }
    }
}

#[cfg(test)]
mod forward_accept_tests {
    use super::*;

    #[test]
    fn only_active_tun_gets_forward_accept() {
        let rules = forward_accept_rules(Some(MIHOMO_TUN_IFACE), &["br-lan".to_string()]);
        assert_eq!(rules.len(), 4);
        let enabled: Vec<_> = rules.iter().filter(|(_, _, enable)| *enable).collect();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].0, MIHOMO_TUN_IFACE);
        assert_eq!(enabled[0].1, "br-lan");
    }

    #[test]
    fn unknown_active_tun_is_included_and_known_tuns_stay_off() {
        let rules = forward_accept_rules(Some("custom-tun"), &["br0".to_string()]);
        assert_eq!(rules.len(), 5);
        let enabled: Vec<_> = rules.iter().filter(|(_, _, enable)| *enable).collect();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].0, "custom-tun");
        assert_eq!(enabled[0].1, "br0");
    }

    #[test]
    fn no_lan_default_disables_every_rule() {
        let rules = forward_accept_rules(None, &["br-lan".to_string()]);
        assert_eq!(rules.len(), 4);
        assert!(rules.iter().all(|(_, _, enable)| !*enable));
    }

    #[test]
    fn docker_interfaces_are_never_enabled_but_are_cleaned() {
        let ifaces =
            vec!["br-lan".to_string(), "docker0".to_string(), "br-5e9bc0f33e57".to_string()];
        let rules = forward_accept_rules(Some(MIHOMO_TUN_IFACE), &ifaces);
        assert_eq!(rules.len(), 12);
        let enabled: Vec<_> = rules.iter().filter(|(_, _, enable)| *enable).collect();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].1, "br-lan");
        assert!(
            rules.iter().filter(|(_, lan, _)| is_docker_iface(lan.as_str())).all(|(_, _, e)| !*e)
        );
    }
}

#[cfg(test)]
mod kernel_default_expected_tests {
    use super::expected_kernel_default_ipv4;
    use landscape_common::sys_service::route_service::RouteTargetInfo;
    use std::net::Ipv4Addr;

    #[test]
    fn expected_pairs_follow_dev_only_nexthop() {
        let gateway = RouteTargetInfo::new_gateway_v4(
            2,
            "ens18",
            None,
            "10.0.0.220".parse().unwrap(),
            "10.0.0.1".parse().unwrap(),
            true,
        );
        let mut dev_only = gateway.clone();
        dev_only.iface_name = "pppoe-wan".to_string();
        dev_only.gateway_ip = Ipv4Addr::UNSPECIFIED.into();
        dev_only.dev_only_nexthop = true;
        let pairs = expected_kernel_default_ipv4(&[gateway, dev_only]);
        assert_eq!(pairs[0], (Some("10.0.0.1".parse().unwrap()), "ens18".to_string()));
        assert_eq!(pairs[1], (None, "pppoe-wan".to_string()));
    }
}
