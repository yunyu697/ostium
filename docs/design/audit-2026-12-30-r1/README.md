# R1 上网区可靠性对账（L1 存在性 + L2 正确性）

> 口径来源：`docs/design/v0/refocus-2026-12-27.md` §4 P1。范围 = `/net-settings`、`/network/wan-quality`、`/network/wan-failover`、`/speedtest`。
> 出口判据：每个可交互控件有实现链路；无实现的控件不显示；每个写动作三项回读一致（界面、接口、后端落盘，只认后端回读）。
> 取证机：220（`10.0.0.220`，现役 `26.14.14` / 二进制 `55e06198d` / 静态 `55e06198d`）；源码基线 `f53b55a1`。
> 本批只审计，不改产品代码，不重编二进制。

## 1. 结构性事实（先决层，四页共用）

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| 鉴权只有一个入口 | `/api/v1` 整段挂 `auth_handler`，`/api/ws` 走 `auth_handler_from_query`；**没有角色/分权模型**，持 token 者对所有写接口权限相同 | `landscape-webserver/src/main.rs` 247–279 |
| 持久化分两套 | 接口类落 sqlite `ostium_db.sqlite`（`NetIfaceRepository` / `WanLinkRepository`），策略类落 `/root/.ostium/*.json` | `landscape-database/src/lib.rs`、`landscape-common/src/args.rs:43–51`，220 实机 `ls` |
| WAN 服务只有一个写入口 | 地址卡、NAT、防火墙、IPv6 PD、健康检查、MSS、IP 配置七个弹窗全部走 `POST/PUT /services/wan-links` → `handle_service_config` | `landscape/src/wan_link_service/mod.rs:1056–1070` |
| wiring 守卫分布 | `manage_ifaces` / `delete_bridge` / `delete_vlan` / `set_controller` / `change_zone` / `change_dev_status` / `change_dev_boot_status` 七处有 `ensure_iface_wiring_editable`；`change_wifi_mode`、`set_cpu_balance` **没有** | `interfaces.rs` 26–34、148、181、215、233、254、305、325 对比 341、374 |
| 这两个缺口还带「不回滚 + 报成功」 | `change_wifi_mode`(341–347) 与 `set_cpu_balance`(374–380) 失败只记日志，仍返回 `LandscapeApiResp::success` | 同上 |
| 不存在的对象删除返 200 | `DELETE /interfaces/vlan/ens19.99`（对象从未建成）→ `http=200`、`{"data":null}` | 本批实测 |

## 2. 逐页四层清单

### 2.1 `/net-settings`（内外网设置）

| 控件 | 前端落点 | API | 后端 handler | 守卫/权限 | 持久化 |
| --- | --- | --- | --- | --- | --- |
| 区域筛选 chips（全部 9 / 外网 2 / 内网 1 / 未分配 5 / 应用托管 1） | `zone_filter`，NetSettings.vue 688 | — | — | — | 纯前端 |
| 清单行选中 | `ListTable` 行 `tabindex=0` + `@keydown.enter`，common/ListTable.vue 113–116 → `onSelectRow` | — | — | — | 纯前端 |
| 「查看网络拓扑」 | `router-link` → `/topology`，NetSettings.vue 694 | — | — | — | 纯前端 |
| 「添加接口」 | `openAdd(354)` / `submitAdd(371)` 三分支 | bridge → `POST /interfaces/bridge` + `POST /interfaces/controller`×N；vlan → `POST /interfaces/vlan`；pppoe → `POST /services/wan-links` + `POST /interfaces/zone` | `create_bridge(161)` / `create_vlan(195)` / `handle_service_config` / `change_zone(250)` | 新建对象无 wiring 守卫（豁免）；`create_vlan` 有 `vlan_parent_zone` 校验 | sqlite iface 行 + wan_link 行 |
| 归属下拉 | `setZone(139)` | `POST /interfaces/zone` | `change_zone(250–288)`：先判 `ensure_zone_change_allowed` 再拆服务，最后落 zone | wiring 守卫有；判据先于拆解（注释写明） | sqlite iface 行 |
| 开机启用开关 | `setBoot(156)` | `POST /interfaces/{iface}/boot/{status}` | `change_dev_boot_status(321)` | wiring 守卫有 | sqlite iface 行 |
| 管理状态开关 | `setAdminUp(169)` | `POST /interfaces/{iface}/status/{status}` | `change_dev_status(301)` | wiring 守卫有 | sqlite iface 行 |
| 桥成员「加入 / 移除」 | `addMember(222)` / `removeMember(244)`（增删都以 `master_name=null` 区分） | `POST /interfaces/controller` | `set_controller(229)`（link 与 master 各查一次守卫） | wiring 守卫有 | sqlite iface 行 |
| 删除桥 / 删除 VLAN | `confirmDelete(186)` | `DELETE /interfaces/bridge/{name}`、`DELETE /interfaces/vlan/{name}` | `delete_bridge(177)` / `delete_vlan(211)` | wiring 守卫有 | sqlite |
| 地址卡：地址模式 / 启用地址 / 保存 | `IfaceAddressCard` `save(103)` | `POST` / `PUT /services/wan-links` | `handle_service_config` → `upsert_preserving_chain_id` | 单一写入口 | sqlite wan_link + 数据面重建 |
| SQM 段：四个数字框 + 开关 + 「应用并测试」+「停止整形」 | `submitSqm(544)` / `confirmSqm(576)` / `stopSqm(594)` / `loadSqm(532)` | `POST /system/sqm/apply`、`/confirm`、`/disable` | `apply_sqm(302–352)`（5 秒内不确认自动回退）/ `confirm_sqm(362)` / `disable_sqm(390)` | 单机 `LOCK` 串行 + pending token | `sqm.json` + `sqm.pending.json` + tc |
| 服务行 7 枚（IP 配置 / WAN 路由 / NAT / 防火墙 / IPv6 PD / 健康检查 / MSS 钳制） | `InterfaceServices.vue` 329 / 377 打开各自 `*EditModal` | 除 WAN 路由走 `PUT /route/wan/config`，其余都走 `POST/PUT /services/wan-links` | `handle_service_config` / `update_route_wans_config` | 单一写入口；`appManaged` 时行不可点 | sqlite |
| 应用托管口（`mihomo-tun`） | `appMap.has(name)` → 表单 `readonly`、行尾动作显示「查看」、服务行不可点 | 无 | — | wiring 守卫兜底 | — |

**L1 判定**：控件全部有实现链路，**0 个「无实现控件」**；行尾「设置 / 查看」是纯文本 `span`（NetSettings.vue 746–750），行本身可点且 `tabindex=0`、Enter 可选，不算死按钮。
**实测拒绝路径**：`POST /interfaces/vlan`（`parent=ens19`）→ `409 iface.vlan_parent_zone`「interface 'ens19' is in the WAN zone and cannot host standalone VLANs」。220 上 `ens18` / `ens19` 都已是 WAN 口，唯一未分配口是 `br-5e9bc0f33e57` / `docker0` / `veth1544457`，都不是可作 VLAN 母口的干净以太口 → **本批拿不到 VLAN 正样本**，按降级处理（见 §4）。

### 2.2 `/network/wan-quality`（WAN 质量）

| 控件 | 前端落点 | API | 后端 handler | 守卫 | 持久化 |
| --- | --- | --- | --- | --- | --- |
| 刷新 | `load()`，661 | `GET /system/wan-quality` | `get_wan_quality(931)` | — | 读 STORE + 文件 |
| 自动探测开关 / 探测间隔（5–300）/ 目标行 enabled / 加目标 / 删目标 / 标签与地址 | `draft`（纯前端），1087 / 1094 / 1112 / 1149 / 1155 | — | — | — | 纯前端 |
| 保存配置 / 放弃改动 | `save(299)` / `discard`，670–684 | `PUT /system/wan-quality` | `save_wan_quality(945–986)`：`validate_config` → `persist_json` → 清已删目标 runtime → `enabled` 时起 `probe_cycle` | 目标 ≤8、interval 5–300（前后端同判据） | `wan_quality.json`（+`wan_quality_history.json`、内存桶） |
| 立即探测 | `probe(1174)` | `POST /system/wan-quality/probe` | `probe_wan_quality(995)` | — | 仅内存样本 |
| 「全部 →」 | `router-link` → `/links/:id/quality` | — | — | — | 纯前端 |

### 2.3 `/network/wan-failover`（WAN 故障转移）

| 控件 | 前端落点 | API | 后端 handler | 守卫 | 持久化 |
| --- | --- | --- | --- | --- | --- |
| 刷新 / 放弃改动 / 保存并生效 | 492 / 501–504 / 508–512 | `PUT /system/wan-failover` | `save_wan_failover(1069–1091)`：`validate_config` → `enabled` 时 `resolve_links` → `persist_json` → 主链路变更或停用则清 state → `run_cycle` | 不存在/未启用链路不能进策略 | `wan_failover.json` + `wan_failover_state.json` + `wan_failover_events.json` |
| 自动切换开关 | `draft.enabled`，602 | — | — | — | 纯前端 |
| 主链路 / 备用链路选择 | 620 / 651 | — | — | — | 纯前端 |
| 最大丢包 / 检测间隔 / 最大延迟 / 失败轮数 / 恢复轮数 / 回切迟滞 / 会话粘性 / 探测地址 | 634–754 / 771 | — | — | — | 纯前端 |
| 立即检测 | 799 | `POST /system/wan-failover/probe` | `probe_wan_failover(1100)` | `enabled=false` 时按钮禁用（实测） | 仅内存 |
| 手动回切 | 807 | `POST /system/wan-failover/failback` | `force_failback_wan_failover(1116–1148)`：未启用 / 无主链路 / 已在主链路 / 主链路不健康四条各返错 | — | state + events |

### 2.4 `/speedtest`（网络测速）

| 控件 | 前端落点 | API | 后端 handler | 守卫 | 持久化 |
| --- | --- | --- | --- | --- | --- |
| 开始测速 | `runWan`，455 | `POST /system/speedtest/wan/run` | `run_wan_speed_handler`（`RunLease` 复位在跑标记） | 单飞租约 | 结果进内存 + 历史 |
| 测速参数弹窗 | `saveWanConfig(677)` | `PUT /system/speedtest/config` | `save_speedtest_config(813–835)`：服务在跑且改端口/接口 → `SpeedtestConflict`「先停止再改」 | 有 | `speedtest.json` |
| 服务器弹窗：安装 / 启动 / 停止 | `installIperf3`、`startServer(361)`、`stopServer(383)` | `POST /iperf3/install`、`/iperf3/server/start`、`/iperf3/server/stop` | `install_iperf3_handler(844)`、`start_iperf3_server(862–909)`、`stop_*` | start 必带 `port`/`iface`/`autostart`（缺字段 422 serde 原文）；端口 <MIN_PORT 返错；已在跑先停旧单元 | `speedtest.json` + systemd `ostium-iperf3-server` |
| 客户端弹窗 | `runClient(845)` | `POST /iperf3/run` | `run_iperf3_client_handler` | 同上租约 | 结果进内存 |
| 刷新 | `load` | `GET /system/speedtest` | `get_speedtest(800)` | — | 读文件 + 进程态 |

## 3. L2 真机三项回读（安全子集，均从界面发起或从界面同源接口发起）

| # | 写动作（来源） | 界面读数 | 接口回读 | 后端落盘 | 结论 |
| --- | --- | --- | --- | --- | --- |
| 1 | `/net-settings` 点 `ens19` 行 → 键盘 Enter 选中 → 切「开机启用」 | switch `aria-checked` `true`→`false`→（切回）`true` | `GET /interfaces/all_old`：`ens19.enable_in_boot` `true`→`false`→`true` | sqlite iface 行（接口回读即库快照；机器无 `sqlite3` CLI，未直查表） | 一致 |
| 2 | `/network/wan-quality` 探测间隔键入 30→90 → 「保存配置」 | 脏行「已改动 1 项」、两按钮转可用 → toast「配置已保存」、脏行回「无未保存改动」 | `GET /system/wan-quality`：`interval_secs` `30`→`90`→（还原）`30` | `wan_quality.json` 内容与 mtime 同步变化（`15:41:46`） | 一致 |
| 3 | `/network/wan-failover` 检测间隔 5→20 → 「保存并生效」 | 键入后 `20`、按钮转可用 → toast「策略已保存」 | `GET /system/wan-failover`：`check_interval_secs` `5`→`20`→（还原）`5` | `wan_failover.json` mtime `15:44:05`，内容与接口同值 | 一致 |
| 4 | `/speedtest` 「测速参数」弹窗改字节数 → 保存 | 弹窗五行读数、toast「测速参数已保存」 | `GET /system/speedtest`：`wan_download_bytes` `25000000`→`20000000`，还原为 `25000000` | `speedtest.json` `updated_at` 同步进位（`1798616575`→`1798616739`） | 一致（本次改到的是「下载体积」行，段落已明确） |
| 5 | `/speedtest` iperf3 服务端启 / 停（同源接口，UI 走同一 handler） | 弹窗状态行（截图见交付） | `GET /system/speedtest`：`server.running` `false`→`true`(`pid 518584`,`bind 192.168.5.1:5201`)→`false` | 进程 `iperf3 -s -p 5201 -B 192.168.5.1` 起 / 无；`systemctl is-active ostium-iperf3-server` `active`→`inactive`；`speedtest.json` `updated_at` 进位 | 一致 |

其余读动作（刷新 / 放弃改动 / 立即探测 / 立即检测 / 「全部 →」）均落到既有 GET 或纯前端回填，无写副作用；`enabled=false` 时「立即检测」按钮为禁用态，实测符合。

## 4. 降级项与理由（本批未做真机写）

| 写动作 | 降级理由 |
| --- | --- |
| `change_zone` / 管理状态（`ens18`） | 管理口，改归属或下线立即切断 SSH 自锁，无法在同一会话回读 |
| SQM `apply` / `confirm` / `disable` | 会在链路上写 tc，可能限速自身管理流量；且 5 秒未确认自动回退会打断仍在跑的取证 |
| 服务弹窗保存（`wan-links` update） | 触发数据面重建，断链风险；本批只核到单一写入口与守卫，不做真机 |
| VLAN 正样本 | 220 上无干净未分配以太口（`ens18`/`ens19` 均 WAN 区），只取到 `409 iface.vlan_parent_zone` 拒绝路径 |
| 故障转移 `enabled=true` 保存 | 单 WAN 链路现场开启策略会触发回切/拨动默认路由，不属安全子集 |

## 5. 本批产出的待修项（不改代码，交下一批）

| 编号 | 事项 | 判据读数 | 恶性度 |
| --- | --- | --- | --- |
| R1-F1 | `change_wifi_mode` / `set_cpu_balance` 缺 `ensure_iface_wiring_editable`，且失败不回滚仍返 success。落点在拓扑详情（`FlowNode` / `TopologyDetailPanel`），不在上网四页 | `interfaces.rs` 341–347 / 374–380 无守卫；`WifiModeChange.vue:25`、`IfaceCpuSoftBalance.vue:108` 是唯一调用方 | 在用户路径上（拓扑页可点到），应用托管口可被改 wifi 模式 → P1 |
| R1-F2 | `DELETE /interfaces/vlan/{不存在}` 返 `200` + `{"data":null}`，前端会把「删一个不存在对象」当成功 | 实测 `http=200` | 不在常规路径（前端只删已列出的对象）→ P2，挂账 |
| R1-F3 | 接口类落 sqlite、策略类落 JSON，两套持久化并存；同一 iface 的服务由 wan-link 单入口写，无第二写入口（此条已核为**无冲突**，仅登记边界） | §1 表 | 记录项 |
| R1-F4 | 「开机启用」切换成功无 toast（同页其它写动作均有），界面只靠开关翻位反馈 | 实测 `toast: []` | 一致性小项 → 挂账 |

## 6. 证据

机侧 2560×1440 原图（脚本 `r1-verify*.mjs` 在 WSL `/home/tyler/`，截图落 `/home/tyler/shots/`，按「真机截图不入仓」口径仅交付不提交）：

- `ns-ens19-selected.png` / `ns-boot-off.png`（选中 ens19、开机启用关）
- `wq-90-dirty.png` / `wq-90-saved.png`（间隔 90 脏态 / 已保存）
- `wf-dirty20.png` / `wf-saved20.png`（检测间隔 20 脏态 / 已保存）
- `st-params.png`（测速参数弹窗）
- `wf.png` / `st.png`（两页静止档）

读数脚本与原始 JSON 留 `r1-controls.json`（四页控件 dump：net-settings 58 / wan-quality 41 / wan-failover 36 / speedtest 35 项，含左栏 26 项公共节点）、`r1-verify.json`、`r1-verify2.json`、`r1-ui.json`。
