# F2 `26.8.14` 修复前现场（Wi-Fi 访客 AP）

这一组是 F3 开工时在 `26.8.14` 上抓到的缺陷现场，保留作为「修复前」证据；修复后的三档在
同级 `audit-2026-12-22-f3/`。

| 截图 | 现场 |
|---|---|
| `f2-wizard-1-1440.png` | 向导弹层横向撑满（约 1416px），三步条横贯全宽、输入框拉满 |
| `f2-wizard-2-1440.png` | 点「下一步」没前进，停在 step1 并出现红色 alert「WPA2 口令长度为 8–63 个字符」 |
| `f2-wizard-2-390.png` | 390 档同为弹层占满宽 + 同一 alert |
| `f2-empty-*.png` | 空态（此时整页 401，页面无数据） |

`f2-ui-results.json` 记录了当时的 `errors`/`bad`：三档 `401 /api/v1/system/wifi-guest-ap`
（`auth.missing_header`）——接口实例没接拦截器，token 在 `localStorage` 却没进请求头。

三条缺陷的根因与修法见 `CHANGELOG.md` 的 `26.9.0` 段与 `AGENTS.md` §11「Wi-Fi 访客 AP」。
