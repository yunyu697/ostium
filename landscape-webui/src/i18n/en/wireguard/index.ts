export default {
  title: "WireGuard",
  lede: "Run the router as a WireGuard hub and hand out tunnel addresses to phones and laptops. Only the server interface is managed; the default route stays untouched.",
  unsupported:
    "This host is not Linux, so WireGuard interfaces cannot be managed.",
  not_installed: "WireGuard is not installed",
  running: "Interface is up",
  stopped: "Interface is down",
  install_hint: "Install wireguard-tools first; wg0 can be created after that.",
  install: "Install WireGuard",
  install_ok: "WireGuard installed",
  start: "Bring up",
  stop: "Take down",
  start_ok: "wg0 is up",
  stop_ok: "wg0 is down",
  address_empty: "No tunnel address",
  port_short: "port {port}",
  public_key: "Server public key",
  endpoint: "Client endpoint",
  endpoint_empty: "Not set",
  server_title: "Server configuration",
  server_desc:
    "wg0 is the fixed server interface. Peers only get their own tunnel address and never become the default route.",
  field_address: "Tunnel address",
  field_port: "Listen port",
  field_endpoint: "Client endpoint",
  endpoint_ph:
    "Public IP or hostname, optionally with a port; e.g. 203.0.113.10 or vpn.example.com:51820",
  field_access_lan: "Allow LAN",
  access_lan_hint:
    "Turns on IPv4 forwarding and NAT for tunnel traffic so peers can reach 192.168.x.x networks.",
  field_lan: "LAN interface",
  field_wan: "WAN interface",
  iface_ph: "Select an interface",
  conf_hint:
    "Saved to /etc/wireguard/wg0.conf (0600). If the interface is up it is restarted; a failed start rolls back to the previous config.",
  save: "Save configuration",
  config_incomplete:
    "Fill in the tunnel address and listen port first; the port must be 1024–65535.",
  config_saved: "WireGuard configuration saved",
  peers_title: "Peers",
  peers_desc: "{n} device(s); handshake and traffic come from wg show.",
  add_peer: "Add peer",
  col_name: "Device",
  col_ip: "Tunnel IP",
  col_key: "Public key",
  col_handshake: "Latest handshake",
  col_traffic: "Received / sent",
  col_actions: "Actions",
  online: "online",
  offline: "offline",
  never: "never",
  seconds_ago: "{n}s ago",
  minutes_ago: "{n}m ago",
  hours_ago: "{n}h ago",
  config: "Config",
  delete: "Delete",
  delete_title: "Delete peer",
  delete_confirm:
    "Deleting {name} revokes its client config immediately and cannot be undone.",
  cancel: "Cancel",
  peer_deleted: "Peer deleted",
  empty: "No peers yet. Use Add peer in the top right.",
  empty_down: "The interface is down. Bring it up before adding peers.",
  need_up_before_peer: "Bring wg0 up before adding a peer.",
  need_endpoint:
    "Save the client endpoint first; otherwise the exported config cannot connect.",
  peer_name: "Device name",
  peer_name_ph: "e.g. phone, laptop",
  peer_hint:
    "A keypair is generated and the next free tunnel address is assigned. The client config can be copied out.",
  create: "Create",
  peer_incomplete:
    "The device name is required, and the interface and endpoint must be ready.",
  peer_added: "Peer created",
  client_config: "Client configuration",
  client_hint:
    "This config contains the peer private key and is shown only now. Store it safely after importing.",
  copy: "Copy config",
  copied: "Configuration copied",
  copy_failed:
    "The browser blocked clipboard writes; select all and copy manually.",
  peer_not_exportable:
    "This peer came from an existing system config and has no local private key to export.",
  anchor_what:
    "Turn the router into a WireGuard server: one tunnel interface on this box, each peer gets a tunnel address and keys, and its traffic enters the LAN or leaves via WAN.",
  anchor_layer:
    "Outermost tunnel layer: peers are put on the network before Flow and firewall rules, so later matching sees their tunnel addresses.",
  anchor_impact:
    "Peer traffic arriving through the tunnel: which LAN addresses it may reach and whether it may leave via WAN depends on the subnet here and on allow-lan.",
  anchor_effective_loading: "Reading WireGuard status…",
  anchor_effective_unknown:
    "WireGuard status unavailable — refresh or check the notice above",
  anchor_effective_unsupported:
    "This host is not Linux — WireGuard is unavailable",
  anchor_effective_not_installed: "Not installed: no tunnel interface yet",
  anchor_effective_running: "Running · {peers} peers · listening on {port}",
  anchor_effective_stopped:
    "Installed but stopped · port {port} (peers cannot connect now)",
  anchor_step_tunnel: "Tunnel interface",
  anchor_step_peer: "Peers",
  anchor_step_lan: "Allow LAN access",
  anchor_step_egress: "Egress & policy",
};
