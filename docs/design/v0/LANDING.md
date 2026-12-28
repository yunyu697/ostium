# 落地对齐契约（第三步 → 实现）

本文件回答一个问题：**设计稿怎么落成代码而不走样**。稿是真身：`docs/design/v0/screens.html` + `v0.css`。

## §1 三条已拍板

| # | 事项 | 结论 |
|---|---|---|
| 1 | 视觉基线 | `screens.html`（八屏）为唯一视觉基线；`refocus-2026-12-27.html`、`ostium-ia.html` 降为历史，不再作为形态依据 |
| 2 | chip 尺寸 | 保留 **30**（不并入 32）；理由：筛选条与表头同栏时需有视觉重量差 |
| 3 | 家页粒度 | **一对象一页**（5 个对象各一页）；「对象是谁」由 420 面板承载，家页不再按族合并 |

## §2 变量落地（本批只定义，不接入）

| 文件 | 内容 | 来源 |
|---|---|---|
| `landscape-webui/src/styles/v0-tokens.css` | 14 个色令牌 + 4 档圆角 + 12 档字阶 + 字体栈（`--v0-*`） | `v0.css` 的 `:root` |
| `landscape-webui/src/styles/v0-metrics.css` | 外壳三件套、面板/抽屉宽、控件四档、行高阶梯、图形件尺寸、砖内边距 | `v0.css` + `CONTROLS.md` |

**本批未接入 `main.ts`**：两个文件只定义变量，现有 `base.css` / `hig.css` / `theme/hig.ts` 一行未改，页面外观不变。

桥接顺序（下一批做，一次只动一处）：
1. 值替换：`--m3-rail-expanded: 256px` → `var(--v0-rail-w)`；`--m3-card-radius: 14px` → `var(--v0-r-brick)`；`--ostium-accent: #3568d8` → `var(--v0-acc)`；
2. 行高替换：清单行统一到 `--v0-row-list`，砖内表行统一到 `--v0-row-table`，设置字段行统一到 `--v0-row-field`；
3. 最后才换布局骨架（树 288 + 顶条 68 + 砖墙 grid），因为前两步只改数值、不改结构，出问题可单独回退。

## §3 稿码一致性闸

```
node docs/design/v0/tools/parity.mjs      # 退出码 0 = 全一致，1 = 有不一致
```

覆盖 28 项：14 个颜色 + 14 个关键尺寸（左树宽、树牌高、砖圆角、chip 高、树条目高、次/主按钮高、抽屉宽、面板宽、面板栏头/底栏、砖内表头、微柱区、比例条）。

- 值比对前统一展开 `#fff` → `#ffffff`（同一颜色的不同写法不算偏差）。
- **已证伪**：把 `--v0-rail-w` 临时改成 300px，闸输出「左树宽 288px / 300px 不一致」并退出 1；改回后 28 项全绿。
- 后续扩到测量层：起 dev server 后用 puppeteer 读实际渲染的树宽/行高/圆角/字号档，与稿侧同口径比对（本批只做静态文件比对，因为还没换壳）。

## §4 八屏 → 现有落点（候选，需在换壳批次逐个确认）

| 屏 | 落点（现有文件） | 说明 |
|---|---|---|
| T1 总览 | `views/Overview.vue` | 现有 overview 组件组复用，砖墙按 8 块重排 |
| T2 清单（19 页） | `views/Apps.vue`、`views/DeviceManagement.vue`、`views/EnrolledDevice.vue`、`views/Flow.vue`、`views/Alerts.vue`、`views/Config.vue`、`views/RuleChain.vue` 等 | 共用一套清单行 + 540 挤压式抽屉；这是复用收益最大的一批 |
| T3 对象家页（5 页） | `views/Gateway.vue`、`views/Wiring.vue`、`views/DeviceManagement.vue`（单设备）、`views/Apps.vue`（单应用）、`views/Adguard.vue`/`views/Mosquitto.vue`（单服务） | 读数带 150 + 拓扑/健康 330 + 表砖 + 420 面板 |
| T4 设置表单（4 页） | `views/NetSettings.vue`、`views/WanFailover.vue`、`views/Sqm`（如有）、`views/MdnsReflect`（如有） | 字段行 70；危险区必带影响面 |
| T5 单功能（7 页） | `views/WanQuality.vue`、`views/Speedtest.vue`、`views/PowerHealth.vue`、`views/WireGuard.vue`、`views/Frp.vue`、`views/WakeOnLan.vue`、`views/Capture.vue` | 读数 150 + 三线图 356 + 分段统计 |
| T6 可视化（7 页） | `views/Topology.vue`、`views/Wiring.vue`、`views/FlowDetail.vue` | 项目已带 `@vue-flow/core` + `@dagrejs/dagre`，把稿里的百分比坐标落成固定布局，不用力导向 |
| T7 时序（9 页） | `views/SwitchLog.vue`、`views/Alerts.vue`、`views/Capture.vue`、`views/FlowDetail.vue` | 三泳道 24h 落点图 + 事件行 |
| T8 系统（4 页） | `views/Login.vue`、`views/error/*`、`views/About.vue`、`views/Config.vue` | 不带左树，居中单列 |

## §5 数据可得性核对（2026-12-27 已核，证据：`src/api/*.ts` 与 `openapi.json`）

> 规则：**没有字段的读数不上线，不用示例值充数**。缺的要么补接口，要么在稿上降级为「暂无」。

| 稿上读数 | 结论 | 证据 |
|---|---|---|
| 出口带宽曲线（60 分钟 25 个聚合点） | 有 | `metric.ts` / `iface.ts` |
| CPU/内存环、温度/负载/上次重启 | 有 | `self_monitor.ts`、`sys.ts` |
| 应用 8 格（占用/状态） | 有 | `apps.ts` |
| 分流环（代理/直连/阻断） | 有 | `flow_hits.ts`（`entries[]` 带 kind/hits） |
| 接入设备 Top5 | 有 | `lan_device.ts`（`getLanDeviceTraffic` 带 24h/7d 窗口） |
| 待处理 5 条 | 有 | `systemAlerts.ts` |
| 24h 链路微柱（T2 末列） | **有（前端聚合）** | `ConnectHistoryStatus` 带 `last_report_time` + `ifindex` + `total_ingress/egress_bytes` → 按 ifindex 分桶即得 24 根柱；`get_connect_metric_info` 可取单连接时序。此前判定「无」是错判，已在此更正 |
| **端口转发命中** | **无** | `static_nat_mapping.ts` 只有配置 CRUD（端口/目标/协议/冲突检查），**没有命中计数**；`flow_hits` 按 flow_id 的 rule index 计数，与 NAT 规则不是同一体系 |
| 端口转发表 6 行（端口/目标/状态） | 有（命中列除外） | `static_nat_mapping.ts`、`upnp.ts`、`portal.ts` |
| 拓扑三节点与全图 9 节点 8 连线 | 有 | `wiring.ts`、`systemLldp.ts` |
| **T6 拓扑「线粗＝当前流量」/ 线上 Mbps 读数** | **无** | `systemLinkDiagnostics.ts` 的 `LinkInterface` 只有 `speed_mbps / duplex / operstate / carrier / mtu / crc_errors / stats`（协商速率，不是实时流量）；不拿 `speed_mbps` 冒充流量线 |
| **T6 拓扑图例「最近变化」** | **无** | 无拓扑结构变更历史端点（`link-diagnostics.history` 是逐口采样，不是拓扑变化） |
| **T6 面板「它在做什么 / 摘掉会怎样 / 经过哪些规则」** | **无** | 无应用备份·串流归属、无端口转发指向、无规则命中聚合（`flow_hits` 按 flow 的 rule index 计数，与 NAT 不属同一体系） |
| **T4 受影响组 6 行**（基础设施/个人终端/IoT/远程/容器/访客） | **无** | `LanDeviceView` 字段只有 device_id/display_name/hostname/ipv4/ipv6_addrs/mac/online/iface_name/dhcp_lease/last_active/arp_presence，**没有分组或类别字段** |
| T4 回滚 3 版快照 | 有 | `systemConfigRevision.ts` |
| **T5 分段「最差 2 分钟」** | 有（前端算） | `systemWanQuality.ts` 的 `WanQualitySample` 有 `ts / rtt_max_ms / loss_pct / jitter_ms`，`samples[]` 可取段内极值；后端不直接给结论 |
| T5 最近 12 条记录 | 有 | `systemWanQuality.ts`（样本）+ `systemAlerts.ts`（事件） |
| T7 全天 12 条事件 + 三泳道分级 | 有 | `systemAlerts.ts` |
| **T8 最近 3 次登录** | **无** | `web_access.ts` 只有端口配置；`auth.ts` 只有登录/改密/TOTP，无登录历史 |
| T8 健康检查 6 项 | 有 | `platform.ts` + `components/health_check` |

### §5.1 需要降级或补接口的 4 处（N14 已改稿 1–4，见状态列）

| # | 稿上 | 处置建议 | 理由 |
|---|---|---|---|
| 1 | T3 端口表「24h 命中」微柱 | **已改**：末列改为「占本链路命中 69%」占比条，排序说明写「按累计命中排序 · 自规则生效起」；T2 末列微柱保留（时序有字段） | 微柱表达分布，`flow_hits` 只有累计 `hits`、无 ts |
| 2 | T3「命中」列 + T2 抽屉「7 条转发」命中 | **已改**：表头写「命中（累计）」，抽屉写「累计命中 1240」；后端给 NAT 规则绑 eBPF 计数作为挂账 | NAT 与 flow 两套计数体系，不能互冒 |
| 3 | T4「受影响组」6 行 | **已改**：按接入方式 5 面（有线 21 / 无线 8 / 未识别 5 / 远程 2 / 容器 3），稿上写明「没有设备类别字段，要按语义分需后端补字段」 | 现字段推不出基础设施 / 个人终端 / IoT |
| 4 | T8「最近 3 次登录」 | **已改**：「最近 3 次敏感操作」（来源 `systemAlerts`），并注明没有登录审计表 | `web_access` / `auth` 只有配置与口令 |

**N14 已执行 1–4 的改稿**（`screens.html`）：T3 表头与 6 行、T2 抽屉 4 行、T4 表 6 行→5 面、T8 卡一处；重渲染后 D5 8/8、D7 0 问题。真正要后端补的只剩三条挂账：NAT 命中时序、设备类别字段、登录审计。

## §6 落地批次

| 批次 | 内容 | 出口判据 |
|---|---|---|
| N11（已完成） | 令牌 + 度量常量 + 契约表 + 一致性闸 | `parity.mjs` 28 项全绿且已证伪会红；现有页面外观零变化 |
| N12（已完成） | 接线：`base.css` 的 rail / 强调色改为引用 `--v0-*-live` 开关，`main.ts` 引入两个 v0 css | 开关未开时实测 `--m3-rail-expanded` = 256px、`--ostium-accent` = #3568d8（与原值一致）；`--v0-rail-w` 已为 288px 待切换；parity 仍 28/28 绿 |
| N12b（挂账） | 打开 `--v0-rail-live` / `--v0-accent-live` 真正切值 | 必须与 N14 换壳同批，附真机三档截图（rail +32px 属布局级变更，不许只靠 CSS 比对验收） |
| N13（已完成） | 字段核对：逐项读 `src/api/*.ts` 与 `openapi.json` | §5 15 项全部给出「有 / 无」结论；4 处标为需降级或补接口，见 §5.1 |
| N14（已完成） | 改稿降级 4 处读数（§5.1） | 稿与码两侧读数口径一致；四处都写明来源，无示例值充数 |
| N15（待验收） | 外壳换壳：打开 `--v0-rail-live` / `--v0-accent-live`，顶条 68、树 288、砖圆角 16、顶条按钮 38 | 真机实测四读数 288 / 68 / 38 / #2563eb / 16px，三档 2560·1920·1440 无横溢（dev 站实测；后端未起，画面为退化数据态） |
| N15b（已完成） | 树宽三档断点（B：<1200 图标轨 96 / 1200–1919 用 248 / ≥1920 用稿值 288），由 `--v0-rail-w-live` 承载 | 实测 2560·1920 = 288、1600·1440 = 248、1100 = 96；`--v0-rail-w` 仍是稿值 288，parity 28/28 |
| N16（待开工） | 结构换壳：主区砖墙 grid（`--v0-wall-inset:12` / `--v0-wall-gap:12`）、树条目 44、T2 清单模式 19 页共用行 + 540 挤压抽屉；并收 1440 档树占比（288 = 20% 偏宽，需断点规则） | 三屏（T1/T2/T3）与稿逐项对得上；1440 档树占比规则有明文 |
| N17a（已完成） | T2 清单页第一批：共用行表壳 ListTable（cols/rows/density）+ v0-list.css；NAT v4/v6、UPnP 映射/审计、防火墙接口/规则六张表接入 | 表头 36 / 行高档位实测一致；.pg-sec--list 吃满页；npm run build 通过、parity 28/28 |
| N17b（已完成） | T2 口径收口：行高档位按内容选（line 56 / row100 100 / obj 118）、段高两态（吃满 / .is-fixed）、空态词条补齐 | CONTROLS C13b/C13c/§3-8 已写；两页 2560 实测无横溢、无内滚残留（行数少于表砖容量时砖内留白） |
| N18 | 剩 13 页清单（LanDevices 需先裁 10→7 列、Apps 应用墙、GuestNetwork 网络卡、EgressScopes、WireGuard、Frp、DDNS、证书三页、DNS provider、Docker、Portal、Geo、Alerts） | 每页给出「原形态 → 换表 or 保留卡」的判定与理由，不一刀切 |
| N17+ | 按 T3 → T1 → T5/T7 → T4 → T6 → T8 依次换 | 每批只出一屏一族，与稿一一对应 |

### §6.1 落地实测到的四个坑（N17a/N17b）

1. **清单表不要再套 n-card**：n-card 自带 padding 与边框，把 ListTable（本身是白底 + 1px 线 + 16 圆角）包进去就是砖套砖，表宽从 1600 掉到 1558，四条边各多一道线。清单段一律 pg-sec--list + 段头 + ListTable。
2. **n-spin 是两层壳**：.n-spin-container > .n-spin-content。只给 container 传 flex:1 时 content 仍是 auto，下面 --list 的 flex:1 落不到实处 —— 表现为两段各按内容高，加起来 1460 溢出 1372 被裁。两层都要传高度（v0-list.css 里已按 .fw-page/.up-page 限定，不动全站）。
3. **pg-stats 会被下面吃满的段挤扁**：flex:1 的段多了以后读数条从 44 掉到 36。读数条是定高条，必须 flex:0 0 auto。
4. **空态文案要先查词条存在**：t("firewall.fw_iface_empty") 原先没有这个 key，界面会把 key 原样印出来。凡新加空态，zh/en 两处词条必须同批写。

另有两条界面语义修正（不是排版）：①「不适用」的单元格不再带状态点（绿点配一条破折号自相矛盾）；② 一个规则多个来源必须每条一行，原先多个 
owrap inline 会粘成 203.0.113.0/24198.51.100.7/32，读不出是两个地址。
### §6.2 落地实测到的两个坑（N18a）

1. **改页面之前先核「路由真身」**：`src/views/status/LanDevices.vue`（741 行）在 `src/router/*.ts` 里没有任何引用，是旧版遗留的孤儿文件；`/network/lan-devices` 的真身是 `IpAllocation.vue`（DHCP 与地址）。判定只看 `src/router/*.ts` 的 `component:`，`src/views/` 里有没有同名文件不作数，改错页会白做一轮。
2. **点分掩码不能直接拼进地址列**：DHCP 配置存 `network_mask`（`255.255.255.0`），`serverAddress` 拼成 `10.0.0.1/255.255.255.0`，24 个字符把地址列占满。地址列用 `hostCidr`（只折算前缀、不动主机位，`10.0.0.1/24`）；`cidrText` 是网段语义（会把主机位抹成网段起点），只用于「继承自 br0 的网段」那种文案。
### §6.3 落地实测到的三个坑（N18b）

1. **页面里的网格容器会被 `.pg-page > *` 压回**：`hig.css` 有 `html[data-skin="hig"] .pg-page > * { flex: 0 0 auto }`。把 `wg-grid` / `frp-grid` 从「12 列 grid 但三块都 `span 12`」改成 flex 列时，只写 `.wg-grid { flex: 1 1 auto }` 会被这条压回 auto —— 清单段只长到内容高（2560 实测 414，下面留约 500 空白）。必须写同前缀同特异性：`html[data-skin="hig"] .pg-page > .wg-grid { flex: 1 1 auto; min-height: 0 }`，改后段 883 / 941 吃满页高。这是 `pg-sec--list` 那个坑的第二形态：那一条是「后代规则被 `.pg-sec` 的 grid 压」，这一条是「子项 flex 被 `> *` 压」。
2. **段头动作不要用主按钮**：CONTROLS C3 是每页 ≤1 主色。WireGuard 段头「新增对端」和卡底「保存配置」同为 `type="primary"`；Frp 更重 —— 更新按钮在 `hasUpdate && notify` 时升 primary，同屏出现 3 个主色（更新 + 启停 + 保存）。改法：段头轻动作一律 `.list-act` 文字链（新增对端 / 新增代理），更新按钮固定为次按钮，主色只留给「配置保存」与「服务启停」各一个。
3. **文字链要单独写禁用态**：`.list-act` 常态是主色蓝，只加 `disabled` 属性不改颜色 —— WireGuard 里 `exportable=false` 的行「配置」仍像可点。补 `.list-act:disabled { color: var(--v0-faint); cursor: not-allowed }`，实测 `rgb(152,161,173)` + `not-allowed`；行内动作该灰的必须灰，否则等于骗人点。

### §6.4 落地实测到的五个坑（N18c）

1. **读数条子项不能写死父高度**：`.pg-stats` 是 `height:44px` + `box-sizing:border-box` + 1px 边框，内容区只有 42；子项 `.pg-stat` 却写死 `height:44px`，探针直接报 `overflow ['pg-stats', 44, 42]`（每页都有，一直没被注意）。改法：子项 `align-self: stretch`，让高度由父给，改后 `overflow 0`。
2. **段头高度曾是两态**：带搜索框的段头内容高 28（`size="small"` 输入），纯文字段头 36，同一页里两条带高不一致，也和 44 读数条对不上。统一 `html[data-skin="hig"] .pg-page .pg-sec--list > .pg-sec__head { min-height: 44px; align-items: center }`，实测段头 44。**写这条规则时踩了老坑**：PowerShell here-string 里把 `"hig"` 写成 `\"hig\"`，CSS 里成了无效选择器被整条丢弃，探针显示 `minHeight: auto` 但 `matches()` 为 true —— 选择器命中不代表规则生效，改完必须读 computed 值。
3. **n-input 在 flex 段头里会被压窄**：`.pg-search` 给了 `width:220px`，但段头是 flex 行、输入默认 `flex-shrink:1`，实测被压到约 130。要写 `flex: 0 0 220px` 锁住。
4. **页面 `refresh()` 里搭车的接口漏 mock 会伪装成「没有数据」**：`DdnsJobs` 的 `refresh()` 用 `Promise.all` 一次取 jobs / 状态 / 服务商 / WAN 链路 / PD 前缀（`/api/v1/services/ipv6pd/infos`）/ 任务。取证脚本只 mock 了前五个，PD 前缀打到真后端失败 → 整个 `Promise.all` 进 catch → `items=[]` + `load_error`，页面看起来是「空态 0 行」。查因路径：先打印页面实际发出的 `/api` 请求清单，再对每个请求补 mock，别先怀疑组件。
5. **空态文案的 i18n key 必须先查存在**：`ListTable` 的 `empty-hint` 传了 `ddns.job_empty_hint`，而 zh/en 里只有 `job_empty`，界面把 key 原样印在空态里（§7-6 的老坑换了入口）。

### §6.5 落地实测到的四个坑（N18d）

1. **换表时连 `onMounted(refresh)` 一起被切掉**：`DnsProviderProfiles` 三页替换后页面永远停在「正在加载…」，探针 `diag-prov.mjs` 打出 `rows:0` 且**一条 `/api/v1/dns/provider_profiles` 都没发出**（只有 console 502）。同一刀还把 `]);</script>` 粘成一行。判据：换表后先看请求有没有发，再看数据形状，别先怀疑组件。
2. **高度链断在 `n-spin` 的两层中转**：`pg-flex-fill` 只写了 `flex:1`，探针打祖先链是 `pg-page 1372 → n-spin-container 861(flex) → n-spin-content 266(block) → n-flex 266 → 段 206 → 表 150`。修法两处：`.pg-flex-fill` 自己补 `display:flex; flex-direction:column`；再补 `html[data-skin="hig"] .pg-page .pg-flex-fill .n-spin-content { display:flex; flex-direction:column; flex:1 1 auto; min-height:0 }`。复探 `861/861/861 → 段 801 → 表 745`。
3. **清单段 `is-fixed` 后 1440 档仍会被中转层压缩**：`Docker` 四块（宿主席 / 读数条 / 容器清单 / Compose）里清单段吃满时 Compose 被推出首屏；改 `is-fixed` 后 2560 正常，但 1440 的 `n-spin-container` 只剩 321，9 行表溢出压到下方 Compose 卡上（看图像浮层）。修法：页面根加 `pg-docker`，`html[data-skin="hig"] .pg-page.pg-docker .pg-flex-fill { flex: 0 0 auto }`，四块按内容高排、页面整体滚（1440 内容 1149 / 视口 832）。见 C13f。
4. **`PublicPort: null` 会原样印到端口列**：`dockerPortText` 只判 `undefined`，未发布映射回 `null` 时界面出 `0.0.0.0:null → 5432/tcp`。改为 `undefined || null` 都跳过，并补单测锁住；口径写进 §3-11。
### §6.6 落地实测到的四个坑（N19）

1. **抽屉拉满表高，下半截是纯白**：第一版 `.list-drawer` 与列表同高（`align-items:stretch` 的默认结果），证书页内容只 400 却撑到 1136，读起来像「还没填完的栏」。改成 `align-self: flex-start; max-height: 100%`，抽屉取内容高、顶对齐表头（实测 571）。
2. **段标题比键列右缩一格**：`.list-drawer__body` 已有 `padding: 2px 16px 8px`，段标题再写 `padding: 0 16px` 就多缩一格，与下面的行名不对齐；同病的还有寿命条的 `margin: 4px 16px`。两处都改成 0（寿命条 `4px 0 10px`），并给 `Math.max(pct, 1.5)` 保最小可见宽度——过期时 `pct=0` 只剩一条灰底，看不出这是根条。
3. **1440 档抽屉 360 把 6 列域名挤成两行**：抽屉在时表只剩 780，「ostium.example」被截成「ostium.examp-」加 `+2` 掉第二行。选中态由 `list_cols` 收起「签发 / 到期」两列（抽屉里已有同样的读数），既让域名完整，也避免列表与抽屉重复报同一读数（见 C23⑥）。
4. **段标题与段内行名撞车**：服务商页出现「服务商」段标题紧接「服务商」行名、「凭据」段标题紧接「凭据」行名，同一块里两行一模一样的小标题。把段标题统一收进 `common.sec_*`（标识 / 有效期 / 续期 / 配置 / 凭据 / 运行），行名留业务域；撞车处删段标题、由分隔线承担分组（见 §3-12）。

### §6.7 落地实测到的六个坑（N20）

1. **列表解包不是 `data`**：`get_portal_apps()` 读的是 `body.apps ?? body.data.apps`，取证 mock 按别页习惯包 `{ data: [...] }` → 页面静默成 0 行空态，chip 计数全是 0、选中/抽屉都无从触发。取证前先读该页 `api/*.ts` 的解包路径，别按"别的页都这样"套。
2. **`align` 在 spread 数组里被推断成 `string`**：`computed<ListColumn[]>(() => [ { … }, ...(cond ? [] : [{ align: "right" }]) ])` 报 TS2769（`string` 不可赋给 `"left" | "right"`），写 `as const` 才收住。
3. **store 只 import 没实例化**：`useFrontEndStore` 引进来忘了 `const frontEndStore = useFrontEndStore()`，模板里用 `frontEndStore.MASK_INFO` 时报 TS2304，静态检查能拦住但要记得跑 `vue-tsc`。
4. **列轨道没有 `column-gap`**：右对齐的端口 `3000` 直贴状态色点，读成 `3000●`，表头读成「端口状态」；两页各自 `:deep(.list-head)/(.list-row)` 加 12px 才对。列宽要在加 gap 后重算。（N21 起 12px 已提到 `v0-list.css` 基础层，页面不必再声明，见 §3-15）
5. **名字与副行同行会溢出**：Portal 应用名 + id 同一行，1440 档名字列只剩 119px，id 挤进说明列；改列内两行（名一行、副行一行、副行省略）。DNS 上游同病变了形态：主名用 `remark` 兜底时副行又印同一句，「临时测试上游」出现两遍 —— 副行只在 `name` 存在时渲染。
6. **不收列就会崩到 74px 列宽**：1440 未选中态 6/7 列实测每列只剩 74px 级，名字「AdGuard…」、chip 串被裁半截贴到下一列。按 `window.innerWidth < 1520` 收掉「抽屉里有全量」的列（方式 / 端口 / 绑定），宽档只收选中态那几列（见 §3-14）。
### §6.8 落地实测到的三个坑（N21）

1. **表在 flex 行容器里没有宽**：`ListTable` 自身只是 `display:flex` 的块，页里放进 `.pg-list-body`（`display:flex` 的行容器）后按 `max-content` 收窄——2560 档实测表只有 735 宽、右侧 865 一片白，1440 也一起窄。基础层补 `.pg-list-body > .list-table { min-width: 0; flex: 1 1 auto }`：独占拿满 1600，与 420 抽屉并排拿剩余 1168。
2. **组网类应用不该报监听端口**：`lede` 只按 `phase` 分岔，`tailscale`/`zerotier` 运行中就落到「状态接口没报监听地址」——把「本来就没有的东西」当成异常念给用户（§3-11 同一毛病的另一面）。按 `kind` 先分岔到 `lede_running_mesh`。
3. **here-string 插入 i18n 会粘行**：`@'…'@` 的最后一行不带换行，直接拼进去会把下一行（`cap_proxy: "代理",`）粘到插入块末行，键值合行后编译期不报、运行时缺 key。插入后必须用 `(?m)^(\s+键: .*?,)\s+(\S.*)$` 一类正则拆行复核。

### §6.9 落地实测到的三个坑（N22）

1. **状态值没登进 tone 映射，页头最重的那枚 chip 落成灰**：`stateTone` 只登记了 normal / standby_active / flapping / both_down / manual_hold，`degraded`（主出口在、备位缺）落到 default 灰，页头第一眼读成「没事」——§3-4 说颜色只承担状态，映射缺一档就等于丢一档状态。做法：状态枚举每增一个值先给档位，未登记的显式走 `unknown`，不靠 default 兜。
2. **`n-card` 的 header 压不到 44 段头档**：五张卡改四段时先按原壳改，header 实测 60（组件内 padding + 32 行高），与清单页 44 段头同页并存就是两种段头高度；换自绘 `pg-sec--panel` 后四段头实测均 44。结论：家页分区块不用 `n-card` 承载。
3. **分段化会把页高抬起来，这是形态代价不是回归**：同页改前 1837 / 改后 2119（+282），来源是每段一条 44 段头 + 12 gap + 面板 16 padding 取代原来的 60 卡头；段数越多页越长。T3 的验收按「首屏能看到现状 + 路径、远端段一键可达」判，不按总页高判。

### §6.10 落地实测到的三个坑（N23）

1. **naive 中号按钮装不下五个中文字**：`.n-button` 中号是 32 高 / 13px / 左右 14，五字「保存并生效」实测宽 93、字区只有 65px（5×13），截图里看着像叠字。页头动作按稿 `.btn` 档改成 38 高 / 圆角 9 / 13.5px / 左右 16 + 字距 0.5，重拍宽 102。四字以上的按钮先量字区再定 padding，别信"内容自适应"。

2. **多选下拉固定 40 会把第二行标签裁掉**：`n-select` 多选（备用链路两条 tag）在 40 高里换行后第二枚 tag 只剩上半截、框线贴住文字。`.form-row.is-multi` 给 `height:auto; min-height:40; padding:4px 0`，行高仍按 70 起、内容多时长高（实测 60）。

3. **设置页的说明不能单行硬省略**：两列时每列 (1600−32−24)/2 = 772，标签 120 + 控件 300 + gap 22 之后说明只剩 330，最长一条 329 正好贴边；1440 档更窄，八条说明同时被裁（「0 表示关闭」这类限定语正是被裁掉的那半句）。做法两条一起：说明改两行（`-webkit-line-clamp: 2`，行 70 装得下 32），落一列的门限按**说明长度**定在 1520（不是版面档位一刀切）。

### §6.11 取证链踩到的两个坑（N24）

1. **别用 `includes("/api/")` 判接口**：Vite 开发态会把 `src/api/index.ts` 当源码模块请求（URL 形如 `/src/api/index.ts`），含 `/api/` 字样；拦截器把它当接口 respond JSON，模块加载失败整页崩、所有请求跟着断。判据要用 `url.startsWith("https://localhost:5173/api/")`，把源码请求与接口请求分开。
2. **列表接口的 mock 要给 `{ data: [...] }` 而不是裸数组**：axios 拦截器按 `res.data.data` 解包，裸数组解出来是 `undefined`，页面第一行 `redirect_rules.filter` 直接 TypeError（`Cannot read properties of undefined (reading 'filter')`），表现为「正在加载…」永不结束——看着像接口没 mock 上，其实是解包层级错了。对象接口同理：要么 `{ data: {...} }`，要么与后端裸对象形态一致，两者不能混。

### §6.12 落地实测到的三个坑（N25）

1. **`hig.css` 的 `html[data-skin="hig"]` 前缀会压过页内普通选择器**：`.cfg-page .n-card-header { min-height:44px }` 写在页内也压不动组件的 60/48 卡头——页内覆盖 naive 组件属性一律带 `!important`（`n-card` 的 padding/border/background/box-shadow 同理，实测 `ncardBorder 0px`、`ncardBg rgba(0,0,0,0)` 只有加 `!important` 才成立）。
2. **naive `n-card-header` 不保证 `__extra` 靠右**：只把 `__main` 设为 `flex:1` 时保存键夹在段头中间，实测距段头右缘 300+（数据组「保存局域网主机名配置」落在 944、段头右缘 1102 之外的相对位置看起来像居中）。段头右缘动作必须显式 `__extra { margin-left:auto }`，判据取 `gapRight = headRight - extraRight` 必须为 0。
3. **中文标签折行由 `__text` 决定，容器 `nowrap` 挡不住**：`.n-form-item-label` 设了 `white-space:nowrap` 后「AdGuard Home 过滤」仍在 120 列里折成两行（内层 `.n-form-item-label__text` 自己带 `white-space`）。两条选择器一起 nowrap，列宽用 `minmax(120px, max-content)` 让超长标签自己伸（实测「启用局域网主机名解析」伸到 137 仍单行）。另：`overflow` 探针在 naive 页面会稳定报 6 条 `n-input__suffix` / `n-button--default-type`，那是绝对定位后缀与按钮内容区，不属真实横溢。

### §6.13 落地实测到的四个坑（N26）

1. **`hig.css` 的页级 `> *` 规则会把页内单类容器压成 `flex:0 0 auto`**：`html[data-skin="hig"] .pg-page > * { flex: 0 0 auto }`（0,2,1）压过 scoped 单类 `.netset-body[data-v]`（0,2,0）。症状是整页高度分配全乱而 build/控制台都没有任何提示：`.netset-detail` 用 `flex:1` 却没 `min-height:0` 时段高 1802 撑破右栏；`.netset-body` 加 `max-height:100%`/`height:100%` 全无效。用 puppeteer 读 computed `flex` 才看到它实际是 `0 0 auto`。修法：页内覆盖写成 `.netset-page > .netset-body`（带 `[data-v]` 后 0,4,0），窄档回落也要用同一前缀重写 `flex`，否则基础规则的 `flex: 1 1 0` 仍在生效。
2. **三段都参与纵向分高，会把清单压成 0 高并把两个段头叠成一行**：2560 清单段只剩 169（只露 1 行）、1440 清单段 0 高。这不是调参能救的，是骨架错——改成左右分栏（主栏清单 + 常驻操作区，右栏选中表单）。
3. **清单段 `flex` 三档只有 `0 1 auto` 两头都对**：`1 1 auto` 时筛到 3 行也占满整列、下方留白 400+；`0 0 auto` 时 12 行内容高把 SQM 顶出主栏滚动区、一屏看不到。`0 1 auto` + `min-height:0` 才能既按内容高、又在行多时段内滚。
4. **旧组件按视口做响应式，进窄栏后不生效**：`IfaceSettingsForm` 的 `@media (max-width:1100px)` 在 620 右栏里不会触发（视口仍 2560），两列照旧并排、事实块与控件错位，`InterfaceServices` 的 `.service-label` 直接横向溢出。改成 `container-type: inline-size` + `@container (max-width:980px/720px)`；组件内沿用 `--hig-*` 时在根上一次性把令牌别名到 `--v0-*`，变量会继承进子组件（地址卡一并换色），比逐处改色更稳。另：段头那枚孤立的 `WAN` 角色标签（`.ifsec-role`，`margin-left:auto` 顶到右缘）与页头 chip、清单「归属」列三重重复，删。

### §6.14 落地实测到的四个坑（N27）

1. **`useAttrs()` 判不到 `defineEmits` 声明过的事件监听器**：`ListTable` 用 `typeof attrs.onSelect === "function"` 判「这页接没接 `@select`」，但 `select` 已在 `defineEmits` 里声明，Vue 3 会把已声明事件的监听器从 `$attrs` 里摘掉 —— `onSelect` 永远是 `undefined`，`clickable` 恒 false、整表挂 `is-static`，点行完全没反应。症状极安静：光标不变成手型、行有点击却什么都不发生，build 与控制台零提示，`/net-settings`「点一行看设置」这个核心交互实际是死的。改读 `getCurrentInstance().vnode.props.onSelect`（模板原始传入的监听器不受 emits 声明影响）。判据本身没错（§3-13「没有抽屉就没有选中对象」），错在判据读错了来源。

2. **窄容器里说明不是「少显示一点」，是把控件挤瘦**：`form-hint`（`flex:1 1 auto`）与 `form-ctl`（`flex:0 1 300`）同行时按比例同缩，586 宽实测归属下拉 186、三个开关行 275 / 210 / 300。改容器查询让说明换行 + 控件锁 300；说明宽必须 `calc(100% - 131px)`（写 `100%` + `margin-left:131px` 实测横向溢出到 717）；跨组件（`IfaceAddressCard`）要 `:deep()`，否则父组件的 scoped 选择器匹配不到子组件字段行。

3. **段壳内再套 `h4` 就是第三层段头**：`pg-sec--panel` 段头 44 → `section.ifsec` 的 13px `h4` → 字段行，同卡里三档标题高度，读者只认最上面那层。段内分组改用 32 组标题行，视觉从属靠字号与颜色（12px 600 `--v0-mut`），不靠再画一条标题。

4. **`.mono` 类全站没有定义**：组件里 `<b class="mono">` 只是挂着名字，没有 `font-family` 规则，MAC / 接口名与普通正文同字形。新增 `.form-val.is-mono` 显式给等宽栈，别再假设旧类名有实现——接手旧组件时先 Grep 类名有没有定义处。

### §6.15 落地实测到的四个坑（N28）

1. **窄档不是「九列挤一挤」，是名称先死**：同一张九列表现状表，2560 档名称 304 / 地址 380 都富余，1440 档把 1600→1152 的差额按 fr 摊下去，名称只剩 105、地址 131，`192.168.1.1` 刚好塞满、"留空按系统路由" 贴边。这在截图里看着"还行"，因为它只是没到截断那一刻。按 `§3-14` 收列：`<1520` 收掉「接口」「抖动」两列（接口在配置段逐行都写、抖动是三个读数里最次要的），名称/地址回到 212 / 264。收列判据要落到 DOM 列数上（1440 实测 7 列），不能只看"没有截断"。

2. **自绘空态一定长成第三条空态度量**：页面里自写 `.wq-empty`（两行灰字、横排）与 `ListTable` 的三段式空态（`OverviewEmpty`：点 + 标题 + 为什么空 + 出口）并排出现时，同页会有两种空态字号、两种对齐；而且自绘的那版拿不到"为什么空"。三处（现状 / 配置 / 记录）统一改 `empty-title/hint`，记录段的空态文案要分现场：「一个目标都没有」指到配置段去加，「目标在但没采到」说等一轮探测 —— 同一句糊两种现场，第一现场的人会去找一个不存在的"样本"。

3. **单位写在两处就有一处是废话**：读数条键写「探测间隔（秒）」、值写「30 s」、输入框后缀又挂一个 `s`，同一屏三处标单位。取值口径：读数条键带单位、值只留数字；输入框若键已带单位就撤掉后缀。

4. **拆列之后旧键的文案不会自己跟着改**：目标编辑表原是一列「启用 / 操作」（开关 + 删放在同一格），拆成开关列 + 操作列后，表头读成「启用 / 启用 / 操作」——两层「启用」并排。这类"列拆了、词条没拆"的残留在 build 与类型检查里完全看不见，只能靠截图或探针读表头文本（`nowHeadLabels`）发现。

### §6.16 落地实测到的四坑（N29）

1. **`n-input-number` 只在 blur / 回车才提交，用户改完直接点保存会被吞值**：采集间隔从 60 改成 7 后点「保存配置」，页头保存线一直停在「无未保存改动」、保存按钮保持禁用，界面看上去像按钮失灵；实测输入框已显示 7，draft 还是 60。数值字段统一换 `n-input` + 单位后缀 + 数字解析（输入即计数），与同族页字段行同形。

2. **form-ctl 的 flex:0 1 300 会按说明长度缩**：磁盘设备那行的说明是长句（虚拟磁盘 / USB 桥不报 SMART 时显示原因），控件实测收到 281，同一段里出现 300 与 281 两种控件宽；宽栏里没有窄容器那套抗缩规则，等于同一页两套宽度。页内锁 flex:0 0 300。

3. **段标题与段内动作链同名 = 同一句话说两遍**：段头读成「立即采样 立即采样」（标题「立即采样」+ 右缘文字链「立即采样」），与 N28 拆列后表头「启用 / 启用」同源。段标题写动作类别、链写具体动作（「手动采样」/「现在采一次」）。

4. **原始状态串挂进「告警原因」列，正常被读成告警**：UPS status_text 是 OL CHRG（在线·充电中），列名却是「告警原因」，读者第一眼把它当成告警项。告警列只装命中阈值的原因（电池供电中 / 电量低于阈值），未命中写「未命中阈值」，原始串与负载、电压一起进「附加」列。同类：段头计数 chip 印全量事件数（切到磁盘后印 6、列表只列 2），计数要跟本段实际条数走；空态说明的方位词也要跟着段顺序写（配置段在上方时不能写「在下方配置段」）。

### §6.17 落地实测到的五坑（N30）

1. **列定义写 `width` 不报错，列宽整条不生效**：`ListColumn` 的轨道字段是 `w`，页里写 `width: "132px"` 时 vue-tsc 与 build 全绿，六列却静默退化成 `minmax(0,1fr)`、每列 176px。判据不能只看截图"像不像表"，要在探针里回读表头 `gridTemplateColumns`（改前 `176.328px × 6`，改后 `332 / 199 / 244 / 288 / 221 / 221`）。

2. **`@select` 抛的是行 key，不是行对象**：`ListTable` 内部 `emit("select", keyOf(row, i))`，页面按 `row.id` 落对象会拿到 `undefined`，点第 2 行后下游段仍写「先点一行」——看着像点击没反应。同类还有 `row-key` 必须给函数（传字符串直接 TS2322）。

3. **短字段表的末列不要给弹性**：末列 `minmax(0,1fr)` 在 1600 宽的段里吃掉 946px，前五列挤在左侧 1100 内，表头像被切断。三条对象字段都短时按内容长度分比例，两档（1600 / 1152）都铺匀。

4. **表内空态在非概览页退化成看不见的裸文字**：`OverviewEmpty` 的三段式布局只写在 `.pg-page.pg-overview` 作用域里，别的页把 `empty-title/hint` 交给 `ListTable` 后，DOM 里空态块有 157 高、文字却落在视口外（实测标题 `y=1442`、视口 1440），看起来是"空态没做"。页侧要给 `.list-empty` 补最小样式或自绘空态再交。

5. **快照回填与版本缓存两处「静默丢状态」**：`applySnapshot` 先换 `snapshot` 再比 `changed_count`，脏态被新配置抹平后把旧 form 写回界面（改了半天的输入被刷新吞掉）——先判脏再换快照；更新缓存放 `sessionStorage`，刷新或换标签即丢，`autoCheck` 在 6h 内查不到缓存直接 return，于是「有新版本」只在首次访问出现一次，改 `localStorage`。另配套一条：未接入现场（未安装）的读数不许印 `config` 里的「应为」值（三条开关皆 true 会印成「在用防护面 3/3」「当前封禁 0」），按 `installed` 落 `0/N` 与「—」。

### §6.18 落地补记：四段重写丢掉的那个动作（N30 补，`/guard`）

1. **动作比字段更容易在重排里消失，而且不留痕**：`/guard` 按 §3-22 重排后，网格、读数条、对象表、审计四段全部对得上稿，但原页的「卸载」没有任何挂载点——`confirmUninstall()` 还留在 script 里，模板里却找不到一处 `@click` 指向它，页面无报错、无空按钮、无残链，只有把原模板与新模板的 `@click` 清单一对才看见。判据：动手前抄下原模板全部 `@click` 绑定（本页 11 个），重写后逐个认领，找不到挂载点的当轮就判去留并写进读数。

2. **破坏性动作落 C 段末行，恢复性动作不上红**：卸载收进动作区末行（左写后果与保留物、右 `.list-act.is-danger`），未安装整行不出现；同屏只留一处红——「解封」是把 IP 从黑名单放出，能撤回，就不该和「卸载」共用 danger 色。实测该行 40 高、上缘 1px 分隔，`/guard` C 段 161 → 209，2560 页内容仍 ≤1372、1440 内容仍 ≤832（两档都不出滚动）。

### §6.19 落地补记：四段重写的第二次丢动作与两条解析坑（N31，`/mosquitto`）

1. **入口类动作会在重排里静默消失，门禁与截图都看不见**：`/mosquitto` 重写成四段后，配置段、账号表、事件表、危险区全对，但页头的「检查更新 / 有新版本」入口没了——`openUpdatePanel` 只剩未安装态的「安装 Mosquitto」能拨到，已安装用户点不到任何版本入口；`npm run build` 绿、两档截图也全绿，因为少一个按钮既不是类型错误也不撑坏布局。判据：重写后按原模板 `@click` 清单再核一遍，并把**入口类（打开弹窗 / 打开面板 / 跳转）单独成列**（CONTROLS §3-25(d)）。本页最终页头＝保存线 → 停止 → 检查更新（有新版时印 `有新版本 2.0.x`）→ 刷新。

2. **动作挂错段头会被读成另一件事**：把服务的「启动 / 停止」放进「客户端账号」段头右缘，视觉上等于「停账号服务」，而它其实是对象级开关。段头只放本段动作（账号数 chip、查看完整日志），对象级开关回页头与保存线并列。

3. **文本流解析的两个实测坑**：`journalctl -o cat` 的 mosquitto 行首是 `epoch秒: 正文`，`Client 10.0.0.99:51234 disconnected, not authorised.` 同时命中「已断开」与「认证失败」——先判泛匹配会把被拒的连接读成正常掉线，特异性高的词必须排在前面；`Client ha-bridge, disconnecting.` 用 `\S+` 取对象名会把逗号带进账号列（实测印成 `ha-bridge,`），取值后统一剥尾标点。另：弹窗「指定版本」输入框的 placeholder 不许印 `latest`，否则看起来像已填好、点「安装指定版本」却弹「请先填写版本号」。三条都进了台账：DT-2662 / DT-2660 / DT-2661。

### §6.20 落地补记：没有写接口的页怎么不降格，以及探针按动词匹配的空取证（N32，`/adguard`）

1. **没有配置写接口时，B 段照排字段行但全部只读**：`/adguard` 后端只有 `get_adguard / releases / install / start / stop / uninstall / logs` 七个路由，没有任何配置写接口；B 段既没缩成一行文字也没省掉——按字段行（70 / 标签 120）排「DNS 端口 / 面板端口 / 过滤上游 / 配置文件 / 程序路径」五项，值走 `.form-val.is-mono`，段头 note 明写只读并给出口（「要改端口或上游，到面板里改，或在重装时指定上游」）。C 段管理员入口同样只读（面板地址 + 用户名 + 密码来源说明），危险区照 §3-25(b) 收段末一行。唯一主色给「打开 AdGuard」（经应用门户单点登录；服务未跑时只提示不跳），本页没有保存线。

2. **只读值段单列，且规则必须落在公共层**：沿用 T4 的两列 `form-grid` 时，B 段 5 条奇数条留半行空槽、C 段「用户名」的标签到值实测隔 536px；改单列后一行一条，2560（1600 宽）与 1440（1152 宽）两档都读得顺。写在页内 scoped 里不生效——`html[data-skin="hig"] .pg-page .form-grid`（0,3,1）压过 `.ad-run .form-grid[data-v-x]`（0,3,0），类加了轨道实测仍是 `771px 771px`；规则落 `v0-form.css` 的 `.form-grid.is-single`（CONTROLS §3-27(b)）。

3. **未安装态：读数、只读值、危险区一起退**：`installed=false` 时读数条落「未安装 / — / — / —」，B/C 段全部值落「—」，危险区整行不出现，B 段 note 换成「还没安装，装完才有这些值」，D 段空态写「还没安装 / 装完成后运行起来才有事件」并把「安装 AdGuard Home」主色留在页头——位置都留着，但不印假读数。

4. **探针按会被 i18n 替换的动词匹配按钮，得到的是全绿的空取证**：页头按钮文案在 `hasUpdate` 时从「检查更新」变成「有新版本 v0.107.74」，探针按「更新」找 `.ad-head .n-button` 找不到、`btn?.click()` 静默不点，弹窗那一张拍成静态页却一路报「已取证」。判据：探针按**当前态真实文案或结构位置**取按钮（本页取 `.ad-head .n-button` 第 3 枚），截图前回读一次「弹窗是否出现 + 行数 / 宽度」，不接受只看图。

### §6.21 落地补记：没有记录流的页是四段，以及读数条第二行写不出来（N33，`/network/ipv6-pd`）

1. **没有事件端点就不立记录段**：本页后端只有 `/ipv6pd/prefix-status` 与 `/ipv6pd/infos` 两个只读路由，全站没有历史或事件流，D 段无源可依。落成 A 读数（上游 PD / 全局地址 / LAN IPv6 / IPv6 路由 WAN·LAN）、A2 接口 IPv6 状态表（8 台 × 56 高）、A3 上游前缀委派表（2 条 × 56 高）、B 本机 LAN 下发只读字段行（5 条 × 70 高）、C 改在哪（代价句 + 两个出口）五段，不补「暂无操作」空壳（CONTROLS §3-28(a)）。

2. **读数条的脚注在这类页上恒被隐藏，分母改走单位位**：`html[data-skin="hig"] .pg-page .pg-stats > .pg-stat .f` 是 `display:none`，四条脚注在 DOM 里、屏幕上一行没有（探针 `statsFoot` 全空、`statsValues` 只有主值）；把「3 / 8 接口」的分母放进 `.v` 内的 `.u`，两档实测 44 高的条里装得下，`2 / 3` 用默认 700 数字样式（§3-28(b)）。

3. **同一行不许把同一句话说两遍**：`veth-hit1` 副行「测试口」与来源列「测试口」重复、`eth2` 明明零地址却印「链路本地」、PD 表无链路名时列值与副行都印 `eth0`——三处按 §3-28(c)(d) 收掉（来源列给 `—`、新增 `source_none`「无地址」、副行只在 `label !== key` 时出现）。

4. **一屏装不下就如实给滚动读数，不撑窗口**：2560 档内容高 1549 / 视口 1372（需滚 177），1440 档 1549 / 832（需滚 717）；滚动容器是 `n-scrollbar-container`（不是 `.pg-body`），`mouse.wheel` 对它不生效、`scrollTop` 恒 0 会把「滚底图」拍成顶图——改为直接置容器 `scrollTop` 并回读 `room`，两张底部图才真正落在 C 段。
### §6.22 落地补记：薄壳表要逐列给 slot，以及遮住笔尖的三种外壳行为（N34，`/network/wifi-guest-ap`）

1. **`ListTable` 没有默认渲染，列里不给 slot 就是空槽**：定义四列、只写 `#cell-mac`，另三列的单元格什么都不渲染——表头四列齐、行高 56 齐，肉眼像「表格没读到数据」，行内文本回读只有 MAC 一段；四列补齐后才读成「MAC · 信号 · 接收 · 发送」完整三段（`f2:11:4a:9c:20:07 -47 dBm 1.8 MB 90.0 MB`）。列定义写几列就给几个 slot，落地后按行内文本回读核对；列轨按内容分比例 `0.9fr / 0.8fr / 1fr / 0.9fr`（2560 实测 382 / 339.5 / 424.5 / 382，1440 实测 270 / 240 / 300 / 270），末列不给弹性（§3-24(c) 同口径，CONTROLS §3-29(a)）。

2. **危险确认框的正键默认是主色蓝**：`dialog.warning` 的 `positiveButton` 与页头「应用配置」同色，「确定拆除」读起来像一次普通保存；写 `positiveButtonProps: { type: 'error' }` 后正键转红，与段内那枚红文字链同一语义。实测确认框读成「拆除 Wi-Fi 访客 AP … 已连接的访客会断开。 取消 确定(红)」（CONTROLS §3-29(b)）。

3. **元信息不占配置段字段行**：`created_at` 被排成一条 70 高的可改样式字段行，标签与控件位置都在暗示能改；它只读、且与「要改什么」无关，删掉后 B 段只余 10 条可改字段行（3 组标题：无线 5 / 地址与租期 4 / 隔离 1），创建时间不进页面（CONTROLS §3-29(c)）。

4. **30 秒静默刷新会吞掉正在键入的字**：页内轮询 `load(true)` 每次都重填表单，用户打到一半的口令被上一份快照覆盖。改为缓存上次 `created_at`（`baseCreated`），只有它变了才重填表单与 `formBase`；读数与在线表照常刷——两者不同频，读数要新、输入要稳（CONTROLS §3-29(d)）。

5. **撤掉向导弹窗不等于撤掉校验与预演**：旧页是三步骤 `n-modal`（640 宽）+ `n-steps` + `n-form`，重写成五段后全部校验改落 B 段错误行（SSID 32 字节、口令 8–63 留空沿用、IPv4、掩码 1–30、池起 ≤ 止、租期 > 0），不再弹窗；「预演配置」保留成段头文字链 + 760 宽弹窗（实测 11 行 hostapd 配置 + 1 条 warnings），拆除确认框保留（CONTROLS §3-29）。

### §6.23 落地补记：收起对象树之后卡要居中，且令牌名不等于稿值（N35，`404` / `/unavailable`）

1. **不带对象树的页要把侧栏与页头一起收，而不是只给卡让 120px 边距**：这两页没有可导航的对象，初版只是在左侧留了 120px 让位，卡落在 x=120（2560 下整块偏左、右半边全空）。改为路由 `meta.bare` + 布局层 `bare-shell` 收起侧栏与页头，卡水平居中后实测 x=970（2560）/ 410（1440）；收起之后页内必须自带出口，否则用户被关在一张卡里（CONTROLS §3-30(a)(b)）。

2. **`--v0-fs-lg` / `--v0-fs-aux` / `--v0-r-brick` 是令牌不是稿值**：顺手拿这三个令牌写标题、页脚、圆角，实测标题 26px、页脚 12px、圆角 16px，与稿的 17 / 11 / 18 各偏一档。小卡里这三个偏差肉眼就能看出（标题抢过 44px 数字、页脚粗一号、圆角软一档）；稿给了面值的地方直接写面值，令牌只用来对齐没给面值的地方（CONTROLS §3-30(c)）。

3. **2×2 格按文字长短各自撑高会读成「两张高一档的卡」**：四码说明各一句，长的那两条折成两行，四格高度 67 / 67 / 86 / 86。给说明行固定两行高后四格统一 84，格内上下留白一致；同类问题在「4 个一行的读数格」上也会出现，判据是同一段内各格等高（CONTROLS §3-30(d)）。

4. **稿里的三样东西后端没有，就不接假件**：无全局对象搜索 → 「搜对象」不落键；无访问记录端点 → 「你可能要找的是这些（按最近访问）」整段不立，只在说明句里写明「没有访问记录表」；无 trace id → 页脚改「v{版本} · 时间」。判死理由进 PAGES 段内口径，不在界面上补一枚点了没反应的键或一块占位卡（CONTROLS §3-30(e)）。

5. **出口动作按 `history.state.redirect` 走，缺省回总览**：不可用的「重试」不是刷新当前页——它读守卫塞进 `history.state.redirect` 的原路径再 push 一次；无 redirect 时（直接手敲 `/unavailable`）落 `/`，实测两点都成立，不留一条点了停在原地的键。

### §6.24 落地补记：登录页的读数只能取自本机，页内标题要让给读屏（N36，`/login`）

1. **登录前能拿到的只有自己**：未登录态除 `/login-bg` 全部 401，稿的卡底页脚「设备名 · 在线天数」与「最近 3 次敏感操作」都取不到（全站也没有操作审计表）。落地改卡头副行 `{window.location.host} · 网关管理`（实测 `localhost:5173 · 网关管理`，11.5/`rgb(152,161,173)`）、卡底只留 `v{版本}`（`v26.14.3`，mono 11），敏感操作段整段不立。

2. **稿里的锁定与 reset 提醒后端没有，就不要抄成承诺**：`landscape-webserver` 里没有登录失败计数与锁定逻辑，「登录失败 3 次锁 5 分钟 / 忘记密码按住 reset 10 秒」照抄会变成一句骗人的提示；保留既有的「仅限本机管理员，连接经 HTTPS 加密」（11px 灰）。

3. **品牌块进卡之后，页内 32px 标题是同一句话的第二份**：品牌块（26 主色方块 + Ostium 19 + 11.5 副行）已成这页的标题，再印一枚 32px「登录」+ 副句会把卡头撑成两段。做法是 `<h1>` 留读屏专用（`clip` + 1×1），键盘与读屏仍有标题；两步验证步才印 17/650 标题与 11 提示。

4. **换形态要连同右让位一起换**：密码框右边在稿里是「显示密码」文字链（11.5），不是 38 宽的眼睛图标按钮——换成文字后 `padding-right` 从 52 改到 64，否则长口令会压到文字链下面；点击实测 `password → text → password` 一次往返正常。

5. **一页一张卡：卡外只留许可署名**：`CopyRight`（「Landscape 衍生项目 · GPLv3 许可」）是法务署名，不属于这张卡的内容，留在卡外页脚；卡内只有品牌 → 字段 → 主色键 → 安全提示 → 版本五行。两档卡均 460×430，`scrollRoom` 0。

### §6.25 落地补记：定稿读数先回后端找出处，找不到就换等价值（N37，`/about`）

1. **稿里的读数不是接口清单**：关于 700 的六项读数是按「一块 Linux 路由器该有的信息」画的，其中「存储 41% 已用」在 Ostium 里没有接口——`statvfs` 只在 `alerts.rs` 的 `read_disk_used_percent` 内部给阈值告警用，没有注册成路由。留「—」会在页面上凭空多一个洞，编一个百分比就是造假；正确做法是换等价值（本页改读 `cpu_arch`），并把判死理由写进页面注释与 PAGES 段内口径（台账 DT-2683）。

2. **健康检查与读数不许各造一套口径**：稿的健康六项里有「磁盘 41%」，读数里也有「存储 41%」，同一个缺失会变成两个假洞。本页健康项改读 `/system/power-health` 的 `disk.state / warn_reasons / temperature_c`（SMART 状态 + 温度对 `config.smart_temp_max_c`），内存 % 取 `system/info/metrics/history` 末条，指纹与备份分别取 `system/config/revisions` 与 `platform/backups`——六项全部逐条能指到接口字段。

3. **「只读值都能复制」要按目标现场验证，不是按 https 验证**：`navigator.clipboard` 只在安全上下文存在，而面板日常入口是 `http://<局域网 IP>`，只写 Clipboard API 等于在那台路由器上没有功能；无头探针里也会直接写失败（toast「复制失败」）。做法是先判 `navigator.clipboard && window.isSecureContext`，失败退 `textarea` + `execCommand` 复制，修后回读剪贴板 10 行、末行 `backups: 3`、toast「已复制」（台账 DT-2685）。

4. **一页只有一个主动作，看改动不是第二个主色**：升级段一行现状句 + 「看改动」（`latest.notes` 开 560 弹层）+ 主色「升级」（走既有 `update.openPanel()`，安装与回滚仍在面板里）；无新版本时主键换成「检查更新」并写「已是最新 · 上次检查 {time}」。段内按钮照稿取 `btn lg` 40 高——初版写 32（small）会被看成「这一层够用」，与同族另两张卡的 40 主要键不成一套。

5. **稿上整段没有来源就整段不立**：诊断包 zip 与「最近 12 条日志」没有打包 / 日志下载端点 → 改「复制诊断摘要」（只汇总这页读得到的值，并在说明里说清不含什么）；「改动 3 项 · 预计断网 40 秒」`UpdateStatus / UpdateSummary` 无字段 → 只写「可升」；页脚「反馈 12 条」无 issue 计数 → 只留许可 · 上游 · 仓库三句。探针夹具也按字段形状拆两张表：生成客户端吃 `{data}`，手写 `apps.ts` 直接回裸 body，否则读数会静默退回空态（台账 DT-2684）。

### §6.26 落地补记：稿上三张卡在页内是同一对象的三段读数，时序段先解决「假线」再谈好看（N39b，`/network/wan-quality`）

1. **稿把 24h 拆成三张卡，页内却只有一个被选目标**：概览砖 / 三线砖 / 分段砖落到页面会让「这个目标是好是坏」散成三处，读顺序也被打断。收成一张卡、卡内用分隔线分三层（概览 5 读数 → 三线图 → 分段表），段位接在 A2 目标现状之后——先有目标现状表才能选行，24h 才有主语。全段落点见 `CONTROLS.md §3-33`。

2. **丢包线与延迟线共用一根 y 轴会读成假读数**：0.2% 丢包在同一轴上等于「贴着 0 的延迟」，图上看着毫无问题、结论完全错。丢包单独贴底、按 0–`thresholds.loss_pct` 满量程缩放（基线上抬 2px 免得被底边框吃掉），图注写死「丢包贴底按 0–1% 满量程」；阈值虚线用 `thresholds.rtt_ms` 画 `#b45309` 5 5，和超阈列的琥珀同色系。

3. **空档补 0 就是造假线**：后端 `series` 只含有样本的桶，前端按「相邻两桶（≤2×`bucket_secs`）才连成一段、超过即 `M` 重新起笔」画；覆盖率 chip 同时给分子分母（`192/288 桶（67%）· 样本 1152 条`），<90% 时补一句「空档不画线，缺数据不按 0 计」。

4. **滚 24h 的表同一钟点会出现两行**：首拍就撞到「12:00–16:00」在表里出现两次（昨天与今天各一段），读者无从分辨。时段格按「段起点是否今天」决定是否加 `MM-DD ` 前缀。

5. **差值格两行会把行高撑成 61 / 44 两种**：稿的差值格本来两行，但只有最差行与最好行才有第二行文字，行高就不齐。做法是第二行永远占位（`min-height:14px`），内容按「最差段 → 最差时刻 · 值 / 全天最好 → BEST / 其余留空」填。

6. **横轴首尾两个标签要单独处理**：8 个小时刻度用 `translateX(-50%)` 居中，首个改成 `none`、末个（「现在」）改成 `translateX(-100%)`，否则首标签出血、末标签两字被挤成竖排（首拍实测「现 / 在」上下两行，补 `white-space:nowrap` 与边界 translate 后才正）。

7. **稿顶栏三键没有后端就不接；右侧事件流改判后接了（N42 修正）**：「窗口 24 小时 / 近 7 天 / 导出 CSV」没有窗口参数与导出端点（`/wan-quality/history` 只吃 `target` 与 `window_secs`，最宽就是 24h），不落假键、不拿超阈次数拼假事件。右侧「最近 12 条记录」原判「无事件端点」不成立——`GET /api/v1/system/alerts` 就在，语义就是「只记异常与恢复」，故 D 段接了告警事件流（按 `last_at` 重排后截 12 条）。

8. **告警事件合并后位置不动，前端必须按 `last_at` 重排**：后端 `close_matching` / dedupe 只更新 `last_at` 与 `count`，不把 `store.events` 里的位置挪到顶（只有首次插入才 `insert(0, event)`），按数组序渲染会把「2 分钟前又发生一次」埋到几小时前的位置。夹具把一条合并 3 次的事件放数组第 9 位，机侧回读它出现在第 1 行。次行时间取 `last_at`（回答「最近一次何时发生」），不取 `first_at`。

台账：DT-2692（折线写成 `<polyline :d>` 不报错也不画、`preserveAspectRatio="none"` 拉扁图内文字）、DT-2693（滚 24h 的时序表同一钟点两行，段头必须带日期维）、DT-2694（表格可选第二行把行高裂成 61 / 44）。

### §6.27 落地补记：画布主体靠显式高度，读数面板靠「选中才出」（N43，`/topology`）

稿 `#f-t6` 与现状差三处：画布不是主体、读数不在画布右侧、图例是窄行。落地时踩到两条：

- **`.pg-page > * { flex:0 0 auto }` 让 `height:100%` 失去参照**：画布卡被钉成不可伸缩项、`.pg-page` 又在滚动容器里按内容撑高，实测画布塌到 2px（`canvas 1110×2`、`canvasRatio 0.002`）。画布类页面必须按视口显式立高（本页 `62vh` / `min-height:460px`），两档实测 893 与 558、均为 62%。
- **`scrollWidth` 不是 fit 后的真溢出**：`vue-flow__transformationpane` 的 `scrollWidth` 不随 `transform` 收放，`fitView` 到 `scale(0.84)` 之后仍读 1332/1108，会误判「右半边被裁」。判溢出要看可见边框与 `transform`，或把探针改量容器盒。

面板按 C23 做成「选中即出 420、未选 0 占位」，首屏不再预选；页尾接口详情卡与对端卡退役，同一个对象只留一处读数。稿上「线粗＝当前流量」「最近变化」「它在做什么 / 摘掉会怎样 / 经过哪些规则」四类无源，按 §3-32(e) 不立（口径见 §3-37(f)）。


## §7 禁止项

1. 组件里出现稿上已有的裸 px（288/68/118/100/70/540/420/16/30/38/40）——一律引用 `--v0-*`。
2. 用示例值/占位符冒充读数（历史上已出过这个错）。
3. 稿改了不回写变量、或变量手改不回写稿——`parity.mjs` 会拦住这一类。
4. 换壳与改数值同批做——两类改动必须分开批次，否则出问题无法定位。
5. 清单表外面再包一层 n-card（砖套砖、表宽被吃掉 42、多两道边）。
6. 用 t() 印一个 zh/en 里不存在的 key（界面会显示 key 原文）。
7. 段头 / 行内轻动作使用 `type="primary"` 按钮（一页出现第 2 个主色，C3 直接破）。**（2026-12-28 附注，N40）** 这条按**位置**判、不按计数判：实测全站 143 处 `primary` 分页面层 98 / 浮层内 37 / `v-for` 内 8，行内轻动作 5 处——N40 已收 `/wol` 唤醒与 `/capture` 停止两处（同页唯一主色仍在「添加」与「开始抓包」），余 3 处（`/config` 历史卡、服务卡安装、Flow 详情编辑）进 N41；`/apps` 每卡三相位互斥的主键 3 处合法。按计数一律降级会打掉 N25「每段一条保存线」的保存键。 **（2026-12-28 附注，N41a）** 方向不是「一处一处去 primary」，而是**整组换形**：`/wol` 与 `/capture` 两页行内动作已全部改成 `.list-act` 文字链——唤醒 / 编辑 / 停止 / 下载 pcap 用 `is-muted`、删除用 `is-danger`（常态灰、hover 红），同列不再有红按钮，字号回到 12.5；`:loading` 由 `:disabled` 承接，且 disabled 规则显式压住语义色 hover（否则「禁用 + 停留」仍上红）。余 3 处（`/config` 历史卡、服务卡安装、Flow 详情编辑）已由 N41b 收口，判据见 `CONTROLS.md §3-35`。
