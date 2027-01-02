# U1 易用性「知道从哪下手」：A 每页起点盘点（18 页）

> 口径来源：`TODO.md` U1 行、`docs/design/refocus-2026-12-27.md` §3.2（L58–61）与 §4 P4（L81）。
> 范围 = 「上网 + 安全」两区 18 个页面（与 `audit-2026-12-30-r3/README.md` §1 同一批：`views/` 下 Overview、Links、LinkDetail、LinkQuality、LinkSettings、NetSettings、WanQuality、WanFailover、Speedtest、Topology、RuleChain、Rules、Guard、Capture、WifiGuestAp、GuestNetwork、Config、Gateway）。
> 本段只做静态盘点与模板取证，**不改产品代码、不改文案**；待修项按单项开 `U1-F*`，一项一批。
> 源码基线 `ded0e297`（R2-c）。机侧取证统一在 220 上做；2027-01-02 220 已恢复并部署 `26.15.5`（`git 6bb9127bd`），F1/F2/F3 代码+闸+两档机侧巡检已齐，待验收。
> 复跑：`python docs/design/audit-2026-12-31-u1/audit.py`（加 `--selftest` 做内存回放）。

## 0 结论摘要

| # | 结论 | 证据 |
| --- | --- | --- |
| 1 | 判据拆成三条可机核的记号线：**C1 首屏唯一主行动**（`pg-head` / `.ov-bar` 里可见的 `type="primary"` 恰好 1 个）、**C2 空态给动作**（空态块内有可点控件）、**C3 异常态给下一步**（报错块内有重试，或页头有刷新） | §1 |
| 2 | C1：18 页 **12 页达标**、**5 页首屏没有任何主行动**（Overview / LinkQuality / Topology / Rules / Config）、**1 页主行动不是主按钮**（NetSettings：「新增接口」是段头 `list-act` 文字按钮，页头只有 `PageFresh`） | §2.1 |
| 3 | C2：页面级空态 **33 块（机核）+ 4 块（文案空态，人工核）= 37 块**，带可点动作 **6 块**（LinkDetail 2 · LinkQuality 2 · LinkSettings 1 · GuestNetwork 1）；概览 8 个组件另计 **15 块**，带动作 **3 块**（设备、最近事件、服务接线）→ 合计 **52 块 / 带动作 9 块**（17%） | §2.2 |
| 4 | C3：**13 页**的异常态有下一步（页头刷新 / 段头刷新 / 再查询），**LinkQuality / LinkSettings 连刷新都没有**；**Overview / LinkDetail / Topology 三页没有页级异常态表达**（取数失败被吞掉或只置 `null`） | §2.3 |
| 5 | 把重试做进告警里只有 1 处：`WifiGuestAp.vue:445` 的 `NAlert` 内联 `list-act` 按钮调 `load()`（`wifi_guest_ap.retry`）——其余页的异常态都只有文字 + 页头刷新，可照抄这一处 | §2.3 |
| 6 | 空态「有下一步文字、没有可点动作」是普遍状态：`wan_quality.no_targets_hint`「在下方「探测配置」里加一条…」这类文案写清了怎么做，但空态块里没有按钮或链接 | §2.2 |
| 7 | 待修 3 条进 §4（`U1-F1` 主行动 / `U1-F2` 空态动作 / `U1-F3` 异常态下一步），按单项批推进；`U1-a` 盘点本身零产品代码，闸随 `U1-F1` 立 | §4 |

## 1 三条判据（判法 · 会错在哪 · 回放反例）

判据原文（`refocus-2026-12-27.md:60–61`）：「每页首屏给出『当前状态 → 建议下一步 → 一步执行』；空态给动作，异常态给下一步，不给『暂无数据』了事。判据：每页首屏存在唯一主行动；不存在没有起点的页面。」

「当前状态」这半句 18 页都已有载体（`pg-lede` / `pg-head__meta` / 读数条 / `lq-now` / `ls-head__mini`），本段只核后两环：**下一步有没有、一步执行在哪**。

### 1.1 C1 首屏唯一主行动

- **判法**：页面模板第一个内容块（统一是 `pg-head`，概览是 `.ov-bar`，`Overview.vue:659`）内，`type="primary"` 的控件恰好 1 个。三个限定由人工套用：`v-if/v-else` 互斥的一对 primary 算 1（Guard）；在 `n-popover` / `n-modal` / 抽屉里的不算首屏可见（Gateway 的设置弹层）；带 `:disabled` 初态（保存类按钮未 dirty 时）仍算「主行动在」，在读数表备注 disabled 条件。
- **会错在哪**：
  1. 把「主行动」等同于「primary 按钮」会漏判主行动是链接/文字按钮的页——NetSettings 的「新增接口」是段头 `list-act`（`NetSettings.vue:700`），按计数判 0，实际页面上有这颗按钮；
  2. 同一 head 里并列两个 primary 的页会被数成 2 → 假红。本批两例（Guard 的 `v-if/v-else` 互斥对、Gateway 的 popover 内按钮）都不是真违例，靠上面的两条限定消掉；
  3. `:disabled` 的主行动（Speedtest `!snapshot.supported`、Capture 同款）计数仍是 1 → 判「有主行动」，但受限态下实际点不动，只看计数看不见这一层。
- **回放反例**（已实跑，`audit.py --selftest`）：把 `Links.vue:563–569` 的 `type="primary"` 抹成 `secondary`，同一份计数逻辑对该页 C1 从 1 变 0（红）；还原即回 1（绿）。
- **裁决（本段拍板）**：**只读页也必须有一个主行动**——判据原文写的是「不存在没有起点的页面」，所以 Rules / Config / Topology / Overview / LinkQuality 五页按「缺」记，不按「不适用」记；主行动必须是页头的 `type="primary"`（或等价主按钮），段头文字按钮（NetSettings）按「弱」记入同一待修项。

### 1.2 C2 空态给动作

- **判法**：空态块内有可点控件（`OverviewEmpty` 的 `to`+`label` 或 `clickable`+`label`、`ListTable` 的 `empty-label` 配合 `empty-to` 或 `empty-clickable`、`n-empty` 的 `#extra`/`#action`、或块内 `<button>`/`<router-link>`）。**只数块级空态**（替代一整个列表 / 图表 / 面板），单元格内一行「无 24 小时数据」这类行内文案不计。`lq-plot-wait` 是加载占位不是空态，不计入。
- **会错在哪**：
  1. 只按 `class` 含 `empty` 字面量数会漏掉 `ListTable` 的 `:empty-title` 空态（渲染在共享组件里，页面模板上看不到 `-empty` 类）——本批按「组件名 + 空态类名 + `:empty-title`」三路合并计数；
  2. 空态块的外壳 div 与内层组件（`ld-toverflow__empty` 包 `OverviewEmpty`、`gnet-empty` 包 `n-empty`）会被数两次——外壳类名已排除在块记号之外；
  3. 空态里「写明了怎么做」但没控件（`wan_quality.no_targets_hint`）不算 C2 达标——C2 要的是**一步执行**，不是下一步说明。
- **回放反例**（已实跑，`audit.py --selftest`）：`GuestNetwork.vue:375–382`（`n-empty` 的 `#extra` 里有「创建」按钮）判「带动作 True」；在内存里删掉 `<template #extra>…</template>` 后判「False」（红）；还原即回 True。

### 1.3 C3 异常态给下一步

- **判法（U1-F3 落地口径）**：页面级取数失败（错误块条件命中 `loadError` / `load_error` / `requestError` / `historyError` / `recordsError` / `sqmError`）的提示块内，必须有可点控件（`<button>` / `<router-link>` / `<n-button>`），重试直接落在报错块里；Links / Rules 的读失败走 `ListTable` 空态，空态动作必须是 `common.retry` 并调用本页刷新。提交/动作类错误（`formError` / `createError` / `updateError` / `stepError` / `cfgError`）与逐项诊断（`item.last_error`、`historyTarget.last_error` 等）不纳入 C3 机核，它们由同屏的保存/创建/查询主控件或所在行操作承接。Gateway 的 `status.last_error` 额外补了内联重试，但不计入 C3 的 21 块。
- **会错在哪**：
  1. 用旧口径「页头有 `PageFresh`」就算下一步，会放过「刷新离报错块很远、用户读红字时看不到」的情况——U1-F3 已把 21 个取数错误块全部改为块内内联重试，Links / Rules 的空态动作也改为读失败时切 `common.retry`；
  2. 把「空态文案换了（`rules.err_title`）」当异常态表达——那只换了标题文案，U1-F2 已在 `ListTable` 空态里补了 `retry` 动作，U1-F3 机核确认它在 `error.value` 时调用 `refresh()`；
  3. `loadError` 变量在 grep 里零命中的页不等于没有异常态（`Config.vue` 用 `load_error` 下划线、`RuleChain.vue` 用 `requestError`、`NetSettings.vue` 用 store `loadState === "failed"` 派生的 `loadError`），必须把几种命名与 store 失败态都扫；
  4. 只数「块内有 `@click` 属性」会误判——必须存在真实控件标签（`button` / `router-link` / `RouterLink` / `n-button`），单独一个 `@click` 监听不算下一步。
- **回放反例**：`WifiGuestAp.vue:445–452` 的 `NAlert` 块内重试按钮是正例（`audit.py --selftest` 打 `WifiGuestAp c3: (1, 1) -> (1, 0)`，抹掉按钮即红）；`Overview.vue` 新增页级异常态同样回放 `(1, 1) -> (1, 0)`。

## 2 机器枚举与逐页读数

枚举脚本按「模板里可机核的记号」数，不做语义判断；逐页结论由 §1 判据套读数得出。行号是**文件级**行号（`views/*.vue` / `components/overview/*.vue`）。

### 2.1 C1 首屏主行动

| 页面 | 页头主行动（脚本原始 primary 数） | 出处 | 判定 |
| --- | --- | --- | --- |
| `views/Overview.vue` | 0（`.ov-bar` 内只有「查看目标」文字链 + `PageFresh`） | `Overview.vue:659–674`（文字链 663–672、`PageFresh` 673） | **缺** |
| `views/Links.vue` | 1「新建链路」（跳 `routes.net-settings`） | `Links.vue:563–569` | 达标 |
| `views/LinkDetail.vue` | 1「编辑」 | `LinkDetail.vue:466–468` | 达标 |
| `views/LinkQuality.vue` | 0（`lq-head` 内「7 天」停用按钮 +「导出 CSV」，均 secondary） | `LinkQuality.vue:492–516`（504–511、512–514） | **缺** |
| `views/LinkSettings.vue` | 1「保存并应用」（未改前 disabled） | `LinkSettings.vue:634–643` | 达标（disabled 条件 `changeKeys.length === 0`） |
| `views/NetSettings.vue` | 页头 0（只有 `PageFresh`）；主行动是段头 `list-act` 文字按钮「新增接口」 | `NetSettings.vue:659–666`（页头）、`:700–702`（`openAdd`） | **弱** |
| `views/WanQuality.vue` | 1「保存」（未改前 disabled） | `WanQuality.vue:677–684` | 达标（`changed_count === 0`） |
| `views/WanFailover.vue` | 1「保存并应用」（未改前 disabled） | `WanFailover.vue:508–517` | 达标（`changed_count === 0`） |
| `views/Speedtest.vue` | 1「开始测速」 | `Speedtest.vue:450–458` | 达标（`!snapshot.supported` 时 disabled） |
| `views/Topology.vue` | 0（`pg-head` 内只有 `PageFresh`） | `Topology.vue:342–356` | **缺** |
| `views/RuleChain.vue` | 1「查询」 | `RuleChain.vue:331–333` | 达标 |
| `views/Rules.vue` | 0（`pg-head` 内只有 `PageFresh`） | `Rules.vue:138–144` | **缺** |
| `views/Guard.vue` | 2（`v-if/v-else` 互斥对：已装「保存」/ 未装「安装」→ 算 1） | `Guard.vue:638–647`、`:648–656` | 达标（互斥对算 1） |
| `views/Capture.vue` | 1「开始抓包」 | `Capture.vue:315–322` | 达标（`!snapshot.supported` 时 disabled） |
| `views/WifiGuestAp.vue` | 1「应用」（未改前 disabled） | `WifiGuestAp.vue:432–440` | 达标（`changed_count === 0`） |
| `views/GuestNetwork.vue` | 1「创建」 | `GuestNetwork.vue:282–284` | 达标 |
| `views/Config.vue` | 0（`pg-head` 内只有 `PageFresh`）；页内各卡各自有保存 | `Config.vue:117–123` | **缺** |
| `views/Gateway.vue` | 2（1 个「新建」可见；另 1 个「保存并重启」在设置 `n-popover` 内默认不可见 → 算 1） | `Gateway.vue:355–357`（可见）、`:344–351`（popover 内，不算） | 达标 |

**汇总**：达标 12 / 缺 5 / 弱 1 = 18。缺的 5 页里，Overview 与 Topology 是「仪表盘 / 可视化」型，LinkQuality 是「单链路质量」页（它的下一步本该是「去阈值 / 看 WAN 质量」），Rules 与 Config 是「只读清单 / 设置枢纽」型——四类都不足以让「没有起点」成立（§1.1 裁决）。NetSettings 的「弱」是形式问题（段头 `list-act` 不是主按钮，且不在页头），动作本体已有。

### 2.2 C2 空态（块级）

| 页面 | 空态块 | 带动作 | 明细 |
| --- | --- | --- | --- |
| `views/Links.vue` | 1 | 0 | `ListTable` `:empty-title` `Links.vue:622`（读失败时切 `links.empty.failed_title`，见 R3-F3），无 `empty-label`/`empty-to` |
| `views/LinkDetail.vue` | 3 | 2 | L473 找不到 →`/links` ✔；L854 端口空 →`/firewall-nat/nat/v4` ✔；L727 健康曲线空（纯文本） |
| `views/LinkQuality.vue` | 5 | 2 | L521 找不到 →`/links` ✔；L530 无目标 →`/network/wan-quality` ✔；L604 / L765 / L822 纯文本 |
| `views/LinkSettings.vue` | 3 | 1 | L650 找不到 →`/links` ✔；L1165（`r2_empty`）、L1291（`r4_recent_empty`）文案空态 |
| `views/NetSettings.vue` | 3 | 0 | L714 ListTable；L954 详情空；L1027 `add-empty` |
| `views/WanQuality.vue` | 5 | 0 | L773、L1125 ListTable（`no_targets`，hint 写「在下方「探测配置」里加一条」但无按钮）；L892 图空；L1064 段空；L1217 记录空 |
| `views/WanFailover.vue` | 2 | 0 | L884 `wf-empty`；L945 `events_empty` 文案空态 |
| `views/Speedtest.vue` | 4 | 0 | L505、L508 `spt-empty`；L532 ListTable；L606 `spt-empty` |
| `views/Topology.vue` | 1 | 0 | L535 LLDP 对端空（`topology.sel.no_peer`） |
| `views/RuleChain.vue` | 1 | 0 | L479 `n-empty`（标题 + 说明，无 `#extra`） |
| `views/Rules.vue` | 1 | 0 | L176 ListTable（读失败换 `rules.err_title/hint`，L123–133） |
| `views/Guard.vue` | 3 | 0 | L731 对象空、L934 审计空（ListTable）；L1041 `gd-logs` 文案空态 |
| `views/Capture.vue` | 1 | 0 | L358 ListTable |
| `views/WifiGuestAp.vue` | 1 | 0 | L503 ListTable（`clients_none_title`） |
| `views/GuestNetwork.vue` | 1 | 1 | L375 `n-empty` + `#extra` 按钮 L381（`open_wizard`）✔ ——空态带动作的正面样板 |
| `views/Config.vue` | 0 | 0 | 无空态 |
| `views/Gateway.vue` | 2 | 0 | L535 读失败（`common.load_error`）、L540 规则空（`gateway.rules_empty`） |
| **页面级合计** | **37** | **6** | 机核 33 块 + 文案空态 4 块（L1165 / L1291 / L945 / L1041，人工核：块内无控件） |
| 概览（`components/overview/*`） | 15 | 3 | 带动作 3：`DeviceVitalsCard.vue:132`→`/about`、`RecentEvents.vue:96`→`/switch-log`、`ServicesHealth.vue:162`→`/wiring`；纯文本 12：`ov-eg-empty` 7（Apps/Changes/Clients/Egress/Issues×2/Split）+ `ov-empty` 4（Services 表内 3、TopTalkers 1）+ `ov-lc-empty` 1（`BandwidthChart`）+ Issues degraded 1（`:72`，同一块的第二个分支） |
| **全量合计** | **52** | **9** | |

> 计数口径：只数块级空态；`ListTable` 的 `:empty-title` 记 1 块；同一块里的子元素（`ld-health__empty-t/-h`、`rc-empty-title/-desc`、`gnet-empty-title/-hint`）不重复记；行内单元格文案（如 `Links.vue` 的 `links.hour_empty`）不计。文案空态 4 块没有 class 记号，脚本数不到，人工补在表里。

### 2.3 C3 异常态

| 页面 | 异常态表达 | 下一步（可点） | 判定 |
| --- | --- | --- | --- |
| `views/Overview.vue` | 无页级表达（取数 `catch` 吞掉，`Overview.vue:465–531`；仅 `OverviewIssuesCard.vue:72` 一个 degraded 分支） | — | **缺表达** |
| `views/Links.vue` | 读失败走空态标题（`links.empty.failed_title/hint`，computed 由 `linksOk` 决定） | `PageFresh` L558 | 有（经刷新） |
| `views/LinkDetail.vue` | 无页级表达（只有 L398 `history` 失败置 `null`） | — | **缺表达** |
| `views/LinkQuality.vue` | `lq-error` L518（纯文本） | **无**（无 `PageFresh`、无刷新） | **缺下一步** |
| `views/LinkSettings.vue` | `ls-alert` L1302（loadError）、`ls-error` L647（formError）纯文本 | **无**（无 `PageFresh`、无刷新） | **缺下一步** |
| `views/NetSettings.vue` | `createError` 内联文字 | `PageFresh` L664 | 有（经刷新） |
| `views/WanQuality.vue` | `n-alert` L689–691（纯文本） | 段头刷新 L662（`wan_quality.refresh`） | 有（段头刷新） |
| `views/WanFailover.vue` | `n-alert` L522–524 | 段头刷新 L493（`wan_failover.refresh`） | 有（段头刷新） |
| `views/Speedtest.vue` | `NAlert` L462–464 | `PageFresh` L459 | 有 |
| `views/Topology.vue` | **无页级表达**（读数全走 pinia store：`Topology.vue:314–316` `UPDATE_INFO` / `linkDiagStore.START` / `lldpStore.START`，本页无 catch） | — | **缺表达** |
| `views/RuleChain.vue` | `n-alert` L474（`requestError`）+ L351（`formError`） | 页头 primary「查询」L331 即重试 | 有 |
| `views/Rules.vue` | 读失败换空态标题文案（`rules.err_title/err_hint`，L123–133） | `PageFresh` L143 | 有（经刷新） |
| `views/Guard.vue` | `NAlert` L661–662（loadError） | `PageFresh` L621 | 有 |
| `views/Capture.vue` | `NAlert` L325–326（loadError） | `PageFresh` L314 | 有 |
| `views/WifiGuestAp.vue` | `NAlert` L445–452，**内联 retry 按钮** | 内联 `load()` 重试 + `PageFresh` L415 | 有（唯一内联） |
| `views/GuestNetwork.vue` | `n-alert` L288–290 | 页头刷新 L279 | 有 |
| `views/Config.vue` | `n-alert` L125（只有 `common.load_error` 一句） | `PageFresh` L122 | 有（但提示只有一句通用文案） |
| `views/Gateway.vue` | `n-alert` L360–363（`status.last_error` + `gateway.recovery_hint`） | `PageFresh` L269 | 有 |

**汇总**：有下一步 13（内联重试 1 = WifiGuestAp，其余靠页头刷新 / 段头刷新 / 再查询）；缺下一步 2（LinkQuality、LinkSettings）；缺异常态表达 3（Overview、LinkDetail、Topology）；`Rules.vue` 的异常态是「空态标题换文案」而非告警块，记「有（经刷新）」并列为弱项。

## 3 判据缺口

| # | 缺口 | 怎么补 |
| --- | --- | --- |
| 1 | C1 只看「页头 primary 计数」看不见「主行动是否与当前状态相称」——比如 `Speedtest` 在 `!snapshot.supported` 时主按钮 disabled，页面看上去仍有一个主行动 | 不改判据；在 `U1-F1` 的落点表里对每个 disabled 主行动写明「不可用时的替代文案或原因」 |
| 2 | C2 只认「块内有控件」，不认「空态文案给没给下一步」 | 本轮不扩；`U1-F2` 给空态补按钮时顺带审计 hint 文案是否与按钮一致 |
| 3 | C3 把「页头刷新」算「下一步」，但刷新离报错块远（在页面顶端），用户读红字时看不到它 | 已按 `U1-F3` 落地（见 §8）：21 个取数错误块全部内联重试，Links / Rules 读失败空态动作切 `common.retry`；页头刷新保留兜底 |
| 4 | 三条判据的「会错」目前只有离线内存回放（`audit.py --selftest`），还没有常驻闸；产品代码改了没人拦 | 闸随 `U1-F1` 立（照 R2-c 的 `visibleCopy.test.ts` 做法：进 `frontend-tests`，表驱动，逐页断言） |

## 4 待修项登记

| 编号 | 事项 | 出处 | 出口判据 | 状态 |
| --- | --- | --- | --- | --- |
| U1-F1 | C1 首屏主行动：5 页缺 + 1 页弱（Overview / LinkQuality / Topology / Rules / Config / NetSettings） | §2.1 | 18 页逐页：`pg-head`（概览 `.ov-bar`）内可见 `type="primary"` 恰好 1 个（互斥对算 1）；闸会红；两档截图 | 已完成（2026-12-31 落地，见 §6；机侧两档实测已补齐） |
| U1-F2 | C2 空态给动作：页面级 37 块里 31 块无动作（+ 概览 12 块纯文本） | §2.2 | 空态块内均有可点控件（`OverviewEmpty` 的 `to`+`label` 或 `clickable`+`label` / `ListTable` 的 `empty-label` 配合 `empty-to` 或 `empty-clickable` / `n-empty` 的 `#extra`）；闸会红 | 待验收（2026-12-31 代码+闸落地，见 §7；2027-01-02 已在 220 `26.15.5` 做两档自然态/失败态巡检，自然态可见空态 12/12 带动作） |
| U1-F3 | C3 异常态给下一步：LinkQuality / LinkSettings 无刷新；Overview / LinkDetail / Topology 无页级异常态；其余页重试不在报错块内 | §2.3 | 每页取数失败时同屏有可点重试；闸会红 | 待验收（2026-12-31 代码+闸落地，见 §8；2027-01-02 已在 220 `26.15.5` 做两档 18 页失败态巡检，每页均有带内联重试错误块） |

**U1-F1 的每页候选（写出来供拍板；未定标未定）**

| 页面 | 候选主行动 | 备注 |
| --- | --- | --- |
| Overview | 有未确认告警 → 「查看告警」`/alerts`（路由在 `router/index.ts:281`）；无告警 → 「看接线」`/wiring` | 状态自适应，需要页面已有的 `unacked` 计数（`OverviewIssuesCard` 已传） |
| LinkQuality | 「去链路设置」→ `routes.link-settings` 或「重新测」（本页无刷新，可一并补 `PageFresh`） | 与 `U1-F3` 的「补刷新」同处，建议同批落 |
| Topology | 未定：候选「看接线 / 看接口」→ `/wiring` 或 `/network/net-settings`；或随 U2（可操作可视化）把节点操作提成主行动 | 未定 |
| Rules | 「去应用设置」→ `/apps/:scope`（`router/index.ts:220` 起） | 未定 |
| Config | 未定：候选「去备份 / 恢复」（`data` 分页的 `BackupConfigCard`）或「去系统监控」`/self-monitor/memory`（页内诊断卡已指向 `Config.vue:172–176`） | 未定 |
| NetSettings | 把段头「新增接口」提为页头 `type="primary"`（或至少加 `type="primary"`） | 形式统一 |

**U1-F2 的样板与做法**

- 带动作的 9 块里，页面级 6 块可以当模板（`OverviewEmpty` 的 `to`/`label` 双传，或 `n-empty` 的 `#extra` 按钮）。
- `ListTable` 已有 `empty-label` / `empty-to` 两个 prop，接上即可（`components/common/ListTable.vue`）；37 块里 14 块是 `ListTable` 空态。
- 纯文本 12 块（`ov-eg-empty` / `ov-empty`）多数是「卡内无数据」而非「页面空」，建议按卡给「去某某页看」的跳转，或列为「不需要动作」（需逐个拍）。

**U1-F3 的做法**

- 先照抄 `WifiGuestAp.vue:445–452` 的告警内联 retry，给 11 个纯文本告警块各加一颗（`wan_quality` / `wan_failover` / `speedtest` / `guard` / `capture` / `guest_network` / `config` / `gateway` / `net_settings` / `links`（读失败态）/ `rule_chain` 已有查询按钮可不加）。
- 再补 LinkQuality / LinkSettings 的刷新入口（或并入各自的 `U1-F1` 主行动）。
- 最后补 Overview / LinkDetail / Topology 的页级异常态（三者当前取数失败被吞或只置 `null`）。

## 5 复跑

```powershell
python docs\design\audit-2026-12-31-u1\audit.py            # 出三列读数
python docs\design\audit-2026-12-31-u1\audit.py --selftest # 内存回放：两条判据各红一次
```

- 脚本只读 `landscape-webui/src`，不改任何文件。
- 2026-12-31 基线 `ded0e297` 实跑输出：`TOTAL page-level C2=33 action=6`；`overview: total=15 action=3`；`--selftest` 打 `Links C1: 1 -> 0`、`GuestNetwork C2 action: [('n-empty', True)] -> [('n-empty', False)]`、`WifiGuestAp c3: (True, True, True)`。
- 2026-12-31 U1-F2 落地后实跑：`TOTAL page-level C2=36 action=36`；`overview: total=15 action=15`；`--selftest` 新增 `NetSettings ListTable action: [('ListTable', True)] -> [('ListTable', False)]`（抹掉 `empty-label` 变红）。
- 2026-12-31 U1-F3 落地后实跑：`TOTAL page-level C2=36 action=36`、`TOTAL page-level C3=21 action=21`；`overview: total=15 action=15`；`--selftest` 为 `Links C1: 1 -> 0`、`GuestNetwork C2 action: [('n-empty', True)] -> [('n-empty', False)]`、`WifiGuestAp c3: (1, 1) -> (1, 0)`、`Overview c3: (1, 1) -> (1, 0)`、`NetSettings ListTable action: [('ListTable', True)] -> [('ListTable', False)]`（C3 改为按取数错误块计数，旧的 `inline/refresh` 三列读数归档进 §2.3 基线）。
- 脚本数不到的 4 块文案空态（无 class 记号）在 §2.2 表里人工补记，改完对应页后按表复读；U1-F2 已给这 4 块补 `ls-empty`×2（LinkSettings）、`wf-events-empty`（WanFailover）、`gd-logs-empty`（Guard）记号，现在由脚本直接机核。

## 6 U1-F1 落地（2026-12-31）

| 页面 | 主行动（页头 `type="primary"`） | 去向 | 文案键 | 备注 |
| --- | --- | --- | --- | --- |
| `views/Overview.vue` | 状态自适应：未确认告警 > 0 →「去处理告警」，否则「看接线」 | `routes.alerts`（`/alerts`）/ `routes.wiring`（`/wiring`） | `overview_ext.next_alerts` / `overview_ext.next_wiring` | 取既有 `alertTotals.unacked`；源码只有 1 个 primary，`nextAction` computed 决定文案与去向 |
| `views/LinkQuality.vue` | 「调阈值」 | `routes.wan-quality`（`/network/wan-quality`） | `link_quality.act_thresholds` | 阈值与探测目标都在该页配（空态 `no_target_action` 已指向同一页） |
| `views/Topology.vue` | 「去内外网设置」 | `routes.net-settings`（`/net-settings`） | `topology.act_net_settings` | 页面只读，主行动是唯一可写入口（与页 lede 同口径） |
| `views/Rules.vue` | 「规则链解释」 | `routes.rule-chain`（`/flow/rule-chain`） | `rules.act_rule_chain` | 只读清单页的下一步是查「一条流量走哪条规则」 |
| `views/NetSettings.vue` | 「新增接口」（`openAdd`） | 同页弹窗 | `netset.add_interface`（既有键） | 从段头 `list-act` 提到页头 `pg-actions`，段头保留「看拓扑」链接 |
| `views/Config.vue` | —（判不作） | — | — | `CONTROLS.md` 规则 19：`/config` 20 张卡各自独立保存、后端 20 个独立接口，页头不做假的「保存全部」；闸表登记 `expect: 0` 并带注记 |

- **常驻闸**：`landscape-webui/src/lib/ui/pagePrimaryAction.test.ts`（进 `frontend-tests`）。表驱动 18 页：取页面模板第一个 `pg-head` / `ov-bar` 块 → 去掉 `n-popover` / `n-modal` / `n-drawer` 子树 → 数 `type="primary"`，`v-if` / `v-else` 互斥对算 1；个数不等于表内 `expect`、块找不到、文件不在都红。回放（测试内 `it`）：抹掉 `Links.vue` 页头 primary 变 1 → 0；popover 内 primary 不计、互斥对算 1、并列两个 primary 计 2。
- **复跑读数**（`python docs/design/audit-2026-12-31-u1/audit.py`）：18 页 C1 原始计数 15 页 = 1、Guard = 2（互斥对 → 算 1）、Gateway = 2（popover 内 1 个 → 算 1）、Config = 0（豁免）→ 可见 primary 全部 = 1（Config 豁免）。
- **机侧实测（2026-12-31，220 现役 `26.14.14 / git=50ed83534 / web_git=50ed83534`，Playwright 2560×1440 与 1440×900）**：
  - 页头可见 `type="primary"` 读数（两档一致）：Overview `.ov-bar` 1 个「去处理告警」（现场未确认告警 > 0，走 `next_alerts` 分支）、LinkQuality `pg-head lq-head` 1 个「调阈值」、Topology 1 个「去内外网设置」、Rules 1 个「规则链解释」、NetSettings 1 个「添加接口」（现役文案，键 `netset.add_interface`）、Config 0 个（豁免，页头只有「刷新」）；6 页 `pg-head` / `.ov-bar` 均找到，`overflowX` 全 false。
  - 点击落点（2560 档）：Overview → `/alerts`；LinkQuality → `/network/wan-quality`；Topology → `/net-settings`；Rules → `/flow/rule-chain`；NetSettings 点「添加接口」→ 同页打开 `n-modal` 1 个、路径不变。
  - 截图 12 张（6 页 × 2 档）在本机 `~/shots/u1f1-<page>-<w>.png`，按「真机截图不入仓」仅交付不提交。

## 7 U1-F2 落地（2026-12-31）

**公共组件**
- `components/overview/OverviewEmpty.vue`：props 增 `clickable?: boolean`（默认 `false`），新增 `action` emit；有 `to` 时仍渲染 `router-link`，无 `to` 且 `clickable && label` 时渲染 `<button type="button" class="ov-empty-a">` 并 emit `action`。文件末尾加 scoped `button.ov-empty-a` 重置样式。
- `components/common/ListTable.vue`：props 增 `emptyClickable?: boolean`，`defineEmits` 增 `empty-action`；把 `:clickable="emptyClickable"` 与 `@action="emit('empty-action')"` 透传给 `OverviewEmpty`。

**计数口径变化**
- `LinkQuality.vue` 原 `lq-empty-plot` 加载占位改名 `lq-plot-wait`（不算空态，样式并入 `.lq-empty-plot, .lq-plot-wait`）；页面级空态总数从 37 变 **36**。
- 4 块文案空态补类名记号后转为机核：`LinkSettings` 两处 `ls-empty`、`WanFailover` 事件空态 `wf-events-empty`、`Guard` 日志空态 `gd-logs-empty`；`audit.py` 的 `DIVSET` 同步增这三项。
- `audit.py` 的 `ListTable` 块改为取完整元素，判据为 `empty-label` 且（`empty-to` 或 `empty-clickable`）；避免只有 `@empty-action` 监听却没有可点入口时误判通过。

**逐页落点（18 页，空态块数 = 带动作数）**

| 页面 | 块数 | 空态动作 |
| --- | --- | --- |
| Links | 1 | `ListTable`：`linksOk` 时「新建链路」→ `/net-settings`，否则「重试」（`refresh`） |
| LinkDetail | 3 | 健康曲线空：「看链路质量」（`openH24` → 链路质量页）；其余 2 块保持原路由 |
| LinkQuality | 4 | 目标/找不到保持原路由；分段空「刷新」（`load()`）；记录空「去告警中心」→ `/alerts` |
| LinkSettings | 3 | `r2_empty`/`r4_recent_empty`：「去配置中心」/「查看配置快照」→ `routes.config` |
| NetSettings | 3 | 列表空/详情空：「添加接口」（`openAdd`）；成员空：「返回接口列表」（`showAdd = false`） |
| WanQuality | 5 | 两处 ListTable 与图表空：「添加目标」（`add_target`）；分段空「刷新」（`load_history()`）；记录空「去告警中心」→ `/alerts` |
| WanFailover | 2 | 无链路「去内外网设置」→ `routes.net-settings`；事件空「打开切换记录」→ `routes.failover-events` |
| Speedtest | 4 | busy「刷新」；最近空「开始测速」（`runWan`）；历史 ListTable「开始测速」；iperf 空「客户端」（`openClient`） |
| Topology | 1 | 对端空「看设置」→ `settings_href` |
| RuleChain | 1 | `n-empty` `#extra`：「开始解读」（`runTrace`） |
| Rules | 1 | 读失败「重试」；无数据「去应用管理」→ `routes.apps-manage`；筛选空「清除筛选」（`q = ""`） |
| Guard | 3 | 两处 ListTable：已装「查看完整日志」（`openLogs`）/ 未装「安装登录防护」（`openUpdatePanel(false)`）；日志空「重新读取」（`openLogs`） |
| Capture | 1 | 读失败「重试」；筛选空「清除筛选」（`stateFilter = "all"`）；无数据「开始抓包」（`openStart`） |
| WifiGuestAp | 1 | `ListTable`「刷新」（`load`） |
| GuestNetwork | 1 | 保持原「创建」`#extra`（样板） |
| Gateway | 2 | 读失败「重试」（`refreshAll`）；规则空「新建」（`show_edit_modal = true`） |
| Overview / Config | 0 | 无块级空态 |

**概览组件（15 块 / 15 带动作；15 个文件全登记）**

| 组件 | 块数 | 动作 |
| --- | --- | --- |
| BandwidthChart | 1 | 「查看全部链路」→ `/links`（`sysinfo.overview.bw_empty_action`） |
| OverviewAppsCard | 1 | 「应用管理」→ `routes.apps-manage` |
| OverviewChangesCard | 1 | 「配置中心」→ `routes.config` |
| OverviewClientsCard | 1 | 「客户端」→ `routes.mac-binding` |
| OverviewEgressCard | 1 | 「出站接线」→ `routes.wiring` |
| OverviewIssuesCard | 2 | degraded / empty 均「查看告警」→ `/alerts` |
| OverviewSplitCard | 1 | 「看分流规则」→ `routes.rules(scope=proxy)`（`overview_ext.split_empty_action`） |
| ServicesHealth | 4 | OverviewEmpty 保持原动作；表内无接线/全健康、卡片全健康 3 处均「打开应用接线」→ `routes.wiring` |
| TopTalkers | 1 | 「客户端」→ `routes.mac-binding`（复用 `overview_ext.clients_open`） |
| DeviceVitalsCard / RecentEvents | 各 1 | 原有动作不动 |
| 其余（OverviewEmpty / OverviewStats / PowerHealthSummary / ScopeTopology） | 0 | 无块级空态 |

**i18n（zh/en 各新增）**：`link_detail.health_empty_action`、`link_quality.rec_empty_action`、`link_settings.r2_empty_action/r4_recent_action`、`netset.no_member_action`、`wan_quality.records_empty_action`、`wan_failover.no_links_action/events_empty_action`、`rules.empty_apps`、`guard.logs_reload`、`overview_ext.split_empty_action`、`sysinfo.overview.bw_empty_action`；其余复用既有键。

**常驻闸与验证**
- 新增 `landscape-webui/src/lib/ui/pageEmptyAction.test.ts`（进 `frontend-tests`）：与 `audit.py` 同判据；表驱动 18 页预期块数与 15 个概览组件预期块数，块缺失、改类名、丢动作或出现未登记组件文件都红；回放 4 例（抹 Links `empty-label`、抹 GuestNetwork `#extra`、抹 NetSettings `empty-clickable`、抹 OverviewAppsCard `router-link`）。
- `python docs/design/audit-2026-12-31-u1/audit.py --selftest`：`TOTAL page-level C2=36 action=36`、`overview: total=15 action=15`；4 条回放全部命中预期（C1 1→0、GuestNetwork True→False、NetSettings ListTable True→False、WiFiC3 读数不变）。
- 门禁：`scripts/ci_local.sh --only frontend-types` PASS（31s）；`--only frontend-tests` PASS（9s，44 文件全过）。
- 220 机侧两档验收（2027-01-02，线上 `26.15.5 / git 6bb9127bd / web_git 6bb9127bd`，Playwright 2560×1440 与 1440×900）：18 页自然态 + 强制全量 API HTTP 500 失败态各 1 张，共 72 张；自然态可见空态 12 块（9 页）全部带可点动作（`naturalNoAction=0`），其余 9 页 220 现网无空条件、由 `pageEmptyAction.test.ts` 静态闸覆盖 36/36 与概览 15/15。证据在本机 `target/u1-26155/`，截图不提交。出口判据满足，待验收。

## 8 U1-F3 落地（2026-12-31）

**口径**
- C3 判「页面取数失败」这一类异常态：错误块条件命中 `loadError` / `load_error` / `requestError` / `historyError` / `recordsError` / `sqmError`，块内必须有真实可点控件（`<button>` / `<router-link>` / `<n-button>`），点击调用本页刷新/重取函数；Links / Rules 的读失败由 `ListTable` 空态动作 `common.retry` 承接并执行 `refresh()` / `empty_action()`。
- 不纳入 C3 机核：表单提交类错误（`formError`、`createError`、`updateError`、`stepError`、`cfgError`）与逐项诊断（`item.last_error`、`historyTarget.last_error`、`sqm.config.last_error`、`snapshot.server.last_error` 等）；这些在同屏由保存/创建/查询主控件或所在行操作承接。Gateway 的 `status.last_error` 额外补了内联重试，不计入 21 块。

**逐页落点（18 页，取数错误块 21 / 带下一步 21）**

| 页面 | 块数 | 错误块与重试动作 |
| --- | --- | --- |
| Overview | 1 | 新增 `loadError`（`get_sysinfo` 失败时置 `errorText`）+ `n-alert` 内联重试 `refresh()`；`PageFresh` 补 `@refresh="refresh"` |
| Links | 0 | 读失败沿用 `ListTable` 空态：`linksOk=false` 时 `:empty-label` 为 `common.retry`、`:empty-clickable="!linksOk"`，`@empty-action="refresh"` |
| LinkDetail | 1 | 新增 `loadError`（`links` rejected 时记录并置空 `link`，避免误显示「不存在」）+ 页级 `n-alert` 内联重试 `refresh()`；`v-if/v-else` 改 `loadError` / `!link && !loading` / shell 三支 |
| LinkQuality | 3 | `loadError`（`links` 或 `quality` rejected）、`historyError`、`recordsError` 三块内均补 `<button class="list-act">` 调 `load()` |
| LinkSettings | 1 | `loadError` 块内补重试 `load()` |
| NetSettings | 2 | 新增 store 失败派生 `loadError`（`store.loadState === "failed"`）+ 页级告警内联重试 `refreshAll`；`refreshAll` 改为并行 `store.UPDATE_INFO()` + `loadSqm()` 并用 `allSettled`，`onMounted` 走同一入口，`loadSqm()` 开头清 `sqmError`；`sqmError` 块内补重试 `loadSqm()`；`PageFresh` 补 `@refresh="refreshAll"` |
| WanQuality | 3 | `loadError`（`load()`）、`historyError`（`load_history()`）、`recordsError`（`load_records()`）三块内补重试按钮 |
| WanFailover | 1 | `loadError` 块内补重试 `load()` |
| Speedtest | 1 | `loadError` 块内补重试 `refresh()` |
| Topology | 1 | 新增 computed `loadError`（`ifaceNodeStore.loadState === "failed"` 或 `linkDiagStore.load_state === "failed"` 或 `lldpStore.load_state === "failed"`）+ 页级告警内联重试 `refresh_all`；`onMounted` / `refresh_all` 对 `ifaceNodeStore.UPDATE_INFO()` 补 `.catch(() => {})` 防未处理 rejection |
| RuleChain | 1 | `requestError` 块内补重试 `runTrace()`（`:disabled="loading"`） |
| Rules | 0 | 读失败由 `ListTable` 空态动作承接：`empty_action_label` 在 `error.value` 时返回 `common.retry`，`empty_action()` 在 `error.value` 时 `void refresh()` |
| Guard | 1 | `loadError` 块内补重试 `refresh()` |
| Capture | 1 | `loadError` 块内补重试 `refresh()` |
| WifiGuestAp | 1 | 已有内联重试 `load()`（样板，保持不动） |
| GuestNetwork | 1 | `loadError` 块内补重试 `load()` |
| Config | 1 | `load_error` 块内补重试 `reload()` |
| Gateway | 1 | `load_error` 的空态重试按钮改走 `retryAll`（吞掉 rejection，避免未处理错误）；`status.last_error` 告警块内补重试 `retryAll`；`PageFresh` 补 `@refresh="retryAll"` |

**常驻闸与验证**
- 新增 `landscape-webui/src/lib/ui/pageErrorNextStep.test.ts`（进 `frontend-tests`）：与 `audit.py` 同判据，按 18 页表驱动取数错误块数（共 21 块）与块内真实控件标签；Links / Rules 单独断言 `ListTable` 读失败动作与 `common.retry` 分支；回放 6 例（抹 LinkQuality / Overview / Topology / NetSettings 重试按钮、抹 Links `empty-clickable`、Rules 失败态返回非重试文案）均会红。
- `python docs/design/audit-2026-12-31-u1/audit.py --selftest`：`TOTAL page-level C2=36 action=36`、`TOTAL page-level C3=21 action=21`、`overview: total=15 action=15`；新回放全部命中（WifiGuestAp / Overview C3 `(1, 1) -> (1, 0)`）。
- 门禁：`scripts/ci_local.sh --only frontend-types` PASS 35s；`--only frontend-tests` PASS 9s（45 文件全过）。
- 220 机侧两档验收（2027-01-02，同上）：失败态 18 页均有带内联重试的错误块；`errorNoAction=6` 逐条归因为两档各 1 条 WanQuality/WanFailover 环境提示（本机无 ping）与 NetSettings SQM 空白占位（同页有 `add-err` 重试），非 C3 缺口；RuleChain 填源/目的字段后再点「开始解读」可触发 `rc-state-alert`（含 `重试`，两档 0 pageerror）；Topology 强制 500 的 1 个未处理 rejection 已由 U1-F4 修掉（NetFlow 挂载两路 `.catch` + topologyMetrics 内部吞错），web-only 部署后两档失败态 `pageErrors=0` 且 `.topo-alert` 含重试；C3 21/21 静态闸 + 18 页失败态机侧通过。证据在本机 `target/u1-26155/`，截图不提交。待验收。
