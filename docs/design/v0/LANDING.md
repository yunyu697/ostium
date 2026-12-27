# 落地对齐契约（第三步 → 实现）

本文件回答一个问题：**设计稿怎么落成代码而不走样**。稿是真身：`docs/design/v0/screens.html` + `v0.css`。

## §1 三条已拍板

| # | 事项 | 结论 |
|---|---|---|
| 1 | 视觉基线 | `screens.html`（八屏）为唯一视觉基线；`refocus-2026-12-27.html`、`ostium-ia.html` 降为历史，不再作为形态依据 |
| 2 | chip 尺寸 | 保留 **30**（不并入 32）；理由：筛选条与表头同栏时需有视觉重量差 |
| 3 | 家页粒度 | **一对象一页**（5 个对象各一页）；「对象是谁」由 420 面板承载，家页不再按族合并 |

## §2 变量落地（本批只定义，不接入）

| 文件 | 内容 | 来源 |
|---|---|---|
| `landscape-webui/src/styles/v0-tokens.css` | 14 个色令牌 + 4 档圆角 + 12 档字阶 + 字体栈（`--v0-*`） | `v0.css` 的 `:root` |
| `landscape-webui/src/styles/v0-metrics.css` | 外壳三件套、面板/抽屉宽、控件四档、行高阶梯、图形件尺寸、砖内边距 | `v0.css` + `CONTROLS.md` |

**本批未接入 `main.ts`**：两个文件只定义变量，现有 `base.css` / `hig.css` / `theme/hig.ts` 一行未改，页面外观不变。

桥接顺序（下一批做，一次只动一处）：
1. 值替换：`--m3-rail-expanded: 256px` → `var(--v0-rail-w)`；`--m3-card-radius: 14px` → `var(--v0-r-brick)`；`--ostium-accent: #3568d8` → `var(--v0-acc)`；
2. 行高替换：清单行统一到 `--v0-row-list`，砖内表行统一到 `--v0-row-table`，设置字段行统一到 `--v0-row-field`；
3. 最后才换布局骨架（树 288 + 顶条 68 + 砖墙 grid），因为前两步只改数值、不改结构，出问题可单独回退。

## §3 稿码一致性闸

```
node docs/design/v0/tools/parity.mjs      # 退出码 0 = 全一致，1 = 有不一致
```

覆盖 28 项：14 个颜色 + 14 个关键尺寸（左树宽、树牌高、砖圆角、chip 高、树条目高、次/主按钮高、抽屉宽、面板宽、面板栏头/底栏、砖内表头、微柱区、比例条）。

- 值比对前统一展开 `#fff` → `#ffffff`（同一颜色的不同写法不算偏差）。
- **已证伪**：把 `--v0-rail-w` 临时改成 300px，闸输出「左树宽 288px / 300px 不一致」并退出 1；改回后 28 项全绿。
- 后续扩到测量层：起 dev server 后用 puppeteer 读实际渲染的树宽/行高/圆角/字号档，与稿侧同口径比对（本批只做静态文件比对，因为还没换壳）。

## §4 八屏 → 现有落点（候选，需在换壳批次逐个确认）

| 屏 | 落点（现有文件） | 说明 |
|---|---|---|
| T1 总览 | `views/Overview.vue` | 现有 overview 组件组复用，砖墙按 8 块重排 |
| T2 清单（19 页） | `views/Apps.vue`、`views/DeviceManagement.vue`、`views/EnrolledDevice.vue`、`views/Flow.vue`、`views/Alerts.vue`、`views/Config.vue`、`views/RuleChain.vue` 等 | 共用一套清单行 + 540 挤压式抽屉；这是复用收益最大的一批 |
| T3 对象家页（5 页） | `views/Gateway.vue`、`views/Wiring.vue`、`views/DeviceManagement.vue`（单设备）、`views/Apps.vue`（单应用）、`views/Adguard.vue`/`views/Mosquitto.vue`（单服务） | 读数带 150 + 拓扑/健康 330 + 表砖 + 420 面板 |
| T4 设置表单（4 页） | `views/NetSettings.vue`、`views/WanFailover.vue`、`views/Sqm`（如有）、`views/MdnsReflect`（如有） | 字段行 70；危险区必带影响面 |
| T5 单功能（7 页） | `views/WanQuality.vue`、`views/Speedtest.vue`、`views/PowerHealth.vue`、`views/WireGuard.vue`、`views/Frp.vue`、`views/WakeOnLan.vue`、`views/Capture.vue` | 读数 150 + 三线图 356 + 分段统计 |
| T6 可视化（7 页） | `views/Topology.vue`、`views/Wiring.vue`、`views/FlowDetail.vue` | 项目已带 `@vue-flow/core` + `@dagrejs/dagre`，把稿里的百分比坐标落成固定布局，不用力导向 |
| T7 时序（9 页） | `views/SwitchLog.vue`、`views/Alerts.vue`、`views/Capture.vue`、`views/FlowDetail.vue` | 三泳道 24h 落点图 + 事件行 |
| T8 系统（4 页） | `views/Login.vue`、`views/error/*`、`views/About.vue`、`views/Config.vue` | 不带左树，居中单列 |

## §5 数据可得性核对（本批只给候选，字段逐个核对在第 2 批）

> 规则：**没有字段的读数不上线，不用示例值充数**。缺的要么补接口，要么在稿上降级为「暂无」。

| 稿上读数 | 候选来源（`src/api/`） | 状态 |
|---|---|---|
| 出口带宽曲线（60 分钟 25 个聚合点） | `metric.ts`、`iface.ts` | 有候选，需核聚合粒度是否为 2.4 分钟 |
| CPU/内存环、温度/负载/上次重启 | `self_monitor.ts`、`sys.ts` | 有候选 |
| 应用 8 格（占用/状态） | `apps.ts` | 有候选 |
| 分流环（代理 62 / 直连 31 / 阻断 7） | `flow_hits.ts`、`apps.ts` | 需核是否按处置结果分类 |
| 接入设备 Top5 | `lan_device.ts` | 有候选 |
| 待处理 5 条 | `systemAlerts.ts` | 有候选 |
| 24h 命中微柱、经它暴露的端口转发命中 | `flow_hits.ts` + `static_nat_mapping.ts` | **需核**：命中次数是否按时段聚合 |
| 端口转发表 6 行（端口/目标/命中/状态） | `static_nat_mapping.ts`、`upnp.ts`、`portal.ts` | 有候选 |
| 拓扑三节点与全图 9 节点 8 连线 | `wiring.ts`、`systemLldp.ts` | 有候选（LLDP 邻居已有） |
| T4 受影响组 6 行（7 台/21 台/…） | `lan_device.ts`（分组）、`systemWireguard.ts`、`docker.ts` | **需核**：设备分组字段是否存在 |
| T4 回滚 3 版快照 | `systemConfigRevision.ts` | 有候选 |
| T5 分段统计「最差 2 分钟」 | `systemWanQuality.ts` | **需核**：是否保留原始采样点、能否取段内极值 |
| T5 最近 12 条记录（断开/丢包/抖动） | `systemWanQuality.ts`、`systemAlerts.ts` | 有候选 |
| T7 全天 12 条事件 + 三泳道分级 | `systemAlerts.ts` | 需核是否带 severity 与时间戳 |
| T8 最近 3 次登录 | `web_access.ts`、`auth.ts` | 需核 |
| T8 健康检查 6 项 | `platform.ts` + `components/health_check` | 有候选 |

## §6 落地批次

| 批次 | 内容 | 出口判据 |
|---|---|---|
| N11（本批） | 令牌 + 度量常量 + 契约表 + 一致性闸 | `parity.mjs` 28 项全绿且已证伪会红；现有页面外观零变化 |
| N12 | 值替换桥接（树/圆角/强调色/行高），不动结构 | 8 个代表页截图与现网差异只在数值；回退只需 revert 一个文件 |
| N13 | 字段核对：按 §5 逐项打「有字段 / 需新增接口 / 降级为暂无」 | 八屏读数 100% 有来源或已降级，无示例值 |
| N14 | 换壳（树 288 + 顶条 68 + 砖墙 grid）+ T2 清单模式 | 19 个清单页共用一套行与抽屉 |
| N15+ | 按 T3 → T1 → T5/T7 → T4 → T6 → T8 依次换 | 每批只出一屏一族，与稿一一对应 |

## §7 禁止项

1. 组件里出现稿上已有的裸 px（288/68/118/100/70/540/420/16/30/38/40）——一律引用 `--v0-*`。
2. 用示例值/占位符冒充读数（历史上已出过这个错）。
3. 稿改了不回写变量、或变量手改不回写稿——`parity.mjs` 会拦住这一类。
4. 换壳与改数值同批做——两类改动必须分开批次，否则出问题无法定位。
