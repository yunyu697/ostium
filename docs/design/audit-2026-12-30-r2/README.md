# R2 写入矩阵（L3 冲突 + L4 消解）：上网 + 安全

> 口径来源：`docs/design/refocus-2026-12-27.md` §2.1 L3 / L4、§4 P3。范围 = 上网区（内外网设置、线路切换、DNS 与拦截、线路质量、路由与转发、IPv6、DDNS、测速）+ 安全区（防火墙、NAT 与映射、UPnP 与 DMZ、登录防护、证书、抓包）。
> L3 判据：每个「可被写」的对象有一张写入矩阵，列出**全部写入方**，两两判互斥 / 叠加 / 覆盖。
> L4 判据：每条冲突有唯一消解策略，且写在页面可见处；给复现步骤。
> 源码基线：`a324aca7`（R1-F7 文档提交）。本段只做静态盘点与代码取证，不做真机写。
> 机侧复现统一在 220 上做；220 当前不可达（`DT-2825`），凡标「待真机」的条目均在 220 恢复后补。

## 0 结论摘要

| # | 结论 | 证据 |
| --- | --- | --- |
| 1 | 上网 + 安全两区的写入口共 **214** 个（POST/PUT/DELETE，56 个 handler 文件），按对象归组后是 **22 个可写对象** | §1 表（机器枚举，正则取 `utoipa::path` 的方法 + 路径） |
| 2 | 已确认**已消解**的冲突 1 条：静态 NAT4 表（手动 / UPnP 租约 / DMZ 三写入方）在三处统一校验里被判死 | `landscape-database/src/static_nat_mapping_v4/repository.rs:140`、`:148–172`、`:245–258` |
| 3 | 已确认**不是冲突、只登记边界**的 2 条：`iface` 行不被 `wan_link` 写、CPU 软平衡单侧能力（R1-F3 挂账） | `landscape-database/src/wan_link/entity.rs:26`、`landscape/src/wan_service/mod.rs` |
| 4 | 待判冲突候选原 8 条（C1–C8），本段已判掉 C1 / C2（两个不同对象，属叠加），**余 6 条待核** | §3、§3.1 |
| 5 | 本段不进产品代码；待判项按单项开 `R2-F*`，一项一批 | §4 |

## 1 写入口全集（机器枚举）

枚举方法（可复跑）：对 `landscape-webserver/src/**/*.rs` 全文匹配
`utoipa::path\(\s*(get|post|put|delete|patch)\b[\s\S]{0,600}?path\s*=\s*"([^"]+)"`，
保留非 GET 项，路径前缀按 `main.rs:248–268` 的 `nest` 拼回。

| 域（前缀） | 写入口数 | 代表入口（方法 路径，handler 行） |
| --- | --- | --- |
| `/interfaces` | 11 | `POST /manage/{iface}`(136)、`POST /bridge`(153)、`DELETE /bridge/{name}`(169)、`POST /vlan`(187)、`DELETE /vlan/{name}`(203)、`POST /controller`(221)、`POST /zone`(242)、`POST /{iface}/status/{st}`(290)、`POST /{iface}/boot/{st}`(310)、`POST /{iface}/wifi_mode/{mode}`(330)、`POST /{iface}/cpu_balance`(366) |
| `/services` | 9 | `PUT /wan`(57)、`DELETE /wan/{iface}`(72)、`PUT /lan`(57)、`PUT /dhcp_v4`(61)、`PUT /wifi`(59)、`PUT /lan_ipv6`(89)、`POST/PUT/DELETE /wan-links`(99/117/145) |
| `/system`（上网相关） | 10 | `PUT /wan-failover`(1061)、`POST /wan-failover/probe`(1093)、`POST /wan-failover/failback`(1109)、`PUT /wan-quality`(937)、`POST /wan-quality/probe`(988)、`PUT /speedtest/config`(805)、`POST /speedtest/wan/run`(994)、`POST /iperf3/server/start`(854) 等 |
| `/dns` | 16 | `POST/DELETE /service`(79/91)、`POST /service/cache/refresh`(145)、`POST /rules`(99)、`POST /rules/batch`(81)、`POST /redirects`(101)、`POST /redirects/batch`(58)、`POST /redirects/dynamic`(86)、`POST /upstreams`(72)、`POST /upstreams/batch`(57)、`POST/PUT/DELETE /provider_profiles`(47/79/98)、`POST/PUT/DELETE /ddns`(67/133/155)、`POST /ddns/{id}/sync`(98) |
| `/system/config/edit/dns` | 2 | `POST /config/edit/dns/cache`(27)、`POST /config/edit/dns/doh`(57) |
| `/nat` | 8 | `POST/PUT/DELETE /static_mappings/v4`(93/113/163)、`POST /static_mappings/v4/batch`(140)、`POST/PUT/DELETE /static_mappings/v6`(70/86/128) |
| `/upnp` | 3 | `PUT /config`(91)、`DELETE /mappings/{rule_id}`(137)、`PUT /dmz`(85)、`DELETE /dmz`(133) |
| `/firewall` | 2 | `POST /blacklists`(67)、`DELETE /blacklists/{id}`(82) |
| `/cert` | 10 | `POST /certs`(71)、`POST /certs/{id}/issue`(146)、`/renew`(203)、`/revoke`(184)、`/cancel`(165)、`DELETE /certs/{id}`(128)、`POST /accounts`(36)、`/accounts/{id}/register`(95) 等 |
| `/system`（安全相关） | 9 | `POST /safe-mode/start`(499)、`/apply`(554)、`/confirm`(649)、`/rollback`(692)、`POST /capture/start`(343)、`DELETE /capture/{id}`(502)、`PUT /config/management_access`(69)、`POST /auth/totp/*`(387/411/437)、`POST /fail2ban/*`(712–837) |
| `/apps`（流量侧开关） | 4 | `POST /scopes/{id}/switch`(2707)、`/failback`(2747)、`/takeover`(2777)、`/standby`(3430)、`/reset-flapping`(2803) |

> 全量行（含 `apps/*`、`docker/*`、`platform/*`、`geo/*`、`flow/*` 等非本轮范围）不入本文，见 `§1` 复跑方法。

## 2 可写对象与全部写入方

| 对象 | 持久化 | 写入方（全部） | 备注 |
| --- | --- | --- | --- |
| O1 `iface` 行（物理口 / VLAN / 桥） | sqlite `ostium_db.sqlite` `iface` 表 | 11 个 `/interfaces` 写入口；启动重放 `landscape/src/lib.rs:118`（xps_rps）；`app/iface_lifecycle.rs`（应用托管口生命周期） | 11 个入口各管**不同列**：`zone` / `enable_in_boot` / `enable_in_status` / `master_name` / `wifi_mode` / `xps_rps` |
| O2 VLAN 子接口 | sqlite iface 行 | `POST /interfaces/vlan`、`DELETE /interfaces/vlan/{name}` | 删除走 `ip link del`，R1-F2 已加类型守卫 |
| O3 桥 | sqlite iface 行 | `POST /interfaces/bridge`、`DELETE /interfaces/bridge/{name}`、成员 `POST /interfaces/controller` | 删桥前须先撤成员（R1 已核） |
| O4 WAN 链路（两套模型） | sqlite `wan_link` 表 / `RouteWanServiceConfig` 配置 | `POST/PUT/DELETE /services/wan-links`、`PUT /services/wan`、`DELETE /services/wan/{iface}` | **C1** |
| O5 LAN / DHCPv4 / WiFi / IPv6 服务 | sqlite 各服务表 | `PUT /services/{lan,dhcp_v4,wifi,lan_ipv6}` + 对应 `DELETE` | 与 O1 的 `zone` 联动：改 zone 会拆服务（`ensure_zone_change_allowed`，R1 §2.1） |
| O6 线路切换策略 | `/root/.ostium/wan_failover.json` + `_state.json` + `_events.json` | `PUT /system/wan-failover`、`POST /failback`；**另** `apps/wiring` 的 `scopes/{id}/{switch,failback,takeover,standby,reset-flapping}` | **C2** |
| O7 线路质量探测 | `wan_quality.json` + `wan_quality_history.json` | `PUT /system/wan-quality`、`POST /probe` | **C3**（与 O6 的探测节拍并存） |
| O8 DNS 服务开关 | 运行时（`dns/service`） | `POST /service`、`DELETE /service`、`POST /service/cache/refresh`、`DELETE /service/cache` | 与 O9/O10 同域不同层 |
| O9 DNS 上游 / 规则 / 重定向 / 提供商 | sqlite 各表 | `/dns/upstreams`、`/rules`、`/redirects`、`/provider_profiles` 各自 POST/PUT/DELETE + batch | 批量与单条是同一 store 的两个入口 |
| O10 DNS 缓存 / DoH | SystemConfigEditor（init 配置） | `POST /system/config/edit/dns/cache`、`/doh` | **C5** |
| O11 DDNS 作业 | sqlite | `/dns/ddns` POST/PUT/DELETE、`/sync`、`/cancel` | — |
| O12 静态 NAT4 表（含 UPnP 租约与 DMZ） | sqlite `static_nat_mapping_v4` | 手动：`/nat/static_mappings/v4`（含 batch）；UPnP 租约：IGD 写入 + `DELETE /upnp/mappings/{rule_id}`；DMZ：`PUT/DELETE /upnp/dmz` | **已消解**（§0 第 2 条） |
| O13 静态 NAT6 表 | sqlite `static_nat_mapping_v6` | `/nat/static_mappings/v6` POST/PUT/DELETE/batch | **C4** |
| O14 UPnP 配置（开关 / 白名单） | sqlite | `PUT /upnp/config` | 与 O12 的租约面分离 |
| O15 防火墙黑名单 | sqlite + eBPF map | `POST /firewall/blacklists`、`DELETE /blacklists/{id}` | eBPF 同步由存储变更驱动 |
| O16 整份 init 配置（安全模式） | `/root/.ostium/revisions/*` + 基线快照 | `POST /safe-mode/{start,apply,confirm,rollback}` | **C6** |
| O17 管理面（管理口 / 管理地址） | init 配置 + iface 行 | `PUT /system/config/management_access`；间接：`/interfaces` 改管理口 `zone`/`boot`/`status` | **C7** |
| O18 登录防护 | sqlite / 系统服务 | `POST /auth/totp/{setup,enable,disable}`、`POST /platform/fail2ban/{install,start,stop,config,unban,...}` | **C8** |
| O19 证书 / ACME 账户 | sqlite + 磁盘证书 | `/cert/certs/*`、`/cert/accounts/*` | — |
| O20 抓包会话 | 磁盘 pcap + 运行进程 | `POST /system/capture/start`、`/capture/{id}/stop`、`DELETE /capture/{id}` | — |
| O21 mDNS 反射配置 | sqlite/json | `PUT /system/mdns-reflect`、`POST /mdns-reflect/events/clear` | 设置页卡 + 拓扑入口同一 store |
| O22 测速配置 | `speedtest.json` | `PUT /system/speedtest/config`、`/iperf3/server/{start,stop}`、`POST /wan/run` | 服务在跑改端口 → `SpeedtestConflict`（R1 §2.4 已核） |

## 3 冲突判定（逐条）

### 已消解

**O12 静态 NAT4 表** —— 三个写入方共用一条存储链，冲突在三处统一拒：

| 冲突对 | 判定 | 消解 | 证据 |
| --- | --- | --- | --- |
| DMZ 全端口 vs 另一条 DMZ | 互斥 | 已有 `full_port` 行时新建/启用被拒，文案给出既有规则 id | `repository.rs:140` |
| 手动规则 vs UPnP 租约（同 `wan_port` + 同协议） | 互斥 | `validate_no_static_port_overlap` 拒，报「已被 enabled 静态映射占用」 | `repository.rs:148–172` |
| 任意静态映射 vs NAT 动态端口段 | 互斥 | `validate_no_dynamic_port_overlap` 拒，附链路名 | `repository.rs:245–258`、`config4.rs:219` |
| DMZ 兜底 vs 显式规则 | 叠加（设计如此） | DMZ 只兜「未被显式规则占用的端口」，界面给 `excluded_by_rules` 计数 | `upnp/dmz.rs:96–101` |

**L4 缺口（登记，待核）**：三条拒绝的文案是否在页面可见处（`static_nat.port_conflict` / `config.invalid` 的 reason 是否原样显示，而不是被兜成通用「保存失败」）。→ `R2-F*` 候选。

### 登记边界（不是冲突）

| 项 | 证据 |
| --- | --- |
| `wan_link` 不写 `iface` 表：只存 `attach_iface_name`，`iface` 行仍由 11 个 `/interfaces` 入口单写 | `landscape-database/src/wan_link/entity.rs:26`、`landscape/src/wan_link_service/mod.rs:1060`（只 `upsert_preserving_chain_id` 到 wan_link store） |
| NAT 规则上的 `wan_link_id` 与 `wan_iface_name` 是双写镜像（一对象两写法），由仓库层解析回写 | `landscape-database/src/wan_link/repository.rs:110–126` |

### 待判冲突候选

| 编号 | 冲突对 | 初判 | 需核实什么 | 状态 |
| --- | --- | --- | --- | --- |
| C1 | `WanLinkConfig`（`/services/wan-links`）vs `RouteWanServiceConfig`（`PUT /services/wan`） | 已判：**两个不同对象，叠加**（§3.1） | — | 已判 |
| C2 | `/system/wan-failover`（整机主备）vs `apps/wiring scopes/{id}/switch`、`standby`、`takeover`（分流域出口） | 已判：**两个不同对象，可叠加**；风险在命名（§3.1） | — | 已判 |
| C3 | `/system/wan-quality` 与 `/system/wan-failover` 两套探测 | 已判：**叠加、不冲突；读数不可互比**（§3.1） | — | 已判 |
| C4 | NAT6 表无端口重叠校验 | 已判：**不是缺口，键含主机后缀；判死不修**（§3.1） | — | 已判 |
| C5 | `/dns/upstreams` vs `/system/config/edit/dns/{cache,doh}` | 已判：**字段不重叠、各管一段；命名歧义转 L4**（§3.1） | — | 已判 |
| C6 | 安全模式 `apply` vs 上述全部写入口 | 已判：**覆盖 25 类配置表；分流域状态与系统设置 JSON 不在内**（§3.1） | — | 已判 |
| C7 | 改管理面所在口的 `zone`/`status` vs 管理面可达性 | 已判：**真互斥、无判据；确认弹窗只挂了一个入口**（§3.1） | — | 已判 |
| C8 | TOTP 与 fail2ban | 已判：**叠加、文案无误导；但有真实副作用**（错码也计入封禁）（§3.1） | — | 已判 |

### 3.1 已判（2026-12-30）
**C1 `WanLinkConfig` vs `RouteWanServiceConfig` —— 两个不同对象，叠加，不是覆盖**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| `RouteWanServiceConfig` 只有两个字段：`iface_name` + `enable` | 结构体全文 11 行 | `landscape-common/src/wan_service/wan_route/config.rs:8–20` |
| 它的作用是「这个 WAN 口挂不挂 XDP 路由程序」 | `start()` 只按 `enable` 起停 `install_xdp_route` | `landscape/src/wan_service/wan_route_service.rs:44–90` |
| 界面入口只暴露一个开关 | 弹窗只有 `service_enabled` 一个 computed | `landscape-webui/src/components/route/wan/RouteWanServiceEditModal.vue:26–34` |
| `WanLinkConfig` 管的是链路本身（地址 / 拨号 / 健康检查 / MSS / 区域） | 增删改都落 `wan_link` store，不与 route wan 同表 | `landscape/src/wan_link_service/mod.rs:1056–1070` |

**结论**：两者是「链路配置」与「该链路是否加速转发」两层，不互相覆盖；`PUT /services/wan` 改 `enable` 不会动 `wan_link` 行，反之亦然。
**残留风险（登记，不修）**：`RouteWanServiceEditModal.save_config` 无本地 catch，失败只靠全局拦截器提示；链路被删时 `route_wan` 是否随之停，由 iface 事件与 service manager 决定，未在本段取证 → 归入 C6 类「生命周期」待核。


**C2 `/system/wan-failover` vs `app-wiring scopes/{id}/switch` —— 两个不同对象，可叠加；风险在命名**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| scope 的切换目标是 `preferred_primary_egress` / `standby_egress`（应用出口名），且 scope 自带 `failover_policy` / `state` / `switch_count_1h` | `scope_ownership` 表字段 | `landscape-database/src/scope_ownership/entity.rs:10–29` |
| 切换动作要求 `to ∈ {standby, primary}`，并且在 `flapping` 锁下拒切、在 `manual_hold` 下才允许 takeover | `apply_scope_switch` 前置判据 | `landscape-webserver/src/apps/wiring.rs:2433–2470` |
| 整机主备写的是 `/root/.ostium/wan_failover.json` + `_state.json` + `_events.json`，判据是主/备链路健康 | R1 §2.3 已核 | `landscape-webserver/src/system/wan_failover.rs:1061–1148` |

**结论**：scope 切的是「哪些 CIDR 走哪个应用出口」，整机主备切的是默认路由的主/备链路；两者作用层不同，可同时存在。
**L4 缺口（真实、要修）**：两个页面都叫「切换 / 回切」，没有一个地方写「另一套也在跑」。用户在产品里只看到其中一页时，会以为改一处就改了全部 → 记 `R2-F1`（页面可见口径），不改后端。


**C3 两套 WAN 探测 —— 叠加、不冲突；读数不可互比**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| failover 复用 quality 的 ping 底层，不自己造探测器 | `use crate::system::wan_quality::ping_host;` | `landscape-webserver/src/system/wan_failover.rs:31` |
| quality 的底层是 `ping -c N -i 0.2 -W 1 [-I iface] host` | 参数表 | 同目录 `wan_quality.rs:663–679` |
| failover 额外给「非当前链路」临时加一条 host 路由再 ping | `set_probe_host_route(…, add)` + `ping_host(&link.iface, probe_host, 3)` | `wan_failover.rs:444–469` |
| 两套节拍各自取值域：quality 5–300 秒、failover 5–60 秒 | 两处 clamp + validate | `wan_quality.rs:507、599`；`wan_failover.rs:269、339` |
| quality 只观测：只读 `/proc/net/route`，不改路由 | `detect_default_route` 读文件 | `wan_quality.rs:569–571` |
| failover 才改路由（切换动作） | R1 §2.3 已核 | `wan_failover.rs:1061–1148` |

**结论**：两者是「质量观测与历史」与「切换判据」两件事，可同时开；同一目标同口时 ICMP 会重复（3 包/轮），代价可忽略，**不构成冲突**。
**读数不可互比（L4 要写）**：机制不同（quality 用 `ping -I`，failover 用临时 host 路由），两页可能同时出现「质量差但没切换」或反之，用户不能拿一页的数当另一页的证据 → 并入 `R2-F1`。


**C4 v6 静态 NAT「没有端口重叠校验」—— 不是缺一半，是语义不同（判死，不修）**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| v4 静态表键只含 **WAN 侧端口 + 协议**，值是 LAN 地址，所以同端口必然互斥 → 必须校验 | v4 三条守卫 | `landscape-database/src/static_nat_mapping_v4/repository.rs:140、148–172、245–258` |
| v6 静态表键含 **目标主机 suffix + 端口 + 协议**，值只有 /64 前缀 | `static_nat6_mapping_key{port,l4_protocol,ip_suffix}` / `_value{lan_prefix[8]}` | `landscape-ebpf\src\bpf\nat\nat6_static.h:8–19` |
| 同一主机重复规则的同键条目值相同（`Address` 目标只留后缀，前缀由 WAN 决定） | `suffix_only_addr(*ipv6)` | `landscape-database/src/static_nat_mapping_v6/repository.rs:112` |
| 一条规则内多个目标地址按 suffix 去重，ULA 优先，每个 suffix 只出一条 | `targets_by_suffix` → `ula.or_else(gua)` | 同上 `:131–150` |
| `All`（端口 0）+ 显式 `Ports` 是设计上的叠加：先查精确端口，未命中回落端口 0 | `nat6_lookup_static`：`key.port=0` 二次查 | `landscape-ebpf\src\bpf\nat\nat6_map_ops.h:29–36` |

**结论**：v4 的键是 WAN 端口，同端口必须唯一；v6 的键是 LAN 主机，跨主机天然不相交，同主机同键的值又必然相同 → **无重叠可判，加校验只是伪需求**。判死，不改代码。
**登记边界（L4 口径，非缺陷）**：`Address` 目标只取后 64 位（`:112`），前缀由 WAN 决定；界面若让用户以为填整条地址都生效，属文案问题。


**C5 DNS「两套配置源」—— 字段不重叠、各管一段；歧义在命名**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| 文件侧只有缓存参数与 DoH 监听：`capacity/ttl/negative_ttl/adguard_filter/adguard_port` + `listen_port/http_endpoint` | `LandscapeDnsConfig{cache,doh}` 全 9 字段 | `landscape-common/src/sys_config/dns/config.rs:6–41` |
| 文件侧经 `RuntimeConfigSource` 转 `CacheRuntimeConfig`/`DohRuntimeConfig`，用 watch 通道热发布 | `dns_cache_tx.send_replace` | `landscape/src/sys_service/config_service.rs:33–48、552–572` |
| sqlite 侧是上游服务器列表，mode ∈ Plaintext/Tls/Https{domain,http_endpoint}/Quic | `DnsUpstreamMode` | `landscape-common/src/dns/upstream.rs:9–22` |
| 启用 AdGuard 过滤时保存前会真发一次 DNS 探询，答不出就拒存 | `probe_filter_upstream` → `AdguardUnreachable` | `landscape-common/src/sys_config/dns/probe.rs:24–56` |
| DoH 端口与 53 冲突被拒 | `checked_doh_port` → `DohPortConflict` | `landscape-common/src/sys_config/dns/runtime.rs:72–79` |

**结论**：两处没有同一个字段的第二个写入口——文件侧没有上游列表，sqlite 侧没有缓存/监听参数。**不构成覆盖，无需消解**。
**L4 缺口（真实、要修）**：两个 `http_endpoint` 同名不同义（文件侧＝本机 DoH 服务的 URL 路径，upstream 侧＝上游 DoH 的路径），界面若都叫「DoH 端点」会误导 → 并入 `R2-F1` 的可见口径组。


**C6 安全模式 `apply` 的覆盖面 —— 覆盖 25 类配置表，但「分流域状态 + 四份系统设置」不在内**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| 基线 = `export_init_config()` 序列化后落 `safe-mode/baseline-<id>.toml`，写前先 `parse_and_validate_init_config` 自检 | `start_session` | `landscape-webserver/src/system/safe_mode.rs:233–241` |
| 回滚 = 用基线覆盖 init 文件 + 删 init 锁 + 重启 `ostium.service` | `write_init` → `systemctl restart` | `safe_mode.rs:262–280`、`:343–361` |
| 重启后走的是「无锁即初始化」路径：整库按 init 重建 | `boot_check` 返回 `Some` 表示清空并初始化 | `landscape/src/boot/mod.rs:64–86`（锁文件内自述「清空已有所有配置」） |
| 重建是**截断后重插**，参与的表共 25 张 | `truncate_tables_reverse!` + 逐表 insert | `landscape-database/src/provider.rs:178–192`、表清单 `:240–264` |
| 25 张表恰是 `InitConfig` 的 25 个数组字段：iface / dhcpv4 / wifi / 防火墙规则 / 黑名单 / wan_links / flow_rules / marks / dst_ip / dns 规则 / geo / route_lan / route_wan / 静态 NAT4 / 静态 NAT6 / dns redirect / dns upstream / 已登记设备 / lan_ipv6 / 证书账户 / 证书 / 网关规则 / dns 供应商 / ddns | 两边逐项对应 | 同上 + `landscape-common/src/config/init.rs:35–79` |
| `scope_ownership`、UPnP 租约、抓包会话**不在**这 25 张表里 | 表清单无这三者 | `provider.rs:240–264` |

**结论**：安全模式的基线是「25 类配置对象 + init 里那段系统配置」，回滚后这些对象整表重建为基线快照；**分流域出口状态、UPnP 租约、四份系统设置 JSON（`wan_failover` / `wan_quality` / `management_access` / fail2ban）既不被回滚，也不会被清空**。
**L4 缺口（真实、要修）**：现有文案只说「将写回应用前的配置并重启面板服务」（`i18n/zh/safe_mode.ts:12–14`），没写清覆盖边界；用户会以为「刚在 wan-failover 页改的也会被撤销」或反之。→ 并入 `R2-F1` 文案，加一条「安全模式覆盖清单」。
**C7 改管理面所在口 —— 真互斥，但产品里没有「管理口」这个判据**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| 唯一守卫只拦「应用 TUN 接线」的接口，与管理面可达性无关 | `ensure_iface_wiring_editable` → `iface_is_app_wired` | `landscape-webserver/src/interfaces.rs:26–34` |
| 11 个 `/interfaces` 写入口里 9 个挂了守卫；`create_bridge`(:165)、`create_vlan`(:199) 不挂（新建对象不碰已接线接口，合理） | 逐入口读数 | 同上 `:148、181、215、233、254、305、325、345、380` |
| 三目录 grep **零命中** `management_iface` / `is_management`：后端没有「哪条口在承载管理面」的概念 | 0 结果 | `landscape-webserver/src`、`landscape/src`、`landscape-common/src` |
| 「改区域」确认弹窗只被一个入口使用 | `IfaceChangeZone.vue`（`change_zone_warning_1/2`） | `landscape-webui/src/components/iface/IfaceChangeZone.vue:62–70` |
| 另两个入口直接调 API，无确认 | `setZone()` 直接 `change_zone` | `components/iface/IfaceSettingsForm.vue:136–148`；`components/topology/TopologyDetailPanel.vue:584`（**均已收敛到唯一出口**：`R2-F2`） |

**结论**：把管理面所在口改成 WAN、关掉运行时、或挂到别的桥上，面板会立即不可达；后端没有判据可拦，前端三个入口只有一个给提示。这是本批唯一「互斥必须拦」的真项。
**消解策略**：判据定义在 `docs/design/v0/LANDING.md` §6.65 **判据 13**，本文只记落点、不重复定义。落地（`R2-F2`，2026-12-30）：后端 `prefix_contains` 纯函数 + `change_zone` 在拆 DHCP/清服务**之前**算，命中且 `confirm_lockout=false` → `409 iface.zone_change_would_lockout`；前端唯一写出口 `useZoneChange().submitZoneChange()`，先问只读 `POST /interfaces/zone/preview`，命中才把断线说明摆出来、看过才写 `confirm_lockout=true`。入口覆盖面：区域弹窗、接口设置表单、拓扑连线草稿三个手动入口（`R2-F2`），加上 PPPoE 建链（`R3-F5` 收敛，原先直调由后端兜底，现在也走唯一出口并带「口没划过去」的可见提示）。


**C8 TOTP 与 fail2ban —— 叠加、文案干净；但两步验证的错码也计入封禁**

| 事实 | 读数 | 出处 |
| --- | --- | --- |
| `ostium-auth` jail 匹配任意 `ostium_auth_failed ip=<HOST>` 行，不分失败原因 | `render_ostium_filter()` | `landscape-webserver/src/platform/fail2ban.rs:263–265` |
| 写这条日志的调用点三处：challenge 用户不符、动态码不符、密码不符 | `record_auth_failure(...)` | `landscape-webserver/src/auth/mod.rs:492、514、548` |
| 页面文案没有「开两步验证就不需要 fail2ban」这类误导 | 两步验证卡只讲自身 | `landscape-webui/src/i18n/zh/config/totp.ts:2–33` |

**结论**：两层分别防「猜到密码」与「反复猜」，叠加正确，**不改判定逻辑**。
**真实副作用（L4 要写）**：开了两步验证后，连续输错动态码同样会被 fail2ban 封 IP；一旦被封，面板本身不可达，自救只能走 SSH（`fail2ban-client unban`）。guard 页的解封按钮对被封的人不可用 → 并入 `R2-F1` 文案。
## 4 待修项登记（初版，逐条单项开工）

| 编号 | 事项 | 出处 | 状态 |
| --- | --- | --- | --- |
| R2-a | 写入口全集 + 22 对象清单（本文 §1/§2） | 本段 | 本轮 |
| R2-b1 | C1 WAN 两套模型判定 | §3.1 | 已完成（2026-12-30，判为两个不同对象、叠加） |
| R2-b2 | C2 切换两套语义判定 | §3.1 | 已完成（2026-12-30，判为不同层、可叠加；L4 缺口转 `R2-F1`） |
| R2-b3 | C3–C8 逐条判定 | §3.1 | 已完成（8 条全判：5 条叠加、1 条判死、1 条真互斥转 `R2-F2`、1 条部分覆盖转 `R2-F1`） |
| R2-F1 | 页面可见口径组：① 整机主备与分流域切换互声明「另一套也在跑」；② 两个 `http_endpoint` 改名区分；③ v6 静态 NAT 目标只取后 64 位；④ quality 与 failover 读数不可互比；⑤ 两步验证错码也计入封禁、被封只能 SSH 自救；⑥ 安全模式的覆盖边界（25 类配置表在内，分流域状态与四份系统设置 JSON 不在内） | §3.1 C2/C5/C4/C3/C8 | 已完成代码（2026-12-30，`07b46823`）：六条落点见 §4.1；机侧截图待 220 恢复 |
| R2-F2 | 改区域承载当前会话时不许静默断线：后端按内核地址前缀判「该口是否承载当前请求源」，命中且未确认即 409 `iface.zone_change_would_lockout`；前端收敛成唯一写出口 `useZoneChange()`，先只读预演再确认 | §3.1 C7 | 已完成代码（2026-12-30）：落点见 §4.2；机侧取证待 220 恢复 |
| R2-c | 消解策略落页面可见文案 | L4 判据 | 待验收（2026-12-31）：①–⑥ 已核真在页面上（逐键 zh/en + 消费点）；补第⑦条「断线判据只按当前浏览器源地址判、产品无管理口概念」；闸 `lib/i18n/visibleCopy.test.ts` 30 例进 `frontend-tests`，回放三次红；落点见 §4.3；机侧截图待 220 |

### 4.1 R2-F1 落点（文案 → 页面，行号为 `07b46823` 处）

| # | 口径 | 文案键 | 落点文件:行 | 显示位置 |
| --- | --- | --- | --- | --- |
| ① | 两套出口互不改写 | `wan_failover.enabled_hint` | `i18n/zh/wan_failover/index.ts:28` | /network/wan-failover「自动切换」行下的说明 |
| ①' | 同上（反方向） | `wiring.scope_split_note` | `i18n/zh/wiring/index.ts:14` + `views/status/EgressScopes.vue:689` | /status/egress-scopes「作用域」段头 note |
| ② | 两个 DoH 路径分名 | `config.doh_http_endpoint` →「本机 DoH 请求路径（面板监听）」 | `i18n/zh/config/dns.ts:23` | 设置·DNS 缓存卡 DoH 段 |
| ②' | 同上（上游侧） | `dns.upstream_edit.url` →「上游 DoH 路径」 | `i18n/zh/dns/index.ts:93` | 上游编辑弹窗 URL 字段 |
| ③ | 只取后 64 位 | `firewall.nat_v6_page_lede` | `i18n/zh/firewall/index.ts:97` | /routes/nat-v6 页头 |
| ④ | 两套探测读数不通用 | `wan_failover.probe_host_hint` / `wan_quality.enabled_hint` | `i18n/zh/wan_failover/index.ts:60`、`i18n/zh/wan_quality/index.ts:11` | 两页各自的说明行 |
| ⑤ | 错码计入封禁 | `config.totp_desc` | `i18n/zh/config/totp.ts:4` | 设置·两步验证卡说明 |
| ⑥ | 安全模式覆盖边界 | `safe_mode.safe_mode_rollback_body` | `i18n/zh/safe_mode.ts:14` | 安全模式「立即回滚」确认弹窗 |
| ⑦ | 断线判据只按「当前浏览器源地址」判，产品里没有「管理口」概念 | `interface.zone_change_lockout_basis` | `i18n/zh/interface/index.ts:32` | 改区断线确认弹窗第三段（`lib/network/zoneChange.ts` `askLockout`） |

英文侧同名键同步（`i18n/en/**`，行号同位置）。门禁读数：`--only frontend,frontend-types,frontend-tests` → PASS 19s / 35s / 8s（`GATE_EXIT=0`）。

### 4.3 R2-c 落点（L4「写在页面可见处」→ 补第⑦条 + 机核闸）

**第①–⑥条已核真在页面上**：逐键查 zh/en 双侧定义与非 i18n 消费点，六条各有且只有一个落点，没有「键在、页面没引用」的空文案。核查时踩过一次判据自身的错——第一版按单层 `key:` 正则读 i18n，把嵌套键 `dns.upstream_edit.url` 误判成「zh/en 都缺」，实际是它写在 `upstream_edit: { url: … }` 里；改成按 namespace 子树合并后归零。

**第⑦条是本段补的缺口**：断线判据按「当前这个浏览器的来源地址」与接口内核地址前缀比，产品里三目录 grep `management_iface` 零命中——**没有「管理口」这个概念**。这句话原先只在本文 §3.1 与 `zoneChange.ts` 的注释里，操作员在弹窗上看不到，于是会出现两种误读：从别的网段/另一块网卡访问面板时没弹提示 → 以为「这个口不承载管理面，改了没事」；或者以为 SSH/其他会话不受影响。现在落成弹窗第三段（12px 次要色），读完才置 `confirm_lockout`。

**闸**：`landscape-webui/src/lib/i18n/visibleCopy.test.ts`（30 例，`frontend-tests` 门禁内）。表 10 行 = §4.1 的 ①–⑦（含 ①' ②' ④'），每条三判：
1. zh / en 两侧都有该键且值非空字符串；
2. 两侧 `{占位符}` 集合相同（中文有 `{iface}` 英文没有 → 渲染出花括号或报错）;
3. 表里登记的**唯一**落点文件里真的出现 `"<ns>.<path>"` 字面量。

判据自身会错的地方写进测试头部注释：只认字面量 `t("a.b.c")`（动态拼键会漏判，本仓目前没有）、按小解析器读 TS 不执行（i18n 文件出现函数/三元/spread 值形态时会跳过该键报缺）、落点按路径全等比对（文件搬家时红的是「表过期」而不是「文案丢了」）。

回放三次，均按预期红：删 zh 侧 ⑦ 键 → `zh 侧缺 interface.zone_change_lockout_basis` + 占位符不一致 2 例红；en 侧 `{source}` 改 `{src}` → 占位符 1 例红；`zoneChange.ts` 里改动态拼键（页面不再引用）→ 落点 1 例红；复原 30 绿。


### 4.2 R2-F2 落点（判据 → 出口 → 三个入口）

| 层 | 落点 | 读法 |
| --- | --- | --- |
| 判据原语 | `landscape/src/netlink/address.rs` `prefix_contains(iface_addr, prefix_len, peer)` | v4/v6 各判；`/0` 覆盖全部；v4 口不吃 v6 源、v6 口不吃 v4 源（跨族恒 false）。单测 2 条：`prefix_contains_matches_ipv4_inside_and_outside`、`prefix_contains_matches_ipv6_and_rejects_cross_family` |
| 判据入口 | `landscape-webserver/src/interfaces.rs` `iface_carries_source(iface, source)` | 遍历该口内核地址，任一前缀包含源地址即「承载」；无地址（口没起来）即不承载 |
| 拦截点 | 同文件 `change_zone` | 在 `ensure_iface_wiring_editable` 之后、`ensure_zone_change_allowed` 与拆 DHCP/清服务**之前**；`ConnectInfo<SocketAddr>` 取源地址 |
| 错误 | `landscape-webserver/src/error/mod.rs` `IfaceZoneChangeWouldLockout` | `error_id=iface.zone_change_would_lockout`、409、`args={iface_name, source}`、公开文案「接口 X 正承载当前面板连接（Y），改区会立刻断线」。字段名用 `peer` 不用 `source`（thiserror 把 `source` 当错误链保留字） |
| 预演 | `POST /api/v1/interfaces/zone/preview` → `ZoneChangePreview` | 只读：`{iface_name, zone, current_zone, carries_current_session, source, addresses}`；不改任何状态，前端据此决定要不要弹断线确认 |
| 请求体 | `landscape-common/src/dev/iface.rs` `ChangeZone.confirm_lockout` | `#[serde(default)]`：不传即 false（PPPoE 等直调点天然被拦），传 true 表示操作员已看过说明 |
| 唯一出口 | `landscape-webui/src/lib/network/zoneChange.ts` `useZoneChange()` | `preview()` → `needsLockoutConfirm()` → `askLockout()`（n-dialog 确认）→ `change_zone(zoneChangeBody())`；返回 `false` 表示操作员取消、未发请求 |
| 纯函数 | `landscape-webui/src/lib/network/zoneChangePolicy.ts` | `needsLockoutConfirm` / `zoneChangeBody` / `lockoutSummary`；单独成文件是为了单测不把 naive-ui、axios、pinia 拉进测试进程 |
| 入口①区域弹窗 | `components/iface/IfaceChangeZone.vue` | 打开时预演，承载则在本弹窗内加一条 `type="error"` 的内联说明（这就是「看过说明」的现场），清空第二个确认框 |
| 入口②接口设置 | `components/iface/IfaceSettingsForm.vue` `setZone()` | 走 `submitZoneChange`，取消即不动界面、不弹错误 |
| 入口③拓扑草稿 | `components/topology/TopologyDetailPanel.vue` `op.kind==="zone"` | 同一出口；操作员取消则中止整份接线草稿（不留半份改动），不弹错误 |
| 文案 | `i18n/{zh,en}/interface/index.ts` 四键 | `zone_change_lockout_title` / `_body` / `_continue` / `_inline`；正文写明「改完只能到设备所在网段重连」 |
| 类型绑定 | `landscape-types/src/api/{schemas,interfaces}` | 由 `gen_ts_bindings.sh` 就地重生成：`changeZone.confirm_lockout?`、`zoneChangePreview` 及三条信封 schema、`previewZoneChange()` |

门禁读数：`--only check` PASS 93s；`--only fmt` PASS 5s、`clippy` PASS 94s、`test-webserver` PASS 192s、`scripts` PASS 3s；`--only frontend,frontend-types,frontend-tests` PASS 19s / 36s / 8s；`--only docs` PASS 0s（`GATE_EXIT=0`）。推送前 pre-push 复跑 check 76s / clippy 81s / fmt 2s / test-core 71s / test-apps 0s / test-webserver 190s / frontend 19s / frontend-types 41s / frontend-tests 8s，全绿（`51c49c47`）。

### 4.4 R2-F5 落点（其余网络平面写入 → 同一 commit-confirm 事务）

**接入方式**：`landscape-webserver/src/system/safe_mode.rs` 新增 `NetworkWriteGuard` / `network_write_guard` 中间件，复用 R2-F4 同一组 `begin_network_change` / `arm_network_rollback` / `cancel_network_change`：骨架在写入前留 `InitConfig` 基线并占住会话，handler 2xx 后转 `applied` 并启动独立 systemd 看门狗（60s 未确认写回基线并重启 Ostium），非 2xx 撤会话不重启。`main.rs` 在 `/system`、`/services`、`/dns`、`/firewall`、`/flow`、`/nat`、`/upnp` 域路由上挂中间件，由域前缀拼出完整 API 路径后在盘点表里查 `guard` / `exempt`。

**盘点表（机核，未接入项不得静默）**：`docs/design/audit-2026-12-30-r2/network-write-guard.tsv` 共 69 行 = `guard 50` + `exempt 19`，来源为机器枚举 `scripts/check_network_write_guard.py --list` 扫出的 69 个非 GET 写入口：

| 类别 | 接入 guard | 显式 exempt（理由） |
| --- | --- | --- |
| WAN 链路 / 路由服务 | `/services/wan-links` POST/PUT/DELETE、`/services/wan` PUT/DELETE、`/services/lan` PUT/DELETE、`/services/dhcp_v4` PUT/DELETE、`/services/wifi` PUT/DELETE、`/services/lan_ipv6` PUT/DELETE（13） | `/services/routing/trace/*`、`/services/routing/reset_cache`（只读诊断或运行时缓存）、`/services/lan_devices/{id}/guard`（运行时设备隔离） |
| DNS | `/dns/rules`×3、`/dns/redirects`×4、`/dns/upstreams`×3、`/dns/provider_profiles`×3、`/dns/ddns`×3、`/system/config/edit/dns/{cache,doh}`（16+2） | `/dns/service` 启停与缓存刷新/删除（运行时）、`/dns/provider_profiles/validate`（只读校验）、`/dns/ddns/{id}/{sync,cancel}`（运行时动作） |
| 防火墙 / NAT / UPnP | `/firewall/blacklists`×2、`/nat/static_mappings/v4`×4、`/nat/static_mappings/v6`×4、`/upnp/dmz`×2、`/upnp/mappings/{rule_id}`（13） | `/upnp/config`（`upnp/config.json` 不在 `InitConfig` 基线内） |
| 分流 / 路由规则 | `/flow/rules`×2、`/flow/dst_ip_rules`×4（6） | — |
| 系统 JSON / 管理面 | —（这些写入口不在 `InitConfig` 基线内，接 commit-confirm 也回滚不了，故不假接） | `/system/wan-failover` PUT、`/system/wan-failover/failback`、`/system/wan-quality` PUT、`/system/config/management_access` PUT（`json-baseline-excluded`；management_access 另有源地址锁线守卫）；`/system/wan-failover/probe`、`/system/wan-quality/probe` 只读探测 |

**闸**：`scripts/check_network_write_guard.py`（进 `scripts` 门禁）解析 scoped 源码的全部 `#[utoipa::path]` 非 GET handler，逐条比对 TSV：源码新增未登记写入口 → 红（含 handler 与文件）；TSV 多出或过期行 → 红；TSV 缺 note / mode 非法 / 重复行 → 红。自测含 `compare` 缺登记与过期两条反证。Rust 侧 `system::safe_mode::tests` 新增 3 条：盘点表格式与唯一性、核心写入口 guard / exempt 归类、路径参数按段匹配。

**边界（显式登记，不静默）**：`InitConfig` 不含的系统 JSON（wan_failover / wan_quality / management_access / upnp config）与运行时动作（缓存、探测、服务启停、设备隔离）不接自动回滚；其中 `management_access` 仍走自身源地址锁线 409。要覆盖这些 JSON，需要把安全模式基线从单一 init TOML 扩成「init TOML + JSON 状态快照」，另开批次处理。

### 4.5 R2-F6 落点（守卫恒不命中的根因：IPv4-mapped IPv6 源地址）

**现象**：26.15.0 在 220 上，`POST /interfaces/ens18/status/false` 与 `POST /interfaces/zone`（同区）都被放行并真的切断管理面，三次；R2-F4 看门狗三次把 220 救回（`outcome.rolled_back` / `reason=heartbeat timeout`）。

**根因（真机取证，非推断）**：面板 `8443` 是双栈监听，`ConnectInfo<SocketAddr>` 的 peer 是 `::ffff:10.0.0.50`（IPv4-mapped IPv6）；网口内核地址是 `10.0.0.220/24`（纯 IPv4）。`prefix_contains` 对 `(V6, V4)` 明确返回 `false`，于是 `iface_carries_source` 对任何源地址都判「不承载会话」，守卫与改区预演同时失效。取证走只读端点 `POST /interfaces/zone/preview`：

| 字段 | 现场读数 | 含义 |
| --- | --- | --- |
| `source` | `::ffff:10.0.0.50` | 连接信息是 mapped IPv6，不是 `10.0.0.50` |
| `addresses` | `["10.0.0.220/24","fe80::be24:11ff:fe8d:5b0f/64"]` | 管理口地址族为纯 IPv4（另有 link-local v6） |
| `carries_current_session` | `false` | 判据恒假 → 守卫放行、界面永远提示「不会断线」 |

**修法**：`landscape/src/netlink/address.rs` 新增 `canonical_ip(IpAddr)`（`to_ipv4_mapped()` 有值则转 IPv4，纯 IPv6 原样），`prefix_contains` 先对两侧归一化再比前缀；`landscape/src/lib.rs` 导出。`interfaces.rs` 三处取源地址（`preview_zone_change`、`change_zone`、`change_dev_status`）一律过 `canonical_ip`，`IfaceChangeWouldLockout` 的 `source` 字段也归一化，操作员看到的是 `10.0.0.50` 而不是 `::ffff:10.0.0.50`。`management_access` 早前用私有 `effective_source` 修过同类问题，这次把归一化沉到公共判据，避免第四个调用点再踩。

**盘点盲区补齐**：`interfaces.rs` 从未进入 `check_network_write_guard.py` 的 `SCOPED`，接口域 12 个写入口既不在盘点表里、也不会被闸拦红——这正是 26.15.0「全绿」却漏掉整个接口域的原因。现在：

- `SCOPED` 增加 `("landscape-webserver/src", "interfaces.rs", "/interfaces")`；
- 新增登记口径 `handler`（handler 内逐操作判定并接入 commit-confirm，区别于中间件整段接入；此前只有 `guard` / `exempt`，接口域只能用 `handler` 才说得清）；
- 盘点表 81 行 = `guard 50` + `handler 6` + `exempt 25`，接口域 12 条：`handler 6` = 删桥、删 VLAN、改上级、改区、启停、Wi-Fi 模式；`exempt 6` = 新桥、新 VLAN、首次纳管（`manage_dev` 只在配置库缺项时写入当前状态，不拆地址不动链路）、只读预演 `zone/preview`、开机启用标记、XPS/RPS 队列权重。

**闸与自测**：`--self-test` 增加「handler 登记必须被认作已接入」与「非法 mode 仍红」两条；`python3 scripts/check_network_write_guard.py` 输出 `guard=50 handler=6 exempt=25 合计=81`。

**边界**：`canonical_ip` 只归一并存形态（`::ffff:a.b.c.d`），不改跨族语义——纯 IPv6 源地址与 IPv4 网口依旧不互相命中，宁可漏判不误判（写操作另有看门狗兜底，误判会直接拦掉正常操作）。

## 5 复现步骤模板（220 恢复后按此执行）

1. 读侧：`GET` 该对象的列表接口，记录写前快照（含 `id` / `updated_at`）。
2. 写侧：按矩阵顺序**逐个写入方各写一次**，每次写后立刻 `GET` 回读同一对象。
3. 判定：后写是否让先写的字段变化（覆盖）／两方字段并存（叠加）／第二次写被拒（互斥，记 `error_id`）。
4. 证据：`[status] method path :: body` 逐行输出 + 回读 JSON 片段；真机截图只留本机，不入仓。
