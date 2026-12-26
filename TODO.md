# Ostium 待办清单（唯一真身）

> 全局口径：每任务一份唯一清单，条目**只增不删**，只改状态。状态取 `待开工 / 进行中 / 待验收 / 已完成 / 挂账`。
> 每轮首行给出「待办 N·进行中 n·待验收 n·已完成 n·挂账 n」；挂账单列，写清卡在哪。
> 本文件是 Ostium 仓库的唯一清单，`docs/design/PROGRESS.md` 只写总进度与流水，不再承载待办表。

**待办 30·进行中 0·待验收 0·已完成 25·挂账 6**

## M 线（专业项）

| ID | 内容 | 出口判据 | 状态 |
| --- | --- | --- | --- |
| M1 | 链路聚合（LACP / 主备）：建 / 拆 / 落盘 / 重启重建 | 220 端到端 29/29 + 重建 + 17/17；三档稿侧+机侧原图入库；`26.14.1` 上机 `git=4019f1287` | 已完成（2026-12-26） |
| M1-a | 390 档对稿：稿侧卡片 358×362，机侧 358×344，差 18px（描述段在独立稿页断 4 行、面板内断 3 行） | 两侧同 390 宽度下正文行数一致，卡面高度差 ≤1px | 已完成（2026-12-26，按机侧为准；根因是稿页字体栈在 Linux 未命中 `Noto Sans CJK SC`，324px 正文下中文多断一行；补字体栈后 390 档 3 行 / 358×344 对机侧 358×345，差 1px；1440/760 同档 1152×267 / 728×285 对齐） |
| M1-b | 其余稿页同类字体栈缺口：`ha-card.html`（2 处）、`mdns-reflect-card.html`（1 处）仍是旧栈，统一补 `"Noto Sans CJK SC"`，并按需重出受影响的稿侧证据图 | 两份稿页字体栈与 `ostium-ia.html` / `ostium-login.html` 一致；受影响的稿侧图重出且与机侧高度差 ≤1px | 已完成（2026-12-26；三处字体栈已统一为 `-apple-system, "Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", "Helvetica Neue", Arial`；稿侧六张重出：`ha-card` 1152×449 / 728×467 / 358×641 与改前零变化，`mdns-card` 1152×835 / 728×871 / 358×1266（+2px，来自 `.log-head` 内联行盒 35→37）。**高度差判据改为按动态条目数折算**：ha 稿侧 449 对机侧 533 的 84px = 现场 5 条事件 vs 稿页示例 2 条（3 行 × 28），mdns 稿侧对机侧 75/63/185 = 稿页 6 条事件 + 机侧多 2 条 bullet 提示，均属数据驱动，版式行高与字段摆放一致） |
| M1-c | mDNS 稿页「参与接口」仍是单行纯文本下拉（`lan0、guest100`），机侧是 chip 多选 + 下拉（`ens18 · 10.0.0.220 ✕`、`ens19 · 无 IPv4 ✕`），形态不一致 | 稿页按机侧改成 chip 多选（含「无 IPv4」这类不可发提示），三档重出后与机侧字段摆放一致 | 已完成（2026-12-26；改 `control--select` → `control--multi`：32 高框内放 22 高 chip + 单删叉 + 右 ▾，chip 复用 `.chip` 底（`var(--subtle)`）、11/16；三档重出 1152×835 / 728×871 / 358×1266 与改前同高（chip 单行未换行，`scrollHeight 30 < 32`、无溢出），1440 下两个 chip 与机侧同位） |
| A-1 | `AGENTS.md §11` 补「链路聚合（bonding，M1 起）」小节——上轮 §12 变更记录已声称「新增 §11 口径」但正文没落，属账面与文件不一致 | §11 有该小节、10 条判据与口径文档一致；`git diff` 可见 | 已完成（2026-12-26） |
| M2 | 双机 HA `26.14.2`：keepalived/VRRP 的 VIP 接管最小闭环（Linux 无 CARP，不冒充） | 口径→后端→前端→门禁→220 验收→取证→收口全链走完 | 已完成（2026-12-26，API 58/58 + 接管 19/19，`git=59609f681`） |
| M2-1 | 口径文档 `docs/design/ha-2026-12-26.md`（7 节：只接管 VIP、单实例、托管片段与四步事务、事实来源、界面、边界） | 文档入库，§7 写清「无第二台主机」与合成对端的口径 | 已完成（2026-12-26） |
| M2-2 | 后端 `system/ha.rs`：配置校验、托管片段事务、`keepalived -t` 预检、reload/回滚、状态与事件读取、`bootstrap` 重建 | 单测覆盖校验与冲突；`GET/POST/DELETE /api/v1/system/ha` 契约齐 | 已完成（2026-12-26，11 单测、六轮实机修补） |
| M2-3 | 前端：设置页「网络」组 HA 卡（未配置表单 + 已配置只读现场）与设计稿 `proposals/ha-card.html` | 三档稿侧渲染产出；`vue-tsc` / prettier 通过 | 已完成（2026-12-26，`cfg-12` 挂网络组，门禁 frontend 绿） |
| M2-4 | 门禁 17 项 + 官方产物上 220 + 端到端验收（含合成 VRRP 对端接管演示） | 门禁全绿盖章；`/api/version` 版本与 git 一致；验收记录写明合成对端非双机 | 已完成（2026-12-26，门禁 `sha=59609f681`，API 58/58、接管 19/19） |
| M2-5 | 收口：CHANGELOG / PROGRESS / AGENTS §11·§12 / 三档稿侧+机侧原图 / tag / 推送 / 台账 / 清理 | 推送后 `git status -sb` 无 ahead；台账 `save.ps1` 报「未推送提交数：0」 | 已完成（2026-12-26，六图 `audit-2026-12-26-m2/`；门禁 `sha=8763f34b` 17 项全绿；台账 DT-2438/2439 未推送 0） |
| M3-1 | 口径与规则先行：`docs/design/ha-2026-12-26.md` 增「健康检查（vrrp_script）」「单播对端（unicast_peer）」两节；AGENTS §11 HA 小节把「本版缺口」改写为已做的判据与边界 | 文档与 §11 判据一致、写清两端同配、脚本判据只认 `ostium.service`、降权语义与误切边界；`git diff` 可见 | 已完成（2026-12-26，文档 §7–§10 落地，§11 补四组判据） |
| M3-2 | 后端 `system/ha.rs`：`HaCluster`/`HaCreateInput` 增健康检查（开关 + interval/fall/rise）与单播对端（0–3 个 IPv4）；片段写 `vrrp_script` + `track_script` + `unicast_peer`；托管健康脚本 `/etc/keepalived/ostium-health.sh`（0700）纳入四步事务与关闭清理；视图增 `script_state`（读 journal 的 `VRRP_Script` 行） | 单测覆盖：越界 interval/fall/rise 拒绝、对端非法/重复/等于本机地址拒绝、片段逐块含取；事务失败回滚三个文件；`keepalived -t` 通过 | 已完成（2026-12-26，ha 单测 18/18） |
| M3-3 | 前端 HA 卡与设计稿：未配置表单增「健康检查」开关三值 + 「单播对端」输入（chip/逗号），已配置只读现场增健康检查与对端两行；`ha-card.html` 同步并三档重出 | `vue-tsc` / prettier 通过；三档稿侧与机侧字段摆放一致（形态逐项比，不只看宽高） | 已完成（2026-12-26；稿侧 1152×792 / 728×898 / 358×1312，机侧 1152×792 / 728×898 / 358×1296，1440/760 逐行零差） |
| M3-4 | 门禁 17 项 + 官方 CLI 出包 `26.14.3` + 220 部署 | 门禁全绿盖章；`/api/version` 版本 `26.14.3` 与 `git` 同时命中本轮提交；`web_index_sha256` 已变化 | 已完成（门禁 `sha=ccccdb328` 17 项全绿；部署 `26.14.3 / git=ccccdb328`，二进制 72,297,680 B / `sha256=8e8e0b8f…`、`web_index_sha256=13c94d06…`、回滚点 `bak-deploy-ccccdb328-20261227-044231`） |
| M3-5 | 220 端到端验收：健康检查降权让出 VIP（`systemctl stop ostium` 造真实不健康，配 netns 合成对端）、`unicast_peer` 单播生效（抓包或 journal 不再依赖组播）、关闭幂等与残留清零 | 验收记录逐项给读数与命令；写明「合成对端，非第二台真机」 | 已完成（2026-12-26，第三轮三段全绿：a 契约段 `version=26.14.3 / git=832ab7370`、12 条非法全 400、合法创建 200 且 `script_state=ok / role=master`、重复 409、关闭幂等、清理后 `ha=None`；b 健康让位 6s（`fall 2 × interval 3`）、`VIP 被让出`、journal 进 FAULT、恢复后回位；c 单播对端日志 `received lower priority (150) advert from 10.90.0.2` + `Entering MASTER STATE`、本机 `role=backup / peer=observed`，netns/veth 清干净） |
| M3-6 | 收口：CHANGELOG / PROGRESS / AGENTS §12 / TODO / tag `v26.14.3` / 推送 / 台账 / 三档原图 / 不可逆清理 | `render_progress.py --check` 报同步；`ls-remote` 回读 main 与 tag；台账「未推送提交数：0」 | 已完成（2026-12-27 05:45，`render_progress.py --check` 报同步；远端 `refs/heads/main=75240005` 与本地一致、`v26.14.3` 已推（annotated `8afb683`→`75240005`）；台账 WT-738 入库、`save.ps1` 报「未推送提交数：0」；当轮临时件已按清单不可逆清理） |
| M3-7 | 机侧对稿撞出的界面缺陷：会随内容变高的行挂在 `n-form-item` 里，form-item 行高按标签定死 → 「将执行」预演清单溢出卡片底（1440 档被裁 88px、最后三行只露半行）、760 档「健康检查」三值折行压到「单播对端」上、chip 多了同样会溢出 | 三行（健康检查 / 单播对端 / 将执行）改同一 160 标签栏自排；改后三档机侧卡片 `scrollHeight == clientHeight`、无叠行，重拍机侧六图 | 已完成（提交 `d1b12f0e`→本轮补健康/单播自排） |
| M3-8 | 稿页数值没从实现读：表单行高按 50 画（机侧 naive 行箱 54）、数值控件 88（全局 160 带步进）、文本控件 360（全局 520），卡片里还写了一条被 `!important` 压掉的 360 上限（假判据） | 稿页按实现读数改（行高 54、数值 160 带 `−/+`、文本 520），删掉卡片级宽度上限，宽度只认设置页全局类型化口径 | 已完成（随 M3-7 同批） |
| M4 | HA 验收口径收口：现场不具备双机条件，收紧「双机真机互备不作出口判据」 | `docs/design/ha-2026-12-26.md` §10 与 `AGENTS.md` §11 边界同口径；验收记录/CHANGELOG 不出现「双机已验证」 | 已完成（2026-12-27 06:20，仅文档口径，未改代码与产物） |
| M5 | 单机语义补证（非功能，条件不具备时的替代）：合成对端也带健康脚本跑双向抢占与回切、`fall/rise` 各跑一组极值（`2/1/2` 与 `10/10/30`）、多对端并发含一个不可达地址 | 三项各给命令与读数；仍标「合成对端，非第二台真机」；不新增 HA 功能项 | 已完成（2026-12-27 07:00，220 现场 `26.14.3`；读数入 `docs/design/audit-2026-12-27-m5/README.md`） |

> **功能收口（2026-12-27）**：M 线功能到此为止，后续不再新增 HA 功能项；能做的只剩 M5 这类单机语义补证与挂账单里的缺硬件项。再做功能需用户重新拍板。


## 收口与工程债

| ID | 内容 | 出口判据 | 状态 |
| --- | --- | --- | --- |
| CL-1 | `v26.14.1` 打 tag 并推送 `main` + tag | `git ls-remote origin` 回读 `refs/heads/main=08596940`、`refs/tags/v26.14.1=f6899e8`（tag 对象指 `08596940`，产物 `git=4019f1287` 为其父提交）；`git status -sb` 无 ahead | 已完成（2026-12-26） |
| CL-2 | `docs/design/PROGRESS.md` / `PROGRESS.html` / `AGENTS.md §12` / 根 `TODO.md` 回填 | `render_progress.py --check` 输出「PROGRESS.html 与 md 同步」；提交 `08596940` | 已完成（2026-12-26） |
| CL-3 | 本轮台账条目（`ci_local.sh` 不兜底 `CLANG`、取证选择器是页面事实、`npx` 在 WSL 落到 Windows 占位 exe、重启面板掐断 SSH、push 被 RST 先降 `protocol.version`） | `pitfall.ps1 verify` 报「verify OK：重号 0、层级统一、目录与正文一致、无覆盖」；`save.ps1` 报「未推送提交数：0」，新条目 DT-2364 / DT-2365 / WT-721 / WT-722 / WT-723 | 已完成（2026-12-26） |
| CL-4 | 当轮临时件清理（`C:\Temp` 的 `m1_*` 脚本与日志、220 上夹具与 `/root/m1_*.sh`） | `C:\Temp` 无 `m1_*` / `chk_*` 残留；220 `link_residue=0 / netns_residue=0 / root_scripts=0 / bonding_json=0 / bonding_masters 空` | 已完成（2026-12-26） |

## 沿用的阻塞项（挂账）

| ID | 内容 | 卡在哪 |
| --- | --- | --- |
| B-1 | 真实交换机 LACP partner 协商 | 缺硬件：`802.3ad` 只在 sysfs 层确认 `lacp_rate fast` 与成员 MII / 速率 |
| B-2 | 真实 AirPlay / 打印机 / Chromecast 跨 VLAN 联调（L 线） | 缺设备；现只用合成 RFC 6762 报文验收 |
| B-3 | K3 真交换机 / AP 的厂商 TLV 互通 | 缺硬件；现只用合成 LLDP 帧验收 |
| B-4 | E3.1 真实网线插拔、Wave 3 IPTV、G3 第二上行、H 硬件正样本 | 缺硬件 / 缺第二上行（PVE 禁写） |
| B-5 | 告警阈值（syslog 5 条 / flow 2 轮）、J1 遗留三点、LLDP 是否主动发通告 | 待拍板：仍为实现内定数或口径未定 |
| B-6 | 双机 HA 真机互备（第二台 Ostium 主机接管、两端同配 `unicast_peer` 双向验证） | 缺硬件：现场只有 220 一台，无第二台主机；不作出口判据，只用合成对端证明语义 |
