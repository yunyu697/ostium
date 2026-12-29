//! 应用的影响面：停用前把「指着这个应用的配置」记快照并置灰，
//! 等应用真正启动成功以后再按快照回放。
//!
//! 为什么需要这一层：应用交给系统的不是一份文件，而是一个**能用的入口**
//! —— 一个本地端口，或者一张网卡。数据面里只要有人指着这个入口，应用一停，
//! 那条链路就是「规则还在、端口没了」：静态 NAT 把外部端口转进一个没人听的
//! 端口，FLOW 把 LAN 流量导到一张已经消失的网卡。用户看到的是「我禁用了应用，
//! 然后局域网出问题了」。
//!
//! 所以停用分两步：先把这些引用置灰（数据面立刻回落到默认路径），再停进程。
//! 重新启用只是「登记」，按定稿不自动运行；真正恢复引用要等到用户手动启动
//! 并且端口确实在听之后——否则又会把流量导回一个没起来的服务。

use std::path::PathBuf;

use landscape_apps::AppId;
use landscape_common::args::LAND_HOME_PATH;
use landscape_common::config_service::static_nat::config4::StaticNatMappingV4Config;
use landscape_common::flow::config::{FlowConfig, FlowTarget};
use landscape_common::service::controller::ConfigStoreController;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::LandscapeApp;

/// 应用对外露出的「入口」。谁引用这些，谁就依赖这台应用活着。
struct Endpoints {
    /// 本机端口（mixed-port / 控制器 / DNS / 守护端口），来自能力清单。
    ports: Vec<u16>,
    /// 应用会创建或接管的网卡
    ifaces: &'static [&'static str],
}

fn endpoints(id: AppId) -> Endpoints {
    // 端口与网卡名只从能力清单取：同一个 9095 再抄一遍就会在换端口时漏改。
    // 这里按「永远可能建」登记网卡名（mihomo 的 TUN 默认关闭、打开后才建），
    // 宁可多算一条引用，也不漏掉硬依赖。
    let m = landscape_apps::manifest::manifest(id);
    Endpoints { ports: m.listen_ports(), ifaces: m.impact_ifaces }
}

/// Docker 的容器网段网桥：FLOW 把 LAN 流量导到它上面时，停 Docker 就断这条流。
const DOCKER_BRIDGE: &str = "docker0";

/// 平台应用（AdGuard Home / Mosquitto / Docker）不在 `AppId` 闭集里，但同样会
/// 被数据面指着：静态 NAT 的 `lan_port` 可以落在它们真在听的端口上，Docker 还会
/// 被 FLOW 当出口网卡用。端口不抄安装器常量，直接取 `ss` 此刻的真监听——
/// Mosquitto 的端口用户能改，抄一份常量就会在改完之后对不上。
fn platform_ifaces(kind: &str) -> &'static [&'static str] {
    match kind {
        "docker" => &[DOCKER_BRIDGE],
        _ => &[],
    }
}

async fn listening_ports(kind: &str) -> Vec<u16> {
    let names = super::connection::process_names(kind);
    let Ok(binds) = crate::system::ports::listen_binds().await else {
        return vec![];
    };
    let mut ports: Vec<u16> = binds
        .iter()
        .filter(|(_, b)| super::connection::owned_by(b.process.as_deref(), names))
        .map(|(port, _)| *port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

async fn endpoints_of(kind: &str) -> Endpoints {
    match AppId::from_key(kind) {
        Some(id) => endpoints(id),
        None => Endpoints {
            ports: listening_ports(kind).await,
            ifaces: platform_ifaces(kind),
        },
    }
}

fn snapshot_path(kind: &str) -> PathBuf {
    LAND_HOME_PATH.join("apps").join(kind).join("impact_snapshot.json")
}

/// 快照里的一条引用。`was_enabled` 记住它停用前的样子，回放时只恢复我们自己动过的那些。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapItem {
    /// flow / dst_ip / static_nat4
    pub source: String,
    /// 配置自身的 id（uuid）
    pub id: String,
    /// 给人看的名字：规则名 / 备注 / 端口对
    pub label: String,
    /// 停用前的 enable
    pub was_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub kind: String,
    pub at: i64,
    pub items: Vec<SnapItem>,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn read_snapshot(kind: &str) -> Option<Snapshot> {
    let raw = std::fs::read_to_string(snapshot_path(kind)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 还有多少条被我们置灰、尚未回放的引用。界面用它提示「启动后自动恢复」。
pub fn pending(kind: &str) -> usize {
    read_snapshot(kind).map(|s| s.items.len()).unwrap_or(0)
}

fn flow_label(f: &FlowConfig) -> String {
    if !f.name.trim().is_empty() {
        return f.name.clone();
    }
    if !f.remark.trim().is_empty() {
        return f.remark.clone();
    }
    format!("FLOW #{}", f.flow_id)
}

fn nat_label(c: &StaticNatMappingV4Config) -> String {
    let ports: Vec<String> =
        c.mapping_pair_ports.iter().map(|p| format!("{}→{}", p.wan_port, p.lan_port)).collect();
    let base = if !c.remark.trim().is_empty() {
        c.remark.clone()
    } else if let Some(n) = c.name.as_deref().filter(|n| !n.trim().is_empty()) {
        n.to_string()
    } else {
        "静态 NAT".to_string()
    };
    if ports.is_empty() { base } else { format!("{base}（{}）", ports.join(", ")) }
}

/// 静态 NAT 是否把外部端口转进应用的端口。
///
/// 只要落在应用的监听端口上就算：这些端口号（7891 / 9095 / 7892 / 41641）
/// 不是系统会随手用到的值，按端口命中足够，也不必去猜应用将来会不会开 allow-lan。
fn nat_hits_app(c: &StaticNatMappingV4Config, ep: &Endpoints) -> bool {
    if c.lan_target.is_none() {
        return false;
    }
    c.mapping_pair_ports.iter().any(|p| ep.ports.contains(&p.lan_port))
}

struct Scan {
    flows: Vec<FlowConfig>,
    dst_ips: Vec<landscape_common::flow::config::WanIpRuleConfig>,
    nat4: Vec<StaticNatMappingV4Config>,
}

impl Scan {
    fn is_empty(&self) -> bool {
        self.flows.is_empty() && self.dst_ips.is_empty() && self.nat4.is_empty()
    }

    fn len(&self) -> usize {
        self.flows.len() + self.dst_ips.len() + self.nat4.len()
    }

    fn to_json(&self) -> serde_json::Value {
        let flows: Vec<_> = self
            .flows
            .iter()
            .map(|f| {
                json!({
                    "source": "flow",
                    "id": f.id,
                    "label": flow_label(f),
                    "flow_id": f.flow_id,
                    "enabled": f.enable,
                })
            })
            .collect();
        let dst_ips: Vec<_> = self
            .dst_ips
            .iter()
            .map(|r| {
                json!({
                    "source": "dst_ip",
                    "id": r.id,
                    "label": if r.remark.trim().is_empty() { format!("目的 IP 规则 #{}", r.index) } else { r.remark.clone() },
                    "flow_id": r.flow_id,
                    "enabled": r.enable,
                })
            })
            .collect();
        let nat4: Vec<_> = self
            .nat4
            .iter()
            .map(|c| {
                json!({
                    "source": "static_nat4",
                    "id": c.id,
                    "label": nat_label(c),
                    "enabled": c.enable,
                })
            })
            .collect();
        json!({ "total": self.len(), "flows": flows, "dst_ips": dst_ips, "static_nat4": nat4 })
    }
}

/// 只读扫描：停用前给界面看「会一起动到哪些设置」。
async fn scan(state: &LandscapeApp, kind: &str) -> Scan {
    let ep = endpoints_of(kind).await;
    let (mut flows, mut dst_ips, mut nat4) = (vec![], vec![], vec![]);

    if let Ok(all) = state.managed.flow_rule_service.list().await {
        for f in all {
            let hit = f.flow_targets.iter().any(|t| match &t.target {
                FlowTarget::Interface { name, .. } => ep.ifaces.iter().any(|i| i == name),
                _ => false,
            });
            if hit {
                flows.push(f);
            }
        }
    }

    // 目的 IP 规则挂在 flow_id 上：被置灰的 FLOW 一旦消失，这些规则就指向不存在的流。
    if !flows.is_empty() {
        let ids: Vec<u32> = flows.iter().map(|f| f.flow_id).collect();
        if let Ok(all) = state.managed.dst_ip_rule_service.list().await {
            for r in all {
                if ids.contains(&r.flow_id) {
                    dst_ips.push(r);
                }
            }
        }
    }

    if let Ok(all) = state.managed.static_nat4_mapping_service.list().await {
        for c in all {
            if nat_hits_app(&c, &ep) {
                nat4.push(c);
            }
        }
    }

    Scan { flows, dst_ips, nat4 }
}

/// 预览：`{"total":0,...}` 说明这个应用目前没有被数据面引用。
///
/// 按 kind 串预览：四个核心应用与三个平台应用走同一条扫描，
/// 只有端口与网卡的取法不同（`endpoints_of`）。不再提供 `AppId` 版本——
/// 两条入口会让「平台应用读不到」这种缺口没人发现。
pub async fn preview_kind(state: &LandscapeApp, kind: &str) -> serde_json::Value {
    let s = scan(state, kind).await;
    let mut v = s.to_json();
    v["pending_restore"] = json!(pending(kind));
    v
}

/// 停用前的一步：扫描 → 落快照 → 逐条置灰。
///
/// 任何一条没置灰成功都如实报出来：宁可界面上多一行「2 条没改成」，
/// 也不要让用户以为数据面已经干净了。
pub async fn quiesce(state: &LandscapeApp, id: AppId) -> serde_json::Value {
    let s = scan(state, id.key()).await;
    if s.is_empty() {
        return json!({ "total": 0, "disabled": 0, "items": [], "failed": [] });
    }

    let mut snap = Snapshot {
        kind: id.key().to_string(),
        at: now_secs(),
        items: Vec::with_capacity(s.len()),
    };
    for f in &s.flows {
        snap.items.push(SnapItem {
            source: "flow".into(),
            id: f.id.to_string(),
            label: flow_label(f),
            was_enabled: f.enable,
        });
    }
    for r in &s.dst_ips {
        snap.items.push(SnapItem {
            source: "dst_ip".into(),
            id: r.id.to_string(),
            label: if r.remark.trim().is_empty() {
                format!("目的 IP 规则 #{}", r.index)
            } else {
                r.remark.clone()
            },
            was_enabled: r.enable,
        });
    }
    for c in &s.nat4 {
        snap.items.push(SnapItem {
            source: "static_nat4".into(),
            id: c.id.to_string(),
            label: nat_label(c),
            was_enabled: c.enable,
        });
    }

    let dir = LAND_HOME_PATH.join("apps").join(id.key());
    let mut note = None;
    if std::fs::create_dir_all(&dir).is_err() {
        note = Some("快照目录建不起来，置灰动作已放弃".to_string());
    } else if let Err(e) =
        std::fs::write(snapshot_path(id.key()), serde_json::to_string(&snap).unwrap_or_default())
    {
        note = Some(format!("快照没写下去，置灰动作已放弃：{e}"));
    }
    if let Some(note) = note {
        // 没有快照就不置灰：置灰了却恢复不回来，比不置灰更糟。
        return json!({ "total": s.len(), "disabled": 0, "items": [], "failed": [], "error": note });
    }

    let mut disabled = 0;
    let mut failed = vec![];
    for f in s.flows {
        if !f.enable {
            continue;
        }
        let mut next = f.clone();
        next.enable = false;
        match state.managed.flow_rule_service.checked_set(next).await {
            Ok(_) => disabled += 1,
            Err(e) => failed.push(
                json!({ "source": "flow", "label": flow_label(&f), "reason": e.to_string() }),
            ),
        }
    }
    for r in s.dst_ips {
        if !r.enable {
            continue;
        }
        let mut next = r.clone();
        next.enable = false;
        match state.managed.dst_ip_rule_service.checked_set(next).await {
            Ok(_) => disabled += 1,
            Err(e) => failed.push(
                json!({ "source": "dst_ip", "label": r.remark.clone(), "reason": e.to_string() }),
            ),
        }
    }
    for c in s.nat4 {
        if !c.enable {
            continue;
        }
        let mut next = c.clone();
        next.enable = false;
        match state.managed.static_nat4_mapping_service.checked_set(next).await {
            Ok(_) => disabled += 1,
            Err(e) => failed.push(
                json!({ "source": "static_nat4", "label": nat_label(&c), "reason": e.to_string() }),
            ),
        }
    }

    json!({
        "total": snap.items.len(),
        "disabled": disabled,
        "items": snap.items,
        "failed": failed,
    })
}

/// 应用真的起来了：按快照把引用放回去。
///
/// 只恢复「我们改成 false、而且现在还是 false」的那些：
/// 用户在停用期间自己动过的配置不覆盖，只报 skip，把决定权留给用户。
pub async fn restore(state: &LandscapeApp, id: AppId) -> serde_json::Value {
    let Some(snap) = read_snapshot(id.key()) else {
        return json!({ "restored": 0, "skipped": 0, "items": [] });
    };

    let mut restored = 0;
    let mut skipped = vec![];
    for item in &snap.items {
        let Ok(uuid) = Uuid::parse_str(&item.id) else {
            skipped.push(json!({ "label": item.label, "reason": "记录损坏" }));
            continue;
        };
        let done = match item.source.as_str() {
            "flow" => match state.managed.flow_rule_service.find_by_id(uuid).await {
                Ok(Some(f)) if f.enable == item.was_enabled => true,
                Ok(Some(mut f)) if !f.enable => {
                    f.enable = item.was_enabled;
                    state.managed.flow_rule_service.checked_set(f).await.is_ok()
                }
                Ok(_) => false,
                Err(_) => false,
            },
            "dst_ip" => match state.managed.dst_ip_rule_service.find_by_id(uuid).await {
                Ok(Some(r)) if r.enable == item.was_enabled => true,
                Ok(Some(mut r)) if !r.enable => {
                    r.enable = item.was_enabled;
                    state.managed.dst_ip_rule_service.checked_set(r).await.is_ok()
                }
                Ok(_) => false,
                Err(_) => false,
            },
            "static_nat4" => match state.managed.static_nat4_mapping_service.find_by_id(uuid).await
            {
                Ok(Some(c)) if c.enable == item.was_enabled => true,
                Ok(Some(mut c)) if !c.enable => {
                    c.enable = item.was_enabled;
                    state.managed.static_nat4_mapping_service.checked_set(c).await.is_ok()
                }
                Ok(_) => false,
                Err(_) => false,
            },
            _ => false,
        };
        if done {
            restored += 1;
        } else {
            skipped.push(
                json!({ "source": item.source, "label": item.label, "reason": "已被改动或已删除" }),
            );
        }
    }

    // 全部处理过就收掉快照；还有跳过的留着，下次启动再试一次。
    if skipped.is_empty() {
        let _ = std::fs::remove_file(snapshot_path(id.key()));
    }
    json!({ "restored": restored, "skipped": skipped.len(), "items": skipped })
}

/// 卸载时清掉快照：应用本体和配置都没了，留着这条记录只会误导下一次判断。
pub fn drop_snapshot(kind: &str) {
    let _ = std::fs::remove_file(snapshot_path(kind));
}

#[cfg(test)]
mod tests {
    use super::*;
    use landscape_common::config_service::static_nat::config::StaticMapPair;
    use landscape_common::config_service::static_nat::config4::{NatRuleOwner, StaticNatV4Target};

    fn nat_with(lan_port: u16, target: Option<StaticNatV4Target>) -> StaticNatMappingV4Config {
        StaticNatMappingV4Config {
            id: Uuid::nil(),
            name: None,
            enable: true,
            remark: String::new(),
            wan_link_id: None,
            wan_iface_name: None,
            mapping_pair_ports: vec![StaticMapPair { wan_port: 10001, lan_port }],
            lan_target: target,
            l4_protocols: vec![6],
            source_cidr: None,
            owner: NatRuleOwner::Manual,
            full_port: false,
            update_at: 0.0,
        }
    }

    #[test]
    fn nat_pointing_at_mixed_port_counts_as_dependency() {
        let ep = endpoints(AppId::Mihomo);
        assert!(nat_hits_app(&nat_with(7891, Some(StaticNatV4Target::Local)), &ep));
    }

    #[test]
    fn nat_to_unrelated_port_is_ignored() {
        let ep = endpoints(AppId::Mihomo);
        assert!(!nat_hits_app(&nat_with(22, Some(StaticNatV4Target::Local)), &ep));
        // 没有目标的一定不命中：那是一条还没配完的规则
        assert!(!nat_hits_app(&nat_with(7891, None), &ep));
    }

    #[test]
    fn tailscale_declares_its_interface() {
        let ep = endpoints(AppId::Tailscale);
        assert!(ep.ifaces.contains(&"tailscale0"));
        // 代理应用只要用户打开 TUN 就可能建出 `<应用>-tun`，按「永远可能建」登记
        assert_eq!(endpoints(AppId::Mihomo).ifaces, &["mihomo-tun"]);
        assert_eq!(endpoints(AppId::SingBox).ifaces, &["singbox-tun"]);
    }

    #[test]
    fn endpoints_follow_capability_manifest() {
        // 影响面登记的是「这个应用真实监听的端口 + 会建的网卡」，现在只有
        // 能力清单一处来源；这条测试防止有人退回手抄端口。
        for id in [AppId::Mihomo, AppId::SingBox, AppId::Tailscale] {
            let m = landscape_apps::manifest::manifest(id);
            let ep = endpoints(id);
            assert_eq!(ep.ports, m.listen_ports(), "{} 的端口清单与 manifest 不一致", id.key());
            assert_eq!(ep.ifaces, m.impact_ifaces, "{} 的网卡清单与 manifest 不一致", id.key());
            assert!(!ep.ports.is_empty(), "{} 至少要登记一个入口端口", id.key());
        }
    }

    /// 平台应用的引用面：端口来自真监听，网卡只有 Docker 的 docker0。
    /// 抄常量会造成「Mosquitto 改端口之后 NAT 命中判错」，所以这里只认事实。
    #[test]
    fn platform_endpoints_only_declare_real_networks() {
        assert_eq!(platform_ifaces("docker"), &["docker0"]);
        assert!(platform_ifaces("adguard").is_empty());
        assert!(platform_ifaces("mosquitto").is_empty());
        // 静态 NAT 落在它真在听的端口上才算依赖
        let ep = Endpoints {
            ports: vec![1883],
            ifaces: platform_ifaces("mosquitto"),
        };
        assert!(nat_hits_app(&nat_with(1883, Some(StaticNatV4Target::Local)), &ep));
        assert!(!nat_hits_app(&nat_with(1884, Some(StaticNatV4Target::Local)), &ep));
        // Docker 没有自己的监听端口：任何端口都不该算它的依赖
        let ep = Endpoints { ports: vec![], ifaces: platform_ifaces("docker") };
        assert!(!nat_hits_app(&nat_with(2375, Some(StaticNatV4Target::Local)), &ep));
    }
    #[test]
    fn snapshot_roundtrip_keeps_previous_state() {
        let snap = Snapshot {
            kind: "mihomo".into(),
            at: 1,
            items: vec![SnapItem {
                source: "static_nat4".into(),
                id: Uuid::nil().to_string(),
                label: "wan 10001 → 7891".into(),
                was_enabled: true,
            }],
        };
        let raw = serde_json::to_string(&snap).unwrap();
        let back: Snapshot = serde_json::from_str(&raw).unwrap();
        assert!(back.items[0].was_enabled);
        assert_eq!(back.items[0].source, "static_nat4");
    }
}
