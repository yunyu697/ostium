import backup from "./backup";
import bonding from "./bonding";
import ha from "./ha";
import dns from "./dns";
import history from "./history";
import lanHostname from "./lan_hostname";
import mdnsReflect from "./mdns_reflect";
import metric from "./metric/index";
import observability from "./observability";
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
  group_appearance_contains: "Theme · accent · login background · language",
  group_appearance_scope: "This browser only",
  appearance_title: "Theme and accent",
  appearance_desc:
    "Light or dark applies to this browser only. The accent drives buttons, selection and key figures.",
  appearance_mode: "Theme mode",
  appearance_accent: "Accent",
  appearance_accent_hint:
    "All five presets are contrast-checked for light text on dark fills and dark text on light fills; grey is never used as a stand-in for a real accent.",
  accent_blue: "Harbour blue",
  accent_teal: "Teal",
  accent_green: "Forest",
  accent_amber: "Amber",
  accent_rose: "Rose",
  background_title: "Login background",
  background_brand_title: "Brand artwork",
  background_desc:
    "Applies to the sign-in page only. Motion keeps drawing; brand artwork is a still bitmap and costs almost nothing.",
  background_brand: "Brand artwork",
  background_motion: "Motion",
  background_off: "Solid",
  background_preview: "Preview the sign-in page in a new window",
  background_color: "Solid colour",
  background_static_hint:
    "Brand artwork leaves the centre clear so the card never sits on the subject; light artwork suits light themes, dark artwork works in both.",
  group_access: "Access",
  group_access_contains: "Password · two-factor · sessions",
  group_access_scope: "Panel login and API calls",
  group_data: "Data",
  group_data_contains:
    "Backup and restore · config versions · time sync · hostname",
  group_data_scope: "Router config and runtime data",
  group_network: "Network",
  group_network_contains:
    "Panel ports · diagnostics · DNS cache and DoH · metrics · self-monitor",
  group_network_scope: "Reachability of the panel itself",
  web_access_title: "Panel ports",
  web_access_desc:
    "The panel listens for both HTTP and HTTPS; defaults are HTTP 80 and HTTPS 443. Ports are bound only when the panel starts.",
  web_access_http: "HTTP port",
  web_access_https: "HTTPS port",
  web_access_http_desc: "Redirects to HTTPS only",
  web_access_https_desc: "The panel's actual entry point",
  web_access_save: "Save ports",
  web_access_restart:
    "Ports saved. Restart the panel service to switch listeners; the current ports stay live until then.",
  web_access_current: "Currently live",
  web_access_next: "After restart",
  web_access_invalid: "Ports must be integers between 1 and 65535",
  web_access_same: "HTTP and HTTPS cannot share the same port",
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
  ...bonding,
  ...ha,
  ...dns,
  ...history,
  ...lanHostname,
  ...mdnsReflect,
  ...metric,
  ...observability,
  ...password,
  ...selfMonitor,
  ...time,
  ...totp,
  ...ui,
};
