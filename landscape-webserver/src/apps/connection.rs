//! 应用「接线概览」的两侧事实：入口（谁在听）与出口（从哪出）。
//!
//! 这里只回答事实，不做判断：
//! - 入口来自 `ss -H -lntup` 的真实监听，按进程名归属，不按配置里的端口猜；
//! - 出口来自 `app_wiring` 行加 `/sys/class/net/<iface>` 的真实状态。
//!
//! 判据（对外暴露、对全网监听的告警）放在前端纯函数里，便于单测；后端不拼文案。

use std::path::Path;

use axum::Json;
use landscape_apps::AppId;
use landscape_database::app_wiring::entity::{Column as WiringColumn, Entity as WiringEntity};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::{Value, json};

use super::wiring;
use crate::system::ports;

/// `ss` 里该应用的进程名。`comm` 最多 15 字节，比较时按端口模块同一口径截断。
fn process_names(id: AppId) -> &'static [&'static str] {
    match id {
        AppId::Mihomo => &["mihomo"],
        AppId::SingBox => &["sing-box"],
        AppId::Tailscale => &["tailscaled"],
        AppId::Zerotier => &["zerotier-one"],
    }
}

fn comm_matches(actual: &str, expected: &str) -> bool {
    actual == expected || (expected.len() > 15 && actual == &expected[..15])
}

/// `ss` 的 process 列可能写成 `a / b`（SO_REUSEPORT 多个同名进程）。
fn owned_by(process: Option<&str>, expected: &[&str]) -> bool {
    process.is_some_and(|p| {
        p.split(" / ").any(|name| expected.iter().any(|want| comm_matches(name, want)))
    })
}

/// 绑定面：`loopback`（只给本机）/ `all`（对全网）/ `ip`（绑在某块网卡上）。
///
/// `*`、`0.0.0.0`、`::` 都算对全网开放——这正是「本该只听本机却听全卡」要被看见的原因。
fn bind_scope(addr: &str) -> &'static str {
    let host = addr.rsplit_once(':').map(|(h, _)| h).unwrap_or(addr);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || host == "*" || host == "0.0.0.0" || host == "::" {
        "all"
    } else if host == "::1" || host == "localhost" || host.starts_with("127.") {
        "loopback"
    } else {
        "ip"
    }
}

fn entry_json(id: AppId, binds: &[(u16, ports::PortBind)]) -> Value {
    let want = process_names(id);
    let mut items: Vec<Value> = binds
        .iter()
        .filter(|(_, b)| owned_by(b.process.as_deref(), want))
        .map(|(port, b)| {
            json!({
                "port": port,
                "proto": b.proto,
                "addr": b.addr,
                "scope": bind_scope(&b.addr),
            })
        })
        .collect();
    // 同一端口可能同时有 tcp/udp 两条，按端口排序让卡片上稳定。
    items.sort_by_key(|v| {
        (v["port"].as_u64().unwrap_or(0), v["proto"].as_str().unwrap_or("").to_string())
    });
    items.dedup();
    json!({ "items": items, "probe": "ss" })
}

fn read_sys(iface: &str, leaf: &str) -> Option<String> {
    std::fs::read_to_string(Path::new("/sys/class/net").join(iface).join(leaf))
        .ok()
        .map(|s| s.trim().to_string())
}

/// 读应用 profile 里的 TUN 开关；读不到或该应用没有这个字段时返回 `None`。
///
/// 有这个字段才能区分「网卡没被创建」的两种原因：应用自己没开 TUN（设计如此），
/// 还是开了 TUN 但内核没建起来（真缺陷）。前者不该按故障报警。
fn tun_flag(id: AppId) -> Option<bool> {
    let text = std::fs::read_to_string(super::app_dir(id.key()).join("profile.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.get("tun_enabled").and_then(Value::as_bool)
}

fn egress_json(row: Option<&Value>, tun: Option<bool>) -> Value {
    let Some(row) = row else {
        return json!({ "supported": false });
    };
    let iface = row["iface_name"].as_str().unwrap_or_default().to_string();
    let present = !iface.is_empty() && Path::new("/sys/class/net").join(&iface).exists();
    let operstate = present.then(|| read_sys(&iface, "operstate")).flatten();
    let carrier =
        present.then(|| read_sys(&iface, "carrier")).flatten().and_then(|v| match v.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        });
    // 网卡不在且应用明确关着 TUN：是「没打算建」，不是「建失败」。
    let state = if !present && tun == Some(false) {
        Value::String("disabled".into())
    } else {
        row["state"].clone()
    };
    json!({
        "supported": true,
        "iface": iface,
        "link_id": row["link_id"].clone(),
        "state": state,
        "tun_enabled": tun,
        "iface_present": present,
        "operstate": operstate,
        "carrier": carrier,
    })
}

async fn egress_of(id: AppId) -> Value {
    let Some(db) = wiring::db() else {
        return json!({ "supported": false, "error": "wiring_store_unavailable" });
    };
    let row = WiringEntity::find()
        .filter(WiringColumn::AppId.eq(id.key()))
        .one(&db)
        .await
        .ok()
        .flatten()
        .and_then(|m| serde_json::to_value(m).ok());
    egress_json(row.as_ref(), tun_flag(id))
}

/// 只读快照：入口监听 + 出口接线。读不到就说读不到，不补空值。
pub async fn snapshot(id: AppId) -> Value {
    let entry = match ports::listen_binds().await {
        Ok(binds) => entry_json(id, &binds),
        Err(e) => json!({ "items": [], "probe": "unavailable", "error": e.to_string() }),
    };
    json!({
        "kind": id.key(),
        "entry": entry,
        "egress": egress_of(id).await,
    })
}

pub async fn handler(kind: String) -> Result<Json<Value>, (axum::http::StatusCode, String)> {
    let id = super::resolve(&kind)?;
    Ok(Json(snapshot(id).await))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_binds_count_as_all_interfaces() {
        assert_eq!(bind_scope("0.0.0.0:9090"), "all");
        assert_eq!(bind_scope("*:7890"), "all");
        assert_eq!(bind_scope("[::]:53"), "all");
        assert_eq!(bind_scope("[::1]:9090"), "loopback");
        assert_eq!(bind_scope("127.0.0.1:9090"), "loopback");
        assert_eq!(bind_scope("192.168.5.1:80"), "ip");
    }

    #[test]
    fn process_owner_accepts_truncated_comm_and_multi_owner() {
        assert!(owned_by(Some("mihomo"), &["mihomo"]));
        // ZeroTier 的进程名没被截断，但截断口径仍要成立：拿一个长名验证。
        assert!(owned_by(Some("ostium-webserve"), &["ostium-webserver"]));
        assert!(owned_by(Some("tailscaled / tailscaled"), &["tailscaled"]));
        assert!(!owned_by(Some("nginx"), &["mihomo"]));
        assert!(!owned_by(None, &["mihomo"]));
    }

    #[test]
    fn entry_keeps_only_own_process_and_hides_foreign_listener() {
        let binds = vec![
            (
                9090,
                ports::PortBind {
                    proto: "tcp".into(),
                    addr: "127.0.0.1:9090".into(),
                    process: Some("mihomo".into()),
                    pid: Some(10),
                },
            ),
            (
                9090,
                ports::PortBind {
                    proto: "tcp".into(),
                    addr: "0.0.0.0:9090".into(),
                    process: Some("nginx".into()),
                    pid: Some(11),
                },
            ),
        ];
        let v = entry_json(AppId::Mihomo, &binds);
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["scope"], "loopback");
    }

    #[test]
    fn egress_without_wiring_row_is_not_supported() {
        let v = egress_json(None, None);
        assert_eq!(v["supported"], false);
        assert!(v.get("iface").is_none());
    }

    #[test]
    fn egress_reads_iface_state_and_missing_iface_is_explicit() {
        let row = json!({
            "iface_name": "definitely-not-an-iface",
            "link_id": "00000000-0000-0000-0000-000000000000",
            "state": "active",
        });
        let v = egress_json(Some(&row), None);
        assert_eq!(v["supported"], true);
        assert_eq!(v["iface_present"], false);
        assert!(v["operstate"].is_null());
        assert!(v["carrier"].is_null());
        assert_eq!(v["state"], "active");
        assert!(v["tun_enabled"].is_null());

        let lo = json!({ "iface_name": "lo", "link_id": "x", "state": "active" });
        let v = egress_json(Some(&lo), None);
        assert_eq!(v["iface_present"], true);
        assert_eq!(v["operstate"], "unknown");
    }

    /// 网卡不在 + 应用自己关着 TUN：是「没打算建」，不能再报成网卡丢了。
    #[test]
    fn missing_iface_with_tun_disabled_is_disabled_not_broken() {
        let row = json!({ "iface_name": "singbox-tun", "link_id": "x", "state": "active" });
        let v = egress_json(Some(&row), Some(false));
        assert_eq!(v["iface_present"], false);
        assert_eq!(v["state"], "disabled");
        assert_eq!(v["tun_enabled"], false);

        // TUN 开着但网卡不存在：保持原状态，交给前端判「网卡不在」。
        let v = egress_json(Some(&row), Some(true));
        assert_eq!(v["state"], "active");
        assert_eq!(v["tun_enabled"], true);

        // 读不到 profile（老版本/无该字段）时不做推断。
        let v = egress_json(Some(&row), None);
        assert_eq!(v["state"], "active");
    }
}
