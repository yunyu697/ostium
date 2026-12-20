# Flow 出口 UI：App TUN 选项移除与错误本地化（26.8.5）

## 结论

`26.8.4` 后端已经拒绝指向未配置 WAN link 的 Flow target，但前端仍把 `mihomo TUN` 追加到出口下拉，并让 `flow_rule.unknown_link_target` 落到英文原文。`26.8.5` 两处一起收口：出口下拉只列已配置 WAN link；保存被拒时显示中文提示，不再把 36 位 link id 暴露给用户。

## 判定口径

- **选项集合**：`/flow` 新建 Flow 的「WAN 网卡」下拉只能来自 `GET /api/v1/services/wan-links` 的持久化链路，不追加任何 app TUN。默认 Flow 的 TUN 展示、列表识别与 `link_label` 能力保留，不影响其它页面。
- **拒绝路径**：前端拿到过期或不存在的 link 时提交，后端返回 400 `flow_rule.unknown_link_target`；前端按 i18n 显示「所选出口链路未配置为 WAN 链路，请重新选择已配置的 WAN 链路」，弹窗保持打开，规则数不增加。
- **不为通过而放宽后端**：验收通过浏览器拦截 `wan-links` 注入假 `mihomo TUN` link 制造真实失败路径，不修改后端校验。
- **三档**：1440 / 760 / 390 均需无页面横向溢出；错误提示与下拉状态可见。

## 代码

- `landscape-webui/src/components/flow/match/FlowTargetRule.vue`：删除 `get_tun_link`、`AppTunLink`、`tun_link` ref 与 TUN 选项注入；`wan_link_opts` 仅由 `wan_link_options(wan_links)` 生成。
- `landscape-webui/src/lib/wan/wan_link.ts`：`APP_TUN_LINK_LABEL`、`set_app_tun_link_id`、`link_label` 保留，用于默认 Flow 展示与列表识别。
- `landscape-webui/src/i18n/zh/flow/error.ts`、`en/flow/error.ts`：新增 `flow_rule.unknown_link_target`。
- `landscape-webui/src/i18n/flow_error.test.ts`：断言中英文案存在且语义正确。

## 220 验收（`26.8.5 / git=a9a7a7860`）

脚本 `verify.mjs` 用 Playwright 登录 220，拦截 `/api/v1/services/wan-links` 注入假 `mihomo TUN` link；在弹窗中选择该出口并保存，随后解除拦截、重载页面复检下拉。

| 用例 | 1440 | 760 | 390 |
| --- | --- | --- | --- |
| 保存被拒提示 | 中文「所选出口链路未配置为 WAN 链路…」 | 同左 | 同左 |
| 弹窗保持打开 | 是 | 是 | 是 |
| 规则数变化 | 0 → 0 | 0 → 0 | 0 → 0 |
| 保存请求 | `POST /flow/rules` 400 | 同左 | 同左 |
| 重载后下拉选项 | `ens18` | `ens18` | `ens18` |
| 下拉是否含 `mihomo TUN` | 否 | 否 | 否 |
| 页面横向溢出 | 0 px | 0 px | 0 px |

补充：390 档另有 `/api/v1/system/update/{check,versions}` 的已知 400（GitHub 速率限制，与本次改动无关）；1440/760 档仅有保存请求 400。

证据：`flow-target-{1440,760,390}-{invalid,options}.png` 与 `ui-results.json`。截图顶部偶发 GitHub 速率限制提示，不影响 Flow 弹窗与下拉判定。
