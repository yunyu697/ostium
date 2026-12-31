export default {
  title: "Routing & Forwarding",
  lede: "Route capability across all interfaces and a read-only view of the route targets managed by Ostium. Policy routing stays in “Split Policies”; forwarding rules are not edited here.",
  updated: "Updated {time}",
  loading: "Reading route status…",
  error: "Could not read route status",
  retry: "Retry",

  stat_entries: "Route entries",
  stat_entries_foot: "IPv4 {v4} · IPv6 {v6}",
  stat_default: "Default egress",
  stat_default_foot: "{lan} LAN-only",
  stat_default_foot_none: "Host default only",
  stat_carriers: "Carrier interfaces",
  stat_carriers_foot: "{names}",
  stat_no_route: "No-route interfaces",
  stat_no_route_foot: "Member ports and veth carry no L3 route",
  stat_no_route_foot_none: "Every interface has a route",

  card_ifaces: "Interface route status",
  card_ifaces_hint: "Read-only · default route and entry count",
  card_routes: "Route table",
  card_routes_hint: "Read-only · Ostium-managed targets only",

  col_iface: "Interface",
  col_default: "Default route",
  col_entries: "Entries",
  col_role: "Policy role",
  col_state: "State",
  col_ops: "Action",
  col_dest: "Destination",
  col_mask: "Mask",
  col_gateway: "Gateway",
  col_source: "Source",
  col_type: "Type",

  role_default: "Default egress",
  role_lan: "LAN forwarding",
  role_app: "App-managed",
  role_app_lan: "App-managed · LAN-only",
  role_member: "Layer-2 forwarding",
  role_none: "—",

  state_running: "Running",
  state_connected: "Connected",
  state_degraded: "Degraded",
  state_down: "Down",
  state_unknown: "Unknown",

  sub_wan: "WAN · uplink",
  sub_lan: "LAN · downlink",
  sub_bridge: "LAN · bridge",
  sub_tun: "TUN",
  sub_app: "TUN · app-managed",
  sub_member: "{br} member",
  sub_veth: "veth peer",
  sub_eth: "Ethernet",

  dev_only: "dev-only · {gw}",
  follow: "Follow {iface}",

  source_default: "Default egress",
  source_lan: "LAN",
  source_wan: "WAN subnet",
  source_app: "App wiring · LAN-only",
  source_upstream_v6: "Upstream v6",
  source_wan_v6: "WAN v6",

  type_default: "default",
  type_unicast: "unicast",

  caption_ifaces:
    "Member ports do not run L3 routing on their own; br-lan carries their L3 capability.",
  caption_routes:
    "Only Ostium-managed route targets are shown; kernel-local and link-local routes are out of scope.",

  empty_ifaces: "No interfaces",
  empty_routes: "No route targets",

  action_iface: "Interface settings",
  action_apps: "App management",
  anchor_what:
    "Routing table: which interface and next hop each destination uses. It decides where a packet goes, not whether it is allowed.",
  anchor_layer:
    "Kernel forwarding layer: after policy and firewall, longest-prefix match picks the egress; the default route is the 0.0.0.0/0 row.",
  anchor_impact:
    "Every packet forwarded by this box: a wrong egress detours or breaks it, and without a default route only directly connected subnets are reachable.",
  anchor_effective_loading: "Reading the routing table…",
  anchor_effective_unknown:
    "Routing table unavailable — refresh or check the notice above",
  anchor_effective_empty: "Routing table empty · 0 default egress",
  anchor_effective_loaded: "IPv4 {v4} · IPv6 {v6} · {defaults} default egress",
  anchor_step_dst: "Destination",
  anchor_step_table: "Routing table",
  anchor_step_iface: "Egress interface",
  anchor_step_default: "Default route / next hop",
};
