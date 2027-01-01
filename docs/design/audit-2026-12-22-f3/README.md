# F3 `26.9.0` 三档全流程验收（Wi-Fi 访客 AP）

220 上的机侧证据目录。版本与身份以 `f3-ui-results.json` / `f3-card-clients.json` 顶部的 `version` 为准，
截图同轮生成，不改写。

## 结论

| 项 | 结果 |
|---|---|
| 全流程（1440） | 空态 → 向导三步 → 应用 → 卡片 → 拆除确认 → 回空态，全程无 alert |
| 已有卡片（760 / 390） | 看卡片 + 走「重新配置」三步（口令留空验继承）后取消，不提交 |
| 页面横向溢出 | 三档 `page_overflow=0` |
| 弹层横向溢出 | 三档 `modal_overflow=0`，宽度 640 / 640 / 358 |
| 有客户端现场 | `wlan1` 以 STA 关联（`-30 dBm`），卡片在线客户端 1 行，高度 357 / 357 / 433 |
| 已知噪声 | 各档 2 条 400，来自后台更新检查 `/api/v1/system/update/{versions,check}`（220 拉 GitHub 被限流），与本页无关 |

## 文件

- `f3-ui-results.json`：三档读数（`phases[].steps[].modal` / `card` / `dialog` / `empty_after` / `errors` / `bad`）。
- `f3-empty-{1440,760,390}.png`：空态。
- `f3-wizard-{1,2,3}-{1440,760,390}.png`：向导三步。
- `f3-card-{1440,760,390}.png`：建成后的卡片（客户端为 0）。
- `f3-teardown-1440.png`、`f3-empty-after-1440.png`：拆除确认与拆除后的空态。
- `f3-card-clients-{1440,760,390}.png` + `f3-card-clients.json`：有客户端现场（STA 关联后重拍）。
- `f2-ui-results.json` 与 `f2-*.png`（同级 `audit-2026-12-22-f2/`）：修复前的现场，用于说明三条缺陷的触发态。

## 本次验收修掉的缺陷

1. `api/systemWifiGuestAp.ts` 裸 `axios.create` 未接拦截器 → 整页 401（新增 `scripts/check_api_interceptors.py` 进 `scripts` 门禁）。
2. `n-modal preset="card"` 只写 `max-width` → 被内联 `width: calc(100vw - 24px)` 吃掉，1440 下 1416 宽。
3. 编辑态空口令（表示沿用）被后端无条件校验 → `preview`/`apply` 双 400，「改隔离或地址池就存不了」。
4. `create_wifi_service` 里 hostapd `kill()` 后未 `wait()` → 每轮重配/拆除留一条 `<defunct>`。

## 环境口径

- 口径：hwsim 模拟、非物理射频。\n- 220 无物理无线网卡，验收用 `mac80211_hwsim radios=3`（`wlan0/wlan1/wlan2`，均 `supports_ap`），
  属「软件射频 + 真实 mac80211/hostapd 路径」，不得写成物理无线网卡已验证。
- 验收结束时已拆除 AP（`ap=null`）、nft 表已删、STA 已断开；`hostapd` 仅剩此前遗留的 zombie，新版回收后不再新增。
