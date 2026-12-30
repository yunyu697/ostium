# 拓扑页可操作可视化（U2 样板）2026-12-31

## 1 口径与目标

参考 `refocus-2026-12-27.md` §3.3：状态与操作在同一张图上，不先看图再换页去改。判据是拓扑页至少 3 类对象可直接操作、有后端回读、操作后页面与后端一致、1440 / 760 / 390 三档可用。

同一份提案里 `refocus-2026-12-27.html` 的「拓扑页只读」与「点设备 / 端口 / 链路就地改」互相冲突。本批按后者落地并修订前者：拓扑页保留完整对象操作；需要全局表单的项仍在「内外网设置」，拓扑面板只承接该对象自己能独立保存的改动，并提供去设置页的明确链接。不在拓扑里重复一套表单，也不把只读读数当操作。

## 2 三类对象与写入口

| 对象 | 入口 | 写路径 | 回读与一致性 |
| --- | --- | --- | --- |
| 端口（接口） | 桌面拓扑画布点接口节点；移动端接口列表 / 拓扑点选进抽屉 | 复用 `TopologyDetailPanel` 现有真实写入口：分区 / 接线 / 接入服务 / 链路状态等 | 写后刷新 `ifaceNodeStore.UPDATE_INFO` / `wanLinkStore.UPDATE_INFO`，重绘图谱；失败在面板内报错，不假装成功 |
| 设备（LLDP 对端） | 桌面右侧面板 LLDP 对端列表点选；移动端同样落到对端面板 | `CLAIM_PEER_LINK` → `create_lldp_peer_claim` 确认接线；`UNCLAIM_LINK` → `delete_lldp_peer_claim` 撤销 | 写后 `UPDATE_DIFF` 重取差异清单；每行按 `peer_link_claim_state` 显示三态：已确认（带 `claim_id`）/ 未记录 / 等待差异清单（`diff===null` 不当成未记录）；失败显示原因与重试 |
| 链路（WAN 上行） | 桌面画布点 WAN 上行边（18px 透明命中区，悬停加粗）；移动端从接口面板进入同一 WAN 链路 | `TopologyLinkOps` 改运营商（≤16 字）与额定带宽（0–100000 Mbps，0=未填）→ `update_wan_link(next)` | 保存后并行刷新 `wanLinkStore.UPDATE_INFO` 与 `ifaceNodeStore.UPDATE_INFO`，逐字段比对回读 `isp` / `rated_mbps`；不一致抛 `readback_failed`，保留草稿与错误态 |

链路对象的字段范围取自后端现有 `landscape-common/src/wan_link/config.rs`（`MAX_ISP_CHARS=16`、`MAX_RATED_MBPS=100000`）。额定带宽是套餐值，不是协商速率；表单不提供假限速。

## 3 明确非目标与理由

- **点设备限速**：当前没有接口级 / 设备级限速 API；现有 SQM 是 WAN 级全局配置且应用有 5 秒确认流程，不适合塞进拓扑节点面板，也不做假开关。该项记录为已知缺口，等有真实限速接口再议。
- **拖拽建 VLAN 或桥接**：当前拓扑由 dagre 自动布局，节点不可拖拽；建 VLAN / 桥接 / PPPoE 的真实写入口在接口面板与 wiring 流程（带预览 / 应用语义）。拖拽会与自动布局和接线确认流程冲突，本批不做；建 VLAN、建桥、建 PPPoE 仍可从端口面板进入真实入口。后续要做须先定拖拽语义与冲突确认，本批不做。

## 4 三档布局

- 1440：右侧对象面板宽 420px；`.pg-sel--ops` 内直接渲染 `TopologyDetailPanel`，根容器撑满面板高度，长内容在面板内滚动。
- 760 / 390：`<960px` 时 `.pg-graph:has(.pg-sel)` 回落单列，画布高 320px，下方对象面板 `max-height: 460px` 并内部滚动；接口详情走既有 `TopologyDetailDrawer`，同一 `TopologyDetailPanel` 在抽屉里渲染，对端面板同样在画布下方展开，不依赖横向空间。

## 5 闸与验证

- 纯函数单测 `landscape-webui/src/lib/topology/object_ops.test.ts`：三态判定（含 `claim_id`、同口不同对端不串状态、`diff===null` 为 unknown）、字段校验边界、草稿 dirty 判定，9 例。
- 静态闸 `landscape-webui/src/lib/ui/topologyOps.test.ts`：锁三类对象的组件 / 写函数 / 回读路径（端口 `changeDeviceStatus` / `saveWiring` / `ifaceNodeStore.UPDATE_INFO`；对端 `topology-peer-claim/unclaim/retry` + `CLAIM_PEER_LINK` / `UNCLAIM_LINK` / `UPDATE_DIFF`；链路 `onEdgeClick` + uplink + `topo-edge__hit` + `TopologyLinkOps` + `update_wan_link(next)` + 回读 + `readback_failed`），并锁 `max-width: 960px` 单列回落，5 例。
- 门禁读数：`ci_local.sh --only frontend,frontend-types,frontend-tests,docs` → PASS 19s / 31s / 10s / 0s；47 个测试文件 415 例全过，其中 `object_ops.test.ts` 9 例、`topologyOps.test.ts` 5 例、U1-F2 `pageEmptyAction.test.ts` 38 例。前端格式已按 Prettier 归一（28 个告警文件，其中 22 个是 U1 落盘时未格式化的文件）。
- 闸会红回放（在 WSL 构建副本改坏后复原）：把 `update_wan_link(next)` 改名为 `update_wan_link_x(next)` → `topologyOps.test.ts` 1 红 / 4 绿；把 `object_ops.ts` 的 `diff === null` 判断改成 `false` → `object_ops.test.ts` 1 红 / 8 绿；复原后两条分别回到 5/5、9/9。
- 未做：220 当前不可达（`10.0.0.220:443` 与隧道 `127.0.0.1:18443` TLS 握手超时），未部署，未取 1440 / 760 / 390 机侧截图。按项目口径状态记「待验收」，不写成已验收。

## 6 后续验收动作（220 恢复后）

1. 部署后打开拓扑页，桌面 1440 点接口节点，确认右侧面板直接可改并保存回读一致。
2. 点 WAN 上行边打开链路操作，改运营商 / 额定带宽保存，刷新页面字段仍在；把额定带宽填越界值确认报错且不提交。
3. 点 LLDP 对端，确认每行状态与差异清单一致；确认 / 撤销后状态与后端差异清单一致。
4. 760 / 390 下确认对象面板落回画布下方、无横向溢出、可滚动。
