//! ZeroTier 的接线方案。
//!
//! ZeroTier 的核心只有一件事：加入网络。节点身份在应用目录里自己生成，
//! 私有网络还要在 ZeroTier Central 授权；本地能做的就是「按清单加入/退出」，
//! 再把四个会改变整机行为的开关显式写清楚。
//!
//! 和 Tailscale 一样，这里只产出「要执行的命令序列」，执行与状态回读由
//! webserver 侧完成。

use serde::{Deserialize, Serialize};

/// 默认本地控制端口。避开系统包默认的 9993：应用目录独立、端口也独立，
/// 这样即使宿主机装过 ZeroTier，两边也不会抢控制接口。
pub const DEFAULT_PRIMARY_PORT: u16 = 9994;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZerotierProfile {
    /// 要加入的网络 ID（16 位十六进制）。一行一个，允许为空（只跑守护进程）。
    #[serde(default)]
    pub networks: Vec<String>,
    /// 允许 ZeroTier 下发公网地址/路由（IPv6 常见）。默认关。
    #[serde(default)]
    pub allow_global: bool,
    /// 允许 ZeroTier 改写默认路由（整机走 ZeroTier）。默认关。
    #[serde(default)]
    pub allow_default_route: bool,
    /// 接受 ZeroTier 下发的 DNS。它会改系统的解析设置，与 Ostium 的 DNS 策略冲突。默认关。
    #[serde(default)]
    pub allow_dns: bool,
    /// 本地控制与对等端口。必须和系统上别的实例错开。
    #[serde(default = "default_port")]
    pub primary_port: u16,
    /// 允许 ZeroTier 网段直接访问面板 HTTPS 端口。
    /// 默认开：旧档案没有这个字段时也按开处理，否则升级后远程入口会凭空消失。
    #[serde(default = "default_true")]
    pub panel_access: bool,
}

fn default_true() -> bool {
    true
}
fn default_port() -> u16 {
    DEFAULT_PRIMARY_PORT
}

impl Default for ZerotierProfile {
    fn default() -> Self {
        Self {
            networks: Vec::new(),
            allow_global: false,
            allow_default_route: false,
            allow_dns: false,
            primary_port: DEFAULT_PRIMARY_PORT,
            panel_access: true,
        }
    }
}

impl ZerotierProfile {
    /// 端口只在 1024–65535 之间；0 或越界回默认。
    pub fn port(&self) -> u16 {
        if (1024..=65535).contains(&self.primary_port) {
            self.primary_port
        } else {
            DEFAULT_PRIMARY_PORT
        }
    }

    /// 规整网络 ID：去空格、转小写、去重；非法项丢掉并给出原因。
    pub fn normalized_networks(&self) -> (Vec<String>, Vec<String>) {
        let mut warnings = Vec::new();
        let mut out: Vec<String> = Vec::new();
        for raw in &self.networks {
            let id = raw.trim().to_ascii_lowercase();
            if id.is_empty() {
                continue;
            }
            if id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
                warnings.push(format!("网络 ID `{id}` 不是 16 位十六进制，已跳过。"));
                continue;
            }
            if out.contains(&id) {
                continue;
            }
            out.push(id);
        }
        (out, warnings)
    }

    /// 启动参数：端口只来自 profile，home 必须是应用目录。
    /// 只给 `-p` 不给位置参数时，zerotier-one 会去 `/var/lib/zerotier-one`，
    /// 和系统包共用身份与控制端口。
    pub fn start_args(&self, home: &str) -> String {
        format!(" -p{} {}", self.port(), home)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ZerotierPlan {
    pub commands: Vec<Command>,
    pub warnings: Vec<String>,
    /// 是否具备「能加入网络」的最小条件
    pub ready: bool,
    pub networks: Vec<String>,
    pub primary_port: u16,
}

pub fn plan(p: &ZerotierProfile) -> ZerotierPlan {
    let (networks, mut warnings) = p.normalized_networks();
    let port = p.port();
    let mut commands = vec![];

    if p.primary_port != port {
        warnings.push(format!("端口 {} 不在 1024–65535，已回退到 {port}。", p.primary_port));
    }
    if networks.is_empty() {
        warnings.push("没有填写网络 ID；启动后也不会加入任何网络。".into());
    }

    for nwid in &networks {
        commands.push(Command {
            program: "zerotier-cli".into(),
            args: vec!["join".into(), nwid.clone()],
            note: "加入网络。私有网络还需要在 ZeroTier Central 授权本节点。".into(),
        });
        // allowManaged 必须开，否则地址与私网路由都不会下发。
        commands.push(Command {
            program: "zerotier-cli".into(),
            args: vec!["set".into(), nwid.clone(), "allowManaged=1".into()],
            note: "允许下发私网地址与路由，这是正常组网的前提。".into(),
        });
        for (key, on) in [
            ("allowGlobal", p.allow_global),
            ("allowDefault", p.allow_default_route),
            ("allowDNS", p.allow_dns),
        ] {
            commands.push(Command {
                program: "zerotier-cli".into(),
                args: vec!["set".into(), nwid.clone(), format!("{key}={}", u8::from(on))],
                note: format!("{key} 显式写成 {}，避免沿用上一次的残留。", u8::from(on)),
            });
        }
    }

    if p.allow_default_route {
        warnings.push(
            "已允许 ZeroTier 改写默认路由：本机所有流量都会走该网络，注意带宽与回路风险。".into(),
        );
    }
    if p.allow_global {
        warnings
            .push("已允许 ZeroTier 下发公网地址/路由；只有确实需要 IPv6 全局地址时才开。".into());
    }
    if p.allow_dns {
        warnings.push(
            "已允许 ZeroTier 接管 DNS：它会改系统的解析设置，与 Ostium 的 DNS 策略冲突。".into(),
        );
    }

    ZerotierPlan {
        commands,
        ready: !networks.is_empty() && (1024..=65535).contains(&p.primary_port),
        warnings,
        networks,
        primary_port: port,
    }
}

/// 按期望清单与当前已加入清单算差集：清单外的 leave，清单内未加入的 join。
pub fn sync_diff(desired: &[String], current: &[String]) -> (Vec<String>, Vec<String>) {
    let join = desired.iter().filter(|n| !current.contains(n)).cloned().collect();
    let leave = current.iter().filter(|n| !desired.contains(n)).cloned().collect();
    (join, leave)
}

/// 状态回读命令，webserver 解析 JSON 后取节点身份、网络与对端。
pub fn status_command() -> Command {
    Command {
        program: "zerotier-cli".into(),
        args: vec!["-j".into(), "info".into()],
        note: "回读节点身份与在线状态，用于验证闭环。".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_conservative() {
        let p = ZerotierProfile::default();
        assert!(p.panel_access);
        assert_eq!(p.port(), DEFAULT_PRIMARY_PORT);
        let plan = plan(&p);
        assert!(!plan.ready);
        assert!(plan.commands.is_empty());
        assert!(plan.warnings.iter().any(|w| w.contains("不会加入任何网络")));
    }

    #[test]
    fn legacy_profile_without_panel_access_keeps_remote_entry() {
        let raw = r#"{"networks":["8056c2e21c000001"]}"#;
        let p: ZerotierProfile = serde_json::from_str(raw).unwrap();
        assert!(p.panel_access);
        assert_eq!(p.port(), DEFAULT_PRIMARY_PORT);
    }

    #[test]
    fn invalid_network_is_dropped_with_warning() {
        let p = ZerotierProfile {
            networks: vec!["8056c2e21c000001".into(), "not-a-network".into()],
            ..Default::default()
        };
        let plan = plan(&p);
        assert!(plan.ready);
        assert_eq!(plan.networks, vec!["8056c2e21c000001"]);
        assert!(plan.warnings.iter().any(|w| w.contains("不是 16 位")));
    }

    #[test]
    fn duplicate_network_is_joined_once() {
        let p = ZerotierProfile {
            networks: vec!["8056C2E21C000001".into(), "8056c2e21c000001".into()],
            ..Default::default()
        };
        let plan = plan(&p);
        assert_eq!(plan.networks.len(), 1);
        let joins = plan
            .commands
            .iter()
            .filter(|c| c.args.first().map(String::as_str) == Some("join"))
            .count();
        assert_eq!(joins, 1);
    }

    #[test]
    fn every_join_is_followed_by_explicit_flags() {
        let p = ZerotierProfile {
            networks: vec!["8056c2e21c000001".into()],
            allow_global: true,
            allow_default_route: true,
            allow_dns: true,
            ..Default::default()
        };
        let plan = plan(&p);
        assert!(plan.ready);
        assert_eq!(plan.commands.len(), 5);
        let joined = plan
            .commands
            .iter()
            .filter(|c| c.args.first().map(String::as_str) == Some("set"))
            .map(|c| c.args[2].as_str())
            .collect::<Vec<_>>();
        assert_eq!(joined, vec!["allowManaged=1", "allowGlobal=1", "allowDefault=1", "allowDNS=1"]);
    }

    #[test]
    fn out_of_range_port_falls_back() {
        let p = ZerotierProfile { primary_port: 0, ..Default::default() };
        let plan = plan(&p);
        assert_eq!(plan.primary_port, DEFAULT_PRIMARY_PORT);
        assert!(plan.warnings.iter().any(|w| w.contains("回退")));
        assert_eq!(
            p.start_args("/root/.ostium/apps/zerotier"),
            format!(" -p{DEFAULT_PRIMARY_PORT} /root/.ostium/apps/zerotier")
        );
    }

    #[test]
    fn default_port_avoids_system_package() {
        assert_eq!(DEFAULT_PRIMARY_PORT, 9994);
        assert_ne!(DEFAULT_PRIMARY_PORT, 9993);
        let p = ZerotierProfile::default();
        assert_eq!(p.port(), 9994);
        assert!(p.start_args("/root/.ostium/apps/zerotier").starts_with(" -p9994 "));
    }

    #[test]
    fn sync_diff_joins_missing_and_leaves_extra() {
        let desired = vec!["8056c2e21c000001".to_string(), "8056c2e21c000002".to_string()];
        let current = vec!["8056c2e21c000002".to_string(), "8056c2e21c000003".to_string()];
        let (join, leave) = sync_diff(&desired, &current);
        assert_eq!(join, vec!["8056c2e21c000001"]);
        assert_eq!(leave, vec!["8056c2e21c000003"]);
        assert_eq!(sync_diff(&desired, &desired), (vec![], vec![]));
    }

    #[test]
    fn invalid_and_duplicate_network_ids_never_emit_commands() {
        let p = ZerotierProfile {
            networks: vec![
                "8056C2E21C000001".into(),
                "not-a-network".into(),
                "8056c2e21c000001".into(),
                "".into(),
            ],
            ..Default::default()
        };
        let plan = plan(&p);
        assert_eq!(plan.networks, vec!["8056c2e21c000001"]);
        let joins: Vec<_> = plan
            .commands
            .iter()
            .filter(|c| c.args.first().map(String::as_str) == Some("join"))
            .collect();
        assert_eq!(joins.len(), 1);
        assert_eq!(joins[0].args[1], "8056c2e21c000001");
        assert!(plan.commands.iter().all(|c| !c.args.iter().any(|a| a == "not-a-network")));
    }
}
