export default {
  history_title: "Config versions",
  history_desc:
    "Each snapshot keeps the full network configuration TOML at that moment, up to 200 snapshots. A restore always backs up the running configuration first.",
  history_current: "Running",
  history_create: "Create snapshot",
  history_reason_ph: 'Snapshot note, e.g. "before Flow change"',
  history_reason: "Note",
  history_empty: "No snapshots yet. The first one will appear here.",
  history_col_time: "Time",
  history_col_reason: "Note",
  history_col_version: "Version",
  history_col_size: "Size",
  history_col_hash: "Digest",
  history_col_actions: "Actions",
  history_action_view: "View",
  history_action_diff: "Diff current",
  history_action_download: "Download",
  history_action_restore: "Restore",
  history_action_safe_apply: "Safe apply",
  history_create_success: "Snapshot created",
  history_create_failed: "Failed to create snapshot",
  history_load_failed: "Failed to load config versions",
  history_view_title: "Config snapshot {id}",
  history_diff_title: "Diff against running config",
  history_diff_summary: "{added} lines added, {removed} lines removed",
  history_diff_truncated:
    "Configuration is too large; showing a full replacement instead of line alignment.",
  history_diff_empty: "Identical to the running configuration.",
  history_restore_title: "Restore config version",
  history_restore_confirm:
    "This writes the snapshot to ostium_init.toml and removes the init lock. It takes effect after restart, when the service will initialize from it. The running configuration is snapshotted first.",
  history_restore_confirm_btn: "Prepare restore",
  history_restore_staged:
    "Restore prepared. It takes effect after the panel service restarts; the running configuration was backed up as {backup}.",
  history_restore_failed: "Failed to prepare restore",
  history_safe_title: "Apply config version in safe mode",
  history_safe_confirm:
    "This writes the snapshot to the init file and restarts the panel. A 60-second safe mode window starts after restart: keep the configuration from the top banner, or it rolls back automatically when heartbeats stop or time runs out.",
  history_safe_confirm_btn: "Apply and restart",
  history_safe_applied:
    "Applied; the panel is restarting. Confirm from the top banner after it comes back. The running configuration was backed up as {backup}.",
  history_download_failed: "Failed to download config snapshot",
  history_auto_note:
    "New snapshots do not change the running configuration. Only Restore writes the next-boot init file.",
};
