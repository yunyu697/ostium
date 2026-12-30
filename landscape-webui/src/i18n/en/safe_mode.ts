export default {
  safe_mode_title: "Safe mode",
  safe_mode_armed:
    "Safe mode is armed. After applying, confirm within {seconds} seconds.",
  safe_mode_applied:
    "Configuration applied. {seconds}s left before automatic rollback and restart.",
  safe_mode_critical:
    "Only {seconds}s left. Confirm to keep it, or roll back now.",
  safe_mode_confirm: "Keep configuration",
  safe_mode_rollback: "Roll back now",
  safe_mode_confirm_title: "Keep the new configuration",
  safe_mode_confirm_body:
    "This stops the countdown and keeps the running configuration. If the new configuration makes the panel unreachable, this button will no longer be available.",
  safe_mode_rollback_title: "Roll back now",
  safe_mode_rollback_body:
    "This restores the configuration from before the apply and restarts the panel. The connection will drop briefly. The rollback rebuilds the 25 kinds of configuration objects captured in the baseline (interfaces, WAN links, flow rules, DNS, firewall, static mappings, certificates, DDNS and so on); scope switch state, UPnP leases and system settings (failover, quality probing, management access, ban policy) are neither rolled back nor cleared.",
  safe_mode_confirmed: "Configuration kept",
  safe_mode_rolled_back: "Rolled back to the previous configuration",
  safe_mode_cancelled: "Safe mode cancelled",
  safe_mode_outcome_rolled_back:
    "Safe mode rolled back automatically: no heartbeat for over 60 seconds, so the panel restored the previous configuration.",
  safe_mode_outcome_confirmed:
    "Safe mode confirmed; the configuration was kept.",
  safe_mode_outcome_cancelled:
    "Safe mode cancelled; no configuration was applied.",
  safe_mode_load_failed: "Failed to read safe mode status",
  safe_mode_heartbeat_failed:
    "Safe mode heartbeat failed; the countdown may continue",
  safe_mode_confirm_failed: "Failed to keep the configuration",
  safe_mode_rollback_failed: "Rollback failed",
};
