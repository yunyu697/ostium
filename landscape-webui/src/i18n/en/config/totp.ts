export default {
  totp_title: "Two-factor authentication",
  totp_desc:
    "When enabled, signing in also requires the 6-digit code from your authenticator app. The secret is stored only on this device and never leaves it. A wrong code counts as a failed sign-in as well, so repeated failures get the IP temporarily banned by fail2ban; once banned, it can only be released over SSH on this device.",
  totp_badge_on: "Enabled",
  totp_badge_off: "Disabled",
  totp_enable: "Enable two-factor",
  totp_setup_title: "Scan the QR code with your authenticator app",
  totp_setup_desc:
    "Any TOTP app works (Google Authenticator, Microsoft Authenticator, 1Password, Bitwarden). You can also add an account manually and paste the secret below.",
  totp_secret: "Secret",
  totp_code: "Code",
  totp_code_placeholder: "6 digits",
  totp_confirm_enable: "Confirm and enable",
  totp_cancel: "Cancel",
  totp_enabled: "Two-factor authentication enabled",
  totp_recovery_title: "Recovery codes (shown only once)",
  totp_recovery_desc:
    "10 single-use codes. Keep them offline. If you lose the authenticator and the codes, delete /root/.ostium/totp.json on the server to reset immediately.",
  totp_recovery_copy: "Copy all",
  totp_recovery_copied: "Copied",
  totp_recovery_done: "I saved them, close",
  totp_disable: "Disable two-factor",
  totp_disable_title: "Disable two-factor authentication",
  totp_disable_desc:
    "Signing in will only require the password. Enter your current password to confirm.",
  totp_disable_confirm: "Disable",
  totp_disabled: "Two-factor authentication disabled",
  totp_password_placeholder: "Current password",
  totp_load_failed: "Failed to read the two-factor status",
  totp_setup_failed: "Failed to generate the QR code",
  totp_enable_failed: "Failed to enable",
  totp_disable_failed: "Failed to disable",
  totp_code_hint: "Enter the current 6-digit code from your authenticator",

  totp_login_title: "Two-factor authentication",
  totp_login_hint:
    "Enter the 6-digit code from your authenticator app, or paste a recovery code.",
  totp_lost_title: "Lost the authenticator and your recovery codes?",
  totp_lost_desc:
    "Over SSH as root on the machine that runs the panel, run this to clear the two-factor settings:",
  totp_lost_after:
    "No restart needed — reload this page and sign in with your password. If you moved the data directory, use that totp.json path instead.",
  totp_login_verify: "Verify",
  totp_login_back: "Back",
  totp_login_failed: "Invalid verification code",
};
