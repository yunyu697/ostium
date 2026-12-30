export default {
  title: "Interface IPv4 Configuration Mode",
  mode_none: "None",
  mode_static: "Static IP",
  mode_pppoe_native: "PPPoE (Native)",
  mode_dhcp_client: "DHCP Client",
  pppoe_native_warn_1:
    "Please confirm whether the current interface supports native XDP.",
  pppoe_native_warn_2: "If not, use pppd mode for higher performance",
  static_ip: "Static IP",
  set_default_route: "Set default route",
  yes: "Yes",
  no: "No",
  route_ip: "Route IP",
  username: "Username",
  password: "Password",
  mtu: "MTU (Negotiation only, requires additional MSS clamping)",
  ac_name:
    "Requested AC name (leave empty unless needed, otherwise dialing may fail)",
  ac_name_tip:
    "When set, connection is limited to servers with matching AC name",
  dhcp_warn:
    "If firewall is enabled on this interface, configure rules to allow port 68",
  dhcp_hostname: "Hostname used in DHCP request",
  update: "Update",
  change_zone_title: "Change Interface Zone",
  change_zone_warning_1:
    "Changing zone will reset all services running on this interface and delete its PPPoE dial-up configs",
  change_zone_warning_2:
    "It is recommended to set the IP configuration method in `/etc/network/interfaces` to manual",
  zone_undefined: "Unassigned",
  zone_change_lockout_title:
    "This interface carries your current panel session",
  zone_change_lockout_body:
    "{iface} holds {addresses}, which covers your current source {source}. Switching it to {zone} tears its L3 addresses down immediately, this page disconnects, and you can only reconnect from that interface subnet.",
  zone_change_lockout_basis:
    "How this is judged: your current browser's source address {source} is compared against the interface's kernel address prefixes. The product has no 'management port' concept, so the check does not key on one - opening the panel from another subnet or another NIC gives no warning here, yet the change still cuts you off; SSH and other sessions are not part of the check and drop along with it.",
  zone_change_lockout_continue: "I understand, change zone",
  zone_change_lockout_inline:
    "This interface holds {addresses}, covering your current source {source}; confirming will disconnect this page right away.",
  console_parse_bitmask_failed: "Failed to parse bitmask:",
  console_get_config_failed: "Failed to get config:",
  console_save_config_failed: "Failed to save config:",
};
