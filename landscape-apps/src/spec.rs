//! 应用规格（AppSpec）：把「基本能用 → 好用 → 定制化」落成一份每个应用都要
//! 填的表。新增应用（比如 AdGuard Home）只需要写一份 spec + 一个编译器，
//! 界面外壳、状态机、验证闭环都不需要改。
//!
//! 三条硬约定：
//! 1. `minimal` 允许为空——某些应用的「必填」是做一个决定（是否接管 DNS），
//!    不是一个输入框。
//! 2. `probes` 必须有——「能不能用」必须能被自动验证，否则用户只能自己猜。
//! 3. 应用可以只实现两层，不为了对称硬塞场景或槽位。

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppId {
    Mihomo,
    SingBox,
    Tailscale,
    Zerotier,
}

impl AppId {
    pub fn key(self) -> &'static str {
        match self {
            AppId::Mihomo => "mihomo",
            AppId::SingBox => "sing-box",
            AppId::Tailscale => "tailscale",
            AppId::Zerotier => "zerotier",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        match k {
            "mihomo" => Some(AppId::Mihomo),
            "sing-box" => Some(AppId::SingBox),
            "tailscale" => Some(AppId::Tailscale),
            "zerotier" => Some(AppId::Zerotier),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Secret,
    Textarea,
    Switch,
}

#[derive(Debug, Clone, Serialize)]
pub struct MinimalField {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub help: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SceneSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SlotSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProbeSpec {
    pub key: &'static str,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSpec {
    pub id: AppId,
    pub name: &'static str,
    pub summary: &'static str,
    pub minimal: Vec<MinimalField>,
    pub scenes: Vec<SceneSpec>,
    pub slots: Vec<SlotSpec>,
    pub probes: Vec<ProbeSpec>,
}

/// 清单声明的混合端口；清单写错时回 0，让展示层显式暴露「没配端口」而不是悄悄用旧数字。
fn mixed_port_of(id: AppId) -> u16 {
    crate::manifest::manifest(id).mixed_port.unwrap_or(0)
}

pub fn spec(id: AppId) -> AppSpec {
    match id {
        // 端口从能力清单取：规格里那一行「出口可用（127.0.0.1:port）」是界面上
        // 唯一展示端口的地方，写死一份就会和探针实际连的口对不上（DT-536）。
        AppId::Mihomo => proxy_spec(id, mixed_port_of(id)),
        AppId::SingBox => proxy_spec(id, mixed_port_of(id)),
        AppId::Tailscale => AppSpec {
            id,
            name: crate::manifest::manifest(id).display_name,
            summary: "把设备连成一张私有网，不需要公网 IP，也不需要配端口映射。",
            // Tailscale 的「必填」只有一个决定：怎么登录
            minimal: vec![
                MinimalField {
                    key: "auth_key",
                    label: "授权 Key",
                    kind: FieldKind::Secret,
                    required: false,
                    help: "留空会在首次启用时给一个登录链接，点开确认即可。",
                },
                MinimalField {
                    key: "accept_routes",
                    label: "接受对端子网路由",
                    kind: FieldKind::Switch,
                    required: false,
                    help: "开启后对端网段会进入本机路由表，可能与现有局域网冲突。",
                },
            ],
            // 没有分流场景：它的「档位」是组网模式
            scenes: vec![
                SceneSpec {
                    id: "private_access",
                    name: "只访问自己的设备",
                    desc: "不改变本机任何路由，只是让别的设备能连进来。",
                },
                SceneSpec {
                    id: "share_lan",
                    name: "把局域网共享出去",
                    desc: "把指定网段宣告到 Tailscale 网内，出门也能访问家里设备。",
                },
                SceneSpec {
                    id: "use_exit",
                    name: "通过它上网",
                    desc: "本机出口切到某个节点，所有流量绕行，注意带宽。",
                },
            ],
            slots: vec![SlotSpec {
                key: "network",
                label: "网络参数",
                desc: "宣告子网、出口节点、SSH 登录。",
            }],
            probes: vec![
                ProbeSpec { key: "login", label: "是否已登录".into() },
                ProbeSpec { key: "peers", label: "在线设备数".into() },
                ProbeSpec {
                    key: "ping", label: "能否连通一个对端".into()
                },
            ],
        },
        AppId::Zerotier => AppSpec {
            id,
            name: crate::manifest::manifest(id).display_name,
            summary: "把设备连成一张虚拟二层网络，跨公网也能像在同一根交换机上。",
            minimal: vec![MinimalField {
                key: "networks",
                label: "网络 ID",
                kind: FieldKind::Textarea,
                required: false,
                help: "一行一个 16 位十六进制网络 ID；留空可先启动守护进程，稍后再加入。",
            }],
            scenes: vec![
                SceneSpec {
                    id: "private_access",
                    name: "只访问这个网络",
                    desc: "只下发私网地址与路由，不改变本机默认出口。",
                },
                SceneSpec {
                    id: "allow_global",
                    name: "使用公网地址",
                    desc: "允许下发公网地址/路由（通常是 IPv6），适合同一私有网络的定向访问。",
                },
                SceneSpec {
                    id: "allow_default",
                    name: "通过它上网",
                    desc: "允许改写默认路由，所有流量绕行；注意带宽与回路风险。",
                },
            ],
            slots: vec![SlotSpec {
                key: "network",
                label: "网络与端口",
                desc: "网络列表、本地控制端口、DNS 与默认路由开关。",
            }],
            probes: vec![
                ProbeSpec { key: "daemon", label: "守护进程在跑".into() },
                ProbeSpec {
                    key: "online",
                    label: "是否连上 ZeroTier 根节点".into(),
                },
                ProbeSpec {
                    key: "networks", label: "已加入的网络".into()
                },
            ],
        },
    }
}

fn proxy_spec(id: AppId, port: u16) -> AppSpec {
    AppSpec {
        id,
        // 应用名也从清单取：`name` 曾经在 spec 里各写一份，和清单 `display_name`
        // 改一处忘一处就会出现「列表叫 X、清单叫 Y」（DT-553 同族）。
        name: crate::manifest::manifest(id).display_name,
        summary: "接管需要走代理的流量。Ostium 负责把流量送进来，你只需要给它一个出口。",
        minimal: vec![MinimalField {
            key: "subscription",
            label: "订阅链接或节点",
            kind: FieldKind::Textarea,
            required: true,
            help: "一行一个：订阅链接，或 ss / trojan / vless / hysteria2 节点链接。",
        }],
        scenes: crate::presets::scenes()
            .into_iter()
            .map(|s| SceneSpec {
                id: scene_key(s.id),
                name: s.name_zh,
                desc: s.desc_zh,
            })
            .collect(),
        slots: vec![
            SlotSpec {
                key: "modules",
                label: "规则集",
                desc: "勾选即可启用，默认目标可以改。",
            },
            SlotSpec {
                key: "import",
                label: "导入配置",
                desc: "上传自有配置，系统级设置会被自动覆写并逐条告知。",
            },
            SlotSpec {
                key: "fixes",
                label: "问题修复",
                desc: "选了症状就自动补规则，不需要懂规则怎么写。",
            },
            SlotSpec {
                key: "custom",
                label: "自定义规则",
                desc: "命名保存，勾选启停。",
            },
        ],
        probes: vec![
            ProbeSpec {
                key: "egress",
                label: format!("出口可用（127.0.0.1:{port}）"),
            },
            ProbeSpec { key: "location", label: "出口位置".into() },
            ProbeSpec {
                key: "split_cn", label: "国内域名直连".into()
            },
            ProbeSpec {
                key: "split_global",
                label: "境外域名走代理".into(),
            },
        ],
    }
}

fn scene_key(id: crate::model::SceneId) -> &'static str {
    use crate::model::SceneId::*;
    match id {
        Smart => "smart",
        Global => "global",
        Direct => "direct",
        Media => "media",
        Ai => "ai",
        Gaming => "gaming",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_has_probes() {
        for id in [AppId::Mihomo, AppId::SingBox, AppId::Tailscale, AppId::Zerotier] {
            assert!(!spec(id).probes.is_empty(), "{:?} 缺少验证闭环", id);
        }
    }

    #[test]
    fn tailscale_has_no_rule_slots() {
        let s = spec(AppId::Tailscale);
        assert!(s.slots.iter().all(|x| x.key != "modules"));
        assert!(s.slots.iter().all(|x| x.key != "custom"));
    }

    #[test]
    fn proxy_apps_share_scene_catalog() {
        let m = spec(AppId::Mihomo);
        let s = spec(AppId::SingBox);
        assert_eq!(m.scenes.len(), s.scenes.len());
        assert_eq!(m.scenes.len(), 6);
    }

    /// 界面显示的应用名必须就是清单里的 `display_name`，不能另抄一份。
    #[test]
    fn app_names_come_from_the_manifest() {
        for id in [AppId::Mihomo, AppId::SingBox, AppId::Tailscale, AppId::Zerotier] {
            assert_eq!(
                spec(id).name,
                crate::manifest::manifest(id).display_name,
                "{id:?} 的显示名与清单不一致"
            );
        }
    }

    /// 界面唯一展示端口的那行文案必须来自清单，不能另抄一份。
    #[test]
    fn probe_label_shows_the_manifest_port() {
        for id in [AppId::Mihomo, AppId::SingBox] {
            let port = crate::manifest::manifest(id).mixed_port.unwrap();
            let s = spec(id);
            let label = &s.probes[0].label;
            assert!(
                label.contains(&format!("127.0.0.1:{port}")),
                "{:?} 的出口探针文案 {label} 没带清单端口 {port}",
                id
            );
        }
    }
}
