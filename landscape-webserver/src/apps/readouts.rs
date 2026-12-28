//! 导航树「规则 · 3 组」三行的读数：`GET /api/v1/apps/readouts`。
//!
//! 规则三类条数（直连 / 代理 / 阻断）读**已落盘的生效配置**，零网络、零内核交互，
//! 所以 mihomo 与 sing-box 给的是同一口径、同一套分类。
//!
//! 这里只做「规则」一项。应用行的内存直接取 `GET /apps` 的
//! `resource.memory_bytes`（systemd 的 `MemoryCurrent`，服务跑着才有值）：同一件事
//! 不写两套 —— 再加一个「内核自报内存」的接口，两处数字必然不一样，界面就多一个
//! 「到底看哪个」的判断。
//!
//! 三条硬规则：
//! 1. 读不到就 `null`，不写 `0` ——「0 条规则」与「读不到规则」是两件事；
//! 2. 没有启用的代理内核就整组不出数；
//! 3. 「规则三类」只对代理内核成立，别的应用不编三类出来。
//!
//! 「主出口内核」的选择只在这里做一次（`primary_proxy`）。前端不重复实现一遍帧序位
//! 规则：同一条选择逻辑写两处，必然有一天两处不一致。

use axum::Json;
use landscape_apps::AppId;
use serde_json::{Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;

use super::{ApiResult, app_dir, is_enabled, is_proxy_app, profile_file};

/// 规则三类：直连 / 代理 / 阻断，与左栏「规则 · 3 组」的三行一一对应。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RuleCounts {
    pub direct: usize,
    pub proxy: usize,
    pub block: usize,
}

impl RuleCounts {
    pub fn total(&self) -> usize {
        self.direct + self.proxy + self.block
    }

    /// 按「目标」归类。mihomo 的目标写 `DIRECT` / `REJECT` 大写，sing-box 的 `outbound`
    /// 写 `direct` / `block` 小写、其余是策略组或节点 tag；两侧按同一个归一化判，
    /// 不各写一套小写表。`REJECT-DROP` / `BLOCK` 都算阻断，不能只认 `REJECT`。
    fn add(&mut self, target: &str) {
        let raw = target.trim().trim_matches('"').trim();
        if raw.is_empty() {
            return;
        }
        let upper = raw.to_ascii_uppercase();
        if upper == "DIRECT" || upper == "DIRECT-DROP" {
            self.direct += 1;
        } else if upper.starts_with("REJECT") || upper.starts_with("BLOCK") {
            self.block += 1;
        } else {
            self.proxy += 1;
        }
    }
}

/// mihomo 的生效配置里，规则是 `rules:` 段下一串 `  - TYPE,value,TARGET`。
///
/// 只认这一段：`proxies` / `proxy-groups` / `rule-providers` 段里也有 `- ` 开头的行，
/// 误吃会把节点数、策略组数当成规则数报给界面。
pub fn counts_mihomo_yaml(text: &str) -> RuleCounts {
    let mut out = RuleCounts::default();
    let mut in_rules = false;
    for raw in text.lines() {
        let trimmed = raw.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        let indent = trimmed.len() - trimmed.trim_start().len();
        if indent == 0 {
            // 顶层键换段：`rules:` 进规则段，别的顶层键一律出段。
            in_rules = trimmed.starts_with("rules:");
            continue;
        }
        if !in_rules {
            continue;
        }
        let Some(item) = trimmed.trim_start().strip_prefix('-') else {
            continue;
        };
        let item = item.trim();
        // 尾标 `no-resolve` 位于目标之后，先剥掉再取目标，否则会把尾标当目标。
        let item = item.strip_suffix(",no-resolve").unwrap_or(item);
        if let Some((_, target)) = item.rsplit_once(',') {
            out.add(target);
        }
    }
    out
}

/// sing-box 的生效配置里，规则是 `route.rules[]`，每项用 `outbound` 指目标 tag。
///
/// `action: sniff` / `action: resolve` 这类项**不决定流量去哪**，计进任何一类都会
/// 骗人，一律跳过；`route.final`（兜底）不属于「规则条数」，也跳过。
pub fn counts_singbox_json(text: &str) -> Result<RuleCounts, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("config.json 不是合法 JSON：{e}"))?;
    let mut out = RuleCounts::default();
    let Some(rules) = value.get("route").and_then(|r| r.get("rules")).and_then(|r| r.as_array())
    else {
        return Ok(out);
    };
    for rule in rules {
        if let Some(target) = rule.get("outbound").and_then(|o| o.as_str()) {
            out.add(target);
        }
    }
    Ok(out)
}

/// 主出口内核：按帧的应用序位（mihomo 在前、sing-box 在后）取第一个「有 profile 且启用」的。
///
/// 两个都没启用就是 `None`，左栏规则三行不出数；不拿默认值编一个。
fn primary_proxy() -> Option<AppId> {
    [AppId::Mihomo, AppId::SingBox]
        .into_iter()
        .find(|id| is_enabled(id.key()) && profile_file(id.key()).exists())
}

/// 读指定内核落盘配置里的规则三类。文件读不出来就是 `None`（整组不出数）。
fn rules_of(id: AppId) -> Option<Value> {
    if !is_proxy_app(id) {
        return None;
    }
    let file = if id == AppId::SingBox { "config.json" } else { "config.yaml" };
    let text = std::fs::read_to_string(app_dir(id.key()).join(file)).ok()?;
    let counts = if id == AppId::SingBox {
        counts_singbox_json(&text).ok()?
    } else {
        counts_mihomo_yaml(&text)
    };
    Some(json!({
        "kind": id.key(),
        "file": file,
        "direct": counts.direct,
        "proxy": counts.proxy,
        "block": counts.block,
        "total": counts.total(),
    }))
}

/// 左栏「规则 · 3 组」三行的唯一取数口：主出口内核的规则三类。
///
/// 选择内核这件事放在后端：前端只拿 `kind` 显示来源，不自己按应用序挑一遍。
#[utoipa::path(
    get,
    path = "/readouts",
    tag = "Apps",
    operation_id = "get_apps_readouts",
    responses((status = 200, description = "Success"))
)]
pub async fn apps_readouts() -> ApiResult {
    Ok(Json(json!({ "rules": primary_proxy().and_then(rules_of) })))
}

pub fn get_apps_readouts_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new().routes(routes!(apps_readouts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_mihomo_rules_by_target() {
        let text = "rules:\n  - DOMAIN-SUFFIX,a.example,DIRECT\n  - GEOIP,CN,DIRECT\n  - GEOSITE,ads,REJECT\n  - DOMAIN,b.example,LAND-PROXY\n  - MATCH,LAND-PROXY\n";
        let c = counts_mihomo_yaml(text);
        assert_eq!(c.direct, 2);
        assert_eq!(c.block, 1);
        assert_eq!(c.proxy, 2);
        assert_eq!(c.total(), 5);
    }

    #[test]
    fn ignores_other_yaml_sections() {
        // `proxies` / `proxy-groups` 段里也是 `- ` 开头，误吃会把节点算成规则。
        let text = "proxies:\n  - name: node-a\n    type: ss\nproxy-groups:\n  - name: LAND-PROXY\nrules:\n  - DOMAIN-SUFFIX,x.example,RANDOM-GROUP\n";
        let c = counts_mihomo_yaml(text);
        assert_eq!(c.proxy, 1);
        assert_eq!(c.total(), 1);
    }

    #[test]
    fn handles_no_resolve_tail() {
        let text = "rules:\n  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n";
        assert_eq!(counts_mihomo_yaml(text).direct, 1);
    }

    #[test]
    fn counts_singbox_rules_and_skips_action_only() {
        let text = r#"{"route":{"rules":[
            {"inbound":["land-dns"],"outbound":"direct"},
            {"domain_suffix":["a.example"],"outbound":"LAND-PROXY"},
            {"ip_cidr":["1.2.3.4/32"],"outbound":"block"},
            {"action":"sniff"}
        ],"final":"LAND-PROXY"}}"#;
        let c = counts_singbox_json(text).unwrap();
        assert_eq!(c.direct, 1);
        assert_eq!(c.proxy, 1);
        assert_eq!(c.block, 1);
        // `route.final` 是兜底，不是一条规则，不进计数。
        assert_eq!(c.total(), 3);
    }

    #[test]
    fn empty_configs_count_zero_and_bad_json_errors() {
        assert_eq!(counts_mihomo_yaml("").total(), 0);
        assert_eq!(counts_singbox_json("{}").unwrap().total(), 0);
        assert!(counts_singbox_json("not json").is_err());
    }
}
