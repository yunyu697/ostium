# 应用接线契约（App Wiring Contract）

- 状态：目标契约 v1.2（Phase 1/2 部分已实现，Phase 3–6 未全部落地）
- 适用范围：Ostium 内置应用与系统流量之间的接线
- 关联文档：[scope-failover.md](scope-failover.md)、[phase-2-system-flow.md](phase-2-system-flow.md)、[lifecycle-safety.md](lifecycle-safety.md)、[app-capability-manifest.md](app-capability-manifest.md)

> 本文是目标契约。已实现范围以 [README.md](README.md) 的“当前状态”为准；未标注“已实现”的章节按目标设计阅读。

## 1. 目标

应用安装后，Ostium 自动创建并锁定接线资源；首次启动时才物化 TUN 接口：

- TUN 接口资源；
- link id 与子网；
- mixed、controller、DNS 端口；
- 系统 Flow；
- 健康检查；
- 配置分区。

用户只操作应用本身，不编辑接线。

## 2. 闭集应用模型

`app_id` 是编译期枚举，只允许产品已实现的应用。当前闭集为 `mihomo`、`sing-box`、`tailscale`、`zerotier`；未知 `app_id` 返回 422，不进入安装流程。`capabilitiesOf()` 不允许对未知 kind 回退到 mihomo。

每个应用必须有：

- `AppCapability` 静态能力；
- `AppWiring` 运行时接线；
- 健康检查；
- 配置分区；
- 迁移规则。

不允许用户新增应用、修改应用 ID、伪造能力。

## 3. 核心对象

| 对象 | 职责 |
|---|---|
| `app_wiring` | 一个应用的一套接线资源 |
| `scope_ownership` | 一个接管范围的主、备、当前出口 |
| `system_flow` | 一个 scope 的系统 Flow 元数据 |
| `failover_event` | 只追加的生命周期与故障审计 |

关系：

```text
app_wiring 1 ── N scope_ownership（作为主、备或当前）
scope_ownership 1 ── 1 system_flow
scope_ownership 1 ── N failover_event
```

`egress` 当前等同于 `app_wiring` 的透明出口，不单独建表。

## 4. 字段 schema

### 4.1 app_wiring

| 字段 | 类型 | 约束 |
|---|---|---|
| `wiring_id` | UUID | 主键 |
| `app_id` | enum | 闭集应用 ID，唯一 |
| `wiring_kind` | enum | `transparent_egress`；`dns_only`/`none` 不落本表 |
| `iface_name` | string | 唯一；安装时确定，不可改 |
| `subnet` | CIDR | 唯一；不可改；不得与 LAN/WAN/用户 TUN/其他应用 TUN 重叠 |
| `link_id` | UUID | 唯一；不可改 |
| `mtu` | int | 默认 1500 |
| `mixed_port` | int | 唯一；不可改 |
| `controller_port` | int | 唯一；不可改 |
| `dns_port` | int | 唯一；不可改 |
| `dns_upstream` | string | 默认 `127.0.0.1:53`；仅供应用内部，不作为 LAN DNS |
| `state` | enum | 见 5.1 |
| `health_json` | JSON | 进程、端口、控制器、TUN、DNS、`proxy_ready`、`api_ready`、探测结果 |
| `last_ifindex` | int | 运行时缓存，仅诊断 |
| `managed_config_hash` | string | 系统区配置 hash |
| `last_error` | string | 最近失败原因 |
| `materialized_at` | timestamp | 首次接口创建时间 |
| `last_health_at` | timestamp | 最近健康检查 |
| `created_at` | timestamp | 创建时间 |
| `updated_at` | timestamp | 更新时间 |
| `readonly` | bool | 固定 true |

约束：

- 一个应用只能有一套 `transparent_egress` 接线。
- `iface_name`、`subnet`、`link_id`、三个端口全局唯一。
- `subnet` 必须与 LAN、WAN、用户 TUN、其他应用 TUN 做双向包含校验，冲突拒绝物化。
- 应用 TUN 不声明 IPv6 默认路由；IPv6 是否直连/阻断由 scope 的 `ipv6_policy` 决定。
- 只有 `state=active` 才能作为 scope 的主或备。
- `detached` 保留数据库资源、端口和子网，内核接口已撤，不承载流量。
- `deleted` 只保留审计，不参与查询。

### 4.2 scope_ownership

| 字段 | 类型 | 约束 |
|---|---|---|
| `scope_id` | UUID | 主键 |
| `scope_kind` | enum | `default_lan`、`group`、`device` |
| `scope_ref` | string/null | group_id 或 device_id；default_lan 为 null |
| `preferred_primary_egress` | UUID/null | 主应用接线 |
| `standby_egress` | UUID/null | 备应用接线 |
| `active_egress` | UUID/null | 当前承载流量 |
| `failover_policy` | enum | `manual`、`on_unexpected_failure` |
| `ipv6_policy` | enum | `direct`、`drop`、`proxy`；v1 默认 `direct`，`proxy` 未支持 |
| `state` | enum | 见 5.2 |
| `maintenance` | bool | 计划维护期间抑制自动 failover |
| `last_switch_at` | timestamp | 最近切换 |
| `switch_count_1h` | int | 防抖计数 |
| `health_epoch` | int | 防止过期健康事件 |
| `last_reason` | string | 最近状态变化原因 |
| `version` | int | 乐观锁 |
| `created_at` | timestamp | 创建时间 |
| `updated_at` | timestamp | 更新时间 |

约束：

- `default_lan` 只能有一行。
- `(scope_kind, scope_ref)` 唯一。
- `preferred_primary_egress != standby_egress`。
- `active_egress` 只能是 primary、standby 或 null。
- 一个设备只能落在一个 scope；group 之间成员不重叠；device 优先于 group。
- `standby_egress` 必须健康且 `proxy_ready=true`。
- `manual_hold` 时 `active_egress=null`，主备角色可以保留。
- `both_down` 时 `active_egress=null`，按 `fallback_action` 保底。
- `ipv6_policy=proxy` 要求主备应用都 `ipv6_support=true`；v1 全为 false，因此只能 `direct`/`drop`。

### 4.3 system_flow

| 字段 | 类型 | 约束 |
|---|---|---|
| `system_flow_id` | UUID | 主键，托管层稳定标识 |
| `flow_id` | u32/null | 与 `flow_configs.flow_id` 同一命名空间；普通 Flow 物化后分配，LAN-only TUN 固定为 `0` |
| `flow_config_id` | UUID/null | 对应 `flow_configs.id`；Phase 1 与 LAN-only TUN 为空 |
| `scope_id` | UUID | 唯一，外键到 scope |
| `target_egress` | UUID/null | 等于 scope 的 `active_egress` |
| `fallback_action` | enum | `direct`、`drop` |
| `match_summary_json` | JSON | 给 UI 看的范围摘要 |
| `match_hash` | string | 编译后匹配规则 hash |
| `compiled_revision` | int | 每次编译递增 |
| `state` | enum | 见 5.3 |
| `readonly` | bool | 固定 true |
| `last_compiled_at` | timestamp | 最近编译 |
| `last_error` | string | 编译或发布失败原因 |
| `created_at` | timestamp | 创建时间 |
| `updated_at` | timestamp | 更新时间 |

约束：

- 一个 scope 只有一条系统 Flow。
- `system_flow_id` 是托管层主键；`flow_id` 与 `flow_config_id` 在物化前必须为空。
- 普通 Flow 物化后 `flow_id` 必须与 `flow_configs.flow_id` 相同，`flow_config_id` 必须指向真实 `flow_configs.id`。
- mihomo TUN 作为默认 LAN 出口时是唯一例外：`flow_id=0`、`flow_config_id=NULL`，不创建 `flow_configs` 行，由 `rt4_lan_default_map` 承载；详见 [phase-2-system-flow.md](phase-2-system-flow.md)。
- `target_egress` 必须等于 `scope.active_egress`。
- `target_egress` 为空时按 `fallback_action` 直连或丢包。
- IPv6 不写入 `target_egress`；按 scope 的 `ipv6_policy` 编译 direct/drop。
- 用户 API 对系统 Flow 的 PUT/DELETE 一律 409。
- failover 只更新 target，匹配规则和 `match_hash` 不变。

### 4.4 failover_event

| 字段 | 类型 | 说明 |
|---|---|---|
| `event_id` | UUID | 主键 |
| `scope_id` | UUID | 关联 scope |
| `event_type` | enum | 见 5.4 |
| `from_egress` | UUID/null | 切换前 |
| `to_egress` | UUID/null | 切换后 |
| `reason` | enum | 见 5.5 |
| `actor` | enum | `system`、`user`、`migration` |
| `result` | enum | `success`、`failed`、`partial` |
| `occurred_at` | timestamp | 事件时间 |
| `completed_at` | timestamp | 完成时间 |
| `duration_ms` | int | 切换耗时 |
| `detail_json` | JSON | 健康快照、错误、版本 |

`failover_event` 只追加，不提供更新和删除接口。

## 5. 枚举

### 5.1 AppWiringState

- `reserved`：已安装，未物化。
- `materializing`：正在创建接口。
- `active`：接口可用，健康。
- `detached`：已停止或已禁用；数据库里的接线、端口、子网保留，内核接口已撤，不承载流量。
- `degraded`：进程或节点异常，接口可能还在。
- `deleting`：正在删除。
- `deleted`：已删除，仅审计。

状态迁移：

| 从 | 事件 | 到 | 说明 |
|---|---|---|---|
| 无 | install | `reserved` | 只建资源预留，不建内核接口 |
| `reserved` | start | `materializing` | 首次启动才创建 TUN/端口 |
| `materializing` | 物化+健康通过 | `active` | 才允许进 scope |
| `materializing` | 物化失败 | `reserved` | 写 `last_error`，不反复重试 |
| `active` | stop/disable | `detached` | 先 quiesce，再停进程、撤 TUN |
| `active` | 进程/TUN/端口硬失败 | `detached` | TUN 已不可用，不能继续承载流量 |
| `active` | 节点/探测失败但 TUN 在 | `degraded` | 仍可保留接口，等待恢复或切换 |
| `degraded` | 健康恢复 | `active` | 重新可接流量 |
| `degraded` | stop/disable | `detached` | 同正常停止 |
| `detached` | start | `materializing` | 重新物化 |
| `detached` | reenable | `reserved` | 只装回系统，不启动 |
| 任意非 `deleted` | uninstall | `deleting` → `deleted` | 先处理 scope，再删资源 |

`detached` 不区分“用户停止”和“已禁用”；两者靠应用自身的 `enabled` 标记区分。`manual_hold` 是 scope 状态，不是接线状态。

### 5.2 ScopeState

- `normal`：主用正常。
- `standby_active`：备已接管。
- `manual_hold`：用户主动暂停或等待选择。
- `both_down`：无可用出口。
- `flapping`：切换过于频繁，已锁定。

状态迁移：

| 从 | 事件 | 到 | 是否自动 |
|---|---|---|---|
| 无 | 第一个应用启动且无 owner | `normal` | 是 |
| 无 | 第二个应用启动且已有 owner | 不建/不改 | 否，返回 `scope_decision_required` |
| `normal` | 主用硬失败且有健康备位 | `standby_active` | 是 |
| `normal` | 主用失败且无备位 | `both_down` | 是 |
| `normal` | 用户手动停止主用 | `manual_hold` | 否 |
| `standby_active` | 主用恢复 | `standby_active` | 否，保持备 |
| `standby_active` | 用户 failback | `normal` | 否 |
| `standby_active` | 备也失败 | `both_down` | 是 |
| `manual_hold` | 用户 takeover/switch | `normal` 或 `standby_active` | 否 |
| `manual_hold` | 唯一健康出口恢复 | `manual_hold` | 否，等用户 |
| `both_down` | 主用恢复 | `normal` | 是，主优先 |
| `both_down` | 仅备恢复 | `standby_active` | 是 |
| 任意 | 1 小时内切换超限 | `flapping` | 是 |
| `flapping` | 冷却结束且用户 reset | `normal`/`manual_hold` | 否 |

`manual_hold` 下 `start` 不自动恢复 active；必须显式 `takeover` 或 `switch`。

### 5.3 SystemFlowState

- `pending`：等待编译。
- `active`：已发布。
- `disabled`：无 target，按 fallback。
- `error`：编译或发布失败。

### 5.4 FailoverEventType

- `failover`
- `failback`
- `manual_switch`
- `manual_takeover`
- `manual_stop`
- `standby_lost`
- `both_down`
- `flapping_lock`
- `recovery`
- `maintenance`
- `maintenance_end`
- `scope_reassign`
- `migration`

### 5.5 FailoverReason

- `process_exit`
- `tun_missing`
- `iface_lost`
- `port_closed`
- `controller_unreachable`
- `proxy_not_ready`
- `probe_fail`
- `manual_stop`
- `app_stop`
- `app_disable`
- `app_enable_restart`
- `manual_switch`
- `both_down`
- `flapping`
- `maintenance`
- `membership_change`
- `kernel_upgrade`
- `kernel_rollback`

## 6. API 契约

### 6.1 接线

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/v1/app-wirings` | 列表，支持 app、state 过滤 |
| GET | `/api/v1/app-wirings/{app_id}` | 单应用接线、健康、参与 scope |
| GET | `/api/v1/apps/{app_id}/lifecycle-impact` | 停止/禁用/卸载影响面预览 |
| POST | `/api/v1/apps/{app_id}/install` | 建 reserved 接线，幂等 |
| POST | `/api/v1/apps/{app_id}/start` | 物化并启动 |
| POST | `/api/v1/apps/{app_id}/stop` | 先 quiesce，再停止 |
| POST | `/api/v1/apps/{app_id}/disable` | quiesce、停进程、取消开机自启 |
| POST | `/api/v1/apps/{app_id}/enable` | 保存配置并登记；运行中时走维护重启 |
| POST | `/api/v1/apps/{app_id}/reenable` | 只装回系统，不启动 |
| GET | `/api/v1/apps/{app_id}/update-impact` | 升级影响面 |
| POST | `/api/v1/apps/{app_id}/uninstall` | 处理接管关系后卸载 |

写接口支持 `Idempotency-Key`。

### 6.2 Scope

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/v1/scopes` | 列表，支持 kind、state、app 过滤 |
| GET | `/api/v1/scopes/{scope_id}` | 主备、当前、健康、最近事件 |
| PUT | `/api/v1/scopes/{scope_id}` | 设置主备和策略，带 version |
| POST | `/api/v1/scopes/{scope_id}/switch` | 手动切换 |
| POST | `/api/v1/scopes/{scope_id}/failback` | 切回 preferred primary |
| POST | `/api/v1/scopes/{scope_id}/takeover` | manual_hold 下由备用接管 |
| POST | `/api/v1/scopes/{scope_id}/reset-flapping` | 清除 flapping |
| POST | `/api/v1/scopes/re-resolve` | 组成员变化后重解析有效 scope |

### 6.3 系统 Flow 与事件

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/v1/system-flows` | 只读列表 |
| GET | `/api/v1/system-flows/{system_flow_id}` | 只读详情 |
| GET | `/api/v1/scopes/{scope_id}/system-flow/preview` | 发布前预览：`mode`、`publishable`、`target_chain_id` |
| PUT | `/api/v1/system-flows/{system_flow_id}` | 409，只读 |
| DELETE | `/api/v1/system-flows/{system_flow_id}` | 409，只读 |
| GET | `/api/v1/failover-events?scope_id=` | 只读审计 |
| GET | `/api/v1/migration/legacy-flows` | Phase 1 迁移诊断 |

### 6.4 错误码

| 错误码 | HTTP | 阶段 | 场景 |
|---|---|---|---|
| `E_SYSTEM_RESOURCE_READONLY` | 409 | 1 | 改系统 Flow/接线 |
| `E_USE_APP_UNINSTALL` | 409 | 1 | 直接删接线 |
| `E_APP_WIRING_NOT_FOUND` | 404 | 1 | app_id 没有接线 |
| `E_SCOPE_NOT_FOUND` | 404 | 1 | scope_id 不存在 |
| `E_SYSTEM_FLOW_NOT_FOUND` | 404 | 1 | system_flow_id 不存在 |
| `E_SYSTEM_FLOW_UNSUPPORTED_TARGET` | 409 | 2 | 非 mihomo 的 chain-0 目标，发布会打黑 LAN |
| `E_SYSTEM_FLOW_PUBLISH_FAILED` | 409 | 2 | 无 LAN CIDR、无可用节点或发布失败 |
| `E_MANAGEMENT_CIDR_OVERLAP` | 409 | 2 | LAN CIDR 与 WAN/管理面地址重叠 |
| `E_DEFAULT_OWNER_CONFLICT` | 409 | 2 | 默认 LAN 已有主 |
| `E_SCOPE_DECISION_REQUIRED` | 409 | 2 | 第二个应用启动，需选切换/待命/取消 |
| `E_SCOPE_OVERLAP` | 409 | 2 | 组/设备范围重叠 |
| `E_STANDBY_NOT_READY` | 409 | 2 | 备位不健康 |
| `E_FAILOVER_COOLDOWN` | 409 | 2 | 冷却中 |
| `E_FLAPPING_LOCKED` | 409 | 2 | 防抖锁定 |
| `E_UNINSTALL_NEEDS_DECISION` | 409 | 2 | 卸载未指定接管方或 fallback |
| `E_REASSIGN_TARGET_NOT_READY` | 409 | 2 | 接管方不健康 |
| `E_APP_EGRESS_IN_USER_FLOW` | 422 | 2 | 用户 Flow 指向应用 TUN |
| `E_SUBNET_OVERLAP` | 422 | 2 | 应用 TUN 与 LAN/WAN/用户 TUN/其他应用 TUN 重叠 |
| `E_IPV6_PROXY_UNSUPPORTED` | 422 | 2 | v1 请求 `ipv6_policy=proxy` |
| `E_APP_MAINTENANCE` | 409 | 2 | 应用升级/维护中，拒绝生命周期操作 |
| `E_APP_NO_PROFILE` | 400 | 2 | reenable 时没有配置 |
| `E_APP_NOT_INSTALLED` | 409 | 2 | 未安装就 start/enable |
| `E_APP_NOT_RUNNING` | 409 | 2 | 未运行就 stop/takeover |
| `E_APP_TUN_UNAVAILABLE` | 409 | 2 | 应用没有可用 TUN，不能接 scope |
| `E_UPDATE_NEEDS_CONFIRM` | 409 | 2 | 升级影响面需要显式确认 |
| `E_VERSION_CONFLICT` | 409 | 2 | scope version 不匹配 |
| `E_IDEMPOTENCY_CONFLICT` | 409 | 2 | 同一 Idempotency-Key 请求体不同 |
| `E_NO_CHAIN` | 422 | 2 | 应用串联 |
| `E_UNKNOWN_APP` | 422 | 2 | 闭集外应用 |

规则：

- 同一错误只用一个码，前端按码分支，不解析中文文案。
- 404 只用于“对象不存在”；“对象存在但状态不允许”一律 409。
- 422 只用于“请求语义不合法”，包括未知应用、串联、子网重叠、IPv6 proxy。
- Phase 1 只可能返回前 5 个；其余码先定义，Phase 2 才启用。
- 所有错误响应统一 `{ "code": "...", "message": "...", "detail": {...} }`，`message` 可本地化，`code` 不可改。

## 7. 适配器契约

每个应用实现同一组能力：

| 方法 | 语义 |
|---|---|
| `capability()` | 返回静态能力清单 |
| `reserve()` | 生成资源预留，不产生副作用 |
| `materialize()` | 幂等创建 TUN/端口 |
| `health()` | 只读返回健康快照 |
| `probe()` | 主动探测节点延迟；只在有 standby 的 scope 调用 |
| `quiesce()` | 撤走流量，返回每个 scope 的结果；不直接停进程 |
| `stop()` | 停进程；由生命周期编排在 quiesce 成功后调用 |
| `start()` | 启动并等待端口/健康 |
| `teardown()` | 删除应用资源，不碰用户配置 |
| `managed_patch()` | 只返回系统区配置 |
| `validate_user_config()` | 拒绝用户覆盖系统区 |

`health()` 返回统一的 `HealthSnapshot`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `process_alive` | bool | 进程存在 |
| `mixed_port_ok` | bool | mixed 端口可连 |
| `controller_ok` | bool | controller 可访问 |
| `tun_present` | bool | TUN 存在 |
| `ifindex` | int/null | 当前 ifindex |
| `dns_port_ok` | bool | 应用 DNS 端口可用 |
| `proxy_ready` | bool | 进程活着、mixed 可连、隧道里真收到响应且控制器有 ≥1 个真出口节点 |
| `api_ready` | bool | 控制器 API 可用 |
| `active_connections` | int | 当前连接数，可为空 |
| `latency_ms` | int/null | 最近一次探测延迟 |
| `checked_at` | timestamp | 采样时间 |
| `last_error` | string/null | 最近一次失败原因 |

`proxy_ready` 和 `api_ready` 必须分开：控制器能连不等于有节点可用，有节点也不等于控制器能读。

### 7.1 快照刷新与判定口径（Phase 3）

- 刷新：独立 15s 探针循环写库，与 10s 切备 `health_tick` 解耦；探针不参与切备决策，切备仍用实时 `CONNECT` 判定。
- `controller_ok`：进程 `running` 且控制器端口 TCP 可连；`api_ready`：`controller_ok` 且 `GET /proxies` 成功（每次现读生效配置的 `secret`）；`proxy_ready`：进程活着、mixed 端口可连、隧道里 `CONNECT` 后真收到响应首行（探 `1.1.1.1:80`，不用会被 CN 规则集判直连的域名），且 `/proxies` 里至少有 1 个真出口节点（`direct`/`block`/`reject`/策略组不算）。缺一条落 `false`（§7.4）。
- 快照只更新 `health_json` / `last_ifindex` / `last_health_at`，不改 `state`、不碰 scope；`health()` 的只读约束对探针同样成立。
- `dns_port_ok` 反映“声明端口是否真在监听”：mihomo 1053、sing-box 1054（两个 `direct` 入站，见 §7.3）都已真实监听，该项不参与健康总判定。
- 前端总判定 = `process_alive` + `mixed_port_ok` + `tun_present` + `proxy_ready` + `api_ready`（缺省字段跳过），任一项 `false` 即 `partial`。

规则：

- `health()` 不能修改状态。
- `quiesce()` 必须先于 `stop()`；`quiesce()` 本身不停进程。
- `stop()` 只能在 quiesce 成功后调用。
- `teardown()` 不能删除节点、订阅、规则。
- 任何 adapter 不能把另一个应用的 TUN 当作上游。

### 7.2 事件列表分页与保留（Phase 3）

| 参数 | 默认 | 上限 | 说明 |
|---|---|---|---|
| `scope_id` | 无 | — | 缺省返回全部 scope |
| `limit` | 50 | 200 | 超过按 200 截断 |
| `offset` | 0 | — | 跳过条数 |

- 响应在 `items` 之外回 `total` / `limit` / `offset`；排序为 `occurred_at DESC, event_id DESC`，同一秒多条事件翻页不跳不重。
- 保留：每 scope 2000 条，由 `health_tick` 按 6h 时间闸门清理，单轮最多删 5000 条；按 `event_id` 删而不按 `occurred_at` 截断，避免同秒连发的边界新记录被连带删掉。
- 清理与探针都不写 `failover_event`；事件流仍只由切备、接管、发布路径产生。

### 7.3 出口的 DNS 入口（Phase 3）

- mihomo：`dns.listen` 监听 `127.0.0.1:1053`，上游 `dns_upstream`（默认 `127.0.0.1:53`）。
- sing-box 1.12 起没有 `dns` 入站类型，用 `direct` 入站做 DNS 前置：`land-dns`（`network:"udp"`）与 `land-dns-tcp`（`network:"tcp"`）共用 `127.0.0.1:1054`，`override_address/override_port` 改写为 `127.0.0.1:53`。
- `network` 必须显式写：留空时两个协议都不监听（`sing-box check` 仍通过，`run` 起来端口是空的）。
- route 规则固定插在 `rules[0]`：`{"inbound":["land-dns","land-dns-tcp"],"outbound":"direct"}`，保证 DNS 报文不被用户规则或 `route.final` 带进代理。
- 1054 只监回环：LAN 侧 DNS 仍由 Ostium 自己的 DNS 服务回答，该端口供本机与接线探针使用；`dns_port_ok` 由 `port_open(1054)` 判定。

### 7.4 `proxy_ready` 的口径（2026-12-09 收紧）

- 判定链：`process_alive && mixed_port_ok && 隧道里有字节回来 && 控制器真出口节点数 > 0`，缺一条落 `false`。
- 隧道探测：`CONNECT 1.1.1.1:80` → 必须 `HTTP/1.1 200`，再发 `GET /` → 必须读到响应首行 `HTTP/…`。**不能用 `www.gstatic.com` 这类域名**：它命中 `geosite-cn` 被判 `direct`，节点全挂时 CONNECT 照样 200。
- 只读 CONNECT 的 200 也不够：sing-box 在真正拨号前就回 `200 Connection established`，黑洞同样是 200。
- 节点计数取控制器 `/proxies`，排除 `Direct`/`Reject`/`RejectDrop`/`Block`/`Selector`/`URLTest`/`Fallback`/`LoadBalance`/`Relay`/`Dns`；`refresh_wiring_health` 与切备用的 `egress_proxy_ready` 共用同一条判据。
- 同一应用只允许一套 ready 结论：探针 `proxy_ready` 必须与 `/apps/{kind}/insight` 的 `proxy_ready` 同源，两处互否即视为缺陷（DT-530）。

### 7.5 `api_ready` 的唯一判据（2026-12-09 收敛）

- 唯一判据函数：`insight::api_readable(&Result<Value, String>)` → 只看 `GET /proxies` 是否成功。`refresh_wiring_health()` 的 `api_ready = controller_ok && api_readable(&proxies)`，`insight::snapshot()` 的 `api_ready` 直接调同一个函数。
- 禁用「有一路通就算可读」：历史上 insight 用 `/configs` 或 `/connections` 任一成功兜底，探针只看 `/proxies`。`/proxies` 401（secret 不匹配、控制器换了鉴权）而 `/configs` 仍通的场景下，应用页说正常、出口页说异常，用户无法判断信谁（DT-535）。
- 判定语义分离：`api_ready` = **控制器 API 读得到**（空 `proxies:{}` 也算可读）；`proxy_ready` = **真能代理出网**（节点数 > 0 且隧道通）。两者不可互相顶替。
- 无控制器的应用（清单 `controller:false`，如 tailscale）：insight 落 `false`，`/app-wirings` 无对应行（`wiring_kind=none`），因此不存在“两处互否”的观测面。
- 回归网：单测 `api_readiness_only_counts_proxies` 锁「空节点表仍可读、`Err` 必不可读」；220 上对比 `insight.api_ready` 与 `app-wirings.health_json.api_ready` 两应用必须同值。

## 8. UI 只读规则

| 对象 | 展示 | 不可做 |
|---|---|---|
| 应用 TUN | 应用徽标、锁、“应用托管”、“自动接入” | 编辑、删除、拖动 |
| 接口列表 | iface、所属应用、状态 | 改地址、MTU、删接口 |
| 拓扑图 | 主用实线、备用虚线、未接入灰色 | 拖线、改连接 |
| 系统 Flow | “系统托管”卡片，显示 scope 和 target | 改 target、删 Flow |
| 应用详情 | 接线只读区，可跳 scope | 改端口、子网 |

生命周期入口：

| 入口 | 位置 | 行为 |
|---|---|---|
| 启动 | 应用详情顶部 | 物化并启动；已有 owner 时弹三选项 |
| 停止 | 应用详情顶部 | 先 quiesce，再停；进入 `manual_hold` |
| 禁用 | 应用详情更多菜单 | 先 quiesce，再停并取消开机自启 |
| 重新启用 | 已禁用状态 | 只装回系统，不启动 |
| 恢复接管 | `manual_hold` 状态 | 显式 takeover，不随 start 自动发生 |
| 卸载 | 应用详情更多菜单 | 先处理 scope，再删除 |

约束：

- “禁用”和“卸载”都必须展示影响面预览，不能只弹“确定吗”。
- “重新启用”成功后按钮变“启动”，不能直接变成“运行中”。
- “恢复接管”只在有健康接线时可用。
- 升级中禁用/卸载/切换一律 409。

状态文案：

- `normal`：主用 · mihomo
- `standby_active`：已接管 · sing-box（主用异常）
- `manual_hold`：已暂停 · 等待选择
- `both_down`：无可用出口 · 直连/断网
- `flapping`：切换频繁 · 已锁定
- 备用应用：备用 · 待命
- 未分配应用：未接入范围

### 8.1 Phase 4 只读页（已落地）

- 路由：`/network/egress`，导航“网络状态 → 出口与双活”。
- 数据源：`GET /api/v1/app-wirings`、`GET /api/v1/scopes`、`GET /api/v1/failover-events?scope_id=&limit=`。
- 默认面：四个 KPI（状态、当前出口、备用出口、1 小时切换预算）、Scope 主备与 Flow 事实、应用接线健康、最近 24 条非 `system_flow_publish` 事件。
- 约束：无任何写按钮；15 秒静默轮询；读取失败显示错误与重试，不隐藏旧快照。
- 事件默认过滤例行 `system_flow_publish`，避免每条健康刷新淹没真实切换。

## 9. 验收

- 未知应用返回 422。
- 应用接线创建后不可编辑、不可删除。
- 系统 Flow 只读。
- 系统 Flow 发布前 `preview` 返回正确 `mode` 与 `publishable`；非 mihomo chain-0 目标不可发布。
- mihomo TUN 发布后 LAN 真走 TUN，主机默认路由仍指向物理 WAN。
- 连续两次重启后 LAN-only Flow 仍为 `active`，`rt4_lan_default_map` 不被清空。
- 用户 Flow 不能指向应用 egress。
- 应用 TUN 在接口、拓扑、Flow 页可见。
- 状态标签与 scope 状态一致。
- `manual_hold` 不自动恢复。
- `standby` 不健康时不能设为主备。
- 所有事件可追溯。
