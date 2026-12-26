# Ostium 待办清单（唯一真身）

> 全局口径：每任务一份唯一清单，条目**只增不删**，只改状态。状态取 `待开工 / 进行中 / 待验收 / 已完成 / 挂账`。
> 每轮首行给出「待办 N·进行中 n·待验收 n·已完成 n·挂账 n」；挂账单列，写清卡在哪。
> 本文件是 Ostium 仓库的唯一清单，`docs/design/PROGRESS.md` 只写总进度与流水，不再承载待办表。

**待办 12·进行中 0·待验收 1·已完成 5·挂账 5**

## M 线（专业项）

| ID | 内容 | 出口判据 | 状态 |
| --- | --- | --- | --- |
| M1 | 链路聚合（LACP / 主备）：建 / 拆 / 落盘 / 重启重建 | 220 端到端 29/29 + 重建 + 17/17；三档稿侧+机侧原图入库；`26.14.1` 上机 `git=4019f1287` | 已完成（2026-12-26） |
| M1-a | 390 档对稿：稿侧卡片 358×362，机侧 358×344，差 18px（描述段在独立稿页断 4 行、面板内断 3 行） | 两侧同 390 宽度下正文行数一致，卡面高度差 ≤1px | 待验收 |
| M2 | 双机 HA（`26.14.2`）：两台 Ostium 之间聚合接管口径 | 口径文档先行；220 单机不冒充双机验收 | 待开工 |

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
