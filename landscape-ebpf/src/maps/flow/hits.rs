//! User-space view of the flow hit counters.
//!
//! The counters live in `flow_entry_hits` / `flow_total_hits` (see
//! `src/bpf/route/flow_match.h`). They are only bumped by TC LAN ingress, so a
//! value means "packets from LAN clients that resolved to this flow", not
//! forwarded copies counted twice at WAN egress.

use std::collections::HashMap;

use libbpf_rs::MapCore as _;
use zerocopy::IntoBytes;

use landscape_common::flow::{FlowEntryMatchMode, FlowEntryRule};

use crate::bpf_error::LdEbpfResult;

/// Entry-key counters plus per-flow totals, as read from the two pinned maps.
pub type FlowHitCounters = (HashMap<Vec<u8>, u64>, HashMap<u32, u64>);
use crate::maps::{FlowMatchKey, LandscapeMapPath, snapshot_raw_map};

/// Bytes of a configured entry rule's map key, or `None` for a `Device` rule:
/// the data plane only sees the MAC/IP it was resolved to, while the config
/// still holds the device UUID, so there is no exact key to query.
pub fn flow_entry_rule_key_bytes(rule: &FlowEntryRule) -> Option<Vec<u8>> {
    let mut key = FlowMatchKey::default();
    match &rule.mode {
        FlowEntryMatchMode::Mac { mac_addr } => {
            key.prefixlen = 80;
            key.l3_protocol = 0;
            key.is_match_ip = 0;
            key.set_src_mac(mac_addr.octets());
        }
        FlowEntryMatchMode::Ip { ip, prefix_len } => {
            key.prefixlen = 32 + *prefix_len as u32;
            key.is_match_ip = 1;
            match ip {
                std::net::IpAddr::V4(ipv4_addr) => {
                    key.l3_protocol = crate::LANDSCAPE_IPV4_TYPE;
                    key.set_src_ipv4_be(ipv4_addr.to_bits());
                }
                std::net::IpAddr::V6(ipv6_addr) => {
                    key.l3_protocol = crate::LANDSCAPE_IPV6_TYPE;
                    key.set_src_ipv6(*ipv6_addr);
                }
            }
        }
        FlowEntryMatchMode::Device { .. } => return None,
    }
    Some(key.as_bytes().to_vec())
}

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

/// Current counter snapshot: entry key -> packets, and flow id -> packets.
pub fn read_flow_hit_counters(paths: &LandscapeMapPath) -> LdEbpfResult<FlowHitCounters> {
    let entries = read_u64_map(&paths.flow_entry_hits)?;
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
    use std::net::{IpAddr, Ipv4Addr};

    use landscape_common::net::MacAddr;

    use super::*;

    #[test]
    fn entry_rule_key_is_byte_compatible_with_lpm_key() {
        let rule = FlowEntryRule {
            qos: None,
            mode: FlowEntryMatchMode::Mac {
                mac_addr: MacAddr(0x02, 0x11, 0x22, 0x33, 0x44, 0x55),
            },
        };
        let key = flow_entry_rule_key_bytes(&rule).expect("mac key");
        assert_eq!(key.len(), 24);
        assert_eq!(u32::from_ne_bytes(key[..4].try_into().unwrap()), 80);
        assert_eq!(key[5], 0);
        assert_eq!(&key[8..14], &[0x02, 0x11, 0x22, 0x33, 0x44, 0x55]);

        let rule = FlowEntryRule {
            qos: None,
            mode: FlowEntryMatchMode::Ip {
                ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 99)),
                prefix_len: 32,
            },
        };
        let key = flow_entry_rule_key_bytes(&rule).expect("ip key");
        assert_eq!(u32::from_ne_bytes(key[..4].try_into().unwrap()), 64);
        assert_eq!(key[4], crate::LANDSCAPE_IPV4_TYPE);
        assert_eq!(key[5], 1);
        assert_eq!(&key[8..12], &[10, 0, 0, 99]);
    }

    #[test]
    fn device_rule_has_no_key() {
        let rule = FlowEntryRule {
            qos: None,
            mode: FlowEntryMatchMode::Device { device_id: Default::default() },
        };
        assert!(flow_entry_rule_key_bytes(&rule).is_none());
    }
}
