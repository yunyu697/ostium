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
use axum::http::StatusCode;
use landscape_apps::AppId;
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::ApiQuery;

use super::{ApiResult, app_dir, is_enabled, is_proxy_app, profile_file};

/// 规则三类：直连 / 代理 / 阻断，与左栏「规则 · 3 组」的三行一一对应。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RuleCounts {
    pub direct: usize,
    pub proxy: usize,
    pub block: usize,
}

/// 一条规则的归类。左栏三行、规则页的三枚 chip、接口的 `scope` 参数都用这一个枚举，
/// 不各写一套字符串表。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleScope {
    Direct,
    Proxy,
    Block,
}

impl RuleScope {
    pub fn key(self) -> &'static str {
        match self {
            RuleScope::Direct => "direct",
            RuleScope::Proxy => "proxy",
            RuleScope::Block => "block",
        }
    }

    /// 查询参数只接受这三个词，其余一律 400——不把拼错的值静默当成「全部」。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "direct" => Some(RuleScope::Direct),
            "proxy" => Some(RuleScope::Proxy),
            "block" => Some(RuleScope::Block),
            _ => None,
        }
    }

    /// 按「目标」归类。mihomo 的目标写 `DIRECT` / `REJECT` 大写，sing-box 的 `outbound`
    /// 写 `direct` / `block` 小写、其余是策略组或节点 tag；两侧按同一个归一化判，
    /// 不各写一套小写表。`REJECT-DROP` / `BLOCK` 都算阻断，不能只认 `REJECT`。
    fn of_target(target: &str) -> Option<Self> {
        let raw = target.trim().trim_matches('"').trim();
        if raw.is_empty() {
            return None;
        }
        let upper = raw.to_ascii_uppercase();
        if upper == "DIRECT" || upper == "DIRECT-DROP" {
            Some(RuleScope::Direct)
        } else if upper.starts_with("REJECT") || upper.starts_with("BLOCK") {
            Some(RuleScope::Block)
        } else {
            Some(RuleScope::Proxy)
        }
    }
}

/// 规则清单里的一行：`类型 / 匹配内容 / 去向 / 归类`，`index` 是内核配置里的序位（1 起）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleItem {
    pub index: usize,
    pub rtype: String,
    pub value: String,
    pub target: String,
    pub scope: RuleScope,
}

impl RuleCounts {
    pub fn total(&self) -> usize {
        self.direct + self.proxy + self.block
    }

    fn bump(&mut self, scope: RuleScope) {
        match scope {
            RuleScope::Direct => self.direct += 1,
            RuleScope::Proxy => self.proxy += 1,
            RuleScope::Block => self.block += 1,
        }
    }
}

/// 计数与清单是同一份解析结果：`/readouts` 与 `/rules` 都走 `items_*`，
/// 不写两套「数一遍」的代码，否则一条规则在页上和在左栏上会有两个口径。
pub fn counts_of(items: &[RuleItem]) -> RuleCounts {
    let mut out = RuleCounts::default();
    for item in items {
        out.bump(item.scope);
    }
    out
}

/// mihomo 的生效配置里，规则是 `rules:` 段下一串 `  - TYPE,value,TARGET`。
///
/// 只认这一段：`proxies` / `proxy-groups` / `rule-providers` 段里也有 `- ` 开头的行，
/// 误吃会把节点数、策略组数当成规则数报给界面。
pub fn items_mihomo_yaml(text: &str) -> Vec<RuleItem> {
    let mut out = Vec::new();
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
        let Some((head, target)) = item.rsplit_once(',') else {
            continue;
        };
        let Some(scope) = RuleScope::of_target(target) else {
            continue;
        };
        // 逻辑规则（`AND,((A,b),(C,d)),TARGET`）中间段自己带逗号，按「首个逗号前后」切，
        // 后面整段都算匹配内容——再切一次会把 `)` 之类当成一条新字段。
        let (rtype, value) = match head.split_once(',') {
            Some((t, v)) => (t.trim().to_string(), v.trim().to_string()),
            None => (head.trim().to_string(), String::new()),
        };
        out.push(RuleItem {
            index: out.len() + 1,
            rtype,
            value,
            target: target.trim().trim_matches('"').trim().to_string(),
            scope,
        });
    }
    out
}

/// sing-box 的生效配置里，规则是 `route.rules[]`，每项用 `outbound` 指目标 tag。
///
/// `action: sniff` / `action: resolve` 这类项**不决定流量去哪**，计进任何一类都会
/// 骗人，一律跳过；`route.final`（兜底）不属于「规则条数」，也跳过。
pub fn items_singbox_json(text: &str) -> Result<Vec<RuleItem>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("config.json 不是合法 JSON：{e}"))?;
    let mut out = Vec::new();
    let Some(rules) = value.get("route").and_then(|r| r.get("rules")).and_then(|r| r.as_array())
    else {
        return Ok(out);
    };
    for rule in rules {
        let Some(target) = rule.get("outbound").and_then(|o| o.as_str()) else {
            continue;
        };
        let Some(scope) = RuleScope::of_target(target) else {
            continue;
        };
        // 匹配类型取第一个出现的匹配字段；一个规则可以同时带多种匹配，界面上给一句
        // 「域名 + 端口」这种就够，不把整棵 JSON 摊进一行。
        let (rtype, value) = match match_field_of(rule) {
            Some((k, v)) => (k.to_string(), v),
            None => (String::new(), String::new()),
        };
        out.push(RuleItem {
            index: out.len() + 1,
            rtype,
            value,
            target: target.trim().to_string(),
            scope,
        });
    }
    Ok(out)
}

/// sing-box 规则里能当「匹配类型」的字段，按这个表的先后取第一个命中项。
const SINGBOX_MATCH_FIELDS: &[&str] = &[
    "domain",
    "domain_suffix",
    "domain_keyword",
    "domain_regex",
    "geosite",
    "ip_cidr",
    "ip_is_private",
    "geoip",
    "port",
    "port_range",
    "network",
    "protocol",
    "process_name",
    "package_name",
    "user",
    "rule_set",
    "inbound",
    "ip_version",
    "clash_mode",
];

fn match_field_of(rule: &Value) -> Option<(&'static str, String)> {
    for key in SINGBOX_MATCH_FIELDS {
        let Some(v) = rule.get(*key) else { continue };
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Array(items) => items
                .iter()
                .filter_map(|i| match i {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(b.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" "),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        if !text.is_empty() {
            return Some((*key, text));
        }
    }
    None
}

/// 只在单测里用来「从原文一路到计数」的短路径；线上两处都先拿 `RuleItem` 列表再出数，
/// 不留只有测试会走的生产函数（clippy 的 dead_code 会直接红）。
#[cfg(test)]
pub fn counts_mihomo_yaml(text: &str) -> RuleCounts {
    counts_of(&items_mihomo_yaml(text))
}

#[cfg(test)]
pub fn counts_singbox_json(text: &str) -> Result<RuleCounts, String> {
    Ok(counts_of(&items_singbox_json(text)?))
}

/// 主出口内核：按帧的应用序位（mihomo 在前、sing-box 在后）取第一个「有 profile 且启用」的。
///
/// 两个都没启用就是 `None`，左栏规则三行不出数；不拿默认值编一个。
fn primary_proxy() -> Option<AppId> {
    [AppId::Mihomo, AppId::SingBox]
        .into_iter()
        .find(|id| is_enabled(id.key()) && profile_file(id.key()).exists())
}

/// 读指定内核落盘配置里的规则条目。文件读不出来就是 `None`（整组不出数）。
fn items_of(id: AppId) -> Option<(&'static str, Vec<RuleItem>)> {
    if !is_proxy_app(id) {
        return None;
    }
    let file = if id == AppId::SingBox { "config.json" } else { "config.yaml" };
    let text = std::fs::read_to_string(app_dir(id.key()).join(file)).ok()?;
    let items = if id == AppId::SingBox {
        items_singbox_json(&text).ok()?
    } else {
        items_mihomo_yaml(&text)
    };
    Some((file, items))
}

/// 读指定内核落盘配置里的规则三类。
fn rules_of(id: AppId) -> Option<Value> {
    let (file, items) = items_of(id)?;
    let counts = counts_of(&items);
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
    OpenApiRouter::new().routes(routes!(apps_readouts)).routes(routes!(apps_rules))
}

/// 一页最多给多少条规则：内核配置里几千条是常态，界面不需要一次全铺；
/// 超出的部分靠 `truncated` 明说，不静默截断。
const RULES_MAX_ITEMS: usize = 500;

#[derive(Debug, Deserialize)]
pub struct RulesQuery {
    /// 归类过滤：`direct` / `proxy` / `block`；不传返回全部。拼错一律 400。
    pub scope: Option<String>,
}

/// 规则清单：`GET /api/v1/apps/rules?scope=`。
///
/// 左栏三行（直连 / 代理 / 阻断）各自落到一页，页面拿这份清单。与 `/readouts` 同一份
/// 解析、同一个「主出口内核」选择：一条规则在左栏上的计数与在页面上的行数必须一致。
#[utoipa::path(
    get,
    path = "/rules",
    tag = "Apps",
    operation_id = "get_apps_rules",
    params(("scope" = Option<String>, Query, description = "归类过滤：direct / proxy / block，不传返回全部")),
    responses((status = 200, description = "Success"))
)]
pub async fn apps_rules(ApiQuery(q): ApiQuery<RulesQuery>) -> ApiResult {
    let scope = match q.scope.as_deref() {
        None => None,
        Some(raw) => Some(RuleScope::parse(raw).ok_or((
            StatusCode::BAD_REQUEST,
            "规则归类只接受 direct / proxy / block".to_string(),
        ))?),
    };
    let Some(id) = primary_proxy() else {
        return Ok(Json(json!({ "rules": null })));
    };
    let Some((file, items)) = items_of(id) else {
        return Ok(Json(json!({ "rules": null })));
    };
    let counts = counts_of(&items);
    let selected: Vec<&RuleItem> =
        items.iter().filter(|i| scope.is_none_or(|s| s == i.scope)).collect();
    let truncated = selected.len() > RULES_MAX_ITEMS;
    let shown: Vec<Value> = selected
        .iter()
        .take(RULES_MAX_ITEMS)
        .map(|i| {
            json!({
                "index": i.index,
                "type": i.rtype,
                "value": i.value,
                "target": i.target,
                "scope": i.scope.key(),
            })
        })
        .collect();
    Ok(Json(json!({
        "rules": {
            "kind": id.key(),
            "file": file,
            "scope": scope.map(|s| s.key()),
            "total": counts.total(),
            "counts": { "direct": counts.direct, "proxy": counts.proxy, "block": counts.block },
            "shown": shown.len(),
            "truncated": truncated,
            "items": shown,
        }
    })))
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

    #[test]
    fn mihomo_items_keep_type_value_target_and_index() {
        let text = "rules:\n  - DOMAIN-SUFFIX,a.example,DIRECT\n  - GEOSITE,ads,REJECT\n  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n";
        let items = items_mihomo_yaml(text);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].index, 1);
        assert_eq!(items[0].rtype, "DOMAIN-SUFFIX");
        assert_eq!(items[0].value, "a.example");
        assert_eq!(items[0].target, "DIRECT");
        assert_eq!(items[0].scope, RuleScope::Direct);
        // 尾标 no-resolve 不能当目标，也不能留在值里
        assert_eq!(items[2].target, "DIRECT");
        assert_eq!(items[2].value, "10.0.0.0/8");
        assert_eq!(counts_of(&items).total(), items.len());
    }

    #[test]
    fn mihomo_logical_rule_keeps_inner_commas_in_value() {
        // AND/OR 逻辑规则的匹配段自己带逗号与括号，切成两段会印出半截表达式。
        let text = "rules:\n  - AND,((DOMAIN,a.example),(NETWORK,UDP)),LAND-PROXY\n";
        let items = items_mihomo_yaml(text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].rtype, "AND");
        assert_eq!(items[0].value, "((DOMAIN,a.example),(NETWORK,UDP))");
        assert_eq!(items[0].target, "LAND-PROXY");
        assert_eq!(items[0].scope, RuleScope::Proxy);
    }

    #[test]
    fn singbox_items_pick_first_match_field() {
        let text = r#"{"route":{"rules":[
            {"inbound":["land-dns"],"domain_suffix":["a.example","b.example"],"outbound":"direct"},
            {"action":"sniff"},
            {"ip_cidr":["1.2.3.4/32"],"outbound":"block"},
            {"port":443,"outbound":"LAND-PROXY"}
        ],"final":"LAND-PROXY"}}"#;
        let items = items_singbox_json(text).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].rtype, "domain_suffix");
        assert_eq!(items[0].value, "a.example b.example");
        assert_eq!(items[1].rtype, "ip_cidr");
        assert_eq!(items[2].rtype, "port");
        assert_eq!(items[2].value, "443");
        // 索引按「决定去向的规则」连续编号，sniff 不占位
        assert_eq!(items[2].index, 3);
        assert_eq!(counts_of(&items).proxy, 1);
    }

    #[test]
    fn scope_parse_is_closed_set() {
        assert_eq!(RuleScope::parse("direct"), Some(RuleScope::Direct));
        assert_eq!(RuleScope::parse(" BLOCK "), Some(RuleScope::Block));
        assert_eq!(RuleScope::parse("proxies"), None);
        assert_eq!(RuleScope::parse(""), None);
    }
}
