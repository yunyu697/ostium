//! 闭集应用能力清单（能力清单 v1.5 的代码侧落地）。
//!
//! Phase 6 的第一片：把 `docs/design/app-capability-manifest.md` 里那张表变成
//! 编译期常量，并回答两个问题——「三个应用占了哪些资源」和「这些资源有没有撞」。
//!
//! 为什么必须有这一层：端口、网卡名、子网、link id 现在散落在
//! `compile.rs` / `singbox.rs` / `wiring.rs` / `impact.rs` 四处。同一个 9095 抄三遍，
//! 改一处忘一处就会变成「面板说 9095、内核听 9096」这类只能在 220 上才暴露的错。
//! 这里让**资源值只有一份**：manifest 引用常量，`validate()` 负责查撞，
//! 新应用接入先过 `validate()` 的检查表。
//!
//! 三条硬约定：
//! 1. 未知 kind 不允许回退到 mihomo——`AppId` 是闭集枚举，`from_key` 返回 `None`。
//! 2. `wiring_kind != transparent_egress` 的应用不得声明 `tun`，也不得进主备。
//! 3. 提供出口的应用必须把 `proxy_ready` 写进 `health_checks`：只有 TCP 能连
//!    不算「能用」（DT-530）。

use serde::Serialize;

use crate::spec::AppId;
use crate::{compile, singbox};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WiringKind {
    /// 有 TUN、有系统 Flow，可作主备。
    TransparentEgress,
    /// 只提供 DNS，不承载透明出口。
    DnsOnly,
    /// 无 TUN、无系统 Flow，只在应用列表可见。
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ScopeParticipation {
    pub primary: bool,
    pub standby: bool,
    pub auto_takeover: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ConfigZone {
    pub managed: &'static [&'static str],
    pub user: &'static [&'static str],
}

/// 一个应用的全部对外承诺。字段与 `app-capability-manifest.md` §2 一一对应；
/// 文档里「当前」列必须与这里的值相等，否则以这里为准修代码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AppManifest {
    pub app_id: AppId,
    pub display_name: &'static str,
    pub wiring_kind: WiringKind,
    pub provides_egress: bool,
    /// 提供出口的应用，内核要写哪一份配置文件（目录内的文件名）。
    /// 只有出口应用有：界面上 `config_path` 与「导入配置」都以它为准，不再按 id 分支写死。
    pub config_file: Option<&'static str>,
    pub tun: bool,
    pub dns: bool,
    pub controller: bool,
    pub iface_name: Option<&'static str>,
    pub subnet: Option<&'static str>,
    pub mixed_port: Option<u16>,
    pub controller_port: Option<u16>,
    pub dns_port: Option<u16>,
    pub other_ports: &'static [u16],
    pub dns_upstream: Option<&'static str>,
    pub stack: Option<&'static str>,
    pub auto_route: bool,
    pub auto_detect_interface: bool,
    pub ipv6_support: bool,
    pub config_zone: ConfigZone,
    pub scope: ScopeParticipation,
    pub health_checks: &'static [&'static str],
    pub impact_ifaces: &'static [&'static str],
    pub migration: &'static str,
    pub ui_badge: &'static str,
    pub notes: &'static str,
}

const MIHOMO: AppManifest = AppManifest {
    app_id: AppId::Mihomo,
    display_name: "mihomo",
    wiring_kind: WiringKind::TransparentEgress,
    provides_egress: true,
    config_file: Some("config.yaml"),
    tun: true,
    dns: true,
    controller: true,
    iface_name: Some(compile::MIHOMO_TUN_DEVICE),
    subnet: Some(compile::MIHOMO_TUN_ADDR),
    mixed_port: Some(compile::MIXED_PORT),
    controller_port: Some(compile::MIHOMO_CONTROLLER_PORT),
    dns_port: Some(compile::MIHOMO_DNS_PORT),
    other_ports: &[],
    dns_upstream: Some(compile::MIHOMO_DNS_UPSTREAM),
    stack: Some("gvisor"),
    auto_route: false,
    auto_detect_interface: false,
    ipv6_support: false,
    config_zone: ConfigZone {
        managed: &["tun", "dns", "ports", "route_mode"],
        user: &["proxies", "groups", "rules"],
    },
    scope: ScopeParticipation { primary: true, standby: true, auto_takeover: true },
    health_checks: &["process", "mixed_port", "controller", "tun", "dns", "proxy_ready"],
    impact_ifaces: &[compile::MIHOMO_TUN_DEVICE],
    migration: "现有 TUN、link id、端口原样回填",
    ui_badge: "mihomo",
    notes: "TUN 默认关闭（tun_enabled=false）；打开后由内核建 mihomo-tun。",
};

const SING_BOX: AppManifest = AppManifest {
    app_id: AppId::SingBox,
    display_name: "sing-box",
    wiring_kind: WiringKind::TransparentEgress,
    provides_egress: true,
    config_file: Some("config.json"),
    tun: true,
    dns: true,
    controller: true,
    iface_name: Some(singbox::SB_TUN_IFACE),
    subnet: Some(singbox::SB_TUN_ADDR),
    mixed_port: Some(singbox::SB_MIXED_PORT),
    controller_port: Some(singbox::SB_CTRL_PORT),
    dns_port: Some(singbox::SB_DNS_PORT),
    other_ports: &[],
    dns_upstream: Some(singbox::SB_DNS_UPSTREAM_ADDR),
    stack: Some("system"),
    auto_route: false,
    auto_detect_interface: false,
    ipv6_support: false,
    config_zone: ConfigZone {
        managed: &["tun", "dns", "ports", "route_mode"],
        user: &["proxies", "groups", "rules"],
    },
    scope: ScopeParticipation { primary: true, standby: true, auto_takeover: true },
    health_checks: &["process", "mixed_port", "controller", "tun", "dns", "proxy_ready"],
    impact_ifaces: &[singbox::SB_TUN_IFACE],
    migration: "无旧 Ostium 资源；profile 存在即视为已配置",
    ui_badge: "sing-box",
    notes: "DNS 入口用两个 direct 入站（udp/tcp）监听回环 1054，改写到 127.0.0.1:53（§7.3）。",
};

const TAILSCALE: AppManifest = AppManifest {
    app_id: AppId::Tailscale,
    display_name: "Tailscale",
    wiring_kind: WiringKind::None,
    provides_egress: false,
    config_file: None,
    tun: false,
    dns: false,
    controller: false,
    iface_name: Some("tailscale0"),
    subnet: None,
    mixed_port: None,
    controller_port: None,
    dns_port: None,
    other_ports: &[TAILSCALE_DAEMON_PORT],
    dns_upstream: None,
    stack: None,
    auto_route: false,
    auto_detect_interface: false,
    ipv6_support: false,
    config_zone: ConfigZone {
        managed: &["auth_key", "accept_routes"],
        user: &["exit_node", "advertise_routes"],
    },
    scope: ScopeParticipation {
        primary: false,
        standby: false,
        auto_takeover: false,
    },
    health_checks: &["process", "iface", "connection"],
    impact_ifaces: &["tailscale0"],
    migration: "无 Ostium 旧资源",
    ui_badge: "Tailscale",
    notes: "会建 tailscale0，但不进透明出口与主备；要当出口必须单独评审。",
};

/// tailscaled 的固定守护端口。写在这里是为了让 `validate()` 也能查端口唯一性。
pub const TAILSCALE_DAEMON_PORT: u16 = 41641;

/// ZeroTier 的默认本地控制/对等端口。可在 profile 里改，清单用默认值占位。
pub const ZEROTIER_PRIMARY_PORT: u16 = crate::zerotier::DEFAULT_PRIMARY_PORT;

const ZEROTIER: AppManifest = AppManifest {
    app_id: AppId::Zerotier,
    display_name: "ZeroTier",
    wiring_kind: WiringKind::None,
    provides_egress: false,
    config_file: None,
    tun: false,
    dns: false,
    controller: false,
    iface_name: None,
    subnet: None,
    mixed_port: None,
    controller_port: None,
    dns_port: None,
    other_ports: &[ZEROTIER_PRIMARY_PORT],
    dns_upstream: None,
    stack: None,
    auto_route: false,
    auto_detect_interface: false,
    ipv6_support: true,
    config_zone: ConfigZone {
        managed: &["networks", "primary_port"],
        user: &["allow_global", "allow_default_route", "allow_dns", "panel_access"],
    },
    scope: ScopeParticipation {
        primary: false,
        standby: false,
        auto_takeover: false,
    },
    health_checks: &["process", "connection", "networks"],
    impact_ifaces: &[],
    migration: "无 Ostium 旧资源",
    ui_badge: "ZeroTier",
    notes: "每个网络建一张 zt* 网卡，名字由网络 ID 决定，不能写死；不进透明出口与主备。",
};

const ALL: [&AppManifest; 4] = [&MIHOMO, &SING_BOX, &TAILSCALE, &ZEROTIER];

pub fn manifest(id: AppId) -> &'static AppManifest {
    match id {
        AppId::Mihomo => &MIHOMO,
        AppId::SingBox => &SING_BOX,
        AppId::Tailscale => &TAILSCALE,
        AppId::Zerotier => &ZEROTIER,
    }
}

pub fn all() -> &'static [&'static AppManifest] {
    &ALL
}

impl AppManifest {
    /// 这个应用真正在本机监听的全部端口。影响面（`impact`）按它判断
    /// 「有没有人指着这个入口」，因此这里必须包含 mixed / controller / dns
    /// 与 `other_ports`，不能只写 mixed_port。
    pub fn listen_ports(&self) -> Vec<u16> {
        let mut ports: Vec<u16> = Vec::new();
        for p in [self.mixed_port, self.controller_port, self.dns_port].into_iter().flatten() {
            ports.push(p);
        }
        ports.extend_from_slice(self.other_ports);
        ports
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManifestIssue {
    /// 稳定的机器码，便于界面与测试断言。
    pub code: &'static str,
    pub app_id: &'static str,
    pub detail: String,
}

impl ManifestIssue {
    fn new(code: &'static str, app_id: &'static str, detail: impl Into<String>) -> Self {
        Self { code, app_id, detail: detail.into() }
    }
}

/// 配置区校验：表单要求的能力，清单必须声明过。
///
/// 与 `validate()` 分工不同——`validate()` 查「清单本身写得对不对」，这里查
/// 「这份表单要不要清单没承诺的东西」。清单说 `tun=false` 的应用，配置区却提交
/// `tun_enabled=true`，过去会被照单写成产物，内核起不来才在日志里发现（DT-536 同族）。
pub fn profile_conflicts(
    m: &AppManifest,
    wants_tun: bool,
    wants_rules: bool,
) -> Vec<ManifestIssue> {
    let mut issues = Vec::new();
    let id = m.app_id.key();
    if wants_tun && !m.tun {
        issues.push(ManifestIssue::new(
            "E_PROFILE_TUN_UNDECLARED",
            id,
            format!("{} 的清单没有声明 TUN 能力，配置区不能开 TUN", m.display_name),
        ));
    }
    if wants_rules && !m.provides_egress {
        issues.push(ManifestIssue::new(
            "E_PROFILE_RULES_UNSUPPORTED",
            id,
            format!("{} 不提供出口，规则集与问题修复没有可作用的对象", m.display_name),
        ));
    }
    issues
}

/// 新应用接入检查表（§5.1/§5.2/§5.4/§5.5）的机器版本。
///
/// 返回空 `Vec` 表示清单自洽。检查项刻意只做「能自动判断」的那部分：
/// 端口/网卡/子网撞车、能力与 wiring_kind 不一致、出口应用缺 `proxy_ready`、
/// 非出口应用却声明进主备。人评审的项（UI、迁移）不在这里假装通过。
pub fn validate() -> Vec<ManifestIssue> {
    let mut issues = Vec::new();

    for m in ALL {
        let id = m.app_id.key();
        match m.wiring_kind {
            WiringKind::TransparentEgress => {
                if !m.provides_egress {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_EGRESS_FLAG",
                        id,
                        "wiring_kind=transparent_egress 但 provides_egress=false",
                    ));
                }
                if !m.tun || m.iface_name.is_none() || m.subnet.is_none() {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_EGRESS_RESOURCE",
                        id,
                        "透明出口必须同时声明 tun / iface_name / subnet",
                    ));
                }
                if !m.health_checks.contains(&"proxy_ready") {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_EGRESS_PROBE",
                        id,
                        "透明出口的 health_checks 必须含 proxy_ready（端口能连不等于能上网）",
                    ));
                }
            }
            WiringKind::DnsOnly | WiringKind::None => {
                if m.provides_egress {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_NON_EGRESS_FLAG",
                        id,
                        "非透明出口不得声明 provides_egress",
                    ));
                }
                if m.tun {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_NON_EGRESS_TUN",
                        id,
                        "wiring_kind 不是 transparent_egress，不得声明 tun",
                    ));
                }
                if m.scope.primary || m.scope.standby || m.scope.auto_takeover {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_NON_EGRESS_SCOPE",
                        id,
                        "非透明出口不得参与主备或自动接管",
                    ));
                }
            }
        }
        if m.dns && m.dns_port.is_none() {
            issues.push(ManifestIssue::new("E_MANIFEST_DNS_PORT", id, "dns=true 但没写 dns_port"));
        }
        if m.controller && m.controller_port.is_none() {
            issues.push(ManifestIssue::new(
                "E_MANIFEST_CTRL_PORT",
                id,
                "controller=true 但没写 controller_port",
            ));
        }
        if let Some(i) = config_file_issue(m) {
            issues.push(i);
        }
    }

    check_unique(&mut issues, "iface_name", |m| m.iface_name.map(|v| v.to_string()));
    check_unique(&mut issues, "subnet", |m| m.subnet.map(|v| v.to_string()));

    let mut ports: Vec<(u16, &'static str)> = Vec::new();
    for m in ALL {
        let id = m.app_id.key();
        for (tag, port) in [
            ("mixed_port", m.mixed_port),
            ("controller_port", m.controller_port),
            ("dns_port", m.dns_port),
        ] {
            if let Some(p) = port {
                ports.push((p, id));
                if tag == "mixed_port" && m.other_ports.contains(&p) {
                    issues.push(ManifestIssue::new(
                        "E_MANIFEST_PORT_DUP",
                        id,
                        format!("{tag} {p} 同时出现在 other_ports"),
                    ));
                }
            }
        }
        for p in m.other_ports {
            ports.push((*p, id));
        }
    }
    ports.sort_by_key(|(p, _)| *p);
    for w in ports.windows(2) {
        if w[0].0 == w[1].0 {
            issues.push(ManifestIssue::new(
                "E_MANIFEST_PORT_DUP",
                w[1].1,
                format!("端口 {} 被 {} 与 {} 同时占用", w[0].0, w[0].1, w[1].1),
            ));
        }
    }
    issues
}

/// 出口应用与配置文件的归属必须一致：有出口就必须有配置文件（否则面板上的
/// `config_path` 与「导入配置」无处落），没有出口就不能有（否则会有人以为
/// 它也在写配置）。这条以前是 `apps/mod.rs` 里按 id 分支写死的 `match`。
fn config_file_issue(m: &AppManifest) -> Option<ManifestIssue> {
    match (m.provides_egress, m.config_file) {
        (true, None) => Some(ManifestIssue::new(
            "E_MANIFEST_CONFIG_FILE",
            m.app_id.key(),
            "provides_egress=true 但没写 config_file，面板无法定位要写哪份配置",
        )),
        (false, Some(f)) => Some(ManifestIssue::new(
            "E_MANIFEST_CONFIG_FILE",
            m.app_id.key(),
            format!("provides_egress=false 却声明了 config_file `{f}`"),
        )),
        _ => None,
    }
}

fn check_unique(
    issues: &mut Vec<ManifestIssue>,
    field: &'static str,
    pick: impl Fn(&AppManifest) -> Option<String>,
) {
    let mut seen: Vec<(String, &'static str)> = Vec::new();
    for m in ALL {
        if let Some(v) = pick(m)
            && seen.iter().any(|(x, _)| x == &v)
        {
            let owner = seen.iter().find(|(x, _)| x == &v).map(|(_, id)| *id).unwrap_or("?");
            issues.push(ManifestIssue::new(
                "E_MANIFEST_DUP",
                m.app_id.key(),
                format!("{field} `{v}` 与 {owner} 重复"),
            ));
        } else if let Some(v) = pick(m) {
            seen.push((v, m.app_id.key()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_has_a_manifest() {
        for id in [AppId::Mihomo, AppId::SingBox, AppId::Tailscale, AppId::Zerotier] {
            let m = manifest(id);
            assert_eq!(m.app_id, id, "manifest 的 app_id 必须与查询的 id 一致");
        }
    }

    #[test]
    fn shipped_manifests_are_self_consistent() {
        let issues = validate();
        assert!(issues.is_empty(), "内置清单自检不通过：{issues:?}");
    }

    #[test]
    fn egress_apps_declare_proxy_ready() {
        for m in all().iter().filter(|m| m.provides_egress) {
            assert!(
                m.health_checks.contains(&"proxy_ready"),
                "{} 提供出口却没把 proxy_ready 写进 health_checks",
                m.app_id.key()
            );
        }
    }

    #[test]
    fn non_egress_app_stays_out_of_scopes() {
        let ts = manifest(AppId::Tailscale);
        assert_eq!(ts.wiring_kind, WiringKind::None);
        assert!(!ts.provides_egress);
        assert!(!ts.scope.primary && !ts.scope.standby && !ts.scope.auto_takeover);
    }

    #[test]
    fn two_proxy_apps_never_share_ports_or_subnets() {
        let m = manifest(AppId::Mihomo);
        let s = manifest(AppId::SingBox);
        assert_ne!(m.subnet, s.subnet);
        assert_ne!(m.mixed_port, s.mixed_port);
        assert_ne!(m.controller_port, s.controller_port);
        assert_ne!(m.dns_port, s.dns_port);
        assert_ne!(m.iface_name, s.iface_name);
    }

    #[test]
    fn unknown_key_does_not_fall_back() {
        assert!(AppId::from_key("adguard").is_none());
    }

    /// 配置区校验只对「清单没声明的能力」开火：出口应用的正常表单必须放行，
    /// 否则真实配置会被自己的校验挡住，比不校验更糟。
    #[test]
    fn profile_conflicts_follow_manifest_capabilities() {
        for id in [AppId::Mihomo, AppId::SingBox] {
            let m = manifest(id);
            assert!(profile_conflicts(m, true, true).is_empty(), "{id:?} 的正常表单被误判");
        }

        let ts = manifest(AppId::Tailscale);
        let tun = profile_conflicts(ts, true, false);
        assert_eq!(tun.len(), 1);
        assert_eq!(tun[0].code, "E_PROFILE_TUN_UNDECLARED");
        assert_eq!(tun[0].app_id, "tailscale");

        let rules = profile_conflicts(ts, false, true);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].code, "E_PROFILE_RULES_UNSUPPORTED");

        // 关掉 TUN、不用规则集的表单在哪种应用上都合法
        assert!(profile_conflicts(ts, false, false).is_empty());
    }

    /// 配置文件名只挂在出口应用上：多一个就说明有应用在冒充出口，
    /// 少一个说明面板的 `config_path` 会退化成空的。
    #[test]
    fn config_file_belongs_to_egress_apps() {
        for id in [AppId::Mihomo, AppId::SingBox] {
            let m = manifest(id);
            assert!(m.provides_egress);
            assert!(m.config_file.is_some(), "{id:?} 提供出口却没声明 config_file");
        }
        assert!(manifest(AppId::Tailscale).config_file.is_none());
        assert_eq!(manifest(AppId::Mihomo).config_file, Some("config.yaml"));
        assert_eq!(manifest(AppId::SingBox).config_file, Some("config.json"));
    }

    /// 自检要能抓到「出口应用漏了配置文件名」——这正是改造前 `apps/mod.rs`
    /// 用 `if id == AppId::Mihomo { "config.yaml" } else { "config.json" }` 手抄的那份。
    #[test]
    fn validator_catches_config_file_mismatch() {
        let mut m = *manifest(AppId::Mihomo);
        m.config_file = None;
        let i = config_file_issue(&m).expect("出口应用缺 config_file 必须被自检抓到");
        assert_eq!(i.code, "E_MANIFEST_CONFIG_FILE");
        assert_eq!(i.app_id, "mihomo");

        let mut ts = *manifest(AppId::Tailscale);
        ts.config_file = Some("leak.json");
        assert_eq!(
            config_file_issue(&ts).map(|i| i.code),
            Some("E_MANIFEST_CONFIG_FILE"),
            "非出口应用声明 config_file 也必须被抓到"
        );

        assert!(config_file_issue(manifest(AppId::Mihomo)).is_none());
    }
}
