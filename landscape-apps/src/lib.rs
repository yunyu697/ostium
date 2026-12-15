//! Ostium 应用层：把 mihomo / sing-box / Tailscale 这类「出口进程」变成
//! 用户只需要做一个决定就能用的东西。
//!
//! 设计约定（与界面的三层一一对应）：
//! - `spec`：每个应用的「基本能用 / 好用 / 定制化」三张表；
//! - `model`：用户的选择，保存成 profile.json；
//! - `compile` / `singbox` / `tailscale`：把选择编译成应用能读的配置或命令；
//! - `rule`：规则的中立表示，让不同应用共享同一份预设内容。
//!
//! 这一层不碰系统网络：TUN、DNS 劫持、默认路由、防火墙都不在这里，
//! 由 Ostium 的数据面负责。

pub mod compile;
pub mod import;
pub mod link;
pub mod manifest;
pub mod model;
pub mod presets;
pub mod rule;
pub mod runtime;
pub mod singbox;
pub mod spec;
pub mod tailscale;
pub mod zerotier;

pub use compile::{CompileOutput, PreviewSummary, compile_mihomo, preview};
pub use model::*;
pub use presets::{FixDef, RuleSetDef, SceneDef, fixes, rule_sets, scenes};
pub use runtime::{
    Archive, RuntimeSpec, probe_defs, spec as runtime_spec, unit_file, unit_file_with_args,
};
pub use singbox::{SingBoxOutput, compile_singbox};
pub use spec::{AppId, AppSpec};
pub use tailscale::{TailscalePlan, TailscaleProfile, plan as tailscale_plan};
pub use zerotier::{ZerotierPlan, ZerotierProfile, plan as zerotier_plan};

/// 各应用在配置目录下的位置（相对 `/root/.ostium/apps`）。
pub fn app_dir(kind: &str) -> String {
    format!("/root/.ostium/apps/{kind}")
}

pub fn profile_path(kind: &str) -> String {
    format!("{}/profile.json", app_dir(kind))
}

pub fn config_path(kind: &str) -> String {
    format!("{}/config.yaml", app_dir(kind))
}
