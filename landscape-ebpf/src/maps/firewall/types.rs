//! `firewall_block_ip4` / `firewall_block_ip6` LPM maps (C anchor:
//! `xdp_firewall.skel.rs`).

use zerocopy::{FromBytes, Immutable, IntoBytes};

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, FromBytes, IntoBytes, Immutable, PartialEq, Eq)]
pub(crate) struct Ipv4LpmKey {
    pub prefixlen: u32,
    pub addr: u32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, FromBytes, IntoBytes, Immutable, PartialEq, Eq)]
pub(crate) struct Ipv6LpmKey {
    pub prefixlen: u32,
    pub addr: [u8; 16],
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, FromBytes, IntoBytes, Immutable, PartialEq, Eq)]
pub(crate) struct FirewallAction {
    /// Blacklist rule slot; 0 means the entry was written by an older sync.
    pub mark: u32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, FromBytes, IntoBytes, Immutable, PartialEq, Eq)]
pub(crate) struct FirewallHit {
    pub packets: u64,
    pub last_hit_ns: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skel::xdp_firewall::types as share;

    #[test]
    fn firewall_layouts_match_skel() {
        assert_size!(Ipv4LpmKey, share::ipv4_lpm_key);
        assert_field!(Ipv4LpmKey, share::ipv4_lpm_key, prefixlen);
        assert_field!(Ipv4LpmKey, share::ipv4_lpm_key, addr);

        assert_size!(Ipv6LpmKey, share::ipv6_lpm_key);
        assert_field!(Ipv6LpmKey, share::ipv6_lpm_key, prefixlen);
        assert_field!(Ipv6LpmKey, share::ipv6_lpm_key, addr);

        assert_size!(FirewallAction, share::firewall_action);
        assert_field!(FirewallAction, share::firewall_action, mark);

        assert_size!(FirewallHit, share::firewall_hit);
        assert_field!(FirewallHit, share::firewall_hit, packets);
        assert_field!(FirewallHit, share::firewall_hit, last_hit_ns);
    }
}
