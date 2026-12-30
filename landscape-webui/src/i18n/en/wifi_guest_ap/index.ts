export default {
  title: "Wi-Fi guest AP",
  lede_now: "{state} · {ssid} · {n} online",
  lede_now_none:
    "Not configured yet: fill the fields below, then use Apply in the header",
  retry: "Retry",

  stat_service: "Service",
  stat_ssid: "SSID",
  stat_channel: "Channel",
  stat_stations: "Clients",

  section_clients: "Online guests",
  note_clients: "hostapd association table, refreshed every 30 s",
  col_mac: "MAC",
  col_signal: "Signal",
  col_rx: "Received",
  col_tx: "Sent",
  clients_none_title: "No guest connected",
  clients_none_hint: "Devices show up here after joining this guest SSID",

  section_config: "Configuration",
  note_config:
    "Apply rebuilds hostapd, re-issues the DHCP pool and rebuilds the nft isolation table when isolation is on",
  note_config_new:
    "Apply creates hostapd and the DHCP pool, plus the nft isolation table when isolation is on",
  preview_action: "Preview config",

  group_wireless: "Radio",
  group_address: "Address and leases",
  group_isolation: "Isolation",

  iface: "Wifi iface",
  iface_ph: "Pick a wifi iface",
  iface_hint: "Only 802.11 ifaces are listed; others cannot host an AP",
  no_iface: "This host has no usable wifi iface, the AP cannot start",

  ssid: "SSID",
  ssid_ph: "e.g. ostium-guest",
  ssid_hint: "Up to 32 bytes; the name guests see on their phone",
  ssid_too_long: "SSID is limited to 32 bytes",

  passphrase: "WPA2 passphrase",
  pass_ph: "8–63 characters",
  pass_keep_ph: "Leave empty to keep the current passphrase",
  pass_hint: "WPA2 passphrase is 8–63 characters",

  band: "Band",
  band_2g: "2.4G",
  band_5g: "5G",
  band_hint: "2.4G reaches farther, 5G is faster but shorter",

  channel: "Channel",
  channel_auto: "Auto",
  channel_hint: "Switching band resets to {band} auto",

  gateway: "Gateway",
  gateway_hint: "Gateway of the guest subnet; keep it off the LAN subnet",
  prefix_len: "Prefix length",
  prefix_ph: "24",
  prefix_hint: "1–30; 24 leaves 254 addresses",
  range_start: "Pool start",
  range_end: "Pool end",
  pool_ph: "Empty = auto",
  pool_hint: "Empty lets the backend derive it from the gateway subnet",
  pool_end_hint: "Empty lets the backend derive it from the start",
  lease_time: "Lease (seconds)",
  lease_ph: "7200",
  lease_hint: "7200 = 2 hours",

  isolation: "Isolate guests",
  isolation_hint: "When on, guests cannot reach each other or the LAN",

  section_dispose: "Remove",
  dispose_note: "Irreversible",
  dispose_cost:
    "Removing stops hostapd, removes the DHCP pool and nft isolation rules, disconnects current guests, and releases the iface zone record.",
  delete: "Remove guest AP",
  delete_title: "Remove Wi-Fi guest AP",
  delete_confirm:
    "This stops hostapd and removes the DHCP pool and isolation rules; connected guests will drop.",
  deleted_ok: "Guest AP removed",
  delete_failed: "Remove failed",

  dirty_n: "{n} changed",
  saved_none: "No changes",
  discard: "Discard",
  apply: "Apply",
  applied_ok: "Guest AP is running",
  applied_starting: "Saved, hostapd is starting",
  apply_failed: "Apply failed",
  preview_title: "Preview: generated hostapd config",
  preview_channel: "Channel",
  preview_pool: "Pool",
  preview_failed: "Preview failed",
  load_failed: "Failed to read guest AP state",

  state_running: "Running",
  state_starting: "Starting",
  state_stopped: "Not running",
  state_none: "Not configured",

  warn_hostapd:
    "hostapd is missing: preview still works, but apply will be rejected",
  warn_nft: "nft is missing: apply with isolation on will be rejected",
  info_unconfigured:
    "This host has no guest AP yet; the online table appears after you apply",

  required: "required",
  invalid_ip: "not a valid IPv4 address",
  invalid_prefix: "prefix length must be 1–30",
  invalid_pool: "pool bound is not a valid IPv4 address",
  pool_reversed: "pool start is greater than pool end",
  invalid_lease: "lease must be greater than 0",
  anchor_what:
    "Wi-Fi guest AP: runs a separate guest SSID on a wireless interface with its own subnet and DHCP, isolated from the main network.",
  anchor_layer:
    "Wireless access and isolation layer: hostapd carries the guest SSID, with the address pool and nft isolation on a dedicated subnet.",
  anchor_impact:
    "Wireless clients connected to the guest SSID and their access to the main network; changing the SSID or isolation reloads hostapd and reconnects clients.",
  anchor_step_radio: "Wireless interface",
  anchor_step_ap: "Guest SSID (hostapd)",
  anchor_step_lan: "Dedicated subnet / nft isolation",
  anchor_effective_loading: "Reading guest AP state…",
  anchor_effective_unknown: "Guest AP state unavailable (unknown)",
  anchor_effective_none: "Not configured · not active",
  anchor_effective: "{state} · SSID {ssid} · {n} online",
};
