# 26.8.7 / 26.8.8 / 26.8.10 接线拆入口 / 出口 + Flow 悬空出口只读审计

- 采集时间：2026-12-21
- 目标：220 实机 `https://10.0.0.220`
- 脚本：`verify.mjs`（接线与 Flow 三档）、`verify-dangling.mjs`（悬空黄条三档）
- 结果：`ui-results.json`、`dangling-results.json`（含 `/api/version`、四条应用 `/connection` 快照、`/flow/rules/audit` 返回与三档渲染数据）
- 截图：`apps-{1440,760,390}.png`、`flow-{1440,760,390}.png`、`flow-dangling-{1440,760,390}.png`

## 结论

截图与结果取自 `26.8.10`（`git=6bfd5765`、`web_index_sha256=16b55f2518777350…`）。

| 项 | 1440 | 760 | 390 |
|---|---|---|---|
| 页面横向溢出 `page_overflow_px` | 0 | 0 | 0 |
| 标黄事实行 | 2 | 2 | 2 |
| 悬空黄条高度（夹具 2 条 + 1 条 Netns） | 40 | 62 | 146 |
| 悬空黄条去掉夹具后是否消失 | 是 | 是 | 是 |
| console error / pageerror | 0 | 0 | 0 |
| 4xx / 5xx | 0 | 0 | 0 |

四张应用卡渲染的实际读数（1440 档）：

- mihomo：入口 `1053 tcp+udp、7891 tcp+udp、9095 tcp · 仅本机`，出口 `mihomo-tun · 接线在用`
- sing-box：入口 `1054 tcp+udp、7892 tcp、9096 tcp · 仅本机`，出口 `singbox-tun · 应用未开启 TUN`（不标黄）
- Tailscale：入口 `41641 udp、58847 tcp、60132 tcp · 全部网卡`（标黄）
- ZeroTier：入口 `9994 tcp+udp、22076 udp、54133 udp · 全部网卡`（标黄）

`singbox-tun` 不存在不是缺陷：220 上 `/root/.ostium/apps/sing-box/profile.json` 为 `"tun_enabled": false`，sing-box 本就没开 TUN，网卡不该存在。26.8.7 的判据只看「网卡在不在」，把它误报成缺陷；26.8.8 让后端 `connection` 带回 `tun_enabled`，网卡不在且应用关着 TUN 时出口态置 `disabled`、文案写「应用未开启 TUN」，且不计入告警。真实缺陷（开了 TUN 但网卡没建起来）仍是 `missing` 并标黄。

## 26.8.10：黄条此前是死代码

220 真机 `/api/v1/flow/rules/audit` 回的是 `{ "data": { flows, unchecked_targets, dangling } }`；`get_flow_audit()` 直接返回响应体，`Flow.vue` 又读 `audit.value.dangling`，于是 `dangling` 恒为 `undefined`，`v-if="dangling.length"` 永不成立——26.8.7 交付的黄条在真机上从来没渲染过。后端 4 条单测全绿、三档截图也「正常」，是因为单测喂的是解包后的对象，而真机 `dangling` 本来就为空。

修法：抽出 `lib/flow/audit.ts` 的 `unwrap_audit(body)`，兼容 `{ data }` 信封与裸体两种形状，`get_flow_audit()` 走它；补 3 条单测钉住信封形状（`26.8.10`）。

## 悬空黄条怎么取的证

真机 `dangling=[]`，不伪造生产数据、也不改 220 的 Flow 与 WAN link，改用 `verify-dangling.mjs` 在浏览器层拦截 `**/api/v1/flow/rules/audit`，喂一份两条的夹具（`#7 wan-ghost0 · 网卡不在主机上`、`#8 ens99 · 链路已不存在`，另 1 条 Netns 计入「暂无法核对」），整段只发 GET。

- 三档黄条都出现了，文案与条数正确：`出口审计 · 2 个出口指不到地方 · #7 … · #8 … · 另有 1 个 Netns 出口暂无法核对 · 只提示，不改配置`。
- 杠掉拦截后重载页面，黄条消失（`banner_gone_after_unroute=true`），证明它由接口数据驱动、不是写死的。
- 三档横向溢出均为 0；390 档自动换成竖排（40 → 146px），未挤爆卡片。

## 限制

- 26.8.7 部署时 `/api/version` 的 `git=unknown`（构建副本直接跑 cargo、未注入 `LANDSCAPE_GIT_SHA`）；26.8.8 起构建注入该变量，`git=6bfd5765` 已可核对。
- 悬空黄条是**夹具**触发，不是生产数据；真机上目前确实没有悬空出口，`dangling-results.json` 的 `baseline` 记录了 `flows=0 / dangling=0`。
- 截图顶部可能带后台更新检查接口的既有提示，与本次改动无关。
