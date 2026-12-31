use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::Path,
    process::Stdio,
};

use axum::extract::{ConnectInfo, State};
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{JsonBody, LandscapeApiResp};
use crate::error::{LandscapeApiError, LandscapeApiResult};

const MANAGEMENT_ACCESS_FILE: &str = "management_access.json";
const TAILSCALE_PROFILE_FILE: &str = "apps/tailscale/profile.json";
const ZEROTIER_PROFILE_FILE: &str = "apps/zerotier/profile.json";
const NFT_TABLE: &str = "ostium_mgmt";

#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ManagementAccessConfig {
    #[serde(default)]
    pub enabled: bool,
    /// IPv4 CIDRs allowed to reach the management ports. A bare address is /32.
    #[serde(default)]
    pub ipv4_cidrs: Vec<String>,
    /// IPv6 CIDRs allowed to reach the management ports. A bare address is /128.
    #[serde(default)]
    pub ipv6_cidrs: Vec<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ManagementAccessView {
    pub config: ManagementAccessConfig,
    /// Source address of the request reading this view, so the UI can tell the
    /// operator whether saving the current list would lock them out.
    pub current_source: String,
    /// Current panel HTTPS port, so the explanatory copy never hardcodes a
    /// port that the operator may have changed.
    pub panel_https_port: u16,
}

pub fn get_management_access_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(get_management_access, update_management_access))
}

#[utoipa::path(
    get,
    path = "/config/management_access",
    tag = "System Config",
    operation_id = "get_management_access",
    responses((status = 200, description = "Success", body = CommonApiResp<ManagementAccessView>))
)]
async fn get_management_access(
    State(app): State<LandscapeApp>,
    connect_info: ConnectInfo<SocketAddr>,
) -> LandscapeApiResult<ManagementAccessView> {
    let config = load_config(&app.home_path);
    LandscapeApiResp::success(ManagementAccessView {
        config,
        current_source: effective_source(connect_info.0.ip()).to_string(),
        panel_https_port: app.web_https_port(),
    })
}

#[utoipa::path(
    put,
    path = "/config/management_access",
    tag = "System Config",
    operation_id = "update_management_access",
    request_body = ManagementAccessConfig,
    responses(
        (status = 200, description = "Success", body = CommonApiResp<ManagementAccessConfig>),
        (status = 400, description = "Invalid whitelist"),
        (status = 409, description = "Would lock out the current source")
    )
)]
async fn update_management_access(
    State(app): State<LandscapeApp>,
    connect_info: ConnectInfo<SocketAddr>,
    JsonBody(mut config): JsonBody<ManagementAccessConfig>,
) -> LandscapeApiResult<ManagementAccessConfig> {
    normalize(&mut config).map_err(LandscapeApiError::ManagementAccessValidation)?;
    guard_current_source(&config, connect_info.0.ip())
        .map_err(LandscapeApiError::ManagementAccessConflict)?;

    let previous = load_config(&app.home_path);
    let https_port = app.web_https_port();
    let allow_tailscale = tailscale_panel_access(&app.home_path);
    let allow_zerotier = zerotier_panel_access(&app.home_path);
    apply(&config, https_port, allow_tailscale, allow_zerotier)
        .await
        .map_err(LandscapeApiError::ManagementAccessApply)?;
    if let Err(error) = save_config(&app.home_path, &config) {
        if let Err(rollback) = apply(&previous, https_port, allow_tailscale, allow_zerotier).await {
            tracing::error!("management access rollback failed: {rollback}");
        }
        return Err(LandscapeApiError::ManagementAccessApply(error));
    }

    LandscapeApiResp::success(config)
}

/// Load the persisted whitelist, falling back to disabled when the file is
/// absent or unreadable. A broken file must never take the management plane
/// down on boot, so both errors degrade to "guard off" and are logged.
pub fn load_config(home_path: &Path) -> ManagementAccessConfig {
    let path = home_path.join(MANAGEMENT_ACCESS_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<ManagementAccessConfig>(&text) {
            Ok(mut config) => {
                if let Err(error) = normalize(&mut config) {
                    tracing::warn!(%error, "management access file ignored");
                    return ManagementAccessConfig::default();
                }
                config
            }
            Err(error) => {
                tracing::warn!(%error, "management access file malformed");
                ManagementAccessConfig::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ManagementAccessConfig::default()
        }
        Err(error) => {
            tracing::warn!(%error, "management access file unreadable");
            ManagementAccessConfig::default()
        }
    }
}

/// Apply the persisted guard on startup. Enforcement is best-effort: a router
/// that cannot run nft should still boot and serve its panel.
pub async fn init(home_path: &Path, https_port: u16) {
    let config = load_config(home_path);
    let allow_tailscale = tailscale_panel_access(home_path);
    let allow_zerotier = zerotier_panel_access(home_path);
    if let Err(error) = apply(&config, https_port, allow_tailscale, allow_zerotier).await {
        tracing::warn!(%error, "management access guard not applied at startup");
    }
}

/// Re-apply the guard after the Tailscale profile's panel-access switch changed.
/// A missing nft must not fail saving the app profile, so errors are logged only.
pub async fn refresh(home_path: &Path, https_port: u16) {
    let config = load_config(home_path);
    let allow_tailscale = tailscale_panel_access(home_path);
    let allow_zerotier = zerotier_panel_access(home_path);
    if let Err(error) = apply(&config, https_port, allow_tailscale, allow_zerotier).await {
        tracing::warn!(%error, "management access guard not refreshed");
    }
}

/// Tailscale owns a separate profile file; the switch there decides whether
/// tailnet peers may reach the panel even when the management whitelist is on.
/// Missing field or file means on, so older profiles keep their remote entry.
pub fn tailscale_panel_access(home_path: &Path) -> bool {
    let path = home_path.join(TAILSCALE_PROFILE_FILE);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<landscape_apps::TailscaleProfile>(&raw).ok())
        .map(|profile| profile.panel_access)
        .unwrap_or(true)
}

/// ZeroTier 的网卡按网络 ID 命名（`zt*`），没有固定名字；这里只回答
/// 「这个应用是否允许 ZeroTier 网段访问面板」，具体匹配交给 nft 的接口通配。
pub fn zerotier_panel_access(home_path: &Path) -> bool {
    let path = home_path.join(ZEROTIER_PROFILE_FILE);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<landscape_apps::ZerotierProfile>(&raw).ok())
        .map(|profile| profile.panel_access)
        .unwrap_or(true)
}

fn save_config(home_path: &Path, config: &ManagementAccessConfig) -> Result<(), String> {
    let path = home_path.join(MANAGEMENT_ACCESS_FILE);
    let tmp = home_path.join(format!("{MANAGEMENT_ACCESS_FILE}.tmp"));
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    std::fs::write(&tmp, text).map_err(|error| error.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        error.to_string()
    })
}

fn normalize(config: &mut ManagementAccessConfig) -> Result<(), String> {
    if config.enabled && config.ipv4_cidrs.is_empty() && config.ipv6_cidrs.is_empty() {
        return Err("启用管理白名单时至少需要一个来源 CIDR".to_string());
    }
    config.ipv4_cidrs = normalize_v4(&config.ipv4_cidrs)?;
    config.ipv6_cidrs = normalize_v6(&config.ipv6_cidrs)?;
    Ok(())
}

fn normalize_v4(values: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        let (addr, prefix) = split_cidr(value)?;
        let ip = addr.parse::<Ipv4Addr>().map_err(|_| format!("{value} 不是合法的 IPv4 CIDR"))?;
        let normalized = if prefix == 32 { ip.to_string() } else { format!("{ip}/{prefix}") };
        if !out.contains(&normalized) {
            out.push(normalized);
        }
    }
    Ok(out)
}

fn normalize_v6(values: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        let (addr, prefix) = split_cidr(value)?;
        let ip = addr.parse::<Ipv6Addr>().map_err(|_| format!("{value} 不是合法的 IPv6 CIDR"))?;
        let normalized = if prefix == 128 { ip.to_string() } else { format!("{ip}/{prefix}") };
        if !out.contains(&normalized) {
            out.push(normalized);
        }
    }
    Ok(out)
}

fn split_cidr(value: &str) -> Result<(&str, u8), String> {
    let (addr, prefix) = match value.split_once('/') {
        Some((addr, prefix)) => {
            (addr, prefix.parse::<u8>().map_err(|_| format!("{value} 的掩码位不是数字"))?)
        }
        None => (value, if value.contains(':') { 128 } else { 32 }),
    };
    if addr.is_empty() {
        return Err(format!("{value} 缺少地址"));
    }
    Ok((addr, prefix))
}

/// The panel listener is dual-stack, so an IPv4 peer usually arrives as an
/// IPv4-mapped IPv6 address (`::ffff:10.0.0.5`). Unwrap it before any loopback
/// or CIDR comparison, otherwise both the lockout guard and the v4 whitelist
/// match fail for every ordinary LAN client.
fn effective_source(source: IpAddr) -> IpAddr {
    match source {
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => source,
        },
        IpAddr::V4(_) => source,
    }
}

fn guard_current_source(config: &ManagementAccessConfig, source: IpAddr) -> Result<(), String> {
    let source = effective_source(source);
    if !config.enabled || source.is_loopback() {
        return Ok(());
    }
    let covered = match source {
        IpAddr::V4(ip) => config.ipv4_cidrs.iter().any(|cidr| v4_covered(ip, cidr)),
        IpAddr::V6(ip) => config.ipv6_cidrs.iter().any(|cidr| v6_covered(ip, cidr)),
    };
    if covered {
        Ok(())
    } else {
        Err(format!(
            "当前来源 {source} 不在新的白名单内，保存后会立即失去管理入口；请先把它加入白名单"
        ))
    }
}

fn v4_covered(ip: Ipv4Addr, cidr: &str) -> bool {
    let Ok((addr, prefix)) = split_cidr(cidr) else { return false };
    let Ok(base) = addr.parse::<Ipv4Addr>() else { return false };
    let prefix = prefix.min(32);
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    (u32::from(ip) & mask) == (u32::from(base) & mask)
}

fn v6_covered(ip: Ipv6Addr, cidr: &str) -> bool {
    let Ok((addr, prefix)) = split_cidr(cidr) else { return false };
    let Ok(base) = addr.parse::<Ipv6Addr>() else { return false };
    let prefix = prefix.min(128);
    let mask = if prefix == 0 { 0 } else { u128::MAX << (128 - prefix) };
    (u128::from(ip) & mask) == (u128::from(base) & mask)
}

fn build_nft_script(
    config: &ManagementAccessConfig,
    https_port: u16,
    allow_tailscale: bool,
    allow_zerotier: bool,
) -> String {
    let mut script = String::new();
    script.push_str(&format!("add table inet {NFT_TABLE}\n"));
    script.push_str(&format!(
        "add chain inet {NFT_TABLE} input {{ type filter hook input priority -10; policy accept; }}\n"
    ));
    script.push_str(&format!(
        "add set inet {NFT_TABLE} mgmt4 {{ type ipv4_addr; flags interval; }}\n"
    ));
    script.push_str(&format!(
        "add set inet {NFT_TABLE} mgmt6 {{ type ipv6_addr; flags interval; }}\n"
    ));
    for cidr in &config.ipv4_cidrs {
        script.push_str(&format!("add element inet {NFT_TABLE} mgmt4 {{ {cidr} }}\n"));
    }
    for cidr in &config.ipv6_cidrs {
        script.push_str(&format!("add element inet {NFT_TABLE} mgmt6 {{ {cidr} }}\n"));
    }
    script.push_str(&format!(
        "add rule inet {NFT_TABLE} input ct state established,related accept\n"
    ));
    script.push_str(&format!("add rule inet {NFT_TABLE} input iif \"lo\" accept\n"));
    if allow_tailscale {
        // Keep the panel reachable from the tailnet without widening the
        // whitelist to every Tailscale address; only the panel port is let through.
        script.push_str(&format!(
            "add rule inet {NFT_TABLE} input iifname \"tailscale0\" tcp dport {https_port} accept\n"
        ));
    }
    if allow_zerotier {
        // ZeroTier 每个网络一张 zt* 网卡，名字随网络 ID 变，不能写死一张。
        script.push_str(&format!(
            "add rule inet {NFT_TABLE} input iifname \"zt*\" tcp dport {https_port} accept\n"
        ));
    }
    script.push_str(&format!(
        "add rule inet {NFT_TABLE} input tcp dport {{ 22, {https_port} }} ip saddr @mgmt4 accept\n"
    ));
    script.push_str(&format!(
        "add rule inet {NFT_TABLE} input tcp dport {{ 22, {https_port} }} ip6 saddr @mgmt6 accept\n"
    ));
    script.push_str(&format!(
        "add rule inet {NFT_TABLE} input tcp dport {{ 22, {https_port} }} drop\n"
    ));
    script
}

async fn apply(
    config: &ManagementAccessConfig,
    https_port: u16,
    allow_tailscale: bool,
    allow_zerotier: bool,
) -> Result<(), String> {
    // Tear down the previous generation first. A missing table is the normal
    // first-run result and is intentionally ignored.
    let _ = run_nft_script(&format!("delete table inet {NFT_TABLE}")).await;

    if !config.enabled {
        return Ok(());
    }

    let script = build_nft_script(config, https_port, allow_tailscale, allow_zerotier);
    run_nft_script(&script).await
}

pub(crate) async fn run_nft_script(script: &str) -> Result<(), String> {
    let mut child = tokio::process::Command::new("nft")
        .arg("-f")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("启动 nft 失败: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(script.as_bytes()).await.map_err(|error| error.to_string())?;
    }
    let output = child.wait_with_output().await.map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("nft 执行失败: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_whitelist_when_enabled() {
        let mut config = ManagementAccessConfig {
            enabled: true,
            ipv4_cidrs: vec![],
            ipv6_cidrs: vec![],
        };
        assert!(normalize(&mut config).is_err());
    }

    #[test]
    fn bare_address_becomes_host_prefix() {
        let mut config = ManagementAccessConfig {
            enabled: false,
            ipv4_cidrs: vec![" 192.168.1.10 ".into()],
            ipv6_cidrs: vec!["2001:db8::1".into()],
        };
        normalize(&mut config).unwrap();
        assert_eq!(config.ipv4_cidrs, vec!["192.168.1.10"]);
        assert_eq!(config.ipv6_cidrs, vec!["2001:db8::1"]);
    }

    #[test]
    fn lockout_guard_rejects_uncovered_source() {
        let mut config = ManagementAccessConfig {
            enabled: true,
            ipv4_cidrs: vec!["10.0.0.0/24".into()],
            ipv6_cidrs: vec![],
        };
        normalize(&mut config).unwrap();
        assert!(guard_current_source(&config, "10.0.0.5".parse().unwrap()).is_ok());
        assert!(guard_current_source(&config, "192.168.1.5".parse().unwrap()).is_err());
        assert!(guard_current_source(&config, "127.0.0.1".parse().unwrap()).is_ok());
    }

    #[test]
    fn mapped_ipv4_peer_is_unwrapped_before_guard() {
        let mut config = ManagementAccessConfig {
            enabled: true,
            ipv4_cidrs: vec!["10.0.0.0/24".into()],
            ipv6_cidrs: vec![],
        };
        normalize(&mut config).unwrap();
        // A dual-stack listener reports IPv4 peers as IPv4-mapped IPv6.
        assert!(guard_current_source(&config, "::ffff:10.0.0.5".parse().unwrap()).is_ok());
        assert!(guard_current_source(&config, "::ffff:192.168.1.5".parse().unwrap()).is_err());
        // Loopback must stay exempt whether it comes as v4 or mapped form.
        assert!(guard_current_source(&config, "::ffff:127.0.0.1".parse().unwrap()).is_ok());
    }

    #[test]
    fn tailscale_panel_access_defaults_on_and_follows_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(TAILSCALE_PROFILE_FILE);
        assert!(tailscale_panel_access(dir.path()), "missing profile means on");

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"ssh":false}"#).unwrap();
        assert!(tailscale_panel_access(dir.path()), "legacy profile means on");

        std::fs::write(&path, r#"{"panel_access":false}"#).unwrap();
        assert!(!tailscale_panel_access(dir.path()), "explicit off is honored");
    }

    #[test]
    fn management_access_script_drops_tailscale_allow_when_disabled() {
        let config = ManagementAccessConfig {
            enabled: true,
            ipv4_cidrs: vec!["10.0.0.0/24".into()],
            ipv6_cidrs: vec![],
        };
        let on = build_nft_script(&config, 8443, true, false);
        let off = build_nft_script(&config, 8443, false, false);
        assert!(on.contains("iifname \"tailscale0\" tcp dport 8443 accept"));
        assert!(!off.contains("tailscale0"));
        assert!(off.contains("ip saddr @mgmt4 accept"));
        assert!(!off.contains("iifname \"zt*\""));
    }

    #[test]
    fn zerotier_panel_access_defaults_on_and_follows_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ZEROTIER_PROFILE_FILE);
        assert!(zerotier_panel_access(dir.path()), "missing profile means on");

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"networks":[]}"#).unwrap();
        assert!(zerotier_panel_access(dir.path()), "legacy profile means on");

        std::fs::write(&path, r#"{"networks":[],"panel_access":false}"#).unwrap();
        assert!(!zerotier_panel_access(dir.path()), "explicit off is honored");
    }
}
