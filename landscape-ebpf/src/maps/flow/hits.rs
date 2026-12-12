//! User-space view of the flow hit counters.
//!
//! The counters live in `flow_entry_hits` / `flow_total_hits` (see
//! `src/bpf/route/flow_match.h`). They are only bumped by TC LAN ingress, so a
//! value means "packets from LAN clients that resolved to this flow", not
//! forwarded copies counted twice at WAN egress.

use std::collections::HashMap;

use libbpf_rs::MapCore as _;

use crate::bpf_error::LdEbpfResult;
use crate::maps::{LandscapeMapPath, snapshot_raw_map};

/// `{flow_id, entry_index}` -> packets. Entry index is the rule's position in
/// the flow config, so CIDR rules and device rules are addressable even though
/// the data plane only knows the packet/ resolved MAC or IP it matched.
pub type FlowEntryHitKey = (u32, u32);

/// Entry counters plus per-flow totals, as read from the two pinned maps.
pub type FlowHitCounters = (HashMap<FlowEntryHitKey, u64>, HashMap<u32, u64>);

fn read_u64_map(path: &std::path::Path) -> LdEbpfResult<HashMap<Vec<u8>, u64>> {
    let map = libbpf_rs::MapHandle::from_pinned_path(path)?;
    let raw = snapshot_raw_map(&map)?;
    let mut result = HashMap::with_capacity(raw.len());
    for (key, value) in raw {
        if value.len() == 8 {
            result.insert(key, u64::from_ne_bytes(value.try_into().unwrap()));
        }
    }
    Ok(result)
}

/// Current counter snapshot: `(flow_id, entry_index)` -> packets, and flow id
/// -> packets.
pub fn read_flow_hit_counters(paths: &LandscapeMapPath) -> LdEbpfResult<FlowHitCounters> {
    let entries = read_u64_map(&paths.flow_entry_hits)?
        .into_iter()
        .filter_map(|(key, hits)| {
            let bytes: [u8; 8] = key.as_slice().try_into().ok()?;
            let flow_id = u32::from_ne_bytes(bytes[..4].try_into().unwrap());
            let entry_index = u32::from_ne_bytes(bytes[4..].try_into().unwrap());
            Some(((flow_id, entry_index), hits))
        })
        .collect();
    let totals = read_u64_map(&paths.flow_total_hits)?
        .into_iter()
        .filter_map(|(key, hits)| {
            let id = u32::from_ne_bytes(key.as_slice().try_into().ok()?);
            Some((id, hits))
        })
        .collect();
    Ok((entries, totals))
}

/// Drop all counters. Called when the rule map actually changes, so a stale
/// key cannot inherit hits from a deleted rule.
pub fn clear_flow_hit_counters(paths: &LandscapeMapPath) {
    for path in [&paths.flow_entry_hits, &paths.flow_total_hits] {
        let Ok(map) = libbpf_rs::MapHandle::from_pinned_path(path) else {
            continue;
        };
        for key in map.keys() {
            let _ = map.delete(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_counter_key_is_flow_plus_entry_index() {
        assert_eq!(std::mem::size_of::<FlowEntryHitKey>(), 8);
        let key: FlowEntryHitKey = (3, 1);
        assert_eq!(key.0, 3);
        assert_eq!(key.1, 1);
    }
}
