export default {
  group_monitor: "Export and monitoring",
  group_monitor_contains: "SNMP read-only · remote syslog · NetFlow",
  group_monitor_scope: "How this box is collected",

  obs_snmp_title: "SNMP read-only",
  obs_snmp_desc:
    "A read-only agent that rejects every SET; v2c and v3 USM can both be on.",
  obs_syslog_title: "Remote syslog",
  obs_syslog_desc:
    "Forwards log lines to a remote receiver; local logging stays as it is.",
  obs_flow_title: "NetFlow export",
  obs_flow_desc:
    "Turns connection deltas into NetFlow v5 packets at a fixed interval.",

  obs_save: "Save export settings",
  obs_probe: "Test target",
  obs_probe_ok: "Confirmed reachable",
  obs_probe_unconfirmed: "Sent, unconfirmed",
  obs_probe_failed: "Unreachable",
  obs_probe_done: "Test finished",
  obs_probe_error: "Test failed",

  obs_enabled: "Enabled",
  obs_port: "Port",
  obs_listening: "listening",
  obs_not_listening: "not listening",

  obs_snmp_port_hint:
    "The port is bound when the agent starts; changing it needs a save plus a panel service restart.",
  obs_snmp_listening: "local {port} · {listening}",
  obs_snmp_v2c: "v2c",
  obs_snmp_v3: "v3 USM",
  obs_snmp_access: "Allow list and identity",
  obs_community: "Community",
  obs_community_hint:
    "An empty string turns v2c off. Read-only: every SET is rejected.",
  obs_username: "v3 user",
  obs_auth_protocol: "Auth protocol",
  obs_auth_secret: "Auth passphrase",
  obs_priv_protocol: "Priv protocol",
  obs_priv_secret: "Priv passphrase",
  obs_secret_keep: "Already set — leave empty to keep",
  obs_secret_empty: "Not set yet",
  obs_engine_id: "Engine ID",
  obs_engine_hint:
    "Generated on first save and never changes; peers use it to notice engine restarts.",
  obs_engine_pending: "Generated once v3 is enabled and saved",
  obs_allowed_sources: "Allowed sources",
  obs_allowed_hint:
    "CIDR or single address; an empty list rejects every source.",
  obs_sys_contact: "sysContact",
  obs_sys_location: "sysLocation",
  obs_snmp_runtime:
    "MIB {mib} entries · {total} requests (v2c {v2c} / v3 {v3}) · {sets} SETs rejected",

  obs_target: "Receiver",
  obs_transport: "Transport",
  obs_transport_hint:
    "TCP yields a definite result; UDP only fails on an ICMP port-unreachable.",
  obs_facility: "Facility",
  obs_facility_hint:
    "16 = local0 by default, the facility field behind the PRI value.",
  obs_facility_kern: "kern",
  obs_facility_user: "user",
  obs_min_level: "Minimum level",
  obs_min_level_hint:
    "Lines below this level never enter the queue; they are dropped.",
  obs_syslog_runtime:
    "{sent} sent · {failed} failed ({retried} retries) · {streak} consecutive failures · {queued} queued",

  obs_collector: "Collector",
  obs_interval: "Export interval",
  obs_interval_hint:
    "10–300 seconds; each round ships the delta ledger, unchanged flows are skipped.",
  obs_engine_id_flow: "engine_id",
  obs_flow_engine_hint:
    "Written into the v5 header to tell export instances apart.",
  obs_flow_runtime:
    "{packets} packets / {records} records sent · {tracked} flows tracked · {ipv6} IPv6 skipped · {streak} consecutive failures",
  obs_last_error_stale: "Last failure:",
};
