const overviewExt = {
  hero_rtt: "Latency",
  hero_loss: "Loss",
  hero_exit: "Egress",
  egress_title: "Egress",
  egress_note: "{total} total · {active} active · {standby} standby",
  egress_active: "Active",
  egress_standby: "Standby",
  egress_empty:
    "No app wirings yet. The egress list comes from /api/v1/app-wirings; entries appear once an app takes over a port.",
  egress_open: "Egress & failover",
  clients_title: "Clients",
  clients_note: "{n} online",
  clients_open: "Device management",
  clients_empty:
    "No 24-hour traffic yet. When /api/v1/services/lan_devices/traffic is unavailable this card shows no ranking.",
  clients_other: "{n} others",
  clients_foot_online: "Online {n}",
  clients_foot_all: "Known {n}",
  clients_foot_window: "Ranked by 24h ingress + egress bytes",
  apps_title: "Apps",
  apps_note: "{total} total · {running} running",
  apps_open: "Apps & services",
  apps_foot: "{run} running · {idle} idle",
  apps_empty: "App catalog unavailable: /api/v1/apps returned no list.",
  app_running: "Running",
  app_stopped: "Stopped",
  app_off: "Not enabled",
  mqtt_users: "{n} accounts",
  issues_title: "Unresolved",
  issues_note: "{n} critical · {total} total",
  issues_degraded: "Read failed",
  issues_read_failed:
    "The alerts API returned nothing, so this card cannot read the current state. Open Alerts for the live list.",
  issues_empty:
    "No unacknowledged alerts. Sources include disk thresholds, certificate expiry, power and egress failover.",
  issues_foot_unacked: "Unacked {n}",
  issues_foot_total: "Total alerts {n}",
  issues_open: "Alerts",
  split_title: "Routing / blocking",
  split_note: "{n} hits",
  split_off: "Kernel not running, no verdicts",
  split_unavailable: "No routing verdicts available",
  split_unread:
    "Routing API read failed: /api/v1/apps/mihomo/insight returned nothing.",
  split_kernel_off:
    "The proxy kernel is not running, so rule hits cannot be read. Start mihomo to get a split here.",
  split_no_hits:
    "Kernel is running but rule hit counters are empty: no traffic has been matched since the rule set was applied.",
  split_hits_unknown:
    "Some rules did not report their hit count, so the split cannot be computed. Shown as unknown rather than renormalised over the rest.",
  split_center: "Proxied",
  split_proxy: "Proxy",
  split_direct: "Direct",
  split_block: "Blocked",
  split_rules: "{n} rules",
  split_conns: "{n} connections",
  change_title: "Recent changes",
  change_note: "{n} entries · cap {max}",
  change_open: "Config & revisions",
  change_current: "Current",
  change_prev: "History",
  change_empty:
    "No config revisions yet. They are written by /api/v1/system/config/revisions after a config change and listed newest first.",
  change_anonymous: "No reason given",
  device_empty_title: "No system sample",
  device_empty:
    "No system sample yet. CPU, memory, load and uptime all come from /api/v1/system/info; without that response this card draws no empty ring.",
  device_empty_to: "System info & version",
  more_title: "More",
};

export default overviewExt;
