# Changelog

## 26.15.5 — 2027-01-02

### 最终视觉基线 N72–N77 落地：对象树导航、内联筛选 + 高级筛选、对象页与系统设置页签

- 起因：旧左栏是 6 组分级导航加「全部页面」兜底，页面与对象混在同一列，全局页、对象页与系统设置之间没有稳定边界；多轮讨论后以 `docs/design/v0/screens.html`（72 帧）为唯一视觉基线，并确定「左栏只放静态分组标题 + 真实对象；非对象页面由顶栏与对象页页签承载」。
- 左栏对象树（N74）：改为 5 组（链路 4 / 设备·接口 3 / 策略 5 / 应用·已启用 5 / 服务 4），补齐分流策略、出口与双活、DNS 上游、防火墙、NAT 与映射、主机 6 个对象行；未启用应用不入树；删除系统 / 快捷组与「全部页面」兜底，旧入口逐一落到对象页分区或顶栏系统设置。
- 顶部内联筛选（N72）：类型下拉（全部类型 / 链路 / 设备 / 策略 / 应用 / 服务）+ 右侧实时搜索同排，实时过滤左栏并显示「显示 N / M」；搜索清空 `×` 只清搜索词，「清除条件」同时清类型与搜索词；空态给「没有匹配对象」；窄轨（<1200）隐藏筛选条。
- 高级筛选（N73）：原查找器降为计数行右侧「高级筛选」入口（`.rt-fadv`），弹层只列对象不列页面，支持类型 / 状态 chips 与多字段组合、空态一键清除、Esc 关闭、↑↓ / Enter 进入对象页；placeholder 对齐基线「搜索对象：名称 / 别名 / IP / MAC / 接口 / 端口 / 标签」。
- 对象页与系统设置页签（N75）：共享 `.objtabbar` 覆盖 6 组 28 枚页签（WAN / DNS / NAT / LAN / HOST / SYS），同组同名同序、当前页高亮、刷新保持；顶栏只留总览 / 事件日志 / 系统设置三入口；对象页不出现全局页，系统设置 4 页只高亮「系统设置」。
- 主机与诊断（N76）：新增 `/host` 主机对象家页与 `/system/diagnostics` 系统诊断页；`/system/power-health` 归 HOST 对象页签，`/about` 归 SYS 页签；未知读数保持 null 显示未接入，诊断摘要自动脱敏。
- 路由修复与静态闸：`src/router/service_status.ts` 重复注册 `/network/egress` 与 `src/router/index.ts` 的 `/egress` 同名，后注册把先注册的 matcher 覆盖成 404；删除重复记录并给 `/egress` 补 `alias: "/network/egress"`，新增 `route_names.test.ts` 锁死路由名全局唯一与 alias 约束。
- 逐页验收（N77）：7 项前端静态门禁全绿后以 `web_git=dbbbddc76` 上 220 两档（2560×1440 / 1440×900）72 帧 43 路由 144 run：issues=0、overflowX 全 0、0 pageerror、无占位假按钮；六类页类与 `screen-inventory.json` 一致（object 45 / global 11 / system-settings 4 / app-unlisted 4 / overlay-state 6 / standalone 2）；覆盖态 78 checks 全过；两档共 158 张原图。环境数据缺口 4 项（220 无无线网卡致 `p-wifi-guest-ap` 无左栏选中对象、无 flow rules 致 `/flow/1` 明细 404）与 Docker 503 / 更新源 400 降级已记入报告，不计页面缺陷。
- 发版（26.15.5）：提交 `6bb9127b` 版本进位（`Cargo.toml` / `Cargo.lock` 13 处 / `landscape-webui/package.json`）；全量 18 项门禁全绿并盖章 `sha=6bb9127bd`；`release_220.sh` 16m21s 构建完成，机上二进制 72,756,176 B `sha256=5e4c8d1745a393a34c9e937a74c65dd28947074df3dcaebebcdd022b9af6e988`，部署 rc=0，`/api/version` 回 `26.15.5 / git=6bb9127bd / web_git=6bb9127bd / web_index=94ade7082338…`，回滚点 `bak-deploy-6bb9127bd-20270102-083150`；tag `v26.15.5`（`6bb9127bd`）已推远端。部署后以线上 26.15.5 复跑两档基线审计：route runs=144 issues=0 dataGaps=4、overlay checks=78 failed=0（`target/n77-26155`）。CI：`Code Quality Check` run `53224373670` 8m21s 9 job 全绿；`Build and Release` run `53224391237` 31m08s 11 job 全绿，Release `v26.15.5` 22 资产：`ostium-webserver-x86_64` 63,332,304 B（`sha256 6f20eef7…`）、`static.zip` 2,957,396 B（`sha256 db5b05e3…`）、`ostium-update.json` 1,453 B（`version 26.15.5`，`sha256 d34410d6…`）。CI 的 x86_64 资产与机上 72,756,176 B 不同源（CI 走 gnu 目标、机上走本机 release profile）。

- 网页补丁 U1-F4（2027-01-02，web-only）：修 U1-F3 巡检残留的 Topology 强制 500 未处理 rejection（`pageerror: Object`）——`NetFlow.vue` 挂载两路 `ifaceNodeStore.UPDATE_INFO`/`topologyMetrics.UPDATE_INFO` 加 `.catch`，`topologyMetrics.ts` 内部吞掉轮询失败；新增 `topologyMetrics.test.ts` 2 例。`release_220.sh --web-only` 部署 web_git `ffec1312e`（index 5b215bc0…），220 失败态 2560/1440 两档 `pageErrors=0`、`.topo-alert` 含重试。
## 26.15.4 — 2026-12-31

### 隧道与协议 4 页给概念锚点，U3 的 27 页至此全部有锚点（U3-F5）

- 起因：隧道 / 协议四页（WireGuard / Frp / RoutingForward / Ipv6Status）此前只有表单与读数。这四页的概念最容易被误读——WireGuard 到底是「服务端」还是「出向隧道」、frp 与 Flow 谁管谁、路由表与策略各管哪一半、IPv6 的 PD 与 RA 谁发地址，都得用户在界面上自己拼。
- 落地：四页统一接 `ConceptAnchor`（沿用 U3-F1 组件，四段 + 四节点路径条），锚点插在页头之后、告警条之前：
  - `WireGuard.vue`：生效值按 `unsupported → loading&&!installed → loadError&&!installed → not_installed → running / stopped` 五态分支，运行态报 `{peers, port}`；路径条为「隧道接口 → 对端 → 允许访问 LAN → 出口 / 策略」。
  - `Frp.vue`：同一五态分支，运行态报 `{proxies, server, port}`；路径条为「内网服务 → frpc 客户端 → frps 服务端 → 公网入口」。
  - `status/RoutingForward.vue`：`error&&total===0` 落未知、`loading&&total===0` 落加载、`total===0` 落空表，其余报 `{v4, v6, defaults}`；路径条为「目的地址 → 路由表 → 出接口 → 默认路由 / 下一跳」。
  - `status/Ipv6Status.vue`：加载与读不到两态都要求 `pdCount` 与 `globalIfaces` 同时为空才落，避免把「还没读到」说成「没有」；正常态报 `{pd, ifaces, total, lan}`，LAN 开关翻成「已启用 / 未启用」；路径条为「上游 PD 前缀 → 前缀委派 → 接口全局地址 → LAN RA 下发」。
- i18n：`wireguard`（13 键）、`frp`（13 键）、`routing_forward`（11 键）、`ipv6_status`（12 键）各一套 `anchor_*`，zh / en 键位一致，四文件均在末尾 `};` 前补、保持 LF。
- 常驻闸：`src/lib/ui/conceptAnchorTunnel.test.ts` 表驱动四页三例——① 模板接入 + 四段绑定 + `:effective` / `:steps`；② `anchor_effective` 走 `.value` 且含未知词、`anchor_steps` 节点数 ≥ 4 且含 `active: true`；③ zh / en 键位一致 + 三处文案键存在，`minKeys` 按页给（13 / 13 / 11 / 12）。
- 门禁：`frontend` / `frontend-types` / `frontend-tests` / `docs` / `frame` 全绿（20s / 31–43s / 9s / 0–1s / 0s）。会红回放三次：① 首跑就是真红——`Frp.vue` 漏了 `ConceptAnchor` 导入（模板已接线、导入没落），闸按「接入」一条判红（1 红 432 绿），补导入后转绿；② 把 `zh/wireguard` 的 `anchor_effective_unknown` 改名 → 键位一致性红（1 红 432 绿），复原即绿；③ 把 `RoutingForward` 路径条 `active: true` 改 `false` → 节点活性红（1 红 432 绿），复原即绿。
- 盘点：`python3 docs/design/audit-2026-12-31-u3/audit.py` 复跑 `TOTAL pages=27 anchor=27 lede=24`——U3 的 27 个专业概念页至此全部有锚点（U3-a 起点是 0）。
- 220 真机（`26.15.4 / git b00490963 / web_git b00490963 / web index ee93c9acc3d842d4a84ff803ab3e21526ffd56d910cbf0bc567722c96fc5cd5f`、`started_at=1798708904`），四页逐页读到锚点与真实生效值：
  - `/wireguard`：`未安装：还没有隧道接口`，对照 `GET /api/v1/system/wireguard` 的 `installed=false`；
  - `/frp`：`未安装：还没有 frpc 客户端`，对照 `GET /api/v1/system/frp` 的 `installed=false`；
  - `/network/routes`：`IPv4 4 条 · IPv6 0 条 · 默认出口 1 个`，对照 `GET /api/v1/services/routing/status` 的 `ipv4_wan 2 + ipv4_lan 2 = 4`、`ipv6_wan/lan 均 0`、`default_route` 命中只有 `ens18` 一条；
  - `/network/ipv6-pd`：`上游 PD 0 条 · 0/4 个接口有全局地址 · LAN 未启用`，对照 `GET /api/v1/services/ipv6pd/prefix-status` 回 `{}`、`GET /api/v1/services/lan_ipv6/status` 回 `{}`（没有 br-lan 配置），页面接口表另列 4 个接口、全部只有 `fe80::` 链路本地。
- 发版：代码 `b0049096`（16 文件 +445/−15，含新增闸文件），版本 26.15.4（`Cargo.toml` workspace / `landscape-webui/package.json` / `Cargo.lock` 13 处），发布链 `release_220.sh --skip-ci` 08:31:25Z 起跑、08:36:17Z 前端就绪（同一个 `index ee93c9ac…`，前端产物按源码可复现）、09:21:39Z 构建完成、09:21:57Z 部署 rc=0，机上二进制 72,712,976 B `sha256=7f5b0c24b5261d38cc20083088b0a882f30b1b75e4f3cb4cb84bc674c7cdde94`。
- 发版链（远端）：文档提交 `7f3a0fd1` 推上 main；tag `v26.15.4`（`b0049096`）触发 `Build and Release` run `52942338762`，32m39s（09:46:59Z → 10:19:38Z）十 job 全绿（x86_64 / aarch64 原生 + musl 与 gnu 交叉共八路构建、`build-front`、`publish`），同期 `Code Quality Check`（main `7f3a0fd1`）7m18s success。Release 22 个资产：`ostium-webserver-x86_64` 63,307,952 B（`sha256 f87b5c21…`）、`-x86_64-static` 61,334,864 B、`aarch64` 52,315,392 B、`static.zip` 2,940,904 B（`sha256 e811abf5…`）、`ostium-update.json` 1,453 B（`version 26.15.4`）、`openapi.json` 1,251,606 B、`SHASUM256sum.txt` 1,979 B，其余为 riscv64 / loongarch64 / s390x 与 `redirect_pkg_handler` 各家族。CI 的 x86_64 资产（63,307,952 B）与机上产物（72,712,976 B）不同源——CI 走 gnu 目标、机上走本机 release profile，互不替代。
- 边界：四页的三档截图本轮未拍，机侧证据是锚点原文 + 接口回读 + `/api/version`；`/network/routes` 的页面表格是对象行渲染、`tbody tr` 计数为 0，读数以接口回读为准；WireGuard 与 frp 在 220 上是未安装态，「运行中 / 已安装未运行」两分支本轮只有代码与 i18n 覆盖，不作已验。

## 26.15.3 — 2026-12-31

### 策略区 6 页给概念锚点：是什么 / 在哪一层 / 影响谁 / 当前生效值（U3-F4）

- 起因：U3 的口径是「专业概念页不靠换词解释，靠一块锚点把概念钉在页面上」。前两批已把安全区 8 页、上网区 9 页接上，策略区六页（Flow / FlowDetail / RuleChain / EgressScopes / Wiring / Rules）仍是只有标题与读数、没有解释层的页面——用户看不出「Flow」与「出口」谁管谁、也看不出当前生效值是真读的还是占位。
- 落地：六页统一接 `ConceptAnchor`（四段 + 路径条，与 U3-F1 同组件），锚点插在页头之后、页面主体之前，不占读数卡的位置：
  - `Flow.vue`：生效值取 `flows` / `wanLinks` / `dangling` / 已启用条数；为此补 `loaded` ref（`refresh()` 成功后置 true），首屏区分「正在读取」与「读到 0 条」，不足 1 条 WAN 出口时额外交代出口方向断在哪。
  - `FlowDetail.vue`：生效值取本条 Flow 的 `ruleTotal`、命中区间 `hitByIndex.size`、`hitsAvailable`；命中表读不到时落「尚未运行查询」，不写 0 个。
  - `RuleChain.vue`（U3-F1 样板页）：沿用 7 键口径，路径条按本次查询走到的段动态生成，不写死 active。
  - `status/EgressScopes.vue`：作用域条数、`state === 'ok'` 计数、接线条数；健康 0 个时同句交代。
  - `Wiring.vue`：`stats.total` / `active` / `ready` + `updatedAt` 判就绪；`error` 且 0 条落未知态，加载中 0 条落加载态。
  - `Rules.vue`：`page.counts[scope]` / `page.total` / `page.kind`，未知态三分支（加载 / 读不到 / 本类目 0 条）。
- i18n：`flow`（`page` 段 12 键 + `detail` 段 11 键）、`wiring`、`app_wiring`、`rules` 各一套 `anchor_*`，zh / en 键位一致；`zh/flow` 与 `en/flow` 是 CRLF，按原 EOL 插入，其余四文件在末尾 `};` 前补。
- 常驻闸：`src/lib/ui/conceptAnchorStrategy.test.ts` 表驱动六页，三条用例——① 模板接入 + 四段绑定 + `:effective` / `:steps`；② `anchor_effective` 走 `.value` 且含未知词、`anchor_steps` 节点数达下限且除 RuleChain 外含 `active: true`；③ zh / en 键位一致 + 三处文案键存在。`minKeys` 按页给（RuleChain 7，其余 10），`minSteps` 按页给（Flow 4 / FlowDetail 3 / EgressScopes·Wiring·Rules 4 / RuleChain 1 + `dynamicSteps` 要求 `.map(`）。
- 门禁：`frontend` / `frontend-types` / `frontend-tests` / `docs` / `frame` 全绿，全量 17 项盖章 `sha=dad8a3a13321a0fe3c85ba8f00437120ef421218 gates=17 time=2026-12-31T06:17:13Z`（frontend 19s、types 30–36s、tests 9s、docs 0–1s）。会红回放两次：断开 Wiring 的 `:effective` → 1 红 429 绿；抹掉 Rules 的 `anchor_effective_unknown` 分支 → 1 红 429 绿，复原回绿。
- 盘点：`python3 docs/design/audit-2026-12-31-u3/audit.py` 复跑 `TOTAL pages=27 anchor=23 lede=24`（原 18）。
- 220 真机（`26.15.3 / git dad8a3a13 / web_git dad8a3a13 / web index d19a37a123ce5344e343eb82bcde366849beaff5971e4a7005fabd1685c2f1c3`）：六页逐页读到锚点，生效值为真实读数——
  - `/flow`：`启用 0 / 共 0 条 Flow · 1 条 WAN 出口`；
  - `/flow/0`：`规则 1 条 · 命中区间 0 个`；
  - `/flow/rule-chain`：`已加载 0 条 Flow · 1 条 WAN 链路 · 尚未运行查询`；
  - `/egress`：`作用域 1 个 · 健康 0 个 · 接线 2 条`；
  - `/wiring`：`接线 2 条 · 参与分流 0 条 · 代理就绪 0 条`；
  - `/rules/proxy`：`代理 组 16 条 · 三类共 93 条 · 来源 mihomo`。
- 发版：`dad8a3a1`（17 文件 +525/−15），版本 26.15.3（`Cargo.toml` workspace / `landscape-webui/package.json` / `Cargo.lock` 13 处），发布链 `release_220.sh --skip-ci` 07:06:31Z 起跑、07:24:45Z 构建完成、07:25:03Z 部署 rc=0，机上二进制 72,715,280 B `sha256=42b0dd8896a456a50c3e8da87c256f5bce81cf4a9a340a641c095eecdf19aa49`。
- CI 与 Release：tag `v26.15.3`（`dad8a3a1`）触发 `Build and Release` run `52925598068`，33m49s 全绿（十个构建 job：`ubuntu-24.04` x86_64 / `ubuntu-24.04-arm` aarch64 原生 + aarch64·loongarch64·riscv64·s390x·x86_64 的 gnu 与 musl 交叉），`Code Quality Check`（main `edd55eda`）success，Release 22 个资产：`ostium-webserver-x86_64` 63,308,176 B（`sha256 1296d36d…`）、`ostium-webserver-x86_64-static` 61,335,056 B（`c4598c59…`）、`ostium-webserver-aarch64` 52,315,392 B、`static.zip` 2,938,065 B（`42b62399…`）、`ostium-update.json` 1,453 B（`5edb0d85…`，version 26.15.3）、`openapi.json` 1,251,606 B、`SHASUM256sum.txt` 1,979 B（`d70430c3…`）与其余架构二进制 + `redirect_pkg_handler-*`。CI x86_64（63,308,176 B）与机上（72,715,280 B）仍不同源（CI 走 gnu 目标、机上走本机 release profile），互不替代。
- 边界：`/egress-scopes` 不是本页路由（真实路由是 `/egress`），按 `/egress` 取证；FlowDetail 现场只有默认 Flow 0，非默认 Flow 详情未取样本；三档截图本轮未拍，机侧证据是页面锚点原文 + `/api/version` 读数。

## 26.15.2 — 2026-12-31

### CPU 软平衡按半边降级：写不进的一侧单独跳过并说明（R1-F3）

- 起因：virtio 网口（220 管理口 `ens18`）的 `tx-0/xps_cpus` 文件在、写不进，内核返 ENOENT；旧实现一遇失败就整体报错并把已经写成功的 `rps_cpus` 回滚掉，界面上 TX / RX 两段都还在、保存永远失败，用户既改不动也看不出哪一半能写。
- 后端：`wan_service::setting_iface_balance` 改返 `BalanceApplyFailure{sides, detail}`——按队列目录判出是哪一侧（`xps` / `rps`）写不进；`attr_label()` 单侧失败报那一侧、两侧都失败才报 `xps_rps`；位图空串（`""`）表示「这一侧不动」，只写另一半因此成为可能；`iface_service::change_cpu_balance` 的 `IfaceError::ApplyFailed.attr` 改用 `err.attr_label()`，日志也不再 `{:?}` 打整棵错误。
- 前端：`IfaceCpuSoftBalance.vue` 按 `iface.apply_failed.args.attr` 判出哪一侧写不进，按网口记进 `localStorage`（`landscape.cpu_balance.unavailable_sides`），重开弹窗不再重撞；`save_config` 改成两段提交——先按已知能力提一次，内核仍拒写就记下并就地只提还能写的那一半，**用户点一次就落库**；两段都用 `silent` 请求，提示只出一条（失败补 `errorText`，成功用 `saved_partial` 说清跳过了哪一侧）。两侧都写不进时按钮禁用并说明原因，不发「什么都不改」的空请求冒充成功。
- i18n：`network.iface_cpu_balance` 增 `saved_partial` / `both_unsupported`（zh / en），沿用 `tx_unsupported` / `rx_unsupported` 两张说明。
- 单测：`test_failure_attr_label`（单 `xps` / 单 `rps` / 双侧 → `xps_rps`）。
- 门禁与部署：官方链全量 17 项绿（`sha=d7dab77b5 gates=17`；clippy-matrix 165s、test-webserver 210s、e2e 134s、frontend 20s / types 46s / tests 9s、scripts 4s、docs 与 frame 0s），release 构建 04:35:15Z → 04:51:38Z，产物 `72,713,456 B` / `sha256=62a13a196ea5e273f0e5ff37657fa80f7d86ccb0cff4d02e639f07b2c64be563`，部署 rc=0。
- 220 真机（`/api/version = 26.15.2 / git d7dab77b5 / web_git d7dab77b5`、web index `f7844089…`、`started_at=1798692703`）：
  - 两侧都写 `{"xps":"2","rps":"2"}` → **500 `iface.apply_failed`，`args.attr=xps`**（修复前是 `xps_rps`、整条失败）；
  - 回放前端第二段提交 `{"xps":"","rps":"2"}` → **200**；
  - 回读 `GET /api/v1/interfaces/ens18/cpu_balance` → `{"xps":"","rps":"2"}`，只写成了 RPS，与界面口径一致；
  - 恢复 `{"xps":"","rps":"0"}` → 200；全过程 `/api/version` 仍 200，管理面没断；
  - 交付包文案命中：`static/assets/index-QaCxZTQQ.js` 含「内核写不进」「两侧队列核心绑定都写不进」。
- 发版：tag `v26.15.2`（`d7dab77b5`）触发 `Build and Release` run `52906320553`，九个构建 job 全绿（`ubuntu-24.04` x86_64 与 `ubuntu-24.04-arm` aarch64 原生，另 aarch64 / loongarch64 / riscv64 / s390x / x86_64 的 gnu+musl 交叉），05:37:08Z 出正式 Release 22 个资产：`ostium-webserver-x86_64` 63,307,792 B（`sha256 3b885d95…`）、`ostium-webserver-x86_64-static` 61,335,824 B、`ostium-webserver-aarch64` 52,315,392 B、`static.zip` 2,935,319 B（`sha256 da0c4ebf…`）、`ostium-update.json` 1,453 B（`version 26.15.2`、`sha256 83a2059a…`）、`openapi.json` 1,251,606 B、`SHASUM256sum.txt` 1,979 B 与其余架构二进制。`Code Quality Check`（main `413fc011`）success。CI 的 x86_64 与机上 72,713,456 B 仍不同源（CI 走 gnu 目标、机上走本机 release profile），互不替代。
- 边界：**「两侧都写不进」没有真机样本**——220 只有 virtio 管理口，XPS 不可写、RPS 可写，`both_unsupported` 只由代码路径与 i18n 覆盖，不冒充已验；界面点击路径未做机侧点击取证，用与前端 `save_config` 完全相同的两次请求回放替代。

## 26.15.1 — 2026-12-31

### 修 R2-F3 守卫在真机上恒不命中的根因：连接信息给的是 IPv4-mapped IPv6（R2-F6）

- 起因：26.15.0 部署到 220 后，对管理口 `ens18` 的「停用」「改区（同区）」写操作连续三次被放行，每次真把管理面切断，靠 R2-F4 看门狗回滚救回。代码逐行看都对，真机行为却相反——不能停在「看起来对」。
- 取证：用只读的 `POST /interfaces/zone/preview`（本来就回显判定依据）拿到现场：`source` 回显为 `::ffff:10.0.0.50`，`addresses` 为 `["10.0.0.220/24","fe80::be24:11ff:fe8d:5b0f/64"]`，`carries_current_session=false`。面板双栈监听（`[::]:8443`），`ConnectInfo` 给出的是 IPv4-mapped IPv6；网口地址是纯 IPv4，`prefix_contains` 的 `(V6, V4)` 分支按设计返回 `false`。于是判据恒为假，守卫对任何口都不命中，改区预演也永远告诉界面「不会断线」。
- 改法：`landscape/src/netlink/address.rs` 新增 `canonical_ip()`（IPv4-mapped IPv6 → IPv4，纯 IPv6 原样保留），`prefix_contains` 两侧入口先归一化再比前缀；`lib.rs` 导出。`interfaces.rs` 的 `preview_zone_change` / `change_zone` / `change_dev_status` 取源地址后一律过 `canonical_ip`，`409 iface.change_would_lockout` 里显示的 `source` 也是归一化后的（不再给操作员看 `::ffff:…`）。同一类归一化此前只在 `management_access` 的 `effective_source` 里做过，没有沉到公共判据上，这次沉下去了。
- 单测：`prefix_contains_accepts_ipv4_mapped_peer`（mapped 源命中 / 同映射不同网不命中 / 网口一侧 mapped / 纯 IPv6 不被吞成 IPv4）。
- 补盘点盲区：`scripts/check_network_write_guard.py` 的扫描范围此前不含 `interfaces.rs`——整个接口域 12 个写入口从未进过盘点和闸，所以 26.15.0 的「全绿」对这块是假的。现在扫 `/interfaces`，并新增第三种登记口径 `handler`（handler 内逐操作判定后接入 commit-confirm，区别于中间件整段接入）；盘点表 69 → 81 行 = `guard 50` + `handler 6` + `exempt 25`，新增 6 条 `handler`（删桥、删 VLAN、改上级、改区、启停、Wi-Fi 模式）与 6 条带理由的 `exempt`（新桥 / 新 VLAN / 首次纳管 / 只读预演 / 开机标记 / 队列权重）。
- 门禁读数：`scripts` 盘点闸 `guard=50 handler=6 exempt=25 合计=81`，`--self-test` PASS（含 handler 口径被认作已接入、非法 mode 仍红两条反证）。
- 220 真机验收（`26.15.1 / git 87ac8f384`，全量 17 项门禁绿、release 构建 19m06s、部署 rc=0、bin `72,713,744 B` `sha256=513ba434…`）：
  - `POST /interfaces/zone/preview` → `carries_current_session=true`、`source=10.0.0.50`（修复前同一请求为 `::ffff:10.0.0.50` / `false`）；
  - `POST /interfaces/ens18/status/false` → `409 iface.change_would_lockout`（带 `iface_name` / `source`），紧跟一次 `/api/version` 仍 `200`，**220 没掉线**；
  - `POST /interfaces/zone`（同区、未确认）→ `409 iface.zone_change_would_lockout`，同样不掉线；
  - `DELETE /interfaces/vlan/nosuchvlan` → `404 iface.not_found`，不掉线；
  - 安全模式 `session=null`（本次没有挂起事务），说明拒绝发生在任何副作用之前；`outcome` 里那条 `rolled_back / heartbeat timeout / network:change_iface_status` 是 09:43 那次历史回滚，未被覆盖。
- 发版：tag `v26.15.1`（`a5478e40`）→ `Build and Release` 十 job 全绿，Release 22 个资产（`ostium-webserver-x86_64` 63,299,664 B、`static.zip` 2,934,528 B、`ostium-update.json` 1,453 B、`openapi.json` 1,251,606 B、`SHASUM256sum.txt` 1,979 B 等）。`26.15.0` 未单独打 tag，一并并在本版产物里。

## 26.15.0 — 2026-12-31

### 网络写操作全部走「留基线 → 挂看门狗 → 60 秒未确认自动回滚」（R2-F3 / R2-F4 / R2-F5）

- 起因：220 反复因面板上的写操作失联，而恢复只能靠 noVNC 逐字敲命令、还要人盯着。写入口散在 `/interfaces`、`/services`、`/dns`、`/firewall`、`/nat`、`/flow`、`/upnp`、`/system` 八个域里，靠前端弹窗拦不住直接调 API；「应用配置版本」自带的安全模式只包住整份配置的版本制，不认单次写入。
- 改法分三层：
  1. **服务端锁线守卫**（`79ef6cef`）：会切断当前管理会话的接口写入口统一返回 `409 iface.change_would_lockout`，拒绝发生在任何副作用之前。接入 `change_dev_status`（仅禁用）、`delete_bridge`、`delete_vlan`、`set_controller`（挂载与解绑）、`change_wifi_mode`；判据取该口内核地址前缀套请求源地址（`prefix_contains`），不取配置库字段、不取前端自报。
  2. **破坏性写入接 commit-confirm**（`f19d3b58`）：`safe_mode.rs` 新增 `begin_network_change`（写入前把 `InitConfig` 序列化成基线并占住会话）、`arm_network_rollback`（2xx 后转 `applied` 并 `systemd-run --collect --no-block` 起独立看门狗）、`cancel_network_change`（非 2xx 撤会话不重启）。60 秒未确认、或心跳超时（封顶 1800s），看门狗写回基线并重启 Ostium，不依赖 webserver 进程存活。接入 `interfaces.rs` 六个破坏性写入。
  3. **其余网络平面统一挂中间件**（`ed11385a`）：`NetworkWriteGuard` / `network_write_guard` 按域前缀挂在 `main.rs` 的 `system` / `services` / `dns` / `firewall` / `flow` / `nat` / `upnp` 七个 router 上，请求先查盘点表 `docs/design/audit-2026-12-30-r2/network-write-guard.tsv`：`guard` 走同一组事务接口，`exempt` 直接放行，未登记路径同样放行但会被独立盘点闸拦红。
- 盘点表与闸：盘点表 69 行 = `guard 50` + `exempt 19`，来源是机器枚举全部非 GET 的 `#[utoipa::path]` handler，不是人肉清单。`exempt` 每条都写理由（只读 probe/validate/trace、运行时缓存与服务启停、设备隔离、`management_access` 另有源地址锁线守卫、`wan-failover` / `wan-quality` / `upnp/config` 不在 `InitConfig` 基线内）。新增 `scripts/check_network_write_guard.py` 挂进 `scripts` 门禁：源码新增写入口未登记、盘点表过期、note 为空、mode 非法、重复登记都会红，`--self-test` 用未登记与过期两条反证证明会红。
- 单测：`system::safe_mode::tests` 新增 `network_write_manifest_is_well_formed`、`network_write_manifest_guards_core_network_writes`、`network_write_path_param_matching_is_segment_aware`；R2-F4 的 `watchdog_timeout_restores_baseline_without_ostium_process` 用 sh 执行看门狗脚本 + `systemctl` 桩，验证超时后 `ostium_init.toml` 恢复为基线、会话清空、`outcome=rolled_back`。
- 门禁：`check` 29s、`clippy` 33s、`test-webserver` 134s（492 passed / 1 ignored）、`scripts` 4s、`docs` 0s、`cformat` 1s 全绿；盘点脚本 `guard=50 exempt=19 合计=69`。
- 边界：`InitConfig` 不含的系统 JSON（`wan_failover` / `wan_quality` / `management_access` / `upnp config`）与运行时动作不接自动回滚，已在盘点表逐条写明理由，未静默跳过。要覆盖这些 JSON，需要把安全模式基线从单一 init TOML 扩成「init TOML + JSON 状态快照」，另开批次。

## 26.14.14 — 2026-12-30

### 测速「在跑」标记改为租约复位：客户端断开不再卡「正在测速」（N70）

- 起因：点「开始测速」后立刻关页面（POST 被客户端掐断），后端 `wan_running` 一直停在 `true`，面板此后永远显示「正在测速」、5 秒轮询不停，只能重启服务复位，内存历史里也拿不到那次结果。`26.14.13` 上实测断开后 t+62s 仍为 `true`、`wan_history` 0 条。
- 根因：axum 在客户端断开时直接丢弃 handler future，`.await` 之后的 `WAN_RUNNING.store(false)` 永远执行不到；`iperf3` 的 handler 是同一写法、同一缺口。
- 改法：新增 `RunLease(&'static AtomicBool)`（`compare_exchange` 抢标记、`Drop` 复位），标记不再由 handler 手工清零；租约跟着 `tokio::spawn` 的后台任务走，测速链与「历史 / `last_error`」落库都在任务体里，客户端断开只丢响应、测速继续跑完并写进历史；`iperf3` 同步改为 `run_iperf3_task`。
- 前端：`Speedtest.vue` 轮询在「在跑」超过 10 分钟就不再打接口（后端最慢一轮约 4 分半），读到不在跑即重置计时，作为标记再被写坏时的兜底。
- 单测：`run_lease_is_exclusive_and_self_releasing`（占着时第二次必被拒 / 不同标记互不阻塞 / 离开作用域复位后可再拿）。
- 220 实测（提交 `55e06198d`）：同一步骤断开客户端后 `wan_running` 在 **10 秒内**落 `false` 且 `wan_history` 记下那次的 `50.5 / 23.2 Mbps / 5 ms`（25,000,000 B / 3.96s）；同一次运行内再发 POST 仍回 `409 speedtest.conflict`；`/speedtest` 两档机侧读数均无「正在测速」、历史「显示 1 / 5」、无控制台报错。
- 发布：全量 17 项门禁全绿（`sha=55e06198d`）→ release 构建 16m51s → 部署 06:29:20Z（章到部署 18m15s）；bin `72,588,144 B` / sha256 `f4e46bd6…`，静态 `index 9eaf0a36…`、`PRUNED 0`。

## 26.14.13 — 2026-12-30

### 失败提示只说一次：十页扫全并加闸防复发（N69，仅静态页）

- 起因：拦截器（`src/api/index.ts`）在 4xx/5xx 时已按 `error_id + args` 翻好文案、弹一次、`markDisplayed`，十个页面又在 `catch` 里各写一份本地 `errorText()` + `message.error()`，同一次失败弹两条，第二条是 `[object Object]`（`reject` 出来的是响应体对象）。十页：Adguard / Alerts / Docker / Frp / Guard / Mosquitto / Portal / RuleChain / WakeOnLan / WireGuard。
- 改法：删 10 份本地 `errorText()`；`message.error(errorText(x))` → `notifyError(message, x)`（`body.displayed` 为真则跳过）；从 `@/lib/http/error` 引共享实现，`errorText` 只留给页内展示（`loadError` / `requestError`）。RuleChain 保留域内兜底，改名 `failureText()`，内部先走共享 `errorText`、只在空值或 `[object Object]` 时用 i18n，同时删掉 catch 里那行重复 toast 与不再需要的 `useMessage`。
- 防复发：新增 `scripts/check_error_toast.sh`（禁本地 `function errorText(`、禁 `message.error(errorText(`，自带 `--self-test` 证明会红），挂进 `ci_local.sh` 的 `scripts` 门禁。
- 220 实测（提交 `c583485b`）：web-only 部署章 `sha=c583485b4 gates=6`，`web index` 线上=本地 `d64cd2af…`，7 个引用逐个 sha256 对齐，`/api/version web_git=c583485b`，`PRUNED 0`，二进制未动。失败现场（`/wol` 提交重复 MAC → `409 wol.conflict`「该 MAC 已在列表里」）两档均只 **1 条** toast、文案正确、无 `[object Object]`、`pageerror` 空；测试设备当场删除。
- 判死「页面自己再弹一次」与本地 `String()` 版 `errorText`；判据进 `LANDING §6.57`。

### 发布链按改动面拆分：页面批次只换静态，不再重编整份二进制（N71）

- 实测：`deploy-history.log` 前 12 条链从「门禁章时间」到「部署完成」中位 **16.7 分钟**，几乎全花在 Rust release 构建上（前端 dist 只几十秒）。只改 `.vue` 与 i18n 的批次也在付这份钱，所以按改动面切，而不是按轮数攒着编——攒着编会让前几批拿不到机侧截图，每批闭环直接断。
- 门禁章分两类：全量章（17 项全跑，`full=1 web=0`）可部署二进制；web 章（`ci_local.sh --web`，跑 `frontend / frontend-types / frontend-tests / frame / docs / scripts`，实跑 ≥4 项，`full=0 web=1`）只能换静态。全量章补写 `web=0`，两类章互相不会误认。
- 新增 `deploy_220.sh --web-only` 与 `release_220.sh --web-only`：不传二进制、不重启，前置条件是 web 章 + 章上提交与 `--git` 一致 + 远端现役 `sha256(ostium-webserver)` 与部署记录上一条 `bin_sha256` 逐位相同；上传后写 `static/web-git.txt`、历史行记 `mode=web` / `web_git=` / `bin_bytes=reuse`，`web-only` 下不跑备份轮转与真回滚。孤儿清理豁免名单扩到 `web-git.txt`，否则它每轮都被当孤儿删掉。
- `/api/version` 增 `web_git`（读 `<web_root>/web-git.txt`，trim、空值按无，含两个单测）：`git` 是「二进制由哪个提交构建」，`web_git` 是「静态页是哪个提交」。概览页版本脚注相应改成 `git <9> · 前端 <9> · 静态页 <8>`，`LandscapeVersionInfo` 补 `web_git`，老后端缺字段时不显示该段。
- 新增 `scripts/test_deploy_guards.sh` 并挂进 `scripts` 门禁：桩掉 `sshpass`、在临时目录造章与部署记录，跑同一个 `deploy_220.sh`，覆盖 7 条路径（无章 / 全量章借口 web-only / web 章只跑 3 项 / 章上提交不是 HEAD / 现役 sha 与记录不同 / 记录里读不到 bin_sha256 / 两者都成立时放行）。删掉任一前置判断，对应用例立刻变红。
- **同批修掉一个存量缺陷**：`static_audit_body` 的引用闭包只从 `index.html` 取根，而后端自己吐的 `/api/docs` 页面引着 `/scalar/standalone.js` 与 `/scalar/style.css`，这两个文件从来不在 `index.html` 里 → 一直是「孤儿」，第一次开 prune 就被删（`PRUNED 2`，9432K→5500K），文档页白屏。修法：引用根改成文件集（`index.html` + `curl /api/docs` 抽出的 `(src|href)="/…"`），孤儿分支对 `scalar/*` 再补硬豁免。修后重跑 `PRUNED 0`、目录 9432K→9432K。核验口径同步更正：`/ui/scalar/*` 是 SPA 回退、永远 200 + index.html，要看 `/scalar/*`。
- 220 实测（提交 `e1283898`）：全量链章 `full=1 web=0 gates=17` 03:53:44Z → bin 72,564,272 B / sha256 `c5c755ec…` → 部署 04:11:53Z，章到部署 **18m09s**；web-only 链 `full=0 web=1 gates=6` 04:17:34Z → 04:19:34Z，**2m00s**，记录 `mode=web bin_bytes=reuse bin_sha256=c5c755ec… api_verify=bin-reused backup=-`。线上 `/api/version` = `26.14.13 / git=e12838988 / web_git=e12838988`，`web-git.txt` 10 B。概览页版本脚注两档机侧读数均 `git e12838988 · 页面 e12838988 · 静态页 724a76f2`（脚注高 18、横向溢出 0、无控制台报错）。
- 判死「按轮数攒着编」「web-only 也写全量章」；降级：web-only 不跑 `--rollback-test`，静态回滚仍走 `static.prev`。判据进 `LANDING §6.56`。
- 发布：tag `v26.14.13` 打在 `f479db59`，GitHub Actions `Build and Release` 全绿，Release `v26.14.13`（正式版）22 个资产，含 `ostium-webserver-x86_64` 63,171,248 B、`static.zip` 2,911,986 B、`ostium-update.json` 1,460 B、`SHASUM256sum.txt` 1,979 B 与六架构各两档（含 `-static`）。CI 产物与 220 上那份本机构建不是同一个二进制（CI 不带 LTO fat），互不替代：机上仍是本机构建的那份，Release 资产供自更新通道使用。
## 26.14.12 — 2026-12-30

### `/speedtest` 按 T5 单功能页骨架收口，顺带把「失败弹两条、第二条是 [object Object]」修掉（N68）

- 旧页 899 行、两张 `pg-card` 上下堆：iperf3 六个字段加两个动作全摊在页面、WAN 的读数与三条 URL 和历史表挤在另一张卡里，页头只有标题、主色键埋在砖里。`PAGES.md` 归它 T6「可视化」，但 `#f-t6` 是拓扑全图，本批按 `#f-t5`（单功能页）落地：页头 = 标题 + lede + 次键「测速参数」+ 唯一主色「开始测速」+ 刷新时刻；段 1「最近一次」`kv` 读数砖（`big` 40 下行 / `mid` 26 上行与延迟 / 19 号时刻，gap 40）、空态分「没测过 / 正在测 / 上次失败」三句；段 2「历史」行表六列 190/120/120/100/120/120 加空 label 尾列吃余宽，段头 note 写「内存里只留最近 5 次」；段 3「iperf3 局域网」只留状态行与上次结果，服务器 / 客户端 / 参数各收进 560 弹窗（字段行 70、输入 40）。
- **段 2 容器改判**：第一版照清单页用 `pg-sec--list` + `list-grow`，空态时 106 的内容被撑到约 700、砖内留白一大片、段 3 被顶到屏幕底；本页数据上限 5 条、没有滚动场景，改 `pg-sec--panel` + `is-flush` 按内容定高。
- **同批修失败提示双弹**：拦截器已按 `error_id + args` 翻好文案并弹过一次，再把 `response.data` 原样 reject；页面侧各有一份本地 `errorText()`，对对象调 `String()` 得 `[object Object]`，同一次失败弹两条。新增 `src/lib/http/error.ts`（`errorText()` 取后端 `message`；`notifyError()` 只在拦截器没弹过时补一条），拦截器 reject 前给错误体打 `displayed` 标记；`Speedtest.vue` 与 `Capture.vue` 改接共享实现，加五例单测。全仓仍有 10 页同一份复制粘贴，记 N69。
- 两处真机图上才看得出的问题一并修：测速参数弹窗控件固定 300 时三条 URL（46 字符）被截成「…?bytes={byt」，五行控件统一 `is-auto`（560 弹窗下 387）；服务器弹窗「开机自动启动」的说明挤在开关右侧 230px 里折两行，改成行下整行说明。改这一处时用整段替换误把同一段模板在段 1 里也插了一份，真机图照出后当轮撤掉。
- 220 读数（部署 `47a3e2959`，两档）：页宽 1600 / 1112、页头 56、表头 1596×36 / 1108×36、行 56、列轨道 190/120/120/100/120/120/722、文档横向溢出 0；段体 106 / 197 / 52（空态）、106 / 96 / 111（有数据）、118 / 96 / 111（段 1 带失败行）；弹窗 560、参数五行 70 控件 387 输入 40、服务器三行 70 控件 300、客户端六行 70 控件 300。真跑：WAN 68.0↓ / 26.5↑ / 6 ms；iperf3 220 → 自身 `br-lan` 14880.2 Mbps、重传 0、18.60 GB、10.0015 秒（回环，不作带宽结论）。
- 判死「iperf3 表单常驻页面」「历史行加删除 / 清空动作」「本页加搜索框」；降级三条（iperf3 回环非同机跨机、`server.last_error` 被 WAN 与 iperf3 共用只在段 1 展示、失败原因保留到下一次成功测速）。判据进 `LANDING §6.55`；`PAGES.md` 的 T6 归类与 §6.54 同一笔未决。
## 26.14.11 — 2026-12-30

### `/capture` 按 T2 清单骨架收口，抓包真跑起来还照出两处缺陷（N67）

- 这一页 634 行、一直留着旧 `pg-card` 形态：页头在砖外、工具条在砖外、表头没有左内距、行高按内容撑。按帧 `#f-t2` 改成「页头两枚按钮 + 砖内 58 高 chip 工具条 + 表头 36 + 行 56」：`pg-head` 里标题 + lede（写产物目录）+ 刷新时刻 + 唯一主色键「开始抓包」；砖内四枚 chip（全部 / 抓包中 / 已完成 / 失败，计数随现场）+ 右缘 meta「按开始时间倒序 · 显示 shown / total」；`ListTable density="line"` 七列（时间 180 / 接口 120 / 过滤 · 备注 1fr / 时长 100R / 大小 100R / 状态 120 / 操作 200R）；行上只有 `停止` / `下载 pcap` / `删除`，`下载` 停止后才可用；失败记录的 `last_error` 从列里挪到砖底一行一条。
- 启动参数从页面常驻改成 560 弹窗（接口 / 过滤表达式 / 时长（10–3600 秒）/ 备注 四行 T4 字段行，footer 取消 + 主色「开始抓包」）。帧的页头只有两枚按钮、主色键只有一枚，常驻表单会造出第二个入口并把砖的第一屏让出去。
- **同批修字段行的第二处作用域**：弹窗里量到 `form-row h=50`／`form-ctl w=300`（页面里是 70／300），因为 `v0-form.css` 的 21 条规则都挂在 `html[data-skin="hig"] .pg-page .form-*`，而 `NModal` 挂在 body 下不在 `.pg-page` 内。前缀去掉 `.pg-page`（`@media ≤1520` 段一并改），复核 `.pg-page` 外只有本弹窗用这套标准件。
- **真抓包全链照出两处空态看不见的缺陷**：接口下拉里混进 `/sys/class/net/bonding_masters`（sysfs 控制文件，不是网卡目录），而且**默认选中它**——`tcpdump` 的 systemd 单元永远进不了 `active`，记录直接落成 `failed`（`duration 1`、`size 0`）。修法：`read_ifaces_in(root)` 跳过没有 `address` 的条目；排序先按状态（`up` > `unknown` > `down`）再按主口 / 虚拟口（`ens/eth/enp/eno/enx/ppp/wg/wlan/wlp/bond` 在前，`br-/docker/veth/virbr/lo/tun` 垫底）——第二层是因为 220 上同为 `up` 的还有 docker 网桥 `br-5e9bc0f33e57`，默认口落在桥上抓到的是容器间流量；前端 `defaultIface()` 优先第一个 `up` 口，两条各有一例单测（临时目录造控制文件 + 四个网卡目录）。
- 220 读数（部署 `c85fa120e`，两档）：砖 2232 / 1112 宽、工具条 58、表头 36、行 56、chip 30 × 4、页头主色键 1、文档横向溢出 0；弹窗 560 宽、四行字段 70、控件 300（过滤行 387 自适应）、输入 40。真抓包链在 2560 档跑一遍：`ens18` 上 `抓包中 / 2 秒 / 116.0 KB` → 停止后 `已停止 / 4 秒 / 126.3 KB`（chip 已完成 1 / 抓包中 0）→ 删除后空态、meta `0 / 0`、四枚 chip 全 0，跑完即时删掉还原现场。
- 判死「启动参数常驻页面」与「本页保留搜索框」；降级三条（时长闭集 10–3600 不开放不限时、`down` 口仍列出但选它会失败并显示 `last_error`、错误只到「单元未进入 active」这一层不读 journal）。判据进 `LANDING §6.54`；`PAGES.md` 把本页归 T6「可视化」与 `#f-t6` 形态不符，改口径登记未决、本批不动。

## 26.14.10 — 2026-12-30

### 平台应用的接线与影响面：三张卡不再「读不到」（N3-d）

- `/apps/manage` 的七张卡里有三张（AdGuard Home / Mosquitto / Docker）连着调 `GET /apps/{kind}/impact` 与 `…/connection` 一律 400：两个 handler 都走 `resolve(&kind)`，而 `AppId::from_key` 只认四个核心应用。界面 `catch` 成「读不到 / —」不崩，于是「谁在听、谁指着它」永远说不清，停用前的后果也没法摆给用户看。
- 新增 `apps/mod.rs::resolve_any(kind)`：四个核心 + 三个平台都算已知应用，只服务这两个只读口子；`resolve()` 原样保留，启停 / 配置 / 内核这些「必须真是核心应用」的路径不受影响。两个单测钉住边界——`every_manage_card_is_a_known_kind` 与 `platform_kind_is_not_a_core_app`。
- `connection.rs::process_names` 从 `AppId` 改成 kind 串，补 `AdGuardHome` / `mosquitto` / `dockerd` + `containerd`；入口仍只来自 `ss` 真监听、按进程归属。平台应用没有自己接管的出口网卡，`egress` 返 `{"supported":false,"reason":"platform_app_has_no_egress_iface"}`，界面按既有文案写「不参与出口」。
- `impact.rs` 新增 `preview_kind(state, kind)`（`preview(AppId)` 删掉，不留两条入口）：核心应用仍从能力清单取端口与网卡；平台应用的端口取 `ss` 此刻的真监听（Mosquitto 端口可改，抄常量会在改完后判错），网卡只有 Docker 的 `docker0`——FLOW 把它当出口网卡时，停 Docker 就断那条流。静态 NAT 命中仍走同一份 `nat_hits_app`。
- 判死「给平台应用也建能力清单条目」：`AppId` 闭集是给「有 profile、有启停、有内核版本」的应用用的，塞进去会让 `is_proxy_app` / `impact_ifaces` / 内核升级这些按闭集写的判据全部重审。缺的是一条按 kind 的判断，不是一张清单。
- 降级三条：平台应用 `pending_restore` 恒 0（不走停用前置的置灰/回放）；没起来的平台服务入口为空、界面写「未监听」；本机未装 AdGuard / Mosquitto 的现场只验到「不参与出口 + 引用 0」这一步。
- 同一次取证抓到并修掉：「资源」栏对运行中的平台应用写「未运行」。`/api/v1/apps` 里三者 `running` 都是 true、`resource` 都是 null（面板不采平台服务的 CPU/内存计数），前端 `resourceText` 把 `!running || !resource` 归成一句「未运行」，同一张卡上就出现「资源 未运行 / 入口 3000 在听」。改为运行中无资源行时写「未采集」（`apps.resource_uncollected`，中英各一条），未运行才写「未运行」。
- 220 读数（部署 `5e1ea20be`，两档同值）：14 条 `impact`/`connection` 全 200（含原本 400 的六条），其余 4xx 只有注入 token 前那 1 条 401 `/system/config/ui`；文档横向溢出 0。三张平台卡：AdGuard Home 入口 `3000 tcp、5353 tcp+udp · 仅本机`、Mosquitto `1883 tcp · 全部网卡`、Docker `41777 tcp · 仅本机`，出口均「不参与出口」、引用「无引用」；mihomo 读数不回退（`mihomo-tun · 接线在用`）。
- 判据进 `LANDING §6.53`。
## Unreleased — 2026-12-30

### 对象家页收口：T3 分区导航判死，「全部页面」改判目录级入口（N3-c，文档批无版本）

- 回帧核实 `f-t3`：页头只有 `crumb` + 状态点 + 拨号口径 + 刷新时刻 + 「看 24 小时」「编辑」两枚按钮，**没有页签条**；往下是读数带 150、中段 330（走向 / 健康）、端口表砖（表头 34 + 行 100）、选中行后出现的 420 面板。砖的 `.bh` 是阅读标题，不是导航。
- 据此判死两条派生口径：`PAGES.md` 的 T3 公式「页头对象栏 → 分区导航 → 现状 → 配置 → 规则 → 日志 → 危险区」，与「每个页面被对象家页收进分区后删兜底」的退场判据。52 页里 30+ 页（WireGuard / frp / 防火墙 / NAT / UPnP / DNS 四页 / 域名三页 / metrics 六页 / Geo 两页 / 电源 / 登录防护 / 抓包 / 测速 / 唤醒 / 全部链路 / 路由与转发 / IPv6 …）既没有对象行，帧也没给出口，按分区收编等于自造 30 多个页签。
- 改判：左栏底部那一行从「过渡期兜底」改判「目录级入口」——帧外新增件，按四问登记（帧只画 8 屏样例、没有对象行的页面需要唯一出口、复用 `navigation.ts` 的组 + 行、代价是页入口漏登记即不可达）。`PAGES.md` 的 T3 骨架按帧改写，并留「2026-12-30 修订：原写的分区导航帧里没有」。
- 实测（220 部署 `26.14.9`，两档各跑一遍）：目录视图 **44 行 = 44 个不同路径、0 空动作、0 落状态页、`docOverflow` 0**；树视图 20 行里 19 行换页、1 行是动作（`导出配置`）。
- 顺带抓到真缺陷转 N3-d：`/apps/manage` 单次加载有 6 次 400（`apps/{adguard,mosquitto,docker}/impact` 与 `…/connection`），`app_impact` 走 `resolve(&kind)` 只认四个核心 `AppId`；三张平台卡永远显示「读不到」，停用前的影响面说不清。界面不崩，但这不是「无数据」。
- 适用范围钉清：判死只针对有帧的对象家页（链路族 `/links/:id` 现状即帧形、本来就没有页签）；应用家页 4 页（同一 `AppDetail`）在帧里没有对应屏，现有顶部胶囊分区（设置 / 规则 / 配置 / 运行 / 日志 + mesh 三页）保留现状并登记为「无帧对象家页」，是否出帧列未决 1 条、附建议（出帧，理由：同一骨架给两种形体等于让「同骨架共用一套排法」作废，且页签把「停用它影响谁」藏到别的页签）。
- 文档：`LANDING §6.52`（判死四问、44 行清单、两档读数表、降级两条）、`PROGRESS` 历史条与当前待办、`TODO` N3 收口 + 新增 N3-c / N3-d 两行；TODO 头部合计口径改为可核对（118 = 0+37+64+9+7+1），原「待办 115」与同句「待开工 6」本身不自洽。
## 26.14.9 — 2026-12-29

### 接口行与桥行按对象落到接口清单的对应口（N3-b，`git=669242dd8`）

- 左栏 `接口 · 物理` 的网口行与 `链路` 组的 `br-lan 桥接` 行原先都落 `routes.net-settings` 且不带对象：点 `eth0 · 2.5G` 到的是「全部接口」清单，页里默认选中第一行；左栏唯一的 `on` 态只认第一个命中，亮起来的是 `br-lan`——与 N3-a 同类的「同一路由名挂多行，`on` 态必须比参数」。
- 对象改放进查询串（`routes.net-settings` 的 path 没有段参数，`router.push({ params })` 会被 Vue Router 丢掉）：`RailRow` 增 `query?`，`railRowMatches` 增第 5 参 `routeQuery` 逐项比较，行带 `query` 而页面没带该查询串时不命中。判据仍在 `object_tree.ts` 一处。
- 接口行的 `query.iface` 只认接口名（`link-diagnostics` 的 `facts.name`），不带 `· 2.5G` 标签后缀；桥行 `query.iface = 桥名`。
- `NetSettings.vue` 的 `?iface=` 从「setup 时读一次 `window.location.search`」改成跟 `route.query` 走并补 `watch`：SPA 内换行不重新 mount，原来只认第一次。
- 新增 `src/router/rail_query.test.ts` 6 例：点 `eth0` 只亮 `eth0` 行、点 `br-lan` 只亮桥行、无 `?iface=` 两行都不亮、`iface=eth` 前缀不命中、两行同落一页、`params` 与 `query` 同时须都相等。证伪：把 query 判据短路成 `if (row.query && false)` → 5 例红，恢复即绿（全量 35 文件 240 例）。
- 220 真机（`26.14.9 / git=669242dd8`）两档一致：裸 `/net-settings` 左栏 `on` 0 行、清单 11 行、默认选中 `ens18`、`docOverflow` 0、console 0 错；点左栏 `ens19` 落 `?iface=ens19`、左栏只亮 `ens19`、表单 `ens19`；点 `br-lan 桥接` 落 `?iface=br-lan`、只亮 `br-lan 桥接`、表单 `br-lan`。
- 判死「给接口开 T3 家页」：帧里没有这一页，接口对象的事本来就在 `/net-settings` 的字段行里，另开一页是同一批字段的第二份排印加第二处可改同一份配置的入口。依据、落点表、与设计不同一条（清单页上左栏可以没有 `on` 行）、降级两条进 `LANDING §6.51`。

## 26.14.8 — 2026-12-29

### 规则三行各自一页：`/rules/:scope` 与 `GET /apps/rules`（N3-a，`git=5f9faf3b2`）

- 定稿左栏底注是「对象就是目录：点谁，进谁的家页」，而规则三行（直连 / 代理 / 阻断）原先共落 `/flow`——同一路由名，左栏的唯一 `on` 态判据只认第一次命中，点「阻断规则」看到的是「直连规则」被选中。三行改落 `/rules/direct|proxy|block`，一页一组。
- 规则清单不是 `/flow` 的对象：`/flow` 说的是「谁在分流（入口规则 → 出口）」，内核配置里的规则条目是另一件事。后端新增 `GET /apps/rules?scope=direct|proxy|block`，返回 `{kind, file, scope, total, counts, shown, truncated, items[]}`（上限 500 条），非法 `scope` 回 400。
- 解析改成「先出 `RuleItem` 列表，再由列表出计数」，`/readouts` 与 `/rules` 共用同一份：mihomo 取 `rules:` 段每行（先剥 `,no-resolve` 尾标，目标取末个逗号后的词），sing-box 取 `route.rules[].outbound`，`action: sniff` 与 `route.final` 不计数。规则的归类闭集由 `RuleScope::of_target` 判定，两个内核同一口径。只被单测使用的两个薄包装函数加 `#[cfg(test)]`——不让线上留一个只有测试会走的入口（clippy 的 `dead_code` 会直接红）。
- 左栏唯一 `on` 态抽成 `object_tree.ts` 的 `railRowMatches(row, routeName, routeParams, activeMenu)`：动作行永不 on、路由名要对上、行上带 `params` 时必须逐个相等。组件只取第一次命中，判据只有一处。
- 新增 `landscape-webui/src/router/rules_rail.test.ts` 6 例：三行落点两两不同、`scope` 闭集齐全、三行都带 `rules` 读数、阻断页只点亮阻断行、路由参数缺失时三行都不亮、动作行永不 on。证伪：把阻断行的 `scope` 改成 `direct` → 3 例红，恢复即绿（全量 234 例）。
- 220 真机（`26.14.8 / git=5f9faf3b2`）两档一致：`/rules/direct` 表头五列（序位 / 类型 / 匹配 / 去向 / 归类）、表头高 36 内距 16、行 56、`docOverflow` 0、console 0 错；mihomo `config.yaml` 共 93 条，直连 76 / 代理 16 / 阻断 1，左栏三行读数 76 / 16 / 1 与页内 chip 同数；从左栏点「代理规则」「阻断规则」落 `/rules/proxy`、`/rules/block`，标题与点亮行逐条对上（每次只亮一行）。判据进 `LANDING §6.50`；降级两条：只读清单不可增删改、截断上限 500 只对超长配置生效。

## 26.14.7 — 2026-12-29

### 应用卡片设置入口收口：七类应用都有落点，不再有空动作（N6，`git=bd9849baa`）

- 卡片的「详情」按钮只覆盖 mihomo / sing-box / tailscale / zerotier 四个 `APP_ROUTE`，AdGuard / Mosquitto / Docker 三张卡点下去 `router.push` 拿不到路由名，什么也不发生。按钮改叫「设置」，落点表补到七类：三个非核心应用落各自功能页（`/adguard`、`/mosquitto`、`/docker`），不另造设置页——它们的配置本来就在那几页里改，再造一份表单就是两处可改同一份配置。
- `APP_ROUTE` 与 `object_tree.ts` 里的 `APP_ROUTE_ALL` 是同一张表的两个副本（4 条与 7 条，卡片读前者、左栏读后者），补一类只会有一张被想起来。合并为 `navigation.ts` 的七条 + `appRouteOf()`，卡片与左栏同读。
- 按钮的 `v-if` 直接判 `appRouteOf(kind)`：表里查不到就不出按钮，空动作从结构上消掉，不靠「点了没反应」被人发现。
- 新增 `landscape-webui/src/router/app_route.test.ts` 6 例：七类闭集、徽标表与路由表认同一组应用、一类应用一个落点、未知 kind 返 `undefined`、导航「应用」组子项恰为四个常量页且全树无动态标记。证伪：把 `adguard` 键改坏 → 2 例变红，恢复即绿。
- 220 真机（`26.14.7 / git=bd9849baa`）两档一致：卡 7 张、`.app-btn` 21（每张 停用 / 设置 / 卸载）、`docOverflow` 0、console 0 错；七张「设置」逐个点，落点与页标题逐条对上（`/apps/mihomo`·mihomo、`/apps/sing-box`·sing-box、`/adguard`·AdGuard Home、`/mosquitto`·Mosquitto、`/apps/tailscale`·Tailscale、`/apps/zerotier`·ZeroTier、`/docker`·Docker 管理），空动作 0。侧栏停启对照（停 ZeroTier 再启用，两次都 200）：组头 `应用 · 运行 7 → 6 → 7`、左栏恒 20 行、导航「应用」组四项一字不动。判据进 `LANDING §6.49`；降级两条：只验入口与落点、不验页内可改；停启对照只用一个不载货的应用。

## 26.14.6 — 2026-12-29

### `/links` 补「虚拟私有」与「容器网段」两类行（N53，`git=7c18466e7`）

- 帧 f-t2 的 L340–367 两行此前在清单里没有：`Tailscale 出口 / 虚拟网 · 4 节点 · 出口节点 1 / 虚拟私有`、`Docker 网桥 / docker0 · 3 容器 / 172.17.0.0/16 / 容器网段`。§6.35 的覆盖表曾把两行记成「无后端源」，实际字段都在既有接口里——`/apps/tailscale/status` 的 `peer_count` / `online_peers` / `prefs.exit_node_id`，`/docker/networks` 的网络对象 `iface_name` / `containers` / `ip_info`。两个接口都是既有路由，没有为这两行新增后端接口。
- 行组装收在 `landscape-webui/src/lib/links/extra_rows.ts` 的 `subnet_text` / `docker_bridge_rows` / `tailscale_sub_parts`，视图只喂数据不拼字符串，12 例单测。
- **首轮取证照出两处口径错误**，同批修：① 后端 `convert_network` 对所有网络都拼 `br-{id[..12]}` 当接口名，连 `host` / `null` / 无 driver 的内置网络也给出 `br-72cc3466000e` 这类本机不存在的接口，清单照着出了两行假行——改为 `pick_iface_name()` 先按 driver 判（只认 `bridge` / `macvlan` / `ipvlan`），再用 `get_interface_index_by_name` 验接口真实存在，4 例单测。② 前端把「数组第一个网桥」当帧上的「Docker 网桥」，现场第一个是 `br-13620f6862c6`、`docker0` 被挤到第四行且缺网段——改为 `docker0` 固定占帧位并取帧名，其余按接口名升序带网络名，现场没有 `docker0` 时任何行都不套帧名（2 例单测）。
- 220 真机（`26.14.6 / git=7c18466e7`）两档一致四行：`ens18 / 静态 · ens18 / 静态地址`、`Tailscale 出口 / 虚拟网 · 3 节点 · 出口节点 0 / 虚拟私有 / 2 台`、`Docker 网桥 / docker0 · 0 容器 · 172.17.0.0/16 / 容器网段 / 0 容器`、`Docker netdata_default / br-5e9bc0f33e57 · 1 容器 · 172.19.0.0/16`；`未知` 0、`doc_overflow` 0、console 0 错。质量两列照帧第二行样式写「— 未探测」（虚拟网与容器网段没有探测源），`tailscale0` / `docker0` 不在 `interfaces/all_old` 清单里故吞吐恒 0。判据进 `LANDING §6.48`。

## 26.14.5 — 2026-12-29

### 门禁：`Code Quality Check` 的前端类型检查补上类型生成（N66）

- `frontend-format-check` 从 N63 起三个提交都是 failure，日志是 `Cannot find module '@landscape-router/types/api/schemas'` 加一串 `TS7006`。该 job 只 `pnpm install` 就 `vue-tsc`，而 `landscape-types/src/api` 与 `openapi.json` 都被 gitignore——干净 checkout 上没有类型包，那一串隐式 any 是模块缺失的连带，不是真类型缺陷（照单条报错修 `RoutingForward.vue(141,8)` 修完仍红，就是修错层级）。
- 新增 `openapi-spec` job：`setup_ubuntu_build.sh` + Rust 1.98.0 + `cargo test --locked -p landscape-webserver export_openapi_json -- --ignored --nocapture`（与 `build-and-release.yml` 的 `linux-build` 同一条命令），spec 上传 artifact；`frontend-format-check` 改 `needs: openapi-spec`、下载 artifact 到 `landscape-types`、`pnpm --filter @landscape-router/types generate`，之后才 `format:check` / `vue-tsc` / `vitest`。
- 本地同源复现：WSL `/home/tyler/ostium`（`3908597d`）跑 `gen_ts_bindings.sh --force`（`exit=0`，`orval` 生成成功）后再 `vue-tsc --noEmit`，`exit=0`、输出 0 行——内容本来没有类型错，缺的是生成步骤。
- 复跑结果：`Code Quality Check` run 52513177768 八个 job 全部 success（6m16s），含新增 `openapi-spec`；从 `3908597d` 到 `45970bb4` 只补生成步骤，同一份代码即转绿。

### 左栏链路组按帧补形：运营商 / 额定带宽进配置，LAN 与桥行落齐，徽标改按对象给（N65，`git=53c6e0bfd`）

- 帧 f-t2 的「链路 · WAN / LAN」四行是四个**链路对象**，不是四个网口：`WAN1 电信 1000M / 862↓`、`WAN2 联通 300M / 待机`、`LAN 192.168.10.1 / 34 台`、`br-lan 桥接 / 4 口`。此前链路组只出两行真值，行名只能拼端口名——`WanLinkConfig` 里没有运营商与额定带宽。按「补后端接口、不降级」的做法加 `isp: String` 与 `rated_mbps: u32` 两列（`#[serde(default)]`，doc 明写「纯展示、0=未填、不是协商速率」；`MAX_ISP_CHARS=16`、`MAX_RATED_MBPS=100_000`，`validate()` 校验 trim 后字符数、禁控制符、`0` 合法），配套 DB entity、迁移 `m20261229_090000_wan_link_isp_rated`（`has_column` 探列、默认 `""`/`0`）与 `tables/wan_link.rs`，九处结构体字面量逐个补齐。
- 前端新建 `landscape-webui/src/lib/rail/link_rows.ts`：`wan_link_label`（备注名 → `WAN{link_chain_id}` + 运营商 + `{rated}M` 缺段不出 → 端口名兜底）、`format_rated`、`wan_link_active`（与后端 `active()` 同口径：PPPoE 只认 v4，以太网 v4 或 PD 任一启用）、`wan_reading`（在跑给吞吐 / 未启用给 `待机` / 启用但没采到吞吐不出数）、`lan_label`、`bridge_label`、`bridge_port_count`（`controller_id` 同源，不读 `brif`）、`pick_ipv4`、`wan_badge`，18 例单测。左栏 `wanRows` / `lanRows` / `bridgeRows` 三个 computed 接上，`loadLanIps()` 与对象刷新同 15s 节拍，`readingOf` 加 `wan-link` 与 `bridge-ports` 两分支。
- **徽标按对象给，不按端口名截断**：链路行取链路槽号 `W1`，LAN 行固定 `LA`，桥行固定 `BR`；接口行才用端口名前两字（`en`/`et`/`wf`）。此前三行都取端口名，机侧出现 `[en] WAN1 电信 1000M` 与 `[BR] LAN 192.168.5.1` 的错位，这一处是真机截图才照出来的。
- `LinkSettings` 新增「0 · 线路标识」节（运营商 + 额定带宽 Mbps），并入 `changeKeys`/`linkDirty`/`save()`；现场这两段就是经这条入口写进 220 的。
- 220 真机（`26.14.5 / git=53c6e0bfd`）：`[W1] WAN1 电信 1000M => 767K↓`、`[LA] LAN 192.168.5.1 => 0 台`、`[BR] br-lan 桥接 => 0 口`、物理组 `[en] ens19 => 0`，18 行 / `未知` 0 / `doc_overflow` 0、两档 `rail_w 288` 一致；`services/wan-links` 写入回读 `("", "电信", 1000, 1)`，`/status` 仍 `running`。与帧不同的四处都是现场事实（只一条 WanLink 故 3 行 vs 4 行、站点地址 `192.168.5.1`、`br-lan` 无载波 `0 台`/`0 口`、`767K↓` vs `862↓`）。判据进 `LANDING §6.47`；降级两条：`待机` 形态在本现场不可达（造它要关掉承载管理口的 v4、切断取证通道）、`isp`/`rated_mbps` 只到配置与展示层不进数据面。

## 26.14.4 — 2026-12-29

### 左栏对象树六行真读数（N60）、220 运行级回读（N61）、平台应用合并（N62）、Docker 落齐（N63）

- 左栏「应用 · 运行 5」与「规则 · 3 组」原先只有两行有源、其余五处不出数（`§6.41` 曾按「后端没有字段」判死）。这批把判死推翻重做：新增 `GET /api/v1/apps/readouts` 一个聚合接口，主出口内核由后端按帧序（`mihomo` → `sing-box`，取第一个已启用且配置存在者）选一次，前端不重复实现；规则三类按内核形态分派——mihomo 只认**顶层** `rules:` 段（`proxies` / `proxy-groups` 也是 `- ` 开头，一并吃会把节点当规则）、剥掉 `,no-resolve` 尾标、按最后一个逗号取目标，`DIRECT` 记直连、`REJECT*` / `BLOCK*` 记阻断；sing-box 读 `route.rules[].outbound`、跳过 `action` 类规则、`route.final` 不计入三类。
- 内存不另开口子：`GET /apps` 的 `resource.memory_bytes`（systemd `MemoryCurrent`）本来就在返回体里，左栏直接取；并且**只对 mihomo / sing-box 取**——`resource` 覆盖全部 systemd 服务，无条件读会把 AdGuard / Mosquitto 行写成 MB。
- AdGuard 拦截面新增 `GET /api/v1/platform/adguard/stats`（本机 `curl -u admin:<pwd> 127.0.0.1:3000/control/stats`）；清单 `Manifest` 补 `admin_password`（安装时沿用上一份口令，升级不丢）。老装机没有这份口令时回 `available:false` 并带原因，界面退回运行态，不编数。
- Mosquitto 订阅数新增 `GET /api/v1/platform/mosquitto/subscriptions`（`mosquitto_sub -t $SYS/broker/subscriptions/count -C 1 -W 3`，无 `-v` 所以输出就是裸数字）；安装参数表补 `mosquitto-clients`。关闭匿名访问时回「没有可用于读 $SYS 的口令」。
- 拓扑节点数：新增 `lib/topology/node_count.ts`（接口节点 + 核心 1，接口为 0 时不冒充有节点），与拓扑页画布共用同一构图口径，不抄第二处。
- 判据与机侧读数进 `docs/design/v0/LANDING.md §6.42`，并就地标注 `§6.41` 的五条降级已推翻（原文保留）。
- 220 真机回读（`26.14.4 / git=122dcb6d3`）：左栏「应用 4 / 应用 · 运行 4 / 规则 76·16·1 / 拓扑 10 节点」与接口逐项一致（`/apps/readouts` → `direct 76 / proxy 16 / block 1`，`/apps` → 97MB / 79MB）。真机暴露并修复两处：应用目录读取失败被静默成「应用 0」（`apps_catalog` 加 `error` 态、失败 400ms 重试一次、左栏出「未取到」）；拓扑页页头按 `devs.length` 少算路由核心那一个节点（改用 `topology_node_count`）。判据进 `LANDING §6.43`。
- **`GET /apps` 补到现场六条（N62，`git=bde3ab5fa`）**：`list_apps()` 只转 `AppId` 闭集四条（mihomo / sing-box / Tailscale / ZeroTier），而 AdGuard Home 与 Mosquitto 在 platform 域安装维护——两台在 220 上都装着在跑，界面却不出行，N60 补的拦截率与订阅数因此没有落点。两个 platform 模块各加 `apps_entry()`（字段与闭集四条对齐：`kind` / `name` / `summary` / `configured` / `ready` / `enabled` / `installed` / `running` / `listening` / `version` / `resource` / `minimal` / `probes`），`status_snapshot()` 改 `pub(crate)`，`list_apps()` 末尾按同一份列表合并；读数不进 `/apps`，拦截率与订阅数仍各走各的 stats 接口，同一个数字不在两处各算一遍。真机：chips「应用 6」、组头「应用 · 运行 6」，应用行 mihomo 97MB / sing-box 79MB / adguard `0% 拦` / mosquitto `0 订阅` / tailscale 2 节点 / zerotier 运行，`/apps/manage` 六卡。与帧的三处数值差（`0%` vs `62%`、`0 订阅` vs `12`、六行 vs 五行）是现场决定，判据进 `LANDING §6.44`；同时推翻 `§6.43` 三条错判（AdGuard/Mosquitto 并非未安装、「老装只能重装才能读拦截率」、`220 没有 broker`）。
- **`GET /apps` 补 Docker，帧应用组第五行落齐（N63，`git=3bbd1a4de`）**：Docker 是容器运行时，既不在 `AppId` 闭集也不在 platform 域，`/apps` 走完前面六条仍少这一行；而左栏 docker 分支、`/docker/containers`、`docker/host.rs` 的事实读取在 N59 就都在，缺的只是「对象不存在」。`docker/host.rs` 加 `pub(crate) apps_facts()`（`HostFacts` 字段在模块内 private、`/host` 需 `State<LandscapeApp>` 而 `list_apps()` 无 State，`status()` 不能直接复用），`docker/mod.rs` 加 `apps_entry()`，`apps/mod.rs` 追加第三条；容器数不进 `/apps`，仍由 `/docker/containers` 给。同批发现在真机上的 N62 缺陷：概览应用砖「应用 10 · 在跑 8」，AdGuard / Mosquitto / Docker 各占两格（`/apps` 补齐后 `appCells` 仍无条件 push 这三条；字面值全对，所有值闸都绿）——`appCells` 改 Map 按 kind 收口，Docker 格改 `N 容器` 与左栏同口径。真机（`26.14.4 / git=3bbd1a4de`）：chips「应用 7」、组头「应用 · 运行 7」，七行含 `docker 1 容器`，概览「应用 7 个 · 7 在跑」、`Docker 1 容器`，`/apps/manage` 七卡；`1 容器` vs 帧 `3 容器` 是 220 只有 netdata 一个容器的现场读数，不造假。判据进 `LANDING §6.45`；推翻 `§6.44` 的「Docker 行单独一批、容器数走 compose 口径」。
- **左栏「接口 · 物理」组四行「未知」清零（N64，`git=48a81b122`）**：这一组原先用 `isPhysical()`（`!isBridge && dev_kind!=='vlan' && !/^ppp/`）按名字猜硬件口，把 `mihomo-tun`、`tailscale0`、`ztad7qb777`、`veth1544457` 四个虚拟口收进来，四个都没有端口读数，于是整组四行都写「未知」。成员判据改成后端 `link-diagnostics` 的 `physical`（`/sys/class/net/<n>/device` 是否存在）单一来源，猜法整套删除；诊断没取到时这一组为空，不退回猜法。链路行改由 WanLink 对象生成（`label = name || attach_iface_name`），物理组让开已被链路占用的 ifindex——一个 ifindex 在左栏只出现一次，链路行优先（同 N63 那类「同一对象两行」的缺陷，新增 `duplicate_ifindex` 闸与单测兜住）。端口读数三档：`speed_mbps`+`duplex` → `1G 全双工`；否则 sysfs 差分吞吐 → `807M` 形态；都没有就不出数，不写「未知」（帧里没有这个值形态）。
- **端口吞吐在后端补 sysfs 差分，不借 eBPF**：`link-diagnostics` 加 `rx_bps` / `tx_bps` / `rate_window_secs`，`poll_once()` 每 15s 与上一轮 `statistics/rx_bytes|tx_bytes` 差分（纯函数 `rate_deltas`，含计数重置/单方向归零不出数、静止口给 0 的单测）；`snapshot()` 只搬上一轮算好的速率，不在请求里现算。eBPF 的 `iface_stats` 只覆盖挂了 `clsact` 的口（220 只有 `ens18` 与 `br-lan`），「没有条目」不等于「没有流量」——§6.45 之前按这条设想给虚拟口补数是判死方向错，本批推翻。`ethtool` 改为可选查询参数（缺省仍调），左栏常态刷新传 `?ethtool=false` 只读 sysfs，不再每次起十来个 ethtool 进程；轻量采样的 note 从「ethtool 不可用」改成「本次采样未调用 ethtool」，不把「没做那一步」写成故障。
- 220 真机（`26.14.4 / git=48a81b122`）：接口组只剩 `ens19 0` 一行、链路组 `ENS18 11.6M↓` / `br-lan 0 台`，左栏 19 行 18 读数、`未知` 0 个，chips 全部 19·链路 1·设备 2·应用 7；`link-diagnostics?ethtool=false` 回 10 个口、`physical=true` 只有 `ens18`(idx 2) / `ens19`(idx 3)。与帧的三处差是现场事实：接口组 1 行 vs 帧 3 行（只有两个硬件口，`ens18` 被 WanLink 占作链路行）、帧 L21「1G 全双工」在 virtio 机上取不到 speed/duplex（落第二档）、`ens19 0` 是空转口的真实 0 bps。判据进 `LANDING §6.46`，降级两条（端口读数与 WAN 行不同源不同窗口、协商速率形态本现场不可达）。

## 26.14.3 — 2026-12-27

### M3：双机 HA 的健康检查（`vrrp_script`）与单播对端（`unicast_peer`）

- 缺口对上版写在边界里的两条：① 没有 `vrrp_script` 时 keepalived 只保证自己活着——Ostium 进程挂了、面板与业务都不可达，VIP 仍留在死机上，客户端一直被引到一台打不开的机器；② 组播 VRRP 靠交换机放行 `224.0.0.18`，在禁组播的交换机上两台互相听不到，会**同时**持有 VIP（双主），比不配更坏。
- 健康判据只一条（`docs/design/ha-2026-12-26.md` §7）：`/usr/bin/systemctl is-active --quiet ostium.service`。不判业务端口、不判 WAN、不判 DNS——换端口、某条上行断、DNS 慢都不该让这台机器丢掉 VIP，把数据面的抖动接进选主会把「一台机器还能转发」变成「两台来回抢」。脚本落 `/etc/keepalived/ostium-health.sh`，权限 `0700`（`06` 的写入口是统一的，这里单独补一次），纳入启用事务与关闭清理：脚本、片段、unit 是同一组托管物，失败一起收回，关闭一起删除。
- **`track_script` 故意不带 `weight`**：带 `weight -30` 只是把优先级压低，对端优先级本来就更低时，死机照样持有 VIP；不带 weight 时脚本失败会把实例推进 FAULT，真的让位。这一条写在 AGENTS §11 里，避免以后有人按「惯例」补上 weight 把让位改回降权。
- 三值区间与默认（§7）：`interval` 2–30（默认 5）、`fall` 2–10（默认 3）、`rise` 1–10（默认 2）；`timeout` 取 `min(3, interval - 1)`——keepalived 要求 timeout 小于 interval，写死 3 秒会让 `interval=2` 每次都超时。开关默认开，关掉退回上版语义，界面当场写明「Ostium 挂了 VIP 会留在本机」。
- 单播对端（§8）：0–3 个 IPv4，非空时在实例里写 `unicast_peer { … }`，为空即组播。用途是绕过交换机对 VRRP 组播的封锁，不改选举规则。**两端必须配同一份列表**——单边配置等于单边听不到，界面把这句话写在反馈行；服务端无法验证对端是否真的活着，所以不得暗示「填了就生效」。对端不得等于本机接口地址或 VIP、不得重复、不得落保留段与组播段（`0/8`、`127/8`、`>=224`），这类输入一律 `400 ha.invalid`。
- 片段全局段写 `global_defs { script_user root; enable_script_security }`（仅健康检查开启时）：keepalived 2.3 起没有这两行就拒绝执行任何脚本，`keepalived -t` 报 `SECURITY VIOLATION`；只写 `script_user root` 或漏关键字时还会把 `track_script` 直接摘掉——关键字名是 `enable_script_security`，`script_security` 只出现在报错文案里。这是上机验收连撞两轮才定下来的形状，单测与静态拼装都看不出来。
- 健康脚本首行必须是 `#!/bin/sh`：keepalived 用 exec 直跑脚本，首行是注释时每次执行都报 `error 8: Exec format error`，脚本永远给不出结论，实例在 BACKUP/FAULT 之间反复抖动——VIP 看着「让出」了，其实靠抖动，不是判据。上机实证：脚本内容临时改成 `exit 1` 后 6s 内让出 VIP（interval 3 × fall 2），journal 出 `VRRP_Script(ostium_health) failed (exited with status 1)` 与 `Entering FAULT STATE`，脚本恢复后回 MASTER 且 VIP 回位；`systemctl stop ostium.service` 后 keepalived 仍在跑，0s 让出是因为 `systemctl stop` 同步阻塞覆盖了 6s 判定期、测量起点偏晚。
- 读数分开报（§7）：`role` 来自实例状态迁移，`script_state` 只取 journal 里**脚本自己的行**（`VRRP_Script(ostium_health) succeeded|failed`，取最后一条，别的脚本的结论不算）。「服务在跑」不等于「脚本判过」，两个字段各报各的，界面第三条脚注把这件事写死。
- 接口：快照加 `script_state` / `health_enabled` / `interval` / `fall` / `rise` / `unicast_peers` 与上下限、`health_script_path`；`POST` 收同名可选字段（全部有默认，旧客户端不传也能用）；`create` 事件文案带上健康参数与「组播 / 单播 → 地址」。启动复核加一条：开了健康检查但脚本不在，按配置重写一遍（片段里的 `script` 路径指空会让实例一直 FAIL，等于假配置）。
- 界面（设置页「网络」组 HA 卡）：表单加「健康检查」（开关 + 间隔/失败/恢复三个紧凑步进）与「单播对端」（回车添加、上限 3 个、非法输入不落值），预演清单同步多出「写健康脚本」「健康检查参数」「单播对端」三行；已配置现场加「通告方式」「健康检查」两行与第三条脚注。表单控件加 360 宽上限（不随卡片拉成长廊）；390 档标签改顶置、控件铺满，与 mDNS 卡同族。
- 界面修补（机侧对稿撞出）：凡会随内容变高的行都不能放进 `n-form-item`——它两行行高由标签定死，清单长到三行就溢出卡片底（1440 档被裁 88px，最后三行只露半行），窄档三值折行还会压到下一行（760 档健康检查叠在「单播对端」上）。本卡「健康检查」「单播对端」「将执行」三行改成同一 160 标签栏自排（`.ha-preview-row`），高度随内容长；预演说明行取稿页 `.form-feedback` 的 2px 间距（现场卡脚注仍是 6px，不混用）。稿页随之按实现读数改：表单行高 54（控件 32 + 反馈 22）、数值控件 160 带步进、文本 520——控件宽度归设置页全局类型化口径，卡片不再自带上限。三档重拍 1440 / 760 / 390 均无溢出、无叠行。
- 不做（§10）：健康脚本不判数据面（面板活着但上不了网不会让出 VIP）；不验跨网段 / 跨 NAT 的单播对端；不做带 `weight` 的健康降权档位、不做 `notify` / `sync_group` / IPv6 VIP / 进程外定时回滚。无第二台真机，单播对端与让位仍用 veth + netns 合成对端验收，记录标注「合成对端」。

## 26.14.2 — 2026-12-26

### M2：双机 HA（keepalived / VRRP，只接管 VIP）

- 缺口：两台 Ostium 都配好了，任何一台断电/重启，LAN 与管理入口就跟着消失——没有「同一个 IP 在另一台上接着回答」的对象，只能人工去改交换机或改各客户端的目标地址。
- 平台口径先说清（`docs/design/ha-2026-12-26.md` §1）：排期写「keepalived / CARP」，而 CARP 是 BSD（pfSense / FreeBSD）的协议，Linux 上不存在；Linux 能装的是 keepalived，跑的是 **VRRP v2/v3**。所以本版对外只叫「双机 HA（keepalived / VRRP）」，不用 CARP 这个名字冒充。
- **只接管一层**（§2）：虚拟 IP 漂移。配置同步、会话/连接同步（`conntrackd`）、eBPF/Flow 表转移一律不做——切机时已建立的连接会断，这是写明的代价，不是隐藏行为。做这三层各自是一个大工程（冲突合并规则、conntrack 表冲突、eBPF map 迁移），塞进「最小闭环」只会既验不完也说不清。
- 单实例（§3）：一个 `vrid`（1–255）、一个 `priority`（1–254）、一个漂移接口、一个 IPv4 VIP（`a.b.c.d/len`，前缀 8–30）。VIP 须与接口同网段、不得等于接口现有地址、不得落保留段（`0/8`、`127/8`、`224/4`、`240/4`）、不得是网络或广播地址（主机位全 0 / 全 1 写进去，对端只当网段标记）；`auth_pass` 只 1–8 位字母数字（VRRP v2 的认证头就是 8 字节），超出直接 `400 ha.invalid`，不静默截断。
- **不碰发行版配置**（§4）：托管片段 `/etc/keepalived/ostium.conf` + 自己的 `ostium-keepalived.service`（`keepalived -f <片段> --vrrp -n --log-console`）。发行版 `keepalived.service` 只读 `keepalived.conf`：直接改那个文件等于覆盖用户自己的实例，只写片段又完全不起作用（它的 unit 不读片段）——所以走「自己的 unit 读自己的片段」，用户的 `keepalived.conf` 一个字不动。系统自带 `keepalived.service` 正在跑时直接 `409 ha.conflict`：两条实例抢同一 `vrid` 会互相把对方踢成 FAULT，那种「界面看着像好的、实际在打」的状态比报错更坏。
- 事务（§4）：写 `ostium.conf.tmp` → `keepalived -t -f <tmp>` 校验（不合法的配置在**落地之前**就被拒，临时文件删掉）→ 原子 `rename` → 写 unit → `daemon-reload` → `enable --now`。任一步失败把 unit 与片段一起收回（`disable --now` + 删两文件 + `daemon-reload`），回 `500 ha.apply_failed`；配置只在系统层成功之后才落 `LAND_HOME_PATH/ha.json`。关闭幂等：`disable --now` → 删 unit → `daemon-reload` → 删片段 → 删落库；没有配置时 `DELETE` 回 200 并顺手扫残留。
- 第三条实机细节（§5）：角色与对端观测只读**本次 unit 启动之后**的 journal（`--since @<ActiveEnterTimestamp 的 unix 秒>`，拿不到才退回 15 分钟窗口）。否则刚重建完集群，历史里上一次配置留下的 `Entering BACKUP STATE` 会被当成「对端已观测到」，界面把单机说成双机。
- 第四条实机细节（§5）：对端证据必须是「先当上 MASTER、之后又降回 BACKUP」。片段写 `state BACKUP`，单机开机也会先记一条 `Entering BACKUP STATE` 再进 MASTER；只认 BACKUP 会把本机开机行当对端证据。
- 两条实机才暴露的细节（§3/§5）：候选接口只列**有载波**的（`carrier==1`）——无载波接口在 keepalived 里直接进 FAULT（`interface … down`），配上去也拿不到 VIP；角色解析按**小写**比对，因为 keepalived 2.3.3 的 MASTER/BACKUP 写 `Entering … STATE`、FAULT 写 `entering FAULT state (interface … down)`，只按大写匹配会把 FAULT 读成「在跑未持有」。
- **读数不猜**（§5）：服务态取 `systemctl is-active ostium-keepalived`；是否持有 VIP 取 `ip -j addr show <iface>`（不是从配置推）；角色取本机 unit 的 journal 最后一条 `Entering (MASTER|BACKUP|FAULT) STATE`，读不到才按「持有=master / 在跑未持有=backup」兜底；版本取 `keepalived --version` 首行。缺值一律 `unknown`，界面显示 `—`。
  - 对端只报观测：journal 里出现 `Entering BACKUP STATE` 才算 `peer=observed`（收到别人的通告才会降为备，单机永远只会进 MASTER）。`unobserved` 不等于「对端离线」，界面两行脚注把这件事写死在卡片里，也禁止出现「已高可用 / 双机已就绪」这类替用户下结论的字。
- 接口：`GET /api/v1/system/ha`（快照：现场视图 + 接口候选 + 上下限 + `unit_name`/`fragment_path` + 事件 5 条）、`POST`（启用）、`DELETE`（关闭，幂等）；错误码 `ha.invalid`(400) / `ha.conflict`(409) / `ha.apply_failed`(500) / `ha.store_failed`(500)。事件落 `ha_events.json`（最多 100 条，视图取最近 5 条）。`bootstrap` 启动复核：片段与 unit 在、unit 已 active 就跳过，否则按 `ha.json` 重写一遍，失败只 warn 不挡启动。
- 界面（设置页「网络」组、链路聚合卡之后，`HaConfigCard.vue`）：未配置是表单（漂移接口 / VIP / VRID / 优先级 / 认证口令（掩码输入）/ 通告间隔）+ 预演清单（写哪个片段、怎么校验、unit 名、VIP 落哪个口）；已配置只报现场（角色、服务、VIP 是否在本机、对端观测、VRID/优先级、通告间隔、口令掩码、版本、最近事件）与「关闭」popconfirm。10 秒自刷读数；三档（1440 / 760 / 390）稿侧 `docs/design/proposals/ha-card.html` 与机侧同一状态。
- 不做（本轮边界，§7）：没有第二台 Ostium 主机，接管演示用 veth + netns 里的第二个 keepalived 做实合成对端（验收记录必须标注「合成对端」，不等于双机 HA 验收）；不做 `vrrp_script` 健康脚本——本版只保证 keepalived 自身活着，Ostium 进程挂掉时 VIP 仍可能留在死机上，这是写明的缺口；不做 `notify` 脚本、不做 `unicast_peer` 单播、不做 `sync_group`、不做 IPv6 VIP；不套进程外定时回滚（最坏结果是 VIP 短暂落到备机或消失，不会把人锁在门外）。
## 26.14.1 — 2026-12-26

### M1：链路聚合（LACP / 主备）

- 缺口：多口机器上没有把几个物理口并成一条链路的入口，做 LACP trunk 或主备冗余只能登录命令行 `ip link`；交换机侧配了聚合，主机侧没有对应对象，带宽和冗余都用不上。
- 三条口径（`docs/design/bonding-2026-12-26.md`）：
  - **一台机器只一个聚合口**：已有聚合口时再建回 409 `bonding.conflict`；要换成员或换模式必须先拆再建，不做「就地改成员」——正在承载流量的聚合口上摘腿，断的是用户自己的网。
  - **只给两个模式**：`802.3ad`（LACP，需交换机侧把端口配成 trunk）与 `active-backup`（主备，交换机不用配）。其余模式一律不提供：`balance-rr` 会把一条 TCP 流拆到不同口上导致乱序、`broadcast` 自己造风暴、`balance-xor/tlb/alb` 的收益依赖交换机静态聚合配置，给出来只是让人误以为更快。
  - **只动「空」的口**：成员必须无地址、无上层桥 / VLAN / 别的聚合口、是以太网口。管理口有地址，天然进不了成员列表，所以卡片不需要「小心断网」的劝阻文案；聚合口建好后也不自动接 `br-lan`，要接就在网桥页手动加。
- 创建是一个事务，失败按逆序撤回：`ip link add name <bond> type bond mode <mode> miimon <ms>`（`802.3ad` 额外下发 `lacp_rate fast`）→ 逐个 `ip link set <slave> down` → 逐个 `ip link set <slave> master <bond>` → `ip link set <bond> up`；任一步失败就 `down` → `nomaster` × N → `delete`，并把领域错误回给界面（`bonding.apply_failed`）。落盘失败同样会把刚建的口拆掉，不留「内核里有、配置里没有」的半截状态。
  - 成员必须先 `down` 再进聚合口：内核直接拒绝「up 着的口」（`Device can not be enslaved while up`），而现网空闲口常被 NetworkManager / systemd 拉起。界面的预演清单同步多出这一步，预演与真正执行的命令不再是两回事。
- 成员准入 7 条判据（`block_reason`）：接口不存在 / `type` 不是 `1`（非以太网口）→ `not_ethernet`；有 `master`、`bonding` 或 `bridge` 目录 → `in_bridge`；有 `upper_*`（VLAN、macvlan 等）→ `has_upper`；有 IPv4 或**全局** IPv6 地址 → `has_address`。被挡下的口连同原因一起回给界面，不静默吞掉。2–8 个成员、`miimon` 10–1000 ms（默认 100）、名字 1–15 字符 `[A-Za-z0-9_-]` 且不许 `br-lan`。
  - IPv6 链路本地（`fe80::/10`）不算「在用」：内核给每个 up 起来的以太网口都自动配一条，按「有地址就算在用」判会让所有实际网口都进不了成员列表。220 上把 veth 对端 `up` 之后就是这么撞上的（两个成员都被判 `has_address`，创建回 400）。
  - 「拆分」幂等：当前没有聚合口时 `DELETE` 直接 200 返回空列表，并顺手清掉内核里还挂在 `bonding_masters` 上的残留聚合口；重复点「拆分」或网络重试不再换来 400。
  - 判据取「是不是以太网口（`ARPHRD_ETHER`）」而不是「有没有 `device` 目录」：后者按「是不是物理网卡」来判，会把 veth / dummy 一并误挡，而容器与虚拟化场景里这两类确实要能进 bond。回环（772）与 TUN / tailscale / zerotier 仍被挡在外面。
- bonding 模块按需加载：`GET` 与 `POST` 都会先试一次 `modprobe bonding` 再复核（只加载模块，不建口、不改配置），仍未就绪才报「内核没有 bonding 模块」。220 实测：模块没加载时整张卡显示「不可用」，一条 `modprobe` 之后立刻可用——判「不支持」之前必须先试加载。
- 读数全部走 sysfs（`/sys/class/net/<bond>/bonding/{mode,slaves,miimon,lacp_rate,active_slave}` 与每个成员的 `operstate/carrier/speed/duplex`），不依赖 `ethtool`——220 上就没有 `ethtool`。速率读不到给 `-1`，界面显示「速率未知」，不当 0 用。
- 接口：`GET /api/v1/system/bonding`（快照：`bond` 视图 + `candidates` + `blocked` + `supported` + 两模式与上下限）、`POST`（建）、`DELETE`（拆，幂等）；错误码 `bonding.invalid`(400) / `bonding.conflict`(409) / `bonding.apply_failed`(500) / `bonding.store_failed`(500)。配置落 `LAND_HOME_PATH/bonding.json`（目录 0700 / 文件 0600、临时文件 + rename），`bootstrap` 启动时按配置重建，与现场不符就拆重建，失败只 `warn` 不挡启动。
- 界面（设置页「网络」组，`BondingConfigCard.vue`）：未建时是「名字 / 模式两态段选 / 成员多选（带被挡原因）/ miimon / 预演清单」，预演把三条命令原样摊开再二次确认；已建时只报现场（`bond0`、模式、检测间隔、成员行 `通/断 + 速率 + 双工 + 承载流量`），拆分用 popconfirm。10 秒自刷读数。三档（1440 / 760 / 390）稿侧 `docs/design/proposals/bonding-card.html` 与机侧同一状态。
- 不做（本轮边界）：无真交换机时验不到 LACP partner 协商，`802.3ad` 只在 sysfs 层确认 `lacp_rate fast` 与成员 `MII status`；不做 VLAN-on-bond、不做 `arp_interval` 探测（只 `miimon`）、不自动接 `br-lan`、不提供「就地改成员/改模式」。双机 HA 留给 `26.14.2`。

## 26.14.0 — 2026-12-26

### L5：跨 VLAN mDNS 反射大轮收口（不含新功能）

- 版本性质：L 线（`26.13.2` → `26.13.5`）定版。本版不新增能力，只把 L1–L4 并成一条对外能力线、钉死边界，并修掉 L1/L2 留下的口语文案。
- 能力线与边界（`docs/design/mdns-reflect-2026-12-25.md` §9）：默认关闭；只搬白名单里的服务类型；不解析、不缓存、不代理应答；只两族组播（`224.0.0.251` / `ff02::fb`，不做 `ff05::fb`）；不额外占 5353（`AF_PACKET` 旁路收帧）；三道粒度互不替代（服务类型 → 源 MAC → 固定 2 秒指纹窗口）；不改防火墙、不改接口、不写 eBPF / nft；两族互不牵连。
- 文案（`i18n/{zh,en}/config/mdns_reflect.ts`）：
  - 去重窗口拆成双态——`cache_ttl_secs > 0` 时「秒；同一报文 {n} 秒内只转发一次」，`0` 时「秒；当前不去重，同一报文每次都转发」。原来一句「0 表示不去重」把两种状态压在一行读句里，填 0 之后同一句话仍然说「只转一次」，等于界面在说谎。
  - 「列表为空时不允许保存」/「列表为空时无法保存」统一成「列表为空时保存会被拒绝」——描述的是保存动作的结果（PUT 回 400 `mdns_reflect.invalid`），不是界面上的禁用态（输入框并不灰）。
- 设计稿 `docs/design/proposals/mdns-reflect-card.html` 两处示例文字同步成同一口径。
- 待拍板项收口：「220 上 mDNS 反射现为开启态，是否关回默认关闭」按**保持默认关闭**处理——默认关闭是产品口径（`default` 即不反射），220 现场作为测试机已复原为全关。
- 发布：门禁 17 项全绿（`sha=unknown`，构建副本无 `.git`）；从仓库根 `release_220.sh --skip-ci` 上机 `26.14.0 / git=37c9ffb36`，二进制 71,924,304 B / `sha256=13cb6efa…`（远端一致）、`web_index_sha256=6b1d4e5b…`、`[prune]` 9068K→5136K 缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-37c9ffb36-20261226-015838`。稿侧三档（1440 / 760 / 390）重渲染 `docs/design/audit-2026-12-26-l/mdns-card-{1440,760,390}.png`，机侧三档原图 `mdns-card-220-{1440,760,390}.png`，两处文案均已是新口径、无原始 key 泄漏。
- 边界（沿用并重申）：真实 AirPlay / 打印机 / Chromecast 跨 VLAN 联调仍缺设备，至今只用合成 RFC 6762 报文验收；列表只认 MAC，设备换网卡要重加。


## 26.13.5 — 2026-12-25

### L4：mDNS 反射的源设备准入（按源 MAC 的允许列表）

- 缺口：L1–L3 只管「搬什么服务」，不管「谁发的能搬」。访客 VLAN 里任何一台设备都能把 `_airplay._tcp` 送到 LAN，设备级放行一直是明写的边界。
- 口径（`docs/design/mdns-reflect-2026-12-25.md` §8）：两种模式，`open`（默认，不看来源，行为与 26.13.4 完全一致）与 `allowlist`（只反射列表内 MAC）。粒度只到 MAC：不做按 IP、按主机名，也不维护设备清单副本，设备换网卡要重新加。
- 判定位置：mDNS 报文在 IPv4/IPv6 头里都没有链路层源地址，只有 `recvfrom` 的 `sockaddr_ll` 带得回来，所以准入放在解析报文之前；`sll_halen < 6` 一律按拒处理——拿不到就证明不了它在列表里。顺序固定为「来源准入 → 服务白名单 → 去重 → 环路抑制 → 出口选择」，被来源拒掉的报文不计入 `dropped_not_allowed`，两类拒绝在读数里分开。
- 归一化与校验：`AA-BB-…`、`aabb.ccdd.eeff`、裸十二位十六进制都收成 `aa:bb:cc:dd:ee:ff`；全零与广播不是合法源地址，直接 400。上限 32 台、归一后去重；`allowlist` 模式下列表为空直接 400（那不是放松而是「谁都不放」）。`mode` 在协议层是字符串、由 `validate()` 判定（大小写与空白容忍，存回规范值）——用枚举反序列化会把非法取值送进框架的 `request.invalid_body`（422 + 英文 `unknown variant` 措辞），而保存类接口一律应回 `mdns_reflect.invalid`（400 + 中文原因）。
- 读数与事件：`stats` 增 `dropped_source`；事件增 `denied_source`，按来源节流——同一 MAC 60 秒最多一条，表上限 128（满了先清过期、再按时间丢最旧一半），否则一台乱发查询的设备每秒几十条就能把 20 条日志挤满。
- 界面：设置卡「服务白名单」与「去重窗口」之间加两行——「来源设备」是「全部设备 / 只允许列表内设备」两态段选（收在一个底槽里，不铺成一排按钮），「允许设备」只在允许列表模式下出现，输入 MAC 回车即加、chip 可单条删，列表为空时当场提示「列表为空时无法保存」；读数行从七个计数扩成八个，事件类型加「来源未允许」。
- 验证：新增 5 条单测（MAC 四种写法归一与全零/广播/位数/非十六进制拒绝；`open` 全放行、`allowlist` 只认列表内 MAC 且拿不到来源按拒；存储层校验 `allowlist` 空列表 / 坏 MAC / 归一去重 / 上限；未知 `mode` 走领域错误而不是 422；拒收事件按来源节流且表有界），`cargo test -p landscape-webserver mdns_reflect` 21/21；前端 `vue-tsc --noEmit` 通过。220 现场用 veth 对发真 RFC 6762 查询，核对允许列表放行与拒收两条路径。

## 26.13.4 — 2026-12-25

### L3：mDNS 反射支持 IPv6（`ff02::fb`）

- 缺口：L2 明写「只做 IPv4」，纯 IPv6 或 IPv6 优先的网段里，`ff02::fb` 上的 AirPlay / 投屏发现仍然过不了路由器；同一台设备在两族上各发一遍，只搬 v4 等于只搬一半。
- 转发口径：两族各走各的。IPv4 走 `224.0.0.251`（`IP_MULTICAST_IF` + TTL 255，同 L1）；IPv6 走独立的 `AF_INET6` 套接字（`IPV6_V6ONLY=1`），`IPV6_MULTICAST_IF=ifindex` + `IPV6_MULTICAST_HOPS=255` + `sin6_scope_id=ifindex` 发往 `ff02::fb:5353`——链路本地组播没有 scope 出不去，只设组播接口在部分内核上仍会失败。出口只在同族之间找：某个口只有 IPv6 不会被当成 v4 出口，反之亦然；两族发送套接字各自建立，缺一族的套接字只少那一族。
- 采集：每接口单开 `AF_PACKET` 从 `ETH_P_IP` 改为 `ETH_P_ALL`，`0x0800` / `0x86dd` 在解析层分流——每接口仍只保留一个 fd，poll 表长度与接口数一一对应。IPv6 只认固定 40 字节头 + `next_header=UDP`，扩展头一律不处理（mDNS 不走它们），不猜偏移。
- 去重：窗口 key 从（入口 fd, 载荷哈希）扩成（入口 fd, 地址族, 载荷哈希）。同一份载荷在 v4 与 v6 上是两条独立报文，混在一个 key 里会让一边吃掉另一边。
- 环路抑制（220 实测补的洞）：去重 key 含入口 fd，自己转出去的帧从另一张网卡回来时 key 就变了，于是又转一次——两接口互连（veth 对、软件网桥成环）会自我放大。220 上用 veth 对、`cache_ttl_secs=0` 实测：单帧注入 10 秒内转发数涨到 148783，全是同一份载荷。新增一层**不看接口**的窗口（key = 地址族 + 载荷哈希，固定 2 秒、不开放配置、表上限 1024 满则丢最旧一半），命中计入 `dropped_cache` 且不记事件（风暴时日志会被自己刷满）。修复后同一现场 10 秒内只转发 1 次。
- 接口：`stats` 增 `seen_ipv6` / `reflected_ipv6`；每接口与候选接口增 `ipv6`（优先链路本地）；`events[]` 增 `family`（`v4` / `v6`，接口类错误记 `-`）；`ipv6_reflect` 由 `false` 改为 `true`（表示能力，不是配置项）。
- 界面：读数行改为「已收 N（IPv6 M）· 已转发 A（IPv6 B）」，尾部说明改成「IPv4 + IPv6 都转发（224.0.0.251 / ff02::fb）」；事件行在时间与类型之间加 `v4` / `v6` 标记（定宽小写字，只靠字色区分，不加底色块）；接口反馈按族分别提示（缺 IPv4 说 IPv4 只能收不能发，缺 IPv6 同理）。窄档（390）日志行网格从三列改四列，地址族进第一行。
- 验证：新增 2 条单测（v6 帧取出与 v4 相同的载荷且 family=v6、去重键含地址族与入口 fd；v6 帧拒绝非 UDP next header / 非 5353 端口 / 零长载荷）+ 2 条环路抑制单测（同一载荷换入口仍被拦、换成另一地址族不互相牵连、窗口外重新放行；表满时丢最旧一半仍有界）；`test-webserver` 227s 全过、`fmt` / `frontend` / `frontend-types` 干净。220 现场用 veth 对配 IPv6 链路本地地址、从对端 `IPV6_MULTICAST_IF` 发真 RFC 6762 查询，核对 `reflected_ipv6` 与 `events[].family=v6`。

## 26.13.3 — 2026-12-25

### L2：mDNS 反射设置卡（接口选择 + 白名单 + 状态与最近事件）

- 缺口：L1 只给了 `GET/PUT /system/mdns-reflect`，开没开、转没转、为什么没转全得靠 `curl`。要在面板上能开、能看、能说清没转发的原因。
- 界面（`docs/design/proposals/mdns-reflect-card.html`，1440 / 760 / 390 三档稿侧渲染在 `docs/design/audit-2026-12-25-l2/`）：设置页「网络」组新增整行卡 `MdnsReflectConfigCard`。卡头右侧是「运行中 / 已停止 / 已关闭」状态加保存；开关行整行可点；接口多选上限 8，选项直接带 IPv4，没地址的当场提示「只能收不能发」；白名单逐条添加（`_xxx._tcp|udp` 校验、去重、上限 32，回车即加、可单条删）；去重窗口 0–60 秒；统计一行读七个计数与最近转发时间；下方「最近事件」保留最近 20 条并带清空。
- 后端补的读数（同一个 `GET`）：`events[]` 用固定 `kind`（`reflected` / `not_allowed` / `parse_error` / `send_error` / `iface_error`），带时间、入接口、服务类型或错误原文、实际出口列表；环形缓冲 20 条、新的在前。「没被点名」与「去重命中」只进计数不进日志，免得忙网段把日志刷满；`candidates[]` 给内核当前接口与「已配置但已消失」的接口，`state` 读 `/sys/class/net/<n>/operstate`，带 `ipv4` / `selected` / `capturing`；新增 `POST /api/v1/system/mdns-reflect/events/clear`，只清事件、不动累计计数（归零会让界面读不出真实总量）。
- 交互：读数与日志每 10 秒自刷；草稿脏时只刷读数、不回写正在编辑的配置，保存后才一起覆盖。
- 验证：`cargo fmt` 干净，`clippy -p landscape-webserver --all-targets -D warnings` 通过，`cargo test -p landscape-webserver mdns_reflect` 12/12（新增 2 条：环形缓冲只留最新 20 条、清空不影响计数）；前端 `vue-tsc --noEmit` 与 `vite build` 通过、`prettier --check src` 干净。220 现场用 veth 对注入真 RFC 6762 查询：白名单命中被转发到两个出口并落 `reflected`、没点名的落 `not_allowed`、同一报文第二发进去重计数、`POST /events/clear` 后事件清空而累计计数不变（`seen=13/reflected=2/not_allowed=4`）；期间还收到真实 LAN 的 `_googlecast._tcp` 并按「未在白名单」记账。机侧三档原图见 `docs/design/audit-2026-12-25-l2/mdns-card-220-{1440,760,390}.png`，截图逼出的一个真缺陷已修：白名单条目放在表单首行被 32px 行高压掉并叠到「去重窗口」输入框上（1440/760 完全看不见），改为落在反馈行（chip 3/3 可见、与相邻表单项相交 0）。修补后重新出官方包（`git=e98dd9fff`、二进制 `sha256=be9abfa9…`、`web_index_sha256=297b9925…`，回滚点 `/root/.ostium/bak-deploy-e98dd9fff-20261225-122951`），三档卡面 1152×526 / 728×556 / 358×753。

## 26.13.2 — 2026-12-25

### L1：跨 VLAN mDNS 反射（开关 + 白名单 + 去重缓存）

- 缺口：mDNS 只在自己那段广播域有效，访客 VLAN 里的手机看不见 LAN 的 AirPlay / 打印机。要给跨段发现，绕不开「把 5353 的报文搬到另一段」；而随手搬会把整段 mDNS 流量灌到对面，等于把隔离打了个洞。
- 口径（`docs/design/mdns-reflect-2026-12-25.md`）：**默认关闭**；**只反射白名单服务**——报文里出现的每一个服务类型（`_xxx._tcp`/`_xxx._udp`）都在白名单里才转发，出现一个没点名就整条丢弃；**不抢 5353**——Ostium 不 bind、不 listen `0.0.0.0:5353`，只用 `AF_PACKET` 旁路收帧，本机 avahi / mDNSResponder 照旧独占端口。
- 实现（`landscape-webserver/src/system/mdns_reflect.rs`）：`ETH_P_IP` 旁路套接字按接口绑定，只吃 `UDP:5353`，`PACKET_IGNORE_OUTGOING` + `sll_pkttype` 双保险丢自己的回声（否则每反射一次就在出口再收一次）；转发用单个 UDP 套接字，`IP_MULTICAST_IF` 指向出口地址、`IP_MULTICAST_TTL=255`，从不 bind 端口。DNS 名字解析支持压缩指针与 PTR/NS/CNAME/SRV 目标名，子类型 `_printer._sub._ipp._tcp.local` 归到 `_ipp._tcp`。
- 去重缓存：key =（入口接口, 载荷哈希），`cache_ttl_secs`（0–60，默认 5）窗口内同一报文不再重复转发——mDNS 查询按 1/2/4 秒重发，没有这层会把同一个问题连续搬三次以上；表上限 2048，超出按过期时间清最旧，不做无界增长。
- 接口：`GET /api/v1/system/mdns-reflect` 返回配置 + 运行态（每接口 `capturing/packets/ipv4/last_error`）+ 七项计数 + `binds_5353=false` + `ipv6_reflect=false` + `notes`；`PUT` 保存即生效（supervisor 每秒对齐配置与套接字）。可读失败路径：`mdns_reflect.invalid`(400)——接口不存在 / 含 `lo` / 重复后不足两个、白名单空或条目不是服务类型、TTL 越界；`mdns_reflect.store_failed`(500)——写盘失败。坏配置文件按「默认关闭」启动。
- 边界：只做 IPv4，IPv6 的 `ff02::fb` 未覆盖且接口里写明；不改防火墙、不改接口配置、不动 avahi，停服务即停；不做 mDNS 代理应答（不替别人回答），只搬运；白名单粒度是服务类型，设备级 ACL 留给后续轮；本版不做设置页与日志（L2），界面在 L2 落地。
- 验证：后端新增 10 条单测（压缩指针与 PTR 目标名解析、子类型归一、混合报文一票否决、无服务类型不搬、白名单归一化、帧级 `UDP:5353` 过滤、配置去重与坏文件回退、缓存有界与 ttl=0 语义）；220 现场 30 项全过：默认关闭、开启后两口都在采集且读到 IPv4、5353 监听者数量不变（基线 3 → 3）且仍可被外部绑定、白名单命中被转发、`_raop` 整条丢弃、主机名查询不搬、去重窗口只转一次、`ttl=0` 转两次、六类非法配置全 400、关闭后不转发、配置 600 / 目录 700（夹具为两对 veth + 两个 netns，真 RFC 6762 线格式，出口侧旁路抓帧）。
- 一处边界修正：接口晚于配置拿到 IPv4（DHCP 还没回、网桥刚起）时，原来会永远「只收不发」且必须重新保存一次，现在 `reconcile()` 每秒刷新接口地址，地址一到就自动作为出口。

## 26.13.1 — 2026-12-25

### K4：自动发现与手工接线的差异清单（收编台账）

- 缺口：K2 把对端画进了拓扑，但「这条没被手工记下来的线」只能靠人眼看，收不进任何地方——K 轮的价值就断在「看得见、留不下」。本版补的是这一环。
- 口径（`docs/design/wiring-diff-2026-12-25.md`）：现实 = LLDP 被动邻居，记录 = 用户确认过的台账；**差异 = 两者差集**，只有三种状态——`new_links`（发现但没记下来）、`confirmed_links`（两边都有）、`vanished_links`（记了但当前看不见，分 `iface_absent` / `not_heard`）。
- 关键约束：**收编只写确认台账，不改接口配置**。`LAND_HOME_PATH/topology/peer-claims.json`（目录 0700、文件 0600、同目录 rename 原子替换）只记 `(本地口, 机箱 ID, 对端口)` 与备注；控制器/分区归属、数据面一律不碰，K2 的「手工接线优先」没有被破坏。
- 接口：`GET /api/v1/system/lldp/diff`（三组差异 + 条数 + `supported`/`listening`）、`POST /api/v1/system/lldp/claims`、`DELETE /api/v1/system/lldp/claims/{id}`。可读失败路径：400 字段为空/超长/含控制字符、409 已确认过或台账满 512 条、404 台账无此 id；坏台账文件只记日志并按空表启动，不把整页打挂。
- 界面（拓扑页 LLDP 卡片底部）：折叠条 `差异清单 N`（N = 未记录 + 看不见）与一行 `未记录 x · 已确认 y · 看不见 z`；展开后三组列表，每行「本地口 → 对端 / 对端口」+ 一个动作（收编 / 撤销确认）；读失败显示「稍后自动重试」而不是伪装成「没有差异」；≤760 每行转两行，不压成一行硬切。
- 边界：台账按三元组去重，对端换口或换机箱会变成两条记录、旧的进 `vanished`；系统名只在确认时留存，之后不随对端改名更新；对端关闭 LLDP 进 `not_heard`，不据此判定链路故障；`iface_absent` 以内核 `/sys/class/net` 现况判定，删网卡 3 秒内就改口径，不等监听器 60 秒补扫；本版**不做**「按差异自动生成手工接线」——那要写接口配置，属另一条口径。
- 验证：后端新增 7 条单测（差集三态与可见性原因、删网卡后按内核判定 `iface_absent`、校验与去重、落盘后重载、撤销、备注裁剪）；前端 `format:check` + `vue-tsc` + 27 个测试文件 166 条全绿；220 上 veth + netns 注帧现场见本轮收口记录。

## 26.13.0 — 2026-12-24

### K 大轮收口：LLDP 被动发现与拓扑叠加

- 本版不含新功能，只做收口：把 K1（`26.12.1` 被动邻居发现）与 K2（`26.12.2` 拓扑叠加对端）合并为一条能力线对外表述，并把大轮未结事项写清楚，避免以后被当成「已经验过真交换机」。
- 能力边界（对外口径）：**只听不发**——Ostium 自身不发送 LLDP 通告，因此对端设备上看不到本机；邻居完全依赖对端主动通告，过期时间为对端 TTL（可达 120 秒）。**只读叠加**——自动发现永远不改手工接线，冲突只挂出来并标明来源（`iface_multi_peer` / `peer_multi_iface` / `peer_on_wan`）。
- 降级表现：网卡不支持 `AF_PACKET`、接口未启用、在听但没收到，三种情况在拓扑页分句说明；桥口瞬时 `ENETDOWN` 不再判死，退避 2/4/8/16/30 秒重连，链路恢复后自清错误、计数不清零。
- **验收状态：真交换机互通标阻塞。** 已完成的是单测（前端 11 条 + 后端 11 条）与 220 上的合成帧验收（veth + netns 注帧，1440/760/390 三档截图），未完成的是与真实交换机/AP 的厂商 TLV 组合互通——缺硬件，不是缺陷未修。
- 其余未结（已知边界，非本轮范围）：画布坐标不持久化；冲突只有三类；`mgmt_addr` 只取第一条；邻居过期是整条剔除，没有半衰提示；WAN 侧对端只标注不作判定。
- 大轮结论：LLDP 的定位是「让拓扑自己长出手工没记的那部分」，而不是替代手工接线。后续若要继续，入口是「自动发现与手工接线的差异清单」——把对端亮出来之后，接着回答「这条没被手工记下来的线要不要收进配置」，这是新口径，需要单独定。

## 26.12.2 — 2026-12-24

### K2：拓扑叠加 LLDP 对端（自动发现与手工接线分层）

- 缺口：K1 只把邻居列在卡片里，画布上仍是「自己这一头」；而一旦把自动发现的东西画进拓扑，就必须回答「它算不算我的接线」——不区分来源，自动发现就会悄悄改写用户手工摆过的结构。
- 口径（按 A 案拍定）：LLDP 是**只读叠加层**。自动对端永远不改动手工接线，手工接线永远优先；两者不一致时不隐藏、不自动纠正，而是把冲突挂出来并标明来源（`LLDP` 徽标 + 冲突标签）。
- 归并（`src/lib/network/lldp_peers.ts`，纯函数、11 条单测）：邻居按 `chassis_id` 归并成「一台对端」，链接键是 `(对端, 本地口, 对端口)`，同一机箱多口各成一条链接；同一对端多条邻居里谁带了身份字段就用谁的（先到的空值不覆盖后到的非空）。`local_of(iface)` 只读注入本机手工归属（`controller`/`zone`/`up`），叠加层不写回。
- 冲突三类，均为「说出来」而不是「改掉」：`iface_multi_peer`（一个本地口上看得见多台对端——中间有台不说话的交换机）、`peer_multi_iface`（同一台对端在多口出现，如双上联）、`peer_on_wan`（对端落在 WAN 侧，是上游设备而不是内网设备）。
- 画布（`NetFlow.vue` + `PeerNode.vue`）：对端画成本机口右侧的虚线卡片（`200×96`，列优先排布、超视口换列），节点带 `LLDP` 来源徽标与冲突标签，边为虚线，锚点取本地口节点而不是画布；点开走 `PeerDetailCard.vue`（只读说明「由 LLDP 被动发现，不修改本机手工接线」+ 机箱 ID / 管理地址 / 系统描述 / 本地口与手工归属 / 对端口 / 剩余有效期）。选中对端与选中本机口互斥。
- 窄档：≤760 画布换成移动列表后对端叠加会整块消失，补了同源对端列表（`topology-peer-list`）并接回详情卡；详情卡头部在 390 档被硬切，改为说明换行。
- 截图与现场逼出的三条缺陷（均已修并留证据）：① 邻居比网口晚到 15 秒，首帧 `fit` 时对端还不存在，邻居到齐后节点算到画布视口上方被顶部工具条盖住——看着没有对端、点下去命中 `.pg-toolbar`，`onNodeClick` 根本不触发（新增 `peers_within_view()`，按 8px 余量核对 `.vue-flow__node-peer` 与容器矩形，越界就重排/重 fit）；② 接口消失后邻居要等到 TTL 才消失，改成接口没了立刻作废；③ 详情卡头在 390 档溢出。
- 本轮实机还逼出一条**后端**缺陷（`aacd0933`）：`spawn_listener` 只要 `recv` 返回非超时错误就把 `listening=false` 写死并收掉线程，而 `supervisor` 见接口名字还在就永不重启——桥口在收编进网桥、拓扑变化、无线口重新上电的瞬间都会短暂 `ENETDOWN`，于是这个口永久哑掉、UI 一直挂「收包失败：Network is down」。改成「关套接字 → 退避 2/4/8/16/30 秒 → 重开」，开套接字前先看 `operstate`（`down` 记「接口未启用（down），等链路恢复后自动重连」），恢复后自清错误且不清 `frames`/`last_frame_at`；快照的 `last_error` 改为「先接口级、后全局」，避免口好了红字还在。新增 3 条单测（退避单调封顶、`EAGAIN/EINTR/WouldBlock` 算节拍而 `ENETDOWN/EBADF` 不算、重连后错误清空计数保留），后端共 11 条。
- 验证（220 官方产物）：门禁 17 项全绿（`sha=aacd09336`、`time=2026-12-24T13:44:03Z`），二进制 71,502,576 B / `sha256=dedcc22a…`、`web_index_sha256=594a3890…`、静态 `missing:0 / orphan:0`、回滚点 `/root/.ostium/bak-deploy-aacd09336-20261224-220539`，220 `/api/version` = `26.12.2 / git=aacd09336`。验收现场用 `lanp0`（veth 收编进 `br-lan`）当「交换机口」、netns 侧注帧：邻居 `sw-lab-1 / Gi1/0/24 / 192.168.5.2 / ttl=600`，本地归属读到手工的 `桥 br-lan`（叠加层没改写）；`ip link set lanp0 down` 后 6 秒内 `listening=false` + 「接口未启用（down）」，`up` 后自动回到 `listening=true`、`frames` 27→29→32 持续增长、错误清空——抖动自愈实测通过。短 TTL 注帧 25 秒后回空态。三档截图 1440/760/390 全部 `page_overflow=0`、`card_overflow=0`，详情卡在三档都能点开。证据在 `docs/design/audit-2026-12-24-k2/`（10 张）。
- 边界：只听不发，仍无真实交换机对端（厂商 TLV 组合未验）；画布坐标不持久化，窗口大小变化时会重排；冲突只有上述三类，`mgmt_addr` 仍只取第一条；WAN 侧对端只做标注，不做「是不是上游设备」的判定。

## 26.12.1 — 2026-12-24

### K1：拓扑页 LLDP 被动邻居发现

- 缺口：拓扑页只能看见自己这一头的接口和链路状态，对面接的是哪台交换机、哪个端口全靠人记。K1 只做「听」——在以太网接口上被动收 LLDP 帧，把对端系统名、机箱 ID、端口、管理地址与剩余有效期显示在拓扑页。
- 后端新增 `system/lldp.rs`（约 700 行、8 条单测）：`AF_PACKET` + `SOCK_RAW`（协议 `ETH_P_LLDP=0x88CC`）每接口一线程 `recv`，`SO_RCVTIMEO=5s` 做节拍；接口从 `/sys/class/net` 枚举，只收 `type=1`（`ARPHRD_ETHER`），跳过 `lo` 与 `veth/docker/virbr/lxcbr` 前缀，supervisor 每 60 秒补扫新接口。TLV 解析支持 chassis(1)/port(2)/ttl(3)/port desc(4)/sysname(5)/sysdesc(6)/mgmt(8)，ID 子类型 4（MAC 十六进制）与 7（本地字符串）按类型解，其余十六进制兜底；单层 802.1Q 可剥；长度越界报「TLV N 长度 X 超出报文」不猜；缺 chassis/port/ttl 判坏帧。邻居按 `(iface, chassis_id, port_id)` 归并并刷新 `last_seen`/`expires_at`，`snapshot()` 时剔除过期，单条最多留 `MAX_KEEP_SECS=3600`，上限 256 条。
- 接口 `GET /api/v1/system/lldp`（路径是一段字面量 `/lldp`，不是 `/lldp/neighbors`：契约探针按后端字面量路径原子匹配前端 baseURL 末段，拆成两段会判 P0「前端调了后端没有的分支」）返回 `supported/listening/ifaces/neighbors/frames_total/malformed_total/last_error/collected_at`，`ifaces` 里逐接口给 `listening/frames/last_frame_at/last_error`。
- 前端 `LldpNeighborSection.vue` 挂在拓扑板卡与详情面板之间（`pg-card`）：卡头写正在监听的接口清单与「只听不发」，右上角邻居条数；表格列为本地接口 / 对端（系统名 + 机箱 ID）/ 对端端口（描述 + 端口 ID）/ 管理地址 / 剩余有效期；空态按原因分句——不支持、没有在听、监听了但没收到（「对端设备需开启 LLDP 发送」）；有接口收包失败时在卡尾单列一行原因。`stores/lldpNeighbors.ts` 15 秒轮询，进页面 START、离开 STOP 并 `refresh_all`。i18n 中英各一套。
- 截图逼出来的缺陷（已修，`f2362946`）：≤760px 表格转纵向后只剩一串值，没有字段名，读不出哪行是端口、哪行是地址。给每个 `td` 加 `data-label` 与 `:data-label`，窄档用 `td[data-label]::before{content:attr(data-label)}` 逐字段打标；内容再包一层 `.lldp__val` 保证 `min-width: 0` 不撑破列。
- 门禁两轮判红就地在提交里修掉：`keep.min(MAX_KEEP_SECS).max(1)` 改 `keep.clamp(1, MAX_KEEP_SECS)`，`(ETH_P_LLDP as u16).to_be()` 去掉多余转换（`ETH_P_LLDP` 本来就是 `u16`）；`package.json`/`systemLldp.ts` 被 PowerShell 整文件重写成 CRLF + 尾部空行，prettier 判红，统一归一化成 LF 后重建提交。
- 验证：门禁 17 项全绿（`sha=f2362946d`、`gates=17`、`time=2026-12-24T07:44:15Z`）；二进制 71,496,432 B / `sha256=81410b32d487…`（远端一致）、`web_index_sha256=2f5ceaf64d90…`、静态自检 `missing:0 / orphan:0`、回滚点 `/root/.ostium/bak-deploy-f2362946d-20261224-160636`；220 `/api/version` = `26.12.1 / git=f2362946d`。
- 220 实机验收（官方产物）：`supported=true`、`listening=7`、枚举 8 个接口，`wlan2` 因 `Network is down (os error 100)` 单列 `listening=false` 与 `last_error`，其余帧计数 0、邻居空，卡片显示空态「暂未收到邻居：对端设备需开启 LLDP 发送……」。邻居路径用 220 上临时 `veth`（`lldpt0`/`lldpt1`，名字不带 `veth` 前缀才会被枚举）+ netns 从对端注帧：`chassis=02:11:22:33:44:55`、`port=Gi1/0/24`、`sysname=sw-lab-1`、`mgmt=192.168.5.2`、`ttl=600` 全部按 TLV 落地，卡片同行显示系统名、机箱 ID、端口描述与端口 ID、管理地址、剩余有效期。TTL 过期：同一 key 用 `ttl=20` 刷新后 `expires_at` 立刻收窄，25 秒后 `neighbors: []`，卡片回空态。三档截图 1440/760/390 已入库，窄档逐字段带名。
- 界面证据 `docs/design/audit-2026-12-24-k1/`：`lldp-card-neighbor-{1440,760,390}.png`、`lldp-card-empty-{1440,760,390}.png`、`topology-{neighbor,empty}-1440-full.png`。
- 边界（不冒充已交付）：只听不发，不主动发 LLDP、不做对端通告；没有真实交换机对端，邻居路径靠 netns 合成帧验证，厂商互通（Cisco/H3C/华为 TLV 组合）未验；拓扑图画布上的节点与链路仍是本机接口视图，没有把 LLDP 邻居画进图；TTL 只有整条过期剔除，没有半衰提示；`mgmt_addr` 只取第一个管理地址 TLV，多地址不展开。

## 26.12.0 — 2026-12-24

### J3：可观测性导出实机验收与卡面口径修正（J 大轮收口）

- 缺口：J2 把三张卡和三个测试端点做出来了，但验收只在接口层——「snmpwalk 真能走通 v2c 与 v3 authPriv 吗、syslog 到底是不是合法 RFC5424、flow 报文能不能被收集端解析、断链了告警开不开、恢复了自己关不关」没有一条是按真实客户端做的。本轮只做这件事：用 220 上的官方产物跑三端验收，把发现的问题就地修掉。
- 三端验收（`26.12.0 / git=4ef5cbd2f`，官方产物）：
  - SNMP：`snmpwalk 1.3.6.1.2.1.1` 七行齐全（`sysDescr="Ostium 26.12.0 …"`、`sysObjectID=ccitt.0`、`sysUpTime=62686`、`sysContact=ops@ostium.local`、`sysName=landscape`、`sysLocation=lab-220`、`sysServices=78`），`snmpget` 取 `sysDescr/sysUpTime` 正常，`snmpbulkwalk ipAddrTable` 七条地址正常；v2c 与 v3 authPriv（SHA-256 / AES-128，用户 `monitor`）walk 结果一致；v3 降级到 noAuthNoPriv 回 `Unsupported security level`；`snmpset` v2c/v3 都是 `noAccess`、错 community `Timeout`。
  - syslog：UDP + TCP 双接收端，35 行全部符合 RFC5424（`PRI=134` = local0.info、app-name `ostium`、msgid 为模块名如 `landscape_ebpf::maps::mac::setting` / `landscape_metric::workers` / `ostium::observability-probe`），首行 `<134>1 2026-12-24T04:20:41Z landscape ostium 769437 … - sync current arp info`；TCP 探针 `ok` 0ms、空 body 探针 `unconfirmed` 401ms。
  - flow：收集端收到 20 个报文 / 540 条记录，header `version=5 count=30 engine_id=7 sampling=0 bytes=1464`，`flow_sequence` 严格递增（8291→8485），`input/output` 成对（2,0）/（0,2），`dPkts` 合计 8926、`dOctets` 合计 1,471,144；运行态 `packets_sent=328 records_sent=8830 tracked_flows=130 skipped_zero=6409 failures=0`。
  - 断链/恢复：停接收端 140 秒 → `syslog streak=27`、`flow streak=14`，`last_error` 给出 `Connection refused (os error 111)`；告警中心开出 `observability:syslog`（连续 5 条投递失败、累计重试 12 次）与 `observability:flow`（连续 3 轮，约 30 秒无数据发出）。恢复后 95 秒内 `syslog streak=0`、`flow streak=0`，两条告警 `resolved=true ack=true`，detail 追加「（自动确认：远程 syslog 投递已恢复）」「（自动确认：NetFlow 导出已恢复）」，新增 UDP 行 21 条。
- 卡面缺陷（截图逼出来的）：`远程 syslog` 卡在「连续失败 0 条」的健康态下，仍用告警色把上次的 `Connection refused` 打在最下面一行，读起来像此刻仍在断。改为按运行态分档：`streak>0` 才是当前故障、保持告警色；已恢复时降级为二级文字（`--hig-text-2`）并加「上次失败：」前缀（新增 i18n `obs_last_error_stale`，中英各一条）。SNMP 没有连续失败计数，按「有 `last_error` 即当前异常」处理。修完重新截图，同一现场显示为灰色「上次失败：UDP 目标 127.0.0.1:5514 不接受投递…」，与健康状态不再混淆。
- 版本进位单独成提交（`de5c36b8`）再跑发布，避免产物 git 戳落在父提交、与 tag 不一致；`4ef5cbd2` 为卡面修正，发布以它为准。
- 验证：17 项门禁全绿（`sha=4ef5cbd2f`、`gates=17`、`time=2026-12-24T03:52:26Z`）；二进制 71,381,104 B / `sha256=dfb7d42e7fa147dd…`（远端一致）、`web_index_sha256=910a9968e85651a1…`、`[prune]` 删除 2 个孤儿 9008K→5076K 引用缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-4ef5cbd2f-20261224-121007`；220 `/api/version` = `26.12.0 / git=4ef5cbd2f`。
- 界面证据：`docs/design/audit-2026-12-24-j3/` 补上 1440 与 760 两档的设置页截图（整组 / 三卡 / `config-group-text.txt` 文本），填掉 J2「三张卡没有浏览器截图证据」那条边界。
- 边界（不冒充已交付）：验收全部在 220 本机（接收端跑在 220 上、走 `127.0.0.1`），没有跨机器验证；SNMP 仍固定监听 `0.0.0.0`、不能选绑定接口；syslog 仍只有 UDP、没有 TLS，过滤维度只有 `min_level`；flow 仍只有 v5、不采样；告警阈值（syslog 5 条 / flow 2 轮）仍是代码里定的数。

## 26.11.2 — 2026-12-24

### J2：设置页「导出与监控」、目标测试、失败重试与告警

- 缺口：J1 把三条导出接进来了，但面板上既不能配也不能验——改 `observability.json` 只能登 SSH，填错了没有任何地方告诉你「这个目标根本没在听」。J2 要解决「配得上、测得出、坏了要说」：配置进设置页；三种目标各有一次真实连接测试；连续失败能自己开告警、恢复后自己关。
- 设置页第 5 组「导出与监控」：`/config` 新增一组三张卡（`snmp=cfg-12 / syslog=cfg-6 / flow=cfg-6`），不新开页面——这块的改动频率是「装一次、以后基本不动」，单独占一个导航项不值。凭据框只显示「已配置，留空不修改」，后端本来也只回 `*_configured`；每个开关的说明收进标签后的「?」徽标，不铺常驻长段落。
- 目标测试三个端点 `POST /api/v1/system/observability/test/{snmp,syslog,flow}`：一律 200 + 可读 `detail`，结论三档而不是布尔——`ok`（有确定证据）/ `unconfirmed`（发了但拿不到回执）/ `failed`（有确定失败证据）。snmp 打本机 161：v2c 走真 GET `sysDescr.0` 取回值；只有 v3 时做无认证引擎发现，收到 REPORT 只证明「服务在应答」，不说「凭据可用」。syslog UDP 只能是 `unconfirmed`，detail 里直接给出口（换 TCP 可得确定结论）；TCP 是真建连真写入。flow 发一个 `count=0` 的 v5 头，收集端按「本轮没有流量」正常处理，不污染统计。
- 请求体契约（220 逼出的第一个真缺陷）：`Option<Json<ObservabilityUpdate>>` 在「带 `Content-Type: application/json` 但没有 body」时被 axum 直接拒成 400 空 body，而卡片「不带 body 就用当前配置」的契约正相反。改为收 `Bytes` 自己判空：空白 → 当前配置；非空 → 解析 `ProbeUpdate`（三段全 `Option`、`#[serde(default)]`，只给 syslog 一段也能用）；坏 JSON → 400 `observability.invalid` 且 message 可读。`PUT` 仍走严格的 `ObservabilityUpdate`，不放松写入口。
- syslog 有界重试：首次 + 两次重试（`RETRY_DELAYS=[200ms,1s]`），新增 `retried` 与 `consecutive_failures`，成功一条即把连续失败清零；重试发生在转发任务里，业务线程只做 `try_send`，最坏 10 秒也不回压调用方。flow 增同一个 `consecutive_failures`，成功一轮归零。
- 告警接入：`SYSLOG_FAILURE_THRESHOLD=5` 条、`FLOW_FAILURE_THRESHOLD=2` 轮，判据是纯函数 `observability_plan`（进 → `open`、退 → `close`），`dedupe_key=observability:syslog|observability:flow`、`severity=warning`、`InsertMode::OnlyWhileUnresolved`，恢复走 `close_matched`，扫描挂在 `scan_once` 末尾，60 秒一轮。用连续失败而不是累计 `failed`，是为了让偶发抖动不开告警。
- UDP 能看见失败这件事，是三轮才做对的（220 逐轮暴露）：
  - 第一轮：每条日志新建一个**未连接** socket 去 `send_to`，ICMP 端口不可达差错落在已扔掉的 socket 上，目标早死了 `failed` 还是 0。改成按目标缓存**连接态** socket（`UdpSink`，出错即丢弃、下轮重建）。
  - 第二轮：连接态下首次发送照旧返回 Ok，差错要等**下一次**发送才以 `ECONNREFUSED` 抛回；而 `deliver_with_retry` 一失败就扔 socket 重连，新 socket 首条必然成功——重试把唯一证据盖掉。220 上 `sent` 涨到 361、`failed=0`、`retried=298`。改为「发送成功后再 `recv` 等一次 ICMP」。
  - 第三轮：这个等待原来只在 `consecutive_failures > 0` 时才做，于是「要失败过才校验、要校验才会失败」自锁，死目标 150 秒内 `failed` 仍为 0、告警永不开。给 `UdpSink` 加 `fresh`：**新建连接后的第一条投递无条件校验一次**，之后回到仅失败态校验；flow 侧同一处门槛一并改掉，不再依赖「一轮里至少两个包才可能撞出 `ECONNREFUSED`」。
- 单测：`parse_probe_body` 三条（空 body 用当前配置、只给一段、坏 JSON 可读）、`connected_udp_surfaces_dead_receiver_on_next_send`、`fresh_socket_verification_detects_dead_target_without_prior_failure`、`retry_budget_is_bounded`。
- 验证：17 项门禁全绿（`sha=55e6eaf58`、`gates=17`、`time=2026-12-24T01:13:02Z`）；二进制 71,382,672 B / `sha256=2da915494fcb02215787b02dd5fdfb878b072b542c4e941dc2c80bd19c5a7968`（远端一致）、`web_index_sha256=cb7be0a9ebb5d080…`（前端自 `788898c6` 未变）、`[prune]` 9008K→5076K 引用缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-55e6eaf58-20261224-094004`；220 `/api/version` = `26.11.2 / git=55e6eaf58`。
- 220 实机（官方产物）目标测试：空 body → 200 `unconfirmed` 401ms；只给 syslog 一段 → 200；坏 JSON → 400 `observability.invalid`「请求体不是合法 JSON：key must be a string at line 1 column 2」；syslog UDP 5514 → `unconfirmed`（「UDP 没有回执…换 TCP 可得到确定性结论」）；TCP 5514 → `ok` 0ms「已建立 TCP 连接并写入 1 条测试日志」；UDP 5515 无监听 → `failed`「端口没有监听（收到 ICMP 端口不可达）」；flow 9995 → `unconfirmed`、9996 → `failed`；snmp → `ok`「v2c GET sysDescr.0 已回包：Ostium 26.11.2 Linux 6.12.118+deb13-amd64 (built-in read-only SNMP agent)」。主流程 `GET /api/version` 51ms、`GET observability` 52ms、`GET alerts` 54ms，未被探测阻塞。
- 220 实机故障链：把 syslog 指到死端口后 `failed` 218→249、`retried` 436→498、`consecutive_failures` 31，`last_error=UDP 目标 127.0.0.1:5515 不接受投递：Connection refused (os error 111)`；告警中心开出 `observability:syslog`「远程 syslog 持续投递失败」，detail 为「连续 49 条投递失败（每条已按 200ms / 1s 退避重试两次，累计重试 100 次）」。起监听、目标改回 5514 后 `streak` 归 0、`sent` 继续增长，60 秒内两条告警 `resolved=true ack=true`，detail 追加「（自动确认：远程 syslog 投递已恢复）」；监听端收到 38 行 RFC5424。flow 侧同链：9996 连续 7 轮失败开告警、恢复后自动确认。
- 边界（不冒充已交付）：syslog 走 UDP 时永远只能给 `unconfirmed`（协议没有回执），要确定性结论必须用 TCP；告警阈值（syslog 5 条、flow 2 轮）是实现在代码里定的数，用户未单独确认；三张前端卡只有 `vue-tsc` + prettier + vitest 的验证，**没有浏览器截图证据**（220 无桌面浏览器）；`PATCH` 单个字段、按目标分组的多接收端、syslog TLS 均未做。

## 26.11.1 — 2026-12-23

### J1：可观测性导出（SNMP 只读 / 远程 syslog / NetFlow v5）

- 缺口：面板只有自己的界面，外部监控（Zabbix / LibreNMS / PRTG 这一类）一个指标都拿不到，日志出不了机器，连接明细也导不出去做审计。本轮的判据是「默认全关、开启只导出、不影响数据面、凭据不回显不进日志」——不做「装完就对外开一个 `161/UDP`」。
- 配置与热生效：不塞进 TOML 系统配置，独立 `LAND_HOME_PATH/observability.json`（目录 `0700` / 文件 `0600` / `json.tmp` 原子替换），结构在 `landscape-common`，运行态走 `ArcSwap` 广播；保存后立即 `apply()`，另给 `POST /api/v1/system/observability/reload` 重读盘。`GET` 只回 `community_configured` / `auth_secret_configured` / `priv_secret_configured` 三个布尔，三个凭据一个字都不回显（220 上对返回体 grep 三个明文字面量，命中 0）。
- SNMP：只做 Get / GetNext / GetBulk。SET 一律拒——v1 回 `readOnly(4)`、v2c 与 v3 回 `noAccess(6)`；Trap / Inform 不实现。MIB 只覆盖 MIB-II 的 `system` / `interfaces` / `ip`（IPv4 `ipAddrTable`），220 上是 289 条 OID；没有 PEN 就不伪造 OID，`sysObjectID` 老实回 `zeroDotZero`。
- SNMPv3 USM 三档全通：noAuthNoPriv / authNoPriv / authPriv，认证 MD5 / SHA1 / SHA224 / 256 / 384 / 512（按 12/12/16/24/32/48 截断），加密 AES-128-CFB 与 CBC-DES；引擎发现回 `usmStatsUnknownEngineIDs` REPORT，时间窗 150 秒，认证失败静默丢弃并计 `rejected_auth`。认证校验的做法是「把报文 auth 参数区间就地清零后重算 HMAC」（`parse_message` 记 `auth_offset`，不重编码），避免重编码引入的字节漂移。
- 远程 syslog：`tracing` 上挂常驻 Layer（registry 只能初始化一次，开关必须运行时可改），Layer 只做 `try_send`（有界 1024，满则丢最旧并计 `dropped`），独立转发任务按当前配置发 RFC5424，超时 3 秒，失败只记统计不阻塞业务；转发器自身 target 前缀跳过，防自噬。
- NetFlow v5：`ConnectRealtimeStatus` 只有 bps / pps 没有累计值，故 metric 新增 `FlowTotal` 与 `collect_flow_totals`，导出侧存基线做差；v5 只有 IPv4，一条连接拆两条单向记录；`finalized` 发完最后增量后不进下一轮基线，避免重复计。
- 220 实机逼出的八条真缺陷（全部修掉并留单测）：① 隐私密钥取错来源——`build_v3_response` / `decrypt_scoped` 拿 auth key 当 priv key 用，USM 要求 priv secret 独立本地化；② DES 的盐与 IV 不符 RFC 3414 §8.1.1.1（pre-IV 取本地化密钥第 8..16 字节、盐 = `boots(4)||localInteger(4)`、IV = 盐 XOR pre-IV），AES 侧按 RFC 3826 确认 IV = `boots(4)||time(4)||salt(8)` 且不与密钥异或；③ 安全级别可降级——配了 auth / priv 的用户能用 noAuthNoPriv 白拿数据，改为回 `usmStatsUnsupportedSecLevels`；④ `scopedPduData` 一律按 OCTET STRING 编码，而 BER 里这是 CHOICE，明文必须是 ScopedPDU SEQUENCE 本身（客户端报 `security service 3 error parsing ScopedPDU`）；⑤ 解析侧同步保留明文 scoped 的整个 TLV，否则重新包壳时丢了 SEQUENCE 头；⑥ 回包 HMAC 用错密钥——摘要必须用 auth key、加密才用 priv key，混用会让客户端报 `Authentication failed` 并发 `usmStatsWrongDigests`；⑦ REPORT 不该带 priv 位，但该签名的要签名，否则客户端把「引擎未知 / 时间窗」判成认证失败；⑧ 加密盐原是固定常量 `0x5a5a…0001`，改启动时按系统纳秒播种。
- 另有五处是测试自己写错：RFC5424 断言的 epoch 差 16 小时、OID 首段没按 base-128 varint 编解码（`0x80` 被读成 `2.0`）、GETBULK 的 `non_repeaters` / `max_repetitions` 复用了 `error_status` / `error_index` 的位置、v3 `msgSecurityParameters` 是 OCTET STRING 又包一层 SEQUENCE 却只拆一层、NetFlow 布局测试自身偏移写错。
- 验证：17 项门禁全绿（`sha=50ab0a1d9b0bd9cd83f120c85aa7d3ede2b30f2b`、`gates=17`、`time=2026-12-23T19:20:28Z`）；二进制 71,250,768 B / `sha256=b66ed1c1a51ebce36ae0f00ac37783577feffc35d0d9b8e186df3178bbe56418`（远端一致）、`web_index_sha256=ae4cde6f…`（J1 未动前端）、`[prune]` 8988K→5056K 引用缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-50ab0a1d9-20261224-033906`；220 `/api/version` = `26.11.1 / git=50ab0a1d9`。
- 220 实机（官方产物）：v3 authPriv AES-128 与 DES 两档 `snmpget` 都取回值，`snmpwalk .1.3.6.1.2.1.1` 七行正常（`sysObjectID=.0.0`、`sysContact=ops@ostium.local`、`sysLocation=lab-220`），`snmpbulkwalk .1.3.6.1.2.1.4.20` 多行 `ipAddrTable` 正常；降级到 authNoPriv / noAuthNoPriv 都是 `Unsupported security level`；错认证口令与错加密口令都是 `Timeout`（静默丢弃，设计行为）；v3 SET `noAccess`、v2c SET `noAccess`、v1 SET `readOnly`、错 community `Timeout`；`ss -lunp` 显示 `0.0.0.0:161`。
- syslog 与 flow 实机：重启 ostium 后配置从磁盘恢复、启动日志即刻外发，本机 UDP 5514 接收端收到 189 行，PRI 134 = facility 16 + info，形如 `<134>1 2026-12-23T19:52:22Z landscape ostium 652496 landscape_webserver - Received SIGTERM (systemctl stop)`；UDP 9995 收到 17 个报文 / 424 条记录，header `version=5 count=30 engine_id=7 sampling_interval=0`，每条连接拆正反两条单向记录（`input/output` 分别为 `2/0` 与 `0/2`）。运行时计数：`syslog sent=172 failed=0 dropped=0`、`flow packets_sent=81 records_sent=2154 skipped_zero=1412`。
- 数据面对拍：验收时在 220 建临时 netns（`192.168.5.240/24`，挂 `br-lan`）当 LAN 客户端，ping 网关 2/2、`curl http(s)://1.1.1.1` 都回 301，导出开着不影响转发；收尾拆掉 netns 与 veth。
- 边界（不冒充已交付）：只做 NetFlow v5（v9 / sFlow 未做）；SNMP 监听固定 `0.0.0.0`，只能改端口不能选绑定接口；远程 syslog 只有 UDP，没有 TLS，只有 `min_level` 一个过滤维度；`sampling_interval` 写 0（未做采样）；Trap / Inform 不发，只支持被动查询；`finalized` 末次增量与跨重启基线重置只有单测覆盖，实机只跑了百秒级稳态导出。

## 26.11.0 — 2026-12-23

### I 轮：UPnP IGD / NAT-PMP / 一键 DMZ（服务端默认关闭，DMZ 与端口转发分离）

- 缺口：NAT4 端口转发只能手工建，游戏机 / BT / 远程桌面这类自建映射的客户端一个都进不来；「一键 DMZ」也没有，需要逐个端口开。本轮的判据是「服务默认全关、开了才动」，不做「装完就暴露」。
- 落库通道（I1）：NAT4 静态规则加 `owner`（`manual` / `upnp` / `dmz`）与 `full_port`，UPnP 与 DMZ 建的规则和手工规则同表同视图、按 owner 区分来源，`full_port` 表示整段端口（DMZ 用）。删除按 owner 隔离，`/upnp` 关掉时只清自己那两个 owner，手写规则不动。
- UPnP IGD（I2）：SSDP 发现 + 九动作 SOAP，映射进 NAT4 静态表并带租约；租约到期由 reaper 回收（`default_lease_secs=3600`、`max_lease_secs=604800`，超上限按上限截）；保留端口 `[22,80,443]` 与 LAN 白名单 `lan_cidrs` 双闸，被拒的请求一样进审计（`outcome=rejected` + 原因）。`GET /api/v1/upnp/{config,status,mappings,audit,dmz}`。
- NAT-PMP（I3）：v0 UDP 5351 映射与租约，与 IGD 共用同一张映射表、同一套白名单与审计，只走 `allow_natpmp` 开关。
- DMZ（I4）：与端口转发分开的独立开关，落一条 `owner=dmz` 的 STATIC 兜底 DNAT；`excluded_below=1024` 与「已被显式规则占用的端口」不进 DMZ（当前 220 上 `excluded_by_rules=3`）。`PUT /api/v1/upnp/dmz`。
- 前端（I5）：`/firewall-nat/upnp` 页，1440 双列 / 760 / 390 单列三档。
- 默认值：`enabled=false`、`allow_natpmp=false`、`reserved_ports=[22,80,443]`、`lan_cidrs=[172.17.0.0/16,172.19.0.0/16,192.168.5.0/24]`（docker 网段加 LAN 桥网段）。关着的时候 SOAP `AddPortMapping` 直接回 606，不落库、不写审计——这是设计行为，不是缺陷。
- I6 实机逼出的八条真缺陷，全部修掉：`300895ec` SSDP 用网段地址当主机地址；`c4c2bf1f` `::ffff:` 来源被判 403；`6b58f9fb` SOAP 入口归一化 + 内部端口白名单；`9a2cd41e` DMZ `PUT` 撞乐观锁把自己锁死；`ed405176` 与 `c0c0eaa0` 两张 ARRAY 表查表指针恒非空（排除表与槽位）导致判断失效；`bb6b4d54` DMZ 回程在 LAN 侧没有解析入口；`e57d1365` 静态映射回程被 LAN 默认出口改写。
- 最后两条是同一根链，也是本轮真正的坑：`e57d1365` 写的 `if (a && b) ptr = bpf_map_lookup_elem(...)` 被 clang 19 折成 `ptr |= 0`，verifier 报 `pointer arithmetic on map_value_or_null prohibited`，整个 `tc_lan_ingress_route` 装不上 → `br-lan` 的 clsact 空、LAN 主机连外网也不通（症状伪装成「DMZ 不通」）。`df6e6554` 改成显式分支 + `goto`。
- 装上了还没完：`napt_ct` 没 pin，NAT4 与 LAN 路由各编出一份私有副本，NAT4 建的 ct 在 7287 号 map，LAN 路由读的是 7225 号空表，`napt_static_reply_in_lan()` 恒返 0，回程照旧走 LAN 默认出口（`mihomo-tun`）被代理栈 RST。中间那版（`a63359bd`）给 map 加 `pinning, LIBBPF_PIN_BY_NAME` 并在两个 loader 里无条件 `pin_and_reuse_map`，把 NAT4 服务直接打挂——`reuse_pinned_map` 要求 pin 已存在，而 `napt_ct` 从来没人预创建（value 带 `bpf_timer`，userspace 建的 map 没有对应 BTF，建不出来）。`18094d0f` 改回 libbpf 自己的语义：header 去掉 pinning 标志、只由 Rust 侧 `set_pin_path`，新增 `pin_or_reuse_map()` 走既有的 `reuse_pinned_map_or_recreate()`（没 pin 就建完再 pin、`EEXIST` 自动重试复用、布局漂移删了重建），并在 `maps::init_path()` 启动时先删上一轮的 pin 免得复活旧连接与失效 timer。
- 验证：17 项门禁全绿（`sha=18094d0f3 gates=17 time=2026-12-23T12:00:39Z`）；二进制 70,671,120 B / `sha256=e89345de625f08c6…`（远端一致）、`web_index_sha256=c176a577…`、`[prune]` 8988K→5056K 引用缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-18094d0f3-20261223-202859`；220 `/api/version` = `26.11.0 / git=18094d0f3`。
- 220 实机：`napt_ct` 实例数 1、pin 在 `/sys/fs/bpf/landscape/default/napt_ct`；`services/lan/status` = `br-lan: running`、`tc filter br-lan ingress` 有 `tc_lan_ingress_ direct-action`；DMZ（`192.168.5.243:8080`）从 WAN 侧 `10.0.0.50` 连测 5 次全 `200`、响应体 `dmz-target-ok`；LAN 主机（netns `dmzd`）出网 `1.1.1.1=301`。重启服务后复验：仍是单实例、pin 重建、DMZ 仍 `200`、LAN 出网仍 `301`——跨重启不回归。
- 接口面：`config/status` 均为 `enabled=false allow_natpmp=false`（默认关闭）、`mappings=[]`；`dmz` = `enabled=true target_ip=192.168.5.243 excluded_below=1024 excluded_by_rules=3`；`audit` 里同时能看到 NAT-PMP 的 `accepted / rejected(1024 以下或保留) / deleted` 三种 outcome。
- 边界（不冒充已交付）：DMZ 的「公网可达」验不到——220 只有一条 `ens18` 上行、没有公网 IP，能证明的只是「WAN 侧 `10.0.0.50` → `10.0.0.220:<端口>` 的 DNAT 与回程正确」。UPnP IGD / NAT-PMP 的实机证据只在默认关闭态与 NAT-PMP 的一次后端联调（`192.168.5.240` 的 accept/reject/delete 三条审计）上，没在 220 上跑第三方客户端（Xbox / Transmission）真连；`enable=true` 之后的 SSDP 通告与九动作 SOAP 全流程只看过单测与手工 SOAP，属未实机验的部分。DMZ 验证用的 netns `dmzd` 是临时测试床，收口后已拆。

## 26.10.0 — 2026-12-23

### H2：电源/磁盘事件接入告警中心 + 概览摘要

- 缺口：H1 把 UPS/SMART 读进来了，但事件只落在 `/system/power-health` 自己的事件表里；断电、低电、坏道进不了告警中心，概览页也看不见。
- 接入方式：与 `scan_failover` 同构的「扫描器 + 游标」，不做事件驱动直调。`PowerHealthEvent` 增 `seq`（`#[serde(default)]`，`push_event` 时 +1），`load_events()` 升 `pub(crate)`；`AlertStore` 增 `power_cursor`（store 仍 version 1，旧 store 反序列化即按无游标处理）。首次运行无游标时按 `(target, kind)` 取最后一条再按 `seq` 排序——否则「机器本来就永远没有 UPS」这种稳态永远不会告警。
- 严重级映射（纯函数 `power_action`）：`ups_low_battery` → critical；`ups_on_battery` / `ups_unavailable` / `smart_warn` → warning；`smart_unavailable` → info；`ups_restored` / `smart_clear` 只关闭同类未恢复告警（detail 追加「（自动确认：…）」并截 2000 字符）。`close_matching` 刻意不比时间戳：告警 `first_at` 是墙钟、事件 `ts` 是采集时刻，天然差几秒。
- 重放不能重开（本轮修掉的真缺陷）：扫描器原用 `Dedupe`（300 秒窗口），而 `power_health` 进程内没有上一状态，每次启动都会重放一条同类 `*_unavailable` → 已 ack 的告警每次重启被重新点开、超过窗口还会新开一条，对「本来就没有 UPS」的机器就是告警疲劳。新增 `AlertEvent.resolved`（只有系统确认恢复才 true，用户 ack 不算恢复）与 `InsertMode::OnlyWhileUnresolved`（同 `dedupe_key` 只要还有未 resolved 的就不新开）；`close_matching` 对未 ack 的照旧自动确认并置 `resolved`，对已 ack 的只置 `resolved`、不改文案。单测 `unchanged_state_replay_does_not_reopen_acked_power_alert`。
- 前端：概览页新增「电源与磁盘」卡（`PowerHealthSummary.vue`，挂在「服务健康」与「分流拓扑」之间，全宽两段：UPS / 磁盘），状态胶囊 + 电量/续航/负载/输入电压 与 温度/重映射/待定/不可纠正；降级直出真实 reason；卡头显示未确认告警条数与详情入口；60 秒同拉 `/system/power-health` 与 `list_alerts({source:"power",unacked:true})`；900px 以下单列。
- 验证：17 项门禁全绿（`sha=fe19b4df6, gates=17`）；release 二进制 70,134,000 B / `sha256=c8ca1b002ba2ad39…`（远端一致）、`web_index_sha256=1ed601d6…`（前端自 `4c9a14c12` 未变）、回滚点 `/root/.ostium/bak-deploy-fe19b4df6-20261223-000559`、`[prune]` 8964K→5032K 缺失 0 / 孤儿 0；220 `/api/version` = `26.10.0 / git=fe19b4df6`。
- 220 实机：`/system/power-health` 双侧 `available=false`（`upsc` 连接被拒、`smartctl` 报告不支持 SMART）；`GET /system/alerts?source=power` 立即产出 `ups_unavailable`(warning) 与 `smart_unavailable`(info)，`delivery.status=skipped`（webhook 未开）；ack 与 `ack-all` 均 200，`unacked` 2→1→0。重启复验：新 boot 写入 `seq 7,8`，扫描器把 `power_cursor` 6→8，告警仍 2 条、`acknowledged` 保持 true、`unacked=0`——**重启不再重开**。三档 1440/760/390（Playwright）`page_overflow_px=0`、`console_errors=0`、`bad_responses=0`，`.ov-ph-grid` 1440 同行、760/390 单列。
- 边界（不冒充已交付）：220 无 UPS、`sda` 是 QEMU 虚拟盘（`smart_support.available=false`），只有两条 `*_unavailable` 稳态可验；`ups_on_battery` / `low_battery` 与 `ups_restored` / `smart_clear` 的关闭语义、「恢复之后同一问题再开」只由单测（`scan_forwards_power_events_and_autocloses_recovery`、`unchanged_state_replay_does_not_reopen_acked_power_alert`）覆盖，实机未造出真恢复。三档截图取自 `4c9a14c12`（当时 2 条未确认），前端产物两版同为 `1ed601d6…`，实现未变。

## 26.9.3 — 2026-12-22

### 上游可用改动吸收（upstream-pick）：PPPoE 退避、v4/v6 分族出口、接口归属校验

- 背景与方法：上游 `ThisSeanZhang/landscape` 从 fork 基线 `4d61c837`（2026-11-25）走到 `57e4d7dc`（2026-12-21，0.29.0），195 个提交、1610 文件、+130121/−25358；我方自同一基线改了 1759 文件，与上游重叠 225 文件。整仓 merge 不可行，本轮按「取意图不取代码」逐条移植，只剩能与上游同源的部分才照抄。上游新增的 `landscape-dpi`（PoC）与 `landscape-container`（与我方 Compose 冲突）决定不接；UPS/SMART、告警中心、访客 AP 仍是我方差异化，上游没有对应实现。
- ① PPPoE 有界指数退避 + 载波恢复唤醒（对应上游 `f772e7b6`，该提交改写整个 `pppoe_client` 目录，无法 cherry-pick，故新建自包含模块）：新增 `landscape/src/wan_service/pppoe_client/carrier.rs`（约 470 行）。退避阶梯 5 → 10 → 20 → 40 → 80 → 160 → 300 秒封顶（`DEFAULT_REDIAL_BACKOFF_BASE_SECS = 5`、`MAX_SECS = 300`、`compute_redial_backoff`），拨号等待用 `tokio::select! { biased }` 同时监听停止信号、载波事件与退避定时；`CarrierRecoveryTracker` 只认目标 ifindex 的 down→up 边沿，`spawn_carrier_recovery_watcher` 绑 `RTMGRP_LINK` 收内核链路事件，拨号前先 `mark_dial_attempt_carrier_baseline`，从而「退避中期网线插回」能立刻重拨而不是干等 300 秒。任务退出用 `AbortOnDrop` + `DropGuard` 双保险，不泄漏 watcher。`landscape/Cargo.toml` 给 `tokio-util` 补 `rt` feature。
- ② v4/v6 分族默认出口（对应上游 `97fd7c9e`，该提交建立在其重写过的路由引擎上，我方是另一套 `wan_default_selection` + `kernel_default_nexthops_filtered`，故按语义重写）：`landscape-core/src/route/wan.rs` 的 `default_route_for` 增加 `owner_sort_key`（`Link` → `(0, uuid)`、`Netns` → `(1, name)`）排序取第一再按 `iface_name` 破平，保证同一份配置在多次调用里选出同一条链路（此前靠 `HashMap` 遍历顺序，属隐式不确定）；`refresh_default_router` 的 v6 分支不再写 `ipv6_wan_ifaces.values().find(default_route)`，改为与 v4 共用 `default_route_for`，两族各自取快照、不再嵌套持锁。`RecordingRouteDataplane` 增加 `wan_slots_v4/v6` 记录与访问器，补 2 条单测锁住「两族可指向不同链路」与「同族多个候选排序稳定」。
- ③ 顺带挖出的真 bug：`/proc/net/if_inet6` 的真实字段是 `addr ifindex plen scope flags iface`，我方 `parse_if_inet6` 把第二个字段当成了前缀长度，于是 ifindex 被当成 plen——`add_ipv6_lan_routes` 会把一条 `/128` 主机地址「放宽」成 `/<ifindex>`（220 的 `ens18` 索引是 2，直接得到 `/2`）。修法：改读第 3 字段、`plen > 128` 整行丢弃。该处单测的夹具地址还手抄成了 34 位十六进制（IPv6 是 32 位），解析器直接跳过整行，测试从写下那天就是红的；现在夹具由 `u128` 格式化生成，并新增 `ifindex_is_not_mistaken_for_the_prefix_length`。
- ④ 接口 zone / VLAN 归属校验（对应上游 `9728bd2f` + `5c7c5fc7`，合计 95 文件 / +3924，建立在其重写过的配置服务上——`resolve_existing_or_live_config`、`lan_network_store().has_direct_binding`、`iface_ops().delete_iface_cascade`、`ensure_vlan_parent`、`lan_network` 表这些符号我方一个都没有，仍按判据重写）：新增 `landscape/src/config_service/iface_ownership.rs`，四个纯函数——`vlan_parent_violation`（父口不能是 `lo`、无 MAC 的接口、Bridge、VLAN 自身、WAN 分区接口、被非 `br_lan` 网桥占用的接口；`br_lan` 成员放行，即单臂拓扑允许 VLAN 压在桥成员上，这是本轮的设计判断不是照抄）、`vlan_slot_conflict`（同一 `(父口, VID)` 已被别的名字占用时拒绝，配置侧与内核侧都查）、`vlan_child_of` / `vlan_children_violation`（已有 VLAN 子接口的接口不能再改 WAN 分区、不能挂进网桥；`index=None` 时只信配置、不猜内核状态）。
- ⑤ `IfaceError` 从 1 个码扩到 9 个（`landscape-common/src/config_service/iface/error.rs`，全部带 `#[api_error]` 注解）：`iface.not_found` 404、`iface.already_exists` 409、`iface.invalid_vlan_id` 422、`iface.invalid_vlan_parent` 422、`iface.vlan_parent_zone` 409、`iface.vlan_slot_taken` 409、`iface.has_vlan_children` 409、`iface.vlan_create_failed` 500、`iface.set_controller_failed` 500。`iface_service.rs` 的 `validate_vlan_request` / `create_vlan` / `set_controller` / `change_zone` 全部改为返回 `IfaceError`；`change_zone` 对未知接口回 404 而不是静默成功。`landscape-webserver/src/interfaces.rs` 的 `change_zone` handler 把归属校验放在 `remove_iface_services` **之前**（先判后拆，避免拒了请求但服务已被摘掉）。
- ⑥ F2 的 `change_zone(Lan)` 补丁被这条校验替代：`wifi_guest_ap.rs::ensure_iface_zone` 不再吞登记失败（此前拿到 `()` 就置 `zone_registered=true`，DHCP 会拿着一个不存在的分区继续建），`release_iface_zone` 改为 `let _ =`（退场尽力而为）。`LandscapeInterface` 新增 `vlan_id: Option<u16>`（`landscape-common/src/dev/mod.rs`），`netlink/convert.rs` 从 `LinkInfo::Data(InfoData::Vlan(nlas))` 的 `InfoVlan::Id` 解析——这条是有意补的：内核侧判据若拿不到 VLAN ID，`vlan_slot_conflict` 的内核侧那一半等于空转。
- ⑦ 门禁矩阵两处真空洞（本轮真正的收获）：`landscape-core` 一行门禁都没跑，175 条单测（含上面那条红的）从未进过任何一次体检；`cargo test -p landscape --lib` 同样一条门禁都没跑，571 条 daemon 单测也是盲区。产品改名 landscape → ostium 后，`cert::tests::expected_auto_api_fallback_cert_is_reusable` 里手抄的域名和常量（`ostium.local` + 旧域名共 4 条）对不上，红着没人知道；`netlink::ethtool::tests::test_gro_roundtrip` 硬编码 `ens6`、要 root、会真改网卡 GRO。修：对照组改为从 `auto_api_fallback_domains()` 取，ethtool 那条标 `#[ignore = "needs root and a real NIC with ethtool ioctl support; pass TEST_IFACE"]`；`scripts/ci_local.sh` 新增 `test_core_engine()`（`cargo test --locked -p landscape-core`）与 `test_daemon()`（`cargo test --locked -p landscape --lib`）两个门禁，skip 名单、`gates=17` 与「17 项全绿」文案同步。
- ⑧ 验证：`cargo test -p landscape-core` 175 passed；`cargo test -p landscape --lib` 571 passed；`cargo test -p landscape wan_service::pppoe_client` 109 passed（另 1 条 `#[ignore]` 真实 veth 用例，已在 WSL root 实跑，断言 `matches!(woke, Ok(Ok(())))` 以排除「watcher 早退只靠定时器醒来」的假绿）；`bash scripts/ci_local.sh --only test-daemon` 与 `--only test-core-engine` 各自 PASS；clippy `-D warnings`、rustfmt 通过。门禁章 15 → 17。
- ⑨ 全量门禁与部署：17 项全绿（`sha=9334a3ebf70417824066d95b46253a3b6b72cd52`、`gates=17`、`time=2026-12-22T13:01:34Z`）；二进制 70,108,144 B、`sha256=60912a884c93fb9d…`（远端一致）；`web_index_sha256=ea6c14ae9547a97941527a54d27bd9e189007cd63ee986d464f8fb3f57a1939a`；`[prune]` 8956K→5024K、引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-9334a3ebf-20261222-212252`；220 `/api/version` = `26.9.3 / git=9334a3ebf / started_at=1797945777`。
- ⑩ 220 实机验收（证据 `docs/design/audit-2026-12-22-upstream-2693/`）：① VLAN/zone 归属 23/23 全过——`ens18`（WAN）当父口 409 `iface.vlan_parent_zone`；把 `ens19` 临时改 lan 后建 `acc-vlan2693`（VID 2693）成功，`config.vlan_id` / `config.vlan_parent` 与 netlink `status.vlan_id` 三处一致；同名 409 `iface.already_exists`；同 `(父口,VID)` 换名 409 `iface.vlan_slot_taken`；父口有子接口时改 WAN 与挂 `br-lan` 均 409 `iface.has_vlan_children`；VLAN 自身改分区 200；`lo` / `br-lan` 当父口 422 `iface.invalid_vlan_parent`；VID 4095 422；未知父口与未知接口改分区 404 `iface.not_found`；删除后接口消失；收尾 `ens19` 分区复原 `wan`。② PPPoE 退避与唤醒：AC 缺席时按 5 秒→10 秒两档退避（`redial_backoff.retry_count` 1/2）；在 10 秒档内把**对端** `ppac` down→up（目标口 `ppcli` 保持 admin UP，避免管理面重启服务），0.00 秒离开退避，日志两行 `carrier: physical carrier recovered (LOWER_UP), waking PPPoE redial backoff ifindex=99` 与 `runtime: carrier recovered during backoff, redialing immediately previous_retry_count=2`；起 AC 后 4.3 秒 `online`（IPCP `10.99.0.2/10.99.0.1`、`session_id=1`），随后 20 秒四次采样全 `online`；停 AC 后回到 `dialing`。收尾删链路、删 veth、停 AC，`ppp`/`pppoe` 已 `purge` 并删 `/etc/ppp`，220 残留接口 0、默认路由与 `ens19` 分区回到原值。
- 边界（不冒充已交付）：220 只有一条真实上行、没有 IPv6 WAN，v4/v6 分族出口只能由单测覆盖，实机未验（`ip -6 route` 里那条 `default via fe80::…` 是 RA 给的，不经我方选择器）；PPPoE 退避阶梯的 20→300 秒段与 300 秒封顶只由 `compute_redial_backoff` 单测覆盖，实机只抽到前两档；VLAN 归属校验里「VLAN 压在 `br_lan` 成员上（单臂拓扑）」是本轮设计判断，用户未单独确认，且 220 的 LAN 桥名是系统自带的 `br-lan`（白名单常量是 `br_lan`），该分支在 220 上走不到，实机只能验到「网桥当父口被拒」。

## 26.9.2 — 2026-12-22

### H1：UPS 与磁盘健康（无硬件如实标缺失，不补一名一数）

- 缺口性质：此前 Ostium 只知道网络好不好，不知道「电」和「盘」还撑不撑得住。断电、低电量、磁盘坏道、盘温升高这几类故障在面板上完全没有入口，用户只能自己登 SSH 跑 `upsc` / `smartctl`。H1 的目标是把这两条硬件读取接进来，并且**在没有硬件的机器上如实标未安装/不可用**——送 UPS 状态和 SMART 数值是这块最容易造假的地方。
- 后端新增 `landscape-webserver/src/system/power_health.rs`（约 950 行、14 条单测）：UPS 走 NUT 客户端 `upsc`，磁盘走 `smartctl -j -H -A -i <dev>`；配置落 `LAND_HOME_PATH/power_health.json`、事件落 `power_health_events.json`（目录 0700、文件 0600、`json.tmp` 原子替换、最多 200 条、视图取最近 50）；事件只在状态变化时追加。
- UPS 状态固定四态 `online / on_battery / low_battery / unavailable`；`LB` 优先于 `OB`（同时置位时不显示「在线」也不显示「电池供电」，直接低电量）。所有数值字段是 `Option`，缺就是 `None`，前端统一显示 `—`，不用 0 顶。
- SMART 只认 `smartctl -j` 的 JSON：`smart_status.passed`、`temperature.current`、`power_on_time.hours`、`ata_smart_attributes.table` 里 id 5（重映射扇区）/197（待重映射）/198（不可纠正）的 `raw.value`（数字与字符串两态都接）；阈值命中生成可读 `warn_reasons`，`disk_state` 取 `unavailable / warn / healthy`。
- 接口：`GET /api/v1/system/power-health`、`PUT` 同路径、`POST /api/v1/system/power-health/refresh`；错误码 `power_health.invalid`（400）/ `power_health.apply_failed`（500）；校验间隔 30–3600、温度上限 30–90、三个 SMART 计数 ≤1000、`ups_name` 只允许字母数字与 `- _ . @ :`、`disk_device` 可带 `/dev/` 前缀（自动剥掉）。
- 前端新增 `/system/power-health`「电源与磁盘」：状态条五项（UPS 供电 / 电量 / 磁盘健康 / 上次采集 / 采集工具）、UPS 卡、磁盘卡、采集设置卡、健康事件表；≥900 用表格、<900 换移动列表；三档无页面溢出。
- 本轮实机逼出来的四个自身缺陷（都不是外部条件导致，是设计没想全）：
  - `upsc` 零参会在零参时报 `invalid UPS definition`，空名字必须按 NUT 默认 `ups` 段去查；拆出 `probe_ups_named`，并把实际使用的段名回写 `view.name`，界面上看到的名字就是真被查的那个。
  - QEMU 虚拟盘的 `temperature.current` 是 `0`、`smart_support.available=false`，首版把 0 当真实温度读了出来。改为 `smart_supported == Some(false)` 时把温度/通电时长/三个计数/健康判定全部清成 `None`，并补 `unsupported_disk_drops_placeholder_numbers`、`supported_disk_keeps_numbers` 两条单测锁住。
  - 工具被卸掉后同一份 payload 会自相矛盾：`upsc_present/smartctl_present` 是即时探测、`ups.tool_present` 却来自上一轮缓存，出现「工具没装 but 原因还是连接被拒」。改为 `snapshot_from` 里工具不在就用「未安装 NUT 客户端（upsc）…」「未安装 smartmontools（smartctl）…」重写视图，同时保留磁盘的 `device/model/size_bytes`（读 `/sys`，与工具无关）。
  - 前端时间用 `toLocaleString()` 出的是 `12/22/2026, 5:29:57 PM`，改为全仓惯用的 `Intl.DateTimeFormat`（`12/22 17:59:22`）；采集设置卡原来铺满整行，按 AGENTS §7.4「单列短表单不拉满整行」限宽 760。
- 门禁链上一处真坑顺手修掉：`landscape-types/node_modules/axios` 是指向 `/mnt/c/...` 的符号链接，被 rsync 同步进 WSL 后造成 axios 双身份，`vue-tsc` 报 `src/main.ts(28,18) TS2345`。`scripts/wsl_sync_lib.sh` 增加 `--exclude=/landscape-types/node_modules`。
- 门禁：15 项全绿（`sha=41431f681, gates=15, time=2026-12-22T10:07:54Z`）。
- 220 实机验收（无 UPS、虚拟盘不支持 SMART）：`ups.available=false / state=unavailable / reason="upsc 失败：Error: Connection failure: Connection refused" / name="ups"`，数值字段全 `null`；`disk.available=false / state=unavailable / reason="smartctl 报告该设备不支持 SMART" / smart_supported=false / device="sda" / model="QEMU QEMU HARDDISK" / size_bytes=21474836480`，温度与三个计数全 `null`；`disks` 只有 `sda`。非法 `PUT {"interval_secs":5}` → 400 `power_health.invalid`，文案「采集间隔须在 30–3600 秒之间」；合法 `PUT` / `POST /refresh` 均 200；`/root/.ostium/power_health.json` 与 `power_health_events.json` 均 `-rw-------`。
- 工具缺席分支实机复验：临时 `mv` 掉 `/usr/bin/upsc` 与 `/usr/sbin/smartctl` 后，`ups.tool_present=false` + 原因变「未安装 NUT 客户端（upsc），无法读取 UPS 状态」，`disk.tool_present=false` + 原因变「未安装 smartmontools（smartctl），无法读取 SMART 属性」，`upsc_present/smartctl_present` 同步 `false`；还原后两者回 `true` 且原因回到真实连接失败/不支持 SMART。
- 构建与部署：二进制 70,046,032 B、`sha256=08940e106dc61f250fc68b444698fa785a56ebc054d7e45745f0bf7e49fda3a3`；`web_index_sha256=58d70845ea04a232229cd1c61267f87e403e230f7acdcd5ebdf188eae5e24f19`；`[prune]` 8956K→5024K、引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-41431f681-20261222-182507`；220 `/api/version` = `26.9.2 / git=41431f681 / started_at=1797935111`；三档截图 `docs/design/audit-2026-12-22-h1/`（`title="电源与磁盘"`、`blocks=5`）。
- 边界（不冒充已交付）：220 是无 UPS、纯 QEMU 虚拟盘的机器，**拿不到 UPS 正样本和真实 SMART 正样本**，「有 SMART 的磁盘读真实值」只由解析单测与 JSON 夹具覆盖，没有在真硬盘上验过；`online / on_battery / low_battery` 三态同理未实机复现。曾考虑用 NUT `dummy-ups` 造一个假 UPS 演示四态，但它会让面板显示「在线」——正是本功能要杜绝的伪造，故不做。为验收临时装的 `nut-client` 与 `smartmontools` 保留在 220（真实读取所需，且正是「有工具无设备」现场的组成部分）。

## 26.9.1 — 2026-12-22

### G3：默认路由被外部删除后自愈，面板不再假绿（220 断网验收）

- 缺口性质：G2 的 failover 只看「探测结果」，而探测走 `probe_host/32 via 网关`，压根不依赖内核默认路由。默认路由被外部删掉（配置漂移、别的工具覆盖、手工维护）时，探测照样成功、面板照样 `normal/主链路正常`，整机却已经出不了网。G3 的验收口径「事件与策略一致」就是冲这个来的。
- 首轮实测反例（验收后才修）：220 开启 failover（单链路 `ens18`）后 `ip route del default`，27 秒内状态自己回到 `normal/主链路探测正常`，同时 `wan-quality` 公网目标 100% 丢包、RTT 全空——两条探测在同一时刻给出相反结论，而策略什么都没做。
- 根因 1（写侧重装被缓存挡住）：`landscape-core/src/route/wan.rs::reconcile_kernel_default_ipv4` 只在内存缓存 `kernel_default_ipv4_cache != 期望值` 时才写内核。外部删掉路由后缓存仍等于期望值，`if *cache == Some(defaults) { return }` 直接返回，30s 周期 reconcile 永远不重装。
- 根因 2（读侧看不到）：探测链路的 `/32 via 网关` 是每轮临时加的路由，删除默认路由在其上完全无感，没有第二个信号源。
- 修复（core）：命中缓存后回读内核实际默认路由再判定，不一致就重装；新增公开 `kernel_default_ipv4_consistent()` 供上层复用，内核读取收进新接口 `RouteTableDataplane::read_kernel_default_ipv4`（默认实现跑 `ip -4 route show default`，单测可注入假内核）。
- 修复（failover）：每轮 `run_cycle` 在应用选择后核对默认出口；不一致先 `refresh_default_router()` 唤醒唯一写者，再轮询复核约 2s，不绕过单写者直接写内核。
- 事件口径：按「观测到的事实」记，不按「最终好没好」记——否则同一轮内修好时什么都不留（首轮实机正是踩了这个空，cut 之后零事件）。现在看到缺失就记 `egress_route_repaired`（重装成功）/ `egress_route_lost`（重装失败，`result=failed` 并把 `state_reason` 覆写成「主链路探测正常，但内核默认路由缺失且重装失败」，不抢状态机以免 Error↔Normal 每周期抖动），从坏转好记 `egress_route_restored`。
- 单测：`kernel_default_rewrites_after_external_removal`（模拟外部清空假内核，断言必须重装、重装后不再重复写）、`kernel_default_parse_tests`（单下一跳 / ECMP 多下一跳 / 只有 `dev` 的点对点 / 非默认路由行忽略）、`expected_pairs_follow_dev_only_nexthop`。
- 门禁与发布链的一处真缺陷顺手修掉：`ci_local.sh` / `release_220.sh` 用裸 `tar` 同步源码到 WSL 副本，tar 保留源 mtime，cargo 只看 mtime，于是「内容变了但 mtime 更旧」→ 认定没变 → 门禁绿灯跑的是旧代码。本轮实测新加的单测根本没被编进测试二进制（总数 171 而非 175）。改为共享 `scripts/wsl_sync_lib.sh` + `rsync -rlpc --no-times --delete`：内容没变的文件完全不碰（增量构建保留），变了的文件写成当前时间（cargo 必然重建）。
- 门禁：15 项全绿（`sha=c41c48319a4b3997a66247e00c0047356fa38711, time=2026-12-22T07:34:20Z`）。
- 220 实机验收（删默认路由 → 观察 → 自动恢复）：清理后 `default via 10.0.0.1 dev ens18` 在位，开启策略后 `ip route del default`，**2 秒**内路由被重装回 `default via 10.0.0.1 dev ens18`，事件 1 条 `egress_route_repaired / default_route_rewritten / success`；整个过程 `state` 保持 `normal`（单链路场景修复后确实正常），`state_reason` 不再出现「探测正常但无默认路由」的悬空绿。验收后已把 failover 配置恢复为基线（`enabled=false`、`state=disabled`）。
- 构建与部署：二进制 69,839,568 B、`sha256=b7fb0080e0862b7a4b119153cfeabb33a5ec9c4e1e9ec53cddacb09b2c58acb7`；`web_index_sha256=684e74c9c9f696e8cb7e92eda892018dbe142ad0f63299417eb0b45bea25b708`（前端产物随版本号变化，源码未改）；`[prune]` 8932K→5000K、引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-c41c48319-20261222-155105`；220 `/api/version` = `26.9.1 / git=c41c48319 / started_at=1797925870`。
- 边界（不冒充已交付）：220 只有 `ens18` 一条真实上行，真实「主备切换 / 回切 / 会话粘性」仍缺第二条链路（`ens19` 在隔离 `vmbr4`，接同 L2 要改 PVE，属禁区），G3 只证明「策略与实际出口一致」这一半。

## 26.9.0 — 2026-12-22

### F3：Wi-Fi 访客 AP 大轮收口（三档界面 + 全流程 + 四条真缺陷）

- 缺口性质：F1/F2 都有「界面看着能用、实际只成功一次」的痕迹，F3 不做新功能，只在 `26.9.0` 上把访客 AP 的**建 → 看 → 改 → 拆**在 1440 / 760 / 390 三档走通，并把过程中暴露的缺陷修掉。UPnP 未实现（属 Wave I），F3 不涉及。
- 缺陷 1（整页 401）：`landscape-webui/src/api/systemWifiGuestAp.ts` 用裸 `axios.create({ baseURL: "/api/v1/system/wifi-guest-ap" })`，没 `applyInterceptors(...)`。后果不只是 401——该实例也不接 401 跳登录、不接 `x-refresh-token` 续期、不走统一错误提示。改为 `applyInterceptors(axios.create({...}))`，与 `systemGuestNetwork.ts` 同范式。
- 新增 `scripts/check_api_interceptors.py` 把这类缺陷做成判据：`landscape-webui/src/api/**` 内 `axios.create(` 次数必须不大于 `applyInterceptors(` 次数，只扫 `.ts/.tsx`、跳过测试与 `.d.ts`，`--self-test` 4 条（裸 create 判红 / 已接线放行 / 两个实例只接一个判红 / 无实例放行），并入 `scripts_check()`（`envelope_check`、`extractor_check` 之后），门禁项数仍是 15。真仓跑出「66 个接口文件全部走 applyInterceptors」；仓内唯一裸 `axios.get` 是 `api/prefs.ts` 的登录页背景图，不需鉴权，刻意不在判据内。
- 缺陷 2（弹层撑满）：1440 档 `.n-modal` 实测 `x=12,w=1416`，源码写的是 `max-width: 640px`。原因：naive-ui `preset="card"` 的 modal 自身带 `n-card` 类并内联 `width: calc(100vw - 24px)`，只给 `max-width` 会被内联 `width` 吃掉（`modal.querySelector('.n-card')` 取不到自己、`.n-card__content` 为 `null`）。按仓内 `Apps.vue` 既有范式改为 `:style="{ width: 'min(640px, calc(100vw - 32px))' }"`；改后三档弹层 640 / 640 / 358，`modal_overflow=0`。
- 缺陷 3（重新配置存不了）：前端 `form.passphrase` 留空表示「沿用旧口令」（`pass_keep_ph`），`validate_step` 也放行空口令；但后端 `validate_input` 无条件 `validate_passphrase(&input.passphrase)`，空串必报错，`preview` 与 `apply` 都 400——等于「改个隔离或地址池就保存不了」。改为 `validate_input(input, existing: Option<&WifiGuestAp>)`：口令 trim 后为空且存在旧配置时继承旧口令，没有旧配置仍按 8–63 位拒绝；`preview_wifi_guest_ap` 以 `load_config().ap` 作 existing 并在继承时把 `wpa_passphrase=` 行替换为 `wpa_passphrase=********` + 注释，真实口令不出服务端。新增单测 `empty_passphrase_inherits_saved_one`（继承 + 无旧配置拒绝两分支），`wifi_guest_ap` 单测 13 条全过。
- 缺陷 4（僵尸进程）：`landscape/src/wifi/mod.rs::create_wifi_service` 收尾只 `child.kill()` 不回收，每轮重新配置 / 拆除都留一条 `<defunct>` hostapd 挂在服务进程下（F3 三档连跑后 220 上攒到 4 条），长时间反复改配置会堆进程表。改为 kill 后 `child.wait()` 立即回收。
- 门禁：15 项全绿（`deps`/`check`/`clippy`/`clippy-matrix`/`fmt`/`test-core`/`test-apps`/`test-webserver`/`e2e`/`cformat`/`frontend`/`frontend-types`/`frontend-tests`/`scripts`/`docs`），新增 `scripts/check_api_interceptors.py` 落在 `scripts` 项内。
- 26.9.0 全流程三档验收（`docs/design/audit-2026-12-22-f3/`）：1440 空态 → 三步向导建 `ostium-guest-e2e`（2.4G ch6、隔离开、`192.168.70.0/24`）→ 卡片 720×330 → 拆除对话框 446×134 → 回空态；760/390 看卡片并走「重新配置」三步（口令留空验继承）后取消；三档 `page_overflow=0`、`modal_overflow=0`、`alert` 全空，弹层 640×{479,510,876} / 640×{503,534,631} / 358×{538,588,820}。有客户端现场：`wlan1` 以 STA 关联（`-30 dBm`），三档卡片在线客户端 1 行、高度 357 / 357 / 433。
- 口令沿用端到端：已有 AP 时空口令 `POST …/preview` → 200 且文本为 `wpa_passphrase=********` + `# 口令沿用已保存的值`；空口令 `PUT` → 200 `state=running`，落盘口令长度不变、hostapd 仍在跑；无 AP 时空口令仍 400。
- 环境边界：三档各 2 条 400 来自后台更新检查 `/api/v1/system/update/versions?channel=stable` 与 `/api/v1/system/update/check`（220 拉 GitHub API 被限流，页面顶部可见 `GitHub: API rate limit exceeded`），与访客 AP 无关，`26.7.0` 起已登记为环境噪声。
- 构建与部署：`release_220.sh` 门禁 15 项 PASS（章 `sha=de949f025, gates=15, time=2026-12-22T05:10:44Z`）；二进制 69,813,744 B、`sha256=a948818d9c87ecc170ca161caa86cae696332ab493b270de2018f7801e07334d`；前端未改，`web_index_sha256=391a4b52046325745ee5300f18229156a0204f39263ed1fe0ea090f6ef9a62fc`；`[prune]` 8932K→5000K、引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-de949f025-20261222-132646`；220 `/api/version` = `26.9.0 / git=de949f025 / started_at=1797917210`。

## 26.8.14 — 2026-12-22

### F2：Wi-Fi 访客 AP 向导（结构化字段 → hostapd + DHCP + nft 隔离）

- 缺口：`/api/v1/services/wifi` 只吃一段裸 hostapd 文本，前端 `WifiServiceEditModal.vue` 就是一个 textarea；roadmap F2 要求「不把 raw hostapd 文本当唯一入口」，用户不该自己拼 `interface=` / `hw_mode=` / `wpa_key_mgmt=`。
- 新增 `landscape-webserver/src/system/wifi_guest_ap.rs`：`GET /api/v1/system/wifi-guest-ap`、`POST …/preview`、`PUT`、`DELETE`。输入是 SSID / 口令 / 频段 / 信道 / 隔离 / 地址池 / 租期，服务端生成 hostapd 配置（`interface`、`driver=nl80211`、`hw_mode`、`channel`、`ieee80211n`、`wpa=2`、`wpa_passphrase`、`wpa_key_mgmt`、`rsn_pairwise`、`ap_isolate`）；`preview` 只回生成文本与 warnings，不落盘。
- 三层复用，不另起一套：hostapd 起停留给既有 WiFi 服务（`wifi_service.handle_service_config`）、地址池交给既有 DHCP 服务（`dhcp_v4_server_service`，含 `check_ip_range_conflict` 预检）、隔离用独立 nft 表 `ostium_wifi_guest`（不复用 F1 的 `ostium_guest`，避免任一侧重建时把对方规则删掉）。
- 隔离口径：`isolation=true` 同时落 `ap_isolate=1`（客户端之间）与 nft 双向 `iifname <ap> oifname br-lan` / 反向 `counter drop`。`iifname` 匹配意味着只拦「转发」，主机自身（管理面）仍可达访客；不需要靠 ping 超时猜，`counter` 直接给出被拦包数。
- 信道白名单只列非 DFS：2.4G 1–13，5G 36–116。DFS 信道要 CAC 静默期，选中会出现「保存成功但 AP 起不来」，干脆不给选；`channel` 留空按频段取默认（2.4G 6、5G 36）。
- 事务与回滚顺序：hostapd → 地址/链路 → DHCP → 落盘 + nft，任一步失败按逆序拆；换网卡时先拆旧 AP 再起新 AP，新配置失败会把旧配置写回，避免「两边都没有」。`DELETE` 幂等地拆干净：停 hostapd、清地址、删 DHCP 服务、删 nft 表、清空落盘文件。
- 接口登记：DHCP 的分区校验（`ZoneChecker`）只认接口配置库里的记录，内核里刚出现的无线网卡（hwsim 的 `wlan0`）直接建 DHCP 会回 `404 service.iface_not_found`。`apply` 在起 hostapd 之前先把该接口按内核信息登记并归到 LAN；原本在 WAN 分区的接口一律拒绝，不偷偷改分区；撤销时只把「自己登记过的」退回未分区，不动用户原本配好的接口。
- 二次保存：`apply` 是 upsert，库里已有同接口的 Wi-Fi / DHCP 配置时必须带上那条的 `update_at`——控制器的乐观锁按 `update_at` 判「别人改过」，每次拿 `0.0` 去写会回 `409 config.conflict`，等于向导只能保存一次、改不了隔离或地址池。
- 启动恢复：`bootstrap.rs` 在既有访客隔离重建之后追加 `apply_persisted_isolation()`（重启后 nft 表必然丢失），口令落盘 `wifi_guest_ap.json` 权限 `0600`，快照里的口令只回 `****`。
- 前端：新页 `/network/wifi-guest-ap`（侧栏「访客网络」之后）三步骤向导——SSID/口令 → 频段/信道/隔离 → 地址池 + hostapd 配置折叠预览；带当前 AP 卡（SSID/信道/隔离/网关/地址池/在线客户端信号与字节数）与拆除确认，沿用 F1 的 `pg-page` 骨架与既有 token，未引入新主色。
- 单测 12 条：默认地址池跳网关、频段默认信道、`ap_isolate` 落文本、nft 双向规则与 isolation 关断、phy/iw/station 解析、非法口令 / SSID 换行 / 越界信道拒绝。
- 边界（明示，不是遗留）：本轮到「起 AP + 发地址 + 与 LAN 隔离」为止，访客出网仍走既有 WAN/Flow 策略，向导不代建 NAT；需要访客直连外网时在 Flow 里给 `192.168.70.0/24` 建出口规则。
- 构建与部署：`release_220.sh` 门禁 15 项 PASS（章 `sha=141b42c71, gates=15`）；release 二进制 69,818,832 B / `sha256=d125c75fed0a3274…`、`web_index_sha256=091ae2b65c69c1d3…`，`[prune]` 8932K→5000K、引用缺失 0 / 孤儿 2，回滚点 `/root/.ostium/bak-deploy-141b42c71-20261222-113957`；220 `/api/version` = `26.8.14 / git=141b42c71`。
- 220 实机验收（`mac80211_hwsim radios=3`、`hostapd v2.10`、`nft 1.1.3`、`udhcpc`）：快照 3 个 radio 均 `supports_ap`、2G 1–14 / 5G 36–165；`preview` 文本符合预期；`PUT` 200 → `iw dev wlan0` 为 AP、`ssid Ostium-Guest`、`ch6`、`192.168.70.1/24`，nft `ostium_wifi_guest` 两条 `counter drop`；两个客户端 netns 关联成功（`signal -30 dBm`）并由 `udhcpc` 拿到 `.132` / `.133`；`isolation=true` 时 `wlan0→br-lan` 计数 3 包 252 B 被丢、访客 ping 假 LAN 主机 `192.168.5.10` 100% 丢、客户端互 ping 100% 丢、`ap_isolate=1`；`isolation=false` 时 nft 表消失、`ap_isolate=0`、客户端互 ping 3/3 通；恢复 `isolation=true` 后 `systemctl restart ostium`，nft 表由 `bootstrap` 重建、hostapd 与地址回来、快照 `isolation=True`；`DELETE` 200 清空 `wifi_guest_ap.json` 为 `{"ap":null}`、二次 `DELETE` 回 `404 guest_network.not_found`。环境边界：220 的 `iptables FORWARD` 是 docker 装的 `policy drop`，`isolation=false` 后访客到 LAN 主机仍不通，与 F2 的表无关，验收以「表不存在 + `ap_isolate=0` + 客户端互通」为差分证据。

## 26.8.13 — 2026-12-21

### 查询参数也走领域契约：`ApiQuery` 收口 52 处，并用静态判据挡住新增

- `26.8.12` 只修了 `Path`；同一缺陷类在查询参数上面积更大：带类型的 `Query<T>` 一旦反序列化失败（`?limit=abc`），axum 走默认 rejection，回纯文本 `Failed to deserialize query string: invalid digit found in string`，既泄框架措辞，也没有 `error_id`，客户端只能按字符串猜。全仓 `Query<…>` 共 52 处、分布在 23 个 handler 文件。
- 新增 `LandscapeApiError::QueryRejection` → `request.invalid_query` / 400，公开文案固定「请求查询参数格式不正确，请检查取值」，框架原文只进 `tracing::debug!`。
- 新增 `ApiQuery<T>` 提取器（`landscape-webserver/src/api.rs`，`FromRequestParts` 包装 `axum::extract::Query`），与 `ApiPath<T>` 同构；52 处 `Query<…>` 全量换成 `ApiQuery<…>`，同一批文件里新出现的带类型 `Path<…>` 一并收敛，并清掉迁移后不再使用的 axum `Query` / `Path` 导入。
- 单测 2 条：`bad_query_param_returns_domain_envelope`（`?limit=abc` 走 JSON 信封、`error_id=request.invalid_query`、正文不含 `deserialize`）、`good_query_param_still_reaches_handler`（`?limit=20` 仍 200，反证前一条测的是解析失败而不是路由失败）。
- 新增 `scripts/check_extractors.py` 静态判据：`Query<…>` 一律判红，带类型 `Path<…>` 判红，`Path<String>` 放行（字符串段不存在解析失败），`api.rs` 自身豁免；自带 `--self-test` 9 条断言（4 条违规判红 + 4 条合规放行 + 1 条真实文件读回），判据自己失效时先红。并入既有 `scripts` 门禁（`scripts_check` 追加 `extractor_check`），门禁项数仍是 15。
- 负向反证：往 `system/ports.rs` 注入裸 `Query<PortQuery>`，门禁判红并打印「共 1 处 文件:行」；还原后复绿。
- 15 项门禁全绿（`deps` / `check` / `clippy` / `clippy-matrix` / `fmt` / `test-core` / `test-apps` / `test-webserver` / `e2e` / `cformat` / `frontend` / `frontend-types` / `frontend-tests` / `scripts` / `docs`）。
- 构建侧：先在构建机上自行试用 `wsl --manage <distro> --set-sparse true` 省空间，导致 ext4 目录块校验失败、根分区反复 `emergency_ro`；回退稀疏后用 `e2fsck`（含备份超级块 `-b 32768`）修复目录块、inode 位图与块位图三轮才恢复可写，全程未动 Windows 侧仓库与 220。结论写进运维口径：**本机 vhdx 不再开稀疏**。
- 220 真机复验：`GET /api/v1/system/alerts?limit=abc` → `400 {"error_id":"request.invalid_query","message":"请求查询参数格式不正确，请检查取值","args":{}}`，正文不含 `deserialize`；`?limit=5` 仍 200 返回真实告警列表。

- 构建与部署：`release_220.sh` 门禁 15 项 PASS（章 `sha=644678810, gates=15`）；release 构建 24m43s，二进制 69,583,184 B / `sha256=9ce2e5825e17a91e…`、`web_index_sha256=aa1c03f7782407ff…`，`[prune]` 8912K→4980K、引用缺失 0 / 孤儿 0，回滚点 `/root/.ostium/bak-deploy-644678810-20261221-230809`；220 `/api/version` = `26.8.13 / git=644678810`。
- 220 真机复验（`verify_query_26813.py`）：`GET /api/v1/system/alerts?limit=abc` 与 `?unacked=notabool` 均 `400 {"error_id":"request.invalid_query","message":"请求查询参数格式不正确，请检查取值"}`、正文不含 `deserialize`；`?limit=5` 仍 200 返回真实统计；回归两条 `26.8.12` 契约：`POST /interfaces/NoSuchIface0/boot/false` → 404 `iface.not_found`、`POST /interfaces/br-lan/boot/True` → 400 `request.invalid_path`。

## 26.8.12 — 2026-12-21

### 命令类接口不再把「没做」报成成功：未知对象回 404，路径参数错误回领域码

- 26.8.11 真机验证顺带暴露两条契约缺陷：`POST /api/v1/interfaces/{iface}/boot/{status}` 对不存在的接口回 `200 {"data":null}`（`change_dev_boot_status` 查不到配置也查不到设备时直接 `return;`）；`/boot/True` 回纯文本 `400 Invalid URL: Cannot parse value at index 1 with value "True" to a bool`，框架措辞直出给客户端。前者让界面提示成功但值不变，后者把解析器内部错误当产品文案。
- 新增 `landscape_common::config_service::iface::IfaceError`（`iface.not_found` / 404），`IfaceManagerService::ensure_iface_exists` 统一判存在：配置库与内核都不认这个接口才报错。`change_dev_status`、`change_dev_boot_status` 改为返回 `Result`，路由层 `?` 透出；`change_dev_boot_status` 里原来那个 `return;` 换成兜底 `Err`（判存在之后接口被删也不装作成功）。
- 判据边界写清：只有「命令」（改状态、置开关、加成员）在对象不存在时回 4xx；**删除/清理保持幂等 200**（`delete_vlan` 对不存在对象返回 Ok 不变，重试友好）。
- 新增 `ApiPath<T>` 提取器（`landscape-webserver/src/api.rs`）：`Path` 解析失败转成 `LandscapeApiError::PathRejection`，错误码 `request.invalid_path` / 400，公开文案固定为「请求路径参数格式不正确，请检查取值」，框架原文只进 `tracing::debug!`。用在三个带类型路径段的接口（`/status/{bool}`、`/boot/{bool}`、`/wifi_mode/{WifiMode}`）。
- 单测 3 条：`missing_iface_on_write_is_404_not_silent_success`（id/状态/args/文案）、`bad_path_param_returns_domain_envelope`（`/boot/True` 走 JSON 信封且不含 `Cannot parse`）、`good_path_param_still_reaches_handler`（`/boot/true` 仍 200，反证上一条测的是解析失败而非路由失败）。
- 220 真机复验：`NoSuchIface0/boot/false` → `404 {"error_id":"iface.not_found",...}`，`br-lan/boot/True` → `400 {"error_id":"request.invalid_path",...}`，`br-lan/boot/true` 与 VLAN 增删仍 200 `{"data":null}`，接口集合与默认路由无变化。复验脚本 `docs/design/audit-2026-12-21-vlan-boot-api/verify-failure-paths.sh`。
- 构建与部署：`release_220.sh` 返回 0，二进制 69,573,616 B / `sha256=60595ec0c571d042…`、`web_index_sha256=481fe13ae6860776…`，`[prune]` 8912K→4980K、引用缺失 0 / 孤儿 0，回滚点 `/root/.ostium/bak-deploy-0ba6c411d-20261221-201559`；15 项门禁全绿；tag `v26.8.12`。

## 26.8.11 — 2026-12-21

### 接口信封解包进「scripts」门禁：靠人记住改成判据拦住

- 26.8.6（`list_apps.resource`）与 26.8.10（Flow 审计 `dangling`）是同一类缺陷：接口层直接 `return xxxAxios.get(...)`，调用方拿到的是后端 `{ code, message, data }` 信封本身，业务字段恒 `undefined`，界面分支静默永不渲染；单测喂已解包对象、页面又不报错，两层掩护把缺陷留住。这类问题不该靠人记。
- 新增 `scripts/check_envelope.py`：扫 `landscape-webui/src/api/**`（跳过 `*.test.ts` / `*.spec.ts` / `*.d.ts`），先识别 axios 实例（`axios.create(...)` / `applyInterceptors(...)` 赋值，外加字面 `axios`），再把 `return <实例>.<method>(...)` 与 `=> <实例>.<method>(...)` 判红。判据允许 `unwrap_body(...)`、`resp.data`、`body?.data ?? body` 等显式解包，退出码 0/1 并逐条打印 `文件:行`。
- 确属裸体响应的文件用文件头声明 `// envelope: bare` 豁免，声明里必须写后端证据；检查器只认文件头 12 行内的声明，避免「多加一行注释就绕过检查」。脚本自带 `--self-test`（7 项：直返判红、箭头直返判红、`unwrap_body` 放行、`resp.data` 放行、注释不算、bare 标记识别、bare 标记只在文件头生效），判据自己失效时会先红。
- 按声明如实归类：`api/apps.ts`（32 处直返）与 `api/prefs.ts`（3 处）对应后端 `apps/{mod,connection,runtime}.rs` 与 `prefs.rs`，实测全部 `Json(...)` 直返裸体，加声明并写明证据；`api/network.ts` 的 VLAN 增删与 boot 开关走 `LandscapeApiResp::success`，改为 `unwrap_body(await ...)`（三处调用点均 `await` 后丢弃返回值，行为不变）。
- 新增 `landscape-webui/src/lib/http/body.ts`：`unwrap_body<T>()` 成为唯一解包器，信封取 `data`、裸体恒等；`lib/flow/audit.ts` 的 `unwrap_audit` 改为委托它，26.8.10 的 3 条单测语义不变（全仓 151 条前端单测通过）。
- 并入既有 `scripts` 门禁（`scripts_check()` 追加 `envelope_check`），门禁项数仍是 15 项；`shellcheck` 或 `python3` 缺失时显式 SKIP，不静默当绿。
- 负向反证：往 `api/` 塞一份 `return ax.get("/probe")` 的文件，门禁判红、退出码 1，删掉后复绿（65 个接口文件、2 个 bare 声明）。
- 本轮门禁 `scripts` / `frontend` / `frontend-types` / `frontend-tests` 全绿；全量 15 项逐组通过（e2e `TOTAL: PASS=108 FAIL=0`，前端单测 151→155 条）。
- 部署 `26.8.11 / git=986625e01`：二进制 69,563,408 B、`sha256=70e4c0d5f2a3fcaa…`，`web_index_sha256=b36d88292776460d…`（前端产物与签名修正前逐字节一致），`[prune]` 8912K → 4980K、引用缺失 0 / 孤儿 0，回滚点 `bak-deploy-986625e01-20261221-131721`，备份保留 2 份。
- 提交 `986625e01`、tag `v26.8.11` 已推送，远端 `main` 与 `/api/version` 的 `git` 字段一致。

## 26.8.10 — 2026-12-21

### Flow 悬空黄条：解包接口信封，从死代码变成真能显示

- 220 的 `/api/v1/flow/rules/audit` 回 `{ "data": { flows, unchecked_targets, dangling } }`，而 `get_flow_audit()` 直接返回响应体、`Flow.vue` 读的是 `audit.value.dangling`，于是恒为 `undefined`——26.8.7 交付的悬空黄条在真机上从未渲染过。后端单测喂的是解包后的对象、真机 `dangling` 又恰好为空，两层都遮住了它。
- 抽出 `lib/flow/audit.ts`：类型与 `unwrap_audit(body)` 独立成不依赖 axios/router 的模块，兼容 `{ data }` 信封与裸体；`api/flow/audit.ts` 只保留请求与解包。补 3 条单测（信封、裸体、空响应）。
- 新增 `docs/design/audit-2026-12-21-wiring-entry-egress/verify-dangling.mjs`：浏览器层拦截审计接口喂两条夹具（`iface_absent`、`unknown_link`，另 1 条 Netns），全程只发 GET，不改 220 的 Flow / WAN link。三档黄条高度 40 / 62 / 146、横向溢出 0、无 console error 与 4xx/5xx；杠掉拦截后重载，黄条消失。
- 15 项门禁全绿；部署 `26.8.10`，二进制 69,563,952 B、`sha256=7902fd8b387c66a6…`、`git=6bfd5765`、`web_index_sha256=16b55f2518777350…`（prune 2 个 scalar 历史残留，引用缺失 0 / 孤儿 0），回滚点 `/root/.ostium/bak-deploy-6bfd5765-20261221-111254`。

## 26.8.9 — 2026-12-21

### TUN 开关只留一个读法

- 新增 `apps::tun_flag(id) -> Option<bool>`：读 `apps/<kind>/profile.json` 的 `tun_enabled`，读不到返回 `None`（「读不到」与「明确关着」分开）。全仓读 TUN 开关只此一处：`tun_enabled(id)`（启动注册 mihomo TUN 链路、`get_app_tun_link` 可用性）、接线出口的 `disabled` 判定、`tun_link::tun_enabled_on_disk()`（TUN 网卡守卫）全部改为调用它。
- 行为不变（三处调用点本来都只对 mihomo 生效），只是去掉「只认 mihomo」与「再读一遍 profile」两份实现，避免同一事实两处走样。220 实测 `/api/v1/apps/*/connection` 输出与 `26.8.8` 一致：mihomo `tun_enabled=true`、sing-box `disabled`。
- 15 项门禁全绿；部署 `26.8.9`，二进制 69,571,760 B、`sha256=60e9935f2d2eb9ee…`，`git=f2fe2b4a6`，`web_index_sha256` 未变（本轮无前端改动），静态引用缺失 0 / 孤儿 0，回滚点 `/root/.ostium/bak-deploy-f2fe2b4a6-20261221-084435`。

## 26.8.8 — 2026-12-21

### 接线出口区分「TUN 关闭」与「网卡丢失」

- `GET /api/v1/apps/{kind}/connection` 的出口新增 `tun_enabled`：读 `apps/<kind>/profile.json` 的 TUN 开关，读不到给 `null`，不猜。应用明确关着 TUN 且网卡不存在时，出口态置 `disabled`（不是 `missing`），文案为「应用未开启 TUN」且不标黄——TUN 没开时网卡本来就不该存在。
- 前端 `EgressState` 增 `disabled`，`egressState()` 先判 `tun_enabled === false`；`wiringWarns()` 不把 `disabled` 计入告警（应用关 TUN 是设计，Flow 层风险由悬空出口审计覆盖）。补 2 条单测。
- 220 实测：sing-box 出口由「`singbox-tun · 网卡不在`（标黄）」改为「`singbox-tun · 应用未开启 TUN`（不标黄）」，标黄事实行 3 → 2（Tailscale / ZeroTier 入口「全部网卡」仍标黄）；三档 `page_overflow_px=0`、无 console error、无 4xx/5xx。
- 构建注入 `LANDSCAPE_GIT_SHA`，`/api/version` 由 `git=unknown` 修正为 `git=99d171be3`。
- 15 项门禁全绿；部署 `26.8.8`，二进制 69,567,184 B、`sha256=7b069d267538b580…`、`web_index_sha256=0954952716337120…`，静态引用缺失 0 / 孤儿 0（prune 2 个 scalar 历史残留），回滚点 `/root/.ostium/bak-deploy-99d171be3-20261221-080856`。

## 26.8.7 — 2026-12-21

### 应用接线拆入口 / 出口，Flow 加悬空出口只读审计

- 新增 `GET /api/v1/apps/{kind}/connection`：入口取 `ss -H -lntup` 的真实监听（进程名按 15 字节 `comm` 截断匹配 mihomo / sing-box / tailscaled / zerotier-one，支持 `a / b` 多属主，绑定面分 loopback / all / ip），出口取 `app_wiring.transparent_egress` 指向的网卡并读 `/sys/class/net/<iface>` 的存在性、`operstate`、`carrier`；网卡不存在是 `missing`，不猜成「未接线」，读不到接线库是 `wiring_store_unavailable` 而不是空。
- 应用卡接线行拆成「入口 / 出口」两行：入口按端口归并（同口 tcp+udp 只写一次，多网卡同口合成一条，超 3 个端口写「等 N 个端口」），出口写明网卡与状态；只有「全部网卡监听 / 网卡不在 / 载波断」标黄，入口与出口各自判定，不互相连带。
- 新增 `GET /api/v1/flow/rules/audit`：只读审计存量 Flow 的出口目标，`unknown_link`（`link_id` 不在 `wan_links`）与 `iface_absent`（link 在但网卡不存在）在 Flow 页以黄条列出；Netns 目标只计入 `unchecked_targets`，不假装核对过。不自动清理、不写库。
- 提交前钩子的解释器探测跨平台化：`python3 → python → py -3` 依次真跑 `-c 'import sys'`，全无时明写「本次未执行」，不再把商店占位 exe 当可用解释器。
- 220 三档验收（1440/760/390）：`page_overflow_px=0`、无 console error、无 4xx/5xx；mihomo 入口 `1053 tcp+udp、7891 tcp+udp、9095 tcp · 仅本机`、出口 `mihomo-tun · 接线在用`；sing-box 出口 `singbox-tun · 网卡不在` 标黄（真缺陷）；Tailscale / ZeroTier 因「全部网卡」标黄；审计 `dangling=[]`，黄条未被数据触发。证据 `docs/design/audit-2026-12-21-wiring-entry-egress/`。
- 15 项门禁全绿（章 `sha=7a695ac78, gates=15`）；部署 `26.8.7`，二进制 `sha256=15d902d58614de56…`、`web_index_sha256=3899fa7d3f06849f…`，回滚点 `/root/.ostium/bak-deploy-7a695ac78-20261221-043432`。本次 `/api/version` 的 `git=unknown`：在构建副本里直接跑 cargo，未注入 `LANDSCAPE_GIT_SHA`，仅以 sha256 锚定身份。

## 26.8.6 — 2026-12-21

### 应用管理页补能力摘要、资源占用与接线概览

- `GET /api/v1/apps` 每条应用新增 `resource`：运行中时执行 `systemctl show <unit> -p MemoryCurrent -p CPUUsageNSec -p ActiveEnterTimestampMonotonic`，用 `/proc/uptime` 减激活时刻得到运行时长；`[not set]` 与 `MemoryCurrent` 的无上限值按未知处理，缺就读不到，不补 0。`list_apps` 手拼 JSON 时必须透传该字段（首轮漏传，前端一直拿到 `null`）。
- 应用卡新增四段信息：摘要（kind 级 i18n，缺 key 回退后端原文）、能力标签（代理 / TUN / 订阅导入 / 运行观测 / 组网）、运行事实（内存 · CPU · 运行时长，未运行显示「未运行」）、接线概览（分流 / 目的 IP / 静态 NAT 引用数，取 `GET /api/v1/apps/{kind}/impact`，失败显示 `—` 而不是 0）。
- 新增 `lib/apps/format.ts`（1024 进制字节、ns→秒/时、秒→分/时/天）与 3 条单测；卡片栅格断点从 `1100:2` 改为 `720:2`，760 宽也保持两列。
- 三档实机验收：1440/760/390 页面横向溢出 0、卡片内部滚动溢出 0，四张卡摘要 / 标签 / 资源 / 接线全部渲染，资源行显示真实内存与 CPU 占用。
- 15 项门禁全绿（章 `sha=1a68ad7de, gates=15`）；官方 `release_220.sh` 产物 69,493,008 B、`sha256=d9526d95c4dc970d669236970e08559ad2fd61a0e0f4d7d5bd4e8d070ee60256`，部署 `26.8.6 / git=1a68ad7de`，回滚点 `/root/.ostium/bak-deploy-1a68ad7de-20261221-020843`。证据 `docs/design/audit-2026-12-20-apps-density/`。
- 构建侧同时收口：`ostium-build` 的 vhdx 原是固定盘（按 1 TB 虚拟容量预占 251 GB，写满宿主 E 盘并让门禁以 `Read-only file system` 假失败），已导出重建成动态盘（9.6 GB 起）；`release_220.sh` 增加构建盘剩余空间预检与 `CLANG=/usr/bin/clang-19` 兜底，新增 `scripts/wsl_disk_guard.ps1` 体检 / 回收。

## 26.8.5 — 2026-12-20

### Flow 出口 UI 与错误提示收口

- `/flow` 新建 Flow 的「WAN 网卡」下拉不再追加 `mihomo TUN`，只列 `GET /api/v1/services/wan-links` 的持久化链路；`APP_TUN_LINK_LABEL` 与 `link_label` 保留，用于默认 Flow 展示与列表识别。
- `flow_rule.unknown_link_target` 补中英文 i18n；中文为「所选出口链路未配置为 WAN 链路，请重新选择已配置的 WAN 链路」，不再把后端英文原文和 36 位 link id 直接暴露给用户。
- 新增 `flow_error.test.ts`；三档 1440/760/390 实机验收：注入假 TUN 后保存 400、中文提示、弹窗不关、规则数 0→0；重载后下拉仅 `ens18`，页面横向溢出 0。
- 15 项门禁全绿（章 `sha=a9a7a7860, gates=15`）；官方 `release_220.sh` 产物 69,487,632 B、`sha256=37a4529a2e0724241daea09978b85e1669e37cb9c3a51f8de068b8acb1e0d8db`，部署 `26.8.5 / git=a9a7a7860`，回滚点 `/root/.ostium/bak-deploy-a9a7a7860-20261220-224213`。证据 `docs/design/audit-2026-12-20-flow-target-ui/`。

## 26.8.4 — 2026-12-20

### Flow 悬空 target 保存校验

- `POST /api/v1/flow/rules` 在写库前读取 `wan_link_service.list()`，逐条校验 `FlowTarget::Interface` 的 `link_id` 必须是 `wan_links` 中已配置的链路；未知 link 返回 400 / `flow_rule.unknown_link_target`，`FlowTarget::Netns` 不参与校验。
- 修掉 D1 挂账：给 Flow 填默认 Flow 的 `mihomo-tun` link 后，匹配流量解析不到 WAN 槽、连管理面一起打挂；现在保存阶段即拒绝。存量悬空 Flow 不会被自动改写，仍需用户自行改指向或删除。
- 单测 3 条（合法 WAN link、未知 link、Netns）；15 项门禁全绿（章 `sha=c98a4dde7, gates=15`）。官方 `release_220.sh` 产物 69,486,992 B、`sha256=060751c940c5530842552e4172b9b1a789cb175aad7c4ae2c3d16460242de339`，部署 `26.8.4 / git=c98a4dde7`，回滚点 `/root/.ostium/bak-deploy-c98a4dde7-20261220-212442`。
- 220 验收：`6d3f0e2a-…`（mihomo-tun）400；`26f5f2f0-…`（ens18）200，分配 `flow_id=1`；删除后规则计数 0，默认 Flow target 未变，服务 `active`、`/ui/` 200。证据 `docs/design/audit-2026-12-20-flow-target/`。

## 26.8.3 — 2026-12-20

### 默认 TUN 出口的 LAN 回程放行

- `landscape-core/src/route/wan.rs` 在 `refresh_default_router()` 与 30 秒复核循环中幂等维护 `iptables -i <active app TUN> -o <IPv4 LAN> -j ACCEPT`，退出默认 TUN 时删除；`get_ipv4_lan_iface_names()` 提供 LAN 接口集合。
- Docker 接口（`docker0`/`docker_gwbridge`/`veth*`/`br-`+12 hex）只生成 `enable=false`，清旧规则但不新增放行；4 条单测覆盖 active TUN、未知 TUN、无 LAN、Docker 过滤。
- 修掉 C1 `traffic_24h` 恒空：220 默认 LAN 出口为 `mihomo-tun` 时，TUN→LAN 回程被 Docker 遗留 `FORWARD policy DROP` 丢弃；放行后真实 LAN 设备 TCP 10/10，`traffic_24h=13786/8004 B、81/104 包、20 次连接`，重启后规则重建。
- 官方 `release_220.sh` 产物 69,475,600 B、`sha256=fb89c9f849804163f82cc58eddd045c6eedecb08e2b76cd33d8aca02afdc8100`，部署 `26.8.3 / git=503a9c69a`，回滚点 `/root/.ostium/bak-deploy-503a9c69a-20261220-194441`。证据 `docs/design/audit-2026-12-20-c1-24h/`。

## 26.8.2 — 2026-12-20

### WAN 故障转移 G2：阈值、回切迟滞、会话粘性

- 新增 `landscape-webserver/src/system/wan_failover.rs` 与 `GET/PUT /api/v1/system/wan-failover`、`POST /api/v1/system/wan-failover/probe`、`POST /api/v1/system/wan-failover/failback`：按 WAN link 建立主/备出口，失败阈值、恢复阈值、回切保持、会话粘性窗口、最大丢包、最大 RTT、探测周期与探测地址全部可配；状态机 `disabled/normal/degraded/failover/waiting_primary/waiting_idle/both_down/error`，每次判定写事件（最多 200 条，接口返回最近 50）。
- `landscape-core` 的 `IpRouteService` 增加 `wan_default_selection`，由策略显式选择默认出口，不再只靠链路 `default_router`；`route/wan.rs` 增 `default_route_for`、`selected_candidates`、`set/get_wan_default_selection`、`reconcile_kernel_default_ipv4` 与同步循环，切换后重算内核默认路由。
- 探测串行执行，非当前出口不能直接用 `ping -I`，改为从 `get_ipv4_wan_route(&RouteOwner::Link(id))` 取网关，探测前加 `probe_host/32 via gateway dev iface`，探测后删除；`ping_host` 复用 `wan_quality` 的解析；100% 丢包是真实失败样本，不补 0。`max_rtt_ms=0` 表示关闭延迟判失败。
- 会话粘性逐行读 `/proc/net/nf_conntrack`：只排除 `TIME_WAIT/CLOSE_WAIT/CLOSE/LAST_ACK`，目的地址在 LAN 网段不计，源地址不限 LAN；会话计数不再按行首前缀去重，避免把多条连接压成 1 条。回切前要求主链路连续恢复、且粘性窗口内无活动会话，否则进 `waiting_idle`。
- 前端新增 `systemWanFailover.ts`、`WanFailover.vue`、中英 `wan_failover` i18n 与 `/network/wan-failover` 路由：状态条、策略卡、链路卡、事件表；事件表 1440 用表格、≤900 换移动列表，`wf-table min-width:720px`。G2 无定稿设计稿，按现有控件自检并在 `ui-control-baseline.md` 登记 `pending-baseline`，不宣称与设计稿对齐。
- 220 单链路验收（`g2-single-accept.py`）：缺主链路、主备重复、非法探测地址均 400；主链路单策略 PUT 200、`state=normal`、active=`ens18`、默认路由保持 `via 10.0.0.1 dev ens18`；用 `iptables OUTPUT -o ens18 -p icmp --icmp-type echo-request -d 1.1.1.1 -j DROP` 注入失败，约 10 秒进 `degraded`（原因“主链路连续失败 1 轮，无健康备线”），撤规则约 6 秒回 `normal`；事件新增 `degraded / no_standby`。证据 `docs/design/audit-2026-12-20-g2/g2-single/`。
- 受控备线实验与限制：220 只有 `ens18` 一条真实 WAN。在 220 内试 `macvlan` 地址网关 ARP 不通；`ipvlan L2` 网关可通但与父网卡共用 MAC，注册为 WAN link 后主备探测都 100% 丢包、`.220` 断，随即清理并恢复。改 PVE 给 `ens19` 接同 L2 属明确禁写，已全部还原。因此本轮没有真实 `failover` 切换、没有 `waiting_primary/waiting_idle`、没有 `failback` 迟滞，也没有会话不重置的实机证据；这些标阻塞，不能写成 G2 已验收。
- 三档 1440/760/390 页面截图 12 张与几何数据 `docs/design/audit-2026-12-20-g2/{g2-*-{top,policy,links,events}.png,g2-metrics.json}`：页面 1152/728/358，滚动容器与页面同宽、无横向溢出；策略卡 1152×510 / 728×1100 / 358×1118，状态条 80/142/142，输入 32、开关 40；事件表 1440 宽 1110、表头 36 / 行 40，760/390 用移动列表；三档 `consoleErrors=0`。已知内部溢出仅 `n-switch` 橡皮筋 40/50、`n-base-loading` 13/15 与 `wf-cell-detail` 省略号 491/580。
- 发布后补前端：部署二进制已换新，但 220 静态包仍是 G1，`/network/wan-failover` 404、`web=79271682…`；用 `web_hotswap.sh` 换入 G2 dist 后为 `index-p3vYzJoA.js` / `index-x6_OVoBi.css`，引用缺失 0 / 孤儿 0，`started_at` 不变，`web_index_sha256=26bd393e…`。
- 阈值口径：单链路验收用 `failure=1 / recovery=1 / max_loss=40`，公网 `1.1.1.1` 偶发 50% 丢包时每 1–2 分钟重复写 `degraded / no_standby`；这是“单轮失败即降级 + 无备线”的真实结果。截图后恢复默认 `failure=3 / recovery=3 / max_loss=20` 并关闭总开关；无备线时开启只会产生降级事件、不会切换。
- 版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` 到 `26.8.2`。收口：提交 `bc911ab5`；15 项门禁全绿（章 `sha=bc911ab5b, gates=15, time=2026-12-20T05:51:32Z`）；官方 `release_220.sh` 产物 69,417,776 B、`sha256=5ca482e7a521e5e969af5cb481413aa150705014fef16ce7638709d3872fd430`；部署脚本重启后探测超时并以退出码 1 结束，但服务实际已换新，`/api/version` = `26.8.2 / git=bc911ab5b / web_index_sha256=79271682edd0b8d2d7d5a6b4c77d86ccc3243ada292fc1f2524737f858fbf557`，回滚点 `/root/.ostium/bak-deploy-bc911ab5b-20261220-140745`；如实记为“脚本失败、服务已换新”，不写成成功部署。

## 26.8.1 — 2026-12-20

### WAN 质量主动探测 G1：延迟 / 丢包 / 抖动与按目标历史

- 新增 `landscape-webserver/src/system/wan_quality.rs`、`GET /api/v1/system/wan-quality`、`PUT /api/v1/system/wan-quality`、`POST /api/v1/system/wan-quality/probe`：`GET` 返回总开关、间隔、最近更新时间、目标视图与 `probe_available`；`PUT` 保存后异步触发一次探测；`POST` 同步探测一轮再返回快照。
- 探测只执行系统 `ping`（`env LC_ALL=C ping -c 4 -i 0.2 -W 1 [-I iface] host`），解析每包 `time=`、`packets transmitted/received`、`packet loss` 与 `rtt min/avg/max/mdev`；抖动按相邻 RTT 平均绝对差计算。`ping` 不存在、不可执行或输出不可解析时只记 `last_error`，不生成样本、不补 0。
- 100% 丢包记真实样本 `loss_pct=100`、RTT 与抖动全 `null`；部分丢包按真实收发计数。默认目标由 `/proc/net/route` metric 最小的 IPv4 默认路由生成「默认网关」与「公网 1.1.1.1」，同绑该 WAN 接口；无默认路由不造目标。
- 配置落 `LAND_HOME_PATH/wan_quality.json`，历史落 `wan_quality_history.json`（目录 `0700`、文件 `0600`、原子替换）；每目标最多 720 样本，API 返回最近 120；同一 `id` 改地址或接口时清空旧样本。目标上限 8、间隔 5–300 秒，`id`/`host`/接口名做字符与存在性校验；后台启动即探一次，关闭时只休眠。
- 新增 `systemWanQuality.ts`、`WanQuality.vue`、中英 `wan_quality` i18n 与 `/network/wan-quality` 路由（侧栏「网络」组，访客网络之后）：页头刷新 / 立即探测、状态条、探测配置卡、目标结果卡（延迟/丢包/抖动、40 样本条、最近错误）、按目标切换的历史表；状态只用正常 / 有丢包 / 不可达 / 已停用 / 待探测，缺失值显示 `—`。
- 220 实测：默认网关 `10.0.0.1/ens18` 0% 丢包、avg 0.47 ms、jitter 0.13；公网 `1.1.1.1/ens18` 0% 丢包、avg 198.75 ms、jitter 24.0；临时 `dead-probe` `192.168.5.250/br-lan` 得到 `sent=4 / received=0 / loss=100% / RTT 全 null`，未伪造成 0；非法接口 `no_such_iface0` 返回 400 `wan_quality.invalid`。页面实点删除验收目标并保存后回到 2 目标、两卡「正常」。首次部署暴露启动时默认路由未就绪导致默认目标为空，新增 `ensure_default_targets()` 在 GET、探测轮与后台循环入口补种，用户保存空配置后不再补。
- 三档与空态证据：`docs/design/audit-2026-12-20-g1/{g1-clean-*,g1-mixed-*,g1-empty-*,g1-ui-delete-after-1440}.png` 与 `*-metrics.json`。1440/760/390 页面 1152/728/358，无页面横向溢出；按钮与目标输入 32px，历史表头 36 / 行 40；390 移动历史 13 条、每行「发送/接收/丢包/抖动 + 平均/最小/最大」；空态卡 358/1152、126 高，均无横向溢出。修复前 390 目标行无可见字段标签、历史表 `620px` 在 `316px` 容器内横滚，已改为标签常显 + 移动列表 + 窄屏总开关固定 40px。
- 版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` 到 `26.8.1`。验收口径见 `AGENTS.md` §11「WAN 质量主动探测」。
- 收口：提交 `63d38d68e`；15 项门禁全绿（章 `sha=63d38d68e`、`2026-12-20T04:07:36Z`）；官方 `release_220.sh` 构建部署，二进制 69,138,992 B、`sha256=f71597442dfce3a41a2a2ce67c9031054b487383f4559310995bdbf5d4021746`；220 `/api/version` = `26.8.1 / git=63d38d68e / web_index_sha256=79271682edd0b8d2d7d5a6b4c77d86ccc3243ada292fc1f2524737f858fbf557 / started_at=1797740543`，前端 `index-C4c3rbdQ.js` 4,221,579 B / `index-CUPzR8kB.css` 395,328 B，静态引用缺失 0 / 孤儿 0，回滚点 `/root/.ostium/bak-deploy-63d38d68e-20261220-122219`；`v26.8.1` annotated tag 指向收口提交。限制：失败样本为「目标不可达」，未真实切断外网；failover 阈值、回退迟滞与会话粘性留 G2。

## 26.7.1 — 2026-12-20

### 访客 / IoT 网络向导 F1：VLAN + DHCP + 防火墙隔离

- 新增 `landscape-webserver/src/system/guest_network.rs` 与 `/api/v1/system/guest-networks`：`GET` 清单（`networks / firewall_available / lan_bridge`）、`POST` 创建（返回单个网络）、`DELETE /{id}` 删除（返回剩余数组）。VLAN 复用 `IfaceManagerService::create_vlan`，DHCP 复用 `DHCPv4ServerManagerService`，新模块只做校验、编排、回滚与隔离。
- 创建事务固定「建 VLAN → 拉起接口 → 建 DHCP → 写清单 → 应用 nft」，任一步失败按相反顺序回滚；`create_vlan` 只建 link 不拉起，必须显式 `change_dev_status(iface, true)`，否则 DHCP 会出现 socket 已监听、ARP 全失败的假运行态。删除时先停并删 DHCP，再删 VLAN，最后移除清单并重算 nft；VLAN 的 link 因父接口移除或人工删除而消失时，删除按幂等处理，仍会清掉 iface 配置条目与清单，不再卡住清理。清单为空时同步删除 `guest_networks.nft`。
- nft 表 `inet ostium_guest`，forward hook priority `-10`、policy accept，阻断 `guestN ↔ br-lan` 与同一父接口下不同访客 VLAN 互访；启动时从 `LAND_HOME_PATH/guest_networks.json` 重建规则。子接口固定 `guest<VLAN ID>`，VLAN 1–4094、掩码 1–30、父接口不能直接填 `br-lan`；默认地址池由网关后一地址算到广播前一地址。
- 前端新增 `systemGuestNetwork.ts`、`GuestNetwork.vue`、中英 `guest_network` i18n 与 `/network/guest-networks` 路由：状态条、卡片列表、空态、三步向导（命名与 VLAN → 地址与租期 → 确认）；确认页显示实际地址池（按后端同一规则预览）、立即阻断提示与事务回滚说明；删除二次确认并写明不可恢复。窄屏修正：390 向导底栏「取消左 / 下一步右」，空态标题在说明上方，单卡 1440 上限 620px、地址池整行不拆 IP。
- 220 实测：`guest100@ens19 UP`、`192.168.60.1/24`、DHCP 监听 `0.0.0.0%guest100:67`、nft 两条双向 drop；删除后 `guest100`、nft 表、`guest_networks.nft` 与地址池全部清空。Playwright E2E「创建 → 有卡态 → 删除 → 空态」全部通过，`createOk=true`、`deleteOk=true`、`bodyHasEmpty=true`，1440/760/390 均 `pageOverflow=false`。
- 隔离验收：veth + 两个 netns 模拟访客与 LAN 主机（`192.168.5.50`）。保留 `ostium_guest` 时，网关可达、guest↔LAN 双向 100% 丢包；在 `iptables` 加显式 ACCEPT 后仍被 priority `-10` 的 nft 丢弃；删掉 nft 表后双向 0% 丢包；`nft -f guest_networks.nft` 恢复后再次双向 100% 丢包。由此证明阻断由 F1 规则生效，而非 220 基线 `FORWARD policy drop`。仍非真实物理访客主机；隔离只覆盖 IPv4 与单一 `br-lan`；F2 Wi-Fi 访客 AP 因 220 无无线网卡、`iw`/`hostapd` 未装继续阻塞。
- 证据：`docs/design/audit-2026-12-20-f1/{f1-empty-1440,f1-wizard-1-1440,f1-wizard-2-1440,f1-wizard-3-1440,f1-active-1440,f1-active-760,f1-active-390,f1-wizard-390,f1-delete-dialog-1440,f1-empty-after-1440}.png` 与 `f1-browser-results.json`。版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` 到 `26.7.1`。
- 收口：全量门禁 15 项全绿（`sha=b6ab95c57`）；release 二进制 68,926,064 B、`sha256=4d87e2cac7ea54a9532baa754c9f2a19e6a45e35baab4aae761e5a2e1db3f090`；220 `/api/version` = `26.7.1 / git=b6ab95c57 / web_index_sha256=8e521c0e233377c52d8435de165a41318aa126443d48ebd6d48571d9a385d122 / started_at=1797727366`，前端 `index-CGtELReT.js` / `index-Dj7eyYL-.css`，静态引用缺失 0 / 孤儿 0，回滚点 `/root/.ostium/bak-deploy-b6ab95c57-20261220-084242`；`v26.7.1` annotated tag 指向收口提交。

## 26.7.0 — 2026-12-20

### 物理链路诊断 E3：26.7.0 大轮收口（E3.1 真实插拔保留阻塞）

- 版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` 到 `26.7.0`，提交 `c01e05b2`。全量门禁 15 项全绿，门禁章 `sha=c01e05b20`、`2026-12-19T19:12:23Z`；release 构建成功，二进制 68,773,424 B、`sha256=72a20f66…`。
- 220 部署 `/api/version` = `26.7.0 / git=c01e05b20 / web_index_sha256=6da815ab8b5e5aab93b2ff3ae9c8527683cc352d92c647d45b3e8400a7ffc4b4 / started_at=1797709851`；前端 `index-CEyl3Y56.js` 4,180,063 B；静态引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-c01e05b20-20261220-034024`。
- E3.0 保留：220 安装 `ethtool 6.14.2-1` 后 API `ethtool.available=true`；但两块网卡均为 Red Hat Virtio（`lspci` 06:12.0/06:13.0），`ethtool` 仍报 `Speed: Unknown!`、`Duplex: Unknown! (255)`、`Auto-negotiation: off`，`-S` 无 CRC；API 保持 `speed_mbps=null / duplex=null / crc_errors=null`，UI 显示 `—` 是正确降级。
- E3.1 真实网线插拔保留阻塞：220 无可拔插物理口，不能用 admin down 或 virtio 冒充；`PROGRESS` 仍标「阻塞」，需物理网卡直通、宿主机拔上行线或换硬件后再验。
- E3.2 三档回归截图 18 张（normal `ens18`、历史 `br-lan` 4 条观察事件、异常 `ens19`），各覆盖 1440/760/390；三档页面宽度与视口一致，无页面横向滚动；异常为 admin down 造功能态，明确不是物理插拔；详情 1440 展示载波/速率/双工/CRC/错误/丢包/载波变化，760/390 在抽屉内可见同一区块。
- 最终清理：`ens19` 已恢复 up，测试历史 `history.json` 已清空事件并重启，220 最终 `history=0`、`ethtool=6.14.2`、`available=true`；控制台 `pageerror=0`，链路请求正常，自签 220 每档 1 条 SSL 提示，另有后台更新检查 400（与链路无关，已记入证据）。
- 证据：`docs/design/audit-2026-12-20-e3/{evidence.json,snapshot-26.7.0-down.json,snapshot-26.7.0-final.json,lspci-virtio.txt}` 与 18 张截图。`v26.7.0` annotated tag 指向 `c01e05b2`，`main` 与 tag 一并推送。

## 26.6.2 — 2026-12-20

### 物理链路诊断 E2：拓扑节点、接口列表与详情的链路状态（26.6.2）

- 新增 `landscape-webui/src/api/systemLinkDiagnostics.ts`、`src/lib/network/link_diag.ts`、`src/stores/linkDiag.ts`、`src/components/topology/LinkDiagBadge.vue`、`src/components/topology/PhysicalLinkSection.vue`；修改 `FlowNode.vue`、`MobileTopology.vue`、`TopologyDetailPanel.vue`、`views/Topology.vue` 与中英文 topology i18n。类型严格按 Rust `LinkDiagnosticsSnapshot` / `LinkInterface` / `LinkCarrierEvent` / `LinkMonitorStatus` 对齐；15 秒轮询，离开拓扑页即 `STOP`，请求 `silent`，轮询失败不反复弹 toast。
- 判定口径：仅物理接口显示链路状态；`carrier=false` 或 `carrier=null && operstate=down` 判断开，覆盖 220 上 `ip link set down` 后 sysfs carrier 读成 null 的情况；`carrier=true && link_detected=false` 判异常；链路错误只累计收/发错误、CRC 与冲突，`rx_dropped/tx_dropped` 只展示不判红；`speed_mbps=null` 显示 `—`，不补 0。
- 拓扑节点：物理接口显示「链路正常 / 链路断开 / 链路错误 N / 链路异常」；err 红边框、warn 琥珀边框；断链时节点状态徽标同步改为「链路断开」，避免「已连接」与「链路断开」同屏矛盾。页头「已连接」卡异常时追加「链路异常 N」并把图标 tone 改为 warn。
- 接口入口：1440 桌面接口表新增「物理链路」列（第 6 列，宽 124px），非物理接口显示 `—`；760/390 移动列表在 meta 行显示 `LinkDiagBadge`，断链时行状态改为「链路断开」。
- 接口详情：`PhysicalLinkSection` 展示载波、协商速率、双工、自动协商、驱动、总线、MAC、MTU，以及收/发错误、CRC、丢包、冲突、载波变化；无 ethtool 时只显示「未安装 ethtool；速率、双工与 CRC 不可读。」；最近 5 条轮询观察事件并注明合并语义；虚拟/桥接接口标题改「链路诊断」，说明「虚拟接口，无物理载波；载波随成员变化。」并同样展示历史。
- 220 实机：`available=true`、10 接口；`ens18` carrier=true、speed/duplex=null、carrier_changes=2；`ens19`/`br-lan` carrier_changes=6；`ethtool.available=false`。备用 `ens19` 临时 admin down 后 sysfs carrier=null、operstate=down，`br-lan` 同步 down，UI 出现红边框、红色「链路断开」与「物理载波断开」提示；恢复 `ens19 up` 后历史写入 down/up。测试历史随后不可逆删除并重启，220 最终 `history=0`，内核 `carrier_changes` 保留 6。
- 截图 18 张：normal（ens18）、brlan（4 条历史）与 down（ens19 异常）各 1440/760/390；三档页面/主内容 1440/1440、1152/1152、760/760、728/728、390/390、358/358，无页面横向滚动；1440 的 29 个 overflowing 仍是既有 Vue Flow 节点壳与 service-pill，390 的 3 个是既有 `service-row`。自签 220 每档 1 条 SSL 证书控制台提示，应用请求成功、无 pageerror。
- 测试：链路单测 10 条、全量 Vitest 22 文件/135 例、`vue-tsc --noEmit`、`npm run build` 通过；`release_220.sh` 门禁 15 项全绿（章 `sha=8541389f0`、`2026-12-19T17:22:47Z`），前端 `index-Zxp1C7VD.js` 4,180.06 kB / `index-CICe56gt.css` 385.80 kB。
- 发布：提交 `8541389f0`；220 `/api/version` = `26.6.2 / git=8541389f0 / web_index_sha256=69280b5a3f826995b815417cd2bd921458c53a57c9068ccafff59326bb1e1666 / started_at=1797702477`；二进制 68,780,816 B、`sha256=bbd7cf99648e679cb6c6fa2e265d4fe8cf98edeaae30bad9ea200c0592fc9510`；回滚点 `/root/.ostium/bak-deploy-8541389f0-20261220-014002`；静态引用缺失 0 / 孤儿 0。
- 证据 `docs/design/audit-2026-12-20-e2/{evidence.json,snapshot-26.6.2.json,snapshot-down-ens19.json,snapshot-final-empty-history.json}` 与 18 张截图。限制：220 无 ethtool，速率/双工/CRC 仍不可读；本轮仅 admin down/up，不是真实网线插拔，E3 补；证据截图保留清理前的历史。

## 26.6.1 — 2026-12-20

### 物理链路诊断 E1：只读采集 sysfs + ethtool 补强（26.6.1）

- 新增 `landscape-webserver/src/system/link_diag.rs`：只读 `/sys/class/net/*`，返回接口名、物理/虚拟/loopback 分类、ifindex、type、MAC、operstate、carrier、MTU、driver、bus、speed、duplex、link、sysfs statistics（rx/tx bytes/packets/errors/dropped、collisions、carrier_changes）。缺失字段返回 `null` 而不是 0；无 sysfs 时返回 `available=false` + `read_error`。
- `ethtool` 只补 sysfs 拿不到的协商速率/双工与 `ethtool -S` 的 CRC/详细错误；仅保留诊断相关键。220 当前未安装 `ethtool`，接口仍返回 sysfs 数据，`ethtool.available=false` 且 `reason` 明写“CRC/详细错误不可读、speed=-1/duplex=unknown 的接口无法补齐”，受影响接口同时写 notes。
- carrier 变化历史由后台每 15 秒轮询 carrier/operstate/carrier_changes，变化写 `LAND_HOME_PATH/link-diagnostics/history.json`；目录 `0700`、文件 `0600`、原子替换、最多 300 条。轮询窗口内多次翻转只记一条观察事件，内核 `carrier_changes` 仍保留累计值。
- 新增 `GET /api/v1/system/link-diagnostics`，响应 `CommonApiResp<LinkDiagnosticsSnapshot>`；注册 `system/mod.rs`、`app/mod.rs`、`bootstrap.rs`、`openapi.rs`。
- 单测 5 条：sysfs 真值读取、缺失字段保持 `null`、ethtool settings 解析、ethtool 诊断项与 CRC 解析、carrier up/down/changed 判定；`cargo test -p landscape-webserver link_diag` 通过，`test-webserver` 214 passed / 1 ignored；`cargo check --locked`、`clippy -D warnings`、`fmt` 通过。
- 220 实机：`available=true`、接口 10 个；`ens18`/`ens19` 为 physical、carrier=true、carrier_changes=2、speed/duplex=null；`br-lan` speed/duplex=null；`lo` type=772、无物理链路；`mihomo-tun` sysfs speed=10000/full。用临时 veth `diagveth0` 下/上翻转，历史记录 `down`→`up` 两条（carrier_changes 3→4）；随后删除 veth、重启 Ostium 清空测试历史，当前 `history=0`、`diagveth=0`。
- 发布：代码 `1f8dded7` 已推送；全量 `release_220.sh` 门禁 15 项、release 构建、前端构建与部署成功。构建期修复 WSL 根盘 `emergency_ro`：Docker WSL 对 VHD `e2fsck -f -y -D`，清理 195G incremental 构建缓存，移动 `E:\WSL\archives` 3.37 GB 到 `C:\WSL\archives`，`wsl --manage ostium-build --compact` 后 E 盘空闲 3.37→156 GB 并恢复启动。
- 220 终版 `/api/version` = `26.6.1 / git=1f8dded79 / web_index_sha256=5caacf48… / started_at=1797696713`；二进制 68,773,520 B、`sha256=3f1150c3d2df1dccbce7c19900222ec744bbd8bfb034990d031f6741d25d4967`；回滚点 `bak-deploy-1f8dded79-20261220-000612`；静态引用缺失 0 / 孤儿 0。
- 证据 `docs/design/audit-2026-12-19-e1/{snapshot-26.6.1.json,evidence.json}`：`available=true`、`ethtool_available=false`、`ens18/ens19 speed=null/duplex=null/carrier_changes=2`、history 两条 `down/up`。限制：220 无 `ethtool`，CRC 与真实协商速率本轮不可读，E3 实插拔前需再确认；历史为轮询观察事件，不是逐次内核事件。
- `v26.6.1` annotated tag 指向 `1f8dded7` 并已推送；`PROGRESS.md` / `PROGRESS.html` §3.1、§4 同步。

## 26.6.0 — 2026-12-19

### 规则链解释 D3：26.6.0 大轮收口

- 版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` 到 `26.6.0`，提交 `ab54f551b`；本轮不改规则链功能，只做收口与发布。本地全量门禁 15 项全绿，门禁章 `sha=ab54f551b`、`2026-12-19T13:57:57Z`。
- 前端产物 `dist/assets/index-CerQeHkv.js` 4,164.25 kB、`dist/assets/index-CuTh0Ide.css` 380.30 kB；二进制 68,577,808 B、`sha256=3d5b439ecace1493685d342688f5a923a6e5380f54a418a80890d768661a334a`。发布只走 `release_220.sh`：同步构建副本、构建前端、`DOCKER_ARCH=amd64`，远端二进制 sha 一致。
- 220 部署后 `/api/version` = `26.6.0 / git=ab54f551b / web_index_sha256=c5b671e29ce49f3df0e22d1746942004bf64c5da747ee50c4fc28dc67e623977 / started_at=1797689633`；静态资产 7 个引用逐个 sha256 对齐，prune 2 个 scalar 孤儿（8800K → 4868K），引用缺失 0 / 孤儿 0；回滚点 `/root/.ostium/bak-deploy-ab54f551b-20261219-221349`。
- 220 只读对拍 6 条路径，全部各连续 trace 两次：MAC → Flow 1/`ens18`、IP `/24` 压 MAC → Flow 2/`ens18`、`203.0.113.0/24` → `firewall.blacklist`、入向 18080 → `192.168.5.35` → `local`、入向 18081 源不匹配 → `static_nat.source_cidr`、`d1-trace.example` DNS redirect → `mihomo-tun` → `proxy`。`evidence.json`：`all_ok=true`、`wrong_count=0`、`nondeterministic=[]`、`read_only_all=true`、`cleanup_restored=true`、`cleanup_swept=[]`；12 次 trace 两两规范化一致。
- 只读口径：6 条 trace 前后对 Flow rules、黑名单、静态 NAT、DNS rules 四个配置端点做快照，要求 `before == after`。验收脚本同时把 WAN link 出口读取字段修正为 `attach_iface_name`，`ens18` 成为显式期望出口，不再因字段缺失跳过断言。
- 夹具清理后 220 回到基线：Flow 0、黑名单 0、静态 NAT 3 条原有、DNS 1 条默认，`d3-` 前缀残留 0。
- 限制：解释器仍只判定黑名单阻断，nft 默认 forward 策略、GeoKey、IPv6 静态 NAT、DNS 解析后的后续路径写 `unknown_reasons`；页面查询不自动刷新；220 无已登记设备。
- `v26.6.0` annotated tag 指向 `ab54f551b` 并已推送；证据在 `docs/design/audit-2026-12-19-d3/{d3_accept.py,evidence.json}`；`PROGRESS.md` / `PROGRESS.html` §3.1、§4 同步。

## 26.5.2 — 2026-12-19

### 规则链解释 D2：规则链页面与双入口（26.5.2）

- 新增 `/flow/rule-chain` 页面（路由名 `routes.rule-chain`，侧栏「分流与出口」组、分流策略之后，图标 `flow`）：页头「清空 / 开始解读」，上方「查询条件」卡，下方「解读结果」卡；结果区展示最终结论、出口/阻断点、未证明项、六段阶段时间线、hints 与只读说明。
- 查询条件覆盖方向、已登记设备快捷填充、源 MAC/IPv4/IPv6、目的域名/IPv4/IPv6/端口/协议；入向多一个 WAN link。`build_rule_trace_request` 作为纯函数校验至少一个来源、至少一个目的，校验 MAC、IPv4、IPv6、端口 0–65535；空查询不猜默认路径。
- 设备页 `DeviceManagement.vue` 的 `.dm-ops` 新增文本按钮「规则链」，跳转传 `src_mac` + `src_ipv4`；`LanDeviceView` 没有 IPv6 字段，因此不传源 IPv6。Flow 详情 `FlowDetail.vue` 的 `.pg-actions` 新增「规则链解读」，传 `flow_id`。
- 从 Flow 详情进入时页面顶部显示「预期 Flow · Flow N」（`Flow 0` 为隐式默认 Flow）；结果返回后用本地逻辑只比对 Flow 阶段的 `rule_name`，给「命中 / 不一致 / 无法确认」三态；`flow_id=0` 按「Missing + 默认」语义处理，不把空查询误当默认 Flow。
- 新增 `src/api/route/rule_trace.ts`（手写 D1 响应类型与 `trace_rule_chain()`，`POST /api/v1/services/routing/trace/rule_chain`）、`src/lib/flow/rule_chain.ts`（校验、请求构造、预期 Flow 比对）、`rule_chain.test.ts`（7 条单测：源/目的必填、MAC 归一、非法 IP/端口、入向 WAN link、预期 Flow 命中/不一致/默认 Flow）。
- 页面用 `NForm` 左右标签、标签列 160px，>900 两列、≤900 单列、≤640 标签上置；全局 `.m3-detail-card { height: 100% }` 会让叠放卡片各撑一屏，`.rc-card` 覆盖为 `height: auto` 后 1440 查询卡 470、空结果卡约 302，空态正好一屏。
- 修掉两个实机/预检缺陷：`query.flow_id` 空字符串被 `Number("") === 0` 误判成「预期 Flow 0」，改为先判原始字符串；设备页入口在 390 下被侧栏 inert 的「规则链解释」抢命中，自动化定位收进 `.dm-row .dm-ops` 并限定 exact 名称，预填 `bc:24:11:de:6f:30` / `192.168.5.35` 回读通过。
- 220 实机终版 `26.5.2 / git=61096cac1`（68,566,544 B，`sha256=101a4ded…`，`web_index_sha256=a7fa21b1…`，回滚点 `bak-deploy-61096cac1-20261219-212103`）：出向 `192.168.5.35` + `d1-trace.example:53` 得「代理 / mihomo-tun（应用 TUN）」；入向 `198.51.100.10 → 10.0.0.220:22 tcp` 命中 `mgmt-wan-22`，最终「本机 / 内网 / 192.168.5.1」，NAT `matched`。三档 1440/760/390 截图含查询卡、结果顶部/底部与入向，`docScroll==innerWidth`，`.rc-*` 全部 `scrollWidth==clientWidth`。
- 发布链路修复（同轮，均已随 `v26.5.2` 发布）：`release_220.sh` 门禁通过后未同步 `~/landscape-build`，首轮构建出 `26.5.1 / git=69f2a91db` 的错标，补 `sync_tree()` 与版本断言；发布脚本从来只传二进制、不上传前端，补 `build_webpage.sh` 与 `deploy_220.sh --web`；首次补前端又因缺 `DOCKER_ARCH`、未加载 `pnpm_cmd.sh` 失败，已修正。`AGENTS.md` 增加发布必须同时核对 `version`、`git`、`web_index_sha256` 的规则。
- `v26.5.2` annotated tag 指向代码提交 `61096cac1` 并已推送；`PROGRESS.md` / `PROGRESS.html` §3.1、§4 同步。

## 26.5.1 — 2026-12-19

### 规则链解释 D1：只读解析 Flow→出口→防火墙→NAT→DNS/代理（26.5.1）

- 新增 `landscape-common/src/flow/rule_trace.rs`：`RuleTraceRequest` 支持 `src_ipv4` / `src_ipv6` / `src_mac` / `dst_ipv4` / `dst_ipv6` / `dst_domain` / `dst_port` / `protocol` / `direction`；响应固定 `stages`、`final_verdict`、`hints`，阶段枚举 `Flow` / `Egress` / `Firewall` / `Nat` / `Dns` / `Proxy`，状态 `matched` / `passed` / `skipped` / `blocked` / `missing` / `unknown`。
- 新增 `POST /api/v1/services/routing/trace/rule_chain`（tag `Route`）：`lan_to_wan` 依次跑六段；`wan_to_lan` 只跑入向防火墙与静态 NAT，其余显式 `skipped`。解析器只读 `flow_rule_service`、`default_lan_flow_targets`、`wan_link_service`、`firewall_blacklist_service`、`static_nat4_mapping_service`、`dns_rule_service`、`dns_upstream_service`、`enrolled_device_service` 与 pinned `flow_match_map` / `flow_match_verdict`，不写任何配置或数据面。
- Flow 命中语义：运行时 `effective_flow_id` 优先，配置推导兜底；IP 优先 MAC、IP 最长前缀、同前缀取小 `flow_id`；`flow_id=0` 取默认 Flow 的 `default_lan` scope，无 scope 返回 `unknown` 而不是 `allow`；运行时与配置不一致写 `hints`。出口识别 `Interface` / `Netns`，`mihomo-tun` / `singbox-tun` 判为代理。
- 防火墙与 NAT：黑名单按目的 CIDR 命中即 `block`、`blocked_by=firewall.blacklist`，后续 NAT/DNS/Proxy 标 `skipped`；入向静态 NAT 按 WAN link、目的 IP、端口、协议、`source_cidr` 匹配，`source_cidr` 不满足时 NAT 仍 `matched`、最终 `block`、`blocked_by=static_nat.source_cidr`，目标支持 Address/Local/Device。
- DNS：域名规则按 `flow_id`（自定义 Flow 空规则回退默认 Flow）、`index`、手工 `DomainMatcher`（plain/regex/domain/full）匹配；`keep_going`/`direct`/`drop`/`redirect` 分别映射到出口、阻断或目标 Flow，IP 查询用运行时 verdict 的 `dns_rule_match` / `ip_rule_match` 解释。
- 修复两处解释输出：Flow 阶段补 `rule_name`（此前只有 summary 有名字，字段为 `null`）；DNS redirect 的 `summary` 与 `egress` 改为优先 redirect 目标，消除“结论 proxy、egress 写原 Flow ens18”的自相矛盾。
- 220 六条已知路径全部与手工核对一致：① MAC-only→Flow1/ens18/`allow`；② IP `/24` 压 MAC→Flow2/ens18/`allow`；③ 目的 `203.0.113.9`→`firewall.blacklist`/`block`，NAT 与 DNS `skipped`；④ 入向 `18080→80` 到 `192.168.5.35`，源 `198.51.100.10`→`local`；⑤ 入向 `18081→81` 带 `source_cidr 198.51.100.0/24`，源 `203.0.113.50`→`block`/`static_nat.source_cidr`；⑥ `d1-trace.example` Full DNS 规则 redirect 到默认 Flow 的 `mihomo-tun`→`proxy`。
- 安全教训：验收中曾建 target 指向 `6d3f0e2a…`（默认 Flow 的 mihomo link，不在 WAN 注册表）的临时 Flow，下发后 ens18 的 22/80/443 全部不可达、ICMP 仍通；`tcpdump` 见 SYN 无 SYN-ACK，`ss` 与 nft INPUT 均正常。删除两条临时 Flow 后立即恢复，管理面改走 Tailscale `100.64.18.19`。代理路径此后只用 DNS redirect 到默认 Flow 验证；已记台账 `DP-156`，产品侧校验悬空 `link_id` 列入 §3.2 挂账。
- 单测 7 条通过：MAC 优先默认、IP 最长前缀压 MAC、黑名单先于 NAT/DNS、入向 NAT 设备目标、`source_cidr` 拒绝、域名 redirect 代理、默认 Flow 无 scope 返回 `unknown`。
- 夹具清理：临时 Flow/黑名单/NAT/DNS 规则按 `d1-` 名称前缀扫除；220 仅保留原有 DHCP 68、`ui-8443`、`mgmt-wan-22` 三条静态 NAT 与默认 DNS 规则，Flow 列表为空。
- 构建部署：提交 `2beceab28` 构建，二进制 68,577,808 B，sha256 `f1c027b3cd7ac9506d0c52f72bddf3bc2ccc0a0c1b8e65216f8c87d980f6ead2`，回滚点 `bak-deploy-2beceab28-20261219-182342`；220 `/api/version` 为 `26.5.1 / git=2beceab28`，静态缺失 0 / 孤儿 0。
- 验收证据：`docs/design/audit-2026-12-19-d1/evidence.json` 的 `all_ok=true`，六条路径均与手工核对一致；临时 Flow、黑名单、NAT、DNS 已清理，220 仅保留原有 3 条静态 NAT 与默认 DNS 规则。

## 26.5.0 — 2026-12-19

### 设备治理 C3：TC ingress 权威阻断与真实设备收口（26.5.0）

- 新增 `landscape-ebpf/src/bpf/route/device_guard.h`：pinned `BPF_MAP_TYPE_HASH device_guard_blocked_mac`，key 为 6 字节源 MAC、value `u8`、1024 项、`BPF_F_NO_PREALLOC`；`device_guard_mac_blocked()` 用 `bpf_skb_load_bytes(skb, 6, ...)` 读取源 MAC 后查表。
- `tc_lan_ingress_route.bpf.c` 在 v4/v6 广播判断之后、路由缓存/查表之前加入阻断检查：命中后按目的地址查 `rt4_lan_map` / `rt6_lan_map`，只有目的不在 LAN 时返回 `TC_ACT_SHOT`；访问路由器 LAN 地址（面板、DNS、SSH）继续放行，与 nft 只作用于 `forward` 的语义对齐。nft `inet ostium_device_guard` 保留为非 eBPF 重定向路径的兜底与可审计记录。
- Rust 侧新增 `DEVICE_GUARD_BLOCKED_MAC_PIN` / `SPEC` / `init_device_guard_blocked_mac`、`LandscapeMapPath::device_guard_blocked_mac`、`set_device_guard_blocked_macs(paths, macs)`；生产与测试初始化都创建该 map，`DeviceGuardService` 注入 `ebpf_paths`，`apply_active` 在写 nft 的同时同步 eBPF MAC 集合，任一失败都算 apply 失败。
- 修复“nft 已阻断、TC 仍放行”的假生效：220 上程序实际使用匿名 map（首轮 8018、二轮 8197），pinned `/sys/fs/bpf/landscape/default/device_guard_blocked_mac` 是另一份（7947/8132）；只有 nft 与 pinned map 有 MAC 时 `.35` 仍返回 200。去掉该 map 的 `LIBBPF_PIN_BY_NAME`，改由 `pin_and_reuse_map` 显式绑定，并在 `set_device_guard_blocked_macs` 中枚举所有同名 `device_guard_bl` 活动 map 实例整体镜像，保证程序实际使用的实例一定拿到阻断集合；下发先清空再写入，避免旧 MAC 残留。
- 220 真实设备收口（`version=26.5.0`、`git=528d9055d`）：唯一 LAN 设备 `bc:24:11:de:6f:30` / `192.168.5.35`；创建临时 `c3-direct-35` Flow（`flow_id=255`、MAC 匹配、target `ens18` WAN）建立 LAN→WAN 直连后，基线 HTTP 301。暂停 30 分钟、隔离、时间表 15:21–16:21 外、配额 1 KiB（`used_bytes=292931`）四次探测均 `curl rc=28` 超时；三次恢复后均回到 301。`/guard/audit` 共 29 条，含 `pause` / `isolate` / `schedule` / `quota` / `quota_blocked` / `resume`，备注与动作一致。
- 界面证据 `docs/design/audit-2026-12-19-c3/c3-{open,pause,isolate,schedule,quota}-{1440,760,390}.png` 共 15 张：1440/760/390 三档 `pageOverflow=false`、`pageOverflowPx=0`；标签分别为 `暂停至 02:51 PM`、`已隔离`、`定时暂停 · 15:21–16:21 外`、`今日配额用尽 313.41 KB / 1000 B`，审计卡片动作与备注正常。
- 清理与回退：临时 Flow `61f0a634-4800-4e7f-bd5d-2e61e5e65f86` 已 `DELETE` 并复核列表为空；guard `controls=[]`；nft `blocked_mac` / `blocked4` / `blocked6` 三集合为空；`landscape/default` 的 eBPF map 0 元素；旧 `/sys/fs/bpf/device_guard_blocked_mac`（7775）根 pin 已 `unlink`。220 二进制 68,415,792 B、sha256 `a0b2d1521ee2c4f9cc55f0bf74946b64d9826c34cdf5d6c1413e06c9d26f5bf7`，回滚点 `/root/.ostium/bak-deploy-528d9055d-20261219-141919`，`web_index_sha256=cb9d3994…`，静态资产引用缺失 0 / 孤儿 0，部署日志尾 `RELEASE-OK`。
- 限制：skeleton 未复用 pinned map 的根因未完全定位，当前靠“所有同名实例镜像”保证生效；阻断只按源 MAC，设备换 MAC 或使用 IPv6 隐私地址时不追；临时直连 Flow 已删除，`.35` 回到原“默认 Flow 指向不可达 mihomo-tun”状态；`traffic_24h` 仍为 `null`，不在本轮回修；完整六项门禁与文档门禁在本轮统一跑。

## 26.4.4 — 2026-12-19

### 设备治理 C2b2：每日字节配额（26.4.4）

- 管控新增 `quota` 模式与 `DeviceGuardQuota { limit_bytes }`，`limit_bytes` 必须大于 0；配额按本地自然日统计设备当前 IPv4 与全部 IPv6 在连接历史中的 `ingress + egress` 字节，`used >= limit_bytes` 即阻断，`until` 固定为下一次本地零点，跨日自动放行。设备换地址后旧地址用量不追回。
- `DeviceGuardService` 注入 `MetricService`，按 200 个 IP 一批调用 `MetricService::history_src_ip_stats`；读取失败时保存动作返回 `device_guard.apply_failed`，30 秒 tick 只告警并保留上次状态，不把查询失败当成 0 放行。
- 控制对象新增 `quota`、`used_bytes`（均 `serde(default)`，兼容旧 `state.json`）；审计新增 `quota` / `quota_blocked` / `quota_reset`。`apply_active` 只下发 `blocked=true` 的控制，配额放行时自动从 `blocked_mac` / `blocked4` / `blocked6` 移除。
- API：`POST /api/v1/services/lan_devices/{entry_id}/guard` 的 body 增加可选 `quota`；无可用地址或查询失败返回 409，`limit_bytes=0` 返回 409。新增 `canonical_ip`、`local_midnight_ms`、`validate_quota` 与 3 条单测；`device_guard` 共 11 条单测通过。
- 前端设备页“管控”下拉新增“按每日流量配额”：弹窗含 GB 输入（最多两位小数）、自然日与次日零点说明、按当前 IP 统计的边界提示；标签区分未超限 `success`（“今日配额 已用 / 上限”）与用尽 `warning`（“今日配额用尽 已用 / 上限”），审计动作 `quota` / `quota_blocked` 为 warning、`quota_reset` 为 success；中英文 i18n 与 OpenAPI 类型同步。
- 220 配额验收（`version=26.4.4`、`git=d54dc2992`）：① 1 KiB 配额保存返回 200，`until` 为本地 `2026-12-20T00:00:00`；② `limit_bytes=0` 与缺失 `quota` 均返回 409；③ 恢复联网后控制为空、nft 集合为空；④ 审计落 `quota` 与 `resume`，动作与备注正确。受 220 当日无 LAN 转发流量影响，控制 `used_bytes=0`、`blocked=false`，未取得“真实用量超限后立即阻断、nft 含 MAC、tick 刷新用量、提高限额恢复、`quota_blocked` / `quota_reset` 落审计”的实机证据；这部分由 11 条单测覆盖。
- 排查中发现 220 既有数据面缺口（不属于 C2b2）：`ip filter FORWARD` 为 `policy drop` 且无 LAN→WAN accept/NAT，`br-lan` 的 eBPF `tc_lan_ingress_route` 会丢弃 `.35` 的外网包；临时摘除 clsact 并补 forward/NAT 后 `.35` 可访问 `1.1.1.1`（5 次 HTTP 200、约 1 KB），但摘除 eBPF 后指标采集不工作，`/traffic` 24h 仍为 `null`，因此未能用真实流量推高配额。测试用临时 nft/iptables 规则已按 handle 删除并复核为 `none`，eBPF 已随重启恢复挂载。
- 界面证据 `docs/design/audit-2026-12-18/devices-c2b2-open-{1440,760,390}.png` 与 `devices-c2b2-modal-{1440,390}.png`：配额标签与弹窗正常，三档 `pageOverflow=false`、`pageOverflowPx=0`；1440 行 1110×58，760/390 卡片行 686×239 / 316×239，390 弹窗 359×288、右边界 374 未溢出。
- 门禁：`check`、`clippy`、`device_guard` 单测、`frontend`、`frontend-types`、`frontend-tests` 均通过；`vue-tsc && vite build` 成功，产物 `index-DYXLb9la.js` 4,144.85 kB、`index-frLiqNAi.css` 374.97 kB。220 终版二进制 68,402,672 B、sha256 `069e6214227f90f2c97c9bb6a2a6335d8b9e9d2c9641d8f5fbdcdff71f6c67b9`，回滚点 `/root/.ostium/bak-deploy-d54dc2992-20261219-110218`，`web_index_sha256=84fb5f3c…`，静态资产引用缺失 0 / 孤儿 0；部署日志尾 `RELEASE-OK`。发布脚本使用 `--skip-ci`，完整六项门禁未在同一轮统一跑过。
- 限制：30 秒 tick 导致超限后最多延迟 30 秒阻断、`used_bytes` 最多滞后 30 秒；跨日恢复只验证 `until` 落在次日零点与提高限额立即恢复的代码路径，未做真实跨日观察；配额与时间表互斥，不能叠加；前端只限制 GB > 0 与两位小数，后端只校验 `limit_bytes > 0`。

## 26.4.3 — 2026-12-19

### 设备治理 C2b1：按周时间表放行（26.4.3）

- 管控新增 `schedule` 模式：`DeviceGuardSchedule { days: 0=周一…6=周日, start_minute, end_minute }`，按本地时间定义“允许上网窗口”；窗口外自动阻断，进入/离开窗口都写审计。支持跨午夜（`start > end`，如 20:00–06:00），`start == end` 视为非法；至少选一天、星期 0–6、分钟 0–1439 全部校验，非法计划返回 409。
- 控制对象新增 `blocked: Option<bool>` 与 `schedule: Option<DeviceGuardSchedule>`，字段带 `serde(default)`，旧 `state.json` 可直接读入。`apply_action` 增加 `schedule` 入参，保存时按当前窗口计算 `blocked`，并把下一次开始/结束边界写入 `until`。
- 后台 30 秒 tick 对时间表控制不再清理，而是重算 `blocked` 与 `until`；状态翻转时写 `schedule_blocked` / `schedule_open` 审计。暂停仍按 `until` 到期清理；`apply_active` 只把 `blocked=true` 的控制下发 nft，时间表放行时自动从 `blocked_mac` / `blocked4` / `blocked6` 移除。
- 新增 `validate_schedule`、`schedule_inside`（跨午夜按前一天归属）、`schedule_next_transition`（未来 9 天内最近边界）与 3 条单测（同日/跨午夜判定、非法计划、最近边界）。
- API：`POST /api/v1/services/lan_devices/{entry_id}/guard` 的 body 增加可选 `schedule`；409 文案改为“暂停缺时长、时间表缺计划或计划非法”。审计动作新增 `schedule` / `schedule_blocked` / `schedule_open`。
- 前端设备页“管控”下拉新增“按时间表”，弹窗含 7 个星期复选框、两个 `HH:MM` 输入、跨午夜提示与校验错误；保存走 `action:"schedule"`。设备名旁标签区分：隔离 `error`、时间表放行 `success`（“定时放行 · 08:00–22:00”）、时间表窗口外 `warning`（“定时暂停 · 08:00–22:00 外”）、暂停 `warning`。中英文 i18n 与 OpenAPI 类型同步。
- 220 实测（`version=26.4.3`、`git=a1e30a809`）：① 08:00–22:00 全周，09:31 为放行、`until=22:00`、nft 集合无该 MAC；② 空 `days` 返回 409；③ 20:00–06:00 全周，09:31 为阻断、nft 集合含 MAC，下一次切换为当天 20:00；④ 09:29–09:32 窗口先放行，95 秒后 tick 转阻断并写 `schedule_blocked`；⑤ 重新给 09:22–09:42 后恢复放行、nft 移除；⑥ 恢复联网后控制为空、nft 集合为空。
- 界面证据 `docs/design/audit-2026-12-18/devices-c2b-{1440,760,390}.png` 与 `devices-c2b-blocked-1440.png`、`devices-c2b-modal-{1440,390}.png`：放行/阻断标签、时间表弹窗均正常，三档 `pageOverflow=false`。
- 门禁：后端 `check/clippy/test-webserver` 全绿；前端 `frontend/frontend-types/frontend-tests` 全绿，并新增 `pnpm build` 生产构建校验（修复提交 `a1e30a80` 补回被误删的 `.dm-isolate-confirm` 规则尾，改用 `--n-text-color-*`）。220 终版二进制 68,360,752 B、sha256 `2eac2dc010ad3cdbc8447892d257c9a34d6138494d09a7ab78726124b79c2316`，回滚点 `/root/.ostium/bak-deploy-a1e30a809-20261219-093002`，`web_index_sha256=7a463f91…`，静态资产引用缺失 0 / 孤儿 0。
- 限制：时间表只在 30 秒 tick 收敛，窗口边界最多延迟 30 秒；未做“窗口外无法新建连接”的端到端流量验证，只验证 nft 集合与规则；配额（每日字节上限）不在本小轮，顺延为 `26.4.4`。

## 26.4.2 — 2026-12-19

### 设备治理 C2：暂停 / 隔离 / 审计（26.4.2）

- 新增 `landscape-webserver/src/system/device_guard.rs`：独立 nft 表 `inet ostium_device_guard`，在 `forward` 钩子按 `ether saddr` 丢弃，并以设备当前 IPv4/IPv6 集合兜底；不动 `input` 链，被管控设备仍可访问 Ostium 管理页。每次变更先单独 `delete table` 忽略不存在错误，再在一个 nft 事务里重建表、集合与三条 drop 规则。
- 控制状态落 `<LAND_HOME_PATH>/device_guard/state.json`（目录 `0700`、文件 `0600`、临时文件原子替换）；控制键优先 MAC，缺失时退化为 `entry:<uuid>`。暂停带 `until`（epoch 毫秒），后台 30 秒 tick 清理并自动恢复；隔离无到期时间，需手动恢复。审计环形保留 200 条，动作 `pause/isolate/resume/expired/apply_failed`。
- 新增三条接口：`GET /api/v1/services/lan_devices/guard`、`GET /api/v1/services/lan_devices/guard/audit?limit=`、`POST /api/v1/services/lan_devices/{entry_id}/guard`（body `{action, duration?, note?}`）；暂停时长 `minutes_30/hour_1/tomorrow`，`tomorrow` 落本地次日午夜。新增 `device_guard.not_found/conflict/apply_failed` 三个错误（404/409/500）。
- 操作返回语义修正：暂停/隔离返回新控制对象；恢复联网返回 `null`，不再把被删除的旧暂停记录当成操作结果返回。
- 前端设备页操作区新增“管控”下拉：暂停 30 分钟/1 小时/到明天、恢复联网、隔离；隔离前二次确认；设备名旁显示暂停/隔离标签，暂停显示“暂停至 HH:MM”；新增“设备管控审计”卡片（最近 20 条，≤760 两列布局）。
- 220 实测（`version=26.4.2`）：唯一设备 `bc:24:11:de:6f:30` / `192.168.5.35`。暂停 30 分钟与 1 小时均写入状态并下发 nft 集合与三条 drop 规则；隔离 `until=null`；恢复后 nft 集合清空、接口返回 `null`；把 `until` 置为过期后重启，启动清理写 `action=expired`、nft 归零。测试审计归档 `/root/.ostium/device-guard-evidence-20261219-022215` 与 `/root/.ostium/device-guard-expiry-evidence-final`，线上状态恢复空、审计 `total=0`。
- 界面证据 `docs/design/audit-2026-12-18/devices-c2-{1440,760,390}.png`：暂停标签、审计卡片正常，三档 `pageOverflow=false`、`overflowX=false`。
- 220 终版构建与部署（`git=64e4cf804`）：二进制 68,324,464 B、sha256 `af93f0fe2e410afe53b4c61e744d8775dc9da19d2131ec2cf34cd2878bfb5e89`，回滚点 `/root/.ostium/bak-deploy-64e4cf804-20261219-074525`；`/api/version` 返回 `26.4.2 / git=64e4cf804 / web_index_sha256=267e0da1…`、`started_at=1797637530`，静态资产引用缺失 0 / 孤儿 0。
- 门禁：`check/clippy/test-webserver/frontend/frontend-types/frontend-tests` 全绿；`device_guard` 5 条单测通过。
- 限制：到期清理只验证了启动路径，30 秒在线 tick 未单独造过期样本；真实阻断未做“暂停后无法新建连接”的端到端流量验证，只验证 nft 规则与集合；时间表、配额不在本小轮，顺延到 `26.4.3`。

## 26.4.1 — 2026-12-19

### 设备治理 C1：设备流量历史（26.4.1）

- 连接历史查询新增 `src_ips: Option<Vec<String>>` 精确过滤：SQLite 侧走 `src_ip IN (...)`，空集合视为不过滤；新增单测 `connect_common_filters_build_exact_source_ips`。
- 新增 `GET /api/v1/services/lan_devices/traffic`：以当前设备快照的 IPv4 与全部 IPv6 地址为口径，分别聚合 24 小时与 7 天的上下行字节、包数与连接次数。地址按 200 个一批查询后合并，避免 IPv6 临时地址较多的设备被单次上限截断。没有历史行返回 `null`（前端显示 `—`），查询失败返回 `available=false` 与 `reason`，不伪造 0。
- 流量口径与连接指标一致：`ingress` 为下载、`egress` 为上传；响应字段为 `entry_id`/`mac`/`ipv4`/`traffic_24h`/`traffic_7d`。
- 设备页新增流量列（桌面 6 列、行高 56）：桌面显示两行 `↑ 上传 · ↓ 下载`，≤760 改为卡片行并用独立短标签 `traffic_label`（“流量”/“Traffic”），缺失显示 `—`；提示文案为“流量来自连接历史 · 按当前地址汇总”。流量首屏加载并每 5 分钟刷新，设备在线状态仍每 30 秒刷新，避免每次轮询都跑 24h/7d 聚合；手动刷新会同时刷新流量。
- 修复 OpenAPI 生成被 `platform/portal.rs` 三处 `/portal/apps/{id}`、`/portal/ticket/{id}` 缺失路径参数阻塞的问题，补齐 `params(("id" = String, Path, ...))` 后 orval 正常生成 `getLanDeviceTraffic`。
- 220 验收（`version=26.4.1`、`web_index_sha256` 热替换后 `bb397e37…`）：唯一设备 `bc:24:11:de:6f:30` / `192.168.5.35`，24h 返回 `null`，7d 为 ingress 630 B、egress 990 B、ingress 7 包、egress 11 包、连接 9 次，与 `/api/v1/metrics/connections/history/src_ip_stats?...&src_ip=192.168.5.35` 逐字段一致；24h 指标查询为空，对应接口保持 `null`。
- 界面证据：1440（表 1110×92、行 56、流量单元格 207×36）、760（卡片行）、390（流量两行与标签）三档截图，`pageOverflow=false`、`overflowX=false`；390 首轮标签重复表头造成换行，已改为 `traffic_label` 后复拍。
- 终版构建与部署（`git=027413ef3`）：二进制 68,071,472 B、sha256 `0b1c335cc77c647c8906b6cd0397659952510ee0a565c7b31bb817d4f2f42512`，回滚点 `/root/.ostium/bak-deploy-027413ef3-20261219-001258`；220 `/api/version` 返回 `26.4.1 / git=027413ef3 / web_index_sha256=bb397e37…`、`started_at=1797610382`，静态资产 7 个引用逐个 sha256 对齐、引用缺失 0 / 孤儿 0。终版复测：设备 1 台 `bc:24:11:de:6f:30` / `192.168.5.35`，24h `null`，7d `630/990 B`、`7/11` 包、`9` 次连接，源地址指标同窗口逐字段一致；24h 源地址查询 0 行，与接口 `null` 对应。证据 `docs/design/audit-2026-12-18/devices-c1-final-evidence.json`。
- 门禁：`ci_local.sh --only check,clippy,test-webserver,frontend,frontend-types,frontend-tests,docs` 全绿；前端 `vue-tsc + vite build`、vitest 20 文件 / 118 例、prettier 全过。

## 26.4.0 — 2026-12-18

### 告警中心 B3：真实事件收口（26.4.0）

- 本小轮无新功能代码，只做 `26.3.2` → `26.4.0` 版本进位（`Cargo.toml` / `Cargo.lock` 13 个 workspace 包 / `landscape-webui/package.json`）。
- 220 真实磁盘事件：临时把 `disk_threshold_percent` 降到 50%，`statvfs("/")` 真实读到 82%，扫描器生成 `source=disk`、`kind=root_usage` 的 critical 事件。
- 220 真实证书事件：用 `POST /api/v1/cert/certs` 导入 2 天后到期的自签证书（域名含一条超长 FQDN），证书扫描在当前 tick 生成 `source=cert`、`kind=expiry:<id>` 的 critical 事件，标题与详情在 390 宽度正常换行。
- 220 真实 failover 事件：不使用 B1 的数据库自检行，也不在线切断出口；把 `alerts/store.json` 的 `failover_cursor` 回拨到 `1796645279`，由扫描器读取 `failover_event` 表真实窗口 244 行（上限 100 条/次），落库 `both_down`（6 次合并）、`auto_failover`（2 次）、`auto_failback`（2 次）。
- 终版 220（`version=26.4.0`、`git=79897d399`、二进制 67,972,944 B、sha256 `711a4c95e4fc21e3cbeab238ad356ca6d9066ffad67c7f4eb0e69e8c3eb9fff2`、回滚点 `bak-deploy-79897d399-20261218-214602`）：告警 8 条、`critical_unacked=6`；webhook 关闭，全部投递 `skipped`，未伪造生产推送；1440/760/390 有事件态与空态均无横向溢出。
- 清理：证据归档 `/root/.ostium/alerts-b3-evidence-20261218-215832`（事件列表、真实 failover 窗口 244 行、设置/store 原文、manifest）；删除测试证书，store 恢复空（`total=0`），磁盘阈值恢复 90，维护窗口保持关闭。
- 构建期 WSL 根盘所在 E: 再次触发 NTFS 索引损坏（`\build\deps6\node_modules\@floating-ui\utils\dist`，Ntfs Event 55），`cargo` 写 `.fingerprint` 时 `SIGBUS`；`chkdsk E: /spotfix /x` 重挂卷后重跑构建成功。
- 限制：failover 为真实历史事件回放，未在线切断出口验证；webhook 仍只验关闭态，不伪造生产推送。

## 26.3.2 — 2026-12-18

### 告警中心 B2：告警页、通知渠道与维护窗口（26.3.2）

- 后端 `alerts.rs` 新增 `MaintenanceWindow { enabled, start_at, end_at, note }` 并并入 `AlertSettings`（`serde(default)` 兼容旧 settings）；`maintenance_active` 只在启用且 `start <= now < end` 时生效；保存前校验启用时起止必填、`end > start`、窗口 ≤7 天、备注 ≤120 字符且无控制字符。
- 投递链路改为先落站内事件、再读设置：告警总开关关闭或维护窗口内直接写 `delivery.status=skipped` 并记录原因，不再尝试 webhook；渠道未启用或缺签名密钥沿用 B1 的 `skipped` 口径。新增 `mark_delivery` 复用写回逻辑。
- `AlertStatus` 增加 `maintenance_active` / `maintenance_until`；`AlertList.total` 改为过滤后事件总数；新增 `POST /api/v1/system/alerts/ack-all`，返回 `{ acknowledged }`。
- 前端新增 `/alerts` 告警中心：三张汇总卡（全部/未读/严重未读）、维护窗口横幅、级别与「只看未读」筛选、「全部已读」二次确认、桌面表格式列表、行内标已读/静音/取消静音、投递状态与失败原因；三张设置卡覆盖 Webhook、扫描阈值、维护窗口。响应式：1440 表格、≤900 收为 4 列、≤760 卡片、≤420 汇总卡单列与筛选纵排。
- 修复首轮截图暴露的窄屏表头残留：760 media 中 `.al-head { display:none }` 被后置 `.al-row { display:grid }` 覆盖，改为 `.al-table .al-head` 提权后表头在卡片模式正确隐藏。
- 版本号 `26.3.1` → `26.3.2`（`Cargo.toml` / `Cargo.lock` 13 个 workspace 包 / `landscape-webui/package.json`）。
- 测试：新增 2 条维护窗口单测（启用且区间内才生效；缺起止/倒序/超 7 天拒绝），告警单测共 8 条全过；`ci_local.sh --only check,clippy,test-webserver` 全绿；前端 `pnpm run build`、`vitest` 20 文件 / 118 例、`prettier --check` 全绿。
- 220 验收（`version=26.3.2`、`git=780198928`、二进制 67,977,616 B、sha256 `0893ad9b482d699c…`、回滚点 `bak-deploy-780198928-20261218-204102`）：非法维护窗口三类均 400；窗口内事件 `delivery=skipped`、原因「维护窗口内不推送」；关闭窗口且 webhook 关闭时事件仍落库并标 `skipped`；`ack-all` 标记 2 条；静音 3600 秒与 0 秒取消生效；页面 1440/760/390 无横向溢出。测试事件归档 `alerts-b2-evidence-20261218-204200.tar.gz`，线上恢复空 store（`total=0`），维护窗口恢复关闭。
- 限制：证书仍无真实过期样本；webhook 只做本地 mock，不伪造生产推送；「发送测试」按钮的本轮验收走 API 与页面渲染，未在浏览器内实点。

## 26.3.1 — 2026-12-18

### 告警中心 B1：事件流、去重与 webhook（26.3.1）

- 新增 `landscape-webserver/src/system/alerts.rs` 与 `/api/v1/system/alerts*`：事件列表/状态、事件入站、已读、静音、阈值设置、webhook 配置与连通测试。事件落 `LAND_HOME_PATH/alerts/store.json`，目录 `0700`、文件 `0600`；最多保留 500 条，同 `dedupe_key` 5 分钟内合并为一条，次数累加、级别取高、重开已读。
- 事件入站校验 `severity` 仅 `info/warning/critical`，`source`/`kind`/`title`/`detail`/`dedupe_key` 有长度与控制字符限制；非法级别返回 400 `alert.failed`。静音上限 7 天；磁盘阈值 50–99%、证书预警 1–3650 天。
- 通用 webhook 渠道：`PUT /alerts/webhook` 配置地址、签名密钥、超时（1–15 秒）与重试（0–3 次），GET 只回 `has_secret` 不回密钥；投递体 `{source,event,sent_at}`，头带 `X-Ostium-Timestamp` 与 `X-Ostium-Signature: sha256=<HMAC-SHA256(timestamp.body)>`。投递结果写回事件 `delivery.status/attempts/last_error`；未启用时标 `skipped`，不伪造已发送。
- 60 秒周期扫描：根分区使用率按 `statvfs` 计算，超过阈值且没有未确认同类事件时生成 `disk:root`；证书每 10 分钟读 `cert_service.list()`，按 `expires_at` 生成 7 天/一般两档；failover 读 `failover_event` 表，首次运行只推游标不回溯，之后 `auto_failover`/`auto_failback`/`both_down` 映射 warning/info/critical。同类已有未确认事件时不重复制造新条目。
- 版本号 `26.3.0` → `26.3.1`（`Cargo.toml` / `Cargo.lock` 13 个 workspace 包 / `landscape-webui/package.json`）。
- 测试：新增 6 条告警单测（5 分钟合并与重开、未确认同类抑制、非法级别、URL/密钥校验、签名稳定、文件权限与 store 版本）；`cargo check`、`clippy`、`test-webserver` 全绿。
- 首轮 220 验收后修两处：webhook 未启用时事件投递一直停在 `pending`，改为立即写 `skipped` 并记录原因；`AlertStore` 空文件默认 `version=0`，改为 `1`（`f7478ef4`）。
- 220 验收（终版 `version=26.3.1`、`git=f7478ef48`、二进制 68,056,288 B、sha256 `4b078fbcdd1c6949…`）：同一 `dedupe_key` 连发 warning→critical 只剩 1 条、`count=2`、级别升级；非法 `fatal` 返回 400。webhook 关闭时新事件立即 `delivery.status=skipped`；接本地 mock 后测试投递 `ok=true/attempts=1`，捕获 404 B 请求体，Python 重算 HMAC 与头完全一致；真实事件 `sent/attempts=1`；故意 500 时 `failed/attempts=3/error=HTTP 500`，mock 计数 3。权限复核 `alerts` 目录 `700`、三个 json `600`，新建 `store.json` 为 `version=1`；测试事件归档到 `alerts-b1-evidence-20261218-162044`，线上恢复空 store。
- 限制：证书到期未做真实过期证书验收（220 只有 4096 年到期的自签证书）；failover 扫描用数据库自检行触发，未切真实出口；磁盘阈值下限 50%，无法在 82% 占用的 220 上验证 88–99% 档；webhook 只验本地 mock，不伪造生产推送。

## 26.3.0 — 2026-12-18

### 变更保护大轮收口（26.3.0）

- 合并 A1 配置版本（`26.2.1`）与 A2 安全模式（`26.2.2`）为变更保护大轮 `26.3.0`：本版只做版本进位、文档与 220 全流程证据收口，不新增功能代码。版本号 `26.2.2` → `26.3.0`，`Cargo.toml`、`Cargo.lock` 全部 13 个 workspace 包与 `landscape-webui/package.json` 同步（只改 `landscape-webserver` 会让 `cargo check --locked` 失败）。
- 220 集成验收：创建 `a3-220-accept` 快照 `1797573499983-0000`（5,879 B、`sha256=f0882d1f…`、282 行），与当前配置 diff 仅 `remove: debug = false`；安全应用返回 `session=1797573557861-0000`、`backup=1797573557875-0001`、`restart_required=true`；重启后 `started_at` 1797573410→1797573561，重新登录后确认，`outcome=confirmed`。
- 应用结果：`ostium_init.toml` 首行 `version = "26.3.0"`、含 `debug = false`、sha 与快照一致；`ostium_init.lock` 重建、`ostium.service` active；确认后 current 快照 `1797573572517-0000`。回滚点 `1797573557875-0001` 下载 5,865 B、sha `3f3ce5db3799ce27…`，与元数据 `SHA_MATCH`。
- 普通重启复核：`started_at` 1797573561→1797573599，版本与 git 不变，快照仍 7 份、current 未变，`GET /` 200。界面：1440 配置版本卡 1152×505.48、7 行、当前行「当前运行」标记、`pageOverflow=false`（`a3-overview-1440.png`、`a3-config-history-1440.png`、`a3-config-audit.json`）。
- 构建与测试：fat LTO 二进制 67,696,224 B、sha256 `25f185f0a5ebd8cdf9fc8f28913daf33c13fb09d4db59a1979848969b9166477`；`/api/version` `26.3.0 / git=c065a59cc / web=9310594e…`；回滚点 `/root/.ostium/bak-deploy-c065a59cc-20261218-135646`（旧版 sha `a61feb8d7`）。`ci_local.sh --only check` 119s PASS、`test-webserver` PASS、前端 `vue-tsc` + `vite build` 通过。
- 限制：安全模式只覆盖 `InitConfig`，不含 SQLite DB / Docker 卷 / 应用私有数据；看门狗 `LOCKDIR` 在 SIGKILL 下可能残留；服务重启会使旧 JWT 失效，确认前需重新登录，60 秒窗口实际余量约 45 秒。

## 26.2.2 — 2026-12-18

### 安全模式事务与自动回滚（26.2.2）

- 新增 `landscape-webserver/src/system/safe_mode.rs` 与 `/api/v1/system/safe-mode`：状态、开启、心跳、应用版本、确认保留、立即回滚六条接口。会话与基线落 `LAND_HOME_PATH/safe-mode/`，目录 `0700`、文件 `0600`；确认窗口 60 秒，心跳续期上限 30 分钟。
- `POST /safe-mode/apply` 自动开启会话：先创建 `pre-safe-mode <id>` 快照，再把指定配置版本写入 `ostium_init.toml`、移除新旧初始化锁，最后请求重启。应用前先启动独立 systemd transient unit 的看门狗，超时未确认会写回基线、移除锁并 `systemctl restart ostium.service`，即使新配置把面板打挂也能回滚。
- 服务启动时 `resume_on_start` 重新拉起未完成会话的看门狗；看门狗用 `mkdir` 锁保证同一会话只有一个实例。确认保留会停止倒计时并留一份 `safe-mode <id> confirmed` 快照；立即回滚写回基线并重启；`armed` 状态取消只清会话、不重启。
- 前端新增 `SafeModeBanner.vue` 全局横幅：显示剩余秒数，页面可见时每 10 秒心跳，剩余 15 秒转危险色；确认保留与立即回滚都有二次确认。横幅高度用 `ResizeObserver` 写 `--safe-banner-height`，工作区按实际高度下移，窄屏 390 文案换行时也不会被横幅压住。配置版本卡新增「安全应用」动作，恢复路径仍保留为手动暂存。
- 220 验收暴露并修复两处：`systemd-run` 未加 `--no-block` 会让 apply 请求卡在 oneshot 单元、重启时服务停不干净；`apply` 先建会话后校验版本会留下过期 `armed` 会话。现在 `--no-block` 排队即返回，版本校验前移到会话处理之前，看门狗结论补 `revision`。
- 自动更新检查失败不再弹全局错误提示（手动检查仍在更新面板内显示原因），避免网络受限设备每次打开页面都弹 GitHub 请求失败。
- 版本号 `26.2.1` → `26.2.2`（`Cargo.toml` / `Cargo.lock` / `landscape-webui/package.json`）。
- 测试：`cargo check`、`test-webserver`（333s）、`vue-tsc` + `vite build` 全绿；新增 4 条安全模式单测（会话与权限、心跳上限、看门狗脚本契约、非法 id 拒绝）。220 实测（终版二进制 67,703,936 B、sha256 `a61feb8d70251910…`、`git=9730e48dc`）：应用 `debug=true` 快照后服务重启生效；无心跳 60 秒自动回滚、基线写回、`outcome.revision` 指向被回滚版本；确认保留后 `outcome=confirmed` 且 60 秒后不再回滚；立即回滚恢复应用前基线并重启。1440/760/390 横幅 56/56/95.375 高，工作区距横幅 0/0/0.625，`pageOverflow=false`。
- 限制：安全模式只覆盖“应用配置版本”这条会重启的路径，普通页面即时生效字段不进入事务；看门狗依赖 Linux `systemd-run`/`setsid`，非 Linux 直接拒绝；整机断电重启不在本机制内。

## 26.2.1 — 2026-12-18

### 配置版本与恢复暂存（26.2.1）

- 新增 `landscape-webserver/src/system/config_revision.rs` 与 `/api/v1/system/config/revisions`：`GET /` 列表（首次访问自动留 baseline）、`POST /` 创建快照、`GET /{id}` 内容、`GET /{id}/download` 下载、`GET /{id}/diff` 行级差异、`POST /{id}/restore` 暂存恢复。
- 快照内容为当前 `InitConfig` 导出的完整 TOML，存 `LAND_HOME_PATH/config-revisions/`，目录 `0700`、文件 `0600`；最多保留 200 份，超出按时间删最旧。元数据 sidecar 记录时间、说明、版本、字节数、行数与 sha256。
- 恢复是“暂存”而不是热改运行库：先校验快照可导入，再自动创建 `pre-restore <id>` 当前配置快照，最后写 `ostium_init.toml` 并移除新旧初始化锁；返回 `restart_required=true`，面板服务重启后按该版本初始化。坏快照在写任何文件前拒绝。
- 差异按行级 LCS 输出 `same/add/remove` 与新增/删除行数；超过 4000 行退化为整段替换并标 `truncated`，不引入新 diff 依赖。
- 系统设置「数据」组新增「配置版本」卡：创建快照、列表（时间/说明/版本/大小/摘要/当前标记）、查看 TOML、与当前对比、下载、恢复二次确认；窄屏表格表内横向滚动。
- 版本号 `26.2.0` → `26.2.1`（`Cargo.toml` / `Cargo.lock` / `landscape-webui/package.json`）。
- 测试：`cargo check`、`test-webserver`、`vue-tsc` + `vite build` 全绿；新增 6 条配置版本单测。220 实测（`git=9c5f4e54d`、sha256 `ce5739c9…`）：快照创建/下载 sha 对齐、diff `0/0`、暂存恢复自动留 `pre-restore` 备份、重启后 `started_at` 1797556910→1797562132 且 `ostium_init.lock` 重建、坏快照恢复 400 且不写初始化文件；1440/760/390 表头 36 / 行 40、页面无横向溢出。
- 限制：A1 只做快照与暂存恢复，不自动重启、不做安全模式心跳；应用私有数据（Docker 卷、AdGuard 数据）仍走应用备份，不进本快照。

## Unreleased — 2026-12-18

### 更新源文案与登录防护表格

- 新增 `landscape-webserver/src/platform/apt.rs`：`source_label` 把 `apt-cache madison` 的源 URI 映射成“来源名称（主机）”，覆盖 Debian 官方源、中科大 / 清华 / 阿里云 / 华为云 / 腾讯云 / 上海交大 / 北外镜像；未知主机只显示主机名，无 URI 按 Debian 官方源。fail2ban 与 Mosquitto 删除各自重复的 `parse_source`，统一调用共享函数。
- 新增 `apps/runtime.rs::readable_update_source`：Tailscale / ZeroTier 显示“官方软件源（主机）”，GitHub Release 显示“GitHub Release（owner/repo 或 asset）”，其他 URL 原样保留；`check_update` 与 `check_mesh_update` 的成功和缓存失败返回都改用它。前端更新面板去掉等宽字体，Guard / Mosquitto 来源改为 13px / 20px 普通字体。
- `/guard` 封禁表表头收为“失败”“封禁”，说明补“当前 / 累计”；表头 `nowrap`、36 高，失败 / 封禁列 76px，单元格内距 12px，行固定 56px；中英文 jail 提示缩短为单行，避免把行撑到 69。
- 220 实测：Guard 更新源显示“中科大镜像（mirrors.ustc.edu.cn）”、Mosquitto 同源；Tailscale 显示“Tailscale 官方软件源（pkgs.tailscale.com）”、ZeroTier 显示“ZeroTier 官方软件源（download.zerotier.com）”、mihomo / sing-box 显示“GitHub Release（MetaCubeX/mihomo）”“GitHub Release（SagerNet/sing-box）”。封禁表 1440/760/390 表头 36、三行 56，表宽 624/688/560，390 只在表内横向滚动。
- 测试：前端 20 文件 / 118 项、`vue-tsc`、`npm run build` 通过；后端 `platform::apt` 3 项、`apps::runtime` 1 项与 clippy 通过。220 `/api/version git=019ab996b513`、二进制 sha256 `588f55251ca68d461a5d7e661f40036ba7a2f7f6b66d4320b14eec8ee6fe28e4`。
- 限制：mihomo 内核升级面板本身没有“更新源”行，本轮只统一已展示该字段的 apt / mesh 面板；GitHub 未配置 token 时仍有每小时 60 次的刷新限流提示。

## Unreleased — 2026-12-17

### Compose 模板与 netdata 外链（Wave 3）

- 新增 `landscape-webui/src/lib/composeTemplates.ts`：netdata、Home Assistant、Zigbee2MQTT、ESPHome 四套 Compose 模板，随模板带默认项目名、面板端口与风险提示；新建时只填入 YAML 起点，保存仍由宿主 `docker compose config -q` 校验，不替用户编配置。
- Compose 创建接口新增可选 `open_port` 与 `template`：端口限 1–65535，模板标识限小写字母/数字/短横线（1–32）；侧车写 `LAND_HOME_PATH/compose/<name>/ostium.json`，列表回读，删除项目时随目录一起不可逆移除。
- 编辑与删除沿用既有 `ostium.json`；老项目无侧车时 `open_port`/`template` 为空，不伪造“打开”入口；`state=running` 且 `open_port` 存在才显示“打开”，点开为 `http://<当前面板主机>:<port>`。
- netdata 从 `platform/services.rs` 的 Debian apt 预设移出（trixie 无 `netdata` 包，`apt-cache policy` 候选为空），固定走 `docker.m.daocloud.io/netdata/netdata:stable` Compose 外链；模板提示“无内置登录，只在内网使用”，不把 19999 直接暴露公网。
- 新建弹窗加“模板”选择器；≤760 标签与选择器改为上下排，表格操作列由 300 放宽到 380，避免“打开/删除”折行；Compose 卡页头刷新/保存统一 32 高。
- 测试：前端 `composeTemplates.test.ts` 3 例、后端 `platform::compose::tests` 4 例（含模板标识与侧车 round-trip）；`npm run build`、全量 118 个前端单测通过。
- 220 实测：二进制 67,293,024 B、sha256 `3e24b415d4b23a77ae028fb77981a7e0502d72ad0ab4c5cb1a8edd4bbf8337b5`、`git=149969b62f8958f82079dfad2793838b53f85257`；netdata 保存→up→`state=running open_port=19999 template=netdata`，`curl http://127.0.0.1:19999/api/v1/info` 200，`ostium.json` 为 `{"open_port":19999,"template":"netdata"}`；删除项目后列表归零、容器与项目目录一并移除，按模板重建→up 后恢复 running 与 200；HA/Z2M/ESPHome 三套模板保存 `config -q` 通过后删除。Compose 验收脚本全 PASS（`COMPOSE_ACCEPT_OK`）。
- 截图：`docs/design/audit-2026-12-17/compose-1440.png`、`compose-760.png`、`compose-390.png`、`compose-760-card.png`、`compose-390-card.png`、`compose-template-1440.png`、`compose-metrics.json`；三视口无页面横向溢出，Compose 行高 41、操作 7 项同排，页头与卡内按钮 32 高。
- IPTV（udpxy + igmpproxy）在 220 核查为阻塞：`ens18` 有 MULTICAST 但 `mc_forwarding=0`、`/proc/net/igmp` 无 IPTV 组播组、`igmpproxy`/`udpxy` 均未安装。按路线“按场景开启”，拿到真实组播源后再安装与端到端验收，不用“能启动”冒充可用。

### 登录防护（fail2ban，Wave 2）

- 新增 `landscape-webserver/src/platform/fail2ban.rs`：`GET /api/v1/platform/fail2ban`、`GET /releases`、`POST /install`、`POST /start|stop|uninstall`、`GET /logs`、`POST /config`、`POST /unban`。安装与版本只走 Debian apt，指定版本必须是 `apt-cache madison` 真实存在的版本；安装/升降级失败回滚原版本。
- 托管配置写 `/etc/fail2ban/jail.d/ostium.conf`，过滤器 `ostium-auth.conf`、`mosquitto-auth.conf`；三条 jail `sshd`（22）、`ostium-auth`（80/443）、`mosquitto-auth`（1883）。`sshd` 走 systemd journal，`journalmatch` 覆盖 `ssh.service`、`sshd.service`、`sshd@.service`；Mosquitto 同样走 `_SYSTEMD_UNIT=mosquitto.service`，避免依赖日志文件权限。
- Ostium 登录失败与门户上游登录失败写 `/var/log/ostium/auth.log`；启动/保存前自动创建目录与 `0600` 文件，否则 fail2ban 会因 `logpath` 不存在直接拒绝启动。审计行固定 `YYYY-MM-DD HH:MM:SS ostium_auth_failed ip=<ip> service=<svc> user=<name> reason=<reason>`，不写密码。
- 封禁动作优先 `nftables-multiport`，动作文件缺失时回退 `iptables-multiport`；`bantime/findtime/maxretry` 范围 `60–2592000 / 60–86400 / 2–20`；`ignoreip` 默认 loopback + RFC1918，拒绝把 `0.0.0.0/0`、`::/0` 加入忽略表。
- 前端新增 `/guard` 页（侧栏「应用」组）：状态卡、防护策略卡、当前封禁表与逐条解封、更新面板、服务日志与审计日志；页头固定「检查更新 → 启停」，更新面板按 mihomo 模板：无更新可开、指定版本、更新提醒开关、6 小时自动检查，有更新时按钮高亮为「有新版本 x」。
- 220 全量验收 55/55：坏版本拒绝、apt 安装 1.1.0-8、三 jail active、单位 enabled、版本回读、托管配置与过滤器落盘、5 次错误登录写审计、门户票据/上游 403 审计、手工 ban/unban、配置 120/3 保存回读并恢复 3600/5、两个 `fail2ban-regex` 过滤器、stop/start、卸载保留配置与数据、重装恢复；更新行为 12/12：自动检查、假版本提醒、关闭提醒恢复常态、无更新开面板、6 小时缓存抑制重复请求。
- 截图：`docs/design/audit-2026-12-17/guard-1440.png`、`guard-760.png`、`guard-390.png`、`guard-update-1440.png`、`guard-update-alert-1440.png`、`guard-metrics.json`、`guard-update-behavior.json`；三视口无横向溢出，按钮 32 高。
- 限制：220 的 fail2ban 自动封禁未用真实公网源 IP 触发（默认忽略 RFC1918），以 `fail2ban-regex` 与手工 ban/unban 验证规则；`sshd` journal 捕获未用真实错误密码压测，避免把管理入口锁死。

### Mosquitto 应用页与更新通道（Wave 2）

- 新增 `landscape-webserver/src/platform/mosquitto.rs`：`GET /api/v1/platform/mosquitto`、`GET /releases`、`POST /install`、`POST /start|stop`、`POST /uninstall`、`GET /logs`、`POST /config`、`POST /users`、`DELETE /users/{username}`。安装与版本只走 Debian apt，指定版本先与 `apt-cache madison` 列表对账，不在列表内直接报错并列出可用版本。
- 托管配置固定 `/etc/mosquitto/conf.d/ostium.conf`，保留发行版主配置；默认 `listener 1883 0.0.0.0`、`allow_anonymous true`、`persistence true`。保存前校验端口 1024–65535、避开面板/DNS/AdGuard 端口、绑定只允许 `0.0.0.0` 或 `127.0.0.1`；关闭匿名前必须已有密码用户，否则拒绝保存。
- 配置与用户变更先写临时文件再原子替换；运行中保存会 `systemctl restart mosquitto.service`，重启失败自动恢复旧配置并按旧端口重启。安装/升降级启动后 6 秒内验 unit active 与端口可连，失败尝试回滚旧版本。
- 密码用户走 `mosquitto_passwd`，密码文件 `/etc/mosquitto/passwd`；首个用户用 `-c -b` 创建，随后 `chmod 640` + `chown root:mosquitto`。Ostium 只读用户名、不回传密码、不把明文入库；删除最后一个用户且匿名已关闭时拒绝。
- 托管配置不再重复写 `persistence_location`（Debian 主配置已有，重复会让服务起不来）；`ensure_default_config` 每次按现有配置与用户重新渲染，旧的非规范文件会在安装/启动时被规范化。
- 前端新增 `/mosquitto` 页（侧栏「应用」组）：状态卡、监听与认证卡、密码用户卡；页头固定「刷新 → 检查更新 → 启动/停止」，更新面板含当前/最新/更新源/指定版本/提醒开关，无更新也能打开；6 小时自动检查并按 `hasUpdate` 把按钮高亮成「有新版本」。
- 通用服务壳安装/启动 Mosquitto 时也会先写托管默认配置，避免从应用管理页安装后实际监听与页面默认值不一致。
- 全站 UI 修复：`.pg-page` 子项改为 `flex: 0 0 auto`，禁止卡片被纵向压缩后由 `overflow:hidden` 裁掉（Mosquitto 状态卡实测 132 高内容曾被压成 36）；页头/状态卡危险按钮改为 32 高 `quaternary`，`text` 危险按钮只留表格行内；密码用户「添加用户」去掉 `size=small`，统一 32 高。
- 测试：新增 4 条 Mosquitto 单测（apt 版本解析、版本号解析、配置渲染与输入校验）；`cargo check -p landscape-webserver`、`cargo test -p landscape-webserver` 过滤 Mosquitto 4 条通过；`npm run build` 通过。220 全量验收 31/31 通过：安装/启停、默认配置落盘、匿名连接、首建密码文件、关闭匿名后匿名 `CONNACK=5`、密码认证 `CONNACK=0`、拒绝删除最后用户、第二用户增删、53/80 端口与非法绑定拒绝、坏版本 9.9.9 拒绝、同版本重装保持配置用户、卸载保留 `/etc/mosquitto/conf.d/ostium.conf`、`passwd`、`/var/lib/mosquitto/mosquitto.db`、再次安装恢复；更新面板无更新可开、提醒开关持久化、关闭后无自动检查、开启后恢复自动检查，页头假版本提醒实测高亮。
- 截图：`docs/design/audit-2026-12-17/mosquitto-1440.png`、`mosquitto-760.png`、`mosquitto-390.png`、`mosquitto-390-users.png`、`mosquitto-update-1440.png`、`mosquitto-metrics.json`；1440 页头/状态卡按钮均 32 高，三视口无页面横向溢出，390 用户区滚动到底部完整可见。

### AdGuard Home 安装、更新与门户（Wave 2）

- 新增 `landscape-webserver/src/platform/adguard.rs`：`GET /api/v1/platform/adguard`、`GET /releases`、`POST /install`、`POST /start|stop`、`POST /uninstall`、`GET /logs`。安装只认官方 GitHub Release，下载通道按 `gh-proxy.com` → `ghfast.top` → 直连回退，`checksums.txt` 校验后才解压；新二进制先跑 `--version` 再替换。
- 兼容官方清单的 `./` 前缀：`checksums_for` 先剥 `*` 再剥 `./`，否则 `AdGuardHome_linux_amd64.tar.gz` 永远匹配不到；补进单测样例。
- 首次安装生成最小 YAML：Web `127.0.0.1:3000`、DNS `127.0.0.1:5353`、`cache_size: 0`、上游取请求或 manifest；`admin` 密码 16 位随机 + bcrypt，明文只在安装响应返回一次。unit 为 `adguardhome.service`，`ExecStart` 带 `--no-check-update` 与固定配置路径。
- 更新/降级：先备份旧二进制为 `.AdGuardHome.prev`，替换后 `systemctl enable --now`；800 ms 验 active、5 秒内验 3000 与 5353 同时监听，失败自动回滚旧版并重启。manifest 落 `/var/lib/adguardhome/ostium-manifest.json`。
- 前端新增 `/adguard` 页（解析 · DNS 与拦截 之后）：运行状态、版本、unit、端口与上游；打开走门户票据，另有启停、检查更新、日志、卸载。更新面板在无更新时也能打开，列出当前/最新、版本 chips、指定版本输入、更新提醒开关；6 小时自动检查并按 `hasUpdate` 把「检查更新」按钮高亮成「新版本 vX」。
- 修 `openapi` 路径前缀：handler 上写 `/platform/adguard...` 会被统一前缀拼成 `/api/v1/platform/platform/adguard`，改为 `/adguard...` 后 220 返回 200。
- 下载进度不再进错误体：`curl` 由 `-fL` 改 `-fsSL`，坏版本只返回一行 curl 错误，不再把进度条写进 API message。
- 220 验收：安装 1.0.2 成功，`ss` 仅 `127.0.0.1:3000/5353`、YAML `0600`；门户票据 303 换 Cookie → AdGuard 登录页 200 → 登录 `/control/status` 200；过滤开启后 `doubleclick.net` 返回 `0.0.0.0`，停服后 `iana.org` 仍解析；1.0.1 降级再升 1.0.2 正常；9.9.9 报错且服务保持 1.0.2。截图 `docs/design/audit-2026-12-17/adguard-{1440,760,390}.png` 与 `adguard-update-1440.png`。
- 限制：管理员密码丢失后只能改 YAML 重启；WebSocket/SSE 未代理；过滤上游只支持 IPv4 回环 UDP。

### AdGuard Home DNS 过滤上游（Wave 2）

- 配置层新增 `adguard_filter`（默认关闭）与 `adguard_port`（默认 5353）：`CacheRuntimeConfig`、`LandscapeDnsCacheConfig`、`DnsFileConfig` 三处贯通，旧配置文件不带字段时保持关闭；保存时校验端口 ≥1024 且不等于 53。
- 开启前探测：保存接口先向 `127.0.0.1:<port>` 发一条 `example.com A` 查询（2 秒上限），必须有 `NoError` 且带应答才允许落盘，否则返回 `dns_service.adguard_unreachable`。
- 运行时钩子：`ResolveChain` 在 cache→upstream 之前读快照里的 runtime config，过滤开启时先查 AdGuard；单次 300 ms 超时、ServFail、截断、ID 不匹配一律回退原路径。过滤命中不写 Ostium 缓存，避免 scope/mark 语义被旁路。
- 前端 `DNS 缓存` 卡片新增「AdGuard Home 过滤」开关与端口输入（关时端口置灰），文案说明 300 ms 回退与不入缓存；接入 `dns_config` store 与生成类型。
- 测试：`filter_upstream` 3 例（应答命中、ServFail 回退、死端口 300 ms 内失败）+ 保存探测 2 类；`cargo check -p landscape-webserver` 与 `npm run build` 通过。安装/指定版本更新/门户联动仍在后续任务。

### AdGuard Home 能力对比与接入决定（Wave 2）

- 新增 `docs/design/adguard-home-decision.md`：逐项对比内置 DNS 与 AdGuard Home，明确 scope 选出口、Flow mark、按 scope 清缓存与 IPv6 策略只有内置 DNS 有；AdGuard 的过滤、逐条查询日志、DoH/DoT、按客户端策略是它的独有能力。
- 否决「AdGuard 接管 53」与「独立 5353 但 LAN 不用」两种形态；采用**过滤上游**：内置 DNS 保留 53 与 scope 逻辑，查询送 AdGuard `127.0.0.1:5353`，AdGuard 上游必须是 Ostium 的外部上游，300 ms 超时或 SERVFAIL 立即回退。
- 硬约束写入 `AGENTS.md` §11：固定回环端口、缓存默认关闭、scope 切换清 AdGuard 缓存、官方 Release 安装与指定版本回滚、门户只代理 3000。
- `PROGRESS.md` Wave 2 的 AdGuard 行改为「进行中」，下一步实现 DNS 上游钩子、安装/更新/回滚与 220 验收。

## Unreleased — 2026-12-17

### 统一应用门户（Wave 2）

- 新增 `landscape-webserver/src/platform/portal.rs`：`portal.json` 应用登记表（`id/name/summary/port/mode/base_path/health_path/enabled`），`GET /api/v1/platform/portal`、`POST /apps`、`PUT/DELETE /apps/{id}`、`POST /ticket/{id}`；默认登记 AdGuard Home 3000、netdata 19999、Home Assistant 8123（直连、停用）。
- 鉴权：一次性票据 60 秒 → 303 换 8 小时会话，Cookie `ostium_portal_<id>` 带 `Path=/portal/<id>/`、`HttpOnly`、`Secure`、`SameSite=Lax`；无票据、坏票据、复用票据、跨应用 Cookie 全部 401。
- 反代：`/portal/{id}` 307 到 `/portal/{id}/`，其余路径进 `http://127.0.0.1:<port>`；转发原始 Host 与 `X-Forwarded-For/Proto/Prefix`、过滤门户 Cookie、拒绝 `..` 与反斜杠、32 MiB 请求体、60 秒上游超时；改写 `Location` 与 `Set-Cookie` 的 Path。
- **修掉反代默认跟随上游 302 的 bug**：`reqwest` 默认 `Policy::follow`，把上游登录跳转在服务端吃掉并从 302 变成 401；改为 `portal_client()` 固定 `Policy::none`，3xx 原样交给浏览器。补 `portal_client_does_not_follow_upstream_redirects` 与 `rewrite_location_adds_the_portal_prefix`，门户单测 9 → 11。
- 前端新增 `/portal` 页（侧栏「应用 · 应用门户」）：登记/编辑表单 + 已登记应用表；代理模式先开空白窗口再取票据，直连模式按当前 hostname + 端口直开；表单宽屏 160 标签右对齐、≤640 标签上移；表格表头 36 / 单行 40、首末列贴正文、宽屏无横向溢出。新增 `api/portal.ts`、zh/en 文案与路由。
- 220 实测：票据换 Cookie 303、`/login` 302 且 `Location=/portal/adguard/home`、上游 `Set-Cookie Path=/portal/adguard/`、`/home` 200、POST/HEAD 200、票据复用 401、跨应用 401；CRUD 建/改/删通过，配置落盘 `/root/.ostium/platform/portal.json`，端口冲突返回 400。截图 `docs/design/audit-2026-12-16/portal-{1440,760,390}.png`。
- 二进制 66,578,176 B、sha256 `b59d3854ca637e5c…`；220 `/api/version` `git=54885414a`；静态页 `index-BllbbSNI.css` / `index-DR1_3ZMv.js`，热替换后 `started_at=1797464803` 未变；回滚点 `/root/.ostium/bak-deploy-54885414a-20261217-080559`。限制：只做 HTTP，WebSocket/SSE 升级未实现；`health_path` 未参与健康判定；AdGuard Home 仅登记未安装。

## Unreleased — 2026-12-16

### SQM（Wave 1）

- 新增 `landscape-webserver/src/system/sqm.rs`：`sqm.json` 配置、`sqm.pending.json` 待确认状态；上行挂 WAN 出口、下行挂 LAN 出口，两段都用 CAKE；`GET /api/v1/system/sqm` 与 `POST /apply|confirm|disable`。
- `apply` 先执行 qdisc、60 秒内不确认由后台自动恢复上一份配置并清 pending；确认后才落盘。`init()` 启动 8 秒后回退残留 pending，并恢复 `enabled=true` 的配置。
- 修 `routes!(get, apply, confirm, disable)` 把三个 POST 折进同一 `MethodRouter` 导致的启动 panic；改为按 handler 分开注册。`release_220.sh --skip-ci` 现在会透传给 deploy。
- 前端内外网设置页新增 SQM 卡：WAN 上传 / LAN 下载、每包开销、固定参数、5 列状态表、倒计时确认与停止整形；状态表改固定列宽，760 下不再逐字换行。
- 220 实测：100Mbit apply 后两段 cake；65 秒未确认自动回退；确认落盘；Ostium 重启后恢复；disable 后回 `fq_codel`/`noqueue`。截图 `docs/design/audit-2026-12-16/sqm-{1440,760}.png`。限制：未做端到端吞吐测速。
- 收口提交 `202db4a6`：clippy 告警收敛（`Default` 派生、`collapsible_if`）、前端 Prettier 格式化；二进制 sha256 `6ce808d1f3fa99e1…`，已部署 220 并核对 `/api/version`、静态页资产 sha256 与回滚点。

### Wake-on-LAN（Wave 1）

- 新增 `landscape-webserver/src/system/wol.rs`：`wol.json` 设备表，`GET /api/v1/system/wol`、`POST /wol/devices`、`PUT/DELETE /wol/devices/{id}`、`POST /wol/devices/{id}/wake`；MAC 归一、重复 MAC 拒绝、配置原子替换。
- 唤醒用接口 IPv4 绑定 UDP socket，向该接口 `brd` 广播地址发 6 字节 `0xFF` + MAC 重复 16 次，共 102 字节，默认端口 9。
- 新增 `/wol` 页（网络组）：主列设备表 + 侧列 360px 新增/编辑表单，760 堆叠；表格百分比列宽，1440 / 760 均无横向溢出。
- 220 实测：四个广播接口可选；`br-lan` 设备唤醒返回 `192.168.5.255:9`，`tcpdump` 抓到 `UDP length 102`；`last_woken_at` 回填、删除归零。页面 E2E 跑通新增 → 编辑 → 删除 → 空状态；非法 MAC 返回 400。截图 `docs/design/audit-2026-12-16/wol-{1440,760}.png`。
- 终版二进制 65,373,184 B、sha256 `5bd262c3…`；220 `/api/version` `git=04a05cdca`、`web_index_sha256=7ed7e045…`，回滚点 `/root/.ostium/bak-deploy-04a05cdca-20261216-165749`。

### iperf3 + WAN 测速（Wave 1）

- 新增 `landscape-webserver/src/system/speedtest.rs`：`speedtest.json` 存端口、接口、开机自启、WAN 下载/上传/延迟 URL 与测速体积；路由挂 `/api/v1/system/speedtest`（`GET`、`PUT /config`、`POST /iperf3/install`、`POST /iperf3/server/start|stop`、`GET /iperf3/logs`、`POST /iperf3/run`、`POST /wan/run`）。
- iperf3 服务端用 `systemd-run --unit=ostium-iperf3-server --collect` 起临时 unit，绑定所选接口 IPv4，默认端口 5201；`init()` 延迟 8 秒按 `iperf3_autostart` 恢复，不做常驻 systemd unit。`start` 的 `autostart` 缺省为 false。
- 校验：端口 1024–65535、接口必须存在且有 IPv4、目标主机不以 `-` 开头、时长 1–60 秒、并发流 1–16、URL 仅 http/https、测速体积 1–100 MB。
- 客户端 `iperf3 -J` 解析 `end.sum_sent/sum_received`，输出 Mbps、重传、字节与秒数，支持 upload/download（`-R`）；WAN 用 curl 读 `%{speed_download}` / `%{speed_upload}` / `%{time_connect}`，上传用临时文件并删除，结果内存保留最近 5 条。
- 新增 `/speedtest` 页（网络组）：一张 12 栏卡内分服务端/客户端两段，两列表单列间 24、标签列 160；WAN 卡左结果右配置、下方历史表（表头 36 / 行 40）。初版 7/5 分卡造成左卡下 214px 空场，已合并单卡；1440 卡 1152×596、WAN 1152×316，760 卡 728×780、WAN 728×461，两档 `pageOverflow=false`。
- 220 实测：`br-lan` 启动后 `192.168.5.1:5201` 监听；本机下载 15,653.9 Mbps / 重传 0，上传 15,508.9 Mbps / 重传 0；WAN 25 MB 下载 54.2 Mbps、10 MB 上传 15.3 Mbps、延迟 1,372 ms；`stop` 后 5201 无监听。首次 WAN 调用遇 Cloudflare DNS 暂态解析失败，重试成功。
- 终版二进制 65,692,384 B、sha256 `7e085cc23800444f…`；220 `/api/version` `git=f6cf1d4e9`、`web_index_sha256=4f965ade19c6e414…`、`started_at=1797418053`，回滚点 `/root/.ostium/bak-deploy-f6cf1d4e9-20261216-184730`。截图 `docs/design/audit-2026-12-16/speedtest-{1440,760}.png`。

### WireGuard（Wave 1）

- 新增 `landscape-webserver/src/system/wireguard.rs`：固定 `wg0` hub，`wireguard.json` 与 `/etc/wireguard/wg0.conf` 均 0600；服务端私钥与对端私钥只留本机，列表接口不回传私钥。
- `GET /api/v1/system/wireguard`、`POST /install|up|down`、`PUT /config`、`POST /peers`、`DELETE /peers/{id}`、`GET /peers/{id}/config`；CIDR 前缀 8–30、监听端口 1024–65535、接口网段重叠、隧道地址重复均校验。
- 修改配置或增删对端时，若 `wg0` 已启动先 `wg-quick down`，写文件后再 `up`；失败恢复旧配置并重启旧接口。放行 LAN 用 `PostUp/PostDown` 做 IPv4 转发与 `MASQUERADE`，NAT 只针对隧道网段与所选 LAN 接口。
- 新增 `/wireguard` 页（网络组）：状态卡、服务端配置卡、对端表；1440/760 两档实拍无横向溢出，表头 36 / 行 40。
- 220 实测：`wg0` UP、`10.66.0.1/24`、UDP 51820、peer `10.66.0.2/32`；临时客户端 `ping 10.66.0.1` 3/3，`latest handshake=3s`，客户端侧 180 B / 92 B、服务端 360 B / 184 B；页面新增 `e2e-peer`（`10.66.0.3`）→ 导出含 `[Interface]`/`[Peer]` → 删除回到 1 条。截图 `docs/design/audit-2026-12-16/wireguard-{1440,760}.png`。
- 前端热替换到 `a97d1d4d5f8780a7…` / `index-C6mAshkW.js`，引用资产 200、孤儿 0、`started_at=1797426562` 不变。限制：`wg-quick@wg0` 未启用，整机重启不会自动拉起；未做跨公网真实手机/笔记本客户端验收。

### frp 客户端（Wave 1）

- 新增 `landscape-webserver/src/system/frp.rs` 与 `/frp` 页：只做 frpc，安装 `0.72.1`、生成 `frpc.toml`、注册 `ostium-frpc.service`，支持服务端地址/端口/传输协议/token 与 tcp/udp/http/https 代理增删改、启动/停止、日志。
- 校验：服务端地址不含空白/斜杠/控制字符，端口 1–65535，传输只 tcp/kcp/quic/websocket，token ≤256，代理名 1–64 且唯一，tcp/udp 远程端口唯一，http/https 必须有域名或子域。
- 更新入口沿用统一更新面板：无更新也可打开、可指定版本、带更新提醒开关；有更新时页头按钮显示版本徽标。
- 220 实测：临时 frps + python HTTP 目标，`curl http://127.0.0.1:18080/` 返回 200，frpc 日志 `login to server success` / `start proxy success`；页面新增代理 → 启动 → 停止 → 删除 E2E 通过。测试 frps、`frp.json`、`frpc.toml` 与 unit 已清理，frpc 二进制保留且服务 `disabled/inactive`。
- 截图 `docs/design/audit-2026-12-16/frp-{1440,760,update,update-badge}.png`；开关行宽屏/窄屏都紧贴标签，表头 36 / 行 40。限制：只做 frpc，frps 留外部。

### 抓包（Wave 1）

- 新增 `landscape-webserver/src/system/capture.rs`：按接口起一次 `systemd-run --unit=ostium-capture-<id>.service --collect` 的 tcpdump，`RuntimeMaxSec` 自动收尾，Ostium 重启不留无主进程；产物 `<id>.pcap` + `<id>.json`。
- 路由挂 `/api/v1/system/capture`：`GET`、`POST /start`、`POST /{id}/stop`、`GET /{id}/download`、`DELETE /{id}`；下载返回 `application/vnd.tcpdump.pcap` + `Content-Disposition: attachment`，空文件拒绝下载。
- 校验：接口必须在 `/sys/class/net`，过滤器 ≤200 字符、无控制字符、不以 `-` 开头且直接作为 argv 不经 shell，时长 10–3600 秒，备注 ≤80 字符；删除先停 unit 再 `remove_file`，不可逆。
- pcap 目录定为 `/var/lib/ostium/captures`：Debian tcpdump AppArmor 对 `$HOME` 点目录 `deny mrwkl`，最初放 `<LAND_HOME_PATH>/captures` 时 `Permission denied`；修正随 `5986b4a5` 部署。
- 新增 `/capture` 页（网络组）：开始抓包表单 + 抓包记录表，运行中 5 秒静默刷新；1440 表单卡 1152×157、记录卡 1152×131、表头 36 / 行 40，760 表单 728×421、表 728×77、行 41，两档 `pageOverflow=false`。
- 220 实测：`lo` + `icmp` 采集 8 秒、ping 5 次，产物 1,585 B、magic `d4c3b2a1`、约 97 条记录；下载头类型与文件名正确；删除后列表归零、目录清空、无残留 `ostium-capture-*` unit。截图 `docs/design/audit-2026-12-16/capture-{1440,760}.png`。
- 终版二进制 66,389,568 B、sha256 `d54abd8d153c7139…`，220 `/api/version` `git=5986b4a5c`；前端热替换 `index-CcWVmkc3.js` / `index-CtMpN1lR.css`。限制：无磁盘配额与并发上限；UI 运行中只显示停止，下载运行中的 pcap 可能未收尾。

## v26.2.0 — 2026-12-16

这一版给 Ostium 本体补上可验证的自更新通道：签名清单、stable/beta 双通道、无更新也能打开的面板、指定版本安装、两槽位原子替换、重启探活与失败自动回滚。

### 自更新后端

- 新增 `landscape-webserver/src/system/update.rs`，路由挂 `/api/v1/system/update`：`status`、`check`、`versions`、`install`、`rollback`、`job`、`settings`。
- 发布清单 `ostium-update.json` 固定 schema，Ed25519 验签后再下载；stable 取 GitHub latest 正式版，beta 取 prerelease；支持 `OSTIUM_UPDATE_MANIFEST_URL` 指向本地清单做测试。
- 安装下载到 `update/staging/<job>`，校验 size 与 sha256；备份当前二进制与 `static` 到 `update/backup/previous`，原子替换后重启 `ostium.service`，轮询 `/api/version` 比对 `started_at` 与目标版本；失败恢复备份并重启。
- 更新脚本改为在独立 `systemd-run` transient unit 中执行，避免 `systemctl restart` 把脚本自身随服务 cgroup 杀掉；失败路径清理 `install.lock`。

### 前端与界面

- 页头新增 `UpdateBadge`：有更新时主色按钮 + 圆点 + 版本号，点击打开面板并跳关于页；无更新也可打开。
- 关于页新增 `UpdatePanel`：当前版本、官方最新、更新通道、更新源、提醒开关、指定版本选择器、发布说明、任务进度与日志、检查 / 回滚 / 安装。
- 关于页版本号改为优先读后端 `current_version`，不再固定读构建期常量；`package.json` 版本同步到 26.2.0。

### 发布与验证

- 新增 `scripts/update_manifest.py`：按 tag 生成两架构清单并用 Ed25519 私钥签名；CI 从 `OSTIUM_UPDATE_SIGNING_KEY` 写临时私钥，生成 `ostium-update.json` 并随 Release 发布；`prerelease` 按 tag 是否含 `-` 判定。
- 220 实测：先在本地清单下验证指定 v26.2.0 安装成功（`started_at` 1797386961→1797386991）、回滚成功、构造 v26.2.1 清单但二进制仍为 26.2.0 时探活失败自动回退且清锁；随后清理本地测试源，改从 GitHub `v26.2.0` 正式 Release 检查与指定版本安装，`started_at` 1797393181→1797393196，`web_index_sha256` `f8f88620…`，回滚任务 success，提醒开关 false/true 往返实测。
- 实拍 `docs/design/audit-2026-12-16/update-panel-{1440,760}.png`：面板 620×425 / 453、6 行、无横向溢出、`pageerror=[]`。
- 构建 `ostium-webserver-x86_64` 65,032,768 B，sha256 `dcd092b1dbd7ff90f6a565ace15920006896d5afe5aa399ac3e4e906067dc07f`。

## v26.1.0 — 2026-12-15

这一版完成品牌层与运行时标识从 Landscape 到 Ostium 的迁移，并把发布产物、CLI 与安装目录统一到 Ostium 命名。当前不保留旧包名/旧资产名的双名兼容。

### 品牌与界面

- 前端品牌组件改为 `OstiumMark`、`OstiumSiderBar`、`Overview`，CSS 类改为 `.ostium-mark`。
- 关于页新增「上游项目 Landscape」区块，明确 Ostium 是 Landscape 的衍生项目、无隶属或背书关系；上游链接与署名保留。
- 界面中 `landscape.service`、`landscape_init.toml`、`/root/.landscape-router`、`landscape.local` 等可见文案改为 Ostium。

### 运行时迁移

- 配置目录默认 `/root/.ostium`，保留 `.landscape-router` 识别；`ostium.toml`、`ostium_init.lock`、`ostium_init.toml`、`ostium_db.sqlite`、`ostium_api_token` 均支持旧名回退。
- 服务单元改为 `ostium.service`，二进制安装名 `ostium-webserver`；应用单元改为 `ostium-app-*.service`，应用目录 `/root/.ostium/apps`。
- mDNS 主名为 `ostium.local`，继续应答旧 `landscape.local`；证书 SAN 同时包含新旧域名。
- Tailscale 默认 hostname 改为 `ostium`。
- 新增 `scripts/migrate_to_ostium.sh`：原地改目录、数据文件与单元名，不删除旧数据；支持 `--rollback` 整体回退到旧服务。

### 发布与安装链路

- Debian 包名改为 `ostium`，产物 `dist/ostium_<version>_<arch>.deb`；安装目录 `/usr/lib/ostium`、`/var/lib/ostium`。
- 命令改为 `ostium-hostnet`、`ostium-migrate`、`ostium-upgrade-check`；apt 守卫改为 `/etc/apt/apt.conf.d/99ostium-guard`。
- GitHub Release 资产改为 `ostium-webserver-<arch>` 与 `ostium-frontend-none-all`；GHCR 边缘镜像改为 `ostium-edge`。
- 构建脚本 `build_gnu.sh`、`build_musl_static.sh`、`build_server.sh`、`release_220.sh` 输出统一为 `output/ostium-webserver-*`。
- README / UPGRADE 的包名、命令、目录、数据库与备份文件名全部改为 Ostium；上游 lkit 安装器明确标注不适用于本仓库。

### 交付与验证

- 发布页：<https://github.com/yunyu697/ostium/releases/tag/v26.1.0>，含 9 个架构二进制、`static.zip`、`openapi.json`、`ostium_26.1.0_amd64.deb` 与 `SHASUM256sum.txt`。
- 220 原地完成迁移：`ostium.service` 与 3 个 `ostium-app-*` 全部 active，`/api/version` 为 `26.1.0`，旧 `landscape.service` 已 disable。
- 旧目录 `/root/.landscape-router` 已整体改名为 `/root/.ostium`；数据库仍是迁移前的 `ostium_db.sqlite`（651264 B），配置、token、init 锁同步改名。
- 前端静态热替换后 `index.html` sha 为 `1698d142…`，`started_at` 未变；`ostium.local` 与 `landscape.local` 双名均可解析。
- 登录页页脚改为「Landscape 衍生项目 · GPLv3 许可」，不再复用关于页的「上游项目 Landscape」文案；关于页的上游区块与无隶属说明保持原文。

## v26.0.1 — 2026-12-15

这一版把管理入口收回到标准端口，并补齐 Tailscale 远程访问开关。

### 面板与网关

- 面板默认端口从 `6443` 改为 HTTP `80` / HTTPS `443`，HTTP 自动 308 跳到 HTTPS；设置页可修改面板端口。
- 网关默认端口改为 HTTP `8080` / HTTPS `8443`，不再占用面板 80/443。
- 启用网关时校验面板运行态与保存态的 4 个端口，命中返回 `gateway.config.panel_port_conflict`，请求在写盘前被拒绝。

### Tailscale

- 设置新增「通过 Tailscale 访问 Ostium」，默认开启；旧 `profile.json` 缺字段也按开启处理。
- 管理白名单启用时，nft 放行 `tailscale0` 到面板 HTTPS 端口，不把整个 `100.64.0.0/10` 塞进白名单。
- Tailscale profile 的保存与启用会即时刷新管理白名单规则；另补「把自己宣告为出口节点」开关。

### 交付与验证

- release 二进制已在 220 重启后生效（包内仍为 `26.0.0` 构建，sha `2e25d57c…`；本次 tag 只进版本号与源码）。
- 220 实测：80 返回 308；网关默认 8080/8443；冲突提交 400 且配置 hash 未变；`100.64.18.19` 面板 200。
- 静态页热替换脚本修掉 `served/assets` 参数错位、`refs()` 多文件 grep 前缀与旧 bundle 未清。

## v26.0.0 — 2026-12-14

版本号从本版起改为「年份后两位 . 大更新 . 小更新」，详见 `VERSIONING.md`。自 `v0.29.3` 以来累计 339 个提交，这一版作为 2026 年的新基线。

### 控制面与数据面

- 多 scope 故障转移：scope 级 CIDR、成员重灌、按 scope 收窄发布、健康巡检与回落，默认策略改为自动。
- IPv6 对称切片：`rt6_lan_scope_map` 与控制面同时下发 v4/v6 两个家族；LAN IPv6 地址随布防下发。
- eBPF 逐入口规则命中计数与维护窗口丢包开关；v6 端口被 drop 时放行路由器自身 LAN IPv6。
- sing-box 补 DNS 入站 1054，并在 stop 时清理数据面。
- 修复无节点仍判定 `proxy_ready` 的假阳性。

### 应用层

- Docker 宿主生命周期补齐：部署、启用、禁用、卸载四个入口，卸载保留 `/var/lib/docker` 并清残留 socket。
- 应用详情按「设置 / 规则 / 配置文件 / 信息 / 日志」分区；规则、配置、修复建议不再挤在同一个长页。
- 应用管理按启用状态进入左侧导航；应用图标按各官方字形重绘，统一到界面风格。
- GeoIP 与 GeoSite 合并为「Geo 数据」；新增 DNS 服务商页。

### 界面与交付

- 全量界面自查：37 条路由 × 8 档视口共 332 张截图，收掉 1024 常驻侧栏、移动宽表只露两列、390 拓扑裁切等问题。
- 全站 M3 / HIG 收口：浅色强调色与三级文字对比度、44px 触控命中区、33 个页面补 `h1`、长值换行。
- 应用详情逐页复检：页头动作归组、面包屑补「应用 › 所属应用」、窄屏配置卡名称与说明计数不再裁字或叠字。
- 设置页支持品牌背景与 5 套强调色；登录背景重新接入。
- 进度与审计入口统一到 `docs/design/PROGRESS.html`。

## v0.29.2 — 2026-12-01

这一版解决三件事：一个应用能存多份配置并随时切当前生效的那份；导入的旧配置启用后不会再因为组名对不上把 mihomo 打死；全站配色收敛成一套可切换的 M3 方案，紫只留一支可选。

### 应用层

- `AppProfile` 新增 `imports`（配置库，可多条）与 `active_import`（当前生效条目 id）；只有当前条目参与编译，旧的单条导入会在首次加载时迁移成库里的第一条并置为当前。
- 新增 `active_imported()` 取当前条目，`compile.rs`、`singbox.rs` 的编译入口统一走它。
- 新增 `remap_rule_target()`：导入配置里的规则如果指向本条配置自带、但被 Ostium 替换掉的策略组（如 `PROXY`、`AI`），编译时改写为自动选择组 `PROXY_GROUP` 并推一条 warning；同时支持 `MATCH,出口` 两段式。
- 新增单测 `imported_rules_aiming_at_missing_groups_fall_back_to_auto`，含 `MATCH,PROXY` 断言。

### 界面

- 应用抽屉「高级 · 导入」改成配置库：卡片列表显示文件名、行数、体积、来源与「当前」标记，可切换当前、重命名、删除、拖拽或粘贴新增多份。
- 库上方写明语义：只有标「当前」的那份会被编译进配置，切换后需「保存并启用」才生效。
- 全站 M3 配色统一为五套（航道蓝 / 松绿 / 靛青 / 琥珀 / 紫罗兰），默认航道蓝，紫不再默认；旧存档里的 `green` / `graphite` 自动映射到新方案。
- 圆角收敛为四档令牌（控件 12 / 卡片 16 / 大块 20 / 胶囊 999），tabs 轨道、标签、各类小片统一到同一套，清掉 Naive 默认的 3px 直角。

## v0.29.1 — 2026-12-01

规则包从“批量改一遍”变成真正的持久配置：包级默认出口落在后端模型里，包内规则可以留空跟随本包，也可以单条覆盖。

### 应用层

- `CustomRuleSet` 新增 `target`（包级默认出口，可空）；`CustomRule.target` 改为可空，留空表示跟随所属规则包。
- mihomo 与 sing-box 两条编译链统一按「单条出口 → 包出口 → 自动选择」解析；`IP-CIDR` 的 `no-resolve` 后缀保持不变。
- 新增单测 `pack_target_applies_to_rules_without_own_target`，覆盖包级继承、单条覆盖和 `no-resolve` 组合。

### 界面

- 规则包的“本包默认出口”下拉直接写入 `pack.target` 并落盘，不再遍历规则逐个改值。
- 规则出口下拉清空后显示“跟随本包”；包内有单独指定出口的规则时提示“N 条已单独指定，不受影响”。
- 保存时不再把未设出口的规则静默改成“代理”，统一交给后端按包级出口兜底。

## v0.29.0 — 2026-11-30

这个版本我把界面统一到 Material 3，同时把 Debian 交付链路补齐了。界面部分不再是“逐页修样式”，而是用一套卡片令牌和详情结构把全站收口；交付部分从“手工 install.sh”推进到可声明的 `.deb`、apt 升级提示和可验证的数据迁移。

### 界面

- 全站卡片统一为 16px 圆角、无深色描边，靠 surface / elevation 分层；浅色和深色主题分别使用偏主题色的卡片底色。
- 静态映射、DNS、ACME、设备、IPv6 PD、GeoIP/GeoSite、Docker、证书弹窗、分流追踪、拓扑关系卡全部改用共享 `.m3-detail-*` 结构，清掉了残留的 `n-descriptions`。
- 修复桌面与 390 窄屏的多处布局问题：配置目录滚动常驻、登录输入框对比度、表格圆角、证书弹窗单列、移动端页签。
- 设备卡固定为“所属网络 / 标签 / 备注”三行摘要，空值显示 `—`；390 下两张卡高度一致。
- Docker 顶部服务状态卡压成横向状态条，减少无效留白。
- 导航栏新增单一“应用”入口，内置 mihomo、sing-box、Tailscale 目录，默认关闭、显示未安装；本期先做入口和状态目录，安装与启停接口尚未接入。

### Debian 交付

- 新增 `scripts/build_deb.sh`，支持动态链接包和静态 musl 包两种构建方式。
- 动态包用 `dpkg-shlibdeps` 从实际二进制生成 `Depends`，不再手写库版本；静态包只声明 `iproute2`。
- `preinst` 检查 Linux 内核 >= 6.12 和 `/sys/kernel/btf/vmlinux`，不满足直接拒绝安装，避免装完才在启动时崩。
- 新增 apt hook：检测到 `base-files` 候选版本跨 Debian 大版本时输出警告并写入 `/run/landscape/upgrade-warning`，不阻塞安全更新。
- 安装后不会自动接管宿主网络。已有 `/var/lib/landscape-hostnet/state` 时才重启服务；全新机器需要先执行 `landscape-hostnet takeover`。
- 新增 `landscape-migrate export/import/verify`：默认用 SQLite online backup 做不停机快照，强制携带 `landscape_init.lock`，导入前自动备份当前数据库。

### 升级与迁移

- 同 Debian 大版本内的 `apt upgrade` 视为低风险；跨大版本升级会收到 apt 提示。
- 跨版本不推荐原地硬升。优先在新机器安装同版本 Ostium，导入迁移包，再重新执行网络接管。
- `landscape_init.lock` 必须随包迁移。删除它且没有 `landscape_init.toml` 会清空已有配置。
- `/var/lib/landscape-hostnet` 不迁移。新机接口名可能变化，必须重新 takeover 并核对 WAN/LAN 映射。

### 已知限制

- 应用入口目前只有目录和未安装态，mihomo / sing-box / Tailscale 的安装、启停、配置写入还没有后端接口。
- 静态 musl `.deb` 的构建脚本已就绪，但当前构建环境缺少 zig / cargo-zigbuild，尚未产出正式静态包。
- Debian 14 尚未实测；Debian 13.x 是当前支持基线。
- 应用层升级检测还没有接进 Web UI，apt hook 和 `landscape-upgrade-check` 是当前的提示入口。

