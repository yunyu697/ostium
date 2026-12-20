//! 端口占用检查：在安装任何会监听端口的服务之前，先回答“这个端口现在是谁的”。
//!
//! 数据来源是 `ss -lntup`，它是 iproute2 的标准工具，220 与常见 Debian 都有。
//! 不读 `/proc/net/*` 自己拼 inode 映射：那套要 root、要处理 socket inode，
//! 还会在容器/网络命名空间里给出半套答案。这里只关心主机上真实在听的进程。

use std::{collections::HashSet, process::Stdio};

use axum::extract::Query;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use utoipa::ToSchema;

use crate::api::LandscapeApiResp;
use crate::error::{LandscapeApiError, LandscapeApiResult};

/// 默认检查的端口：Ostium 自己、DNS、常见服务与两个组网应用。
pub const DEFAULT_PORTS: &[u16] = &[53, 80, 443, 1883, 8123, 3000, 8086, 9993, 41641];

#[derive(Debug, Default, Deserialize)]
pub struct PortQuery {
    /// 逗号分隔；缺省用 `DEFAULT_PORTS`。
    pub ports: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PortBind {
    pub proto: String,
    pub addr: String,
    pub process: Option<String>,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PortCheckItem {
    pub port: u16,
    /// 预留用途；空表示没有登记。
    pub reserved: Option<String>,
    /// 期望的进程名；空表示“谁占着都行，只做展示”。
    pub expected: Option<String>,
    /// free / used / conflict
    pub state: String,
    pub binds: Vec<PortBind>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PortCheckResp {
    pub checked: Vec<u16>,
    pub items: Vec<PortCheckItem>,
}

/// `/system/ports`：只读，不写任何配置。
#[utoipa::path(
    get,
    path = "/ports",
    tag = "System Config",
    operation_id = "get_port_owners",
    params(("ports" = Option<String>, Query, description = "逗号分隔端口，缺省 53,80,443,1883,8123,3000,8086,9993,41641")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<PortCheckResp>)))
)]
pub async fn get_port_owners(Query(q): Query<PortQuery>) -> LandscapeApiResult<PortCheckResp> {
    let ports = parse_ports(q.ports.as_deref());
    let raw = read_ss().await?;
    LandscapeApiResp::success(check_ports(&ports, &raw))
}

async fn read_ss() -> Result<String, LandscapeApiError> {
    let out = Command::new("ss").args(["-H", "-lntup"]).stdin(Stdio::null()).output().await;
    match out {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => Err(LandscapeApiError::PortProbe(
            "无法读取端口占用：系统缺少 `ss`（iproute2）或权限不足".to_string(),
        )),
    }
}

/// 全量监听快照：给应用「接线概览」按进程筛用。
///
/// 与 `/system/ports` 共用同一个 `ss -H -lntup` 读数口径，不另起一套解析，
/// 免得端口表说「在听」、接线概览说「没听」。
pub(crate) async fn listen_binds() -> Result<Vec<(u16, PortBind)>, LandscapeApiError> {
    let raw = read_ss().await?;
    Ok(raw.lines().filter_map(parse_ss_line).collect())
}

fn parse_ports(raw: Option<&str>) -> Vec<u16> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in raw.unwrap_or("").split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(n) = p.parse::<u16>()
            && n > 0
            && seen.insert(n)
        {
            out.push(n);
        }
    }
    if out.is_empty() {
        out.extend_from_slice(DEFAULT_PORTS);
    }
    out
}

/// 把 `ss` 的一行拆成端口 + 协议 + 地址 + 进程；解析不了的行走 `None`。
pub(crate) fn parse_ss_line(line: &str) -> Option<(u16, PortBind)> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 6 {
        return None;
    }
    let proto = cols[0].to_ascii_lowercase();
    if proto != "tcp" && proto != "udp" {
        return None;
    }
    // ss -H 的列：Netid State Recv-Q Send-Q Local Peer [users:...]
    let local = cols[4];
    let port = local.rsplit(':').next()?.parse::<u16>().ok()?;
    let (process, pid) = parse_users(&cols[5..].join(" "));
    Some((port, PortBind { proto, addr: local.to_string(), process, pid }))
}

/// `users:(("sshd",pid=123,fd=4),("nginx",pid=456,fd=6))` → 名称与 pid。
/// 同端口 SO_REUSEPORT 会有多项，名称用 ` / ` 连接，pid 取第一项。
fn parse_users(raw: &str) -> (Option<String>, Option<u32>) {
    let mut names = Vec::new();
    let mut pid = None;
    let mut rest = raw;
    while let Some(pos) = rest.find("(\"") {
        let after = &rest[pos + 2..];
        let Some(end) = after.find('"') else { break };
        let name = &after[..end];
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
        if pid.is_none()
            && let Some(p) = after[end..].split("pid=").nth(1)
        {
            pid = p.split(|c: char| !c.is_ascii_digit()).next().and_then(|s| s.parse::<u32>().ok());
        }
        rest = &after[end + 1..];
    }
    (if names.is_empty() { None } else { Some(names.join(" / ")) }, pid)
}

/// `/proc` 的 `comm` 最多 15 字节，`ostium-webserver` 会被 `ss` 截成
/// `ostium-webserve`。期望值按全名写，匹配时接受这个截断形态。
fn process_matches(actual: &str, expected: &str) -> bool {
    actual == expected || (expected.len() > 15 && actual == &expected[..15])
}

fn reservation(port: u16) -> (Option<&'static str>, Option<&'static str>) {
    match port {
        53 => (Some("DNS 解析"), Some("ostium-webserver")),
        80 | 443 => (Some("Ostium 面板"), Some("ostium-webserver")),
        1883 => (Some("MQTT"), None),
        8123 => (Some("Home Assistant"), None),
        3000 => (Some("Grafana"), None),
        8086 => (Some("InfluxDB"), None),
        9993 => (Some("ZeroTier 控制"), Some("zerotier-one")),
        9994 => (Some("ZeroTier 面板"), Some("zerotier-one")),
        41641 => (Some("Tailscale"), Some("tailscaled")),
        _ => (None, None),
    }
}

fn check_ports(ports: &[u16], raw: &str) -> PortCheckResp {
    let binds: Vec<(u16, PortBind)> = raw.lines().filter_map(parse_ss_line).collect();
    let mut items = Vec::with_capacity(ports.len());
    for &port in ports {
        let (reserved, expected) = reservation(port);
        let mut own: Vec<PortBind> =
            binds.iter().filter(|(p, _)| *p == port).map(|(_, b)| b.clone()).collect();
        // `ss` 可能把同一进程的同一地址列多次（SO_REUSEPORT / 双栈），
        // 端口表只需要“谁在听”，按四元组去重后再展示。
        let mut seen = HashSet::new();
        own.retain(|b| seen.insert((b.proto.clone(), b.addr.clone(), b.process.clone(), b.pid)));
        own.sort_by(|a, b| {
            (a.proto.as_str(), a.addr.as_str()).cmp(&(b.proto.as_str(), b.addr.as_str()))
        });
        let state = if own.is_empty() {
            "free"
        } else if let Some(want) = expected {
            let hit = own.iter().any(|b| {
                b.process
                    .as_deref()
                    .is_some_and(|p| p.split(" / ").any(|n| process_matches(n, want)))
            });
            if hit { "used" } else { "conflict" }
        } else {
            "used"
        };
        items.push(PortCheckItem {
            port,
            reserved: reserved.map(str::to_string),
            expected: expected.map(str::to_string),
            state: state.to_string(),
            binds: own,
        });
    }
    PortCheckResp { checked: ports.to_vec(), items }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tcp_and_udp_binds() {
        let raw = "tcp LISTEN 0 4096 0.0.0.0:80 0.0.0.0:* users:((\"ostium-webserver\",pid=1234,fd=6))\n\
                   udp UNCONN 0 0 0.0.0.0:53 0.0.0.0:* users:((\"ostium-webserver\",pid=1234,fd=7))\n";
        let r = check_ports(&[53, 80], raw);
        assert_eq!(r.items.len(), 2);
        assert_eq!(r.items[0].state, "used");
        assert_eq!(r.items[1].state, "used");
        assert_eq!(r.items[1].binds[0].process.as_deref(), Some("ostium-webserver"));
        assert_eq!(r.items[1].binds[0].pid, Some(1234));
    }

    #[test]
    fn accepts_truncated_comm_for_ostium() {
        let raw = "tcp LISTEN 0 4096 *:80 *:* users:((\"ostium-webserve\",pid=77,fd=6))\n";
        let r = check_ports(&[80], raw);
        assert_eq!(r.items[0].state, "used");
    }

    #[test]
    fn dedups_same_listener() {
        let raw = "udp UNCONN 0 0 0.0.0.0:41641 0.0.0.0:* users:((\"tailscaled\",pid=5,fd=7))\n\
                   udp UNCONN 0 0 0.0.0.0:41641 0.0.0.0:* users:((\"tailscaled\",pid=5,fd=7))\n";
        let r = check_ports(&[41641], raw);
        assert_eq!(r.items[0].binds.len(), 1);
    }

    #[test]
    fn marks_unexpected_owner_as_conflict() {
        let raw = "tcp LISTEN 0 4096 0.0.0.0:80 0.0.0.0:* users:((\"nginx\",pid=99,fd=6))\n";
        let r = check_ports(&[80], raw);
        assert_eq!(r.items[0].state, "conflict");
        assert_eq!(r.items[0].expected.as_deref(), Some("ostium-webserver"));
    }

    #[test]
    fn free_port_has_no_binds() {
        let r = check_ports(&[8086], "");
        assert_eq!(r.items[0].state, "free");
        assert!(r.items[0].binds.is_empty());
    }

    #[test]
    fn parses_ports_ignores_bad_values_and_dedups() {
        assert_eq!(parse_ports(Some("80, 443,80,abc,0")), vec![80, 443]);
        assert_eq!(parse_ports(None), DEFAULT_PORTS.to_vec());
    }
}
