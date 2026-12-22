//! Bounded exponential redial backoff and physical-carrier recovery wake.
//!
//! Ported from upstream `f772e7b6`. Two pieces that belong together:
//!
//! * `compute_redial_backoff` — a bounded exponential ladder (`5s -> 10s -> ... -> 300s`)
//!   instead of the old linear `base * retry_count` schedule, so a dead line is not
//!   hammered while a line that keeps failing still backs off fast.
//! * `CarrierRecoveryWatcher` — an `RTMGRP_LINK` netlink subscription that turns a
//!   `LOWER_UP` transition on the target interface into a watch-channel tick, so a
//!   redial interrupted by physical carrier recovery dials immediately instead of
//!   sleeping out the remaining backoff.
//!
//! The watcher degrades to timer-only backoff when netlink cannot be opened, so a
//! missing multicast group can never block reconnection.

use netlink_packet_core::{NetlinkMessage, NetlinkPayload};
use netlink_packet_route::{
    RouteNetlinkMessage,
    link::{LinkAttribute, LinkFlags, LinkMessage},
};
use netlink_sys::AsyncSocket;
use rtnetlink::constants::RTMGRP_LINK;
use tokio::sync::watch;
use tokio::time::{Duration, sleep};
use tokio_stream::StreamExt;
use tokio_util::sync::CancellationToken;

use crate::netlink::handle::create_connection_with_messages;

pub(crate) const DEFAULT_REDIAL_BACKOFF_BASE_SECS: u64 = 5;
pub(crate) const DEFAULT_REDIAL_BACKOFF_MAX_SECS: u64 = 5 * 60;

/// Compute bounded exponential redial backoff for `retry_count` (1-indexed).
///
/// - When `base_override` is `None`: `5s -> 10s -> 20s -> 40s -> 80s -> 160s -> 300s`.
/// - When `base_override` is `Some(base)`: `base * 2^(retry_count - 1)` capped at
///   `max(300 s, base)` (so `Some(5)` matches the default 300 s ceiling, `Some(0)`
///   stays 0 s, and bases > 300 s are never shrunk below themselves).
pub(crate) fn compute_redial_backoff(base_override: Option<u64>, retry_count: u64) -> Duration {
    if retry_count == 0 {
        return Duration::ZERO;
    }
    let shift = retry_count.saturating_sub(1).min(63) as u32;
    let factor = 1u64.checked_shl(shift).unwrap_or(u64::MAX);
    let (base, cap) = match base_override {
        Some(base) => (base, DEFAULT_REDIAL_BACKOFF_MAX_SECS.max(base)),
        None => (DEFAULT_REDIAL_BACKOFF_BASE_SECS, DEFAULT_REDIAL_BACKOFF_MAX_SECS),
    };
    Duration::from_secs(base.saturating_mul(factor).min(cap))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackoffWaitOutcome {
    Elapsed,
    CarrierRecovered,
    Stopped,
}

/// Lock the carrier-recovery sequence baseline right before a dial attempt
/// (`lcp::run`) starts, so any `LOWER_UP` transition occurring during the dial
/// window remains unread and wakes `wait_redial_backoff` immediately.
pub(crate) fn mark_dial_attempt_carrier_baseline(carrier_wake: &mut watch::Receiver<u64>) {
    let _ = carrier_wake.borrow_and_update();
}

/// Wait for redial backoff, waking immediately on a carrier-recovery
/// transition (`LOWER_UP`) observed since the last dial baseline (or arriving
/// during sleep) or on service cancellation.
pub(crate) async fn wait_redial_backoff(
    delay: Duration,
    carrier_wake: &mut watch::Receiver<u64>,
    stop_token: &CancellationToken,
) -> BackoffWaitOutcome {
    if stop_token.is_cancelled() {
        return BackoffWaitOutcome::Stopped;
    }

    let carrier_recovered = async {
        if carrier_wake.changed().await.is_err() {
            // Watcher task stopped (e.g. netlink unavailable); fall back to timer.
            std::future::pending::<()>().await;
        }
    };

    tokio::select! {
        biased;
        _ = stop_token.cancelled() => BackoffWaitOutcome::Stopped,
        _ = carrier_recovered => BackoffWaitOutcome::CarrierRecovered,
        _ = sleep(delay) => BackoffWaitOutcome::Elapsed,
    }
}

/// Tracks physical carrier state for a single interface and fires strictly on
/// `false -> true` transitions (`LOWER_UP` / `IFLA_CARRIER = 1`), preventing
/// steady-state `RTM_NEWLINK` notifications from spin-waking the redial loop.
#[derive(Debug)]
pub(crate) struct CarrierRecoveryTracker {
    target_ifindex: u32,
    carrier_up: Option<bool>,
}

impl CarrierRecoveryTracker {
    pub(crate) fn new(target_ifindex: u32, initial_carrier_up: Option<bool>) -> Self {
        Self { target_ifindex, carrier_up: initial_carrier_up }
    }

    pub(crate) fn observe_message(
        &mut self,
        message: &NetlinkMessage<RouteNetlinkMessage>,
    ) -> bool {
        let NetlinkPayload::InnerMessage(inner) = &message.payload else {
            return false;
        };

        match inner {
            RouteNetlinkMessage::NewLink(link) if link.header.index == self.target_ifindex => {
                let next_up = extract_carrier_up(link);
                let prev = self.carrier_up.replace(next_up);
                matches!((prev, next_up), (Some(false), true))
            }
            RouteNetlinkMessage::DelLink(link) if link.header.index == self.target_ifindex => {
                self.carrier_up = Some(false);
                false
            }
            _ => false,
        }
    }
}

fn extract_carrier_up(link: &LinkMessage) -> bool {
    if !link.header.flags.contains(LinkFlags::LowerUp) {
        return false;
    }
    link.attributes
        .iter()
        .find_map(|attr| match attr {
            LinkAttribute::Carrier(c) => Some(*c != 0),
            _ => None,
        })
        .unwrap_or(true)
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// RAII handle for the background `RTMGRP_LINK` carrier-recovery watcher.
/// Dropping this guard deterministically cancels its child token (closing the
/// netlink socket and aborting `conn_task`) even when `run` exits via a fatal
/// error, external future cancellation, or panic.
pub(crate) struct CarrierRecoveryWatcher {
    rx: watch::Receiver<u64>,
    cancel_guard: Option<tokio_util::sync::DropGuard>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl CarrierRecoveryWatcher {
    pub(crate) fn receiver_mut(&mut self) -> &mut watch::Receiver<u64> {
        &mut self.rx
    }
}

impl Drop for CarrierRecoveryWatcher {
    fn drop(&mut self) {
        // Cancel child token first, then abort the watcher task so both cooperative
        // exit and immediate future drop clean up the netlink connection deterministically.
        drop(self.cancel_guard.take());
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Spawn a lightweight `RTMGRP_LINK` watcher bound to a child of `stop_token`
/// with a `DropGuard` that signals `watch::Receiver<u64>` whenever `ifindex`
/// transitions from carrier-down to carrier-up (`LOWER_UP`). Degrades
/// gracefully to timer-only backoff if netlink cannot be opened.
pub(crate) fn spawn_carrier_recovery_watcher(
    ifindex: u32,
    iface_name: String,
    stop_token: &CancellationToken,
) -> CarrierRecoveryWatcher {
    let (tx, rx) = watch::channel(0u64);
    let watcher_token = stop_token.child_token();
    let cancel_guard = watcher_token.clone().drop_guard();
    let task = tokio::spawn(async move {
        let Ok((mut connection, handle, mut messages)) = create_connection_with_messages() else {
            tracing::debug!(
                iface_name = %iface_name,
                ifindex,
                "netlink carrier watcher unavailable; using timer-only PPPoE redial backoff"
            );
            return;
        };

        let addr = netlink_sys::SocketAddr::new(0, RTMGRP_LINK);
        if let Err(e) = connection.socket_mut().socket_mut().bind(&addr) {
            tracing::debug!(
                iface_name = %iface_name,
                ifindex,
                error = %e,
                "failed to bind RTMGRP_LINK for PPPoE carrier watcher; using timer-only backoff"
            );
            return;
        }

        let _conn_guard = AbortOnDrop(tokio::spawn(connection));

        let mut initial_links = handle.link().get().match_index(ifindex).execute();
        let initial_carrier_up = tokio::select! {
            biased;
            _ = watcher_token.cancelled() => {
                return;
            }
            res = initial_links.try_next() => {
                match res {
                    Ok(Some(link)) => Some(extract_carrier_up(&link)),
                    _ => None,
                }
            }
        };
        let mut tracker = CarrierRecoveryTracker::new(ifindex, initial_carrier_up);

        loop {
            tokio::select! {
                biased;
                _ = watcher_token.cancelled() => break,
                item = messages.next() => {
                    let Some((message, _)) = item else { break };
                    if tracker.observe_message(&message) {
                        tracing::info!(
                            iface_name = %iface_name,
                            ifindex,
                            "physical carrier recovered (LOWER_UP), waking PPPoE redial backoff"
                        );
                        tx.send_modify(|seq| *seq = seq.wrapping_add(1));
                    }
                }
            }
        }
    });
    CarrierRecoveryWatcher {
        rx,
        cancel_guard: Some(cancel_guard),
        task: Some(task),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_redial_backoff_is_bounded_exponential() {
        let seq: Vec<u64> =
            (0..=9).map(|attempt| compute_redial_backoff(None, attempt).as_secs()).collect();
        assert_eq!(seq, vec![0, 5, 10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!(
            compute_redial_backoff(None, u64::MAX).as_secs(),
            DEFAULT_REDIAL_BACKOFF_MAX_SECS
        );
    }

    #[test]
    fn explicit_redial_backoff_base_is_respected_and_bounded() {
        assert_eq!(compute_redial_backoff(Some(0), 1), Duration::ZERO);
        assert_eq!(compute_redial_backoff(Some(0), 50), Duration::ZERO);

        // Explicit Some(5) aligns identically with default None (300 s ceiling, no 6x regression).
        let five_sec: Vec<u64> =
            (1..=9).map(|attempt| compute_redial_backoff(Some(5), attempt).as_secs()).collect();
        assert_eq!(five_sec, vec![5, 10, 20, 40, 80, 160, 300, 300, 300]);

        let one_sec: Vec<u64> =
            (1..=11).map(|attempt| compute_redial_backoff(Some(1), attempt).as_secs()).collect();
        assert_eq!(one_sec, vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);

        let fifteen_sec: Vec<u64> =
            (1..=7).map(|attempt| compute_redial_backoff(Some(15), attempt).as_secs()).collect();
        assert_eq!(fifteen_sec, vec![15, 30, 60, 120, 240, 300, 300]);

        // An explicit base larger than the 300 s default cap is not shrunk below itself.
        assert_eq!(compute_redial_backoff(Some(600), 1).as_secs(), 600);
        assert_eq!(compute_redial_backoff(Some(600), 5).as_secs(), 600);
    }

    fn link_msg(
        ifindex: u32,
        flags: LinkFlags,
        carrier: Option<u8>,
        del: bool,
    ) -> NetlinkMessage<RouteNetlinkMessage> {
        let mut link = LinkMessage::default();
        link.header.index = ifindex;
        link.header.flags = flags;
        if let Some(c) = carrier {
            link.attributes.push(LinkAttribute::Carrier(c));
        }
        if del {
            NetlinkMessage::from(RouteNetlinkMessage::DelLink(link))
        } else {
            NetlinkMessage::from(RouteNetlinkMessage::NewLink(link))
        }
    }

    #[test]
    fn carrier_recovery_tracker_triggers_only_on_down_to_up_edge_for_target_ifindex() {
        let mut tracker = CarrierRecoveryTracker::new(7, None);

        // First observation UP (steady state) must not trigger a spurious wake.
        assert!(!tracker.observe_message(&link_msg(
            7,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));
        // Repeated steady-state UP updates must not spin-wake.
        assert!(!tracker.observe_message(&link_msg(
            7,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));
        // Foreign interface down->up must be ignored.
        assert!(!tracker.observe_message(&link_msg(99, LinkFlags::Up, Some(0), false)));
        assert!(!tracker.observe_message(&link_msg(
            99,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));

        // Target carrier drops: records false, does not wake.
        assert!(!tracker.observe_message(&link_msg(7, LinkFlags::Up, Some(0), false)));
        // Repeated down events do not wake.
        assert!(!tracker.observe_message(&link_msg(7, LinkFlags::Up, Some(0), false)));
        // Target carrier recovers (false -> true): MUST wake.
        assert!(tracker.observe_message(&link_msg(
            7,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));
        // Subsequent steady-state UP updates do not re-trigger.
        assert!(!tracker.observe_message(&link_msg(
            7,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));

        // Link deletion resets state to down, so recreating with LowerUp triggers recovery.
        assert!(!tracker.observe_message(&link_msg(7, LinkFlags::empty(), None, true)));
        assert!(tracker.observe_message(&link_msg(
            7,
            LinkFlags::Up | LinkFlags::LowerUp,
            None,
            false
        )));

        // Tracker seeded with initial carrier_up = Some(false) wakes on the very first LOWER_UP.
        let mut initially_down = CarrierRecoveryTracker::new(11, Some(false));
        assert!(initially_down.observe_message(&link_msg(
            11,
            LinkFlags::Up | LinkFlags::LowerUp,
            None,
            false
        )));

        // Admin-down on VLAN/veth/virtio often keeps IFLA_CARRIER=1 while clearing
        // IFF_LOWER_UP; the down->up transition MUST still wake on LOWER_UP recovery.
        let mut admin_flap = CarrierRecoveryTracker::new(12, Some(true));
        assert!(!admin_flap.observe_message(&link_msg(12, LinkFlags::empty(), Some(1), false)));
        // Contradictory LowerUp with Carrier=0 stays down.
        assert!(!admin_flap.observe_message(&link_msg(
            12,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(0),
            false
        )));
        assert!(admin_flap.observe_message(&link_msg(
            12,
            LinkFlags::Up | LinkFlags::LowerUp,
            Some(1),
            false
        )));
    }

    #[tokio::test]
    async fn wait_redial_backoff_reports_carrier_recovery_and_stop() {
        // A pending carrier tick (recorded during the dial window) wakes the sleep at once.
        let stop = CancellationToken::new();
        let (tx, mut rx) = watch::channel(0u64);
        tx.send_modify(|seq| *seq = seq.wrapping_add(1));
        let outcome = wait_redial_backoff(Duration::from_secs(3600), &mut rx, &stop).await;
        assert_eq!(outcome, BackoffWaitOutcome::CarrierRecovered);

        // Stop token wins even with a long delay in flight.
        let stop2 = CancellationToken::new();
        let (_tx2, mut rx2) = watch::channel(0u64);
        let cancelled = {
            let stop3 = stop2.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                stop3.cancel();
            })
        };
        assert_eq!(
            wait_redial_backoff(Duration::from_secs(3600), &mut rx2, &stop2).await,
            BackoffWaitOutcome::Stopped
        );
        cancelled.await.unwrap();

        // A closed watcher channel degrades to timer-only instead of hanging.
        let stop3 = CancellationToken::new();
        let (tx3, mut rx3) = watch::channel(0u64);
        drop(tx3);
        assert_eq!(
            wait_redial_backoff(Duration::from_millis(1), &mut rx3, &stop3).await,
            BackoffWaitOutcome::Elapsed
        );
    }

    #[test]
    fn mark_dial_attempt_carrier_baseline_clears_pending_tick() {
        let (tx, mut rx) = watch::channel(0u64);
        tx.send_modify(|seq| *seq = seq.wrapping_add(1));
        // Without a baseline, the pending tick would wake the next backoff.
        assert!(rx.has_changed().unwrap());
        mark_dial_attempt_carrier_baseline(&mut rx);
        assert!(!rx.has_changed().unwrap());
    }

    /// Real-kernel check of the netlink path: create a veth pair, let the watcher
    /// seed `carrier=up`, flap the peer down and back up, and require a wake.
    /// Ignored by default because it needs root and `iproute2`; run with
    /// `cargo test -p landscape carrier -- --ignored --nocapture`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "requires root + iproute2: creates a veth pair and flaps its carrier"]
    async fn carrier_watcher_wakes_on_real_veth_carrier_recovery() {
        const A: &str = "oswake0";
        const B: &str = "oswake1";

        fn ip(args: &[&str]) -> String {
            let out = std::process::Command::new("ip").args(args).output().expect("run ip");
            assert!(
                out.status.success(),
                "ip {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        }

        let _ = std::process::Command::new("ip").args(["link", "del", A]).status();
        ip(&["link", "add", A, "type", "veth", "peer", "name", B]);
        ip(&["link", "set", A, "up"]);
        ip(&["link", "set", B, "up"]);
        let index: u32 = std::fs::read_to_string(format!("/sys/class/net/{A}/ifindex"))
            .expect("read ifindex")
            .trim()
            .parse()
            .expect("parse ifindex");

        let stop = CancellationToken::new();
        let mut watcher = spawn_carrier_recovery_watcher(index, A.to_string(), &stop);
        // Let the watcher bind RTMGRP_LINK and seed the initial carrier state.
        tokio::time::sleep(Duration::from_millis(500)).await;

        // Steady carrier must not produce a wake (no spin, no spurious tick).
        let quiet =
            tokio::time::timeout(Duration::from_millis(300), watcher.receiver_mut().changed())
                .await;
        assert!(quiet.is_err(), "watcher woke without a carrier transition");

        ip(&["link", "set", B, "down"]);
        tokio::time::sleep(Duration::from_millis(500)).await;
        ip(&["link", "set", B, "up"]);

        let woke =
            tokio::time::timeout(Duration::from_secs(5), watcher.receiver_mut().changed()).await;
        stop.cancel();
        let _ = std::process::Command::new("ip").args(["link", "del", A]).status();
        // `Ok(Ok(()))` proves a real edge woke the channel; `Ok(Err(_))` would mean the
        // watcher task died (netlink unavailable) and only the timer path would remain.
        assert!(
            matches!(woke, Ok(Ok(()))),
            "carrier watcher did not wake on real LOWER_UP recovery: {woke:?}"
        );
    }
}
