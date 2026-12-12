//! Startup creation/pinning of the flow-match map.
//!
//! Creation parameters mirror the `flow_match_map` `SEC(".maps")` definition
//! in `src/bpf/flow_match.h`. Passing the pin path explicitly lets tests
//! create the map under an isolated (temporary) bpffs directory.

use std::mem::size_of;
use std::path::Path;

use libbpf_rs::{MapHandle, MapType, libbpf_sys};

use crate::bpf_error::LdEbpfResult;
use crate::maps::{MapCreateSpec, ensure_pinned_map};

use super::types::{FlowMatchKey, FlowMatchValue};

/// Pin 文件名 = C map 符号名（见 `flow_match.h`）。
pub(crate) const FLOW_MATCH_MAP_PIN: &str = "flow_match_map";
pub(crate) const FLOW_ENTRY_HITS_MAP_PIN: &str = "flow_entry_hits";
pub(crate) const FLOW_TOTAL_HITS_MAP_PIN: &str = "flow_total_hits";

/// `flow_match_map`: `BPF_MAP_TYPE_LPM_TRIE`, key `flow_match_key` (24),
/// value `flow_match_value` (flow id + rule prefix), 65536 entries,
/// `BPF_F_NO_PREALLOC | BPF_F_RDONLY_PROG`.
pub(crate) const FLOW_MATCH_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::LpmTrie,
    name: FLOW_MATCH_MAP_PIN,
    key_size: size_of::<FlowMatchKey>() as u32,
    value_size: size_of::<FlowMatchValue>() as u32,
    max_entries: 65536,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC | libbpf_sys::BPF_F_RDONLY_PROG,
    inner: None,
};

/// Create or reuse the pinned `flow_match_map` at `path`.
pub fn init_flow_match_map(path: &Path) -> LdEbpfResult<MapHandle> {
    ensure_pinned_map(&FLOW_MATCH_MAP_SPEC, path)
}

/// `flow_entry_hits`: `BPF_MAP_TYPE_HASH`, key `flow_match_key` (24), value
/// `u64` packet count, matching the C map in `flow_match.h`.
pub(crate) const FLOW_ENTRY_HITS_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: FLOW_ENTRY_HITS_MAP_PIN,
    key_size: size_of::<FlowMatchKey>() as u32,
    value_size: 8,
    max_entries: 65536,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

/// `flow_total_hits`: `BPF_MAP_TYPE_HASH`, key `u32` flow id, value `u64`.
pub(crate) const FLOW_TOTAL_HITS_MAP_SPEC: MapCreateSpec = MapCreateSpec {
    map_type: MapType::Hash,
    name: FLOW_TOTAL_HITS_MAP_PIN,
    key_size: 4,
    value_size: 8,
    max_entries: 1024,
    map_flags: libbpf_sys::BPF_F_NO_PREALLOC,
    inner: None,
};

pub fn init_flow_hit_maps(
    entry_path: &Path,
    total_path: &Path,
) -> LdEbpfResult<(MapHandle, MapHandle)> {
    Ok((
        ensure_pinned_map(&FLOW_ENTRY_HITS_MAP_SPEC, entry_path)?,
        ensure_pinned_map(&FLOW_TOTAL_HITS_MAP_SPEC, total_path)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skel::xdp_wan_route::XdpWanRouteSkelBuilder;
    use libbpf_rs::skel::SkelBuilder as _;

    #[test]
    fn flow_match_map_params_match_skel() {
        let mut obj = std::mem::MaybeUninit::uninit();
        let open = XdpWanRouteSkelBuilder::default().open(&mut obj).expect("open anchor skel");
        crate::maps::assert_skel_map_matches(&open.maps.flow_match_map, &FLOW_MATCH_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.flow_entry_hits, &FLOW_ENTRY_HITS_MAP_SPEC);
        crate::maps::assert_skel_map_matches(&open.maps.flow_total_hits, &FLOW_TOTAL_HITS_MAP_SPEC);
    }
}
