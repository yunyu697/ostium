//! Per-flow WAN target-slot maps (`rt4/6_target_slot_map`): weighted-slot
//! replacement/clear keyed by flow_id.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use landscape_common::config::FlowId;
use landscape_common::sys_service::route_service::WanRouteTarget;
use libbpf_rs::{MapCore, MapFlags};
use zerocopy::IntoBytes;

use crate::maps::{
    LandscapeMapPath, Route4LanScopeKey, Route4SlotKey, Route4TargetInfo, Route6LanScopeKey,
    Route6SlotKey, Route6TargetInfo,
};
const FLOW_TARGET_SLOT_COUNT: usize = 16;
/// Slot count of the pinned `lan_default_drop_allow_v6` array (see
/// `maps/route/init.rs` and `bpf/route/lan_default_drop.h`).
const LAN_DEFAULT_DROP_ALLOW_V6_SLOTS: usize = 16;
pub fn replace_wan_route_slots_v4(
    paths: &LandscapeMapPath,
    flow_id: FlowId,
    targets: &[(WanRouteTarget, u32)],
) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt4_slot_map).unwrap();
    replace_wan_route_slots_v4_with_map(&rt_target_map, flow_id, targets);
}

pub fn replace_wan_route_slots_v6(
    paths: &LandscapeMapPath,
    flow_id: FlowId,
    targets: &[(WanRouteTarget, u32)],
) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt6_slot_map).unwrap();
    replace_wan_route_slots_v6_with_map(&rt_target_map, flow_id, targets);
}

pub fn del_wan_route_slots_v4(paths: &LandscapeMapPath, flow_id: FlowId) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt4_slot_map).unwrap();
    clear_wan_route_slots_v4(&rt_target_map, flow_id);
}

pub fn del_wan_route_slots_v6(paths: &LandscapeMapPath, flow_id: FlowId) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt6_slot_map).unwrap();
    clear_wan_route_slots_v6(&rt_target_map, flow_id);
}

/// Install flow-0 slots in the LAN-only default map. The WAN egress path keeps
/// using `rt4_slot_map`, so host/management traffic is unaffected.
pub fn replace_lan_default_slots_v4(paths: &LandscapeMapPath, targets: &[(WanRouteTarget, u32)]) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt4_lan_default_map).unwrap();
    replace_wan_route_slots_v4_with_map(&rt_target_map, 0, targets);
}

pub fn del_lan_default_slots_v4(paths: &LandscapeMapPath) {
    let rt_target_map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt4_lan_default_map).unwrap();
    clear_wan_route_slots_v4(&rt_target_map, 0);
}

/// Install per-scope LAN memberships: which client CIDRs belong to a
/// non-default scope and where their traffic leaves. Replaces the whole table —
/// membership is owned by the DB, so a scope removal must not leave a prefix
/// behind that silently keeps stealing those clients.
///
/// `entries` carries `(client_cidr, prefixlen, target)`; the target is the
/// resolved egress (app TUN or WAN chain) that scope currently points at.
pub fn replace_lan_scope_targets_v4(
    paths: &LandscapeMapPath,
    entries: &[(Ipv4Addr, u8, WanRouteTarget)],
) {
    let map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt4_lan_scope_map).unwrap();
    replace_lan_scope_targets_v4_with_map(&map, entries);
}

/// LPM key for a client prefix: the trie compares stored prefixes byte-wise
/// against the lookups' `prefixlen = 32` probe, so the address must be stored
/// in network order (same wire layout as `rt4_lan_map`).
pub(crate) fn lan_scope_key_v4(addr: Ipv4Addr, prefixlen: u8) -> Route4LanScopeKey {
    Route4LanScopeKey {
        prefixlen: u32::from(prefixlen),
        addr: addr.to_bits().to_be(),
    }
}

pub(crate) fn replace_lan_scope_targets_v4_with_map<T>(
    map: &T,
    entries: &[(Ipv4Addr, u8, WanRouteTarget)],
) where
    T: MapCore,
{
    // Whole-table replace: drop every prefix this panel wrote before, then
    // insert the current set. Wildcard `/0` is refused — it would make one
    // scope own the entire LAN, which is the default scope's job.
    let stale: Vec<Vec<u8>> = map.keys().collect();
    for key in &stale {
        if let Err(e) = map.delete(key) {
            tracing::error!("delete stale lan scope entry error:{e:?}");
        }
    }

    let pairs = lan_scope_pairs(entries);
    if pairs.is_empty() {
        return;
    }

    let key_bytes: Vec<u8> = pairs.iter().flat_map(|(k, _)| k.as_bytes().to_vec()).collect();
    let value_bytes: Vec<u8> = pairs.iter().flat_map(|(_, v)| v.as_bytes().to_vec()).collect();
    if let Err(e) =
        map.update_batch(&key_bytes, &value_bytes, pairs.len() as u32, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("replace ipv4 lan scope batch error:{e:?}");
    }
}

/// Normalise the requested membership set into map pairs: refuse the wildcard
/// `/0` prefix (that is the default scope's job), refuse a prefixlen outside
/// `1..=32`, and collapse duplicate prefixes so the batch stays deterministic.
pub(crate) fn lan_scope_pairs(
    entries: &[(Ipv4Addr, u8, WanRouteTarget)],
) -> Vec<(Route4LanScopeKey, Route4TargetInfo)> {
    let mut pairs: Vec<(Route4LanScopeKey, Route4TargetInfo)> = Vec::new();
    for (cidr, prefixlen, target) in entries {
        if *prefixlen == 0 || *prefixlen > 32 {
            tracing::warn!("skip lan scope entry with invalid prefixlen /{prefixlen} for {cidr}");
            continue;
        }
        let key = lan_scope_key_v4(*cidr, *prefixlen);
        if pairs.iter().any(|(existing, _)| *existing == key) {
            continue;
        }
        pairs.push((
            key,
            Route4TargetInfo {
                ifindex: target.info.ifindex,
                has_mac: u8::from(target.info.mac.is_some()),
                is_docker: u8::from(target.info.is_docker),
                link_chain_id: target.link_chain_id,
            },
        ));
    }
    pairs
}

/// IPv6 half of [`replace_lan_scope_targets_v4`]: same whole-table replace
/// semantics, same target value shape, only the client prefix family differs.
/// A v4 change does not touch this table and vice versa, so each family keeps
/// its own rebuild call and a v6 scope can go live while v4 membership is
/// untouched.
pub fn replace_lan_scope_targets_v6(
    paths: &LandscapeMapPath,
    entries: &[(Ipv6Addr, u8, WanRouteTarget)],
) {
    let map = libbpf_rs::MapHandle::from_pinned_path(&paths.rt6_lan_scope_map).unwrap();
    replace_lan_scope_targets_v6_with_map(&map, entries);
}

/// LPM key for an IPv6 client prefix: `prefixlen` is the stored prefix length,
/// the address is kept in network byte order (same layout as `rt6_lan_map`).
pub(crate) fn lan_scope_key_v6(addr: Ipv6Addr, prefixlen: u8) -> Route6LanScopeKey {
    Route6LanScopeKey {
        prefixlen: u32::from(prefixlen),
        addr: addr.octets(),
    }
}

pub(crate) fn replace_lan_scope_targets_v6_with_map<T>(
    map: &T,
    entries: &[(Ipv6Addr, u8, WanRouteTarget)],
) where
    T: MapCore,
{
    let stale: Vec<Vec<u8>> = map.keys().collect();
    for key in &stale {
        if let Err(e) = map.delete(key) {
            tracing::error!("delete stale lan scope v6 entry error:{e:?}");
        }
    }

    let pairs = lan_scope_pairs_v6(entries);
    if pairs.is_empty() {
        return;
    }

    let key_bytes: Vec<u8> = pairs.iter().flat_map(|(k, _)| k.as_bytes().to_vec()).collect();
    let value_bytes: Vec<u8> = pairs.iter().flat_map(|(_, v)| v.as_bytes().to_vec()).collect();
    if let Err(e) =
        map.update_batch(&key_bytes, &value_bytes, pairs.len() as u32, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("replace ipv6 lan scope batch error:{e:?}");
    }
}

/// IPv6 mirror of [`lan_scope_pairs`]: refuse `/0` and anything beyond `/128`,
/// collapse duplicates so the batch stays deterministic.
pub(crate) fn lan_scope_pairs_v6(
    entries: &[(Ipv6Addr, u8, WanRouteTarget)],
) -> Vec<(Route6LanScopeKey, Route6TargetInfo)> {
    let mut pairs: Vec<(Route6LanScopeKey, Route6TargetInfo)> = Vec::new();
    for (cidr, prefixlen, target) in entries {
        if *prefixlen == 0 || *prefixlen > 128 {
            tracing::warn!(
                "skip lan scope v6 entry with invalid prefixlen /{prefixlen} for {cidr}"
            );
            continue;
        }
        let key = lan_scope_key_v6(*cidr, *prefixlen);
        if pairs.iter().any(|(existing, _)| *existing == key) {
            continue;
        }
        pairs.push((
            key,
            Route6TargetInfo {
                ifindex: target.info.ifindex,
                has_mac: u8::from(target.info.mac.is_some()),
                is_docker: u8::from(target.info.is_docker),
                link_chain_id: target.link_chain_id,
            },
        ));
    }
    pairs
}

/// Arm or disarm the deliberate LAN break switch. While armed, every
/// LAN-originated flow-0 packet is dropped on the LAN ingress paths, so a
/// scope with `fallback_action=drop` cannot leak to the physical WAN even
/// through a remembered LAN cache entry.
///
/// `allow_v4` / `allow_v6` are the router's own LAN addresses (network byte
/// order once written): those packets never touch a WAN and stay reachable,
/// otherwise a dark scope would also cut the panel/DNS used to undo it.
pub fn set_lan_default_drop(
    paths: &LandscapeMapPath,
    on: bool,
    allow_v4: &[Ipv4Addr],
    allow_v6: &[Ipv6Addr],
) {
    let map = libbpf_rs::MapHandle::from_pinned_path(&paths.lan_default_drop).unwrap();
    let allow_map =
        libbpf_rs::MapHandle::from_pinned_path(&paths.lan_default_drop_allow_v4).unwrap();
    let allow6_map =
        libbpf_rs::MapHandle::from_pinned_path(&paths.lan_default_drop_allow_v6).unwrap();
    // Disarming always empties the exemption set: a later arm rebuilds it from
    // the then-current LAN addresses, so nothing stale can survive a hotspot
    // address change.
    let allow: &[Ipv4Addr] = if on { allow_v4 } else { &[] };
    let allow6: &[Ipv6Addr] = if on { allow_v6 } else { &[] };
    sync_lan_default_drop_allow_v4(&allow_map, allow);
    sync_lan_default_drop_allow_v6(&allow6_map, allow6);
    set_lan_default_drop_with_map(&map, on);
}

/// Replace the exemption set wholesale so a changed LAN address cannot leave a
/// stale entry behind (entries only matter while the switch is armed).
pub(crate) fn sync_lan_default_drop_allow_v4(map: &libbpf_rs::MapHandle, allow_v4: &[Ipv4Addr]) {
    let stale: Vec<Vec<u8>> = map.keys().collect();
    for key in stale {
        let _ = map.delete(key.as_slice());
    }
    let value: u8 = 1;
    for ip in allow_v4 {
        let key = ip.octets();
        map.update(key.as_slice(), value.as_bytes(), MapFlags::ANY)
            .expect("fill lan_default_drop_allow_v4");
    }
}

/// Same wholesale-replace contract as v4, but into a single array element (key
/// 0) that holds a fixed table of 16 addresses. One lookup per packet on the
/// ingress path, then a constant-bound compare over the table: a slot-per-key
/// layout needed a lookup per slot and the verifier rejected that loop.
/// Unused entries are written back as the all-zero address (never a real
/// destination).
pub(crate) fn sync_lan_default_drop_allow_v6(map: &libbpf_rs::MapHandle, allow_v6: &[Ipv6Addr]) {
    let mut table = [0u8; LAN_DEFAULT_DROP_ALLOW_V6_SLOTS * 16];
    for (idx, ip) in allow_v6.iter().take(LAN_DEFAULT_DROP_ALLOW_V6_SLOTS).enumerate() {
        table[idx * 16..idx * 16 + 16].copy_from_slice(&ip.octets());
    }
    let key: u32 = 0;
    map.update(key.to_le_bytes().as_slice(), &table, MapFlags::ANY)
        .expect("fill lan_default_drop_allow_v6");
}

pub(crate) fn set_lan_default_drop_with_map(map: &libbpf_rs::MapHandle, on: bool) {
    let key: u32 = 0;
    if on {
        let value: u32 = 1;
        map.update(key.as_bytes(), value.as_bytes(), MapFlags::ANY).expect("arm lan_default_drop");
    } else {
        // Deleting an absent key is an error in libbpf, so only delete when
        // the switch is actually armed.
        if map.lookup(key.as_bytes(), MapFlags::ANY).ok().flatten().is_some() {
            map.delete(key.as_bytes()).expect("disarm lan_default_drop");
        }
    }
}

/// Replace the eBPF device-guard block set wholesale.
///
/// The nft `forward` table is bypassed by the LAN ingress TC redirect, so the
/// ingress program consults this pinned map before it picks a WAN. Empty set
/// clears every block. The caller passes raw 6-byte MACs (wire order), which
/// is exactly what `bpf_skb_load_bytes(skb, 6, ...)` reads from the source
/// address.
pub fn set_device_guard_blocked_macs(
    paths: &crate::LandscapeMapPath,
    macs: &[[u8; 6]],
) -> Result<(), String> {
    let pinned = libbpf_rs::MapHandle::from_pinned_path(&paths.device_guard_blocked_mac)
        .map_err(|e| format!("open device_guard_blocked_mac: {e}"))?;
    let mut maps = vec![pinned];
    // The skeleton may keep the program on an anonymous map instance when
    // libbpf declines to reuse the pinned one. Mirror the set into every live
    // map with the same shape so the ingress path always sees the block set.
    let mut id = 0u32;
    loop {
        let mut next = 0u32;
        let ret = unsafe { libbpf_sys::bpf_map_get_next_id(id, &mut next) };
        if ret != 0 {
            break;
        }
        id = next;
        if let Ok(map) = libbpf_rs::MapHandle::from_map_id(id)
            && map.name().to_string_lossy().starts_with("device_guard_bl")
            && map.key_size() == 6
            && map.value_size() == 1
        {
            maps.push(map);
        }
    }
    for map in &maps {
        let stale: Vec<Vec<u8>> = map.keys().collect();
        for key in stale {
            let _ = map.delete(key.as_slice());
        }
        let value: u8 = 1;
        for mac in macs {
            map.update(mac.as_slice(), value.as_bytes(), MapFlags::ANY)
                .map_err(|e| format!("fill device_guard_blocked_mac: {e}"))?;
        }
    }
    Ok(())
}

fn build_slot_indices(weights: &[u32]) -> Vec<usize> {
    let total_weight: u32 = weights.iter().sum();
    if total_weight == 0 {
        return Vec::new();
    }

    let mut current = vec![0i64; weights.len()];
    let mut slots = Vec::with_capacity(FLOW_TARGET_SLOT_COUNT);
    for _ in 0..FLOW_TARGET_SLOT_COUNT {
        let mut best_idx = None;
        let mut best_score = i64::MIN;
        for (idx, weight) in weights.iter().enumerate() {
            if *weight == 0 {
                continue;
            }
            current[idx] += *weight as i64;
            if current[idx] > best_score {
                best_score = current[idx];
                best_idx = Some(idx);
            }
        }

        let Some(best_idx) = best_idx else {
            break;
        };

        current[best_idx] -= total_weight as i64;
        slots.push(best_idx);
    }
    slots
}

pub(crate) fn replace_wan_route_slots_v4_with_map<T>(
    rt_target_map: &T,
    flow_id: FlowId,
    targets: &[(WanRouteTarget, u32)],
) where
    T: MapCore,
{
    let filtered: Vec<_> = targets
        .iter()
        .filter(|(target, weight)| *weight > 0 && matches!(target.info.gateway_ip, IpAddr::V4(_)))
        .collect();
    if filtered.is_empty() {
        clear_wan_route_slots_v4(rt_target_map, flow_id);
        return;
    }

    let weights: Vec<u32> = filtered.iter().map(|(_, weight)| *weight).collect();
    let slots = build_slot_indices(&weights);
    let slot_count = slots.len() as u32;
    let mut keys = Vec::with_capacity(slots.len() * std::mem::size_of::<Route4SlotKey>());
    let mut values = Vec::with_capacity(slots.len() * std::mem::size_of::<Route4TargetInfo>());

    for (slot, target_index) in slots.into_iter().enumerate() {
        let (target, _) = filtered[target_index];
        let key = Route4SlotKey { flow_id, slot: slot as u32 };
        let value = Route4TargetInfo {
            ifindex: target.info.ifindex,
            has_mac: u8::from(target.info.mac.is_some()),
            is_docker: u8::from(target.info.is_docker),
            link_chain_id: target.link_chain_id,
        };

        keys.extend_from_slice(key.as_bytes());
        values.extend_from_slice(value.as_bytes());
    }

    if let Err(e) =
        rt_target_map.update_batch(&keys, &values, slot_count, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("replace ipv4 wan slot batch error:{e:?}");
    }
}

pub(crate) fn replace_wan_route_slots_v6_with_map<T>(
    rt_target_map: &T,
    flow_id: FlowId,
    targets: &[(WanRouteTarget, u32)],
) where
    T: MapCore,
{
    let filtered: Vec<_> = targets
        .iter()
        .filter(|(target, weight)| *weight > 0 && matches!(target.info.gateway_ip, IpAddr::V6(_)))
        .collect();
    if filtered.is_empty() {
        clear_wan_route_slots_v6(rt_target_map, flow_id);
        return;
    }

    let weights: Vec<u32> = filtered.iter().map(|(_, weight)| *weight).collect();
    let slots = build_slot_indices(&weights);
    let slot_count = slots.len() as u32;
    let mut keys = Vec::with_capacity(slots.len() * std::mem::size_of::<Route6SlotKey>());
    let mut values = Vec::with_capacity(slots.len() * std::mem::size_of::<Route6TargetInfo>());

    for (slot, target_index) in slots.into_iter().enumerate() {
        let (target, _) = filtered[target_index];
        let key = Route6SlotKey { flow_id, slot: slot as u32 };
        let value = Route6TargetInfo {
            ifindex: target.info.ifindex,
            has_mac: u8::from(target.info.mac.is_some()),
            is_docker: u8::from(target.info.is_docker),
            link_chain_id: target.link_chain_id,
        };

        keys.extend_from_slice(key.as_bytes());
        values.extend_from_slice(value.as_bytes());
    }

    if let Err(e) =
        rt_target_map.update_batch(&keys, &values, slot_count, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("replace ipv6 wan slot batch error:{e:?}");
    }
}

#[allow(clippy::field_reassign_with_default)]
fn clear_wan_route_slots_v4<T>(rt_target_map: &T, flow_id: FlowId)
where
    T: MapCore,
{
    let mut keys =
        Vec::with_capacity(FLOW_TARGET_SLOT_COUNT * std::mem::size_of::<Route4SlotKey>());
    let mut count = 0;
    for slot in 0..FLOW_TARGET_SLOT_COUNT as u32 {
        let mut key = Route4SlotKey::default();
        key.flow_id = flow_id;
        key.slot = slot;
        let key_bytes = key.as_bytes();
        match rt_target_map.lookup(key_bytes, MapFlags::ANY) {
            Ok(Some(_)) => {
                count += 1;
                keys.extend_from_slice(key_bytes);
            }
            Ok(None) => {}
            Err(e) => tracing::error!("lookup ipv4 wan slot before delete error:{e:?}"),
        }
    }

    if count > 0
        && let Err(e) = rt_target_map.delete_batch(&keys, count, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("delete ipv4 wan slot batch error:{e:?}");
    }
}

#[allow(clippy::field_reassign_with_default)]
fn clear_wan_route_slots_v6<T>(rt_target_map: &T, flow_id: FlowId)
where
    T: MapCore,
{
    let mut keys =
        Vec::with_capacity(FLOW_TARGET_SLOT_COUNT * std::mem::size_of::<Route6SlotKey>());
    let mut count = 0;
    for slot in 0..FLOW_TARGET_SLOT_COUNT as u32 {
        let mut key = Route6SlotKey::default();
        key.flow_id = flow_id;
        key.slot = slot;
        let key_bytes = key.as_bytes();
        match rt_target_map.lookup(key_bytes, MapFlags::ANY) {
            Ok(Some(_)) => {
                count += 1;
                keys.extend_from_slice(key_bytes);
            }
            Ok(None) => {}
            Err(e) => tracing::error!("lookup ipv6 wan slot before delete error:{e:?}"),
        }
    }

    if count > 0
        && let Err(e) = rt_target_map.delete_batch(&keys, count, MapFlags::ANY, MapFlags::ANY)
    {
        tracing::error!("delete ipv6 wan slot batch error:{e:?}");
    }
}

#[cfg(test)]
mod slot_tests {
    use super::build_slot_indices;

    fn counts(slots: &[usize], target_count: usize) -> Vec<usize> {
        let mut counts = vec![0; target_count];
        for &slot in slots {
            counts[slot] += 1;
        }
        counts
    }

    #[test]
    fn slot_builder_balances_equal_weights() {
        let slots = build_slot_indices(&[1, 1]);
        assert_eq!(slots.len(), 16);
        assert_eq!(counts(&slots, 2), vec![8, 8]);
    }

    #[test]
    fn slot_builder_respects_three_to_one_ratio() {
        let slots = build_slot_indices(&[3, 1]);
        assert_eq!(slots.len(), 16);
        assert_eq!(counts(&slots, 2), vec![12, 4]);
    }

    #[test]
    fn slot_builder_skips_zero_weight_targets() {
        let slots = build_slot_indices(&[2, 0, 1]);
        assert_eq!(slots.len(), 16);
        assert_eq!(counts(&slots, 3), vec![11, 0, 5]);
    }

    #[test]
    fn slot_builder_fills_all_slots_for_single_target() {
        let slots = build_slot_indices(&[1]);
        assert_eq!(slots.len(), 16);
        assert_eq!(counts(&slots, 1), vec![16]);
    }

    #[test]
    fn slot_builder_distributes_prime_sum_weights() {
        let slots = build_slot_indices(&[5, 2]);
        assert_eq!(slots.len(), 16);
        // 5:2 ratio over 16 slots → 11:5 (nearest integer distribution)
        assert_eq!(counts(&slots, 2), vec![11, 5]);
    }
}
