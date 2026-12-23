//! LAN route state: per-owner IPv4 route buckets (same-subnet routes replace
//! each other) and per-key IPv6 routes, synced into the eBPF LAN route map.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use landscape_common::sys_service::route_service::{LanIPv6RouteKey, LanRouteInfo, LanRouteMode};

use super::{IpRouteService, Ipv4LanRoutesByOwner, Ipv6LanRoutesByKey, clone_locked_state};

pub(super) enum Ipv4LanBucketUpdate {
    Noop,
    Changed { removed: Vec<LanRouteInfo>, added: LanRouteInfo },
}

pub(super) enum Ipv6LanRouteUpdate {
    Noop,
    Changed { removed: Option<LanRouteInfo>, added: LanRouteInfo },
}

// Keep the control-plane record unchanged. A WAN subnet produces an extra LPM
// entry for its interface address; an existing /32 already serves both purposes.
fn ipv4_dataplane_entries(route: LanRouteInfo) -> impl Iterator<Item = LanRouteInfo> {
    let host =
        (route.mode == LanRouteMode::WanReachable && route.prefix < 32 && route.iface_ip.is_ipv4())
            .then(|| LanRouteInfo { prefix: 32, ..route.clone() });
    std::iter::once(route).chain(host)
}

fn ipv4_host_addr(route: &LanRouteInfo) -> Option<Ipv4Addr> {
    match route.iface_ip {
        IpAddr::V4(ip) if route.prefix == 32 => Some(ip),
        _ => None,
    }
}

fn select_ipv4_host_route(routes: &Ipv4LanRoutesByOwner, ip: Ipv4Addr) -> Option<LanRouteInfo> {
    routes
        .values()
        .flatten()
        .filter(|r| {
            r.iface_ip == IpAddr::V4(ip) && (r.prefix == 32 || r.mode == LanRouteMode::WanReachable)
        })
        .min_by_key(|r| (r.mode != LanRouteMode::WanReachable, r.ifindex))
        .map(|r| LanRouteInfo { prefix: 32, ..r.clone() })
}

pub(super) fn reconcile_ipv4_lan_bucket(
    bucket: &mut Vec<LanRouteInfo>,
    new_info: LanRouteInfo,
) -> Ipv4LanBucketUpdate {
    if bucket.iter().any(|existing| existing == &new_info) {
        return Ipv4LanBucketUpdate::Noop;
    }

    let replace_wan = new_info.mode == LanRouteMode::WanReachable;
    let mut kept = Vec::with_capacity(bucket.len() + 1);
    let mut removed = Vec::new();

    for existing in std::mem::take(bucket) {
        if existing.is_same_subnet(&new_info)
            || (replace_wan && existing.mode == LanRouteMode::WanReachable)
        {
            removed.push(existing);
        } else {
            kept.push(existing);
        }
    }

    kept.push(new_info.clone());
    *bucket = kept;

    Ipv4LanBucketUpdate::Changed { removed, added: new_info }
}

fn select_ipv6_host_route<'a>(
    routes: &'a Ipv6LanRoutesByKey,
    entry: &LanRouteInfo,
) -> Option<&'a LanRouteInfo> {
    if entry.prefix != 128 {
        return None;
    }
    routes
        .values()
        .filter(|r| r.prefix == 128 && r.iface_ip == entry.iface_ip)
        .min_by_key(|r| (r.mode != LanRouteMode::WanReachable, r.ifindex))
}

impl IpRouteService {
    pub(super) fn upsert_ipv4_lan_routes_for_owner(
        &self,
        routes: &mut Ipv4LanRoutesByOwner,
        owner: &str,
        route: LanRouteInfo,
    ) -> Ipv4LanBucketUpdate {
        let bucket = routes.entry(owner.to_string()).or_default();
        let update = reconcile_ipv4_lan_bucket(bucket, route);
        if !matches!(update, Ipv4LanBucketUpdate::Noop) {
            self.refresh_reachable_local_ipv4_addrs(routes);
        }
        update
    }

    pub(super) fn remove_ipv4_lan_routes_for_owner(
        &self,
        routes: &mut Ipv4LanRoutesByOwner,
        owner: &str,
    ) -> Option<Vec<LanRouteInfo>> {
        let removed = routes.remove(owner);
        if removed.is_some() {
            self.refresh_reachable_local_ipv4_addrs(routes);
        }
        removed
    }

    pub(super) fn upsert_ipv6_lan_route_by_key(
        &self,
        routes: &mut Ipv6LanRoutesByKey,
        key: LanIPv6RouteKey,
        route: LanRouteInfo,
    ) -> Ipv6LanRouteUpdate {
        match routes.get(&key) {
            Some(old) if old == &route => Ipv6LanRouteUpdate::Noop,
            _ => {
                let removed = routes.insert(key, route.clone());
                self.refresh_reachable_local_ipv6_addrs(routes);
                Ipv6LanRouteUpdate::Changed { removed, added: route }
            }
        }
    }

    pub(super) fn remove_ipv6_lan_routes_for_iface(
        &self,
        routes: &mut Ipv6LanRoutesByKey,
        iface_name: &str,
    ) -> Vec<LanRouteInfo> {
        let remove_keys: Vec<_> =
            routes.keys().filter(|route_key| route_key.iface_name == iface_name).cloned().collect();

        let mut removed_routes = Vec::with_capacity(remove_keys.len());
        for route_key in remove_keys {
            if let Some(route) = routes.remove(&route_key) {
                removed_routes.push(route);
            }
        }

        if !removed_routes.is_empty() {
            self.refresh_reachable_local_ipv6_addrs(routes);
        }

        removed_routes
    }

    pub(super) fn remove_ipv6_lan_route_by_key_inner(
        &self,
        routes: &mut Ipv6LanRoutesByKey,
        key: &LanIPv6RouteKey,
    ) -> Option<LanRouteInfo> {
        let removed = routes.remove(key);
        if removed.is_some() {
            self.refresh_reachable_local_ipv6_addrs(routes);
        }
        removed
    }
}

impl IpRouteService {
    /// Collect the IPv4 LAN networks currently registered by LAN services.
    ///
    /// The SystemFlow compiler needs the same view the dataplane has when it
    /// decides which packets entered from LAN. Returning networks (not host
    /// /32s) keeps the generated flow match list bounded; duplicate owners of
    /// the same prefix collapse to one entry.
    pub async fn get_ipv4_lan_cidrs(&self) -> Vec<(Ipv4Addr, u8)> {
        let routes = self.ipv4_lan_ifaces.read().await;
        let mut result = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for route in routes.values().flatten() {
            // `ipv4_lan_ifaces` also carries WAN subnets published as
            // `WanReachable` (for example the management uplink). Those are
            // reachable from the router, not LAN ingress; compiling them into
            // a SystemFlow match would redirect the management plane into the
            // app TUN and cut remote access.
            if route.mode == LanRouteMode::WanReachable {
                continue;
            }
            let IpAddr::V4(ip) = route.iface_ip else { continue };
            if route.prefix > 32 {
                continue;
            }
            let mask = if route.prefix == 0 { 0 } else { u32::MAX << (32 - route.prefix) };
            let network = Ipv4Addr::from(u32::from(ip) & mask);
            if seen.insert((network, route.prefix)) {
                result.push((network, route.prefix));
            }
        }

        result.sort_unstable_by_key(|(ip, prefix)| (u32::from(*ip), *prefix));
        result
    }

    /// Collect the router's own IPv4 LAN addresses.
    ///
    /// The DMZ must never point at the router itself: an inbound packet DNAT'd to
    /// a local address would be delivered to the box and answer from the wrong
    /// socket, so the operator would see "DMZ on, nothing reachable" with no clue
    /// why. The same `WanReachable` filter as [`Self::get_ipv4_lan_cidrs`] applies.
    pub async fn get_ipv4_lan_hosts(&self) -> Vec<Ipv4Addr> {
        let routes = self.ipv4_lan_ifaces.read().await;
        let mut hosts = Vec::new();

        for route in routes.values().flatten() {
            if route.mode == LanRouteMode::WanReachable {
                continue;
            }
            let IpAddr::V4(ip) = route.iface_ip else { continue };
            if ip.is_unspecified() || ip == Ipv4Addr::BROADCAST {
                continue;
            }
            if !hosts.contains(&ip) {
                hosts.push(ip);
            }
        }

        hosts.sort_unstable_by_key(|ip| u32::from(*ip));
        hosts
    }

    /// Collect the IPv4 LAN interfaces that own a real LAN prefix.
    ///
    /// This mirrors [`Self::get_ipv4_lan_cidrs`]'s `WanReachable` filter so
    /// default-TUN forwarding rules never target the management WAN link.
    pub async fn get_ipv4_lan_iface_names(&self) -> Vec<String> {
        let routes = self.ipv4_lan_ifaces.read().await;
        let mut names = Vec::new();

        for route in routes.values().flatten() {
            if route.mode == LanRouteMode::WanReachable {
                continue;
            }
            let IpAddr::V4(ip) = route.iface_ip else { continue };
            if ip.is_unspecified() || route.prefix > 32 {
                continue;
            }
            if !names.iter().any(|name| name == &route.iface_name) {
                names.push(route.iface_name.clone());
            }
        }

        names.sort();
        names
    }

    /// Collect the IPv6 prefixes this router has registered on the LAN side.
    ///
    /// v6 scope membership needs the same "is this prefix something this router
    /// actually owns" guard the v4 path has, otherwise a typo'd member silently
    /// never matches. Two differences from the v4 collector:
    ///
    /// * every registered key is included, whatever its `mode`. A static WAN v6
    ///   address registers its own host `/128` as `WanReachable` (path A on 220
    ///   does exactly this), and there is no separate LAN-side record for it; a
    ///   `WanReachable` LAN subnet still identifies the same /64 the clients are
    ///   on, so excluding it would make v6 scopes unusable without RA.
    /// * the prefix comes from the route key, not from `iface_ip`, because a
    ///   `NextHop` entry's `iface_ip` is the neighbour prefix while the key is
    ///   the served subnet.
    pub async fn get_ipv6_lan_cidrs(&self) -> Vec<(Ipv6Addr, u8)> {
        let routes = self.ipv6_lan_ifaces.read().await;
        let mut result = Vec::new();
        let mut seen = std::collections::HashSet::new();
        // A host `/128` key describes the router's own address, not the block
        // the clients on that link come from. Widen it to the prefix the
        // kernel actually assigned to that address (`ip -6 addr` shows the
        // static WAN v6 as `::220/64`), otherwise every real client CIDR is
        // refused as "outside LAN" and v6 slicing is untestable on a host that
        // only has path A configured.
        let iface_prefixes = kernel_ipv6_prefix_lengths();

        for key in routes.keys() {
            let mut prefix = key.prefix_len;
            if prefix > 128 {
                continue;
            }
            if prefix == 128
                && let Some(kernel_len) = iface_prefixes.get(&u128::from(key.subnet)).copied()
                && kernel_len > 0
                && kernel_len < 128
            {
                prefix = kernel_len;
            }
            let mask = if prefix == 0 { 0u128 } else { u128::MAX << (128 - prefix) };
            let network = Ipv6Addr::from(u128::from(key.subnet) & mask);
            if seen.insert((network, prefix)) {
                result.push((network, prefix));
            }
        }

        result.sort_unstable_by_key(|(ip, prefix)| (u128::from(*ip), *prefix));
        result
    }

    pub async fn insert_ipv4_lan_route(&self, key: &str, info: LanRouteInfo) {
        let mut routes = self.ipv4_lan_ifaces.write().await;
        let update = self.upsert_ipv4_lan_routes_for_owner(&mut routes, key, info);
        // Serialize publication with withdrawal: the LPM key has no interface component.
        self.sync_ipv4_lan_update(&routes, update);
    }

    pub async fn insert_ipv6_lan_route(&self, key: LanIPv6RouteKey, new_info: LanRouteInfo) {
        let mut routes = self.ipv6_lan_ifaces.write().await;
        let update = self.upsert_ipv6_lan_route_by_key(&mut routes, key, new_info);
        // Serialize publication with withdrawal: the LPM key has no interface component.
        if let Ipv6LanRouteUpdate::Changed { removed, added } = update {
            if let Some(old) = removed
                && !old.is_same_subnet(&added)
            {
                self.withdraw_ipv6_lan_route(&routes, old);
            }
            let wan = select_ipv6_host_route(&routes, &added)
                .filter(|r| r.mode == LanRouteMode::WanReachable);
            self.dataplane.add_lan_route(wan.cloned().unwrap_or(added));
        }
    }

    pub async fn remove_ipv4_lan_route(&self, key: &str) {
        let mut routes = self.ipv4_lan_ifaces.write().await;
        if let Some(removed_routes) = self.remove_ipv4_lan_routes_for_owner(&mut routes, key) {
            for entry in removed_routes.into_iter().flat_map(ipv4_dataplane_entries) {
                self.withdraw_ipv4_entry(&routes, entry);
            }
        }
    }

    pub async fn remove_ipv6_lan_route(&self, key: &str) {
        let mut routes = self.ipv6_lan_ifaces.write().await;
        for removed in self.remove_ipv6_lan_routes_for_iface(&mut routes, key) {
            self.withdraw_ipv6_lan_route(&routes, removed);
        }
    }

    pub async fn remove_ipv6_lan_route_by_key(&self, key: &LanIPv6RouteKey) {
        let mut routes = self.ipv6_lan_ifaces.write().await;
        if let Some(removed) = self.remove_ipv6_lan_route_by_key_inner(&mut routes, key) {
            self.withdraw_ipv6_lan_route(&routes, removed);
        }
    }

    fn sync_ipv4_lan_update(&self, routes: &Ipv4LanRoutesByOwner, update: Ipv4LanBucketUpdate) {
        let Ipv4LanBucketUpdate::Changed { removed, added } = update else { return };
        let added: Vec<_> = ipv4_dataplane_entries(added).collect();
        for old in removed.into_iter().flat_map(ipv4_dataplane_entries) {
            // Overwriting a shared LPM key doesn't require deleting it first.
            if !added.iter().any(|new| new.is_same_subnet(&old)) {
                self.withdraw_ipv4_entry(routes, old);
            }
        }
        for entry in added {
            let winner = ipv4_host_addr(&entry)
                .and_then(|ip| select_ipv4_host_route(routes, ip))
                .filter(|r| r.mode == LanRouteMode::WanReachable);
            self.dataplane.add_lan_route(winner.unwrap_or(entry));
        }
    }

    fn withdraw_ipv4_entry(&self, remaining: &Ipv4LanRoutesByOwner, entry: LanRouteInfo) {
        // The LPM key has no owner. Replace it in place if another owner still needs it.
        let survivor = if let Some(ip) = ipv4_host_addr(&entry) {
            select_ipv4_host_route(remaining, ip)
        } else {
            remaining
                .values()
                .flatten()
                .filter(|r| r.is_same_subnet(&entry))
                .min_by_key(|r| (r.mode == LanRouteMode::WanReachable, r.ifindex))
                .cloned()
        };
        if let Some(survivor) = survivor {
            self.dataplane.add_lan_route(survivor);
        } else {
            self.dataplane.del_lan_route(entry);
        }
    }

    fn withdraw_ipv6_lan_route(&self, remaining: &Ipv6LanRoutesByKey, removed: LanRouteInfo) {
        // PD links use the same host IID. With overlapping delegations two
        // interfaces can own the same /128, but rt6_lan_map has just one entry.
        if let Some(survivor) = select_ipv6_host_route(remaining, &removed) {
            self.dataplane.add_lan_route(survivor.clone());
        } else {
            self.dataplane.del_lan_route(removed);
        }
    }

    pub async fn get_all_ipv4_lan_routes(&self) -> Ipv4LanRoutesByOwner {
        clone_locked_state(&self.ipv4_lan_ifaces).await
    }

    pub async fn get_all_ipv6_lan_routes(&self) -> Ipv6LanRoutesByKey {
        clone_locked_state(&self.ipv6_lan_ifaces).await
    }

    pub async fn print_lan_ifaces(&self) {
        {
            let lock = self.ipv4_lan_ifaces.read().await;
            tracing::info!("ipv4 lan ifaces: {:?}", lock)
        }

        {
            let lock = self.ipv6_lan_ifaces.read().await;
            tracing::info!("ipv6 lan ifaces: {:?}", lock)
        }
    }
}

/// Address → prefix length as assigned by the kernel, read from
/// `/proc/net/if_inet6`. One line is
/// `addr ifindex plen scope flags iface`, with addr in network-byte-order hex
/// and the four numeric fields in hex. A `/128` route key only tells the
/// router's own host address; this is the only place that knows the block
/// behind it.
fn kernel_ipv6_prefix_lengths() -> std::collections::HashMap<u128, u8> {
    match std::fs::read_to_string("/proc/net/if_inet6") {
        Ok(text) => parse_if_inet6(&text),
        Err(_) => std::collections::HashMap::new(),
    }
}

/// Parse `/proc/net/if_inet6`.
///
/// The field order matters: the **second** field is the interface index, the
/// **third** is the prefix length. Reading the index as the length widens a
/// `/128` host into `/ifindex` (e.g. `ens18` at ifindex 2 → a `/2` LAN route),
/// so this order is locked by a test.
fn parse_if_inet6(text: &str) -> std::collections::HashMap<u128, u8> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(addr), Some(_ifindex), Some(plen)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if addr.len() != 32 {
            continue;
        }
        let (Ok(parsed), Ok(plen)) = (u128::from_str_radix(addr, 16), u8::from_str_radix(plen, 16))
        else {
            continue;
        };
        if plen > 128 {
            continue;
        }
        map.insert(parsed, plen);
    }
    map
}

#[cfg(test)]
mod kernel_iface_prefix_tests {
    use super::parse_if_inet6;

    #[test]
    fn host_keys_can_be_widened_to_the_kernel_prefix() {
        // Real `/proc/net/if_inet6` shape: `addr ifindex plen scope flags iface`.
        // 2408:8256:1475:5ee4::220/64 on ens18 (ifindex 02), plus lo's ::1/128.
        // Addresses are formatted from u128 so a hand-typed hex typo cannot
        // silently turn the fixture into a "skipped line" again.
        let wan = 0x2408_8256_1475_5ee4_0000_0000_0000_0220u128;
        let text = format!("{wan:032x} 02 40 00 00 656e733138\n{:032x} 01 80 10 80 6c6f\n", 1u128);
        let map = parse_if_inet6(&text);
        assert_eq!(map.get(&wan).copied(), Some(64), "static WAN v6 host is widened to its /64");
        assert_eq!(map.get(&1u128).copied(), Some(128));
        assert!(parse_if_inet6("garbage\n").is_empty());
    }

    #[test]
    fn ifindex_is_not_mistaken_for_the_prefix_length() {
        // ifindex 2 would widen a /128 into a /2 LAN route; the parser must not
        // read the index as the length, and an out-of-range length is dropped.
        let text = "20010db8000000000000000000000001 02 80 00 00 6c6f\n\
                    20010db8000000000000000000000002 02 90 00 00 6c6f\n";
        let map = parse_if_inet6(text);
        assert_eq!(map.get(&0x2001_0db8_0000_0000_0000_0000_0000_0001u128).copied(), Some(128));
        assert_eq!(map.get(&0x2001_0db8_0000_0000_0000_0000_0000_0002u128).copied(), None);
    }
}
