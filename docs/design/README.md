# Ostium 应用接线与故障接管设计

- 状态：v1.64（Phase 1–6 收口，标记 `v0.29.3-phase6`；Phase 1/2/3/4/5 已实现；Phase 3.5 收口（v6 切片为设计边界，解阻塞清单见 [v6-slice-unblock.md](v6-slice-unblock.md)）；Phase 6 六片已实现、UI 片记 `pending-baseline`。部署侧本版把静态页守卫收成默认行为：孤儿清理默认开（`--keep-orphans` 关闭）、备份轮转同版≤2 并打印清单、部署后自检把 `static_check=missing:N orphan:M` 写进 `deploy-history.log` 且引用缺失返回 1。Phase 3 补齐主动探测：独立 15s 探针把 `controller_ok`/`api_ready`/`proxy_ready`/端口与 ifindex 每轮写回 `health_json`，探针只读、不参与切备；前端健康总判定纳入代理出口与控制接口两项，接线行/详情抽屉新增对应标签。事件列表补分页与保留：`GET /failover-events` 支持 `limit`（默认 50、上限 200）/`offset` 并回 `total`，每 scope 保留最新 2000 条、6h 清理一次；出口页「显示全部」改按页拉取。备出口补 DNS：sing-box 用两个 `direct` 入站（udp/tcp）监听回环 1054 并改写到 `127.0.0.1:53`。`proxy_ready` 收紧：探针改探 `1.1.1.1:80` 且必须在隧道里读到响应首行，再叠「控制器真出口节点数 > 0」，节点清空的备位不再报绿。多 scope 三步全部落地：源 CIDR 目标表、`scope_cidr` + `/scopes` 成员控制面、非默认 scope 发布收窄 match；按源地址的分流矩阵（group / device 各一组）已在 220 实测通过；切片 scope 的健康巡检与自动回落已实测，且新建 scope 缺省即自动；应用 TUN 改名 `mihomo-tun` / `singbox-tun`；出口页标签与成员展示已按 `GET /scopes` 信封对齐，事件「显示全部」弹层、接线 TUN 详情抽屉与分流拓扑卡已落地；三条生命周期入口统一 quiesce、启动成功回挂 scope 已实测；v6 对称切片因 220 无全局 IPv6 出口判为阻塞；能力清单已进代码（`manifest.rs` 唯一来源 + `/apps/manifests` 自检），健康探针改按清单声明的能力采样（未声明项不探测、落“不适用”）；`api_ready` 收敛成唯一判据 `insight::api_readable()`（只看 `GET /proxies`），面板快照与 15s 探针共用、杜绝两处互否；端口/网卡/子网也改从清单取（删掉 `wiring` 六份端口常量、`insight` 写死 9095、`kernel` 的 9095/9096 `match`）；CI 门禁补入 apps 69 条 / webserver 90→92 条单测；本地加 `.githooks/pre-commit`（同版本 clang-format 19.1.7 拦 C 格式），GitHub Actions 暂停生成新 run 期间以 WSL 门禁兜底；Phase 6 第五片把「界面看到的那行端口」与「配置区提交的能力」也收进清单：`spec.rs` 的 `proxy_spec(…, 7891)` 改读 `mixed_port`，`preview`/`save` 共用 `check_profile_capabilities` 按清单拒未声明能力（`E_PROFILE_TUN_UNDECLARED`/`E_PROFILE_RULES_UNSUPPORTED`，`422` 带机器码）；第六片把剩下三处「按 id 分支」也收进清单：`is_proxy_app()` 改读 `provides_egress`、catalog 的 `config_path` 改读新增的 `config_file`（`validate()` 配 `E_MANIFEST_CONFIG_FILE`）、`spec.rs` 的应用名统一取 `display_name`。总进度页另出渲染版 `PROGRESS.html`（`scripts/render_progress.py` 生成，`--check` 比对 md 指纹）。CI 侧：fork 的 Actions 被平台按用量规模整仓禁用（`gh workflow run` 回 `422 Actions has been disabled for this repository`，`actions/permissions.enabled=true` 只是策略端点、不代表能跑），恢复需在仓库 Actions 页由维护者点启用；并行落一条本地对等门禁 `scripts/ci_local.sh`（`check.yml` 六个 job 的可跑部分一条命令，2026-12-09 实测六个 job 全覆盖全绿）；pre-push 钩子（`.githooks/pre-push`）已按改动面挑 `scripts/ci_local.sh` 门禁，`PUSH_GATE=full` 跑全量（2026-12-09 实测 10/10 全绿）；node/pnpm 已收进 `scripts/setup_node_pnpm.sh`，`ci_local.sh` 缺依赖时自动装，新机器一条命令跑满门禁；发布入口 `scripts/release_220.sh` 把门禁 → release 构建 → 部署串成一条命令，2026-12-09 首次端到端跑通（220 现役 `794d7278`，`LANDSCAPE_GIT_SHA=e1dff48fe`））
- 总进度：**[PROGRESS.md](PROGRESS.md)**（阶段状态、已完成条目、剩余项、最近流水只写那一页）
- 最后更新：2026-12-10
- 范围：设计契约与实施记录；本页“当前状态”是唯一状态入口
- 适用分支：`main`（已含 PR #7 `e66c6f1f`、PR #8 `0b7b2ab3`、PR #9 `61c3290e`、PR #10 `7888f7a6`、PR #11 `00fefbc3`、PR #12 `148852b7`、PR #13 `378fd1ca`、PR #14 `50d63307` 与文档 `ffa12d22`、`7d5d373b`、`0d159722`、PR #15 `5b1df51e`、PR #16 `a419b8ac`、PR #18 `55cc76d3`）

## 当前状态（唯一状态入口）

最后核对：2026-12-10 11:00（本地门禁 14 项，与 CI 七个 job 逐项对等——`frontend-format-check` 内含格式化/类型/单测三步，新增 `shell-format-check`）；220 静态页 `12768a1c…`（`started_at=1796857086` 未重启），运行二进制 `086d229af`（63,455,872 B，release，`version=0.29.3`），出口名 `mihomo-tun` / `singbox-tun`。

| 阶段 | 状态 | 已落地 | 缺口 / 边界 | 证据 |
|---|---|---|---|---|
| Phase 1 数据模型与只读观测 | 已实现 | 四表迁移、mihomo 回填、只读 API、旧 Flow 诊断 | 只读影子，不发布真实 SystemFlow；`update_scope_actions` 不写入 | [phase-1-migration.md](phase-1-migration.md)；220 四表 |
| Phase 2 SystemFlow 与应用 TUN 默认 LAN | 已实现 | preview/publish、`lan_default_redirect`、手动 switch/failback/takeover、重启保持；`stop`/`disable`/`uninstall` 统一先 `impact::quiesce` 再停进程，启动成功 `restore` 后按 `preferred_primary` + `manual_hold` 回挂 scope | 非面板 stop 依赖健康循环兜底（设计边界）；v6 出网未做 | [phase-2-system-flow.md](phase-2-system-flow.md)；220 `3cb84d4b`；生命周期实测见 PROGRESS.md §2/§4 |
| Phase 3 Scope 状态机与自动故障转移 | 已实现（自动切备、`both_down`、备挂自动回主与 `fallback_action=drop` 真打丢已落地，主动探测落库） | 手动 switch / failback / takeover / reset-flapping；`normal`、`standby_active`、`manual_hold`、`flapping`、`both_down`；10 秒硬健康轮询，连续 2 次失败自动切备；`standby_active` 下备挂且主健康时自动回主；`both_down` 按 `fallback_action` 直连或布防 `lan_default_drop`；主优先自动恢复；恢复绕过冷却与 1 小时上限并重置预算；1 小时 3 次上限持久化 `flapping`；独立 15 秒探针把 `controller_ok`/`api_ready`/`proxy_ready` 与端口/ifindex 写回 `health_json`（只读，不改 state、不参与切备） | `drop` 覆盖 flow 0 的 LAN 入口，路由器自身 LAN 地址（面板/DNS/SSH）v4 与 v6 都放行，v6-only / SLAAC-only 客户端也能撤销 `drop`；`dns_port_ok` 只反映端口是否在监听，sing-box 1054 已真实监听（udp/tcp 两个 `direct` 入站改写到 `127.0.0.1:53`），该项不进健康总判定；`proxy_ready` = 进程活着 + mixed 可连 + 隧道里真读到响应 + 控制器真节点数 > 0（只读 CONNECT 的 200 不算），该项进健康总判定 | [scope-failover.md](scope-failover.md)；220 双停 drop 后 `lan_default_drop` 1 元素 + `lan_default_drop_allow_v4` 写入 `192.168.5.1`、trace 同时出现 DROP 与 ALLOW、起主后两张 map 清空；探针实测 `checked_at` 15s 递增；v6 表见 [phase-3.5-job-implementation.md](phase-3.5-job-implementation.md) Step 3.5.4b |
| Phase 3.5 更新维护作业 | 收口（v6 切片为设计边界） | `update_jobs` 三入口、阶段迁移、`reconcile`；`update_scope_actions` 四档动作（含 `fallback_drop` 真断网 + 路由器自身地址 v4/v6 白名单）；释放规则按动作分档（切备自动回切、`switch_to_primary` 保持、`fallback_*` 按 `restore_active`）；窗口内重启由 `wiring_reconcile_should_skip` 挡住；`AutoFailback` 失败保持备位并改 `last_reason`；出口页提示块；多 scope 三步（CIDR 目标表 / 成员控制面 / 发布收窄）全部落地，按源地址的分流矩阵（group + device）实测通过；切片 scope 健康巡检与回落（`health_tick` 遍历全部 scope、单出口直接回落、回落只撤自身 LPM 成员）实测通过；出口页只读标签与成员展示已按 `GET /scopes` 信封对齐 | v6 对称切片（220 无全局 IPv6 出口，作为 `v0.29.3-phase6` 的已知边界，不再计为未完成） | [phase-3.5-job-implementation.md](phase-3.5-job-implementation.md) Step 1–8、3.5.1–3.5.7；[scope-failover.md](scope-failover.md) §1.2–1.7；220 矩阵与实测见 PROGRESS.md §2 |
| Phase 4 UI 只读展示 | 已实现 | `/network/egress`「出口与双活」：当前状态/当前出口/备用/1 小时预算 KPI，分流拓扑（来源 → 作用域判定 → 当前出口 + 出口池 + 兜底/v6 口径），Scope 主备与 Flow 事实，应用接线健康，最近 24 条切换事件；切换记录「显示全部」弹层（含例行 Flow 发布、内容区独立滚动、50 条/页翻页）；接线「详情」抽屉（TUN 子网/ifindex/端口/MTU/ID/健康项）；15 秒静默轮询；无写入口 | 无 | `landscape-webui/src/views/status/EgressScopes.vue`；220 `index-0oVbfohr.js`；1440/390 明暗溢出 0 |
| Phase 5 sing-box TUN 双活 | 已实现（核心） | `singbox-tun` / `198.19.0.1/30` TUN 入站（名字与应用强关联，见 `scope-failover.md` §1.5）；sing-box wiring 回填与 chain-0；`POST /scopes/{id}/standby` 挂备；健康循环自动切备；`both_down` 直连/drop 兜底与主优先恢复；面板 stop/disable/uninstall 撤销 sing-box 数据面；VLESS/Trojan Reality 节点链接与 TCP 传输编译；220 用真实 Reality 节点跑通 LAN → TUN → 代理出网与切备 | — | `main`（含 PR #6）；220 `2cf03e34` |
| Phase 6 全应用能力清单 | 收口（六片；UI 片 `pending-baseline`） | `landscape-apps/src/manifest.rs` 是资源值唯一来源（端口/网卡/子网从 `compile.rs`、`singbox.rs` 常量取），`manifest::validate()` 查撞并回机器码；`GET /apps/manifests` 返回 `{ok, issues, items}`，启动时逐条打 error 日志；影响面 `impact::endpoints()` 改为从清单取端口与网卡；接线健康探针按清单声明的 `tun`/`dns`/`controller`/`provides_egress` 采样，未声明项落「不适用」；`api_ready` 收敛为唯一判据 `insight::api_readable()`，面板快照与探针共用（§7.5）；`wiring`/`insight`/`kernel` 与规格展示（`spec.rs` 的出口探针文案）的端口/子网也改从清单取；配置区提交的能力按清单校验，`preview`/`save` 共用 `check_profile_capabilities`，冲突回 `422 E_PROFILE_TUN_UNDECLARED` / `E_PROFILE_RULES_UNSUPPORTED`；应用名（`display_name`）、出口判据（`provides_egress`）与配置文件名（`config_file`，`validate()` 配 `E_MANIFEST_CONFIG_FILE`）也不再各写一份 | 清单尚未驱动 UI 渲染（前端仍按字段名判断），接新应用的人工项仍需按 §5 逐条走；UI 片缺定稿设计 HTML，按 DPP-1.0 记 `pending-baseline` |

一句话：当前可用的是 **mihomo / sing-box 双出口 + Phase 2 LAN 默认 + Phase 3 自动切备 + `both_down` 直连或断网兜底与主优先恢复 + 15s 主动探测落库 + Phase 4 只读观测页（含分流拓扑、事件分页）**；主出口硬故障会切到已挂载的 sing-box，主备双挂时按 `fallback_action` 直连或由 eBPF 开关真丢包（到路由器自身 LAN 地址的流量放行，仍能从 LAN 撤销），任一出口恢复后按主优先自动重发；接线健康每 15 秒由独立探针刷新，端口、控制器、代理出口分开判定，代理出口要求隧道里真读到响应且确有节点；两个出口都自带 DNS 前置（mihomo 1053、sing-box 1054 → `127.0.0.1:53`）；切换事件按 50 条/页拉取，每 scope 保留最新 2000 条。

文档约定：

- 其他设计文档头部标“已实现记录 / 目标契约 / 未开始 / 历史记录”，不再用 `Draft` 当状态。
- 目标契约里的“可以双活”“三选项”“自动接管”是设计目标，不等于已实现；是否落地只看本表。
- 验收以代码和 220 实测为准，不以文档勾选为准。

界面品牌图形：登录页用深墨铭牌 + 电光青标记，登录后侧栏用单色透明图形；两者不可互换。
边界与尺寸见 [品牌资产 README](../brand/README.md)。

## 1. 目标

Ostium 的目标是“应用之外零配置”：

1. 用户只安装、启动、停止、卸载内置应用。
2. 应用与 Ostium 之间的 TUN、端口、DNS、系统 Flow 自动创建。
3. 应用连接对用户可见，但不可编辑。
4. 多个代理应用可以双活，不做串联。
5. 默认 LAN 同一时刻只有一个主用出口；允许显式主备和异常接管。
6. 应用是闭集，用户不能添加未实现应用，因此可以做强全局控制。

当前闭集：`mihomo`、`sing-box`、`tailscale`。其中 tailscale 为非代理应用，不进入透明出口和主备体系。

## 2. 非目标

- 不做用户自定义应用接入。
- 不做应用串联。
- 不做安装即启动。
- 不做应用 TUN 的用户编辑。
- 不做自动 failback（维护期间因无备位而 fallback 的恢复除外）。
- 不把系统 Flow 隐藏起来。

## 3. 核心不变式

1. 一个 scope 同一时刻只有一个 `active_egress`。
2. `SystemFlow.target_egress` 永远等于 scope 的 `active_egress`，用户不能单独改。
3. 应用 TUN 只能被系统 Flow 引用，不能被用户 Flow 引用，也不能被另一个应用当作上游。
4. 先撤流量，再停进程；不允许“进程已停、Flow 仍指向该应用”。
5. 用户主动停止进入 `manual_hold`，不自动切备；只有非计划异常才自动接管。
6. 应用 TUN 对用户可见，但所有写入口关闭。
7. 应用 TUN 子网不得与 LAN/WAN/用户 TUN/其他应用 TUN 重叠。
8. IPv6 必须按 scope 的 `ipv6_policy` 明确处理，不允许静默绕过。

## 4. 文档地图

| 文档 | 内容 | 文档性质 |
|---|---|---|
| [app-wiring-contract.md](app-wiring-contract.md) | 闭集应用模型、四张核心表、枚举、API、适配器契约、UI 只读规则 | 目标契约；Phase 1/2 部分已实现 |
| [scope-failover.md](scope-failover.md) | Scope 解析、主备状态机、故障判定、SystemFlow 编译器、conntrack | 目标契约；手动切换、自动切备、`both_down` 直连/恢复与主动探测落库已实现 |
| [lifecycle-safety.md](lifecycle-safety.md) | quiesce、stop、disable、reenable、uninstall、跨 scope 原子性、失败补偿、影响面预览 | 目标契约；`disable` 已接 quiesce，`stop` / `uninstall` 未接 |
| [update-and-maintenance.md](update-and-maintenance.md) | 应用内核升级、镜像校验、维护接管、升级后恢复、作业落库、阶段迁移、重启核对、现有 `kernel.rs` 映射 | 目标契约；Phase 3.5 主体已实现 |
| [phase-3.5-job-implementation.md](phase-3.5-job-implementation.md) | 冻结模型后的编码顺序、代码触点、旧 JSON 迁移、API 兼容、验收矩阵与实施回退 | 实施记录；Step 1–8 主体已落地，scope 动作未接 |
| [addressing-and-ipv6.md](addressing-and-ipv6.md) | 应用 TUN 地址边界、重叠校验、IPv6 策略、DNS AAAA | 目标契约；sing-box `singbox-tun` / `198.19.0.1/30` 已实现，IPv6 策略未扩展 |
| [v6-slice-unblock.md](v6-slice-unblock.md) | v6 对称切片的卡点实测、三条解阻塞路径、解阻塞后的六条验收矩阵 | 记录；切片本体已实现并实测（`086d229a`），剩余挂账见下条 |
| [v6-lan-decision.md](v6-lan-decision.md) | v6 覆盖范围定案（只给 220 = 路径 A）、矩阵 #3/#4/#5 挂账定性、解锁前置与每轮防退化复核 | 定案（2026-12-10） |
| [dns-and-failover.md](dns-and-failover.md) | DNS 拓扑、scope 标记、缓存失效、direct/drop 行为、应用 DNS 隔离 | 目标契约；按 scope 的 DNS 失效切换未实现 |
| [phase-1-migration.md](phase-1-migration.md) | Phase 1 的 DDL、影子 SystemFlow、mihomo 回填、只读 API、错误码边界、验收与回滚 | 已实现记录 |
| [phase-2-system-flow.md](phase-2-system-flow.md) | Phase 2 的 SystemFlow 发布、应用 TUN 默认 LAN、preview、错误码、重启幂等与 220 验收 | 已实现记录 |
| [phase-1-migration.sql](phase-1-migration.sql) | Phase 1 参考建表脚本；SQLite 可执行，未接入迁移 crate | 参考 SQL |
| [phase-3.5-update-persistence.sql](phase-3.5-update-persistence.sql) | Phase 3.5 更新作业与 scope 动作参考 DDL；SQLite 可执行 | 参考 SQL |
| [app-capability-manifest.md](app-capability-manifest.md) | 闭集应用能力清单、mihomo/sing-box 现状、新应用接入检查表 | 能力清单；mihomo、sing-box TUN 均已实现 |
| [design-review-notes.md](design-review-notes.md) | 2026-12-06 审阅漏项、证据、处理与未覆盖项 | 历史审阅记录 |

## 5. 术语

| 术语 | 含义 |
|---|---|
| `AppWiring` | 某个应用与 Ostium 的接线资源，包含 TUN、link id、端口、DNS、状态 |
| `ScopeOwnership` | 一个接管范围的主、备、当前出口关系 |
| `SystemFlow` | 一个 scope 的托管 Flow 元数据；普通 Flow 物化后对应真实 `flow_configs` 行，mihomo TUN 默认 LAN 例外为 `flow_id=0`、`flow_config_id=NULL`，target 永远跟随 active |
| `FailoverEvent` | 只追加的故障转移与生命周期审计 |
| `egress` | 应用提供的透明出口，当前对应一个应用 TUN |
| `active` | 当前实际承载该 scope 流量的出口 |
| `standby` | 已接入但待命的出口 |
| `manual_hold` | 用户主动暂停后的状态，不自动恢复 |
| `fallback_action` | active 为空时走 direct 还是 drop |
| `ipv6_policy` | IPv6 走 direct、drop 还是 proxy；v1 只支持前两者 |
| `maintenance` | 计划维护标记，抑制自动 failover |

## 6. 已定默认

以下为目标默认，不代表已实现；当前只有 Phase 2 的 mihomo 单出口可用，Phase 3–6 见“当前状态”。

- 双活，不串联。
- 安装只建持久资源，首次启动才物化内核接口。
- 默认 LAN 第一个启动的应用自动接管；第二个应用选择 LAN 时弹三个选项。
- 三个选项：切换到 B、A 异常时自接管、取消。
- 主恢复后不自动切回，需手动 failback。
- 用户停止进入 `manual_hold`，不自动切备。
- 应用 TUN 可见、只读、带应用徽标和锁。
- 用户 Flow 不能指向应用 egress；用户 Flow 不能与 scope 匹配范围重叠。
- `fallback_action` 默认 `direct`，需要防泄漏的 scope 单独开 `drop`。
- `disable` 撤流量并取消开机自启；`reenable` 只装回系统，不启动、不回放 impact。
- 运行中保存配置或升级内核，先走维护接管，再停服/重启。
- 内核作业按 `job_kind=upgrade/rollback/upload` 分型；upgrade 走“检查 → 下载 → 校验 → 备份 → 维护接管 → 安装 → 重启 → 出口闸门”，rollback/upload 跳过下载/备份；`done` 表示本作业目标达成，upgrade 自动回滚记 `failed + rolled_back=1`。
- 镜像必须校验最新包；`channel` 只用于 upgrade，rollback/upload 的 `channel` 为空。
- 应用 TUN 子网与 LAN/WAN/用户 TUN/其他应用 TUN 做双向包含校验，冲突拒绝物化。
- v1 只透明代理 IPv4；IPv6 按 `ipv6_policy` 默认直连，可设阻断，`proxy` 预留。
- 设备/组成员变化触发 scope 重解析，记 `scope_reassign`，不算 failover。
- 计划升级走 `maintenance`，有健康备位时可切备，不触发 flapping。
- `both_down` 恢复时主优先、备其次。
- 主动探测由独立 15 秒探针执行，只读写 `health_json`；切备判定仍用实时 `CONNECT`，探针不参与决策。
- DNS 出口跟随 scope active；切换时按 scope 清 DNS 缓存，再清 conntrack。

## 7. 已定默认与仍需确认

| 项目 | 状态 |
|---|---|
| `fallback_action` 默认值 | 已定：v1 默认 `direct`，避免代理挂掉后全家断网；防泄漏 scope 必须显式改 `drop` |
| `ipv6_policy` 默认值 | 已定：v1 默认 `direct`；防泄漏 scope 可选 `drop`；`proxy` v1 返回 422 |
| 节点级故障是否探测 | 已定：`proxy_ready` 每 15 秒独立探针落库（真发 CONNECT），`api_ready` 单独判定控制器可读；两者都进前端健康总判定，切备仍用实时判定 |
| Phase 3.5 作业模型 | 已定：`job_kind=upgrade/rollback/upload`；`channel` 只给 upgrade；`done` 按作业类型；`reconciling` 必带 `interrupted_stage` |
| 手动停止是否允许“切备后停” | 待确认：不隐式做；UI 可以先调用 switch，再调用 stop |
| group/device 嵌套优先级 | 待确认：`default < group < device`；组之间成员不重叠，device 覆盖必须显式 |
| 非代理应用清单 | 待确认：tailscale 已定 `wiring_kind=none`；其他应用接入前逐个核对 |

## 8. 实施阶段

| 阶段 | 内容 | 状态 | 完成标准 / 当前缺口 |
|---|---|---|---|
| Phase 1 | 建表、mihomo 回填、只读 API | 已实现 | 已满足：能看清，但不能改；旧流量不变 |
| Phase 2 | SystemFlow 发布、应用 TUN 默认 LAN、switch/failback/takeover | 已实现（核心） | 已满足 LAN 切 TUN、重启不丢默认、非 mihomo chain-0 拒绝；`stop` / `uninstall` 的 quiesce 仍缺 |
| Phase 3 | Scope 状态机、故障判定、自动 failover 与事件 | 已实现（含 15s 主动探测落库） | 硬健康自动切备、`both_down` 直连/恢复、flapping 锁定、主动探测、`drop` 兜底已满足 |
| Phase 3.5 | 更新维护接管、作业落库、地址边界与 IPv6 策略 | 部分（主体） | 三入口、`reconcile` 与 scope 级 `quiescing` 接管已满足（`update_scope_actions` 写路径已接，动作类型含 `switch_to_primary` / `switch_to_standby` / `fallback_direct` / `noop`，220 实测主用→备位、备位→主用、`fallback_direct` 三条方向）；`fallback_drop` 数据面与多 scope 矩阵未做 |
| Phase 4 | UI 只读展示、状态标签、事件时间线 | 已实现（只读页 + 事件全量 + TUN 详情 + 分流拓扑） | 已满足 KPI、Scope、接线、事件时间线与分流拓扑的只读展示；事件全量弹层、应用 TUN 详情抽屉与出口池已做 |
| Phase 5 | sing-box TUN 接入 | 已实现（核心） | TUN、主备、自动切备、failback、`both_down`、面板 stop 数据面清理与 Reality 真实节点已在 220 验收；`drop` 语义未收口 |
| Phase 6 | 全应用能力清单 | 收口（六片；UI 片 `pending-baseline`） | 清单引擎（唯一资源来源 + 自检 + API）、探针按清单采样、`api_ready` 唯一判据、端口/网卡（含规格展示文案）单一来源、配置区能力护栏、应用名/出口判据/配置文件名单一来源均已落地并在 220 验证；清单尚未驱动界面渲染 |

## 9. 评审清单

本节是设计评审问题清单，不是进度表；未勾选不代表未实现，进度只看“当前状态”。

- [ ] 四个核心对象字段是否完整。
- [ ] `active_egress` 唯一性是否在所有写路径成立。
- [ ] `SystemFlow.target` 是否只由 active 驱动。
- [ ] stop/uninstall 是否都先 quiesce。
- [ ] `disable`/`reenable`/运行中 `enable` 是否都按生命周期语义处理。
- [ ] 一个应用跨多个 scope 时，quiesce 是否原子。
- [ ] 应用升级是否先维护接管，再停服。
- [ ] 三种 `job_kind` 是否共用同一作业表、但各自有合法阶段路径和 `done` 语义。
- [ ] `reconciling` 是否保留 `interrupted_stage`，并区分 quiescing 中止补偿与 rolling_back 失败。
- [ ] 应用 TUN 子网是否做双向包含校验。
- [ ] IPv6 是否按 `ipv6_policy` 在数据面、DNS、UI 三处一致。
- [ ] 设备/组成员变化是否触发 `scope_reassign`。
- [ ] 已有 owner 时启动第二个应用是否返回三选项，而不是静默接管。
- [ ] TUN 失联是否标 `degraded` 并触发 failover，而不是只清 `registered`。
- [x] `proxy_ready` 与 `api_ready` 是否分开。
- [x] 主动探测是否只在有 standby 时启用，且不经过被测 TUN。（已定：改为独立 15s 探针，仅只读落库，不参与切备）
- [ ] `maintenance_restart` 是否被 `enable` 和升级共用。
- [ ] 用户 Flow 是否完全不能引用应用 egress。
- [ ] 应用 TUN 是否在接口、拓扑、Flow 页可见且不可编辑。
- [ ] `maintenance`、`both_down` 语义是否确认；`fallback_action` 已定 `direct`。
- [ ] `system_flow.flow_id` 是否与 `flow_configs.flow_id` 同为 `u32`，且除 TUN LAN-only 外物化后非空。
- [ ] 非 mihomo chain-0 目标是否被 preview 标 `unsupported` 且 publish 拒绝。
- [ ] 重启后 LAN-only Flow 是否仍 active，LAN 默认是否未被清空。
- [ ] Phase 1 是否保持零行为变更。
- [ ] 迁移是否可回滚。
- [ ] 测试矩阵是否覆盖三选项、手动停止、恢复、卸载。

## 9.1 本地门禁与 Git 钩子（每个 clone 设一次）

GitHub Actions 曾对本 fork 整仓禁用（判据见 §10 变更记录、台账 DP-114），2026-12-09 已恢复，但额度有限：文档提交走 `paths-ignore` 不触发、同 ref 新运行取消旧的（§10 v1.55）。本机门禁仍是常态关卡，部署还额外要求"门禁章"（§9.2）：

- 启用：`git config core.hooksPath .githooks`。仓库里只放模板，不设这一句钩子完全不执行。
- `pre-commit`：`scripts/check_c_format.sh`（pinned clang-format 19.1.7）+ `cargo fmt --all -- --check`，只看暂存文件。
- `pre-push`：只算推送区间（`remote_sha..tip`；远程无此分支退 `merge-base(origin/main, tip)..tip`；annotated tag 先解到 commit），调 `scripts/ci_local.sh --range` 挑门禁——映射规则只写在 `ci_local.sh` 里一份（`.rs`/`Cargo.*` → `check,clippy,fmt,test-core,test-apps,test-webserver`；`landscape-ebpf/src/bpf/**` → `cformat`；`landscape-webui/**` → `frontend,frontend-types,frontend-tests`；`scripts/*.sh` → `scripts`），快跑不含 `clippy-matrix` 与 `e2e`。
- 手动按改动面跑：`bash scripts/ci_local.sh --changed`（默认相对 `origin/main`）或 `--changed <ref>`、`--range A..B`。改动面在带 `.git` 的原仓库里算完，再搬去无空格副本执行。`--plan` 只打印会选哪些门禁、不执行，用来审计映射。
- 全量：`bash scripts/ci_local.sh`（14 项，含 `clippy-matrix`、`test-core`、`e2e`、`frontend-types`、`frontend-tests`、`scripts`）；打 tag 与发版前必须全量。
- node/pnpm：`scripts/setup_node_pnpm.sh`（无 root、幂等、装到 `~/opt/node`）。`ci_local.sh` 缺 node 时自动调它（`CI_LOCAL_AUTO_NODE=0` 关闭），`setup_ubuntu_build.sh` 在没有 pnpm 时也会调一次。
- 绕过：`PUSH_GATE=off` 或 `SKIP_HOOKS=1`（`PUSH_GATE=full` 反过来强制全量）。
- 结论行只对真跑过的门禁报绿：`--only` 少跑的项会列在 `未跑:` 之后，不当作全绿。
- `--strict`：SKIP（缺工具）与「`--only` 少跑」都算失败，用于 tag 前的最终全量。
- `pre-push` 的改动面取 `remote_sha..tip` ∪ `merge-base(origin/main, tip)..tip`：tag/新分支（`remote_sha=0`）与 rebase 后推送都会按真实改动面挑门禁。

## 9.2 部署入口（220）

- 一条命令：`bash scripts/release_220.sh [--dry-run] [--skip-ci] [--skip-build --bin <已有二进制>]` = 门禁章 → release 构建 → 部署。构建在无空格副本 `${CI_LOCAL_TREE:-$HOME/landscape-build}` 内跑（`LIBBPF` 的 `build.rs` 调 `make`，仓库路径含空格必炸），构建与部署都用同一个 `HEAD` 提交号，章 sha 对不上 HEAD 就停。
- 单段入口：`bash scripts/deploy_220.sh --bin <landscape-webserver> [--web <dist>]`。顺序是门禁章 → scp → 备份旧二进制（`bak-deploy-<sha>-<时间>`）→ `systemctl restart landscape` → 核对远端 sha256 与 `/api/version`，任一步失败自动回滚并退出。
- 门禁章：只有 `bash scripts/ci_local.sh --strict` 全量 14 项全绿才会写 `target/ci-local-stamp`（`result/sha/full/gates/time`，全量成功额外写 `full=1`）。部署脚本要求 `sha` 以 `--git`（默认当前 HEAD）开头、`result=pass`、`full=1`，`gates` 只能是纯数字且 `≥ 11`（只挡明显少跑的章，项数以盖章时写的为准，不在部署脚本里复制常数），否则直接拒绝上传——这就是"改了没跑门禁不许上机"那道机械关卡。章的有效范围按代码面算：章之后若只提交过 `docs/**` 或 `*.md`（与 CI `paths-ignore` 同口径），仍算有效并打印"之后仅文档变更"；只要有代码/脚本改动就必须重跑门禁。
- 只读前置：`--check-only` 不写远端，只验 sshpass 通道、现役二进制 sha256、服务状态与 `/api/version`；`--dry-run` 打计划不执行；`--skip-ci` 显式跳过门禁章（写进日志，正常不要用）。
- 构建注入：`build_env.sh` 会把 `git rev-parse --short=9 HEAD` 存成 `LANDSCAPE_GIT_SHA`，二进制 `/api/version.git` 才不是 `unknown`；显式给定该变量时不被覆盖。
- 日志：`release_220.sh` 每段结论即时追加到 `target/release-220.log`（门禁明细在 `target/release-220-gate.log`）。非交互 `wsl bash` 不读 `.bashrc`，脚本自己把 `~/.cargo/bin`、`~/opt/node/bin` 补进 PATH；WSL 会自行重启并清空 `/tmp`，所以不要指望 `/tmp` 里的日志还能读（DT-597）。
- 记录：每次成功部署在 `target/deploy-history.log` 追加一行（时间、host、git、二进制字节数与 sha256、前端 index sha256、回滚点、门禁章信息）。
- 复核的三条口径（都是踩过假守卫后定的）：① 远端 sha256 读不到就重试 6×3s，仍读不到才判失败并打印"不判定为一致"（不要用"读空即不一致"）；② `git` 字段只是溯源，**身份由 sha256 认定**——部署旧提交构建的预编译产物时 `git` 必然与 HEAD 不同，只有显式 `--git <sha>` 声称"就是这个提交"才当致命；③ `--web` 校验只认两件可观测事实：线上 `/ui/index.html` 的字节 sha 等于本地、`index.html` 引用的每个资产在 `static/` 里逐个 sha256 对齐。**不要**用 `/api/version.web_index_sha256`（服务端请求时现算，恒等），也**不要**用 HTTP 200 判资产存在（SPA 兜底对未知路径也回 200 + index.html）。
- 备份轮转：每次成功部署后 `rotate_backups()` 收敛为「与现役同 sha ≤2 份 + 不同 sha 的真旧版 ≤2 份」，先删后回 `KEPT` 清单，本地逐份打印 `- bak-deploy-… (sha …)`；异版份数为 0 时明说「没有异版回滚点，换版失败只能按提交号重建」，不假装有回滚点。
- 部署后自检：`--web` 部署完成后跑一次只读的同一套引用闭包体检，把 `static_check=missing:N orphan:M` 写进 `target/deploy-history.log`；引用缺失 → `rc=1`（部署本身成功，但页面会坏，必须让人看见）。判定逻辑抽成 `classify_static_output()`，`--selfcheck-classify <file>` 可用构造样本单独验证（缺失/仅孤儿/正常/空 → `1/0/0/0`）。
- `--git` 只在真按 HEAD 构建过时才传：`release_220.sh` 在 `--skip-build` 分支不传它（否则等于断言"你给的二进制出自 HEAD"，必然回滚）。deploy 侧默认从 HEAD 取时不强校验。
- `--web` 保的是**传输一致**，不保版本新旧：同名资产换旧内容仍会通过（部署的就是你给的内容）。版本正确性由门禁章与"构建、部署同提交号"保证，别拿它当版本证据。
- `--check-only` 增加静态页体检：算引用闭包（`index.html → *.css → url()` 字体、`*.webmanifest → "src"` 图标）后列孤儿；有引用缺失直接 exit 1，孤儿只报数。220 的 8 个历史 css bundle 已具名删净（`--check-only` 报 0/0）。
- 孤儿清理**默认开**：`PRUNE_STATIC` 缺省 1，`--keep-orphans` 关闭，无 `--web` 时静默置 0（纯二进制部署不受影响）；`--prune-static` 保留为显式开（幂等）。删法：按同一闭包删孤儿，`index.html`/`sw.js` 永不删，删后复查引用仍齐，不齐则整目录回滚 `static.prev`；闭包为空直接 abort。注意 `--web` 的 scp 是整目录替换，prune 主要兜"就地累积"的场景。
- 远端脚本用 `rscript()` 传：把本地脚本文件喂给远端 `bash -s`，不要在一层又一层的引号里拼多行命令（DT-622 那次保留名单只认第一个值就是这么来的）。

## 10. 变更记录

> **自 v1.22 起，实施流水改记在 [PROGRESS.md](PROGRESS.md) §5；本表只记文档版本变更**（一行一句话），不再逐条抄实测过程。历史长行保留原样，便于回溯。

| 日期 | 变更 |
|---|---|
| 2026-12-10 | 文档 v1.64：门禁补齐三处真空（`frontend-types` = `vue-tsc --noEmit`、`frontend-tests` = `vitest run`、`scripts` = `bash -n` + `shellcheck -S warning`），门禁 11→14 项；`frontend` 此前只有 `prettier`，类型错/单测红/打包失败都能推进 main。新增 `scripts/check_scripts.sh`，并修掉 25 个脚本里既有的 11 处 warning（含 `build_env.sh` 的 `IMAGE_NAME` 未 export → `build_docker.sh` 读空串、`install.sh --purge` 解析后无人使用）。门禁章多写 `full=1`，部署侧 `gates` 只要求纯数字且 ≥ 11，不再复制常数。CI 加 `shell-format-check` job 与两个前端步骤（共七个 job）。出口页把「没在用」与「用了但坏了」分开：未参与分流的接线标「未启用」+ 说明行，逐项健康事实照旧列出 |
| 2026-12-09 | 文档 v1.63：部署守卫收成默认行为（孤儿清理默认开 + `--keep-orphans`、备份轮转同版≤2 + 保留清单 + 无异版告警、部署后自检写 `static_check` 且引用缺失返回 1）；新增 [v6-slice-unblock.md](v6-slice-unblock.md) 记录 v6 对称切片的卡点实测、三条解阻塞路径与六条验收矩阵 |
| 2026-12-09 | 文档 v1.62：静态页体检进一步收成"能自动维持"。220 的 8 个历史 css bundle 具名删净（13→5 文件、5,292K→4,004K、`--check-only` 报 0/0）；`deploy_220.sh` 新增 `--prune-static`（删孤儿、保引用、失败回滚 `static.prev`）；全链路 `release_220.sh --web` 首跑换现役为 `4a53ef5b`（`git=a8df341c0`） |
| 2026-12-09 | 文档 v1.61：部署关卡补三项长期能力。`--check-only` 加静态页体检（引用闭包 + 孤儿清单，首版只追一层误报 12 项、修完 8 项真孤儿）；`release_220.sh` 的 `--git` 只在自建分支传（`--skip-build` 不传，否则自锁）；`--web` 语义边界写明（保传输一致、不保版本新旧）；新增 `rscript()` 走 `bash -s` 传远端脚本。台账 DT-622 / DT-623 / DT-624 / DT-625 / DT-627 / DT-629 |
| 2026-12-09 | 文档 v1.60：部署复核的三条口径与备份轮转写进 §9.2。① 远端 sha256 一次读空即判回滚改为 6×3s 有界重试；② `git` 字段只作溯源、身份由 sha256 认定，只有显式 `--git` 才致命；③ `--web` 改为「线上 index 字节 sha == 本地 + 引用资产逐个 sha256 对齐」，明确禁用 `/api/version.web_index_sha256`（服务端现算、恒等）与 HTTP 200（SPA 兜底对未知路径也 200）。同轮加 `rotate_backups()`（同版≤3 + 旧版≤2）。台账 DT-627 / DT-629 |
| 2026-12-09 | 文档 v1.59：发布入口收成一条命令。新增 `scripts/release_220.sh`（门禁章 → release 构建 → 部署，章 sha 与 HEAD 绑定、构建与部署同提交号），2026-12-09 首次端到端跑通：220 现役换成 `794d7278`（63,371,136 B，`LANDSCAPE_GIT_SHA=e1dff48fe`）。实跑修两个真问题：非交互 `wsl bash` 不读 `.bashrc`（`cargo: command not found`，脚本自补 PATH）；WSL 自行重启清空 `/tmp`，日志改落 `target/release-220.log`。台账 DT-597；§4 运行态同步到 18:20 实测 |
| 2026-12-06 | 建立设计文档集，整理接线契约、Scope 状态机、生命周期安全、Phase 1 迁移和应用能力清单 |
| 2026-12-06 | 设计审阅补齐：disable/reenable、跨 scope 原子性、升级维护接管、子网重叠与 IPv6、组成员重解析 |
| 2026-12-06 | 增加 `design-review-notes.md`，记录 11 项漏项、证据与未覆盖项 |
| 2026-12-06 | Phase 1 DDL 对齐 `flow_configs`：`system_flow_id` 主键，`flow_id`/`flow_config_id` 物化前为空；补错误码阶段列与状态迁移表 |
| 2026-12-06 | 补 `maintenance_restart`、`probe()` 契约、UpdateJob 结构、生命周期 UI 入口 |
| 2026-12-06 | 固定 v1 默认：`fallback_action=direct`、`ipv6_policy=direct`；新增 `phase-1-migration.sql`，SQLite 建表、约束与回滚验证通过 |
| 2026-12-06 | 补 `update_jobs` / `update_scope_actions` DDL 与 `reconciling` 恢复；`scope_actions_json` 改为 API 读模型 |
| 2026-12-06 | 补作业阶段迁移表、scope 动作 `reverted` 补偿态、重启恢复表与 reconcile 判定；终态字段约束进 SQL |
| 2026-12-06 | 补 `job_kind`/`error`/`skipped`，校正 `channel` 只用于 upgrade；新增现有 `kernel.rs` 字段/阶段映射与迁移顺序 |
| 2026-12-06 | 补 `interrupted_stage`：`reconciling` 前记录旧阶段，区分 quiescing 中止补偿与 rolling_back 一律失败 |
| 2026-12-06 | 冻结 Phase 3.5 作业模型：三种 `job_kind`、各自阶段路径、`done`/`failed` 语义与验收项 |
| 2026-12-06 | 新增 Phase 3.5 作业模型实施计划：编码顺序、代码触点、旧 JSON 迁移、API 兼容与回退 |
| 2026-12-06 | 修正内核备份/替换顺序：`backing_up` 只复制，`installing` 停服后原子覆盖；`reconcile` 处理目标缺失 |
| 2026-12-06 | Step 1 落地：新增 `update_jobs` / `update_scope_actions` 迁移与实体，migration crate 约束测试通过 |
| 2026-12-06 | Step 2 / 6 落地：`JobState` 补 `job_kind`、`interrupted_stage`，`channel` 改可空；前端回滚/上传分支改读 `job_kind` |
| 2026-12-06 | Step 3 落地：`swap_in` 拆 `backing_up → quiescing → installing → restarting → gating`；`rollback` 改原子覆盖；`quiescing` 暂复用 impact 快照 |
| 2026-12-06 | Step 4 落地：`run_job` 统一三条入口，`install_plan` 收口替换/重启/闸门/manifest；只有 `upgrade` 允许自动回滚，`rollback`/`upload` 失败强制 `rolled_back=0` |
| 2026-12-06 | Step 5 落地：`load_job` 按早/后段分流并落 `interrupted_stage`；`reconcile` 判定矩阵、备份按文件名排序、`installing` 恢复停服前二进制；新增核对接口与前端按钮 |
| 2026-12-06 | Step 7 基础矩阵：220 跑通 upgrade/rollback/upload 的 `done`、`done + skipped=1`、`failed + rolled_back=1`、`failed + rolled_back=0`；补 `systemctl reset-failed`，避免自动回滚被 start-limit 拒绝启动 |
| 2026-12-06 | Step 7 收口：补阶段迁移强制落盘、`target_sha256`、`impact::restore` 已恢复项按成功、`rolling_back` 中断按旧内核健康记 `rolled_back=1`、后段 `reconcile` 恢复影响面；220 六个阶段杀面板与 9 条应用级影响面全部通过 |
| 2026-12-06 | 维护窗口互斥实测：作业 `running` 或 `reconciling` 时 install/start/stop/disable/uninstall/enable/reenable 共用 409 `E_APP_MAINTENANCE`；scope 级 standby/direct/drop 影响面与 `update_scope_actions` 留待 Phase 1 运行时 |
| 2026-12-06 | Step 8 `update_jobs` 落库：三条入口生成 `job_id`，JSON 同步写 + DB 非阻塞队列串行 upsert；DB 失败不阻断作业；只跟阶段/终态，`created_at` 首次后不改；瞬时 `done`/`reconciling` 补 DDL 必填字段；220 实测 upgrade/rollback/upload 三行与上传失败行均落库 |
| 2026-12-06 | Phase 1 在 220 验收：四表迁移、启动回填、只读 API、旧 Flow 诊断；修复 `routes!` 把列表与详情放同组导致的启动 panic，`ffeb0f0f` + `46d25237`，部署二进制 `87a00832` |
| 2026-12-07 | Phase 2 落地：SystemFlow 发布、TUN chain-0 门禁、`preview`、`switch`/`failback`/`takeover`；新增 `phase-2-system-flow.md` |
| 2026-12-07 | 修复 LAN 默认切 TUN 不生效：`tc_lan_ingress` 在 LAN cache 前查 `rt4_lan_default_map`；修复重启把已发布 LAN-only Flow 写回 `pending`，提交 `645fbd9e` |
| 2026-12-07 | 220 两次重启验收：`system_flow=active / flow_id=0 / flow_config_id=NULL`，map 16 条，LAN 走 TUN，SSH 22 正常 |
| 2026-12-07 | preview 的 scope 不存在改为 404 `E_SCOPE_NOT_FOUND`，OpenAPI 与 Phase 2 文档同步 |
| 2026-12-07 | 文档状态收口：README 增加唯一“当前状态”表；各文档改为“已实现记录 / 目标契约 / 未开始 / 历史记录”；修正 Phase 3.5“Phase 1 运行时尚未存在”的过期陈述 |
| 2026-12-07 | 同步 Phase 3 自动切备与 Phase 5 sing-box TUN 落地：状态表、文档性质列与能力清单改为“已实现（待合并）”，缺口收敛到 `both_down`、主动探测、数据面清理 |
| 2026-12-07 | PR #4 / #5 合并进 `main@bfa33aaa`；状态入口改为“已实现”，220 运行二进制与合并提交差异仅 clippy allow 和文档 |
| 2026-12-07 | Phase 3 `both_down` 落地：主备双挂清 `rt4_lan_default_map`、`system_flow` 置 disabled，LAN 回直连；主优先自动恢复，恢复绕过 30 秒冷却与 1 小时 3 次上限 |
| 2026-12-07 | 面板 stop/disable/uninstall 对 sing-box 调用 `unregister_singbox`，active sing-box 被停时撤 TUN 路由并清 map，不再留死 ifindex |
| 2026-12-07 | 220 验收：双停后 map 0、`state=both_down`、`compiled_revision+1`；单起 mihomo 后 14 秒回 `normal`、map 16；面板停 active sing-box 后 map 0 |
| 2026-12-07 | 补 `standby_active` 备挂自动回主：备位就是 active，失败候选改为 `preferred_primary`，避免主健康却误进 `both_down`；220 停 active sing-box 后自动回 `normal`，map 16 |
| 2026-12-07 | `both_down` 恢复重置 `switch_count_1h` / `last_switch_at`，恢复本身不再耗尽下一轮故障转移预算；最终 220 二进制 `54676e87` |
| 2026-12-07 | PR #6 五项检查全 pass（rust-check 5m40s、config-cli-e2e 4m26s、c-format 5m20s、frontend-format 35s、rust-format 15s），合并进 `main@d0880d1d` |
| 2026-12-07 | 补 VLESS/Trojan Reality 节点链接：保留 `pbk`/`sid`/`fp`，sing-box 生成 `tls.reality` + `tls.utls`；TCP 不再写非法 `transport.type=tcp` |
| 2026-12-07 | 220 用真实 VLESS Reality 节点验收：面板保存 profile 后 mixed 7892 出口 IP 为节点；LAN 命名空间经 map → TUN2 出网；停 mihomo 自动切 sing-box 后仍真实出网，主恢复后 failback |
| 2026-12-07 | PR #7 五项检查全 pass，Reality 节点链接合并进 `main@e66c6f1f` |
| 2026-12-08 | Phase 4 只读页落地：`/network/egress` 聚合 KPI、Scope、应用接线与切换时间线；只读、15 秒轮询；220 1440/390 明暗四图无横向溢出 |
| 2026-12-08 | 修复接线 reconcile 重置 scope：面板重启不再把 `standby_active` 改回 primary，也不覆盖 `last_reason`；220 切备后重启仍为 sing-box active，220 二进制 `961e20c0` |
| 2026-12-08 | PR #8 五项检查全 pass（rust-check 5m54s、config-cli-e2e 3m38s、c-format 14s、frontend-format 41s、rust-format 20s），Phase 4 与 reconcile 修复合并进 `main@0b7b2ab3` |
| 2026-12-08 | Phase 3.5 scope 维护接管接入三入口：`quiescing` 前按 scope 判定 `switch_to_standby` / `fallback_direct` / `noop` 并写 `update_scope_actions`；220 跑通主用→备位、备位→主用、`fallback_direct` 三条方向；修掉释放阶段用旧 `version` 清 `maintenance` 的 CAS 失效 bug |
| 2026-12-08 | PR #9 五项检查全 pass（rust-check 6m7s、config-cli-e2e 3m42s、c-format 14s、frontend-format 42s、rust-format 13s），合并进 `main@61c3290e`；220 运行二进制 `04be108b`，最终态 `normal` / mihomo active / sing-box standby / `maintenance=false` |
| 2026-12-08 | 220 验 `fallback_action=drop` 拒绝保护：作业 `failed` 于“drop 数据面尚未实现”，scope、`maintenance` 与 LAN 默认 16 条均未变；测完 `fallback_action` 改回 `direct`，220 清理测试包与旧备份后磁盘 89% → 72% |
| 2026-12-08 | 补 `update_scope_actions` 第五个动作类型：迁移 `m20261208_010000_scope_action_switch_to_primary` 用重建表方式扩 CHECK，`down` 把新值折回 `switch_to_standby`；220 复跑“升级备位”场景得到 `switch_to_primary` 行、窗口 `normal`/mihomo/`maintenance=true` → 作业后 `normal`/mihomo/`maintenance=false`；同时修掉 main 上长期红的 rollback 边界单测并把 database 单测纳入 `check.yml` |
| 2026-12-08 | PR #10 五项检查全 pass（rust-check 6m11s、config-cli-e2e 3m58s、c-format 15s、frontend-format 48s、rust-format 15s），`switch_to_primary` 合并进 `main@7888f7a6`；合并后重编 fast 二进制 sha 仍为 `34da6e6b`（本轮后续只改格式化与测试代码，产物字节不变，220 无需重部署） |
| 2026-12-08 | `fallback_action=drop` 改成真实打丢：新增独立开关 map `lan_default_drop`（不动 `route4_target_info` 的 8 字节布局，避免 pinned map 复用失败），v4/v6 LAN ingress 在广播判断后、LAN cache 前 `TC_ACT_SHOT`；维护窗口无健康候选、`both_down` + drop、面板重启补布防、发布成功撤防全部接线；220 实测 A/B（未布防 0 条 drop 日志 / 布防 4 条）、双停 drop、窗口 `fallback_drop` 动作行与 `manual_hold`/`maintenance_drop`、释放撤防全部通过，二进制 `ddc61ffc`（Step 3.5.3） |
| 2026-12-08 | 220 收尾：测试用的 `DROPTEST` 尾标内核用产品自带升级流程（`POST /apps/sing-box/kernel/upgrade` `force=true`，镜像 gh-proxy.com）重装为官方 `v1.14.8`（sha `f2cee371…`，`binary_ok=true`，三服务 active），`veth ta` / netns `probe` / pinned 探针 / `/tmp` 测试脚本全部清场；mihomo 仍是带 `P35DFIX` 尾标的测试包（活跃出口，未在无维护窗口时替换） |
| 2026-12-08 | PR #11 五项检查全 pass（rust-check 6m15s、config-cli-e2e 4m18s、c-format 16s、frontend-format 44s、rust-format 14s），`fallback_drop` 数据面合并进 `main@00fefbc3`；220 已运行同一份源码编出的 `ddc61ffc`（合并内容与实测二进制只差 rustfmt） |
| 2026-12-08 | `drop` 期间给路由器自己的 LAN 地址留白名单：新增 `lan_default_drop_allow_v4`（key `__be32` / value `u8` / 16 条），v4 ingress 布防时先查豁免表、命中打 `ALLOW` 并走原路径，未命中才 `TC_ACT_SHOT`；控制面由 `lan_host_ipv4_addrs()` 从 `ipv4_lan_ifaces`（跳过 `WanReachable`）收集地址，`set_lan_default_drop` 改 `async` 并每次布防整表重写、撤防清空；220 数据面四态 A/B 与 `both_down` 端到端（应用自动写入 `192.168.5.1`）通过，两张 map 恢复后均空（Step 3.5.4） |
| 2026-12-08 | PR #12 五项检查全 pass（rust-check 6m23s、config-cli-e2e 5m3s、c-format 20s、frontend-format 48s、rust-format 15s），`drop` 白名单合并进 `main@148852b7`；220 已运行同一份源码编出的 `3876128d`（合并内容与实测二进制只差 rustfmt 与提交包装） |
| 2026-12-08 | 220 用产品自带升级把 mihomo 从带 `P35DFIX` 尾标的测试包还原为官方 `Mihomo Meta v1.19.34`（`channel=stable`、镜像 `ghfast.top`、包 22.7 MB、`downtime_ms=2604`、`egress_before/after=true`）；窗口内 scope 切到 `standby_active`/sing-box（`switch_to_standby`、`last_reason=kernel_upgrade`），作业 `done` 后按当时规则停在备位，手动 `failback` 回 `normal`/mihomo（version 70）；三个服务 active、`rt4_lan_default_map` 16 条、两张 drop map 均空、7891/7892 实际出网均为节点 `45.32.139.184`（Step 7 `active + standby` 矩阵第一批） |
| 2026-12-08 | 切备成功改为自动回切：`maintenance_release` 的判定抽成 `plan_maintenance_release`（`AutoFailback` / `Restore` / `Revert` / `Keep`），`switch_to_standby` 成功回切 `before_active`，`switch_to_primary` 保持，回切失败保持备位并记 `auto_failback=false` 而不记 `failed`；220 两次上传窗口（`downtime_ms` 2522 / 2605）都自动收敛回 `normal`/mihomo、version 70→74→78，动作行 `switched_to=mihomo`（Step 3.5.5） |
| 2026-12-08 | PR #13 五项检查全 pass（rust-check 4m57s、config-cli-e2e 5m9s、c-format 16s、frontend-format 29s、rust-format 21s），切备自动回切合并进 `main@378fd1ca`；220 已运行 `5d495ae8`（与合并内容只差 rustfmt 与提交包装），收尾态 `normal`/mihomo/version 78 |
| 2026-12-08 | 补 `active + direct` / `active + drop` 两格时暴露真实缺陷：窗口内 mihomo 重启触发 `ensure_default_scope`，把有意置空的 `active_egress=NULL` 当“未迁移”补回主出口，窗口提前结束、`last_reason=migration`、释放退化到 `Keep`。新增 `wiring_reconcile_should_skip(state, maintenance)` 早退守卫与单测，72 passed；220 重跑三格（二进制 `c68752d7`）：`standby` 自动回切 `downtime_ms=2584`、`direct` `Restore` 2571、`drop` 撤防并还原 2689，三格窗口内重启全程保持接管态（Step 3.5.6） |
| 2026-12-08 | PR #14 五项检查全 pass（rust-check 5m10s、config-cli-e2e 5m2s、c-format 22s、frontend-format 42s、rust-format 15s），reconcile 守卫合并进 `main@50d63307`；220 已运行 `c68752d7`（与合并内容只差 rustfmt 与提交包装），收尾态 `normal` / mihomo active / sing-box standby / `fallback_action=drop` / 磁盘内核官方 `5b6644c4…` / 两张 drop map 空 |
| 2026-12-08 | `AutoFailback` 失败分支 220 实机验证：作业 `restarting` 后拆掉 `mihomo-tun`（进程活着、`state=degraded`），`ready_egress` 失败 → `maintenance_end` 记 `maintenance_auto_failback_failed`、scope 保持 `standby_active`/sing-box、动作行仍 `success`、`downtime_ms=2521`；顺带发现 `last_reason` 仍停在 `kernel_upgrade`，新增 `set_scope_reason`（重读版本再 CAS）在失败与 `Keep` 分支改写 `last_reason`，复测 v 122→124 且值正确（Step 3.5.5） |
| 2026-12-08 | PR #15 五项检查全 pass（rust-check 5m50s、config-cli-e2e 4m57s、c-format 18s、frontend-format 44s、rust-format 16s），`last_reason` 改写合并进 `main@5b1df51e`；220 运行同一份代码的 fast 构建 `2e7cdd66`，收尾态 `normal`/mihomo、官方内核 `5b6644c4…`、两张 drop map 0 元素 |
| 2026-12-08 | 出口页补「维护结束但仍在备位」提示：`EgressScopes.vue` 按 `standby_active + maintenance=false + last_reason=maintenance_auto_failback_failed` 在 scope 行插 warning 提示（未回切目标 / 当前承载出口 / 事件 `detail.error` / `POST /scopes/{id}/failback`），事件行按结局判色；补齐 `maintenance_*`、`kernel_upgrade` 与对应 event 的中英文案（此前一律“其他事件 / 原始 key”）；1440/390 亮暗四张 + 常态对照两张实测，无横向溢出（PR #16） |
| 2026-12-08 | PR #16 五项检查全 pass（rust-check 5m15s、config-cli-e2e 5m35s、c-format 21s、frontend-format 32s、rust-format 17s），提示块合并进 `main@a419b8ac`；渲染证据不复现瞬时态、不动 220：只读接口快照 + `vite preview` + Playwright 路由拦截，`gap-light/dark` 1440 与 390 四张 + `normal-light` 两张（`gapVisible=false`），`scrollWidth==innerWidth`；220 静态目录维持最新 dist，收尾态 `normal` / mihomo / `last_reason=manual_switch` / v125 |
| 2026-12-08 | v6 豁免表跑通数据面 A/B（官方 CLI 产物 `8b4b0e38`，br-lan ingress prog 3239）：S1 空表 3×DROP、S2 前 16 B 写 `fd00:5::1` 后 3×ALLOW 且 ping 0% loss、S3 回空表 3×DROP、S4 撤防无日志；命中豁免表改为直接 `TC_ACT_UNSPEC`（此前 ALLOW 后继续走 LAN v6 路由查找，`rt6_lan_map` 空时照样丢）。link-local 实测天然豁免：`is_broadcast_ip6` 对 `fe80::/10` 先返回 UNSPEC，布防空表时 ping br-lan link-local 仍 0% loss 且无日志，故表里只放配置过的 LAN 全局地址，试过的 `/proc/net/if_inet6` 兜底收 link-local 已回退。控制面端到端在 220 造不出：停 app 落 `manual_hold`、app 单元 `Restart=always` 且未启用自动故障转移，120 s 仍 `normal`，维护窗口需真实作业，故布防下发只有单测 |
| 2026-12-08 | 回退 `/proc/net/if_inet6` 兜底后重打官方 CLI 产物 `34ca20c0`（63,010,976 B）部署 220：服务 active、br-lan ingress `tc_lan_ingress_route` id 3545（tag 仍 `694d22ef4225c485`），同一份 S0–S4 复跑仍 S1/S3 3×DROP、S2 3×ALLOW 且 ping 0% loss、S4 无日志；core 单测 163 passed，clippy 全绿 |
| 2026-12-08 | **v6 豁免的控制面端到端补齐**：先用 `PUT /api/v1/services/lan_ipv6`（服务路由在 `/services` 前缀下，`/api/v1/lan_ipv6` 是 404）给 `br-lan` 配静态 `fd00::/56`（group `ra`+`na` 且 `pool_index=1`、`ra_flag.managed_address_config=false`），`br-lan` 得到 `fd00:0:0:1::1/64`；停 sing-box 去掉健康备位、`fallback_action=drop` 后用 `upload` 作业开真实维护窗口：`restarting`/`gating` 阶段 scope `manual_hold`/`maintenance_drop`，pinned `lan_default_drop` 1 条、`allow_v4` 为 `192.168.5.1`、`allow_v6` slot0 = `fd00:0:0:1::1`；netns 客户端 ping `fd00:0:0:1::1` 0% loss + `ALLOW lan default v6`，ping `fd00:99::1` 100% loss + `DROP lan default v6`，释放后两表清空、`fallback_drop`/`restore_active=1`；对照组 `active+standby` 同一作业走 `switch_to_standby`、drop 表全程 0 条——布防只在切备不可用时发生 |
| 2026-12-08 | 测完 `DELETE /api/v1/services/lan_ipv6/br-lan`，`br-lan` 回到仅 link-local、`allow_v6` 恢复单条全零表；220 收尾态 `normal` / mihomo active / sing-box standby / 两张 drop map 0 元素 / 内核为官方 `5b6644c4…` |
| 2026-12-08 | 文档 v1.20：CI clippy 升 `--all-targets` 并入 `main@55cc76d3`；细节见 PROGRESS §2 |
| 2026-12-08 | 文档 v1.23：发布失败回滚修复（`Model → ActiveModel` 只写显式列的陷阱，改逐列快照），新增 DB 级单测 3 条，220 换装 `38c81450` 并实测回滚到位；细节见 PROGRESS §2/§5、台账 DT-484 / DT-486 / WT-99 |
| 2026-12-08 | 文档 v1.24：多 scope 断点 3 复核为「LAN 默认出口全局单例」，顺序改为先补数据面按 CIDR 的 TUN 目标集合；见 PROGRESS §3、台账 DT-487 |
| 2026-12-08 | 文档 v1.25：多 scope 数据面落地 `rt4_lan_scope_map`（LPM trie 按客户端源 CIDR，flow 0 优先于 LAN 默认与目的缓存），220 换装 `69d286d3` 并实测四条 LPM 断言；见 PROGRESS §2/§4、台账 DT-488 / DT-489 / WT-100 |
| 2026-12-08 | 文档 v1.26：多 scope 成员控制面（`scope_cidr` 表 + `POST/PUT/DELETE /scopes`、重叠 `422 E_SCOPE_OVERLAP`、启动/变更/切换后整表重灌 scope map），`scope-failover.md` §1.3 新增契约；见 PROGRESS §2/§3/§4 |
| 2026-12-09 | 文档 v1.27：多 scope ③ 发布收窄落地（非默认 scope 走 `lan_scope_redirect`：指针 + 摘要 + LPM，不造 `flow_configs`；preview 给 `mode`；delete 只挡真 flow）+ 应用 TUN 改名（`mihomo-tun` / `singbox-tun`，迁移 `m20261209_010000`、旧名过渡兼认、建 scope 命名守卫）；220 换装 `3a989291`，create→preview→publish→PUT cidrs→delete 全链 200，默认 scope/16 槽/`flow_match_map` 未扰动；见 PROGRESS §2/§4、`scope-failover.md` §1.4/§1.5、台账 DT-505 / DT-506 / DP-105 |
| 2026-12-09 | 文档 v1.28：按源地址的分流矩阵实测（netns + veth 挂 `br-lan`，判据为两块 TUN 的 `rx_bytes` 增量）：`group 192.168.5.208/28` 与 `device 192.168.5.224/27` 各一组，scope 内源地址只打 `singbox-tun`、域外只打 `mihomo-tun`（各 5140 B），发布/删除/默认 16 槽/`flow_match_map` 全符合契约；`scope-failover.md` 新增 §1.6；见 PROGRESS §2/§4、台账 DT-507 |
| 2026-12-09 | 文档 v1.29：切片 scope 健康巡检与自动回落落地——`health_tick` 遍历全部 scope、单出口 scope 无备位直接回落、`both_down` 只让默认 scope 动全局 16 槽/断网开关、切片回落改为撤自身 LPM 成员并记 `both_down_slice_fallback`；220 停/启 sing-box 各一次实测（+35s 回落 `/28` 改走 mihomo Δ5140、+45s 自动恢复重发布回 singbox Δ5140，默认 scope/16 槽未动）；`scope-failover.md` 新增 §1.7、§5.2 补切片语义；见 PROGRESS §2/§4、台账 DT-508 |
| 2026-12-09 | 文档 v1.31：出口页标签与成员展示按 API 口径对齐——标题改消费 `GET /scopes` 信封的 `membership`（`source_cidr` → 「按源 CIDR 归属」），只读标签下放到 `item.readonly`（仅 `default_lan`），`standby_egress == active_egress` 统一显示「与当前出口同一」，scope 行补成员地址；220 静态页换 `index-A1YXy4pg.js` 并回读（文案命中、资产 200）；v6 对称切片因 220 两块 TUN 无全局 IPv6、无 v6 默认路由判为阻塞，本轮不写数据面；见 PROGRESS §2/§3/§4/§5、台账 DT-517 |
| 2026-12-09 | 文档 v1.32：生命周期收口——`app_stop` / `app_uninstall` 补 `impact::quiesce`（先撤引用再停进程），`app_start` 监听成功后 `impact::restore` + `reattach_after_start`（只回挂 `preferred_primary` 等于本接线、active 为空、`manual_hold` 的 scope，失败逐 scope 回滚）；220 探针 FLOW 201 验证 quiesce/restore 与 stop→start 回挂，LAN 槽 0/16 往返；`scope-failover.md` §5 补契约；见 PROGRESS §2/§3/§4/§5、台账 DT-518 / WT-106 |
| 2026-12-09 | 文档 v1.33：出口页补两个只读入口——切换记录「显示全部」弹层展示该 scope 全部事件（含例行 Flow 发布，默认面仍 24 条且不含发布，弹层 88vh、内容区独立滚动），接线行「详情」抽屉展示 TUN 子网/ifindex/代理/控制/DNS 端口/MTU/最近检查/接线与链路 ID/健康项；`get_failover_events` 的 `limit` 改为可选（不传取全量）；补 `scope_reattach`/`scope_membership`、`app_start` 等原因与 `api` 发起方标签；220 静态页换 `index-8fTAYEA4.js` 并回读（五条文案命中、资产 200），实测事件 234 条；见 PROGRESS §2/§3/§4/§5、台账 DT-523 / WT-107 / WT-108 / WT-109 |
| 2026-12-09 | 文档 v1.34：Phase 4 收尾——出口页新增分流拓扑卡（LAN 来源/scope 成员 → 作用域判定（类型·状态·原因）→ 当前出口（应用·网卡 + 子网 + 代理端口）），下方出口池列出全部 app 接线（健康点 + 网卡 + 健康文案），页脚交代兜底动作与 IPv6 直连口径；连接线用 CSS 绘制、390 单列堆叠；e2e 增拓扑断言；220 静态页换 `index-CnJZ0yRG.js`（3,695,313 B、资产 200、`分流拓扑`/`出口池` 各命中 1）；`scope-failover.md` 新增 §12；见 PROGRESS §2/§3/§4/§5、台账 WT-110 |
| 2026-12-09 | 文档 v1.35：Phase 3 主动探测落库——独立 15s 探针（`WIRING_PROBE_SECS`）每轮真连控制器、真读 `/proxies`、真发 `CONNECT`，把 `controller_ok`/`api_ready`/`proxy_ready`/`dns_port_ok`/ifindex 写回 `health_json`，只读不动 state；前端健康总判定纳入代理出口与控制接口，接线行/详情抽屉新增两项标签；220 换装 `c400d7c0`（63,300,448 B），实测 `checked_at` 15s 递增、两接线探针字段由 null 变真值；sing-box 无 DNS inbound 致 `dns_port_ok` 恒 false（记 PROGRESS §3 #4）；`app-wiring-contract.md` 新增 §7.1；见 PROGRESS §2/§3/§4/§5、台账 DT-524 |
| 2026-12-09 | 文档 v1.36：事件列表分页与保留——`GET /failover-events` 支持 `limit`（默认 50、上限 200）/`offset` 并回 `total`，排序补 `event_id DESC`；`health_tick` 6h 闸门按 scope 清理超 2000 条、单轮 ≤5000 条，按 `event_id` 删；出口页「显示全部」改 50 条/页翻页、列表独立滚动；220 换装 `4148cb07`（63,320,992 B），实测 `total=234` 两页不重叠、缺省页 50 条，静态页 `index-0oVbfohr.js`；`app-wiring-contract.md` 新增 §7.2；见 PROGRESS §2/§3/§4/§5、台账 DT-525 / DT-526 |
| 2026-12-09 | 文档 v1.37：备出口补 DNS 入口——sing-box 1.12 起无 `dns` 入站类型，改以 `land-dns`（udp）/`land-dns-tcp`（tcp）两个 `direct` 入站共用回环 1054，`override_address/override_port` 改写到 `127.0.0.1:53`（Ostium 统一解析），route 规则固定插 `rules[0]` 走 `direct`；`network` 必须显式写（留空时两协议都不监听，且 `check` 仍通过）；220 换装 `daaee447`（63,322,848 B）、`PUT profile` 重编译，`ss` 见 1054 UDP+TCP、UDP/TCP 查询各 `rcode=0 ancount=3`，探针 `dns_port_ok=true`，scope 未动；`app-wiring-contract.md` 新增 §7.3；见 PROGRESS §2/§3/§4/§5、台账 DT-527 |
| 2026-12-09 | 文档 v1.38：`proxy_ready` 收紧——原判据 `CONNECT www.gstatic.com:443` 只看 200，该域名被 `geosite-cn` 判 `direct`，订阅清空的备位（`nodes=0`/`selected=block`）仍报绿并与 insight 互否；改探 `1.1.1.1:80` 且必须在隧道里读到响应首行，再叠 `/proxies` 真节点数 > 0（`Block` 计入内建），`refresh_wiring_health` 与 `egress_proxy_ready` 共用；220 换装 `13854388`（63,327,744 B），sing-box `proxy_ready` 变 false、`state=degraded`，mihomo 仍 true，scope 未动；`app-wiring-contract.md` 新增 §7.4；见 PROGRESS §2/§3/§4/§5、台账 DT-530 |
| 2026-12-09 | 文档 v1.39：Phase 6 首片落地——`landscape-apps/src/manifest.rs` 是资源值唯一来源（端口/网卡/子网引用 `compile.rs`、`singbox.rs` 常量），`validate()` 查出口能力一致性/非出口应用进主备/端口与网卡子网重复并回机器码，`GET /apps/manifests` 回 `{ok, issues, items}`，启动时逐条打 error 日志，`impact::endpoints()` 改从清单取；220 换装 `829fd432`（63,364,800 B），`ok=true`/3 items/`dup_ports={}`；`app-capability-manifest.md` 升 v1.5 并新增 §7；见 PROGRESS §2/§5、台账 DT-531 |
| 2026-12-09 | 文档 v1.40：CI 门禁补齐——Code Quality Check 新增 rust-unit-tests（apps 69 条 + webserver 90 条 / 1 ignored，与 rust-check 共用缓存）；顺手修好从 758c434f 起一直红的 c-format-check（route4_lan_scope.h 尾注释按 .clang-format 的 SpacesBeforeTrailingComments: 2）；main@1a7c590b 的 run 六个 job 全绿，日志实测 69/90 两条 	est result: ok；见 PROGRESS §1/§2/§5、台账 DT-532 |
| 2026-12-09 | 文档 v1.41：本地门禁落地——.githooks/pre-commit + scripts/check_c_format.sh（固定 clang-format 19.1.7、缺二进制自动拉 wheel、Windows 转交 WSL），负例被拦/正例 150 文件通过；同期 GitHub Actions 不再生成新 run（a8bcbe05/692ea04b 的 check-runs=0、c95a5d1e run queued 且 jobs=0），最后真实验证为 1a7c590b；main@a8bcbe05；见 PROGRESS §1/§3/§5、台账 DT-533 |
| 2026-12-09 | 文档 v1.42：Phase 6 第二片——健康探针改按能力清单采样（`apply_manifest_capabilities` 用 `tun`/`dns`/`controller`/`provides_egress` 把不适用项压成 `false`，`refresh_wiring_health` 先判清单再决定是否发请求），单测 `probe_only_collects_signals_the_manifest_declares`；220 换装 `4b5fcd27`（63,365,472 B），两接线 `health_json` 除 `checked_at` 外逐键与换装前一致；`app-capability-manifest.md` 升 v1.6 并新增 §8；顺手修掉 README 中两处被误写成 CR 的字节（`rust-unit-tests`、`route4_lan_scope.h`）；见 PROGRESS §2/§4/§5、台账 DT-534 |
| 2026-12-09 | 文档 v1.58：部署关卡首跑。`deploy_220.sh` 第一次全程真跑成功：章 → 上传 → 备份 → 重启 → 轮询 → `sha256=89ca5bbd…` 与 `/api/version.git=4b2bf7416` 双一致 → 部署记录落盘。首跑暴露并修掉三个真问题：重启即断网不能同步校验（改有界轮询 + `timeout -k` + `ServerAliveInterval`）、回滚覆盖运行中二进制必 `ETXTBSY`（改 `stop→cp→start`）、`remote … | tr` 在 `timeout` 杀掉 sshpass 后永久挂起（改 `rout()`）；读不到 `/api/version` 时改记 `api_verify=unreadable` 而非谎称核对过。另清理 7 份同版重复备份（释放 423 MB），保留旧版回滚点 + 最新一份。台账 DT-593 / DT-594；提交 `6715a272` 的 CI run `48272109852` 六 job 全绿 |
| 2026-12-09 | 文档 v1.57：部署关卡入库 + CI 复验。`c96f9765` 推送触发 run `48256416363`，六个 job 全绿，`config-cli-e2e` 内含 common（353 passed）与 database（110 passed）的 lib 回归，等于给本地 `test-core` 一份第二意见；`deploy_220.sh` 以 `100755` 入库（`git ls-files -s` 核过）；文档-only 提交 `17b4f7e2` 零 run（`paths-ignore` 生效）。台账本轮发生两次事故并已修复：DT-576 撞号重编为 DT-579；上一轮"门禁对等"条目被并行会话整文件写回吞掉，按新号 DT-580 重补（见 `sync_toc` 四文件一致）。 |
| 2026-12-09 | 文档 v1.56：部署前置关卡。新增 `scripts/deploy_220.sh`——门禁章（`ci_local.sh --strict` 全量全绿写的 `target/ci-local-stamp`，含 sha/11 项/时间）通过才允许 scp，之后备份旧二进制、重启、核对远端 sha256 与 `/api/version`，失败自动回滚，成功在 `target/deploy-history.log` 留一行；另给 `--check-only`（只读体检 ssh 通道与现役 sha）与 `--dry-run`/`--skip-ci`。实测六条分支：无章 exit 1、章 sha 不符 exit 1、`gates=5` exit 1、章正确 → dry-run 打印 5 步计划、`--skip-ci` 跳过、`--check-only` 对 220 通过（现役 `5343f678…`、`active`）。同时发现并修掉 `/api/version` 的 `git=unknown`：构建链从未注入 `LANDSCAPE_GIT_SHA`，`build_env.sh` 现按 `--short=9` 注入（显式值不被覆盖），本轮未重构二进制，git 字段要等下次打包才生效；见 PROGRESS §1/§2/§5、台账 DT-579 |
| 2026-12-09 | 文档 v1.55：CI 额度收敛。`check.yml` 的 `push` 加 `paths-ignore: docs/**, **.md`（文档/纯文本提交不再触发 6 个 job、约 9 分钟——fork 的 Actions 曾因用量规模被整仓禁用，这份额度不值得花在文档上），并加 `concurrency: Code Quality Check-${{ github.ref }}` + `cancel-in-progress: true`（同一 ref 连续 push 顶掉旧运行，不堆排队）。实测三条：改 yml 的 push `3efb0c1b` 正常生成 run `48253603749`；紧接着再 dispatch，该 run 变 `cancelled`、新 run `48253775644` 接管并六 job 全绿（分组与取消生效）；文档-only 提交不再生成任何 run（`gh api …/commits/<sha>/check-runs` 为空）。`workflow_dispatch` 保留为需要完整结论时的手动入口 |
| 2026-12-09 | 文档 v1.54：CI 恢复与本地门禁逐 job 对齐。用户启用 Actions 后 `gh workflow run check.yml --ref main --repo yunyu697/landscape` 真生成 run `48248731874`，`0f182ae9` 六 job 全绿（rust-check 329s / rust-unit-tests 332s / config-cli-e2e 267s / frontend-format-check 31s / c-format-check 16s / rust-format-check 14s）；拿真实 job 清单反查本地 `ci_local.sh`，发现 `config-cli-e2e` 的前半段（`landscape-common` 353 passed、`landscape-database` 110 passed）本地没有对等门禁，新增 `test-core` 补齐（本地 10 → 11 项，strict 全量 11/11 全绿）；新增 `--plan` 只打印改动面会选哪些门禁、不执行；`--changed` 空区间措辞改为「为空或只在文档/脚本」。ghost run `48194213484`（`c95a5d1e`）启用后仍 `queued`/`jobs=0`、cancel 409，作废 |
| 2026-12-09 | 文档 v1.53：门禁规则去重。`pre-push` 不再自带「改动面 → 门禁」映射，只算推送区间（`remote_sha..tip`，远程无此分支退 `merge-base(origin/main, tip)..tip`，annotated tag 先 `rev-parse ^{}` 解到 commit）并调 `scripts/ci_local.sh --range`；映射收进 `ci_local.sh` 的 `gates_for_range()`，同时新增 `--changed`（默认 `origin/main`）、`--changed <ref>`（自动 merge-base）、`--range A..B`、`--no-sync`，并明确禁止 `--only` 与 `--changed/--range` 并用。因为副本树没有 `.git`，改动面在带 `.git` 的原仓库算完、只把 `--only`/`--strict` 带进副本执行。实测四条路径：`--changed` 空改动面 → 「为空或只在文档/脚本」exit 0；`--range 712149ef..e04923b7` → `check,clippy,fmt,test-apps,test-webserver` 全绿；含 `landscape-webui` 的区间 → 追加 `frontend`；钩子端到端（`remote_sha=712149ef`）打印区间、委托执行、`pre-push: ✓ 通过`；annotated tag 推送（`remote_sha=0`）区间为空 → 不跑门禁 |
| 2026-12-09 | 文档 v1.52：门禁收紧。`pre-push` 的改动面改为 `remote_sha..tip` ∪ `merge-base(origin/main, tip)..tip`（覆盖 tag/新分支 `remote_sha=0` 与 rebase 后推送；顺带更正上一轮的一个过头断言——`git diff A..B` 跨分叉提交本来就能列出差异，因此「rebase 会漏检」并不成立，并集主要兜 `remote_sha=0` 那条路径）；`ci_local.sh --strict` 把「`--only` 少跑」也算失败，tag 前的全量无法用 `--only` 绕过。实测：`--only frontend --strict` → `结论: --strict：有门禁未覆盖或未跑（SKIP:0 未跑: deps check clippy …）` exit 1；`remote_sha=0` 路径在无代码改动时判成「改动只在文档/脚本」。另记一次操作事故与恢复：把 `git checkout`+`git commit` 串在一行脚本里，checkout 因工作区脏被拒后 commit 仍执行，把探针提交落到了 `main`，用 `reset --soft HEAD~1` + `restore` 复原（未推送、无远端影响），教训是勿把有前置条件的 git 命令串成一条链 |
| 2026-12-09 | 文档 v1.51：环境自举收进仓库。新增 `scripts/setup_node_pnpm.sh`——无 root 幂等装 node 22.14.0 + pnpm 10.15.1 到 `~/opt/node`（官方 tarball、npmmirror 装 pnpm、先清 corepack shim，即 WT-112 的处置固化成脚本）；`scripts/ci_local.sh` 缺 node/pnpm 时自动调它（`CI_LOCAL_AUTO_NODE=0` 关，`HOME` 决定安装与前缀），`scripts/setup_ubuntu_build.sh` 在没有 pnpm 时调一次，新机器一条命令即可跑满 10 项门禁。实测：空 HOME 自动装（252M，装完删除后磁盘回到 879G）、干净 PATH（`PATH=/usr/bin:/bin`）下补 `~/opt/node/bin` 后 `--only frontend` 15s 通过、`NODE_PREFIX=/tmp/node-test` 从下载到 `pnpm -v` 全通。修掉一个自毁坑：npm/pnpm 是 `#!/usr/bin/env node` 脚本，PATH 里没有 node 时版本校验失败会走安装分支，而安装前已 `rm -f bin/pnpm`、安装本身又依赖 node，失败后把原本可用的 pnpm 删了（脚本开头先 `export PATH="${PREFIX}/bin:$PATH"` 解决，台账 WT-114） |
| 2026-12-09 | 文档 v1.50：pre-push 门禁落地。`.githooks/pre-push` 读 git 给的 ref 区间（`remote_sha..local_sha`），按改动面挑 `scripts/ci_local.sh` 的门禁——`.rs`/`Cargo.*` → `check,clippy,fmt,test-apps,test-webserver`、`landscape-ebpf/src/bpf/**` → `cformat`、`landscape-webui/**` → `frontend`；快跑刻意不含 `clippy-matrix` 与 `e2e`，`PUSH_GATE=full` 强制 10 项、`PUSH_GATE=off`/`SKIP_HOOKS=1` 本次绕过。同时修掉两个自家假绿：`--only` 改整名匹配（原先子串匹配让 `--only clippy` 顺带跑 `clippy-matrix`），结论行新增"未跑项"（只跑一部分时不再打印"六个 job 全部覆盖且全绿"）。Windows 上踩到三坑：单参 `git diff <sha>` 比的是工作区导致钩子打印"改动面为空"直接放行（改 `git diff A..B` + `git diff-tree -r` 兜底）、`wsl bash -c` 不认 `C:\` 路径（改 `wsl wslpath -a`）、NTFS 不记 exec 位（`git update-index --chmod=+x`）；`core.hooksPath` 是 per-clone 配置，已在 README 新增 §9.1 写明启用方式。实测：`PUSH_GATE=full` 10 项全绿（deps 3s / check 2s / clippy 1s / clippy-matrix 3s / fmt 2s / apps 1s / webserver 3s / e2e 2s / cformat 1s / frontend 15s），`.rs` 区间快跑只跑 5 项并标注未跑项；见 PROGRESS §1/§2/§5、台账 WT-113 |
| 2026-12-09 | 文档 v1.49：本地门禁补齐最后一项（frontend-format-check）。WSL 无 sudo 免密，node 22 用官方 tarball 解到 `~/opt/node/bin`；corepack `prepare` 报 `UND_ERR_CONNECT_TIMEOUT`、`npm i -g` 又撞 corepack 留在 `bin/pnpm` 的 shim（`EEXIST`），清掉 shim 后走 `npm_config_registry=https://registry.npmmirror.com npm i -g pnpm@10.15.1 --prefix ~/opt/node`（23s）。`scripts/ci_local.sh` 增加 `$HOME/opt/node/bin` 的 PATH 兜底——`wsl bash -c` 不读 `.bashrc`，否则「装了 pnpm 仍落 SKIP」（台账 DT-569）；`frontend` 门禁 = `pnpm install --frozen-lockfile` + `pnpm --filter landscape-webui run format:check`。实测冷装 580 包 2m15s、`All matched files use Prettier code style!`；全套复跑 deps 2s / check 2s / clippy 2s / clippy-matrix 2s / fmt 3s / apps 74 / webserver 93+1 / e2e 2s / cformat 1s / frontend 16s，结论「六个 job 全部覆盖且全绿」，SKIP 归零；顺带清掉上一版本页对不存在条目 `WT-112` 的悬空引用；见 PROGRESS §1/§2/§3/§5、台账 WT-112 / DT-569 |
| 2026-12-09 | 文档 v1.48：CI 根因定案 + 本地对等门禁。`gh workflow run check.yml --ref main --repo yunyu697/landscape` 回 `422 Actions has been disabled for this repository`，Actions 页写明「fork 的 Actions 用量规模过大，需维护者重新启用」——把「平台排队 / 状态页异常」的判断推翻为「fork 用量策略整仓禁用」，`actions/permissions.enabled=true` 只是策略端点，`PUT … -F enabled=true` 回 204 也无效（台账 DP-114）。新增 `scripts/ci_local.sh` 把 `check.yml` 六 job 的可跑部分收成一条命令（deps / check / clippy / clippy-matrix / fmt / test-apps / test-webserver / e2e / cformat），补上此前只在 CI 跑的 feature-matrix clippy、SQLite-only 依赖校验、`config_cli_test.sh` e2e 与 pinned clang-format 19.1.7 C 格式；仓库路径含空格（`/mnt/c/Users/Tyler Zhang/…`）时自动 tar 到 `~/landscape-build` 再跑，否则 libbpf-sys 的 make 崩在 `needed by '/mnt/c/Users/Tyler'`（台账 DT-568）。实测 deps 3s / check 97s / clippy 146s / clippy-matrix 355s / fmt 3s / apps 74 / webserver 93 +1 ignored / e2e 134s / cformat 2s（150 文件）全绿，frontend 缺 pnpm 记 SKIP；`check.yml` 补 `workflow_dispatch` 手动入口、临时探针 workflow 已删；见 PROGRESS §1/§2/§3/§5、台账 DP-114 / DT-568 |
| 2026-12-09 | 文档 v1.47：Phase 1–6 收口并打 tag `v0.29.3-phase6`（annotated，随 tag 记录 220 现役二进制 `5343f678` / 63,371,136 B 与门禁数字 apps 74 / webserver 93+1、fmt+clippy 绿）。状态口径：Phase 1–5 已实现、Phase 3.5 由「部分」改「收口（v6 切片为设计边界）」、Phase 6「六片已实现 + UI 片 `pending-baseline`」；220 备位以「演练占位、天生非候选」收口（`standby_egress=null` + 切换判据要求备位 `proxy_ready`）；剩余未决只剩 v6 硬件前置与 CI 平台异常；见 PROGRESS §1/§2/§3/§4/§5、台账 DP-113 |
| 2026-12-09 | 文档 v1.46：Phase 6 第六片（无 UI）——应用名 / 出口判据 / 配置文件名单一来源。`apps/mod.rs` 的 `is_proxy_app()`（`matches!(Mihomo | SingBox)`）改读清单 `provides_egress`；catalog 的 `config_path` 由 `if id == Mihomo { "config.yaml" } else { "config.json" }` 改读新增的 `config_file`；`spec.rs` 的 `proxy_spec` 去掉 `name` 形参、应用名统一取 `display_name`；`validate()` 新增 `E_MANIFEST_CONFIG_FILE`（有出口必须给文件名、没出口不许给），单测 `config_file_belongs_to_egress_apps`、`validator_catches_config_file_mismatch`、`app_names_come_from_the_manifest`；220 换装 `5343f678`（63,371,136 B），三应用 `catalog.spec.name`/`GET /apps` 的 `name`/`display_name` 全 AGREE、`config_path` basename 与 `config_file` 逐应用一致、端口与 insight 不变；`app-capability-manifest.md` 升 v1.9 并新增 §11；见 PROGRESS §2/§4/§5、台账 DT-562 |
| 2026-12-09 | 文档 v1.45：Phase 6 第五片（无 UI）——清单成为规格展示与配置区校验的输入。`spec.rs` 两行 `proxy_spec(id, "mihomo", 7891)` / `"sing-box", 7892` 改由 `mixed_port_of(id)` 读清单（上一片按字面量搜漏了这处，DT-553），单测 `probe_label_shows_the_manifest_port`；新增 `manifest::profile_conflicts`（`E_PROFILE_TUN_UNDECLARED` / `E_PROFILE_RULES_UNSUPPORTED`）与 `check_profile_capabilities`，`preview`/`save` 同判据回 `422`，单测 `profile_conflicts_follow_manifest_capabilities`；220 换装 `d3248bd0`（63,366,464 B），`spec.probes[0].label` 与清单端口 AGREE、两接线与 insight 逐项不变；`app-capability-manifest.md` 升 v1.8 并新增 §10；总进度页另出渲染版 `PROGRESS.html`（`scripts/render_progress.py`，`--check` 比对 md 指纹）；见 PROGRESS §2/§4/§5、台账 DT-553 |
| 2026-12-09 | 文档 v1.44：Phase 6 第四片——端口/网卡/子网唯一来源。删掉 `wiring.rs` 六份端口常量与两份子网常量（改由 `manifest_ports()`/`manifest_subnet()` 从清单读）、`insight.rs::ctrl_addr` 写死的 `9095`、`kernel.rs::controller_port` 的 `9095/9096` match；单测 `wiring_descriptors_come_from_manifest` 逐字比对清单；220 换装 `6280a876`（63,365,440 B），两接线端口/子网与换装前完全相同、insight `api_ready` 仍 true；`app-capability-manifest.md` 升 v1.7 并新增 §9；见 PROGRESS §2/§4/§5、台账 DT-536 |
| 2026-12-09 | 文档 v1.43：Phase 6 第三片（无 UI）——`api_ready` 收敛为唯一判据 `insight::api_readable()`（只看 `GET /proxies`），`snapshot()` 与 `refresh_wiring_health()` 共用，单测 `api_readiness_only_counts_proxies`；修复“`/configs` 通而 `/proxies` 挂时面板与探针互否”。220 换装 `0279180d`（63,365,408 B），两应用 insight 与探针 `api_ready` 均一致、tailscale 两边同为 false；顺带清掉 `static/assets` 9 份无引用旧 bundle；`app-wiring-contract.md` 新增 §7.5；见 PROGRESS §2/§4/§5、台账 DT-535 / DP-108 |
