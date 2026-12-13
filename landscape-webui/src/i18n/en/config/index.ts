import backup from "./backup";
import dns from "./dns";
import lanHostname from "./lan_hostname";
import metric from "./metric/index";
import password from "./password";
import selfMonitor from "./self_monitor";
import time from "./time";
import totp from "./totp";
import ui from "./ui";

export default {
  directory: "Config Directory",
  lede: "Settings for the panel itself: appearance, access, data and network.",
  groups_title: "Settings groups",
  groups_hint: "Grouped by capability · panel-only scope",
  col_group: "Group",
  col_contains: "Includes",
  col_scope: "Affects",
  group_appearance: "Appearance",
  group_appearance_contains: "Theme mode · accent · density",
  group_appearance_scope: "This browser only",
  group_access: "Access",
  group_access_contains: "Password · two-factor · sessions",
  group_access_scope: "Panel login and API calls",
  group_data: "Data",
  group_data_contains: "Backup and restore · time and DNS · hostname",
  group_data_scope: "Router config and runtime data",
  group_network: "Network",
  group_network_contains: "Metrics · self-monitor · diagnostics",
  group_network_scope: "Reachability of the panel itself",
  settings_all: "All settings",
  welcome: "Welcome, {username}",
  diagnostics_title: "Runtime diagnostics",
  diagnostics_desc:
    "Panel process memory, per-subsystem attribution and history. Read-only; host CPU / memory stay in Overview.",
  diagnostics_open: "Open panel memory",

  default_enabled: "Default (enabled)",
  default_disabled: "Default (disabled)",
  option_enabled: "Enabled",
  option_disabled: "Disabled",
  empty_uses_default: "Leave empty to use the default value. Applied on save.",

  save_ui: "Save Settings",
  load_failed: "Failed to load configuration",
  save_success: "Save successful",
  save_failed: "Save failed",
  conflict: "Configuration conflict, please refresh and try again",

  ...backup,
  ...dns,
  ...lanHostname,
  ...metric,
  ...password,
  ...selfMonitor,
  ...time,
  ...totp,
  ...ui,
};
