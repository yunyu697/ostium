//! Tailscale 的接线方案。
//!
//! Tailscale 没有「分流规则」，所以不能套 mihomo 的分层。它的最短路径只有
//! 一件事：登录。其余都是可选的开关，而且必须显式关掉两件会改变整机行为的
//! 默认项——接受子网路由、接受 DNS。
//!
//! 这里只产出「要执行的命令序列」，执行与状态回读由 webserver 侧完成。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailscaleProfile {
    /// 一次性授权 key（tskey-auth-...）。为空表示走浏览器登录。
    #[serde(default)]
    pub auth_key: Option<String>,
    /// 接受对端子网路由。默认关：开了之后对端网段会进入本机路由表。
    #[serde(default)]
    pub accept_routes: bool,
    /// 对外宣告的子网（例如 192.168.10.0/24）。
    #[serde(default)]
    pub advertise_subnets: Vec<String>,
    /// 使用某个节点作为出口。Modifier 只在 up 之后单独生效。
    #[serde(default)]
    pub exit_node: Option<String>,
    /// 把自己宣告成出口节点，让 tailnet 里其它设备可以经这台路由器上网。
    #[serde(default)]
    pub advertise_exit_node: bool,
    /// 接受 Tailscale 下发的 DNS（会覆盖本机 DNS，路由器上默认关）。
    #[serde(default)]
    pub accept_dns: bool,
    /// 允许通过 Tailscale 登录 SSH
    #[serde(default)]
    pub ssh: bool,
    /// 允许 tailnet 中的设备直接访问面板 HTTPS 端口。
    /// 默认开：旧档案没有这个字段时也按开处理，否则升级后远程入口会凭空消失。
    #[serde(default = "default_true")]
    pub panel_access: bool,
}

fn default_true() -> bool {
    true
}

impl Default for TailscaleProfile {
    fn default() -> Self {
        Self {
            auth_key: None,
            accept_routes: false,
            advertise_subnets: Vec::new(),
            exit_node: None,
            advertise_exit_node: false,
            accept_dns: false,
            ssh: false,
            panel_access: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TailscalePlan {
    pub commands: Vec<Command>,
    pub warnings: Vec<String>,
    /// 是否具备「能登录」的最小条件
    pub ready: bool,
}

fn is_cidr(s: &str) -> bool {
    let Some((ip, prefix)) = s.split_once('/') else {
        return false;
    };
    let ok_prefix = prefix.parse::<u8>().map(|p| p <= 128).unwrap_or(false);
    if !ok_prefix {
        return false;
    }
    ip.parse::<std::net::IpAddr>().is_ok()
}

pub fn plan(p: &TailscaleProfile) -> TailscalePlan {
    let mut warnings = vec![];
    let mut commands = vec![];

    let mut args: Vec<String> = vec!["up".into(), "--reset".into()];
    match &p.auth_key {
        Some(k) if !k.trim().is_empty() => {
            args.push(format!("--auth-key={}", k.trim()));
            args.push("--hostname=ostium".into());
        }
        _ => {
            warnings.push("没有填写授权 key，首次启用会输出一个登录链接，需要点开确认。".into());
        }
    }
    args.push(format!("--accept-routes={}", p.accept_routes));
    args.push(format!("--accept-dns={}", p.accept_dns));
    args.push(format!("--ssh={}", p.ssh));
    if p.advertise_exit_node {
        args.push("--advertise-exit-node".into());
    }

    let mut valid_subnets = vec![];
    for s in &p.advertise_subnets {
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        if is_cidr(s) {
            valid_subnets.push(s.to_string());
        } else {
            warnings.push(format!("子网 `{s}` 不是合法的 CIDR，已跳过。"));
        }
    }
    if !valid_subnets.is_empty() {
        args.push(format!("--advertise-routes={}", valid_subnets.join(",")));
    }

    commands.push(Command {
        program: "tailscale".into(),
        args,
        note: "登录并应用开关。--reset 会先清空上一次的设置，避免残留。".into(),
    });

    if let Some(node) = &p.exit_node {
        let node = node.trim();
        if !node.is_empty() {
            commands.push(Command {
                program: "tailscale".into(),
                args: vec!["set".into(), format!("--exit-node={node}")],
                note: "把整机出口切到该节点；关掉时传 --exit-node=。".into(),
            });
            warnings.push("启用出口节点后，本机所有流量都会绕到该节点，注意带宽与延迟。".into());
        }
    }

    if p.advertise_exit_node {
        warnings.push("已把这台设备宣告为出口节点；还需要在 Tailscale 后台批准，才会出现在其它设备的出口列表里。".into());
    }
    if p.accept_dns {
        warnings.push(
            "已允许 Tailscale 接管 DNS：它会改写系统的解析设置，与 Ostium 的 DNS 策略冲突。".into(),
        );
    }

    TailscalePlan {
        commands,
        ready: p.auth_key.as_ref().map(|k| !k.trim().is_empty()).unwrap_or(false),
        warnings,
    }
}

/// 状态回读命令，webserver 解析 JSON 后取 BackendState / 在线节点数。
pub fn status_command() -> Command {
    Command {
        program: "tailscale".into(),
        args: vec!["status".into(), "--json".into()],
        note: "回读登录状态与节点列表，用于验证闭环。".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_conservative() {
        let p = TailscaleProfile::default();
        assert!(p.panel_access, "panel access is on by default");
        let plan = plan(&p);
        let args = &plan.commands[0].args;
        assert!(args.iter().any(|a| a == "--accept-routes=false"));
        assert!(args.iter().any(|a| a == "--accept-dns=false"));
        assert!(!plan.ready);
    }

    #[test]
    fn legacy_profile_without_panel_access_keeps_remote_entry() {
        let raw = r#"{"accept_routes":false,"accept_dns":false,"ssh":false}"#;
        let p: TailscaleProfile = serde_json::from_str(raw).unwrap();
        assert!(p.panel_access);
    }

    #[test]
    fn invalid_subnet_is_dropped_with_warning() {
        let p = TailscaleProfile {
            auth_key: Some("tskey-auth-x".into()),
            advertise_subnets: vec!["192.168.10.0/24".into(), "not-a-cidr".into()],
            ..Default::default()
        };
        let plan = plan(&p);
        assert!(plan.ready);
        assert_eq!(plan.warnings.len(), 1);
        let args = plan.commands[0].args.join(" ");
        assert!(args.contains("--advertise-routes=192.168.10.0/24"));
    }

    #[test]
    fn exit_node_adds_second_command() {
        let p = TailscaleProfile {
            auth_key: Some("k".into()),
            exit_node: Some("node-a".into()),
            ..Default::default()
        };
        let plan = plan(&p);
        assert_eq!(plan.commands.len(), 2);
        assert_eq!(plan.commands[1].args.join(" "), "set --exit-node=node-a");
    }

    #[test]
    fn advertise_exit_node_lands_in_up_flags() {
        let p = TailscaleProfile { advertise_exit_node: true, ..Default::default() };
        let plan = plan(&p);
        let args = plan.commands[0].args.join(" ");
        assert!(args.contains("--advertise-exit-node"));
    }
}
