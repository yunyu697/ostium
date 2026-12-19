//! Startup creation/pinning of the route-domain maps and their verdict
//! caches.
//!
//! Creation parameters mirror the C `SEC(".maps")` definitions in
//! `src/bpf/route/route4_lan.h`, `route6_lan.h`, `route4_slot.h`,
//! `route6_slot.h`, `route4_cache.h` and `route6_cache.h`. The LAN route
//! maps / target slots / cache outers are
//! rebuilt on every boot (their entries are re-synced from user space), while
//! the per-flow rule outers (`flow4/6_dns_map`, `flow4/6_ip_map`) live in the
//! `flow_dns` / `flow_wanip` init modules. Passing the pin paths explicitly
//! lets tests create the maps under an isolated (temporary) bpffs directory.

use std::mem::size_of;
use std::path::Path;

use libbpf_rs::{MapHandle, MapType, libbpf_sys};

use crate::bpf_error::LdEbpfResult;
use crate::maps::{InnerMapSpec, MapCreateSpec, recreate_pinned_map};

use super::cache;
use super::types::{
    Route4CacheKey, Route4CacheValue, Route4LanInfo, Route4LanKey, Route4LanScopeKey,
    Route4SlotKey, Route4TargetInfo, Route6CacheKey, Route6CacheValue, Route6LanInfo, Route6LanKey,
    Route6LanScopeKey, Route6SlotKey, Route6TargetInfo,
};

const LAN_ROUTE_MAX_ENTRIES: u32 = 1024;
const TARGET_SLOT_MAX_ENTRIES: u32 = 4096;
const ROUTE_CACHE_MAX_ENTRIES: u32 = 65536;
/// Outer ARRAY_OF_MAPS capacity (indexed by cache type WAN/LAN).
const ROUTE_CACHE_OUTER_ENTRIES: u32 = 2;

/// Pin 文件名 = C map 符号名（见 `route4_lan.h` / `route4_slot.h` 等）。
pub(crate) const RT4_LAN_MAP_PIN: &str = "rt4_lan_map";
pub(crate) const RT6_LAN_MAP_PIN: &str = "rt6_lan_map";
pub(crate) const RT4_SLOT_MAP_PIN: &str = "rt4_slot_map";
pub(crate) const RT4_LAN_DEFAULT_MAP_PIN: &str = "rt4_lan_default_map";
/// 按源地址划分 scope 的 LAN 出口表（LPM trie，见 `route4_lan_scope.h`）。
pub(crate) const RT4_LAN_SCOPE_MAP_PIN: &str = "rt4_lan_scope_map";
/// IPv6 对称表：按源地址划分 scope 的 LAN v6 出口（见 `route6_lan_scope.h`）。
pub(crate) const RT6_LAN_SCOPE_MAP_PIN: &str = "rt6_lan_scope_map";
/// 维护窗口内的 LAN 断网开关：key 0 存在即丢包（见 `lan_default_drop.h`）。
pub(crate) const LAN_DEFAULT_DROP_PIN: &str = "lan_default_drop";
/// 设备治理阻断 MAC 集合（见 `route/device_guard.h`）。
pub(crate) const DEVICE_GUARD_BLOCKED_MAC_PIN: &str = "device_guard_blocked_mac";
/// 断网期间仍放行的目的地址（路由器自己的 LAN IPv4 地址）。
pub(crate) const LAN_DEFAULT_DROP_ALLOW_V4_PIN: &str = "lan_default_drop_allow_v4";
/// 断网期间仍放行的目的地址（路由器自己的 LAN IPv6 地址）。
pub(crate) const LAN_DEFAULT_DROP_ALLOW_V6_PIN: &str = "lan_default_drop_allow_v6";
pub(crate) const RT6_SLOT_MAP_PIN: &str = "rt6_slot_map";
pub(crate) const RT4_CACHE_MAP_PIN: &str = "rt4_cache_map";
pub(crate) const RT6_CACHE_MAP_PIN: &str = "rt6_cache_map";

/// `rt4_lan_map`: `BPF_MAP_TYPE_LPM_TRIE`, key `route4_lan_key` (8), value
/// `route4_lan_info` (16), 1024 entries, `BPF_F_NO_PREALLOC`.
pub(crate) const RT4_LAN_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::LpmTrie,
    name: RT4_LAN_MAP_PIN,
    key_size: size_of::<Route4LanKey>() as u32,
    value_size: size_of::<Route4LanInfo>() as u32,
    max_entries: LAN_ROUTE_MAX_ENTRIES,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt6_lan_map`: `BPF_MAP_TYPE_LPM_TRIE`, key `route6_lan_key` (20), value
/// `route6_lan_info` (32), 1024 entries, `BPF_F_NO_PREALLOC`.
pub(crate) const RT6_LAN_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::LpmTrie,
    name: RT6_LAN_MAP_PIN,
    key_size: size_of::<Route6LanKey>() as u32,
    value_size: size_of::<Route6LanInfo>() as u32,
    max_entries: LAN_ROUTE_MAX_ENTRIES,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt4_slot_map`: `BPF_MAP_TYPE_HASH`, key
/// `route4_slot_key` (8), value `route4_target_info` (8), 4096
/// entries, `BPF_F_NO_PREALLOC`.
pub(crate) const RT4_SLOT_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: RT4_SLOT_MAP_PIN,
    key_size: size_of::<Route4SlotKey>() as u32,
    value_size: size_of::<Route4TargetInfo>() as u32,
    max_entries: TARGET_SLOT_MAX_ENTRIES,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt4_lan_default_map`: LAN-only default target, flow-0 keys in the
/// `tc_lan_ingress_route` program. Kept separate from `rt4_slot_map` so the
/// WAN egress path never follows an app TUN.
pub(crate) const RT4_LAN_DEFAULT_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: RT4_LAN_DEFAULT_MAP_PIN,
    key_size: size_of::<Route4SlotKey>() as u32,
    value_size: size_of::<Route4TargetInfo>() as u32,
    max_entries: 16,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt4_lan_scope_map`: per-scope LAN egress keyed by the client *source*
/// address (`BPF_MAP_TYPE_LPM_TRIE`). A group/device scope owns a CIDR slice,
/// which the whole-LAN `rt4_lan_default_map` cannot express. Values share
/// `route4_target_info` with the slot maps so the redirect path is identical.
pub(crate) const RT4_LAN_SCOPE_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::LpmTrie,
    name: RT4_LAN_SCOPE_MAP_PIN,
    key_size: size_of::<Route4LanScopeKey>() as u32,
    value_size: size_of::<Route4TargetInfo>() as u32,
    max_entries: 256,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt6_lan_scope_map`: IPv6 mirror of `rt4_lan_scope_map`, same LPM shape and
/// same `route6_target_info` value as the v6 slot table so the redirect path is
/// identical. Membership is DB-owned and rebuilt at boot and on every change.
pub(crate) const RT6_LAN_SCOPE_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::LpmTrie,
    name: RT6_LAN_SCOPE_MAP_PIN,
    key_size: size_of::<Route6LanScopeKey>() as u32,
    value_size: size_of::<Route6TargetInfo>() as u32,
    max_entries: 256,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `lan_default_drop`: deliberate LAN break switch, `BPF_MAP_TYPE_HASH`,
/// key `u32` (only 0 is used), value `u32` (non-zero = drop). An absent key
/// means "keep going", so an unarmed switch costs one failed lookup.
pub(crate) const LAN_DEFAULT_DROP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: LAN_DEFAULT_DROP_PIN,
    key_size: 4,
    value_size: 4,
    max_entries: 2,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `lan_default_drop_allow_v4`: destinations exempt from the break switch,
/// `BPF_MAP_TYPE_HASH`, key `__be32` LAN host address, value `u8`. Filled by
/// user space from the current LAN host addresses every time the switch arms,
/// so a changed LAN address does not leave a stale exemption behind.
pub(crate) const LAN_DEFAULT_DROP_ALLOW_V4_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: LAN_DEFAULT_DROP_ALLOW_V4_PIN,
    key_size: 4,
    value_size: 1,
    max_entries: 16,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `lan_default_drop_allow_v6`: the IPv6 half of the exemption set,
/// `BPF_MAP_TYPE_ARRAY` with a single element (key 0) holding a 16-entry table
/// of `struct in6_addr` (256 bytes). One lookup per packet, then a
/// constant-bound compare loop, so the program stays verifier-loadable;
/// per-address array slots needed one lookup per slot and the resulting loop
/// was rejected. Unused entries stay all-zero and the all-zero address is
/// never a real destination. Rebuilt on every arm like the v4 map.
pub(crate) const LAN_DEFAULT_DROP_ALLOW_V6_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Array,
    name: LAN_DEFAULT_DROP_ALLOW_V6_PIN,
    key_size: 4,
    value_size: 256,
    max_entries: 1,
    map_flags: 0,
    inner: None,
};

/// `device_guard_blocked_mac`: C2 device-governance block set,
/// `BPF_MAP_TYPE_HASH`, key = source MAC (6 bytes), value `u8`. Mirrored
/// wholesale from the guard state on every apply; an empty map means
/// "nothing blocked", so the ingress path only pays one failed lookup.
pub(crate) const DEVICE_GUARD_BLOCKED_MAC_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: DEVICE_GUARD_BLOCKED_MAC_PIN,
    key_size: 6,
    value_size: 1,
    max_entries: 1024,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `rt6_slot_map`: `BPF_MAP_TYPE_HASH`, key
/// `route6_slot_key` (8), value `route6_target_info` (8), 4096
/// entries, `BPF_F_NO_PREALLOC`.
pub(crate) const RT6_SLOT_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: RT6_SLOT_MAP_PIN,
    key_size: size_of::<Route6SlotKey>() as u32,
    value_size: size_of::<Route6TargetInfo>() as u32,
    max_entries: TARGET_SLOT_MAX_ENTRIES,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// Inner template `rt4_each_cache`: `BPF_MAP_TYPE_LRU_HASH`, 65536 entries.
pub(crate) const EACH_V4_CACHE: InnerMapSpec = InnerMapSpec {
    map_type: MapType::LruHash,
    name: "rt4_each_cache",
    key_size: size_of::<Route4CacheKey>() as u32,
    value_size: size_of::<Route4CacheValue>() as u32,
    max_entries: ROUTE_CACHE_MAX_ENTRIES,
    map_flags: 0,
};

/// Inner template `rt6_each_cache`: `BPF_MAP_TYPE_LRU_HASH`, 65536 entries.
pub(crate) const EACH_V6_CACHE: InnerMapSpec = InnerMapSpec {
    map_type: MapType::LruHash,
    name: "rt6_each_cache",
    key_size: size_of::<Route6CacheKey>() as u32,
    value_size: size_of::<Route6CacheValue>() as u32,
    max_entries: ROUTE_CACHE_MAX_ENTRIES,
    map_flags: 0,
};

/// `rt4_cache_map`: `BPF_MAP_TYPE_ARRAY_OF_MAPS`, key `u32` cache type, 2
/// entries, inner `rt4_each_cache`.
pub(crate) const RT4_CACHE_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::ArrayOfMaps,
    name: RT4_CACHE_MAP_PIN,
    key_size: 4,
    value_size: 4,
    max_entries: ROUTE_CACHE_OUTER_ENTRIES,
    map_flags: 0,
    inner: Some(EACH_V4_CACHE),
};

/// `rt6_cache_map`: `BPF_MAP_TYPE_ARRAY_OF_MAPS`, key `u32` cache type, 2
/// entries, inner `rt6_each_cache`.
pub(crate) const RT6_CACHE_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::ArrayOfMaps,
    name: RT6_CACHE_MAP_PIN,
    key_size: 4,
    value_size: 4,
    max_entries: ROUTE_CACHE_OUTER_ENTRIES,
    map_flags: 0,
    inner: Some(EACH_V6_CACHE),
};

/// Recreate the pinned `rt4_lan_map` at `path` (LAN routes are re-synced on
/// every boot).
pub fn init_rt4_lan_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT4_LAN_MAP_SPEC, path)
}

/// Recreate the pinned `rt6_lan_map` at `path` (LAN routes are re-synced on
/// every boot).
pub fn init_rt6_lan_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT6_LAN_MAP_SPEC, path)
}

/// Recreate the pinned `rt4_slot_map` at `path` (slots are re-synced
/// on every boot).
pub fn init_rt4_slot_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT4_SLOT_MAP_SPEC, path)
}

/// Recreate the pinned `rt4_lan_default_map` at `path`.
pub fn init_rt4_lan_default_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT4_LAN_DEFAULT_MAP_SPEC, path)
}

/// Recreate the pinned `rt4_lan_scope_map` at `path`. Recreated (not reused)
/// like the LAN default map: scope membership is rebuilt from the DB on every
/// boot, so a stale prefix from the previous run must not survive.
pub fn init_rt4_lan_scope_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT4_LAN_SCOPE_MAP_SPEC, path)
}

/// Recreate the pinned `rt6_lan_scope_map` at `path`, for the same reason as
/// the v4 table: v6 membership is re-synced from the DB on every boot.
pub fn init_rt6_lan_scope_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT6_LAN_SCOPE_MAP_SPEC, path)
}

/// Recreate the pinned `lan_default_drop` switch at `path`. Recreating (not
/// reusing) guarantees a panel restart never inherits a stale "drop" arm left
/// behind by a crash mid-maintenance.
pub fn init_lan_default_drop(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&LAN_DEFAULT_DROP_SPEC, path)
}

/// Recreate the pinned `lan_default_drop_allow_v4` exemption map at `path`.
pub fn init_lan_default_drop_allow_v4(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&LAN_DEFAULT_DROP_ALLOW_V4_SPEC, path)
}

/// Recreate the pinned `lan_default_drop_allow_v6` exemption map at `path`.
pub fn init_lan_default_drop_allow_v6(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&LAN_DEFAULT_DROP_ALLOW_V6_SPEC, path)
}

/// Recreate the pinned `device_guard_blocked_mac` set at `path`. Recreated on
/// every boot like the other route maps; user space re-syncs it from the
/// persisted guard state in `DeviceGuardService::apply_active`.
pub fn init_device_guard_blocked_mac(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&DEVICE_GUARD_BLOCKED_MAC_SPEC, path)
}

/// Recreate the pinned `rt6_slot_map` at `path` (slots are re-synced
/// on every boot).
pub fn init_rt6_slot_map(path: &Path) -> LdEbpfResult<MapHandle> {
    recreate_pinned_map(&RT6_SLOT_MAP_SPEC, path)
}

/// Recreate the pinned `rt4_cache_map` outer map at `path`, then repopulate
/// its WAN/LAN inner maps (the verdict cache never survives a boot).
pub fn init_rt4_cache_map(
    path: &Path,
    rt6_cache_path: &Path,
) -> LdEbpfResult<(MapHandle, MapHandle)> {
    let rt4 = recreate_pinned_map(&RT4_CACHE_MAP_SPEC, path)?;
    let rt6 = recreate_pinned_map(&RT6_CACHE_MAP_SPEC, rt6_cache_path)?;
    Ok((rt4, rt6))
}

/// Startup population of the WAN verdict-cache inner maps (see `cache.rs`
/// for the recreate-at-runtime helpers).
pub fn init_route_wan_cache_inner_map(rt4_cache_path: &Path, rt6_cache_path: &Path) {
    cache::create_inner_map_generic::<_, Route4CacheKey, Route4CacheValue>(
        rt4_cache_path,
        "rt4_cache_wan".into(),
        cache::WAN_CACHE,
    );
    cache::create_inner_map_generic::<_, Route6CacheKey, Route6CacheValue>(
        rt6_cache_path,
        "rt6_cache_wan".into(),
        cache::WAN_CACHE,
    );
}

/// Startup population of the LAN verdict-cache inner maps (see `cache.rs`
/// for the recreate-at-runtime helpers).
pub fn init_route_lan_cache_inner_map(rt4_cache_path: &Path, rt6_cache_path: &Path) {
    cache::create_inner_map_generic::<_, Route4CacheKey, Route4CacheValue>(
        rt4_cache_path,
        "rt4_cache_lan".into(),
        cache::LAN_CACHE,
    );
    cache::create_inner_map_generic::<_, Route6CacheKey, Route6CacheValue>(
        rt6_cache_path,
        "rt6_cache_lan".into(),
        cache::LAN_CACHE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skel::xdp_wan_route::XdpWanRouteSkelBuilder;
    use libbpf_rs::skel::SkelBuilder as _;

    #[test]
    fn route_map_params_match_skel() {
        let mut obj = std::mem::MaybeUninit::uninit();
        let open = XdpWanRouteSkelBuilder::default().open(&mut obj).expect("open anchor skel");
        crate::maps::assert_skel_map_matches(&open.maps.rt4_lan_map, &RT4_LAN_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt6_lan_map, &RT6_LAN_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt4_slot_map, &RT4_SLOT_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt6_slot_map, &RT6_SLOT_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt4_cache_map, &RT4_CACHE_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt6_cache_map, &RT6_CACHE_MAP_SPEC);
    }

    /// `rt4_lan_scope_map` only exists in the LAN ingress chain (it is keyed by
    /// the client source address, which the WAN-side programs never see), so
    /// the anchor skel for it is `tc_lan_ingress_route`.
    #[test]
    fn lan_scope_map_params_match_skel() {
        use crate::skel::tc_lan_ingress_route::TcLanIngressRouteSkelBuilder;

        let mut obj = std::mem::MaybeUninit::uninit();
        let open = TcLanIngressRouteSkelBuilder::default()
            .open(&mut obj)
            .expect("open tc_lan_ingress_route skel");
        crate::maps::assert_skel_map_matches(&open.maps.rt4_lan_scope_map, &RT4_LAN_SCOPE_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.rt6_lan_scope_map, &RT6_LAN_SCOPE_MAP_SPEC);
        crate::maps::assert_skel_map_matches(
            &open.maps.rt4_lan_default_map,
            &RT4_LAN_DEFAULT_MAP_SPEC,
        );
        crate::maps::assert_skel_map_matches(&open.maps.lan_default_drop, &LAN_DEFAULT_DROP_SPEC);
        crate::maps::assert_skel_map_matches(
            &open.maps.device_guard_blocked_mac,
            &DEVICE_GUARD_BLOCKED_MAC_SPEC,
        );
    }
}
