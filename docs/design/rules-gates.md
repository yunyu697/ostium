# AGENTS.md 硬句 → 闸 对照表

> 由 `python3 scripts/rule_gates.py --md` 从 `rules-gates.tsv` 与 AGENTS.md 生成，别手改。
> 状态：有闸（全部判据都有闸/测试，可解析）/ 部分（部分分句有闸，未覆盖写在 note）/ 无闸待补（缺口）/ 人工（必须人判）/ 已废。

| 行 | ID | 状态 | 闸 | 硬句 |
| --- | --- | --- | --- | --- |
| 4 | R-05d8223a | 人工 | — | > **每轮任务开始必须先完整读一遍本文件；收尾时逐条对照勾选。** |
| 5 | R-bc77dc08 | 人工 | — | > 与本文件冲突的旧实现、旧截图、旧口头结论一律以本文件为准；需要变更规则时，先改本文件再改代码。 |
| 11 | R-22008beb | 人工 | — | - 同时适用于浅色/深色主题与各皮肤；不得只为当前皮肤做一套。 |
| 15 | R-50b96605 | 有闸 | script:scripts/check_ui_rules.py | 1. **度量严守**：间距、圆角、控件高、字号只取 §7 与 `docs/design/ui-control-baseline.md` 的档位，设计稿与实现同读一套数；不得为某页临时造值。凡"量出来"的结论必须附读数（… |
| 22 | R-e2f23c25 | 人工 | — | 1. 每个应用必须使用**官方品牌图形**重绘，不得自创几何符号、不得拿首字母代替。 |
| 26 | R-937f462e | 有闸 | script:scripts/check_ui_rules.py | 5. 官方图形来源必须可追溯，写进组件注释或本文件： |
| 31 | R-2c3ea795 | 人工 | — | 6. 新增应用先取官方 SVG，再重绘；找不到官方图形时先说明，不得用近似图形冒充。 |
| 40 | R-68af02c9 | 有闸 | vitest:src/lib/apps/update_panels.test.ts:manual+check+always+opens+update+panel | - 有更新：提示“发现新版本 x（当前 y）”；无论是否支持、是否有更新，**手动点都必须打开更新面板**，不能只弹一句提示。 |
| 43 | R-5798c6b8 | 有闸 | vitest:src/lib/apps/update_panels.test.ts:every+update+panel+shows+the+five+fields test:landscape-webserver:adguard_releases_expose_github_source test:landscape-webserver:frp_releases_expose_github_source | 4. 更新面板以 mihomo 内核面板为模板，按应用实际能力增减项目。所有面板必须包含：**当前版本、官方最新版本、更新源、指定版本选择器、更新提醒开关**。 |
| 51 | R-866891ff | 有闸 | vitest:src/lib/apps/update_panels.test.ts:checking+locks+button+and+blocks+duplicate+clicks | 7. 检查期间按钮进入 loading，禁止重复点击；超时或失败给出可读错误。 |
| 52 | R-469a12d1 | 人工 | — | 8. 页头按钮与图标按钮必须同高、同圆角、同内边距；不允许“有的有轮廓、有的没轮廓”。 |
| 58 | R-c8c38162 | 部分 | vitest:src/lib/apps/status.test.ts:missing+status+reads+render+dash+not+zero vitest:src/lib/apps/status.test.ts:status+cards+show+dash+for+missing+main+values | 3. 主值缺失显示 `—`，不得把缺失值伪装成 `0` 或空字符串。 |
| 64 | R-33fa675a | 人工 | — | 1. 同一页面只允许一套页签，禁止顶部一套、正文再一套。 |
| 65 | R-2183bc79 | 无闸待补 | — | 2. 选中态只有一种方案：**选中 = primary-container 底 + primary 文字；未选中 = 透明底 + 中性文字**。禁止有的页签“白底浅蓝字”、有的“浅蓝底白字”混用。 |
| 66 | R-b751b965 | 无闸待补 | — | 3. 所有页签同高、同圆角、同左右内边距、同字重；选中态不得改变尺寸造成跳动。 |
| 67 | R-0c047405 | 人工 | — | 4. 页签外框/分隔线与内容区左边缘对齐；不允许页签容器比内容宽或窄。 |
| 74 | R-1b04da42 | 无闸待补 | — | 1. 同一区域按钮必须统一“有轮廓”或“统一无轮廓”，不得混排。 |
| 75 | R-0b6f2d53 | 无闸待补 | — | 2. 主按钮、次按钮、图标按钮的高度、圆角、字号、水平内边距取自同一组件，不允许页面内写死第二套。 |
| 79 | R-5218bd71 | 人工 | — | 6. 设置项之间用统一分隔线与统一垂直间距；说明文字不得挤压开关。 |
| 84 | R-5808ec2e | 人工 | — | > `docs/design/ui-control-baseline.md`。任何 UI 改动开工前必须先读该文件，收尾按“现状”列核对； |
| 87 | R-28cb16e9 | 有闸 | script:scripts/check_ui_rules.py | 1. 所有页面使用同一套间距 token；禁止 `margin/padding` 随手写数字导致 2px、4px 漂移。 |
| 88 | R-7fbaf27c | 人工 | — | 2. 同一层级左边缘必须对齐：页头标题、状态卡、页签、正文卡片、列表项左边缘共线。 |
| 89 | R-74d0b1c2 | 有闸 | script:scripts/check_ui_rules.py | 3. 卡片、列表项、输入框、页签使用同一圆角档位；同类元素圆角必须一致。 |
| 90 | R-c4ae0bd7 | 人工 | — | 4. 卡片宽度由内容决定：按 12 栏跨 5/6/7/12，禁止“比较空就一律半宽”，也禁止把两列写死成 566/566。12 栏只给确实需要横向展开的内容（4 张背景图、4 个滑杆、双列表单）；单列短表单不拉满整行。 |
| 91 | R-70ce744c | 人工 | — | 5. 同一行卡片高度按各自内容，顶部对齐；不得为凑等高把空白拉进短卡。 |
| 94 | R-2fa5a2e2 | 人工 | — | 8. 窄窗口必须单独验收：侧栏折叠、按钮轮廓统一、分隔线对齐、边距不被压缩、文字不截断、开关不变形。 |
| 95 | R-ee98c0ed | 有闸 | script:scripts/check_ui_rules.py | 9. 表格密度只按行内容判定：单行 40、表头 36、真实主副两行 56；禁止 32/33/45/59 等 padding 凑出来的行高。副文本与相邻列重复时删副文本，不得抬成 56。单元格左右内距统一 12；窄窗口只允… |
| 96 | R-1eff5fb4 | 有闸 | script:scripts/check_ui_rules.py | 10. 页面是纵向滚动内容，卡片不得被 flex 压缩：`.pg-page` 的直接子项必须 `flex: 0 0 auto`，卡片高度随内容增长。禁止用 `overflow: hidden` 把超出内容裁掉；发现内容被… |
| 97 | R-f9091e00 | 无闸待补 | — | 11. 页头与状态卡的动作按钮统一 32 高点击区；`text` 型危险按钮只用于表格行内操作，不得放页头/状态卡做成 13 高点击区。 |
| 102 | R-94a25d35 | 人工 | — | 2. 展开态分组标题、子项、分隔线的左右缩进必须统一；不允许有的分组有边框、有的没有。 |
| 104 | R-d2ff5bd9 | 无闸待补 | — | 4. 侧栏每一项都可点击进入对应页面；当前项高亮必须持续，不能点完就消失。 |
| 105 | R-42ced2d9 | 无闸待补 | — | 5. 窄窗口不得出现横向滚动、按钮被裁切、图标与文字错位。 |
| 109 | R-9f737b2c | 无闸待补 | — | 1. 页签、筛选、开关等选中态必须在点击后保持，刷新页面后按路由/参数恢复。 |
| 110 | R-09b98c04 | 无闸待补 | — | 2. 任何“点击后高亮消失”都视为缺陷，不允许用“点击即跳转”解释。 |
| 111 | R-c750c147 | 部分 | vitest:src/lib/apps/update_panels.test.ts:loading+states+show+text+and+spinner+or+skeleton | 3. 加载态必须有明确文案与骨架/ spinner，不允许长时间白屏或永久“正在读取…”。 |
| 112 | R-6ccd5f0f | 有闸 | vitest:src/lib/apps/status_contract.test.ts:backend+status+fields+are+visible+in+app+detail | 4. 后端已返回的状态必须在前端可见；前后端状态不一致时以修复前端请求/时序为先，不得只改文案。 |
| 113 | R-d6fb2a73 | 人工 | — | 5. 未获明确指令，不得改既定交互、动效、信息层级。 |
| 127 | R-ab2924dc | 人工 | — | 3. 逐条对照本文件勾选，未做到的不允许说“已统一”。 |
| 128 | R-b011e01f | 人工 | — | 4. 构建、单测、部署、实机验证按项目既有流程执行；UI 验收必须用真实运行页面截图，不用设计稿或拼图冒充。 |
| 129 | R-12165094 | 有闸 | gate:docs | 5. 收尾更新进度文档与踩坑台账，记录时间、任务、条目号；改了 `docs/design/PROGRESS.md` 必须同轮跑 `python3 scripts/render_progress.py` 并把 `PROGR… |
| 130 | R-a2460268 | 人工 | — | 6. 应用路线进度只写 `docs/design/PROGRESS.md` §1.2；每轮改状态，不另起清单。一个 Wave 的代码、测试、文档全部提交后打 annotated tag `wave-N`，工作区未提交或验… |
| 132 | R-fd5a7dcc | 无闸待补 | — | 8. 平台层（服务外壳 / Compose / 备份）只走 `/api/v1/platform/*`；状态必须来自 `systemctl`、`docker compose ps`、真实文件体积与 sha256，不得用前端… |
| 133 | R-d9761c97 | 有闸 | script:scripts/check_rule_static.py | 9. 提交前钩子只在本机生效：新克隆或新机器必须先 `git config core.hooksPath .githooks`，否则 `tools/audit.py` 根本不会跑。钩子探测解释器按 `python3 → … |
| 134 | R-47cf9817 | 有闸 | script:scripts/check_rule_static.py | 10. 门禁矩阵必须覆盖到**每个会跑测试的包**：`test-core-engine`=`cargo test --locked -p landscape-core`、`test-daemon`=`cargo test… |
| 160 | R-7aeadcbf | 有闸 | vitest:src/lib/apps/tailscale_access.test.ts:tailscale+panel+access+defaults+on+and+switches+off test:landscape-webserver:tailscale_panel_access_defaults_on_and_follows_the_profile test:landscape-webserver:management_access_script_drops_tailscale_allow_when_disabled | - 设置中必须有“通过 Tailscale 访问 Ostium”，默认勾选；关闭时撤销对应管理面放行。 |
| 161 | R-50af201c | 无闸待补 | — | - 运行态、节点身份、网络与对端信息必须来自真实 CLI/API，不伪造在线状态。 |
| 162 | R-64e4aceb | 有闸 | test:landscape-webserver:tailnets_come_from_tailscale_switch_list_json | - 必须支持多个已登录 tailnet：账号列表来自 `tailscale switch --list --json`，不得在 profile 里复制多份 auth key；切换走 `tailscale switch <… |
| 168 | R-6aa786fb | 有闸 | test:landscape-webserver:health_requires_active_unit_and_open_ports test:landscape-webserver:installed_requires_dpkg_install_ok | - 健康 = unit active 且声明端口可连；`installed` 取 `dpkg -s` 的 `Status: install ok installed`，不得只看 unit 存在。 |
| 169 | R-1f4c5eb5 | 有闸 | test:landscape-webserver:project_names_are_strict test:landscape-webserver:compose_projects_live_under_home_compose | - Compose 项目目录固定 `LAND_HOME_PATH/compose/<name>`；名称只允许字母、数字、下划线、短横线（1–32）；保存前必须 `docker compose config -q`，失败不… |
| 170 | R-75be5cf0 | 人工 | — | - Compose 模板（netdata / Home Assistant / Zigbee2MQTT / ESPHome）只是新建时的 YAML 起点，不替用户编配置；模板可写 `open_port` 到项目旁 `os… |
| 171 | R-05fae775 | 有闸 | vitest:src/lib/composeTemplates.test.ts:netdata+uses+fixed+external+link+and+default+mirror+image | - netdata 不走 Debian apt 预设（trixie 无包），固定用 Compose 外链；默认镜像走 `docker.m.daocloud.io/netdata/netdata:stable`（上游 `n… |
| 173 | R-beec9203 | 有闸 | test:landscape-webserver:workload_action_maps_up_down_restart_commands vitest:src/lib/platform/compose_rules.test.ts:actions+and+delete+confirmation+copy | - Compose 启停只做 `up -d --remove-orphans` / `down` / `restart`；删除项目必须停容器并不可逆移除目录，界面二次确认写明“不进回收站”。 |
| 180 | R-8fa1c832 | 有闸 | test:landscape-webserver:config_revision_baseline_is_created_only_when_list_is_empty test:landscape-webserver:config_revision_download_is_read_only_attachment | - 快照创建是只读导出，不得改运行中的 DB / 运行态；首次列表可自动留一份 `baseline`，不得每次刷新重复创建。 |
| 181 | R-67cbaf06 | 有闸 | test:landscape-webserver:config_revision_restore_orders_validate_backup_write test:landscape-webserver:restore_snapshot_is_staged_and_leaves_backup | - 恢复必须先校验快照可导入，再自动创建 `pre-restore <id>` 当前配置快照，最后写 `ostium_init.toml` 并移除新旧初始化锁；接口返回 `restart_required=true`，由… |
| 182 | R-d7fcd55c | 部分 | test:landscape-webserver:invalid_session_id_is_rejected | - 坏快照、缺失快照、路径穿越 id 必须在写任何文件前拒绝；恢复失败不得留下半写入的初始化文件。 |
| 184 | R-751bedca | 无闸待补 | — | - 设置页入口固定在「数据」组，卡内动作顺序为查看 → 与当前对比 → 下载 → 恢复；恢复必须二次确认并说明“重启后生效”。 |
| 189 | R-85bd004c | 部分 | test:landscape-webserver:session_roundtrip_uses_private_files test:landscape-webserver:heartbeat_extension_is_capped | - 会话落 `LAND_HOME_PATH/safe-mode/session.json`，基线落同目录 `<id>.toml`，目录 `0700`、文件 `0600`；确认时限 60 秒，心跳每次续到“现在 + 60 … |
| 190 | R-44635a03 | 部分 | test:landscape-webserver:watchdog_timeout_restores_baseline_without_ostium_process test:landscape-webserver:watchdog_script_contains_rollback_contract | - 超时回滚不能依赖 Ostium 进程：应用前必须先用独立 systemd transient unit 起看门狗脚本，脚本自己 `mkdir` 锁保证同一会话只有一个；到达 `expires_at` 仍未确认时写回基… |
| 191 | R-f2e0fe71 | 有闸 | test:landscape-webserver:watchdog_lock_dir_is_exclusive test:landscape-webserver:watchdog_script_contains_rollback_contract | - 看门狗在服务启动后由 `resume_on_start` 重新拉起；重复启动的那个因锁目录已存在直接退出，不得出现两个看门狗同时回滚。 |
| 193 | R-7db38f7a | 有闸 | test:landscape-webserver:rollback_action_cancels_armed_without_restart_and_restores_applied test:landscape-webserver:rollback_to_baseline_restores_baseline_and_clears_session | - `armed` 状态取消只清会话、不重启；`applied` 状态回滚必须先写回基线再请求重启。非 Linux 环境不提供自动重启，接口直接拒绝，不得假装成功。 |
| 194 | R-851cb3e2 | 部分 | test:landscape-webserver:invalid_session_id_is_rejected | - 会话文件损坏、id 不合法、快照缺失都必须在写任何初始化文件前拒绝；基线写入失败时不得留下半写入的 `ostium_init.toml`。 |
| 198 | R-65d0ec8a | 部分 | test:landscape-webserver:manifest_rejects_bad_sha_and_unknown_arch test:landscape-webserver:signing_payload_is_stable test:landscape-webserver:signature_matches_release_script_payload | - 更新源固定 `github.com/yunyu697/ostium`；stable 取 latest 正式版，beta 取 prerelease，清单文件 `ostium-update.json` 必须带 Ed255… |
| 199 | R-816294bc | 有闸 | vitest:src/lib/apps/update_panels.test.ts:update+check+reads+server+cache+and+panel+opens+without+update | - 检查更新只读服务端缓存；无更新时“检查更新”也必须打开面板，面板含当前版本、最新版本、通道、更新源、指定版本选择器、提醒开关与任务进度。 |
| 201 | R-b898c269 | 有闸 | test:landscape-webserver:update_script_replaces_two_slots_atomically_in_order | - 安装必须两槽位原子替换：下载到 staging → 校验 size/sha256 → 备份当前二进制与 static → 替换 → `systemctl restart ostium.service` → 轮询 `/… |
| 202 | R-971197c9 | 无闸待补 | — | - 更新脚本必须跑在独立 systemd transient unit 中，不能留在 `ostium.service` 的 cgroup，否则 restart 会把脚本自身杀掉；失败路径必须清 `install.lock… |
| 204 | R-1b5c184b | 有闸 | script:scripts/check_rule_static.py | - 手工 220 发布只走 `scripts/release_220.sh`；门禁通过后也必须把源码重新同步到构建副本 `~/landscape-build` 再编译，不能只依赖门禁脚本，因为门禁在仓库内跑，不会同步副本… |
| 205 | R-6bb89386 | 有闸 | script:scripts/check_rule_static.py | - 发布脚本必须同时构建并上传前端：先 `build_webpage.sh` 生成 `output/static`，`deploy_220.sh` 必须带 `--web`。只换二进制会让 `web_index_sha25… |
| 206 | R-c59dad9b | 有闸 | fn:check_host_disk | - 构建盘必须自限体积：`ostium-build` 的 `ext4.vhdx` 只能是**动态盘**，不允许固定大小（固定盘按虚拟容量满额占用宿主机，2026-12-20 曾以 251 GB 写爆 E 盘，并让 `--… |
| 207 | R-a39a388c | 人工 | — | - vhdx 默认只长不缩，但**可在线回收**：`scripts/wsl_disk_guard.ps1 -Maintain` 走「`diskpart` → `attach vdisk readonly` → `comp… |
| 208 | R-354eaaf9 | 有闸 | script:scripts/check_rule_static.py | - 构建副本只留一份：`~/landscape-build` 是发布构建树，`~/ostium` 不得再做第二份 `target`（历史上两份 target 合计 240 GB）。需要试验就先 `rm -rf` 旧 ta… |
| 212 | R-1eda8ca5 | 有闸 | test:landscape-apps:default_port_avoids_system_package test:landscape-apps:defaults_are_conservative test:landscape-apps:out_of_range_port_falls_back test:landscape-webserver:zerotier_port_conflict_guard_detects_bound_tcp_and_udp | - 默认控制端口 9994，避开系统包 9993；端口变更与启用时必须做冲突校验。- 设置包含：网络 ID 列表、控制端口、使用公网地址、接管默认路由、允许下发 DNS、通过 ZeroTier 访问 Ostium。 |
| 213 | R-5a141dfb | 有闸 | test:landscape-apps:invalid_network_is_dropped_with_warning test:landscape-apps:duplicate_network_is_joined_once test:landscape-apps:every_join_is_followed_by_explicit_flags test:landscape-apps:sync_diff_joins_missing_and_leaves_extra test:landscape-apps:invalid_and_duplicate_network_ids_never_emit_commands | - 必须支持同时加入多个网络：网络 ID 一行一个，保存后按列表 leave 清单外、join 清单内，并为每个网络写四项权限开关；非法或重复 ID 不入库。 |
| 215 | R-3fc0ad4f | 有闸 | test:landscape-webserver:zerotier_network_row_uses_port_device_name_and_never_hardcodes_zt0 | - 网络列表显示：名称、网络 ID、状态、分配地址、网卡、MTU、DHCP；网卡取 `portDeviceName`，不得写死 `zt0`。 |
| 217 | R-165eadda | 人工 | — | - 应用图标必须是官方 Media Kit 图形重绘，不得使用六边形+Z。 |
| 223 | R-89b6b42b | 部分 | test:landscape-webserver:enforces_cidr_prefix_port_range_and_unique_peer_ip | - 接口地址必须为 IPv4 CIDR（前缀 8–30），不得与现有网卡网段重叠；监听端口 1024–65535；新对端隧道地址必须在接口网段内且不重复。 |
| 224 | R-80c3d93b | 无闸待补 | — | - 新增对端前必须先保存客户端连接地址；新增时生成密钥对并分配下一个可用地址，客户端 `.conf` 只展示一次，可复制带走。 |
| 231 | R-bcf53d81 | 部分 | test:landscape-webserver:initial_config_pins_loopback_5353_and_3000 | - 不替代内置 DNS。53 永远归 Ostium；AdGuard 固定 `127.0.0.1:5353`（DNS）与 `127.0.0.1:3000`（Web），不得监听 `0.0.0.0`，不得占用 53/80/44… |
| 232 | R-3f1a70f0 | 部分 | test:landscape-webserver:rejects_upstream_pointing_at_builtin_dns | - 只做可选「过滤上游」：内置 DNS 按 scope 决定出口与 mark，查询再送 5353；AdGuard 上游必须是 Ostium 的外部上游，禁止指向 `127.0.0.1:53` 或 `<LAN IP>:53… |
| 233 | R-db7c80c5 | 无闸待补 | — | - 过滤开关默认关闭；开启前必须探测 5353 可解析，失败不允许保存。单次查询超过 300 ms 或 SERVFAIL 必须立即回退直连上游。 |
| 234 | R-98432ae6 | 无闸待补 | — | - AdGuard 缓存默认关闭；若开启，scope 切换与失效切换时必须调用 `POST /control/cache/clear`，失败只记日志、不阻断切换。 |
| 236 | R-6ae6919a | 无闸待补 | — | - 更新/降级走指定版本：下载 → 校验 → 备份 → 原子替换 → 重启 → `--version` 校验，失败回滚；不得在页面上只留「升级到最新」。 |
| 242 | R-4b0349ea | 有闸 | test:landscape-webserver:parses_apt_madison_and_candidate test:landscape-webserver:versions_only_come_from_apt_cache_madison | - 安装与版本只认 Debian apt：安装包 `mosquitto`、unit `mosquitto.service`；版本源展示 apt 源地址，指定版本必须是 `apt-cache madison` 真实存在的版… |
| 243 | R-23ddcd20 | 无闸待补 | — | - 托管配置固定 `/etc/mosquitto/conf.d/ostium.conf`，不覆盖发行版主配置；`persistence_location` 由 Debian 主配置提供，托管片段不得重复写。密码库固定 `… |
| 244 | R-61446d12 | 有闸 | test:landscape-webserver:enforces_port_range_bind_whitelist_and_anonymous_guards | - 监听端口只允许 1024–65535，并避开面板、DNS 与 AdGuard 端口；绑定只允许 `0.0.0.0` 或 `127.0.0.1`。关闭匿名访问前必须至少有一个密码用户；删除最后一个用户时若匿名已关闭必须… |
| 245 | R-7eb68781 | 无闸待补 | — | - 保存配置先写临时文件再原子替换；服务运行中保存会重启，重启失败必须恢复旧配置并重启旧端口。安装、指定版本更新/降级失败必须尝试回滚原版本。 |
| 247 | R-59723706 | 有闸 | vitest:src/lib/apps/mosquitto_rules.test.ts:header+order+and+update+panel+fields | - 页头操作顺序同 §3：刷新 → 检查更新 → 启动/停止；状态卡只放安装、日志与卸载。更新面板必须有当前版本、最新版本、更新源、指定版本选择器、更新提醒开关；无更新也能打开，清空选择器装最新版。 |
| 254 | R-6b13604d | 有闸 | test:landscape-webserver:parses_apt_madison_versions test:landscape-webserver:fail2ban_versions_only_come_from_apt_cache_madison | - 安装与版本只认 Debian apt：包 `fail2ban`、unit `fail2ban.service`；指定版本必须是 `apt-cache madison` 真实存在的版本，安装/降级失败回滚原版本。 |
| 256 | R-cb81df26 | 部分 | test:landscape-webserver:renders_three_fixed_jails_with_ports_and_independent_switches | - 固定三条 jail：`sshd`（22）、`ostium-auth`（80/443，含 Ostium 面板登录与门户上游登录失败）、`mosquitto-auth`（1883）；每条可独立启停，默认开启，任意一条配置… |
| 257 | R-c9acaaed | 部分 | test:landscape-webserver:formats_auth_log_line_sanitized | - Ostium 登录失败与门户上游登录失败（`POST` 路径含 `login` 的 401/403）写 `/var/log/ostium/auth.log`，单行 `YYYY-MM-DD HH:MM:SS ostiu… |
| 259 | R-7b137cb9 | 有闸 | test:landscape-webserver:default_ignoreip_covers_loopback_and_rfc1918_only | - `ignoreip` 默认包含 loopback 与 RFC1918，避免管理员从局域网被锁在门外；禁止把 `0.0.0.0/0` 加入忽略表。Tailscale CGNAT `100.64.0.0/10` 未默认忽… |
| 265 | R-4f0e0557 | 有闸 | test:landscape-webserver:portal_router_does_not_mount_spa_apps_paths test:landscape-webserver:portal_root_redirects_to_trailing_slash | - 门户页固定 `/portal`，反代固定 `/portal/<id>/`；不得占用 SPA 的 `/apps`、`/apps/{kind}`，根路径 `/portal/<id>` 只做 307 到带斜杠路径。 |
| 266 | R-3a7ae94f | 有闸 | test:landscape-webserver:portal_registry_path_and_id_rules_and_port_conflict | - 登记表落 `LAND_HOME_PATH/platform/portal.json`；`id` 只允许小写字母、数字与短横线，建后不可改；端口不得与已登记应用冲突。 |
| 268 | R-785e2518 | 有闸 | test:landscape-webserver:portal_auth_rejects_missing_bad_expired_cross_app_and_reused_ticket test:landscape-webserver:portal_ticket_is_exchanged_for_a_scoped_cookie | - 鉴权固定两段：一次性票据 60 秒 → 303 换 8 小时 HttpOnly Cookie `ostium_portal_<id>`（`Path=/portal/<id>/`、`Secure`、`SameSite=… |
| 269 | R-f639e13f | 有闸 | test:landscape-webserver:portal_proxy_limits_and_client_policy_are_wired test:landscape-webserver:portal_proxy_rejects_body_over_thirty_two_mib test:landscape-webserver:portal_client_does_not_follow_upstream_redirects test:landscape-webserver:rewrite_location_adds_the_portal_prefix test:landscape-webserver:set_cookie_path_is_scoped_to_portal test:landscape-webserver:location_is_rewritten_to_portal_prefix | - 上游 3xx 必须原样返回：反代客户端 `redirect` 策略固定 `none`，只改写 `Location` 与 `Set-Cookie` 的 Path；禁止服务端替浏览器跟跳。请求体上限 32 MiB、上游超… |
| 270 | R-dbdae0cc | 无闸待补 | — | - 直连模式只登记入口、不接管登录；上游只监听 `127.0.0.1` 的应用必须用代理模式。健康只看端口可连，不得把 TCP 通当成应用可用。 |
| 275 | R-f6c30543 | 部分 | test:landscape-webserver:nft_script_blocks_mac_and_addresses_but_not_management test:landscape-webserver:empty_controls_still_rebuild_empty_table | - 管控只阻断 `forward`，不改 `input`：被暂停、隔离或时间表窗口外的设备仍必须能打开 Ostium 管理页；不得用全局断网或改管理端口实现。 |
| 276 | R-67b083bd | 部分 | test:landscape-webserver:fixed_pause_deadlines_are_exact test:landscape-webserver:tomorrow_deadline_lands_on_next_local_midnight | - 四种模式固定为 `pause` / `isolate` / `schedule` / `quota`，同一设备只能有一条控制，模式之间互斥。暂停必须带时长（30 分钟、1 小时、到明天本地零点），隔离无到期需手动恢复… |
| 277 | R-33667fc2 | 有闸 | test:landscape-webserver:schedule_window_is_half_open_and_rejects_out_of_range_minutes test:landscape-webserver:schedule_window_handles_same_day_and_cross_midnight test:landscape-webserver:schedule_rejects_empty_or_equal_windows | - 时间表语义是“允许上网窗口”，不是“暂停窗口”：只有落在 `days`（0=周一…6=周日）与 `[start_minute, end_minute)` 内才放行；`start > end` 表示跨午夜（如 20:0… |
| 278 | R-09562323 | 部分 | test:landscape-webserver:quota_rejects_zero_limit | - 配额语义是“本地自然日字节上限”：`quota.limit_bytes` 必须大于 0；用量按设备当前 IPv4 与全部 IPv6 汇总当日连接历史的上下行字节（`ingress + egress`），`used >… |
| 279 | R-4adf2a62 | 有闸 | test:landscape-webserver:state_key_prefers_mac_and_falls_back_to_entry_uuid test:landscape-webserver:legacy_state_without_blocked_schedule_quota_fields_still_loads test:landscape-webserver:persist_writes_state_atomically_with_private_permissions | - 状态键优先 MAC，缺失才退化为 `entry:<uuid>`；`device_guard/state.json` 必须 `0700`/`0600` 原子替换，`blocked`/`schedule` 带默认值以兼容… |
| 280 | R-5597a80e | 部分 | test:landscape-webserver:blocked_selection_drops_resumed_expired_and_open_controls test:landscape-webserver:next_transition_is_the_nearest_boundary test:landscape-webserver:audit_ring_keeps_only_latest_entries | - 时间表由 30 秒 tick 收敛，窗口边界最多延迟 30 秒；每次翻转写 `schedule_blocked` / `schedule_open`，保存与恢复写 `schedule` / `resume`。下发只取… |
| 282 | R-df03920f | 无闸待补 | — | - 设备阻断的权威点在 LAN ingress TC，不在 nft：`br-lan` 的 `tc_lan_ingress_route` 会在路由前把包分流/重定向，因此包不会进入 netfilter 的 `forward… |
| 284 | R-e53d9bd3 | 无闸待补 | — | - `device_guard_blocked_mac` 不再依赖 `LIBBPF_PIN_BY_NAME` 自动 pin，由 Rust 侧 `pin_and_reuse_map` 显式绑定 `landscape/def… |
| 288 | R-67b04d8d | 有闸 | script:scripts/check_rule_static.py | - 规则链解释只读：接口只能读配置与 eBPF pinned map，不得为了解释而改 Flow、防火墙、NAT、DNS 配置或下发数据面规则；任何“修复建议”只写进返回文案，不自动执行。 |
| 290 | R-c5591eeb | 有闸 | test:landscape-webserver:stage_order_and_direction_skip_semantics test:landscape-webserver:inbound_nat_hits_and_resolves_device_target | - 方向固定两态：`lan_to_wan` 走全部六段；`wan_to_lan` 只看入向防火墙、静态 NAT，Flow / 出口 / DNS / 代理必须显式标 `skipped`，不得套用出向 Flow。 |
| 291 | R-e4be36cc | 有闸 | test:landscape-webserver:same_prefix_prefers_lower_flow_id_and_default_flow_uses_scope_targets test:landscape-webserver:default_flow_without_scope_egress_is_unknown_not_allow test:landscape-webserver:ip_prefix_beats_mac_and_honours_longest_prefix test:landscape-webserver:mac_flow_beats_default_and_reports_wan_egress | - 命中语义必须与数据面一致：Flow 入口 IP 优先于 MAC、IP 用最长前缀、同前缀取小 `flow_id`；`flow_id=0` 是隐式默认 Flow，出口取 `default_lan` scope 的 `d… |
| 292 | R-a355c303 | 有闸 | test:landscape-webserver:runtime_effective_flow_overrides_config_and_reports_hint test:landscape-webserver:unreadable_runtime_marks_config_derivation_not_fact | - 运行时 eBPF `flow_match_map` 可读时以运行时 `effective_flow_id` 为准；与配置推导不一致要写 `hints`，不能悄悄选一边。不可读时明确标“按配置推导”，不得把推导当运行时… |
| 293 | R-391a83e5 | 有闸 | test:landscape-webserver:unexpanded_geo_key_blacklist_is_unknown_not_miss test:landscape-webserver:inbound_source_cidr_rejects_outsider | - 黑名单只按目的 IP CIDR 判定；GeoKey 规则未展开时必须返回 `unknown` / `unknown_reasons`，不能当成未命中。入向静态 NAT 的 `source_cidr` 拒绝要同时保留 … |
| 294 | R-d3e8b5b8 | 有闸 | test:landscape-webserver:unexpanded_geo_key_blacklist_is_unknown_not_miss test:landscape-webserver:unexpanded_geo_key_dns_rule_is_unknown_with_reason test:landscape-webserver:inbound_ipv6_marks_static_nat_v6_uncovered_in_unknown_reasons vitest:src/lib/flow/rule_chain.test.ts:六种状态原样映射且不出现通过 vitest:src/lib/flow/rule_chain.test.ts:未证明项与只读说明直接呈现不折叠 | - 未覆盖项（IPv6 静态 NAT、域名解析后的后续路由、nft 默认 forward/input 策略）必须写进 `unknown_reasons`，禁止用猜测补齐；前端只能把 `matched/passed/ski… |
| 295 | R-fb7020eb | 有闸 | test:landscape-webserver:mac_flow_beats_default_and_reports_wan_egress test:landscape-webserver:blacklist_blocks_before_nat_and_dns test:landscape-webserver:inbound_nat_hits_and_resolves_device_target test:landscape-webserver:domain_dns_rule_matches_and_redirects_to_proxy | - 阶段命中必须带 `rule_name`：Flow 段写实际命中的 Flow 名称，NAT/DNS 段写对应映射或规则名称；不能只在 `summary` 里写名字、字段留 `null`。 |
| 296 | R-35248a7f | 有闸 | test:landscape-webserver:domain_dns_rule_matches_and_redirects_to_proxy | - DNS `mark=redirect` 改变实际出口：`summary` 与 `final_verdict.egress` 必须优先写 redirect 目标（例如 `mihomo-tun`），不能继续写原 Flow… |
| 298 | R-650c3234 | 有闸 | vitest:src/lib/flow/rule_chain.test.ts:需要至少一个源和一个目的 vitest:src/lib/flow/rule_chain.test.ts:拒绝非法+MAC、IPv4、IPv6+与端口 vitest:src/lib/flow/rule_chain.test.ts:空白来源目的按空处理 vitest:src/lib/flow/rule_chain.test.ts:拒绝非法目的IPv4与IPv6 vitest:src/lib/flow/rule_chain.test.ts:端口边界保留越界与非十进制拒绝 vitest:src/lib/flow/rule_chain.test.ts:入向查询只在+wan_to_lan+带+WAN+link vitest:src/lib/flow/rule_chain.test.ts:出向不带入向WAN链路 vitest:src/lib/flow/rule_chain.test.ts:六种状态原样映射且不出现通过 vitest:src/lib/flow/rule_chain.test.ts:未证明项与只读说明直接呈现不折叠 | - 查询至少一个来源与一个目的，空查询不得猜默认路径；MAC、IPv4、IPv6、端口 0–65535 在前端校验，入向多一个 WAN link。结果区把后端六种状态原样展示，`unknown_reasons` 与只读说… |
| 300 | R-7588bf10 | 有闸 | script:scripts/check_ui_rules.py | - 多卡页面必须覆盖全局 `.m3-detail-card { height: 100% }`；规则链页在 `.rc-card` 上改回 `height: auto`，否则查询卡与结果卡会各自撑成一屏，1440 空态也出… |
| 304 | R-777a2500 | 有闸 | test:landscape-webserver:virtual_interfaces_are_not_marked_physical vitest:src/lib/network/link_diag.test.ts:does+not+badge+virtual+or+loopback+interfaces+as+physical+links | - 链路状态只对 `physical=true` 的接口展示；桥接、TUN、veth、loopback 只能显示“虚拟接口，无物理载波”，不得给它们挂“链路断开”红标。 |
| 306 | R-4df1ff6f | 有闸 | vitest:src/lib/network/link_diag.test.ts:adds+up+exactly+the+four+error+counters+and+leaves+drops+out vitest:src/lib/network/link_diag.test.ts:does+not+turn+dropped+packets+into+cable+errors vitest:src/lib/network/link_diag.test.ts:counts+null+error+counters+as+missing,+not+as+zero+or+one vitest:src/lib/network/link_diag.test.ts:formats+Mbps+and+Gbps+without+inventing+a+zero vitest:src/lib/network/link_diag.test.ts:formats+counters+with+a+dash+for+missing+or+non-finite+values vitest:src/lib/network/link_diag.test.ts:maps+duplex+strings+to+full,+half+or+an+explicit+dash vitest:src/lib/network/link_diag.test.ts:wires+the+shared+formatters+and+never+renders+backend+notes+in+the+section | - 错误计数只累计 `rx_errors`、`tx_errors`、`collisions`、`crc_errors`；`rx_dropped`/`tx_dropped` 只展示，不参与红标，否则桥接接口会因正常丢包被误… |
| 307 | R-1508eed5 | 有闸 | vitest:src/lib/network/link_diag.test.ts:shows+the+no-ethtool+notice+only+when+ethtool+is+known+unavailable vitest:src/lib/network/link_diag.test.ts:wires+the+shared+formatters+and+never+renders+backend+notes+in+the+section | - 无 `ethtool` 时详情必须明写“速率、双工与 CRC 不可读”，不能只留空表；后端 `notes` 里的英文开发信息不进 UI。 |
| 308 | R-da59ad7a | 人工 | — | - 220 的 `ens18`/`ens19` 是 Red Hat Virtio 网卡；装了 `ethtool` 也只报 `Speed: Unknown!`、`Duplex: Unknown! (255)`，`-S` 没… |
| 310 | R-2d04028a | 人工 | — | - 载波历史是每 15 秒轮询的观察事件，不是内核逐次事件；窗口内多次翻转合并为一条，UI 必须写明。测试历史（veth/admin down）发布前要不可逆清理并重启，内核 `carrier_changes` 会保留累… |
| 311 | R-899dc4a8 | 人工 | — | - 物理链路验收必须同时有 normal、带历史、异常三种态，各覆盖 1440/760/390；异常态要能看见红边框、红色「链路断开」与详情提示，不能只凭单测。 |
| 317 | R-df024875 | 无闸待补 | — | - 创建是事务：建 VLAN → 拉起接口 → 建 DHCP → 写清单 → 应用 nft。`create_vlan` 只建 link 不拉起，必须显式 `change_dev_status(iface, true)`，… |
| 318 | R-ded0fb28 | 无闸待补 | — | - 删除顺序：停并删 DHCP → 删 VLAN → 移除清单 → 重算 nft；清单为空时 `apply_nft` 必须删掉 `guest_networks.nft`，不能留旧规则。 |
| 320 | R-20014f18 | 人工 | — | - 当前只覆盖 IPv4 与单一 `br-lan`；IPv6、多 LAN 桥、LAN 侧主动进入访客网的例外策略未实现，验收不得声称已覆盖。 |
| 321 | R-218cafac | 部分 | test:landscape-webserver:default_range_skips_gateway_and_broadcast test:landscape-webserver:default_range_starts_after_gateway | - 页面挂在「网络」组 `routes.guest-networks`，向导三步：命名与 VLAN → 地址与租期 → 确认；删除要二次确认并写明不可恢复。地址池留空时由后端从网关后一地址算到广播前一地址；前端确认页按同… |
| 322 | R-1aace541 | 人工 | — | - 220 无物理无线网卡（`lspci` 无 wireless），F2 验收用 `mac80211_hwsim`（`radios=3`）+ `hostapd v2.10` 走真实 mac80211/hostapd 路径… |
| 326 | R-5dd9c6da | 部分 | test:landscape-webserver:hostapd_config_carries_isolation test:landscape-webserver:rejects_ssid_with_newline test:landscape-webserver:rejects_channel_outside_band | - 入口是结构化字段（SSID / 口令 / 频段 / 信道 / 隔离 / 地址池 / 租期），`hostapd.conf` 由服务端生成；`POST …/preview` 只回文本与 warnings、不落盘。裸 ho… |
| 328 | R-767e8d8e | 无闸待补 | — | - 写 DHCP 之前必须过分区校验：`ZoneChecker` 只认接口配置库，内核里新出现的无线网卡要先 `change_zone(Lan)` 登记（`set_iface_config` 是 crate 私有）。已在… |
| 329 | R-6b72d2c2 | 无闸待补 | — | - `apply` 是 upsert，必须带上库里同接口 Wi-Fi / DHCP 两条配置的 `update_at`；控制器的乐观锁按它判「别人改过」，用 `0.0` 写会 `409 config.conflict`，… |
| 330 | R-bd92b7bc | 部分 | test:landscape-webserver:hostapd_config_carries_isolation test:landscape-webserver:nft_rules_block_both_directions_and_respect_isolation | - `isolation=true` 同时落 `ap_isolate=1`（客户端间）与 nft 双向 `iifname <ap> oifname br-lan` / 反向 `counter drop`；`iifname… |
| 334 | R-218c2c15 | 有闸 | script:scripts/check_api_interceptors.py | - 前端接口文件必须 `applyInterceptors(axios.create({...}))`，不能裸 `axios.create`：裸实例不带 `Authorization`（整页 401），也不接 401 跳… |
| 336 | R-b238ebb6 | 有闸 | test:landscape-webserver:empty_passphrase_inherits_saved_one test:landscape-webserver:preview_masks_inherited_passphrase test:landscape-webserver:rejects_short_passphrase | - 编辑态口令留空表示「沿用已保存口令」：后端 `validate_input(input, existing)` 必须在空口令时用旧配置兜底（没有旧配置才按 8–63 位拒绝），`preview` 的 `wpa_pas… |
| 337 | R-2478dc96 | 无闸待补 | — | - 起停 hostapd 的子进程 `kill()` 之后必须 `wait()` 回收，否则每轮重配/拆除都会留一条 `<defunct>`。 |
| 343 | R-b61b885e | 有闸 | test:landscape-webserver:default_route_uses_lowest_metric_gateway test:landscape-webserver:default_targets_follow_detected_route test:landscape-webserver:config_bounds_targets_ids_hosts_and_iface test:landscape-webserver:rejects_interval_out_of_range test:landscape-webserver:rejects_shell_chars_in_host test:landscape-webserver:rejects_duplicate_ids | - 默认目标由 `/proc/net/route` 中 metric 最小的 IPv4 默认路由生成：「默认网关」+「公网 1.1.1.1」，同绑该 WAN 接口；没有默认路由时不造目标。目标上限 8 个，间隔 5–30… |
| 344 | R-636555d1 | 有闸 | test:landscape-webserver:persist_json_writes_private_dir_and_atomic_file test:landscape-webserver:history_caps_at_max_and_view_returns_last_120 test:landscape-webserver:changed_target_ids_reset_only_when_host_or_iface_changes | - 配置落 `LAND_HOME_PATH/wan_quality.json`，历史落 `wan_quality_history.json`，目录 `0700`、文件 `0600`、原子替换；每个目标最多 720 样本，… |
| 347 | R-f2e9237b | 有闸 | vitest:src/lib/wan/quality_status.test.ts:maps+clean+and+partial+loss+samples+to+healthy+and+degraded vitest:src/lib/wan/quality_status.test.ts:maps+full+loss+to+unreachable vitest:src/lib/wan/quality_status.test.ts:maps+error-only+rounds+to+unreachable+and+empty+rounds+to+wait_probe vitest:src/lib/wan/quality_status.test.ts:never+turns+a+missing+or+non-finite+loss+into+healthy vitest:src/lib/wan/quality_status.test.ts:lets+master+or+target+disabled+win+over+any+sample | - 状态语义只允许四种：正常（丢包 0）、有丢包（0 < loss < 100）、不可达（loss=100 或本轮只有 `last_error`）、已停用（总开关或目标关闭）；没有样本且无错误显示「待探测」，不得把缺失值… |
| 348 | R-2728de9d | 无闸待补 | — | - 无外网、目标不可达或接口不存在时必须能看见失败原因；验收至少覆盖一次真实成功样本与一次真实 100% 丢包/错误样本。 |
| 352 | R-ee621ed1 | 无闸待补 | — | - 故障转移只切 `Flow 0` 的默认出口：内核 IPv4 默认路由与 eBPF 默认槽共用同一选择器；显式 Flow 指定的出口不受影响。IPv6 默认出口本轮不纳入，验收不得声称已覆盖 v6。 |
| 354 | R-695f09db | 无闸待补 | — | - 探测复用 G1 的 `ping_host`，按各 WAN link 的 `section_iface_name()` 绑定；默认出口只指向当前链路，探测非当前链路前必须按该链路的默认网关临时加 `probe_host… |
| 357 | R-6dbd2ebe | 无闸待补 | — | - 自动回切等待期间状态是 `waiting_idle`，不 reset 任何连接；手动「强制回切」必须二次确认并明示会重置备线活动连接。 |
| 366 | R-7e024789 | 无闸待补 | — | - 未安装工具、工具装了但连不上 NUT、盘不支持 SMART，三种情况都必须给出**真实原因**（`upsc`/`smartctl` 的 stderr 首行、或 `smartctl.messages[].string`… |
| 367 | R-e93ba132 | 无闸待补 | — | - 工具存在性要即时探测，视图缓存不能与它打架：`upsc`/`smartctl` 不在时，`tool_present` 必须同步为 `false` 且原因改写成「未安装 NUT 客户端（upsc）…」「未安装 smar… |
| 368 | R-f1b6e247 | 部分 | test:landscape-webserver:unsupported_disk_drops_placeholder_numbers test:landscape-webserver:supported_disk_keeps_numbers test:landscape-webserver:ups_view_keeps_missing_values_as_none test:landscape-webserver:smart_json_without_ata_keeps_counts_none | - 数值一律 `Option`，缺就是 `null`，前端统一显示 `—`，不用 0 顶位。`smartctl` 报 `smart_support.available=false` 时，`temperature.curr… |
| 371 | R-952dec7c | 无闸待补 | — | - 零参 `upsc` 会报 `invalid UPS definition`：`ups_name` 留空一律按 NUT 默认段 `ups` 去查，并把实际查的段名回写 `name`，界面上看到的名字必须是真的那个。 |
| 374 | R-bf500b06 | 人工 | — | - 220 无 UPS、`sda` 是 QEMU 虚拟盘（`smart_support.available=false`），正样本（`on_battery`/`low_battery`、真实温度与坏道）在本机阻塞，只能验… |
| 378 | R-a845c1ef | 部分 | test:landscape-webserver:names_must_be_iface_safe test:landscape-webserver:bond_cannot_be_its_own_slave | - 一台机器只允许一个聚合口：已存在聚合口时再建一律 `409 bonding.conflict`，换成员或换模式必须先拆再建，不做「就地改成员」。聚合口名 1–15 位 `[A-Za-z0-9_-]`，禁止 `br-l… |
| 379 | R-c32cc8b7 | 有闸 | test:landscape-webserver:only_lacp_and_active_backup_among_all_kernel_modes test:landscape-webserver:only_two_modes_are_accepted | - 只提供两种模式：`802.3ad`（LACP，需要交换机侧 trunk/聚合组）与 `active-backup`（主备）。其余模式不提供，理由写在专题文档里（`balance-rr` 会造成报文乱序、`broadc… |
| 380 | R-6038e830 | 部分 | test:landscape-webserver:slave_eligibility_requires_empty_ethernet_port | - 只动「空」的口：成员必须无 IP 地址、无上层（不是桥/VLAN/别的聚合口成员）、且是以太网口（`type==1`，ARPHRD_ETHER）。管理口有地址，天然进不了候选，所以界面不需要写「小心断网」的劝告文案。 |
| 383 | R-83a5cbda | 有闸 | test:landscape-webserver:bond_masters_list_is_parsed_for_cleanup test:landscape-webserver:no_bond_delete_is_idempotent_success | - 拆分必须幂等：当前没有聚合口时 `DELETE` 直接回 200 与空列表，不返回 `400 bonding.invalid`；顺手清 `bonding_masters` 里的残留聚合口。 |
| 385 | R-ee2dd8d9 | 有闸 | test:landscape-webserver:sysfs_member_readings_are_null_when_missing_and_never_zero vitest:src/lib/network/bonding.test.ts:missing+readings+render+as+dash+and+never+zero vitest:src/lib/network/bonding.test.ts:bonding+card+renders+null+member+readings+with+the+shared+dash | - 读数只走 sysfs（`/sys/class/net/<bond>/bonding/*`、成员 `operstate`/`carrier`/`speed`/`duplex`），不依赖 `ethtool`；缺值一律 `… |
| 393 | R-fb7efe1c | 部分 | test:landscape-webserver:vip_must_be_ipv4_cidr test:landscape-webserver:vip_must_not_be_network_or_broadcast_address test:landscape-webserver:vrid_priority_and_advert_have_bounds test:landscape-webserver:auth_pass_is_eight_alnum_and_not_truncated test:landscape-webserver:fragment_declares_backup_state_and_single_vip | - 单实例：一个 `vrid`（1–255）、一个 `priority`（1–254）、一个漂移接口、一个 IPv4 VIP（`a.b.c.d/len`，前缀 8–30）。VIP 须与接口同网段、不得等于接口现有地址、不… |
| 397 | R-3db45907 | 部分 | test:landscape-webserver:unit_state_words_are_mapped test:landscape-webserver:role_follows_last_transition_in_journal test:landscape-webserver:journal_window_starts_at_this_runs_boot | - 读数只认真实来源：`systemctl is-active ostium-keepalived` 给服务态；`ip -j addr show <iface>` 判是否持有 VIP；本机 unit 的 journal … |
| 398 | R-fc45e52a | 部分 | test:landscape-webserver:peer_is_observed_only_after_a_real_takeover | - 对端只报观测：同一窗口内**先**出现 `Entering MASTER STATE`、**之后**又出现 `Entering BACKUP STATE` 才算 `peer=observed`（只有收到更高优先级通告… |
| 399 | R-12f46e2b | 部分 | test:landscape-webserver:health_check_defaults_on_and_bounds_are_enforced test:landscape-webserver:health_timeout_stays_below_interval test:landscape-webserver:fragment_declares_health_script_before_instance_without_weight test:landscape-webserver:fragment_writes_unicast_peers_and_can_skip_health test:landscape-webserver:health_script_judges_only_ostium_service | - 健康检查（`26.14.3` 起）：`vrrp_script` 只判 `systemctl is-active --quiet ostium.service` 一条，脚本落 `/etc/keepalived/osti… |
| 400 | R-2aa88072 | 部分 | test:landscape-webserver:script_state_comes_from_script_lines_only | - 健康态只认 journal 里最后一条 `VRRP_Script(ostium_health)` 的 succeeded/failed，读不到给 `unknown`；不得用「unit active」推断脚本结论。`s… |
| 401 | R-265041c1 | 部分 | test:landscape-webserver:unicast_peers_are_validated test:landscape-webserver:fragment_writes_unicast_peers_and_can_skip_health | - 单播对端（`26.14.3` 起）：0–3 个 IPv4，非空时写 `unicast_peer`（应对交换机不放行 VRRP 组播 `224.0.0.18` 的双主风险），为空即组播；对端不得等于本机接口地址或 VI… |
| 403 | R-3447fc47 | 人工 | — | - 边界：**现场不具备双机条件**（只有 220 一台，没有第二台 Ostium 主机）——「双机真机互备」不作出口判据、不写进验收记录与 CHANGELOG，也不得表述为「双机已验证」；接管演示用 veth + ne… |
