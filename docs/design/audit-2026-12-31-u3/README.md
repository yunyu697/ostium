# U3 易用性「看得懂」：专业概念页可视锚点盘点（U3-a）

> 口径来源：`TODO.md` U3 行、`docs/design/refocus-2026-12-27.md` §3.1（L53–56）。
> 范围：27 个专业概念页（按「用户靠一个机制/策略/对象关系理解页面」定义；纯清单、日志、工具、设置枢纽不计）。
> 本段只做盘点与判据，不改产品代码；修复按 U3-F1~U3-F5 分批。
> 复跑：`python3 docs/design/audit-2026-12-31-u3/audit.py`（加 `--selftest` 做内存回放）。

## 0 结论摘要

| # | 结论 | 证据 |
| --- | --- | --- |
| 1 | 27 个专业概念页里，**0 页**具备四段式可视锚点（是什么 / 在哪一层 / 影响谁 / 当前生效值）；24 页只有 `pg-lede` 或自定义导语，3 页（LinkDetail / LinkQuality / LinkSettings）连 `pg-lede` 也没有 | §2 表 |
| 2 | 部分页有「局部图形」但不是锚点：Topology 有整张关系图；RuleChain 查询后才有逐级结果；LinkDetail 只有「停掉它会影响谁」一段影响说明；LinkQuality / WanQuality 是质量曲线；其余页的 `svg` 主要是统计卡图标（0–7 个），不能当可视锚点 | §2 表备注 |
| 3 | 判据机核先立：页面模板必须出现 `data-testid="concept-anchor"` 或 `<ConceptAnchor`，且锚点组件自身必须四段齐全、当前生效值是动态绑定、带路径/层级结构；基线 `anchor=0 / 27` | §1、§3 |
| 4 | 修复拆 5 项：U3-F1 共享组件与闸；U3-F2 安全区 8 页；U3-F3 上网区 9 页；U3-F4 策略区 6 页；U3-F5 隧道/协议 4 页 | §4 |

## 1 判据与判法

原文：「每个专业概念在页面上有可视锚点：它是什么、在哪一层、影响谁、当前生效值是多少。判据：专业概念页 ≥ 1 个可视锚点（路径图 / 链路图 / 当前生效值），不存在只有词没有图的页面。」

拆成四条可机核记号：

- **A1 有锚点块**：页面模板出现 `<ConceptAnchor` 或 `data-testid="concept-anchor"`。只数模板，不数注释或脚本。
- **A2 四段齐全**：锚点组件自身必须渲染四段标签：`是什么` / `在哪一层` / `影响谁` / `当前生效值`；缺一段不算。
- **A3 当前生效值真实**：第四段必须是页面传入的插值/绑定（`snapshot`、`store`、API 返回值或明确的空态/未知态），不能写死静态文案；取不到读数时显示未知，不用 0 或空白。
- **A4 有图不是只有字**：锚点组件含一层路径/层级条（至少 2 个节点，可标出当前所在节点），1440 横排，≤760 折行不横向溢出。

**会错在哪**：

1. 把 `pg-lede` 当锚点——导语只有「是什么」，没有层、影响对象和当前生效值；
2. 把装饰 SVG 图标按数量当可视锚点——`audit.py` 的 `svg` 列有 0–7，都是统计卡/按钮图标；
3. 只看「有路径图」不看动态值——拓扑图、质量曲线都是真实图形，但不回答「这是什么概念、影响谁」；仍必须补四段式锚点；
4. 把规则链查询后的 trace 当锚点——未查询时页面没有；它回答「这一条流怎么命中」，不回答「规则链是什么、在哪层」。

**回放反例**（`audit.py --selftest`）：空模板锚点数 0；注入 `<section data-testid="concept-anchor">` 变 1；换成 `<ConceptAnchor ...>` 也是 1；任一注入缺失回放即失败（3/3 通过）。

## 2 27 页基线读数

`lede` = 模板含 `pg-lede` 或自定义 lede；`svg` = 模板内 `<svg>` 数量（含图标，**不等于锚点**）；`anchor` = 命中 A1 的数量。

| 组 | 页面 | 概念 | lede | svg | anchor | 现有局部图形 / 缺口 |
| --- | --- | --- | --- | --- | --- | --- |
| 策略 | `Flow.vue` | 分流策略 Flow | 1 | 0 | 0 | 有规则卡/审计，但没有「进入哪一层、影响哪条流」的锚点 |
| 策略 | `FlowDetail.vue` | 单条 Flow | 1 | 0 | 0 | 有命中/规则子卡，没有四段式锚点 |
| 策略 | `RuleChain.vue` | 规则链判定 | 1 | 0 | 0 | 只有查询后的 trace；缺固定锚点说明层级与影响对象 |
| 策略 | `status/EgressScopes.vue` | 出口范围 | 1 | 4 | 0 | 有状态卡与列表；缺「哪一层、影响谁」路径 |
| 策略 | `Wiring.vue` | 应用接线 | 1 | 4 | 0 | 有统计卡与接线记录；缺链路路径锚点 |
| 策略 | `Rules.vue` | 分流规则清单 | 1 | 0 | 0 | 只有清单与规则链跳转；缺概念锚点 |
| 上网 | `NetSettings.vue` | 接口与分区 | 1 | 0 | 0 | 有接口卡/表单；缺「物理口→分区→服务」层级条 |
| 上网 | `Topology.vue` | 网络拓扑 | 1 | 0 | 0 | 已有整张关系图（真实路径图）；缺四段式锚点文字与当前生效值 |
| 上网 | `GuestNetwork.vue` | 访客 / IoT 隔离网络 | 1 | 0 | 0 | 有清单/空态；缺 VLAN 隔离关系锚点 |
| 上网 | `WifiGuestAp.vue` | Wi-Fi 访客 AP | 1 | 0 | 0 | 有统计卡与表单；缺接入链路锚点 |
| 上网 | `WanQuality.vue` | WAN 质量 | 1 | 5 | 0 | 有质量曲线/阈值；缺四段式锚点 |
| 上网 | `WanFailover.vue` | WAN 故障转移 | 1 | 4 | 0 | 有当前出口/状态统计卡；缺「探测→判定→切换→回切」路径 |
| 上网 | `LinkDetail.vue` | 单条链路 | 0 | 3 | 0 | 有「停掉它会影响谁」影响说明（只覆盖影响谁） |
| 上网 | `LinkQuality.vue` | 链路质量 | 0 | 1 | 0 | 有质量曲线；缺判定口径与当前生效值锚点 |
| 上网 | `LinkSettings.vue` | 链路 WAN 设置 | 0 | 0 | 0 | 表单分块，无导语也无锚点 |
| 隧道/穿透 | `WireGuard.vue` | WireGuard 隧道 | 1 | 0 | 0 | 有表单/状态；缺隧道层与影响对象锚点 |
| 隧道/穿透 | `Frp.vue` | FRP 内网穿透 | 1 | 0 | 0 | 有映射清单；缺入站路径锚点 |
| 状态/协议 | `status/RoutingForward.vue` | 路由转发 | 1 | 4 | 0 | 有路由状态卡；缺转发层级锚点 |
| 状态/协议 | `status/Ipv6Status.vue` | IPv6 状态与前缀 | 1 | 0 | 0 | 有地址/前缀表；缺概念锚点 |
| 安全 | `firewall/Firewall.vue` | 防火墙 | 1 | 4 | 0 | 有规则卡/统计；缺入站/出站处理层锚点 |
| 安全 | `firewall/StaticNatMappingV4.vue` | IPv4 端口映射 | 1 | 4 | 0 | 有映射表/统计；缺 DNAT 路径锚点 |
| 安全 | `firewall/StaticNatMappingV6.vue` | IPv6 端口映射 | 1 | 4 | 0 | 同上 |
| 安全 | `firewall/UpnpDmz.vue` | UPnP / DMZ | 1 | 0 | 0 | 有租约/规则表；缺「谁在开洞、影响哪台内网设备」锚点 |
| 安全 | `dns/DnsUpstream.vue` | DNS 上游 | 1 | 4 | 0 | 有上游/规则表；缺解析链路锚点 |
| 安全 | `dns/DnsRedirect.vue` | DNS 重定向 | 1 | 4 | 0 | 有重定向规则表；缺命中路径锚点 |
| 安全 | `Guard.vue` | 登录防护 | 1 | 0 | 0 | 有状态/配置卡；缺 protect 对象与封禁来源锚点 |
| 安全 | `Gateway.vue` | 服务网关 | 1 | 7 | 0 | 有统计卡/规则表；缺访问入口链路锚点 |

**汇总**：27 页，`anchor=0`，`lede=24`。

## 3 范围与排除

不计入「专业概念页」的页面：纯清单/仪表盘（Overview、Links、Alerts、EventLog、PowerHealth、SwitchLog、Ipv6Status 之外的监控子页等）、工具页（Speedtest、Capture、WakeOnLan）、设置枢纽（Config）、关于/登录/门户、应用安装与站点页（Apps、Docker、AdGuard、Mosquitto、应用子页）。它们如果后续出现专业概念，按同一判据补编号，不回改已列页面。

## 4 修复拆分与优先级（按「坏了会怎样」）

| 项 | 范围 | 出口 |
| --- | --- | --- |
| U3-F1 | 共享 `ConceptAnchor.vue` 组件 + 常驻闸：四段字段、路径/层级条、动态生效值插槽、≤760 折行 | 组件单测会红会绿；闸锁定四段与动态绑定；首个样板页（RuleChain）接入 |
| U3-F2 | 安全区 8 页：Firewall / NATv4 / NATv6 / UpnpDmz / DnsUpstream / DnsRedirect / Guard / Gateway | 8 页均有锚点，当前生效值来自页面真实状态；闸会红 |
| U3-F3 | 上网区 9 页：NetSettings / Topology / GuestNetwork / WifiGuestAp / WanQuality / WanFailover / LinkDetail / LinkQuality / LinkSettings | 9 页均有锚点；Topology 保留现有关系图并补四段；说明页缺的 3 页补 lede 位置 |
| U3-F4 | 策略区 6 页：Flow / FlowDetail / RuleChain / EgressScopes / Wiring / Rules | 6 页均有锚点 |
| U3-F5 | 隧道/协议 4 页：WireGuard / Frp / RoutingForward / Ipv6Status | 4 页均有锚点 |

验收统一加一条：1440 / 760 / 390 三档页面无横向溢出；当前 220 不可达时按项目口径标「待验收（220 未部署未目视）」，不伪称已验收。

## 5 落地与机侧读数（逐批追加）

读数一律来自 `audit.py` 复跑与 220 真机页面原文，不写推断值。

| 批次 | 提交 / 版本 | `audit.py` 读数 | 机侧证据 |
| --- | --- | --- | --- |
| U3-F1 | `RuleChain` 样板 + `ConceptAnchor.vue` + `conceptAnchor.test.ts` | 本批未单列读数（下一批 F2 复跑为 `anchor=9`） | 220 未部署，未目视 |
| U3-F2 | 安全区 8 页 + `conceptAnchorSecurity.test.ts` | `TOTAL pages=27 anchor=9` | 220 未部署，未目视 |
| U3-F3 | 上网区 9 页 + `conceptAnchorInternet.test.ts` | `TOTAL pages=27 anchor=18` | 220 未部署，未目视 |
| U3-F4 | `dad8a3a1` / `26.15.3`：策略区 6 页 + `conceptAnchorStrategy.test.ts` | `TOTAL pages=27 anchor=23 lede=24` | 26.15.3 上机后六页逐页读到锚点：`/flow` 启用 0 / 共 0 条 Flow · 1 条 WAN 出口；`/flow/0` 规则 1 条 · 命中区间 0 个；`/flow/rule-chain` 已加载 0 条 Flow · 1 条 WAN 链路 · 尚未运行查询；`/egress` 作用域 1 个 · 健康 0 个 · 接线 2 条；`/wiring` 接线 2 条 · 参与分流 0 条 · 代理就绪 0 条；`/rules/proxy` 代理组 16 条 · 三类共 93 条 · 来源 mihomo |
| U3-F5 | `b0049096` / `26.15.4`：隧道/协议 4 页 + `conceptAnchorTunnel.test.ts` | `TOTAL pages=27 anchor=27 lede=24`（27 页全部有锚点，U3 主线收口） | 26.15.4 上机后四页逐页读到锚点与真实生效值：`/wireguard` 未安装：还没有隧道接口（`/api/v1/system/wireguard installed=false`）；`/frp` 未安装：还没有 frpc 客户端（`/api/v1/system/frp installed=false`）；`/network/routes` IPv4 4 条 · IPv6 0 条 · 默认出口 1 个（`routing/status`：`ipv4_wan 2 + ipv4_lan 2`、v6 全 0、`default_route` 仅 `ens18` 一条）；`/network/ipv6-pd` 上游 PD 0 条 · 0/4 个接口有全局地址 · LAN 未启用（`ipv6pd/prefix-status` 与 `lan_ipv6/status` 均回 `{}`，接口表 4 个口全为 `fe80::`）。三档截图未拍；WireGuard / frp 在 220 上是未安装态，「已安装未运行 / 运行中」两分支只有代码与 i18n 覆盖 |

口径补记：`EgressScopes.vue` 的页面路由是 `/egress`（不是 `/egress-scopes`，后者是 404）；FlowDetail 现场只有默认 Flow 0，非默认 Flow 的详情页无样本；三档截图未拍，本批只做页面原文取证。
