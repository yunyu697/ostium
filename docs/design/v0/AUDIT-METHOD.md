# 视觉基线改动与交付检查法

适用文件：`docs/design/v0/screens.html`、`v0.css`、`screen-inventory.json`。

## 1. 先定页类，再改稿

`screen-inventory.json` 是视觉基线的页类清单。每帧必须登记：

- `id` 与 `data-route`
- `kind`：`object`（对象页）/ `global`（全局页）/ `system-settings`（系统设置）/ `app-unlisted`（未入栏应用页）/ `overlay-state`（筛选或查找状态）/ `standalone`（登录、404、不可用）
- `tabGroup`（有页签条的帧）：`WAN` / `DNS` / `NAT` / `LAN` / `HOST` / `SYS`

新增、删除帧或调整页类时，先改这份清单，再改 `screens.html`；清单未登记的帧、改错页类、同组页签不同名不同序，都由闸拦下。

## 2. 提交前自动门禁

`.githooks/pre-commit` 在 `node` 可用时依次跑：

1. `node landscape-webui/scripts/frame-metrics.mjs`：令牌与八帧读数一致，`frame-metrics.json` 与 `screens.html` 同指纹。
2. `node landscape-webui/scripts/audit-screens.mjs`：全帧页类闸。
   - `object`：有对象树，恰选中 1 个对象，不高亮顶栏全局按钮；有页签条时恰 1 个激活页签。
   - `global`：有对象树，不选中对象，恰高亮 1 个顶栏按钮，不带对象页签条。
   - `system-settings`：不选中对象，只高亮顶栏「系统设置」，恰 1 个激活页签，禁止出现「页签只属于这个对象」。
   - `app-unlisted` / `overlay-state` / `standalone`：按各自极简规则校验。
   - 同 `tabGroup` 的页签名称与顺序必须一致；路由不得重复；清单与 HTML 帧集合必须一一对应。

任一闸红，不得提交，也不得说「已完成」。

## 3. 每次交付前必须做的渲染与语义自查

闸只能挡结构问题，文字语义仍要逐帧过：

1. 用浏览器按 2560×1440 打开 `screens.html`，对全部帧截图；确认无横向溢出、无页面脚本错误、无失败请求。
2. 逐张查看全部帧（或按顺序的 contact sheet），按页类核对可见文字与控件：对象页的页码/提示不能写成全局页口径，全局页不能出现对象页专属提示。
3. 生成自包含单文件：把 `v0.css` 内联替换 `<link rel="stylesheet" href="v0.css">`，确认没有残留外链。
4. 上传后 GET 核验：`200`、`Content-Type: text/html`、字节数与 `sha256` 等于本地单文件；下载到空目录用浏览器打开，确认帧数、无外链样式、无页类文案回潮，再交付。

## 4. 反例（都曾真实发生）

- 只跑 `frame-metrics` 不看语义：系统设置四帧带着对象页提示交付。
- 加了对象页但没加页签条入口：改一次稿才发现。
- 用旧版截图或本地路径交付：用户打开样式丢失或缺帧。

固定做法后，不再靠临时记忆补检查项。
