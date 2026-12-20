# 26.8.7 接线拆入口 / 出口 + Flow 悬空出口只读审计

- 采集时间：2026-12-21
- 目标：220 实机 `https://10.0.0.220`
- 脚本：`verify.mjs`（Playwright，`node verify.mjs`，需能解析 `@playwright/test`）
- 结果：`ui-results.json`（含 `/api/version`、四条应用 `/connection` 快照、`/flow/rules/audit` 返回与三档渲染数据）
- 截图：`apps-{1440,760,390}.png`、`flow-{1440,760,390}.png`

## 结论

| 项 | 1440 | 760 | 390 |
|---|---|---|---|
| 页面横向溢出 `page_overflow_px` | 0 | 0 | 0 |
| 标黄事实行 | 3 | 3 | 3 |
| console error / pageerror | 0 | 0 | 0 |
| 4xx / 5xx | 0 | 0 | 0 |

四张应用卡渲染的实际读数（1440 档）：

- mihomo：入口 `1053 tcp+udp、7891 tcp+udp、9095 tcp · 仅本机`，出口 `mihomo-tun · 接线在用`
- sing-box：入口 `1054 tcp+udp、7892 tcp、9096 tcp · 仅本机`，出口 `singbox-tun · 网卡不在`（标黄，应用 running=true 但网卡真不存在）
- Tailscale：入口 `41641 udp、58847 tcp、60132 tcp · 全部网卡`（标黄）
- ZeroTier：入口 `9994 tcp+udp、22076 udp、54133 udp · 全部网卡`（标黄）

Flow 审计返回 `{flows:0, unchecked_targets:0, dangling:[]}`，黄条未被真实数据触发；判定逻辑由 4 条单测覆盖（`unknown_link`、`iface_absent`、健康不报、Netns 计入 `unchecked`），本目录不伪造悬空数据。

## 限制

- 本轮部署 `/api/version` 的 `git=unknown`：在构建副本里直接跑 cargo，未注入 `LANDSCAPE_GIT_SHA`，身份只靠二进制 `sha256=15d902d58614de56…` 锚定。
- 截图顶部可能带后台更新检查接口的既有提示，与本次改动无关。
