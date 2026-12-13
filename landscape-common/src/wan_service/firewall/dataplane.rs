//! Firewall dataplane: reconcile the blacklist LPM maps with the
//! resolved configuration.  The firewall *stage* attach itself is owned
//! by the wan link via [`crate::wan_service::wan_chain`].

use std::collections::HashMap;

use crate::flow::ip_mark::IpConfig;

/// Aggregate hit counters for one blacklist rule slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlacklistHitStat {
    pub packets: u64,
    pub last_hit_ns: u64,
}

/// eBPF capability for the firewall blacklist maps.
pub trait FirewallDataplane: Send + Sync {
    /// Reconcile the blacklist maps from `old_ips` to `new_ips`.
    ///
    /// The `u32` is the rule slot stored in `firewall_action.mark` so the
    /// datapath can attribute a drop to a specific blacklist config.
    fn sync_blacklist(&self, new_ips: Vec<(u32, IpConfig)>, old_ips: Vec<(u32, IpConfig)>);

    /// Read per-rule packet counters. Empty when the datapath is unavailable.
    fn blacklist_hits(&self) -> HashMap<u32, BlacklistHitStat> {
        HashMap::new()
    }

    /// Clear pinned blacklist entries before the startup reconciliation.
    fn reset_blacklist(&self) {}
}

/// No-op implementation for tests.
pub struct NoopFirewallDataplane;

impl FirewallDataplane for NoopFirewallDataplane {
    fn sync_blacklist(&self, _new_ips: Vec<(u32, IpConfig)>, _old_ips: Vec<(u32, IpConfig)>) {}
}
