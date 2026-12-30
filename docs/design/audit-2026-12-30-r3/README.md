# R3 误判治法：A 无据误判 + B 判据本身错（盘点段）

> 口径来源：`TODO.md` R3 行、`docs/design/refocus-2026-12-27.md` §2.1 L1/L2。范围 = 上网 + 安全两区的**状态字段**与**现有判据**。
> 本段只做静态盘点与代码取证，不改产品代码、不改文案；待修项按单项开 `R3-F*`，一项一批。
> 源码基线 `1ee92998`（R2-F2 文档提交）。机侧复现统一在 220 上做；220 当前不可达（`DT-2825`），凡标「待真机」的条目均在 220 恢复后补。

## 0 结论摘要

| # | 结论 | 证据 |
| --- | --- | --- |
| 1 | 上网 + 安全 18 个页面共 **175** 处兜底/占位（机器枚举），其中**伪 0 读数 74**、**伪空态 46**、缺失占位 55 | §1 表 |
| 2 | 后端状态结构体把「未知」显式表达为 `Option`（`WanFailoverLinkView` 6 个、`WanFailoverSnapshot` 6 个、`WanQualitySample` 4 个、`SafeModeStatus` 2 个、`DnsStatus` 4 个）→ 前端必须三态，兜成 0/false 即误判 | §2.1 表 |
| 3 | 已有 **4 处三态样板**可照抄（`healthy === true/false` 其余未知、`loss_pct != null`、`rtt_avg_ms === null` 单独占位、`active_sessions === null` 单独占位） | §2.4 |
| 4 | 实违例 **4 类**（V1 / V2 / V4 / V5）。V3 在 R3-F2 复核时撤销（判重：`?? 0` 只进纵轴尺度，摘要读数本已三态）；V6 在 R3-F4 复核时判死（`rated_mbps` / `overhead` 的 `0` 是后端契约里写明的「未设置」，且 `update_wan_link` 整替，写 0 与缺字段等价） | §2.3 / §4.4 |
| 5 | 判据侧：`LANDING.md` §6.65 判据 12 / 13 原都没有「什么情况下会错」与反例用例 → B 类缺口；同一判据在两处有等价表述（判据 13 与 `audit-2026-12-30-r2/README.md` §3.1 C7、§4.2）。**R3-F5 已补**：两处各两行 + 各一条可回放反例，R2 §4.2 改成指向；补的过程里新闸抓到 1 处真违例（PPPoE 直调 `change_zone`）已修 | §3 / §4.5 |
| 6 | 待修项 7 条进 §4（R3-F1–F7，F4 判死、F5 / F6 / F7 已出代码），按单项批推进；**另记 R3-F9**：`TODO.md` 表结构机核不可行（旧表只能核到 124/145），已由 `scripts/todo_count.py` + `docs` 门禁收口。至此 R3 八项全部收口，余机侧取证待 220 | §4 |
| 7 | R3-F6 的核对口径踩了一次坑：Plan 里「`openapi.json` 中字段 `description`」不能按「顶层有没有 `description`」判——utoipa 对 `Option<组件>` 把描述写在 `oneOf[0]` 的 `$ref` 兄弟位，单值响应结构还被信封内联、根本不在 `components.schemas`。按顶层判会报 72 处「缺」，实际 28 个字段全有；真正的缺口是**描述会被删掉没人发现**，故加 `scripts/check_nullable_docs.py` 接进 `scripts` 门禁 | §4.6 |

## 1 机器枚举方法与读数

枚举只做「数」不做判断：命中即计入，分类按兜底值的语义。

前端（`landscape-webui/src`）：

```
# 兜底 / 占位：?? 0 | ?? '-' | ?? '—' | ?? [] | ?? '' | || 0 | || [] | || '-'
\?\?\s*(?:'-'|"-"|'—'|"—"|0|'0'|\[\]|''|"")\s*|\|\|\s*(?:\[\]|0|'-'|"-")
```

后端（`landscape-webserver/src` + `landscape-common/src`）：

```
# 可空状态字段
^\s*pub\s+\w+:\s*Option<
```

| 页面 | 伪 0 读数 | 伪空态 | 缺失占位 | 合计 |
| --- | --- | --- | --- | --- |
| `views/LinkSettings.vue` | 3 | 10 | 17 | 30 |
| `views/Overview.vue` | 19 | 5 | 0 | 24 |
| `views/Links.vue` | 17 | 4 | 1 | 22 |
| `views/LinkQuality.vue` | 8 | 8 | 6 | 22 |
| `views/NetSettings.vue` | 8 | 1 | 5 | 14 |
| `views/Guard.vue` | 4 | 3 | 7 | 14 |
| `views/LinkDetail.vue` | 3 | 5 | 5 | 13 |
| `views/WanQuality.vue` | 6 | 2 | 2 | 10 |
| `views/WifiGuestAp.vue` | 4 | 2 | 1 | 7 |
| `views/Topology.vue` | 1 | 1 | 5 | 7 |
| `views/WanFailover.vue` | 0 | 2 | 2 | 4 |
| `views/RuleChain.vue` | 0 | 2 | 2 | 4 |
| `views/Rules.vue` | 0 | 1 | 1 | 2 |
| `views/Capture.vue` | 0 | 0 | 1 | 1 |
| `views/GuestNetwork.vue` | 1 | 0 | 0 | 1 |
| `views/Speedtest.vue` / `views/Config.vue` / `views/Gateway.vue` | 0 | 0 | 0 | 0 |
| **合计** | **74** | **46** | **55** | **175** |

> 口径说明：「伪 0 读数」= 用 `0` 填补一个本该「未知」的数值；「伪空态」= 用 `[]` 填补一次取数失败；「缺失占位」= 用 `-` / `—` / `''` 占位（占位本身不违法，只有在同页存在三态表达时才判违例）。计数只用于排优先级，判违例见 §2.3。

## 2 A 类：无据误判

### 2.1 后端状态字段的来源与可空性

| 结构 | 字段 | 来源 | 可空语义 | 出处 |
| --- | --- | --- | --- | --- |
| `WanFailoverLinkView` | `healthy` / `loss_pct` / `rtt_avg_ms` / `jitter_ms` / `last_probe_ts` / `last_error` | 探测采样落盘后的最近一条 | `healthy: None` = **尚未探测**，不是「不健康」 | `landscape-webserver/src/system/wan_failover.rs:131–143` |
| `WanFailoverSnapshot` | `primary_link_id` / `active_link_id` / `state_since` / `last_switch_ts` / `last_switch_reason` / `active_sessions` | 切换状态文件 + 会话计数 | 全可空；`active_link_id: None` = 没有出口在跑 | `wan_failover.rs:158–177` |
| `WanQualitySample` | `rtt_avg_ms` / `rtt_min_ms` / `rtt_max_ms` / `jitter_ms` | 探测采样 | 可空（失败或无样本） | `wan_quality.rs:99–102` |
| `WanQualityTargetView` | `latest` / `last_error` | 同上 | `latest: None` = 这一个目标还没出过样本 | `wan_quality.rs:106–114` |
| `WanQualitySnapshot` | `updated_at` | 快照写入时间 | 可空 = 还没有快照 | `wan_quality.rs:118–121` |
| `SafeModeStatus` | `session` / `outcome`（另 `applied_revision` / `backup_revision`） | `/root/.ostium/safe-mode/` 下的会话与结果文件 | `session: None` = 没有进行中的会话 | `safe_mode.rs:52–73` |
| `DnsStatus` | `tcp_error` / `doh_error` / `last_error` / `advertised_doh` | 运行时观测 | `None` ≠「无错误」，须与 `enabled` 一起读 | `landscape-common/src/dns/status.rs:25–30,59` |
| `CaptureSnapshot` | `ended_at` | 抓包会话元数据 | 可空 = 仍在跑 | `capture.rs:51,76` |

> 本表的「可空语义」列已写进 API 契约（R3-F6，落点与核对口径见 §4.6）：28 个可空字段在代码里都有字段级 `///`，utoipa 带进 OpenAPI，`scripts/check_nullable_docs.py` 钉住不许删。结构名与代码真身有两处不对应，以 §4.6 为准（`DnsStatus` → `FlowDnsStatus` + `DnsServiceStatus`；`CaptureSnapshot.ended_at` → `CaptureMeta.ended_at`）。

### 2.2 前端都已经把「未知」当成了什么

| 写法 | 语义后果 | 出现处（代表） |
| --- | --- | --- |
| `mbps(rate?.down ?? 0)` | 速率没有 → 页面显示 `0.0 Mbps`，与「链路空闲」不可区分 | `views/Links.vue:184–185,221–222,255–256,284–285`；`LinkDetail.vue:381–382`；`Overview.vue:166` |
| `(latest.value.loss ?? 0) >= thr` | 没有采样 → 判成 0% 丢包 → 落在「正常」分支 | `views/LinkQuality.vue:126–127` |
| `summary?.rtt_max_ms ?? 0` | **撤销**：这一行只进 `yMax` 纵轴尺度，不出读数；摘要读数 `peakText` 本来就有 `rtt_max_ms === null → sum_peak_none` 分支 | `views/LinkQuality.vue:158–159`（原判记错，R3-F2 复核撤销） |
| `Number(x) || 0` | 字段非数字 → 当 0 参与求和/排序 | `views/Overview.vue:199,237,382,424,432,583` |
| `dkNet.status === "fulfilled" ? (dkNet.value ?? []) : []` | 取数失败与「真的空」同形 | `views/Links.vue:399` |
| `l.rated_mbps = draft.ratedMbps ?? 0` | **写入侧**：用户没填限速 → 提交 0 | `views/LinkSettings.vue:485` |

### 2.3 违例清单（V，判定为违例，不是「待核」）

| ID | 违例 | 后果 | 修法（唯一） |
| --- | --- | --- | --- |
| V1 | 速率读数 `rate?.down ?? 0`（6 文件多处，见 §2.2 首行） | 无读数与 0 速率同形，用户以为链路在跑但没流量 | 读数三态：`null` → 显式「未知」占位，且不给 0 的条形长度；`0` 才画空条 |
| V2 | `loss ?? 0` 参与阈值判定 | 未探测被判「正常」，掩盖故障 | 阈值判定前先判 `null`，三态里「未知」不落 good/bad 任一支 |
| V3 | ~~`summary?.rtt_max_ms ?? 0` 伪造 0 ms 读数~~ **撤销（R3-F2 复核判重）** | — | — |
| V4 | `Number(x) || 0` 求和 | 字符串/缺失被当 0，汇总不可信 | **任一项未知 → 合计整体未知**（不给「已知部分」的偏小值），由 `lib/network/aggregate.ts` 一处定义 |
| V5 | `?? []` 抹平取数失败 | 失败显示空列表，用户以为本来就没有 | 失败与空分开：失败给「读不到」文案、空给空态；派生表在源失败时给 `—` 而不是 `0` |
| V6 | ~~表单提交 `draft.ratedMbps ?? 0`~~ **撤销（R3-F4 判死）** | —（后端契约里 `0 = unset`，见 §4.4） | — |

### 2.4 合规样板（照这四处抄）

| ID | 样板 | 出处 |
| --- | --- | --- |
| P1 | `healthy === true` → 成功色；`healthy === false` → 错误色；其余落「未知」文案，不落任一色 | `views/WanFailover.vue:434–441` |
| P2 | `target.latest?.loss_pct != null` 才进 100% / 降级判定 | `views/WanQuality.vue:343–356` |
| P3 | `item.rtt_avg_ms === null` 单独占位，不参与缩放 | `views/WanQuality.vue:402–404` |
| P4 | `snapshot.active_sessions === null` 显示「未知」，不显示 0 | `views/WanFailover.vue:563–569` |

## 3 B 类：判据本身错

### 3.1 现有判据与缺口

| 判据 | 定义处 | 有「什么情况下会错」 | 有会红反例 | 缺口 |
| --- | --- | --- | --- | --- |
| §6.65 判据 12（冲突消解写在存储层或页面） | `docs/design/v0/LANDING.md:2285` | **已补**（R3-F5）：页面自拼校验只覆盖自己那条路，第 N+1 个入口天然绕过 | **已补**：`lib/network/zoneChangeSingleExit.test.ts`（先红 1 红 2 绿 → 后绿 3 绿） | 无 |
| §6.65 判据 13（会不会锁在外面由后端从内核事实推） | `LANDING.md:2289` | **已补**（R3-F5）：mask 不按 `prefix_len` 收敛 → `/24` 内的源被判「不会断线」 | **已补**：`prefix_contains` 改坏 `u32::MAX << (32-len)` → 1 红 1 绿 → 复原 2 绿 | 无 |
| UFA 静态契约（P0/P1/P2） | `ui-feature-audit` lint + 提交钩子 | 无（判据只写「不许」，不写「什么时候会漏」） | 无 | 缺两条 |
| §6.65 判据 14（读数三态：拿不到读数不等于 0） | `LANDING.md:2289` | 有（「会错」写的是 `ingress_bps: null` + `?? 0`） | 有（`rate.test.ts`：改坏 → 5 例红，复原 → 10 例绿） | 无——判据 12/13 的补齐样板 |
| 同一判据多处定义 | 判据 13 曾在 `LANDING.md` 与 `audit-2026-12-30-r2/README.md` §3.1 C7 / §4.2 各写一遍 | — | — | **已修**（R3-F5）：R2 §4.2 改成指向 `LANDING` 判据 13，只留落点；C7 行补「均已收敛」 |

### 3.2 反例用例的格式（本段立）

每条判据在 `LANDING` 的定义处追加两行：

```
- 会错：<具体输入/状态组合> → <会得出的错结论>
- 反例：<用例文件:用例名>（先红：<改坏什么>；后绿：<改回后读数>）
```

**判违规之前先读契约（R3-F4 立）**：判「前端伪造读数」之前，先去后端找这条字段的契约条文（类型、上限校验的错误文案、默认值单测、更新是整替还是 patch）。契约明文把某个值定义成「未设置」（例如 `rated_mbps: u32` 的 `0`、SQM `overhead: u16` 的 `0`），前端写这个值**不是伪造**；只有契约里该值有真实含义、或前端拿 0 替代「没读到」时才算违例。凭「0 看起来像真值」下结论，代价是整批白做。

## 4 待修项（R3-F*）

| ID | 内容 | 出口判据 | 依赖 |
| --- | --- | --- | --- |
| R3-F1 | V1 速率读数三态：链路列表 / 链路详情 / 概览三处，未知不画 0 | 三处页面在「无速率」时显式「未知」，`0` 只表示真空；纯函数单测覆盖三态 | 无（2026-12-30 已完成代码，落点见 §4.1；页面级取证待 220） |
| R3-F2 | V2 质量判定三态：未探测 / 缺丢包不落 good，也不冒充 0%（V3 复核后撤销） | `LinkQuality` 顶条灯对 `null` 走未知档，`ok` 只在两项都有且都低于阈值时出现；单测覆盖组合 | 无（2026-12-30 已完成代码，落点见 §4.2；页面级取证待 220） |
| R3-F3 | V4 + V5 汇总与列表：非有限数不进求和，取数失败与空态分开 | 概览求和「任一未知即未知」（分流占比直接置不可用并写原因）；列表失败态与空态文案不同；派生表源失败给 `—` | 无（2026-12-30 已完成代码，落点见 §4.3；页面级取证待 220） |
| R3-F4 | V6 表单侧推断：未填不写 0 | 先核后端契约：契约把 0 定义成「未设置」则写 0 合规；有真实含义或拿 0 顶替「没读到」才算违例 | 已完成（2026-12-30 **判死为不成立，不改代码**：`rated_mbps: u32` 上限校验原文「must be 0 (unset) or at most 100000」、默认值单测 `isp_and_rated_mbps_default_to_unset`、`update_wan_link` 走整替 → 写 0 与缺字段等价；同族 SQM `overhead` 的 `if overhead > 0` 与 `upload/download_kbps` 的 `<= 0 守卫`、Guard 的区间校验均合规。取证表见 §4.4） |
| R3-F9 | `TODO.md` 表结构机核不可行 | 脚本计数 = 表头；列数异常行判红 | 已完成（2026-12-31）：异常不止「状态黏进上一列」——R1-F3 整行断成 3 条物理行（格内 `t` 被写成 TAB）、N42 行尾与 N37 整行并成一行、7 处格内 `|` 未转义、N39a/N39b/N55 状态前缺分隔符；合计 148 行、异常 8 行、N37 整条旧表查不到。修好后按状态词核到 148/148（旧表只到 124/145）。闸为 `scripts/todo_count.py`（列数 / 状态列词头 / 3 列表按段归属；`--self-test` 5 例回放，`--write` 出表头）+ `docs` 门禁；回放表头改 147 → 红，复原 → 绿 |
| R3-F7 | V4 的下一层：`lib/overview.ts` 的 `sumIfaceStats` / `toIpRates` 仍逐口 `\|\| 0`（hero 合计与带宽曲线、目标排行的源） | 未读到某口的读数时，合计与曲线不再用 0 补位；缺口在曲线上画成断点而不是掉到 0 | 已完成（2026-12-31）：`TrafficSample.down/up`、`IpRate.down/up` 改可空；合计走 `numOrNull` + `sumOrNull`；曲线三原语按缺口断段；排行分母改按该 IP 自己的读样数。见 §4.7 |
| R3-F5 | 判据 12 / 13 补「会错 + 反例」，并去掉重复定义 | `LANDING` 两处各有两行；`audit-2026-12-30-r2` §3.1/§4.2 改为指向；`lint_docs.py` 通过 | 已完成（2026-12-30）：判据 12 补「第 N+1 个入口天然绕过」+ 闸 `zoneChangeSingleExit.test.ts`；判据 13 补「mask 不按前缀收敛」+ `prefix_contains` 回放（1 红 1 绿 → 复原 2 绿）；R2 §4.2 改指向。副产品：闸当场抓到 `views/NetSettings.vue` 直调 `change_zone`，已一并收敛。见 §4.5 |
| R3-F6 | 后端字段来源标注：§2.1 八张结构的可空语义写进 OpenAPI 描述 | `openapi.json` 中上述字段 `description` 含「可空 = 什么」；`frontend-types` 重生后类型注释可见 | 已完成（2026-12-31）：28 个可空字段全部带字段级 `///`，重生的 spec 里逐个有 `description`（组件与信封内联两条路径都核过）；新增闸 `scripts/check_nullable_docs.py`（`scripts` 门禁，删一行 `///` 即红）。见 §4.6 |

> 顺序建议：R3-F2 → R3-F3 → R3-F5 → R3-F6 → R3-F4（R3-F4 要先核后端字段缺省语义）。

### 4.1 R3-F1 落点表（速率读数三态）

| 件 | 落点 | 说明 |
| --- | --- | --- |
| 判据原语 | `landscape-webui/src/lib/links/rate.ts`（新建） | `rateReading` 三态（unknown / zero / value）+ `rateText` / `ratePairText` / `rateWithUnit` / `rateSortValue` / `compareRate`；`null` / `undefined` / `NaN` / 负数 → unknown，四舍五入后为 0 才算 zero |
| 单测 | `landscape-webui/src/lib/links/rate.test.ts`（新建，10 例） | 三态、帧口径（`862` / `42.6` / `1.2G` / `0`）、单侧未知、两侧未知、未知不进排序前排 |
| `/links` 列表 | `views/Links.vue` | 删本地 `mbps` / `bwText`；行内 `bw: rateSortValue(rate?.down)`、`bwText: ratePairText(rate?.down, rate?.up)`；`LinkRow.bw` 改 `number \| null`；排序改 `compareRate(a.bw, b.bw, sortedDesc)` |
| `/links/:id` 详情 | `views/LinkDetail.vue` | `rate` 改 `{ down: number \| null; up: number \| null }` 且初值 `null`；取数失败 / 无命中口 / 命中但缺字段一律 `null`（原写 `0`）；读数带用 `downReading.text` 且未知时不出单位；拓扑边用 `rateWithUnit` |
| 概览 | `views/Overview.vue` + `components/overview/OverviewEgressCard.vue` | 已合规（`down === null ? "—"` 与 `bps === null → "—"`），本批不改；`pickRateScale(Math.max(down ?? 0, …))` 只影响单位档位、不产出读数文案，判为可接受兜底 |

**兜底点读数（改前→改后，同一正则）**：`views/Links.vue` 22 → **10**、`views/LinkDetail.vue` 13 → **11**；剩下的命中都是计数累加种子（`(map.get(k) ?? 0) + 1`、`dev.online ? 1 : 0`）也不是读数，本批不动。
**门禁读数（R3-F1）**：`--only frontend,frontend-types,frontend-tests` PASS 19s / 35s / 8s；prettier 已过（4 文件）。
**红→绿回放**：把 `rate.ts` 的两处 `return UNKNOWN;` 换成写 0 → `vitest run src/lib/links/rate.test.ts` **5 例红**（三态 1 / 单侧未知 2 / 排序 1 / 两侧未知 1）；`cp -f` 复原 → **10 例绿**。判据由此有了可回放反例，不是「跑绿就算过」。

### 4.2 R3-F2 落点表（质量判定三态）

| 件 | 落点 | 说明 |
| --- | --- | --- |
| 判据原语 | `landscape-webui/src/lib/links/quality.ts`（新建） | `qualityTone(sample, thresholds)` 返回 `idle / ok / warn / bad`：没样本、缺 RTT、缺丢包、非有限数 → `idle`；`ok` 要求 RTT 与丢包**都在**且都低于阈值；阈值取 `>=` 算超。另给 `qualityNowKind` 选文案键 |
| 单测 | `landscape-webui/src/lib/links/quality.test.ts`（新建，8 例） | 缺丢包不判绿（V2 正题）、缺 RTT、非有限数、好坏两向、阈值撞线、缺项组合永不为 ok、文案键选择 |
| 页面 | `views/LinkQuality.vue` | `nowTone` 改调 `qualityTone(latest, history?.thresholds)`（原 `loss ?? 0 >= thr` 会把缺丢包判成绿档）；`nowText` 按 `qualityNowKind` 三分支，新增 `now_partial` |
| 文案 | `i18n/{zh,en}/link_quality/index.ts` | `now_partial`：「现在 {rtt}ms · 丢包未采到」/「Now {rtt}ms · no loss sample」——不再拼出「丢包 —%」 |
| 撤销 | `summary?.rtt_max_ms ?? 0`（原 V3） | 复核为纵轴尺度兜底、不产读数；摘要读数 `peakText` 本已三态 → 判重撤销，不动代码 |

**红→绿回放（R3-F2）**：把 `quality.ts:44` 的 `loss === null → return "idle"` 改成 `return "ok"`（即退回「缺丢包当 0%」）→ `vitest run src/lib/links/quality.test.ts` **2 例红**（「缺丢包不许当 0 判成正常」「缺一项的任意组合都不会是 ok」）；`cp -f` 复原 → **8 例绿**。

### 4.3 R3-F3 落点表（汇总与列表）

| 件 | 落点 | 说明 |
| --- | --- | --- |
| 判据原语 | `landscape-webui/src/lib/network/aggregate.ts`（新建） | `numOrNull`（字符串 / 缺失 / 空串 / `NaN` / 非有限 → 未知）、`sumOrNull`（**任一项未知 → 合计未知**）、`maxOrNull`、`countUnknown`；页面不再各自 `\|\| 0` |
| 单测 | `landscape-webui/src/lib/network/aggregate.test.ts`（新建，7 例） | 数字串照收、空串与非有限数算未知、求和任一未知即未知、空数组无合计、`maxOrNull` 忽略缺项、`countUnknown` 只数未知 |
| 概览 · 出口砖 | `views/Overview.vue` `ifaceBps` | 每口「入+出」改 `sumOrNull([numOrNull(ingress), numOrNull(egress)])`，任一侧缺读数该口给 `—`（原 `(Number(a) \|\| 0) + (Number(b) \|\| 0)`） |
| 概览 · 接入砖 | `views/Overview.vue` `clientRows` | 24h 字节同样改 `sumOrNull`；未知不进 Top5 排行，也不写 0 |
| 概览 · 分流砖 | `views/Overview.vue` `ruleHits` / `splitHitsUnknown` / `splitSegs` / `splitReason` / `splitHits` | 规则命中逐条转可空；**有一条读不到就不画占比**、卡上写「命中数没读到，不按已知部分凑数」（新增 `overview_ext.split_hits_unknown`）；命中合计 `sumOrNull` → 未知 |
| 列表 · 主源失败 | `views/Links.vue` `linksOk` + `emptyTitle` / `emptyHint` | `/wan-link` 列表读不到时空表写「链路清单读不到」（新增 `links.empty.failed_title/hint`），与真空态分开 |
| 列表 · 派生表 | `views/Links.vue` `diagOk` / `lanDevOk` + 四处 `drops:` 与 `hosts:` | 诊断或内网设备取数失败时「今日断开」「在线主机」给 `—`，不再给 `0` |
| 列表 · 状态列 | `views/Links.vue` `wanState(s, statusKnown)` + `RowState` 新增 `unknown` | 状态源失败、或表里没有这条链路 → 状态「未知」（新增 `links.state.unknown`，灯走 warn 档）；原逻辑把这两种情况都写成「待机」，而默认筛选正是「在用」，读失败时整张表会被误筛成空 |
| 撤销 | `Overview.vue:432` `at: Number(rev.created_at) \|\| 0`、`:583` `Math.max(...last_report_time \|\| 0)` | 复核为合规：前者是 `ChangeRow.at` 明写的「0 = 不知道时间」哨兵且有 `stamp(0) → —` 兜底；后者只用来选采样时间戳，全缺时退回 `Date.now()`，两者都不产读数。V4 实违例由 6 处收到 4 处 |

**红→绿回放（R3-F3）**：把 `aggregate.ts` 的 `sumOrNull` 里 `任一项未知 → return null` 改成 `continue`（即退回「缺项当 0」）→ `vitest run src/lib/network/aggregate.test.ts` **1 例红**（「任一项未知，合计就未知」）；`cp -f` 复原 → **7 例绿**。

### 4.4 R3-F4 复核结论（V6 判死：不成立）

原判：「`LinkSettings.vue:485` 把用户没填的限速写成 `0` 提交，等于伪造读数（V6）」。复核后**判死为不成立**，不改代码，理由是三处后端契约与两条同族字段一起看：

| 取证 | 落点 | 读到什么 |
| --- | --- | --- |
| 字段类型与上限 | `landscape-common/src/wan_link/config.rs:56`、`:29`、`:409–413` | `pub rated_mbps: u32`，上限 `MAX_RATED_MBPS = 100_000`；超限报错原文就是「**must be 0 (unset)** or at most 100000」——`0` 是这条契约自己定义的「未设置」 |
| 默认值测试 | `landscape-common/src/wan_link/config.rs:560–564` | `isp_and_rated_mbps_default_to_unset()` 断言 `config.rated_mbps == 0`：缺字段与写 `0` 后端结果等价 |
| 更新语义 | `landscape-webserver/src/services/wan_link.rs:129–143` | `update_wan_link` 走 `body.into()` → `WanLinkConfig` 整替，不是 patch；因此「省略字段」与「写 0」下游完全同一结果，省略也不会保留旧值 |
| 前端读侧 | `views/LinkSettings.vue:334,349,364` | 读时 `l.rated_mbps > 0 ? l.rated_mbps : null`，与写侧 `?? 0` 同一口径，两端自洽 |
| 同族 SQM | `landscape-webserver/src/system/sqm.rs:52`、`:192–193`、`views/NetSettings.vue:550–563` | `overhead: u16` 且 `if overhead > 0 { 加 --overhead }` → `0` = 不下发该参数；`upload_kbps / download_kbps` 有 `<= 0 → 报错不提交` 守卫，未填根本走不到提交 |
| 同族 Guard | `views/Guard.vue:241–243`、`:273–278` | 提交体直传表单值；`bantime 60–2592000 / findtime 60–86400 / maxretry 2–20` 越界即不可提交，`?? 0` 只出现在「改没改」比较里 |

**由此定下复核口径（写进 §3.2）**：判「前端伪造读数」之前，先去后端找这条字段的契约条文；**契约明文把某个值定义成「未设置」（如 `0`），前端写这个值就不是伪造**，判据不许按「0 看起来像真值」直接下结论。V6 作废，实违例降为 4 类（V1 / V2 / V4 / V5）。

**留下的真缺口**：`set_iface_config` 的 8 处 `store.upsert(...).await.unwrap()`（release `panic=abort` 下 DB 失败整进程退出）仍是未修项，不在本批范围。

### 4.5 R3-F5 落点：判据 12 / 13 的会错与反例

**判据 12（消解写在存储层或页面可见处）**

- 会错写的：页面自拼校验只覆盖自己那条路，新增入口/脚本/页面里直调写接口都不经过它。
- 实测违例（本批当场抓到，已修）：`views/NetSettings.vue` 建 PPPoE 后 `await change_zone({iface_name: pppoeAttach, zone: wan})` —— 跳过预演与断线确认；后端 409 时链路已建、口没划过去，页面只弹通用「创建失败」。
- 修法：`const { submitZoneChange } = useZoneChange();` → `const zoned = await submitZoneChange({ ifaceName, zone })`；`zoned === false`（操作员取消断线确认）时不静默，`message.warning(t("netset.pppoe_zone_skipped"))` 明说「链路已建、口没划到 WAN，可在链路详情里再改区域」。i18n 新增 `netset.pppoe_zone_skipped`（zh/en）。
- 反例闸：`landscape-webui/src/lib/network/zoneChangeSingleExit.test.ts` 三条——只 `lib/network/zoneChange.ts` 引用 `change_zone`、只它引用 `preview_zone_change`、三个入口都经 `useZoneChange().submitZoneChange`。
  - 先红（修前）：1 红 2 绿，红在第一条，`Received ["lib/network/wiring.ts", "lib/network/zoneChange.ts"]`。
  - 后绿（修后）：3 绿；连带 `zoneChange.test.ts` 5 绿，共 8 绿。

**判据本身也要防误判（本批第二次踩到）**：闸第一版按「文件里出现 `change_zone(`」判，`lib/network/wiring.ts` 注释里的 `change_zone(Wan)` 被当成调用 → 误报；另外 `api/network.ts` 自身的 `changeZone as change_zone` 也被算成引用。口径改成：只认 `import {…} from "@/api/network"` 里的名字，且排除转出口本体 `api/network.ts`。改后 `wiring.ts` 不再报。

**判据 13（锁在外面由后端从内核事实推）**

- 会错写的：`prefix_contains` 退化成地址全等（`mask` 不按 `prefix_len` 收敛）→ `/24` 内请求源不算承载 → 判定「不会断线」→ 操作员一点保存就失去面板访问；反之拿配置库旧前缀算会误拦正常操作。
- 反例回放（`cargo test -p landscape --lib prefix_contains`，在 `/home/tyler/landscape-build`）：
  - 基线：2 绿（`prefix_contains_matches_ipv4_inside_and_outside`、`..._ipv6_and_rejects_cross_family`）。
  - 先红：把 v4 的 `let mask = if len == 0 { 0 } else { u32::MAX << (32 - len) };` 换成 `let mask = u32::MAX;` → `assertion failed: prefix_contains(iface, 24, "10.0.0.77")`，1 红 1 绿。
  - 后绿：复原 → 2 绿。

**去重**：`audit-2026-12-30-r2/README.md` §4.2 的「消解策略」段落原先与 `LANDING` 判据 13 同义重复，改成一句指向 + 只留落点；§3.1「另两个入口直接调 API」行补「均已收敛到唯一出口（R2-F2）」，并把 PPPoE 建链的「仍直调、由后端兜底」更新为「R3-F5 已收敛」。
### 4.6 R3-F6 落点：可空语义写进 API 契约

**结构名与代码真身不是一对一**（先对齐，再动手）：§2.1 的 `DnsStatus` 在代码里拆成 `FlowDnsStatus`（`tcp_error` / `doh_error` / `last_error`）与 `DnsServiceStatus`（`advertised_doh`）；`CaptureSnapshot.ended_at` 的真身在 `CaptureMeta`（`CaptureSnapshot` 只装集合）；`SafeModeStatus.session` 的可空语义落在 `SafeModeSession` 两字段上。

| 件 | 落点 | 写了什么 |
| --- | --- | --- |
| 链路探测 | `landscape-webserver/src/system/wan_failover.rs` | `WanFailoverLinkView`：`healthy`「`null` = 尚未探测，不是不健康」、`loss_pct` / `rtt_avg_ms` / `jitter_ms`（没测到 ≠ 0）、`last_probe_ts`、`last_error`（`null` ≠ 探测成功）；`WanFailoverSnapshot`：`primary_link_id`（`null` = 没配主链路）、`active_link_id`（`null` = 没有出口在跑）、`state_since`、`last_switch_ts`、`last_switch_reason`、`active_sessions`（`null` = 读数拿不到，不等于 0） |
| 质量采样 | `landscape-webserver/src/system/wan_quality.rs` | `WanQualitySample` 四个延迟字段「`null` = 该次没测到」；`WanQualityTargetView.latest`（`null` = 这目标还没出过样本）/`last_error`；`WanQualitySnapshot.updated_at`（`null` = 一次没写过） |
| 安全模式 | `landscape-webserver/src/system/safe_mode.rs` | `SafeModeStatus.session`（`null` = 没有进行中的会话）/`outcome`（`null` = 从没跑过）；`SafeModeSession.applied_revision` / `backup_revision` |
| DNS | `landscape-common/src/dns/status.rs` | `FlowDnsStatus` 三个 error 字段「`null` 只表示没记录错误，不等于健康，要连 phase 一起读」；`DnsServiceStatus.advertised_doh`（`null` = 没在广播） |
| 抓包 | `landscape-webserver/src/system/capture.rs` | `CaptureMeta.ended_at`（`null` = 仍在跑） |

**utoipa 把描述放在哪（这决定「怎么核」）**：字段文档会变成 JSON Schema 的 `description`，但位置分三种——`Option<原始类型>`（如 `Option<i64>`）→ `{"type": ["integer","null"], "description": …}` 在属性顶层；`Option<组件类型>`（如 `latest: Option<WanQualityTargetView>`）→ `{"oneOf": [{"$ref": …, "description": …}, {"type": "null"}]}`，**描述挂在 `$ref` 的兄弟位，不在属性顶层**；信封 `LandscapeApiResp<T>` 里 `data` 是内联展开的，单值响应结构（`WanFailoverSnapshot` / `WanQualitySnapshot` / `SafeModeStatus`）根本不出现在 `components.schemas`，只在各路径的 `data.properties` 里。

**所以「只查顶层 `description`」的脚本必误报**——本批第一版核对脚本就报了「24 个字段 140 处、72 处缺描述」，实际上 140 处里绝大多数是 `frp` / `wireguard` / `wol` / `platform/*/releases` / `power-health` / `AlertDelivery` 的同名字段（`last_error` / `updated_at` / `latest` 全仓大量重名），属于统计口径错，不是缺口。口径改成「按结构名定位 + 接受 `oneOf[0].description` + 单值结构查信封内联处」之后，28 个字段逐个有描述。

**证据（`python3` 读 `landscape-types/openapi.json`）**

- `components.schemas` 内逐个有描述：`WanFailoverLinkView` 6/6、`WanQualitySample` 4/4、`WanQualityTargetView` 2/2、`SafeModeSession` 2/2、`FlowDnsStatus` 3/3、`DnsServiceStatus` 1/1、`CaptureMeta.ended_at` 1/1。
- 信封内联处有描述：`GET /api/v1/system/wan-failover` 的 `data.active_link_id` / `active_sessions` / `state_since` 等、`GET /api/v1/system/safe-mode` 的 `data.session` / `outcome`、`GET /api/v1/system/wan-quality` 的 `data.updated_at`（原文「`null` = 到现在一次都没写过快照」）。
- 不在 §2.1 名单、故未逐字段加：`WanQualityBucketView` / `WanQualitySegmentView` / `WanQualitySummaryView` 的 `rtt_avg_ms` ——这三个结构级文档已写「缺样本时保持 `None`，不拿 0 顶替」，语义在结构层已成立，不重复。

**闸（这条才是重点：描述会被人删掉）**：`scripts/check_nullable_docs.py` 把「哪些结构的哪些字段必须有字段级 `///`」钉成一张表（10 组 / 28 字段），四条判据各写会错：
- 结构或字段找不到 → 红（字段改名、结构删掉都算，逼人来改表，不允许静默跳过）；
- 字段不再是 `Option<…>` → 红（判据前提变了）；
- 字段上方没有 `///`（中间夹 `#[serde(...)]` / `#[schema(...)]` 仍算有）→ 红；
- 只看 `Option` 字段（非可空字段不影响「`null` 怎么读」这条判据）。

接进 `scripts` 门禁（`check_nullable_docs.py --self-test` + 正向），并在 `gates_for_range` 里把这五个 `.rs` 文件同时映射到 `scripts` 面——否则改后端永远不跑 `scripts` 门禁，闸等于没接。
- 自检 5 例：正常绿、缺 `///` 红、属性夹中间仍绿、改非 `Option` 红、结构改名红。
- 真数据回放：删掉 `WanFailoverSnapshot.active_sessions` 的文档行 → `FAIL wan_failover.rs: WanFailoverSnapshot.active_sessions 没有字段级 //////`、`FAIL|scripts|3s`；复原 → `PASS scripts 3s`。
- 门禁读数：`--only check,fmt,frontend-types,scripts,docs` → check 34s / fmt 2s / frontend-types 36s / scripts 3s / docs 0s 全绿。

**类型重生**：`cargo test -p landscape-webserver export_openapi_json -- --ignored --nocapture` + `bash gen_ts_bindings.sh --force`（orval v8.18.0）。产物 `landscape-types/openapi.json` 与 `src/api/**` 均被 gitignore，重生成后 `git status` 看不到，属正常。
### 4.7 R3-F7 落点：概览的合计、曲线与排行都认「读不到」

**这条是 V4 的下一层**：R3-F3 修的是「拿读数的地方」，而 `lib/overview.ts` 是**产生**这些读数的地方——它逐口 `Number(x) || 0`，缺口在这里被抹平成 0，下游再怎么写 `—` 也没用。判据仍是同一句：**flag 缺口的判据不许在下游重复定义**。

| 件 | 落点 | 改成什么 |
| --- | --- | --- |
| 类型 | `lib/overview.ts` 的 `TrafficSample.down/up`、`IpRate.down/up` | `number \| null`：某一秒没读到就是 `null`，不是 `0` |
| 合计 | `sumIfaceStats`、新增 `sumIpStats`、`toIpRates` | 逐项 `numOrNull` 后 `sumOrNull`——**任一口未知则合计未知**（与 R3-F3 的 SUM 判据同一处定义，不另写一套） |
| 均值 | `lib/network/aggregate.ts` 新增 `meanOrNull` | 均值只除**读到的样本数**；一个都没读到 → `null`。求和的「任一未知即未知」不能套到均值上，两者分母语义不同，所以并列成一个并列原语而不是复用 |
| 曲线 | `curveY` / `curveRuns` / `runLinePath` / `runAreaPath` | `curveY` 未知返回 `null`；`curveRuns` 在 `null` 处断段；单点段不画线（避免零长度路径） |
| 峰值 | `peakReading`、`meanReading`，复用 `maxOrNull` / `meanOrNull` | 全未知 → `null`，hero 写「—」不写「峰值 0」 |
| 组件 | `components/overview/BandwidthChart.vue` | 逐段画线与面积；孤立单点画圆点；末点取**最后一个读到的**点（原实现取 `samples[len-1]`，末端缺采样时会把圆点钉在 0 上）；顶部补「N 秒没读到读数 · 曲线在该处断开」（`sysinfo.overview.gap_hint`，zh/en） |
| 排行 | `buildTopTalkers` | 只有 down / up 都读到的一条读数才算样本，分母是该 IP **自己的样本数**；一个样本都没有的 IP 不进榜 |
| 采集 | `views/Overview.vue`、`components/metric/connect/live/DstTopTalkers.vue` | 后者原来自己写了两段 `|| 0` 求和，改走 `sumIpStats` |

**排行分母这个改动的读数变化（如实写出，不是顺手改进）**：`buildTopTalkers` 原先把每个 IP 的累计值除以**窗口长度**，于是「本窗口才出现的 IP」被按整窗摊薄；单测里 6 个各出现 1 次的 IP，尾部合并值从 **50 变 300**（100 + 200）。这是一次语义变化：原来算的是「整窗平均速率」，现在算的是「它在场期间的平均速率」。后者符合这一列的用途（看谁在占带宽），但**口径变了**，所以在单测里写死说明，不留给人猜。

**门禁与回放**
- 单测：`overview.test.ts` 16 例 + `aggregate.test.ts` 10 例 = **26 绿**（新增：缺一口合计未知、缺项不进均值、缺口断段、单点不画线、峰值/均值全未知给 `null`）。
- 红→绿：`sumIfaceStats` 改回 `?? 0` 折平 → **2 例红**（`每口都读到才有合计`、`缺一口不代表那口是 0`）；`curveY` 未知改返回 `200`（画到最底下）→ **1 例红**；各自复原 → **26 绿**。
- 门禁：`--only frontend,frontend-types,frontend-tests` PASS 19s / 28s / 8s（`prettier` 已过）。
- **页面级两档截图待 220 恢复**（与 R3-F1/F2/F3/F5 同批补）。

## 5 复现模板

```powershell
# 前端兜底点重数（改完一批后核对总数下降）
$w = 'C:\Users\Tyler Zhang\Doubao\chats\38457613220875522\landscape\landscape-webui\src'
$rx = [regex]'\?\?\s*(?:''-''|"-"|''—''|"—"|0|''0''|\[\]|''''|"")\s*|\|\|\s*(?:\[\]|0|''-''|"-")'
Get-ChildItem "$w\views" -Filter *.vue | ForEach-Object {
  $n = $rx.Matches([IO.File]::ReadAllText($_.FullName)).Count
  "{0}`t{1}" -f $_.Name, $n
}
```