# 闭集应用能力清单（App Capability Manifest）

- 状态：能力清单 v1.9（Phase 6 六片能力落地：端口/网卡/子网、健康探针、`api_ready`、`tun`/规则集能力护栏、应用名/出口判据/配置文件名都只认清单）
- 用途：每个内置应用接入 Ostium 前必须核对的唯一清单
- 关联文档：[app-wiring-contract.md](app-wiring-contract.md)

> “当前”列是 2026-12-07 `main`（含 PR #6）的代码事实；剩余目标列是尚未实现项，不能当现状引用。实现边界见 [README.md](README.md) 的“当前状态”。

## 1. 目的

Ostium 的应用是闭集，用户不能添加未实现应用。因此每个应用都必须在编译期有明确能力，不允许运行时猜测。

清单回答：

- 这个应用是否提供透明出口。
- 是否创建 TUN。
- 使用哪些端口、子网、link id。
- 哪些配置由 Ostium 锁定，哪些留给用户。
- 是否能参与主备和故障接管。
- 停止、卸载时影响哪些接口。
- 旧资源如何迁移。

## 2. Manifest 字段

| 字段 | 类型 | 说明 |
|---|---|---|
| `app_id` | enum | 闭集应用 ID |
| `display_name` | string | UI 名称 |
| `wiring_kind` | enum | `transparent_egress`、`dns_only`、`none` |
| `provides_egress` | bool | 是否提供透明出口；同时是「这个应用是不是代理形态」的唯一判据（`is_proxy_app` 读它） |
| `config_file` | string/null | 出口应用的配置文件名（`config.yaml` / `config.json`）；非出口应用必须为空，由 `validate()` 的 `E_MANIFEST_CONFIG_FILE` 兜住 |
| `tun` | bool | 是否创建 TUN |
| `dns` | bool | 是否有独立 DNS 端口 |
| `controller` | bool | 是否有控制端口 |
| `iface_name` | string/null | TUN 名称 |
| `subnet` | CIDR/null | TUN 子网 |
| `link_id` | UUID/null | 固定或安装时生成 |
| `mixed_port` | int/null | 代理入口 |
| `controller_port` | int/null | 控制端口 |
| `dns_port` | int/null | DNS 端口 |
| `other_ports` | int[] | 其他固定端口，例如 daemon 端口 |
| `dns_upstream` | string/null | 默认 `127.0.0.1:53` |
| `stack` | string/null | `gvisor` 等 |
| `auto_route` | bool | 是否由应用自己加路由 |
| `ipv6_support` | bool | 应用 TUN 是否支持 IPv6 透明代理；v1 全为 false |
| `config_zone.managed` | string[] | Ostium 锁定字段 |
| `config_zone.user` | string[] | 用户可编辑字段 |
| `scope_participation.primary` | bool | 能否作主 |
| `scope_participation.standby` | bool | 能否作备 |
| `scope_participation.auto_takeover` | bool | 是否允许异常自接管 |
| `health_checks` | string[] | 进程、端口、TUN、DNS、controller、proxy_ready、probe |
| `impact_ifaces` | string[] | 停止/卸载时受影响接口 |
| `migration` | string | 旧资源迁移方式 |
| `ui_badge` | string | 应用徽标文案 |
| `notes` | string | 特殊限制 |

## 3. 当前应用

当前 `AppKind` 闭集为：`mihomo`、`sing-box`、`tailscale`、`zerotier`。四者都必须有 manifest；未知 kind 不得回退到 mihomo。

### 3.1 mihomo

| 字段 | 值 |
|---|---|
| `app_id` | `mihomo` |
| `wiring_kind` | `transparent_egress` |
| `provides_egress` | true |
| `tun` | true |
| `dns` | true |
| `controller` | true |
| `iface_name` | `mihomo-tun` |
| `subnet` | `198.18.0.1/30` |
| `link_id` | 现有固定值，迁移时保留 |
| `mixed_port` | 7891 |
| `controller_port` | 9095 |
| `dns_port` | 1053 |
| `dns_upstream` | `127.0.0.1:53` |
| `stack` | `gvisor` |
| `auto_route` | false |
| `auto_detect_interface` | false |
| `ipv6_support` | false |
| `config_zone.managed` | TUN、DNS、端口、路由模式 |
| `config_zone.user` | proxies、groups、rules |
| `scope_participation.primary` | true |
| `scope_participation.standby` | true |
| `scope_participation.auto_takeover` | true |
| `health_checks` | 进程、7891、9095、`mihomo-tun`、1053、`proxy_ready` |
| `impact_ifaces` | `mihomo-tun` |
| `migration` | 现有 TUN、link id、端口原样回填 |
| `ui_badge` | mihomo |

### 3.2 sing-box

| 字段 | 当前（`main@bfa33aaa`） | 剩余目标 |
|---|---|---|
| `app_id` | `sing-box` | `sing-box` |
| `wiring_kind` | `transparent_egress` | `transparent_egress` |
| `provides_egress` | true（`tun_enabled=true` 时） | 默认能力声明常开 |
| `tun` | true（profile 可选，默认关） | `config_zone` 托管 |
| `dns` | false | true |
| `controller` | true | true |
| `iface_name` | `singbox-tun` | `singbox-tun` |
| `subnet` | `198.19.0.1/30` | `198.19.0.1/30` |
| `link_id` | `8a4b2c1d-6e3f-4a50-9b62-3c4d5e6f7081`（固定） | 安装时生成，永久不变 |
| `mixed_port` | 7892 | 7892 |
| `controller_port` | 9096 | 9096 |
| `dns_port` | null | 1054 |
| `dns_upstream` | null | `127.0.0.1:53` |
| `stack` | `system` | `system` |
| `auto_route` | false | false |
| `auto_detect_interface` | false（顶层 `route`） | false |
| `ipv6_support` | false | false |
| `config_zone.managed` | 端口、TUN | 追加 DNS、`route.final` |
| `config_zone.user` | outbounds、rules、rule-sets | 同左 |
| `scope_participation.primary` | true | true |
| `scope_participation.standby` | true | true |
| `scope_participation.auto_takeover` | true（硬健康自动切备） | 主动探测、`both_down` |
| `health_checks` | 进程、7892、9096、`singbox-tun`；切备前查 `proxy_ready` | 追加 1054、`proxy_ready` 纳入每轮 |
| `impact_ifaces` | `singbox-tun` | `singbox-tun` |
| `migration` | 无旧 TUN，预留行 `state=reserved` | 新接入 |

说明：

- `capabilities.ts` 中 sing-box `tun=true`；`impact.rs` 是否列出 `singbox-tun` 仍需单独核对。
- TUN 默认关闭，只有 profile 打开后才生成 TUN 入站并进入主备；没有可用节点时 `proxy_ready=false`，不能作为切备目标。
- 自动切备只对 `default_lan`、已挂 standby、`failover_policy=on_unexpected_failure` 且非 `manual_hold`/`flapping` 的 scope 生效。

### 3.3 tailscale

| 字段 | 值 |
|---|---|
| `app_id` | `tailscale` |
| `wiring_kind` | `none` |
| `provides_egress` | false |
| `tun` | false（Ostium 不托管 TUN） |
| `dns` | false |
| `controller` | false |
| `ipv6_support` | false（不作为透明出口） |
| `iface_name` | null |
| `subnet` | null |
| `link_id` | null |
| `mixed_port` | null |
| `controller_port` | null |
| `dns_port` | null |
| `other_ports` | 41641 |
| `config_zone.managed` | 无系统区 |
| `config_zone.user` | tailscale 自身配置 |
| `scope_participation.primary` | false |
| `scope_participation.standby` | false |
| `scope_participation.auto_takeover` | false |
| `health_checks` | 进程、`tailscale0`、连接状态 |
| `impact_ifaces` | `tailscale0` |
| `migration` | 无 Ostium 旧资源 |
| `ui_badge` | Tailscale |

说明：

- tailscale 会创建 `tailscale0`，但不进入 Ostium 的透明出口和主备体系。
- 停止/卸载 tailscale 只影响它自己的接口和连接，不改变 scope。
- 如果以后要让 tailscale 成为出口，必须单独评审，不允许直接复用代理应用的接线。

### 3.4 zerotier

| 字段 | 值 |
|---|---|
| `app_id` | `zerotier` |
| `wiring_kind` | `none` |
| `provides_egress` | false |
| `tun` | false（每个网络自己的 `zt*` 网卡由 ZeroTier 管） |
| `dns` | false |
| `controller` | false |
| `ipv6_support` | true（`allow_global` 可让网络下发公网 IPv6） |
| `iface_name` | null（名字随网络 ID 变化，不能写死一张） |
| `subnet` | null |
| `link_id` | null |
| `mixed_port` | null |
| `controller_port` | null（ZeroTier 的本地控制口属于守护进程自身，不是 Ostium 代理控制器） |
| `other_ports` | 9994（默认；1024–65535 可由 profile 改，本地控制与 UDP 对等共用同一端口） |
| `config_zone.managed` | `networks`、`primary_port` |
| `config_zone.user` | `allow_global`、`allow_default_route`、`allow_dns`、`panel_access` |
| `scope_participation.primary` | false |
| `scope_participation.standby` | false |
| `scope_participation.auto_takeover` | false |
| `health_checks` | 进程、在线、已加入网络数 |
| `impact_ifaces` | 无固定网卡（`zt*` 动态） |
| `migration` | 无 Ostium 旧资源；与系统包分目录、分端口 |
| `ui_badge` | ZeroTier |

说明：

- 每个网络一张 `zt*` 网卡，名字由网络 ID 决定，不能写死一个接口名。
- 进透明出口与主备一律不做；`allow_default_route` 只影响 ZeroTier 自己的路由，不改变 Ostium scope。
- 管理面放行按 `iifname "zt*"` 匹配，默认随 profile 的 `panel_access` 开启。
- `allow_dns` 只改 ZeroTier 网络下发给本机的解析设置，不让 Ostium 把 ZeroTier 当成 DNS 上游；开启会与 Ostium 的 DNS 策略冲突，默认关闭。

## 4. 非代理应用

非代理应用也必须进清单，但不进入 scope：

| `wiring_kind` | 行为 |
|---|---|
| `none` | 无 TUN、无系统 Flow，只在应用列表可见 |
| `dns_only` | 只提供 DNS 服务，不承载透明出口，不进入主备 |

规则：

- `wiring_kind != transparent_egress` 时，不创建 `SystemFlow`。
- 不能成为 `preferred_primary` 或 `standby`。
- 停止/卸载只影响自身，不影响 scope。
- 仍需 health、impact、配置分区。

当前非代理应用是 tailscale 与 zerotier，均按 `none` 处理；AdGuard、Docker 等后续应用先按 `none` 评审，再决定是否需要 `dns_only`。

## 5. 新应用接入检查表

每个新应用合入前必须逐项确认：

### 5.1 身份与能力

- [ ] `app_id` 已加入闭集枚举。
- [ ] `display_name`、`ui_badge` 确定。
- [ ] `wiring_kind` 明确。
- [ ] `provides_egress`、`tun`、`dns`、`controller`、`ipv6_support` 明确。
- [ ] 不支持的能力明确写 `false`，不靠缺省。

### 5.2 资源

- [ ] `iface_name` 唯一。
- [ ] `subnet` 唯一，且与 LAN/WAN/用户 TUN/其他应用 TUN 无包含关系。
- [ ] `link_id` 固定或安装时生成。
- [ ] mixed/controller/DNS 端口唯一。
- [ ] `dns_upstream` 明确。
- [ ] `stack`、`auto_route`、`auto_detect_interface` 明确。

### 5.3 配置分区

- [ ] 系统区字段列全。
- [ ] 用户区字段列全。
- [ ] 用户配置不能覆盖系统区。
- [ ] 系统区 hash 漂移可恢复。
- [ ] 不删除用户节点、订阅、规则。

### 5.4 健康

- [ ] 进程检查。
- [ ] 入口端口检查。
- [ ] controller 检查。
- [ ] TUN 检查（如有）。
- [ ] DNS 检查（如有）。
- [ ] `proxy_ready` 检查。
- [ ] 可选主动探测。
- [ ] 失败阈值、恢复阈值明确。

### 5.5 Scope

- [ ] 能否作主。
- [ ] 能否作备。
- [ ] 是否允许异常自接管。
- [ ] 停止/卸载影响面。
- [ ] 是否需要 `maintenance`。

### 5.6 UI

- [ ] 应用 TUN 可见。
- [ ] 带应用徽标、锁、“应用托管”。
- [ ] 不可编辑、不可删除、不可拖动。
- [ ] 可跳转应用详情。
- [ ] 状态标签与 scope 一致。

### 5.7 迁移与测试

- [ ] 旧资源迁移方式。
- [ ] 旧用户 Flow 冲突检测。
- [ ] 停止、卸载、故障、恢复测试。
- [ ] 双活测试。
- [ ] 文档已更新。

## 6. 评审规则

- 没有 manifest 的应用不允许合入。
- `capabilitiesOf()` 不得对未知 kind 回退到 mihomo，必须显式报错。
- manifest 与实际资源不一致时，以 manifest 为准，修代码。
- 新增端口、子网、link id 必须做全局唯一性检查。
- 声称 `ipv6_support=true` 的应用必须证明 TUN 能承载 IPv6，否则 `ipv6_policy=proxy` 不允许打开。
- 新应用不能绕过 `AppWiring` 直接操作 TUN。
- 新应用不能把另一个应用 TUN 当上游。
- 新应用必须能在 HIG 单皮肤下展示只读接线。

## 7. 代码侧落地（v1.5，Phase 6 首片）

- 唯一来源：`landscape-apps/src/manifest.rs`。§3 的表就是这份代码常量，值从 `compile.rs` /
  `singbox.rs` 的常量取，不再有第二份手抄。文档与代码不一致时以代码为准，修文档。
- 自检：`manifest::validate()` 只查能自动判断的项，返回空列表才算自洽。机器码：
  `E_MANIFEST_EGRESS_FLAG`（出口却声明不提供出口）、`E_MANIFEST_EGRESS_RESOURCE`
  （出口缺 tun/iface/subnet）、`E_MANIFEST_EGRESS_PROBE`（出口的 `health_checks` 缺 `proxy_ready`）、
  `E_MANIFEST_NON_EGRESS_FLAG` / `E_MANIFEST_NON_EGRESS_TUN` / `E_MANIFEST_NON_EGRESS_SCOPE`
  （非出口应用声明出口能力或参与主备）、`E_MANIFEST_DNS_PORT` / `E_MANIFEST_CTRL_PORT`
  （声明能力但缺端口）、`E_MANIFEST_DUP`（网卡/子网重名）、`E_MANIFEST_PORT_DUP`（端口撞车）。
- 暴露面：`GET /apps/manifests` 返回 `{ok, issues[], items[]}`；启动时 `get_apps_paths()` 会把每条
  issue 打成 `error` 日志（`能力清单不自洽：…`），220 上可 `journalctl -u landscape` 直接看到。
- 影响面联动：`impact::endpoints()` 的端口与网卡改为从 manifest 取（此前 7891/9095/7892/9096/41641
  分散在四处手抄），manifest 改端口会同时改到停用时的引用扫描。
- 未做的部分：清单仍不驱动 UI 渲染与配置区校验（前端按字段名判断），接新应用时人工项照 §5 逐条走。

## 8. 健康探针按清单采样（v1.6，Phase 6 第二片）

问题：`wiring.rs::refresh_wiring_health` 原先对任何接线行都去连 9095 控制口、1053/1054 DNS、查 TUN 网卡。
mihomo / sing-box 恰好都有这些入口，所以看不出问题；接 Tailscale（`WiringKind::None`，无 TUN、
无控制器、无 DNS、不提供出口）时这些探测项会全部落 `false`，界面上就是一堆假异常——用户分不清
「这个应用没有这个入口」和「这个入口挂了」。

做法：

- `apply_manifest_capabilities(manifest, raw)` 是纯函数：用 `tun` / `dns` / `controller` /
  `provides_egress` 四个开关把不适用项压成 `false`，`ifindex` 压成 `None`；`process_alive` 永远保留。
- `refresh_wiring_health` 先按清单判断**要不要发起调用**：没有控制器的应用不 `ctrl_get`、不连控制口；
  没有 DNS 的不连 DNS 口；没有 TUN 的不查网卡（也不再走 `legacy_app_tun_iface` 兜底）；
  不提供出口的不跑 CONNECT 探测、不数节点。
- 落库字段与 JSON 形状不变（`health_json` 仍九个键）。`false` 的新语义是「不适用」，界面按
  manifest 的 `health_checks` 决定展示哪些项，因此不会把不适用读成故障。
- 单测 `probe_only_collects_signals_the_manifest_declares`：同一份全 true 的原始探针，经 Mihomo
  清单透传、经 Tailscale 清单只剩 `process_alive`，`ifindex` 为 `None`。

验收口径：mihomo / sing-box 两条接线行的 `health_json` 与换装前**逐键相同**（两应用四项能力全开，
门控不改变其取值）；Tailscale 无接线行，故 220 上行为等价。清单再扩应用时，探针无需再加 `match app_id`。

## 9. 清单成为端口与网卡的唯一来源（v1.7，Phase 6 第四片）

问题：`wiring.rs` 曾为两个出口各抄一份 `7891/9095/1053`、`7892/9096/1054` 与两个子网；
`insight.rs::ctrl_addr` 写死 `127.0.0.1:9095`；`kernel.rs::controller_port` 又 `match` 返回
`9095/9096`。清单里本来就有这些值，于是改端口要改四处，漏一处就出现「面板连 9095、内核听 9096」
的静默误判——面板把它读成「内核挂了」，而不是「我自己连错口了」（DT-536）。

做法：

- `wiring.rs`：删掉六份端口常量与两份子网常量，改由 `manifest_ports(id)`（读 `mixed_port` /
  `controller_port` / `dns_port`）与 `manifest_subnet(id)`（读 `subnet`）提供；
  `mihomo_desc()` / `singbox_desc()` 内部取值，字段形状不变。
- `insight.rs`：`ctrl_addr(id)` 取 `manifest::manifest(id).controller_port`，不再 `match`。
- `kernel.rs`：`controller_port(id)` 直接返回清单值（与 `impact::endpoints` 同源）。
- 缺项兜底：清单 `validate()` 已强制透明出口必须声明 `tun` / `iface_name` / `subnet` 与三个端口，
  所以运行时用 `unwrap_or(0)` / `unwrap_or("")` 把「清单写错」变成显式失败（端口 0 必探不通），
  而不是让路由器进程为一个常量 panic。
- 单测 `wiring_descriptors_come_from_manifest`：两条接线的端口/子网/网卡逐字等于清单，且三项端口 > 0。

验收口径：220 上 `GET /app-wirings` 的 `subnet/mixed_port/controller_port/dns_port` 与换装前完全相同
（7891/9095/1053、7892/9096/1054、两个 `198.x` 子网），`insight.api_ready` 两应用仍为 true——
说明控制器地址确实来自清单且指向同一个口。

## 10. 清单驱动规格展示与配置区校验（v1.8，Phase 6 第五片）

上一片收的是「后端怎么读端口」，这一片收两个口子：**规格里给界面看的那行文案**，和
**配置区提交上来的表单**。两者过去都不问清单。

### 10.1 规格展示（`spec.rs`）

`proxy_spec(id, name, port)` 的端口是位置参数，原来在两行调用里各写一次
`proxy_spec(id, "mihomo", 7891)` / `proxy_spec(id, "sing-box", 7892)`，随后
`ProbeSpec { label: format!("出口可用（127.0.0.1:{port}）") }` 直接把它贴到面板上。
收口后加 `mixed_port_of(id)`（读 `manifest.mixed_port`），两行改用它；单测
`probe_label_shows_the_manifest_port` 断言那行文案里出现清单端口，而不是断言等于 7891——
清单改端口时测试跟着走，不会变成第二份真值（DT-553）。

### 10.2 配置区校验（`manifest::profile_conflicts` + `check_profile_capabilities`）

| 机器码 | 触发条件 | 含义 |
|---|---|---|
| `E_PROFILE_TUN_UNDECLARED` | 表单 `tun_enabled=true`，但清单 `tun=false` | 清单没承诺 TUN，配置区不能开 |
| `E_PROFILE_RULES_UNSUPPORTED` | 表单带 `rule_sets` 或 `fixes`，但清单 `provides_egress=false` | 不提供出口，规则没有作用对象 |

- 判据是纯函数 `manifest::profile_conflicts(m, wants_tun, wants_rules)`，只回机器码 + 中文 detail；
  与 `validate()` 分工：`validate()` 查「清单自己写得对不对」，这里查「表单要不要清单没承诺的东西」。
- `preview` 与 `save` 共用 `check_profile_capabilities`，冲突时 `422` + `机器码: detail`。
  两处各判一套会退化成「预览通过、保存被拒」的互否结论。
- 只拒「清单没声明的能力」，**不拒真实配置**：两个出口应用 `tun=true` / `provides_egress=true`，
  正常表单必须放行（单测 `profile_conflicts_follow_manifest_capabilities` 双向断言）。
- 当前 Tailscale 走 `TailscaleProfile`（无 `tun_enabled` 字段），所以这两条实际上**只在清单被改窄时才会
  触发**——它是一道护栏，不是新交互；界面无需为它加控件。

验收口径：220 换装后 `GET /apps/{id}/catalog` 的 `spec.probes[0].label` 与清单端口 AGREE
（7891 / 7892），`GET /app-wirings` 与 `insight` 逐项不变，`GET /apps/manifests` 仍 `ok=true`。

## 11. 名称、出口判据与配置文件名（v1.9，Phase 6 第六片）

前三片收的是「值」（端口、子网），这一片收「身份」：一个应用叫什么、它算不算代理、
它的配置写进哪个文件。这三件事过去都由 `match`/`if` 在调用点各判一份，清单加了字段也不会自动生效。

### 11.1 三处收口

| 过去 | 现在 | 位置 |
|---|---|---|
| `matches!(id, Mihomo \| SingBox)` | `manifest(id).provides_egress` | `apps/mod.rs::is_proxy_app` |
| `if id == Mihomo { "config.yaml" } else { "config.json" }` | `manifest(id).config_file` | `apps/mod.rs::get_app_catalog` 的 `config_path` |
| `proxy_spec(id, "mihomo", …)` 的 `name` 形参 | `manifest(id).display_name` | `spec.rs::proxy_spec` / Tailscale 分支 |

`config_path` 的返回值形状不变（出口应用给绝对路径，非出口给 `null`），但「哪个应用写哪份
配置文件」现在只有清单一个答案；接第四个应用时不再需要回头找这份 `if`。

### 11.2 自检

| 机器码 | 触发条件 |
|---|---|
| `E_MANIFEST_CONFIG_FILE` | `provides_egress=true` 却没写 `config_file`；或 `provides_egress=false` 却写了 |

单测：`config_file_belongs_to_egress_apps`（两个出口应用有、tailscale 无，且文件名分别是
`config.yaml` / `config.json`）、`validator_catches_config_file_mismatch`（克隆一份清单把
`config_file` 抹掉，自检必须报码）、`app_names_come_from_the_manifest`（`spec(id).name` 等于清单
`display_name`）。测试断言的是「三处一致」，不是「名字等于某个字面量」——将来改名只改清单一处。

### 11.3 验收口径

220 换装后三处必须同时 AGREE：`GET /apps/{id}/catalog` 的 `spec.name`、`GET /apps` 的 `name`、
`/apps/manifests` 的 `display_name`；`config_path` 的 basename 等于清单 `config_file`（tailscale
两边为 `null`）；规则集与修复项仍只给两个出口应用（13/6 对 0/0）。端口、子网、`insight.api_ready`
与上一版逐项相同。

