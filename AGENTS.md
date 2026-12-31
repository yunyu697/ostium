# Ostium 应用统一要求（单一事实来源）

> 本文件是 Ostium 所有应用页面、图标、控件与实机验收的唯一要求清单。
> **每轮任务开始必须先完整读一遍本文件；收尾时逐条对照勾选。**
> 与本文件冲突的旧实现、旧截图、旧口头结论一律以本文件为准；需要变更规则时，先改本文件再改代码。

## 1. 适用范围

- 应用清单：mihomo、sing-box、Tailscale、ZeroTier；服务应用 Mosquitto、AdGuard Home、登录防护（fail2ban）；网络工具页（WireGuard、网络唤醒、网络测速、frp、抓包等）同样适用；后续新增应用同样适用。
- 覆盖位置：应用管理卡片、应用详情页、设置抽屉、侧栏/导航、状态卡、页签、列表、按钮、开关、空态、窄窗口布局。
- 同时适用于浅色/深色主题与各皮肤；不得只为当前皮肤做一套。

## 1.1 设计三条（2026-12-27 起，优先级高于本文件其余版式条目）

1. **度量严守**：间距、圆角、控件高、字号只取 §7 与 `docs/design/ui-control-baseline.md` 的档位，设计稿与实现同读一套数；不得为某页临时造值。凡"量出来"的结论必须附读数（渲染尺寸、像素、自检脚本输出），不得写"看起来合适"。
2. **形态自由**：一页用清单、表格、卡片、画布还是抽屉，只由"被管对象是什么"与"首屏要回答什么"决定；不因控件库没有这个版式而改形态，也不因某个外部标准没规定而拒绝。每种形态在当轮设计文档里写一句依据。
3. **新增必论证**：新增控件/组件/版式前先答四问——要表达什么、最近邻是哪个、与其差在哪、为什么非新增不可；答不出就复用现有件。论证与结论落在当轮设计文档，不靠口头说明。


## 2. 图标

1. 每个应用必须使用**官方品牌图形**重绘，不得自创几何符号、不得拿首字母代替。
2. 重绘为单色 SVG，统一 `viewBox="0 0 24 24"`、`fill/stroke="currentColor"`，不贴彩色位图、不写死品牌色。
3. 保留官方图形的识别特征与比例；只做栅格化适配，不改变结构。
4. 图标底座统一由外层 `primary-container` 圆底提供，尺寸、圆角、内边距与现有应用一致。
5. 官方图形来源必须可追溯，写进组件注释或本文件：
   - ZeroTier：官方 Media Kit 默认图标 `https://www.zerotier.com/media-kit/`
   - Tailscale：官方品牌资源
   - mihomo：官方仓库标识
   - sing-box：官方仓库标识
6. 新增应用先取官方 SVG，再重绘；找不到官方图形时先说明，不得用近似图形冒充。

**ZeroTier 判定**：官方图形是“顶部横杆 + 圆环 + 下伸支杆”，不是六边形加字母 Z。当前实现按官方 Media Kit 默认图标重绘。

## 3. 应用详情页页头

1. 左侧为应用名；右侧操作顺序固定为：**刷新 → 检查更新 → 启动/停止**。
2. “检查更新”的位置与旧版 mihomo【升级内核】完全一致；所有应用在“已安装且可用”时都显示，不再只有代理应用有。
3. 检查结果：
   - 有更新：提示“发现新版本 x（当前 y）”；无论是否支持、是否有更新，**手动点都必须打开更新面板**，不能只弹一句提示。
   - 无更新：提示“已是最新版本 x”，面板照常打开，展示当前版本、官方最新版本与可选版本。
   - 不支持/未安装：面板内明确写原因，不静默失败。
4. 更新面板以 mihomo 内核面板为模板，按应用实际能力增减项目。所有面板必须包含：**当前版本、官方最新版本、更新源、指定版本选择器、更新提醒开关**。
5. 指定版本：
   - 代理应用（mihomo / sing-box）按 GitHub tag 安装，允许降级与同版本重装；填 `1.2.3` 或 `v1.2.3` 均可。
   - Tailscale / ZeroTier 从官方包目录里选版本，只接受目录里真实存在的版本，不静默退回最新版。
   - 选择器可清空；清空后面板主按钮装最新版。
6. 更新提醒开关：
   - 默认开启，按应用独立保存；关闭后停止自动检查与页头按钮提醒，但手动“检查更新”仍然可用。
   - 开启时进入应用页先读服务端缓存，有新版本才把页头按钮换成“有新版本 x”，不弹窗、不阻塞操作。
7. 检查期间按钮进入 loading，禁止重复点击；超时或失败给出可读错误。
8. 页头按钮与图标按钮必须同高、同圆角、同内边距；不允许“有的有轮廓、有的没轮廓”。

## 4. 状态卡

1. 四张状态卡固定同尺寸、同间距、同圆角、同内边距；窄窗口两列，宽窗口四列，不出现半张卡。
2. 每卡结构统一：图标 + 标签 / 主值 / 辅助说明。
3. 主值缺失显示 `—`，不得把缺失值伪装成 `0` 或空字符串。
4. 状态文案用用户可读词：已连接/未连接、运行中/未运行、已安装/未安装；服务名只作辅助说明。
5. 同一语义在不同应用用同一词，不出现“已连上/已连接/在线”混用。

## 5. 页签

1. 同一页面只允许一套页签，禁止顶部一套、正文再一套。
2. 选中态只有一种方案：**选中 = primary-container 底 + primary 文字；未选中 = 透明底 + 中性文字**。禁止有的页签“白底浅蓝字”、有的“浅蓝底白字”混用。
3. 所有页签同高、同圆角、同左右内边距、同字重；选中态不得改变尺寸造成跳动。
4. 页签外框/分隔线与内容区左边缘对齐；不允许页签容器比内容宽或窄。
5. 应用页签集合固定：
   - 代理类（mihomo/sing-box）：设置、规则、配置文件、信息、日志。
   - 组网类（Tailscale/ZeroTier）：连接、网络、对端、设置、日志。

## 6. 按钮与开关

1. 同一区域按钮必须统一“有轮廓”或“统一无轮廓”，不得混排。
2. 主按钮、次按钮、图标按钮的高度、圆角、字号、水平内边距取自同一组件，不允许页面内写死第二套。
3. 危险操作按钮只在危险场景出现，不与普通按钮同形同色。
4. 开关使用统一紧凑开关：轨道内**不嵌文字**、不做长胶囊、不做整行大色块。
5. 开关结构固定：左侧标题 + 说明，右侧开关；开关开=primary，关=中性轨道；整行可点击。
6. 设置项之间用统一分隔线与统一垂直间距；说明文字不得挤压开关。

## 7. 间距、对齐、圆角

> 完整控件清单（字号、边距、间距、尺寸、圆角、摆放、窄窗口行为、状态与实现核对）见
> `docs/design/ui-control-baseline.md`。任何 UI 改动开工前必须先读该文件，收尾按“现状”列核对；
> 本文件只写硬规则，不复制整张表。

1. 所有页面使用同一套间距 token；禁止 `margin/padding` 随手写数字导致 2px、4px 漂移。
2. 同一层级左边缘必须对齐：页头标题、状态卡、页签、正文卡片、列表项左边缘共线。
3. 卡片、列表项、输入框、页签使用同一圆角档位；同类元素圆角必须一致。
4. 卡片宽度由内容决定：按 12 栏跨 5/6/7/12，禁止“比较空就一律半宽”，也禁止把两列写死成 566/566。12 栏只给确实需要横向展开的内容（4 张背景图、4 个滑杆、双列表单）；单列短表单不拉满整行。
5. 同一行卡片高度按各自内容，顶部对齐；不得为凑等高把空白拉进短卡。
6. 列表项之间间距一致；分隔线左右缩进一致，并与文字基线对齐。
7. 空态、加载态、错误态占位高度一致，切换时不引起页面跳动。
8. 窄窗口必须单独验收：侧栏折叠、按钮轮廓统一、分隔线对齐、边距不被压缩、文字不截断、开关不变形。
9. 表格密度只按行内容判定：单行 40、表头 36、真实主副两行 56；禁止 32/33/45/59 等 padding 凑出来的行高。副文本与相邻列重复时删副文本，不得抬成 56。单元格左右内距统一 12；窄窗口只允许表格自身横向滚动。
10. 页面是纵向滚动内容，卡片不得被 flex 压缩：`.pg-page` 的直接子项必须 `flex: 0 0 auto`，卡片高度随内容增长。禁止用 `overflow: hidden` 把超出内容裁掉；发现内容被裁先查容器是否被迫收缩。
11. 页头与状态卡的动作按钮统一 32 高点击区；`text` 型危险按钮只用于表格行内操作，不得放页头/状态卡做成 13 高点击区。

## 8. 窄窗口侧栏

1. 折叠态只显示图标轨道时，所有轨道按钮同尺寸、同圆角、同间距；选中态与悬停态一致。
2. 展开态分组标题、子项、分隔线的左右缩进必须统一；不允许有的分组有边框、有的没有。
3. 分隔线只出现在分组之间，不逐项描边；线宽、颜色、左右端点一致。
4. 侧栏每一项都可点击进入对应页面；当前项高亮必须持续，不能点完就消失。
5. 窄窗口不得出现横向滚动、按钮被裁切、图标与文字错位。

## 9. 交互与状态保持

1. 页签、筛选、开关等选中态必须在点击后保持，刷新页面后按路由/参数恢复。
2. 任何“点击后高亮消失”都视为缺陷，不允许用“点击即跳转”解释。
3. 加载态必须有明确文案与骨架/ spinner，不允许长时间白屏或永久“正在读取…”。
4. 后端已返回的状态必须在前端可见；前后端状态不一致时以修复前端请求/时序为先，不得只改文案。
5. 未获明确指令，不得改既定交互、动效、信息层级。

## 10. 每轮任务执行规则

### 开工

1. 读本文件。
2. 明确本轮涉及的应用与页面，列出同类问题的影响面（不止截图那一处）。
3. 涉及界面时先确认目标仓库与分支；Ostium 只改本仓库，不碰其它项目。

### 改完

1. **同类问题全局扫一遍**：图标、页头按钮、页签、卡片、列表、开关、边距、窄窗口，每项都要在全部应用检查，不能只修被指出的那一处。
2. 给出修改前后全屏截图；至少覆盖：应用列表、目标应用详情、设置页、窄窗口侧栏。
3. 逐条对照本文件勾选，未做到的不允许说“已统一”。
4. 构建、单测、部署、实机验证按项目既有流程执行；UI 验收必须用真实运行页面截图，不用设计稿或拼图冒充。
5. 收尾更新进度文档与踩坑台账，记录时间、任务、条目号；改了 `docs/design/PROGRESS.md` 必须同轮跑 `python3 scripts/render_progress.py` 并把 `PROGRESS.html` 一起提交——`ci_local.sh` 的 `docs` 门禁按 md 指纹拦截不同步的渲染版，避免在别的机器上打开 md 全是裸表格。
6. 应用路线进度只写 `docs/design/PROGRESS.md` §1.2；每轮改状态，不另起清单。一个 Wave 的代码、测试、文档全部提交后打 annotated tag `wave-N`，工作区未提交或验收未过不得打 tag。
7. 端口占用只认 `GET /api/v1/system/ports`（后端读 `ss -lntup`）；安装、启用、冲突提示都复用这一份，不在页面里另拼 `netstat/ss` 或写死端口归属。`comm` 最多 15 字节，`ostium-webserver` 会显示成 `ostium-webserve`，匹配要接受截断形态。
8. 平台层（服务外壳 / Compose / 备份）只走 `/api/v1/platform/*`；状态必须来自 `systemctl`、`docker compose ps`、真实文件体积与 sha256，不得用前端常量伪造“已安装 / 运行中 / 已备份”。卸载服务只 `apt remove` 并保留数据目录；Compose 删除与备份恢复都是不可逆操作，必须二次确认。
9. 提交前钩子只在本机生效：新克隆或新机器必须先 `git config core.hooksPath .githooks`，否则 `tools/audit.py` 根本不会跑。钩子探测解释器按 `python3 → python → py -3` 依次**真跑**一次 `-c 'import sys'`（Windows 的 `python3` 常是商店占位 exe，`command -v` 命中但执行失败）；一个都不可用时只告警、不拦提交，那等于本轮没有体检——没看到红字不等于检查过。
10. 门禁矩阵必须覆盖到**每个会跑测试的包**：`test-core-engine`=`cargo test --locked -p landscape-core`、`test-daemon`=`cargo test --locked -p landscape --lib`（26.9.3 起 17 项）。新增 crate、或把测试塞进某个此前没人跑的包，同轮就要把该包进 `ci_local.sh` 的 gates；否则单测写得再多也只是本地跑过，二进制里没有、门禁也不管，属于「门禁黑洞」。
11. 读内核伪文件（`/proc`、`/sys`）先 `cat` 一行真实内容定列序，再写解析；夹具按真实格式生成，测试期望值从常量派生、不手抄数字。`/proc/net/if_inet6` 是 `addr ifindex plen scope flags iface`（plen 第 3 字段），曾经因为夹具把同一处写错两遍而互相掩护。
12. **交付边界**：文件/文档/表格/演示的交付文件只能作为工具调用发出；正文里永不出现字面的交付工具标签（写成正文会被当普通文本渲染，交付等于没发生）。正文里只有图片/视频卡片是渲染语法。每次交付前自查一遍；本仓库 `scripts/check_delivery_text.py` 已挂进 pre-commit，文档夹带该标签会直接红。

### 判定口径

- “统一”指同语义元素在所有应用、所有皮肤、宽窄窗口下使用同一组件与同一 token；不是“看起来差不多”。
- “已修复”指当前运行页面截图可见、可复现、刷新后仍成立；不是“代码里改了”。
- 发现规则未覆盖的新问题，先补本文件，再修代码。

### 文档分工

- 本文件是 Ostium 统一要求与执行规则的**唯一来源**；其它文档只放指针，不复制规则正文。
- `README.md` 只答安装与使用；`docs/design/PROGRESS.md` 是唯一进度页（§1.2 应用路线）；`docs/` 其余一文件一问题；`design/` 放稿与几何真值；证据截图不入库。
- 分工母本见技能仓库 `references/project-doc-roles.md`（判定三问、七类文件职责、六条硬规则）。本节只列本项目实际映射，不复制规则。

## 11. 各应用专属要求

### mihomo / sing-box

- 页头“检查更新”替代旧【升级内核】位置；有更新打开原内核弹窗，不另造第二套升级入口。
- 代理设置、规则、配置文件、日志保持既有分区，不合并、不改名。
- 端口、订阅、节点、TUN 等设置沿用现有校验与回滚逻辑。

### Tailscale

- 设置中必须有“通过 Tailscale 访问 Ostium”，默认勾选；关闭时撤销对应管理面放行。
- 运行态、节点身份、网络与对端信息必须来自真实 CLI/API，不伪造在线状态。
- 必须支持多个已登录 tailnet：账号列表来自 `tailscale switch --list --json`，不得在 profile 里复制多份 auth key；切换走 `tailscale switch <id>`，切换前提示会短暂断开当前 tailnet。
- 切换后重新应用 `accept-routes / accept-dns / ssh / advertise-routes / exit-node / panel_access`；目标 tailnet 未授权时显示需登录，不吞掉错误。

### 平台层（Wave 0 服务外壳 / Compose / 备份）

- 服务应用只按“Debian 包 + systemd unit”管理，预设集中在一处；安装走 `apt-get install -y`，卸载只 `apt remove` 保留数据目录。
- 健康 = unit active 且声明端口可连；`installed` 取 `dpkg -s` 的 `Status: install ok installed`，不得只看 unit 存在。
- Compose 项目目录固定 `LAND_HOME_PATH/compose/<name>`；名称只允许字母、数字、下划线、短横线（1–32）；保存前必须 `docker compose config -q`，失败不落盘。
- Compose 模板（netdata / Home Assistant / Zigbee2MQTT / ESPHome）只是新建时的 YAML 起点，不替用户编配置；模板可写 `open_port` 到项目旁 `ostium.json`，只在 `state=running` 时显示“打开”，不得用前端常量伪造运行态。
- netdata 不走 Debian apt 预设（trixie 无包），固定用 Compose 外链；默认镜像走 `docker.m.daocloud.io/netdata/netdata:stable`（上游 `netdata/netdata:stable` 在 Docker Hub 直连超时时改用镜像前缀）。它没有内置登录，页面必须提示只在内网使用，不把 19999 直接暴露公网。
- IPTV（udpxy + igmpproxy）按场景开启：先查 WAN 组播、`mc_forwarding`、IGMP snooping、防火墙与真实组播组；任一不满足只显示条件与原因，不装包、不把“能启动”当验收。
- Compose 启停只做 `up -d --remove-orphans` / `down` / `restart`；删除项目必须停容器并不可逆移除目录，界面二次确认写明“不进回收站”。
- 备份只服务端生成，存 `LAND_HOME_PATH/platform/backups/<kind>`；tar 用 `-C app_dir .`，sidecar JSON 记 bytes / sha256 / created_at，不接受上传覆盖。
- 恢复前校验 tar 成员无绝对路径与 `..`；先停 unit、解包到临时目录、目录换名，按恢复前 active 状态启回；失败回滚旧目录。

### 配置版本与变更保护

- 快照只存 `InitConfig` 导出的 TOML，落 `LAND_HOME_PATH/config-revisions/`；目录 `0700`、快照与 sidecar `0600`，最多 200 份，超出按时间删最旧。应用私有数据（Docker 卷、AdGuard 数据）不进快照。
- 快照创建是只读导出，不得改运行中的 DB / 运行态；首次列表可自动留一份 `baseline`，不得每次刷新重复创建。
- 恢复必须先校验快照可导入，再自动创建 `pre-restore <id>` 当前配置快照，最后写 `ostium_init.toml` 并移除新旧初始化锁；接口返回 `restart_required=true`，由用户显式重启，不在恢复接口里偷偷重启。
- 坏快照、缺失快照、路径穿越 id 必须在写任何文件前拒绝；恢复失败不得留下半写入的初始化文件。
- 差异按行级 LCS 输出 `same/add/remove` 与新增/删除计数；超过 4000 行整段替换并标 `truncated`，不引入新 diff 依赖。
- 设置页入口固定在「数据」组，卡内动作顺序为查看 → 与当前对比 → 下载 → 恢复；恢复必须二次确认并说明“重启后生效”。

### 安全模式（变更保护）

- 安全模式只包住“应用配置版本”这一条会重启的路径：`POST /safe-mode/apply` 自动开启会话（已有未过期会话则复用），先创建 `pre-safe-mode <id>` 快照，再把版本写入 `ostium_init.toml`、移除新旧初始化锁，最后请求重启；普通页面里即时生效的字段不走这条路径。
- 会话落 `LAND_HOME_PATH/safe-mode/session.json`，基线落同目录 `<id>.toml`，目录 `0700`、文件 `0600`；确认时限 60 秒，心跳每次续到“现在 + 60 秒”，但不得超过开启后 30 分钟；超时后不能再确认。
- 超时回滚不能依赖 Ostium 进程：应用前必须先用独立 systemd transient unit 起看门狗脚本，脚本自己 `mkdir` 锁保证同一会话只有一个；到达 `expires_at` 仍未确认时写回基线、移除初始化锁、`systemctl restart ostium.service`，并留下 `outcome.json`。
- 看门狗在服务启动后由 `resume_on_start` 重新拉起；重复启动的那个因锁目录已存在直接退出，不得出现两个看门狗同时回滚。
- 前端全局横幅显示剩余秒数；页面可见且会话有效时每 10 秒心跳一次，`document.hidden` 时不续期，倒计时归零交给看门狗。确认保留会停止倒计时并留存一份 `safe-mode <id> confirmed` 快照；立即回滚写回基线并重启。
- `armed` 状态取消只清会话、不重启；`applied` 状态回滚必须先写回基线再请求重启。非 Linux 环境不提供自动重启，接口直接拒绝，不得假装成功。
- 会话文件损坏、id 不合法、快照缺失都必须在写任何初始化文件前拒绝；基线写入失败时不得留下半写入的 `ostium_init.toml`。

### Ostium 自更新

- 更新源固定 `github.com/yunyu697/ostium`；stable 取 latest 正式版，beta 取 prerelease，清单文件 `ostium-update.json` 必须带 Ed25519 签名，设备侧先验签再下载。
- 检查更新只读服务端缓存；无更新时“检查更新”也必须打开面板，面板含当前版本、最新版本、通道、更新源、指定版本选择器、提醒开关与任务进度。
- 指定版本允许降级与同版本重装；版本选择器可清空，清空后装该通道最新版。提醒默认开启，关闭后停止自动检查与页头提醒，手动检查仍可用。
- 安装必须两槽位原子替换：下载到 staging → 校验 size/sha256 → 备份当前二进制与 static → 替换 → `systemctl restart ostium.service` → 轮询 `/api/version` 校验 `started_at` 变化与目标版本 → 失败自动回滚并重启。
- 更新脚本必须跑在独立 systemd transient unit 中，不能留在 `ostium.service` 的 cgroup，否则 restart 会把脚本自身杀掉；失败路径必须清 `install.lock`。
- 发布产物只认 CI 从 tag 生成的签名清单；手工部署只作 bootstrap，不作为更新通道替代。
- 手工 220 发布只走 `scripts/release_220.sh`；门禁通过后也必须把源码重新同步到构建副本 `~/landscape-build` 再编译，不能只依赖门禁脚本，因为门禁在仓库内跑，不会同步副本。`/api/version` 的 `version` 与 `git` 必须同时与目标提交一致，例如出现 `26.5.1 / git=69f2a91db` 就说明构建的是旧树，`git` 标签不可信，必须停下重修。
- 发布脚本必须同时构建并上传前端：先 `build_webpage.sh` 生成 `output/static`，`deploy_220.sh` 必须带 `--web`。只换二进制会让 `web_index_sha256` 停在旧值，页面看起来“部署成功”但仍是上一轮界面；部署后要核对 `web_index_sha256` 已变化。注意 `--web` 是**带目录参数的值参数**，不是开关：`release_220.sh` 会把它连同目录透传给 `deploy_220.sh`，裸传 `--web` 会让 deploy 收到 `--web --prune-static` 并报「前端目录不存在：--prune-static」rc=2（2026-12-21 26.8.13 实踩）。
- 构建盘必须自限体积：`ostium-build` 的 `ext4.vhdx` 只能是**动态盘**，不允许固定大小（固定盘按虚拟容量满额占用宿主机，2026-12-20 曾以 251 GB 写爆 E 盘，并让 `--compact`/`--set-sparse` 以 `ERROR_VIRTUAL_DISK_LIMITATION` 直接拒绝）。`release_220.sh` 跑门禁前检查根分区剩余，低于 20 GB 直接退出并指向 `scripts/wsl_disk_guard.ps1 -Maintain`，并同闸检查宿主侧（`check_host_disk`：`/mnt/e/WSL/ostium-build/ext4.vhdx` 不超 65 GB、`/mnt/e` 剩余不低于 20 GB，任一超限即 `exit 3` 并写 `host_disk_preflight_fail`；2026-12-31 补，此前只有「收尾要跑 guard」的口头约定，vhdx 长到 174 GB、E: 只剩 5.9 MB，发布链在 cargo build 阶段直接失败、WSL 起不来）；每轮发布收尾跑 `scripts/wsl_disk_guard.ps1 -Maintain`（内部做增量缓存清理 + `fstrim` + compact）。判据两条：vhdx 超过 **65 GB**（回收后地板实测 50 GB = target ~37 GB：`debug/deps` 27 + `x86_64-unknown-linux-gnu` 8 + `release` 2，加系统 ~10 GB；阈值故意高于地板，避免常态就红）、或 `target/debug/incremental` 超过 **2 GB**，任一命中即回收。另一个反复冒头的源头是增量缓存：`target/debug/incremental` 单目录曾长到 67 GB（debug 全树 89 GB、vhdx 102.9 GB），2026-12-21 起 `scripts/ci_local.sh` 固定 `export CARGO_INCREMENTAL=0`，门禁只跑一遍不需要增量；2026-12-25 又在 `~/.cargo/config.toml` 加 `[build] incremental = false`，因为**绕过 `ci_local.sh` 的手工 `cargo build/test` 仍会写增量缓存**（这一轮就靠它长到 23 GB）。代价实测（单 crate `cargo check`、改一行后重跑）：关增量 73s→22s，开增量 89s→7s，即每条重检多约 15s；整套 15 项门禁重跑多约 1–2 分钟，换掉 67 GB 的硬盘占用，值。
- vhdx 默认只长不缩，但**可在线回收**：`scripts/wsl_disk_guard.ps1 -Maintain` 走「`diskpart` → `attach vdisk readonly` → `compact vdisk` → `detach vdisk`」，2026-12-25 实测把 `ostium-build` 从 48.1 GB 压到 21.8 GB（guest 侧已 `fstrim`，约 1 分钟）。先前记的「compact 一律无效、只能重建」是 2026-12-21 那次现场（宿主机盘未 unmap + 走 `Optimize-VHD`/`wsl --manage --compact`）的结论，已被实测推翻，不要再拿它当理由整盘重建。压缩报占用时先 `wsl --shutdown`；仍冲突则提权重启 `vds` 服务后重试 `diskpart detach vdisk`。重建仍是最后手段：`wsl --export ostium-build E:\WSL\ostium-build-<tag>.tar` → `wsl --shutdown` → `wsl --unregister` → `wsl --import ostium-build E:\WSL\ostium-build <tar> --version 2` → 复核 `whoami`/`df`/`cargo`/`clang-19`/`node`/`pnpm`/`/mnt/c` 后删 tar；代价是 `target/debug` 清空，下一轮门禁首次全量重编 6–10 分钟。
- 构建副本只留一份：`~/landscape-build` 是发布构建树，`~/ostium` 不得再做第二份 `target`（历史上两份 target 合计 240 GB）。需要试验就先 `rm -rf` 旧 target，不要靠扩盘解决。

### ZeroTier

- 默认控制端口 9994，避开系统包 9993；端口变更与启用时必须做冲突校验。- 设置包含：网络 ID 列表、控制端口、使用公网地址、接管默认路由、允许下发 DNS、通过 ZeroTier 访问 Ostium。
- 必须支持同时加入多个网络：网络 ID 一行一个，保存后按列表 leave 清单外、join 清单内，并为每个网络写四项权限开关；非法或重复 ID 不入库。
- “通过 ZeroTier 访问 Ostium”默认勾选；只对 `zt*` 网卡放行面板端口，多个网络共用这条规则。
- 网络列表显示：名称、网络 ID、状态、分配地址、网卡、MTU、DHCP；网卡取 `portDeviceName`，不得写死 `zt0`。
- 对端列表显示：节点 ID、角色、版本、延迟、路径、是否直连；缺失值显示 `—`。
- 应用图标必须是官方 Media Kit 图形重绘，不得使用六边形+Z。

### WireGuard

- Ostium 只做 hub：固定服务端接口 `wg0`，不接出站全隧道客户端，不接管默认路由，避免把面板与 SSH 锁在隧道里。
- 配置模型 `LAND_HOME_PATH/wireguard.json`（0600）；实际下发 `/etc/wireguard/wg0.conf`（0600）。服务端私钥与对端私钥只存本机，列表接口不返回私钥。
- 接口地址必须为 IPv4 CIDR（前缀 8–30），不得与现有网卡网段重叠；监听端口 1024–65535；新对端隧道地址必须在接口网段内且不重复。
- 新增对端前必须先保存客户端连接地址；新增时生成密钥对并分配下一个可用地址，客户端 `.conf` 只展示一次，可复制带走。
- 修改配置或增删对端时若 `wg0` 已启动，先 `wg-quick down`、写文件、再 `up`；`up` 失败恢复旧配置并重新启动旧接口，不做“写坏不回头”。
- 放行 LAN 时用 `PostUp/PostDown` 做 IPv4 转发与 `MASQUERADE`，NAT 只针对隧道网段与所选 LAN 接口（`-o <lan_iface>`）；客户端配置里的 `DNS` 取 LAN 接口自身地址，不填网段地址。
- 页面固定三块：状态卡（安装/启停/公钥与入口）、服务端配置卡（12 栏全宽、两列表单）、对端表（表头 36 / 行 40）。不拆成左右半卡造成空场。

### AdGuard Home

- 不替代内置 DNS。53 永远归 Ostium；AdGuard 固定 `127.0.0.1:5353`（DNS）与 `127.0.0.1:3000`（Web），不得监听 `0.0.0.0`，不得占用 53/80/443。
- 只做可选「过滤上游」：内置 DNS 按 scope 决定出口与 mark，查询再送 5353；AdGuard 上游必须是 Ostium 的外部上游，禁止指向 `127.0.0.1:53` 或 `<LAN IP>:53`。
- 过滤开关默认关闭；开启前必须探测 5353 可解析，失败不允许保存。单次查询超过 300 ms 或 SERVFAIL 必须立即回退直连上游。
- AdGuard 缓存默认关闭；若开启，scope 切换与失效切换时必须调用 `POST /control/cache/clear`，失败只记日志、不阻断切换。
- 安装只认官方 GitHub Release 的 `AdGuardHome_linux_<arch>.tar.gz` 并校验 `checksums.txt`；落 `/opt/AdGuardHome`，配置与数据落 `/var/lib/adguardhome`，unit `adguardhome.service`。
- 更新/降级走指定版本：下载 → 校验 → 备份 → 原子替换 → 重启 → `--version` 校验，失败回滚；不得在页面上只留「升级到最新」。
- 门户只代理 Web 3000；未安装或未运行「打开」置灰并说明原因。查询日志只留 AdGuard 本地，不同步进 Ostium。

### Mosquitto

- 产品形态是独立 `/mosquitto` 应用页，不再只靠应用管理页的通用服务表；入口放侧栏「应用」组。
- 安装与版本只认 Debian apt：安装包 `mosquitto`、unit `mosquitto.service`；版本源展示 apt 源地址，指定版本必须是 `apt-cache madison` 真实存在的版本，不静默退回最新。
- 托管配置固定 `/etc/mosquitto/conf.d/ostium.conf`，不覆盖发行版主配置；`persistence_location` 由 Debian 主配置提供，托管片段不得重复写。密码库固定 `/etc/mosquitto/passwd`，首个用户必须用 `mosquitto_passwd -c -b` 建文件，随后 `chmod 640`、`chown root:mosquitto`；只保存 `mosquitto_passwd` 哈希，Ostium 不回显明文、不把明文入库。
- 监听端口只允许 1024–65535，并避开面板、DNS 与 AdGuard 端口；绑定只允许 `0.0.0.0` 或 `127.0.0.1`。关闭匿名访问前必须至少有一个密码用户；删除最后一个用户时若匿名已关闭必须拒绝。
- 保存配置先写临时文件再原子替换；服务运行中保存会重启，重启失败必须恢复旧配置并重启旧端口。安装、指定版本更新/降级失败必须尝试回滚原版本。
- 卸载只 `apt remove`，`/etc/mosquitto`、密码用户与 `/var/lib/mosquitto` 数据全部保留；界面确认文案写明可再次安装恢复。
- 页头操作顺序同 §3：刷新 → 检查更新 → 启动/停止；状态卡只放安装、日志与卸载。更新面板必须有当前版本、最新版本、更新源、指定版本选择器、更新提醒开关；无更新也能打开，清空选择器装最新版。
- 页面三块：状态卡、监听与认证卡（12 栏 7）、密码用户卡（12 栏 5）；≤1199 单列；表单宽屏标签 160 右对齐，≤640 标签上移；用户表表头 36 / 行 40。

### 登录防护（fail2ban）

- Wave 2 的安全兜底只选 fail2ban，不引入 CrowdSec：Debian 包 + systemd 已够覆盖 SSH、Ostium 面板与门户、Mosquitto；CrowdSec 需要 agent、bouncer 与中央 API，资源与运维面更大，留作后续评估。
- 独立 `/guard` 页面与 `/api/v1/platform/fail2ban*`；入口放侧栏「应用」组，不占应用管理页的通用服务表。
- 安装与版本只认 Debian apt：包 `fail2ban`、unit `fail2ban.service`；指定版本必须是 `apt-cache madison` 真实存在的版本，安装/降级失败回滚原版本。
- 托管配置固定 `/etc/fail2ban/jail.d/ostium.conf` 与 `/etc/fail2ban/filter.d/ostium-auth.conf`、`mosquitto-auth.conf`，不覆盖发行版 `jail.conf`；卸载只 `apt remove`，配置与 `/var/lib/fail2ban` 保留。
- 固定三条 jail：`sshd`（22）、`ostium-auth`（80/443，含 Ostium 面板登录与门户上游登录失败）、`mosquitto-auth`（1883）；每条可独立启停，默认开启，任意一条配置错误不得让整服务起不来。
- Ostium 登录失败与门户上游登录失败（`POST` 路径含 `login` 的 401/403）写 `/var/log/ostium/auth.log`，单行 `YYYY-MM-DD HH:MM:SS ostium_auth_failed ip=<ip> service=<svc> user=<name> reason=<reason>`；用户名与原因过滤换行，不回传密码。服务启动、保存配置前必须创建该文件（目录 `0700`、文件 `0600`），否则 fail2ban 会因 `logpath` 不存在拒绝启动。
- `sshd` 与 `mosquitto-auth` 使用 `backend = systemd`：`sshd` 的 `journalmatch` 覆盖 `ssh.service`、`sshd.service`、`sshd@.service`；Mosquitto 固定 `_SYSTEMD_UNIT=mosquitto.service`，不依赖 `/var/log/mosquitto` 的文件权限。
- `ignoreip` 默认包含 loopback 与 RFC1918，避免管理员从局域网被锁在门外；禁止把 `0.0.0.0/0` 加入忽略表。Tailscale CGNAT `100.64.0.0/10` 未默认忽略，从 tailnet 连续失败会按规则封禁，需在忽略地址中手动加入。
- 封禁动作优先 `nftables-multiport`，动作文件不存在时回退 `iptables-multiport`；`bantime`/`findtime`/`maxretry` 统一按秒存储与渲染，范围 `60–2592000` / `60–86400` / `2–20`。
- 页面固定四块：状态卡（安装/启停/日志/卸载）、防护策略卡（三条 jail 开关与全局参数）、封禁表（按 jail 列当前/累计/封禁 IP，可单条解封）、更新面板；封禁表表头 36 / 行 40，IP 等宽。
- 更新面板同 §3：无更新也能打开、可指定版本、带更新提醒开关；门户打开更新面板不阻塞其它操作。

### 应用门户（Wave 2 统一入口）
- 门户页固定 `/portal`，反代固定 `/portal/<id>/`；不得占用 SPA 的 `/apps`、`/apps/{kind}`，根路径 `/portal/<id>` 只做 307 到带斜杠路径。
- 登记表落 `LAND_HOME_PATH/platform/portal.json`；`id` 只允许小写字母、数字与短横线，建后不可改；端口不得与已登记应用冲突。
- 代理模式只认 `http://127.0.0.1:<port>` 上游；转发原始 Host、`X-Forwarded-For/Proto/Prefix`；过滤 `ostium_portal_*` Cookie；`..` 与反斜杠直接 400。
- 鉴权固定两段：一次性票据 60 秒 → 303 换 8 小时 HttpOnly Cookie `ostium_portal_<id>`（`Path=/portal/<id>/`、`Secure`、`SameSite=Lax`）；无票据、坏票据、过期、跨应用一律 401 并给回门户入口。
- 上游 3xx 必须原样返回：反代客户端 `redirect` 策略固定 `none`，只改写 `Location` 与 `Set-Cookie` 的 Path；禁止服务端替浏览器跟跳。请求体上限 32 MiB、上游超时 60 秒。
- 直连模式只登记入口、不接管登录；上游只监听 `127.0.0.1` 的应用必须用代理模式。健康只看端口可连，不得把 TCP 通当成应用可用。
- 页面表格与表单按 `docs/design/ui-control-baseline.md`：表头 36 / 单行 40、首末列贴正文、宽屏标签 160 右对齐、≤640 标签上移。

### 设备管控（设备管理页）

- 管控只阻断 `forward`，不改 `input`：被暂停、隔离或时间表窗口外的设备仍必须能打开 Ostium 管理页；不得用全局断网或改管理端口实现。
- 四种模式固定为 `pause` / `isolate` / `schedule` / `quota`，同一设备只能有一条控制，模式之间互斥。暂停必须带时长（30 分钟、1 小时、到明天本地零点），隔离无到期需手动恢复；恢复删除控制并清空对应 nft 集合。
- 时间表语义是“允许上网窗口”，不是“暂停窗口”：只有落在 `days`（0=周一…6=周日）与 `[start_minute, end_minute)` 内才放行；`start > end` 表示跨午夜（如 20:00–06:00），`start == end`、空星期、星期越界、分钟越界一律 409。
- 配额语义是“本地自然日字节上限”：`quota.limit_bytes` 必须大于 0；用量按设备当前 IPv4 与全部 IPv6 汇总当日连接历史的上下行字节（`ingress + egress`），`used >= limit` 立即阻断，`until` 固定为下一次本地零点，跨日自动放行。设备换地址后旧地址用量不追回；无可用地址或用量查询失败时不能按 0 放行：保存动作直接拒绝，30 秒 tick 只告警并保留上次状态。配额与时间表不能叠加，切换模式即替换控制。
- 状态键优先 MAC，缺失才退化为 `entry:<uuid>`；`device_guard/state.json` 必须 `0700`/`0600` 原子替换，`blocked`/`schedule` 带默认值以兼容旧状态。
- 时间表由 30 秒 tick 收敛，窗口边界最多延迟 30 秒；每次翻转写 `schedule_blocked` / `schedule_open`，保存与恢复写 `schedule` / `resume`。下发只取 `blocked=true` 的控制，禁止把放行设备继续留在集合里。
- 设备标签固定：隔离 `error`、时间表放行 `success`（“定时放行 · HH:MM–HH:MM”）、时间表窗口外 `warning`（“定时暂停 · HH:MM–HH:MM 外”）、暂停 `warning`、配额未超限 `success`（“今日配额 已用 / 上限”）、配额用尽 `warning`（“今日配额用尽 已用 / 上限”）；同一语义只允许一种样式。
- 设备阻断的权威点在 LAN ingress TC，不在 nft：`br-lan` 的 `tc_lan_ingress_route` 会在路由前把包分流/重定向，因此包不会进入 netfilter 的 `forward` 钩子，`inet ostium_device_guard` 的 `forward` 规则只能兜底非 eBPF 路径。任何新阻断能力必须同时写 eBPF 集合并保留 nft 记录，不能只写 nft 就宣称生效。
- eBPF 阻断按源 MAC 命中 `device_guard_blocked_mac`；命中后只丢弃“目的地址不在 LAN”的包，LAN 目的查 `rt4_lan_map`/`rt6_lan_map` 放行，保证被管控设备仍能访问面板、DNS 与 SSH。IPv4/IPv6 两条路径都要有相同检查。
- `device_guard_blocked_mac` 不再依赖 `LIBBPF_PIN_BY_NAME` 自动 pin，由 Rust 侧 `pin_and_reuse_map` 显式绑定 `landscape/default`；下发时还必须镜像到所有同名 `device_guard_bl` 活动 map 实例，因为 skeleton 可能让程序落在未复用的匿名实例上。只写 pinned 路径会出现“nft 已阻断、TC 仍放行”的假生效。

### 规则链解释（D1 起）

- 规则链解释只读：接口只能读配置与 eBPF pinned map，不得为了解释而改 Flow、防火墙、NAT、DNS 配置或下发数据面规则；任何“修复建议”只写进返回文案，不自动执行。
- 阶段顺序固定为 `Flow → Egress → Firewall → Nat → Dns → Proxy`，这是数据面顺序，不是展示顺序。被阻断的阶段之后仍要列出，并写明 `skipped` 原因，不能只返回一个最终结论。
- 方向固定两态：`lan_to_wan` 走全部六段；`wan_to_lan` 只看入向防火墙、静态 NAT，Flow / 出口 / DNS / 代理必须显式标 `skipped`，不得套用出向 Flow。
- 命中语义必须与数据面一致：Flow 入口 IP 优先于 MAC、IP 用最长前缀、同前缀取小 `flow_id`；`flow_id=0` 是隐式默认 Flow，出口取 `default_lan` scope 的 `default_lan_flow_targets()`，没有 scope 时返回 `unknown` 而不是 `allow`。
- 运行时 eBPF `flow_match_map` 可读时以运行时 `effective_flow_id` 为准；与配置推导不一致要写 `hints`，不能悄悄选一边。不可读时明确标“按配置推导”，不得把推导当运行时事实。
- 黑名单只按目的 IP CIDR 判定；GeoKey 规则未展开时必须返回 `unknown` / `unknown_reasons`，不能当成未命中。入向静态 NAT 的 `source_cidr` 拒绝要同时保留 NAT `matched` 与最终 `block`，且 `blocked_by=static_nat.source_cidr`。
- 未覆盖项（IPv6 静态 NAT、域名解析后的后续路由、nft 默认 forward/input 策略）必须写进 `unknown_reasons`，禁止用猜测补齐；前端只能把 `matched/passed/skipped/blocked/missing/unknown` 六种状态原样呈现，不得自造“通过”。
- 阶段命中必须带 `rule_name`：Flow 段写实际命中的 Flow 名称，NAT/DNS 段写对应映射或规则名称；不能只在 `summary` 里写名字、字段留 `null`。
- DNS `mark=redirect` 改变实际出口：`summary` 与 `final_verdict.egress` 必须优先写 redirect 目标（例如 `mihomo-tun`），不能继续写原 Flow 的 `ens18`；两者不一致会让用户按出口排查错方向。
- 规则链页面固定 `/flow/rule-chain`（`routes.rule-chain`），放在侧栏「分流与出口」组、分流策略之后；页头只留「清空」次要与「开始解读」主操作，查询卡在前、结果卡在后。入口只有两处：设备页行内文本按钮「规则链」传 `src_mac` + `src_ipv4`，Flow 详情页头「规则链解读」传 `flow_id`；跳转只预填、不自动执行查询。
- 查询至少一个来源与一个目的，空查询不得猜默认路径；MAC、IPv4、IPv6、端口 0–65535 在前端校验，入向多一个 WAN link。结果区把后端六种状态原样展示，`unknown_reasons` 与只读说明不能被折叠或改写成「通过」。
- 从 Flow 详情进入时显示「预期 Flow · Flow N」；结果返回后只比对 Flow 阶段的 `rule_name`，给「命中 / 不一致 / 无法确认」三态，不阻断查询，也不把整条链的结论说成 Flow 是否命中。
- 多卡页面必须覆盖全局 `.m3-detail-card { height: 100% }`；规则链页在 `.rc-card` 上改回 `height: auto`，否则查询卡与结果卡会各自撑成一屏，1440 空态也出现无意义滚动。

### 物理链路诊断（E1 起）

- 链路状态只对 `physical=true` 的接口展示；桥接、TUN、veth、loopback 只能显示“虚拟接口，无物理载波”，不得给它们挂“链路断开”红标。
- 判断开只认 `carrier=false` 或 `carrier=null && operstate=down`；`carrier=null && operstate=up` 是“载波未知”，不能当断开。`carrier=true && link_detected=false` 判载波/检测不一致，用 warn 而不是 err。
- 错误计数只累计 `rx_errors`、`tx_errors`、`collisions`、`crc_errors`；`rx_dropped`/`tx_dropped` 只展示，不参与红标，否则桥接接口会因正常丢包被误报。`speed_mbps=null`、`duplex=null`、`crc_errors=null` 一律显示 `—`，禁止补 0 或猜值。
- 无 `ethtool` 时详情必须明写“速率、双工与 CRC 不可读”，不能只留空表；后端 `notes` 里的英文开发信息不进 UI。
- 220 的 `ens18`/`ens19` 是 Red Hat Virtio 网卡；装了 `ethtool` 也只报 `Speed: Unknown!`、`Duplex: Unknown! (255)`，`-S` 没有 CRC。API 返回 `null`、UI 显示 `—` 是正确降级，禁止补 0 或按 1000 Mbps 猜；真实插拔验收必须在有物理网卡的硬件上做，不能用 virtio 或 admin down 冒充。
- 节点 err 用红边框、warn 用琥珀边框；断链时节点状态徽标同步改为「链路断开」，节点与移动列表的 `LinkDiagBadge` 传 `hide-down` 避免同一行重复“链路断开”，桌面「物理链路」列仍保留红 badge。
- 载波历史是每 15 秒轮询的观察事件，不是内核逐次事件；窗口内多次翻转合并为一条，UI 必须写明。测试历史（veth/admin down）发布前要不可逆清理并重启，内核 `carrier_changes` 会保留累计值，不能声称已归零。
- 物理链路验收必须同时有 normal、带历史、异常三种态，各覆盖 1440/760/390；异常态要能看见红边框、红色「链路断开」与详情提示，不能只凭单测。

### 访客 / IoT 网络（F1 起）

- 访客网络不是独立的一套 VLAN/DHCP 实现：VLAN 走 `IfaceManagerService::create_vlan`，DHCP 走 `DHCPv4ServerManagerService`，`system/guest_network.rs` 只做校验、编排、回滚和隔离。
- 子接口名固定 `guest<VLAN ID>`（如 `guest100`），不跟随展示名；展示名只存 `guest_networks.json`。VLAN ID 限 1–4094，掩码限 1–30，父接口不能直接填 `br-lan`。
- 创建是事务：建 VLAN → 拉起接口 → 建 DHCP → 写清单 → 应用 nft。`create_vlan` 只建 link 不拉起，必须显式 `change_dev_status(iface, true)`，否则 DHCP 会出现「socket 已监听、ARP 全失败」的假运行态。任一步失败按相反顺序回滚。
- 删除顺序：停并删 DHCP → 删 VLAN → 移除清单 → 重算 nft；清单为空时 `apply_nft` 必须删掉 `guest_networks.nft`，不能留旧规则。
- 隔离表固定 `table inet ostium_guest`，forward hook priority `-10`、policy accept；同时阻断 `guestN ↔ br-lan` 与同一父接口下不同访客 VLAN 互访。启动时从落盘清单重建，重启不能丢规则。
- 当前只覆盖 IPv4 与单一 `br-lan`；IPv6、多 LAN 桥、LAN 侧主动进入访客网的例外策略未实现，验收不得声称已覆盖。
- 页面挂在「网络」组 `routes.guest-networks`，向导三步：命名与 VLAN → 地址与租期 → 确认；删除要二次确认并写明不可恢复。地址池留空时由后端从网关后一地址算到广播前一地址；前端确认页按同一规则预览实际池，最终以后端返回为准，不得显示「自动生成」占位。
- 220 无物理无线网卡（`lspci` 无 wireless），F2 验收用 `mac80211_hwsim`（`radios=3`）+ `hostapd v2.10` 走真实 mac80211/hostapd 路径；验收记录必须写明「hwsim 模拟、非物理射频」，不得写成物理无线网卡已验证。

### Wi-Fi 访客 AP（F2 起）

- 入口是结构化字段（SSID / 口令 / 频段 / 信道 / 隔离 / 地址池 / 租期），`hostapd.conf` 由服务端生成；`POST …/preview` 只回文本与 warnings、不落盘。裸 hostapd 文本仍留在 `/services/wifi`，但不得作为访客向导的唯一入口。
- 三层复用：hostapd 起停给 `wifi_service.handle_service_config`、地址池给 `dhcp_v4_server_service`（先跑 `check_ip_range_conflict`）、隔离用独立表 `ostium_wifi_guest`（不复用 F1 的 `ostium_guest`，两侧重建不能互删规则）。
- 写 DHCP 之前必须过分区校验：`ZoneChecker` 只认接口配置库，内核里新出现的无线网卡要先 `change_zone(Lan)` 登记（`set_iface_config` 是 crate 私有）。已在 WAN 分区的接口直接拒绝，不偷偷改分区；撤销只退「自己登记过的」。
- `apply` 是 upsert，必须带上库里同接口 Wi-Fi / DHCP 两条配置的 `update_at`；控制器的乐观锁按它判「别人改过」，用 `0.0` 写会 `409 config.conflict`，表现成「向导只能保存一次」。
- `isolation=true` 同时落 `ap_isolate=1`（客户端间）与 nft 双向 `iifname <ap> oifname br-lan` / 反向 `counter drop`；`iifname` 只拦转发，主机管理面仍可达访客，这是设计口径。`isolation=false` 必须删表并把 `ap_isolate` 归 0。
- 隔离判据不能用「访客 ping 主机 LAN 地址」：主机自己在 `br-lan` 上的地址走 input，不算转发。要在 LAN 侧造一个假主机（veth 挂进 `br-lan` + netns 配地址）再打；且宿主若有 docker 装的 `iptables FORWARD policy drop`，`isolation=false` 时访客仍到不了 LAN，属环境限制，不能当 F2 回归失败。
- 重启后 nft 表必丢，`bootstrap.rs` 的 `apply_persisted_isolation()` 负责重建；口令落 `wifi_guest_ap.json`（`0600`），快照只回 `****`。`DELETE` 幂等：停 hostapd、清地址、删 DHCP、删表、文件归 `{"ap":null}`，二次删除回 `404 guest_network.not_found`。
- 访客出网不代建 NAT，走既有 WAN/Flow 策略；页面要能直接看到当前 AP 的在线客户端，拆除前二次确认。
- 前端接口文件必须 `applyInterceptors(axios.create({...}))`，不能裸 `axios.create`：裸实例不带 `Authorization`（整页 401），也不接 401 跳登录、`x-refresh-token` 续期与统一错误提示。`scripts/check_api_interceptors.py` 已进 `scripts` 门禁（`axios.create(` 数不得多于 `applyInterceptors(` 数）。
- naive-ui `n-modal preset="card"` 的宽度只能写 `width`（`min(640px, calc(100vw - 32px))`）；只写 `max-width` 会被内置内联 `width: calc(100vw - 24px)` 吃掉，1440 下弹层撑到 1416 且 `modal.querySelector('.n-card')` 取不到自己。
- 编辑态口令留空表示「沿用已保存口令」：后端 `validate_input(input, existing)` 必须在空口令时用旧配置兜底（没有旧配置才按 8–63 位拒绝），`preview` 的 `wpa_passphrase` 行打码成 `********` 并注明沿用，真实口令不出服务端。前端放行空口令而后端无条件校验，等于「改隔离或地址池就保存不了」。
- 起停 hostapd 的子进程 `kill()` 之后必须 `wait()` 回收，否则每轮重配/拆除都会留一条 `<defunct>`。

### WAN 质量主动探测（G1 起）

- 探测只调用系统 `ping`（`env LC_ALL=C ping -c 4 -i 0.2 -W 1 [-I iface] host`），不引入 raw ICMP 依赖；`ping` 不可执行或输出不可解析只记 `last_error`，不补 0、不生成假样本。
- 100% 丢包是真实样本：`loss_pct=100`，`rtt_avg_ms/min/max/jitter` 全为 `null`；部分丢包按真实收发计数计算。抖动口径是相邻 RTT 的平均绝对差，不是 `mdev`。
- 默认目标由 `/proc/net/route` 中 metric 最小的 IPv4 默认路由生成：「默认网关」+「公网 1.1.1.1」，同绑该 WAN 接口；没有默认路由时不造目标。目标上限 8 个，间隔 5–300 秒，`id` 只允许小写字母、数字、短横线、下划线且唯一；`host` 只允许字母、数字、点、冒号、短横线、下划线；接口留空按系统路由，非空时 Linux 下必须存在。
- 配置落 `LAND_HOME_PATH/wan_quality.json`，历史落 `wan_quality_history.json`，目录 `0700`、文件 `0600`、原子替换；每个目标最多 720 样本，接口返回最近 120。同一 `id` 改 `host` 或 `iface` 时清空该目标旧样本，禁止把两条 WAN 的历史混在一起。
- 后台循环启动即探一次，之后按间隔跑；总开关关闭时只休眠。`PUT` 保存后异步触发一次探测，`POST /wan-quality/probe` 同步探测一轮再返回快照。
- 页面固定 `/network/wan-quality`（`routes.wan-quality`，侧栏「网络」组、访客网络之后）：页头「刷新 / 立即探测」，状态条，探测配置卡（总开关、间隔、目标行编辑、保存），目标结果卡（延迟/丢包/抖动、40 样本条、最近错误），历史表（按目标选择，表头 36 / 行 40）。
- 状态语义只允许四种：正常（丢包 0）、有丢包（0 < loss < 100）、不可达（loss=100 或本轮只有 `last_error`）、已停用（总开关或目标关闭）；没有样本且无错误显示「待探测」，不得把缺失值写成 0。
- 无外网、目标不可达或接口不存在时必须能看见失败原因；验收至少覆盖一次真实成功样本与一次真实 100% 丢包/错误样本。

### WAN 故障转移（G2 起）

- 故障转移只切 `Flow 0` 的默认出口：内核 IPv4 默认路由与 eBPF 默认槽共用同一选择器；显式 Flow 指定的出口不受影响。IPv6 默认出口本轮不纳入，验收不得声称已覆盖 v6。
- 选择器只接受 `RouteOwner::Link(<WAN link id>)`；选中的 owner 当前没有默认路由时回退到全部默认链路，绝不为了执行策略让主机失去默认路由。
- 探测复用 G1 的 `ping_host`，按各 WAN link 的 `section_iface_name()` 绑定；默认出口只指向当前链路，探测非当前链路前必须按该链路的默认网关临时加 `probe_host/32` host 路由并于探测后删除，且探测串行执行（同一 host 路由不能并行覆盖）。`ping` 不可用、目标不可解析、网关缺失或路由安装失败只记 `last_error` 与失败态，不补 0、不伪造健康。
- 切主判据是连续失败轮数；回切要同时满足连续健康轮数、`failback_hold_secs` 迟滞和会话粘性。单轮丢包/延迟只进原因文案，不达阈值不切。
- 会话粘性读 `/proc/net/nf_conntrack`：统计目的不在 LAN 网段、且非 `TIME_WAIT/CLOSE/LAST_ACK` 的每条连接；一行即一条连接，不能按行首前缀去重。源不限于 LAN，路由器自身经 WAN 发起的连接同样会让回切等待。文件不可读返回“未知”并阻止自动回切，不当 0。`sticky_idle_secs=0` 才关闭等待；大于 0 时连接数要持续为 0 满该秒数才回切。
- 自动回切等待期间状态是 `waiting_idle`，不 reset 任何连接；手动「强制回切」必须二次确认并明示会重置备线活动连接。
- 配置落 `LAND_HOME_PATH/wan_failover.json`，状态 `wan_failover_state.json`，事件 `wan_failover_events.json`（最多 200，接口返回最近 50）；目录 `0700`、文件 `0600`、原子替换。事件类型沿用 `failover`/`failback`/`failback_wait_idle`/`degraded`/`both_down`/`policy_error`/`manual_switch`。
- 状态只允许 `disabled`、`normal`、`degraded`、`failover`、`waiting_primary`、`waiting_idle`、`both_down`、`error`；UI 文案只给状态、原因与出口，不写实施过程。
- 页面固定 `/network/wan-failover`（`routes.wan-failover`，侧栏「网络」组、WAN 质量之后）：页头刷新/立即检测、状态条（当前出口/状态/活动连接/上次切换）、策略卡（总开关、主备链路、间隔、失败/恢复轮数、回切迟滞、粘性、最大丢包/延迟、探测地址、保存）、链路卡、事件表/移动列表；1440/760/390 三档。
- 220 只有一条真实 WAN（`ens18 → 10.0.0.1`），没有第二上行；真实断 WAN 切备线与 G3 人工断网验收在本机阻塞。受控模拟备线只能证明状态机与选择器路径，不能写成真实切换验收，不能用 dummy/veth 冒充物理断网。

### 电源与磁盘健康（H1 起）

- 只认两个外部工具的输出：UPS 走 NUT 客户端 `upsc`，磁盘走 `smartctl -j -H -A -i <dev>`。不自己读 `/sys/class/power_supply` 冒充 UPS 状态，不解析 `smartctl` 的纯文本输出。
- 未安装工具、工具装了但连不上 NUT、盘不支持 SMART，三种情况都必须给出**真实原因**（`upsc`/`smartctl` 的 stderr 首行、或 `smartctl.messages[].string` 首条），并置 `available=false`。禁止把「读不到」显示成「在线」「正常」或任何绿色结论。
- 工具存在性要即时探测，视图缓存不能与它打架：`upsc`/`smartctl` 不在时，`tool_present` 必须同步为 `false` 且原因改写成「未安装 NUT 客户端（upsc）…」「未安装 smartmontools（smartctl）…」，同时保留 `/sys` 能读到的 `device/model/size_bytes`。
- 数值一律 `Option`，缺就是 `null`，前端统一显示 `—`，不用 0 顶位。`smartctl` 报 `smart_support.available=false` 时，`temperature.current` 之类占位数字必须清成 `null`——虚拟盘会回 `0`。
- UPS 状态只允许 `online`、`on_battery`、`low_battery`、`unavailable` 四种；`LB` 与 `OB` 同时置位时按 `low_battery`（低电量优先，不能报「电池供电」了事）。
- SMART 阈值只针对四项：温度上限（30–90）、重映射扇区 ≤ 上限（id 5）、待重映射 ≤ 上限（id 197）、不可纠正 ≤ 上限（id 198）；命中写入 `warn_reasons` 并置 `disk_state=warn`，正常为 `healthy`。
- 零参 `upsc` 会报 `invalid UPS definition`：`ups_name` 留空一律按 NUT 默认段 `ups` 去查，并把实际查的段名回写 `name`，界面上看到的名字必须是真的那个。
- 配置落 `LAND_HOME_PATH/power_health.json`、事件落 `power_health_events.json`（目录 `0700`、文件 `0600`、`json.tmp` 原子替换、最多 200 条、视图最近 50），事件只在状态变化时追加，不按轮次刷。
- 页面固定 `/system/power-health`（`routes.power-health`，侧栏「数据与平台」组、GeoIP 之后）：状态条五项（UPS 供电 / 电量 / 磁盘健康 / 上次采集 / 采集工具）+ UPS 卡 + 磁盘卡 + 采集设置卡 + 健康事件表；设置卡是单列短表单，按 §7.4 限宽 760 不拉满整行；≥900 事件用表格、<900 换移动列表。
- 220 无 UPS、`sda` 是 QEMU 虚拟盘（`smart_support.available=false`），正样本（`on_battery`/`low_battery`、真实温度与坏道）在本机阻塞，只能验降级现场；不得用 NUT `dummy-ups` 造一个「在线」UPS 来演示——那正是本功能要杜绝的伪造。

### 链路聚合（bonding，M1 起）

- 一台机器只允许一个聚合口：已存在聚合口时再建一律 `409 bonding.conflict`，换成员或换模式必须先拆再建，不做「就地改成员」。聚合口名 1–15 位 `[A-Za-z0-9_-]`，禁止 `br-lan`，禁止把自己列为成员。
- 只提供两种模式：`802.3ad`（LACP，需要交换机侧 trunk/聚合组）与 `active-backup`（主备）。其余模式不提供，理由写在专题文档里（`balance-rr` 会造成报文乱序、`broadcast` 会自造风暴、`balance-xor/tlb/alb` 的收益依赖交换机静态聚合），不得因为「内核支持」就开放。
- 只动「空」的口：成员必须无 IP 地址、无上层（不是桥/VLAN/别的聚合口成员）、且是以太网口（`type==1`，ARPHRD_ETHER）。管理口有地址，天然进不了候选，所以界面不需要写「小心断网」的劝告文案。
- **IPv6 链路本地地址不算「口在用」**：内核会给每个 up 着的以太网口自动配一条 `fe80::`，按「有地址就算占用」判会把现网所有物理口挡在门外。判据是「IPv4 有地址算占用；IPv6 只认全局地址，`fe80::/10` 忽略」。
- 创建是四步事务：`add`（建聚合口）→ 逐成员 `down` → 逐成员 `master` → 聚合口 `up`。`Device can not be enslaved while up` 说明漏了 `down` 这步，不是内核缺陷。任一步失败按逆序撤回，撤回失败的残留要在下一次 `DELETE` 里清掉。
- 拆分必须幂等：当前没有聚合口时 `DELETE` 直接回 200 与空列表，不返回 `400 bonding.invalid`；顺手清 `bonding_masters` 里的残留聚合口。
- 成员准入判据 7 条（存在、是以太网口、无地址、无上层、不是自身、未在别的聚合口、数量 2–8）；聚合口模式与 `miimon` 范围 10–1000 毫秒；`802.3ad` 额外下发 `lacp_rate fast`。
- 读数只走 sysfs（`/sys/class/net/<bond>/bonding/*`、成员 `operstate`/`carrier`/`speed`/`duplex`），不依赖 `ethtool`；缺值一律 `null`，界面显示 `—`，不补 0。
- 配置落 `LAND_HOME_PATH/bonding.json`（目录 `0700`、文件 `0600`、临时文件 + rename）；`bootstrap` 启动按配置重建，重建失败只 warn、不让服务起不来。`bonding` 模块按需 `modprobe`：没加载就判「不支持」会把一台本来能用的机器说成不支持。
- 边界：没有真交换机时验不到 LACP partner 协商，`802.3ad` 只能确认 sysfs 的 `lacp_rate` 与成员 MII/速率；不做 VLAN-on-bond、不做 `arp_interval`、不自动把聚合口接进 `br-lan`、主备不回切；双机接管属 `26.14.2`。

### 双机 HA（keepalived / VRRP，M2 起）

- 平台口径：Linux 上只有 keepalived（VRRP v2/v3），CARP 是 BSD 的，不做名字冒充。所述「双机 HA」= 一个 VIP 在两台主机间漂移这一层。
- 只接管 VIP：不同步配置、不同步会话（不引 `conntrackd`）、不迁 eBPF/Flow 表。切机时已建立连接会断，这是明确代价，界面要写。
- 单实例：一个 `vrid`（1–255）、一个 `priority`（1–254）、一个漂移接口、一个 IPv4 VIP（`a.b.c.d/len`，前缀 8–30）。VIP 须与接口同网段、不得等于接口现有地址、不得落保留段（`0/8`、`127/8`、`224/4`、`240/4`）；`auth_pass` 只 1–8 位字母数字，超出 `400 ha.invalid`，不静默截断。
- 托管两块文件，都不碰发行版：片段 `/etc/keepalived/ostium.conf` + 自己的 unit `ostium-keepalived.service`（`-f` 指向片段、`-n` 不 fork）。发行版 `keepalived.conf` 一个字不动；系统自带 `keepalived.service` 在跑就 `409 ha.conflict`——两条实例抢同一 `vrid` 会把对方踢成 FAULT。
- 事务：写 `.tmp` → `keepalived -t -f <tmp>` 校验 → 原子 `rename` → 写 unit → `daemon-reload` → `enable --now`。任一步失败收回 unit 与片段（`disable --now` + 删两文件 + `daemon-reload`），返回 `500 ha.apply_failed`。配置落库只在系统层成功之后。
- 关闭幂等：`disable --now` → 删 unit → `daemon-reload` → 删片段 → 删落库；没有配置时 `DELETE` 回 200 并顺手扫残留。VIP 在关闭瞬间消失，管理面若走 VIP 会掉线，文案要写明。
- 读数只认真实来源：`systemctl is-active ostium-keepalived` 给服务态；`ip -j addr show <iface>` 判是否持有 VIP；本机 unit 的 journal 最后一条 `Entering (MASTER|BACKUP|FAULT) STATE` 给角色，读不到才按「持有=master / 在跑未持有=backup」兜底。缺值一律 `unknown`，不补默认。
- 对端只报观测：同一窗口内**先**出现 `Entering MASTER STATE`、**之后**又出现 `Entering BACKUP STATE` 才算 `peer=observed`（只有收到更高优先级通告才会降为备）。片段写的是 `state BACKUP`，单机开机也会先记一条 `Entering BACKUP STATE` 再进 MASTER，只认 BACKUP 就是假阳性。界面禁止把 `unobserved` 写成「对端离线」，也禁止宣称「已高可用」。
- 健康检查（`26.14.3` 起）：`vrrp_script` 只判 `systemctl is-active --quiet ostium.service` 一条，脚本落 `/etc/keepalived/ostium-health.sh`（`0700`，首行 `#!/bin/sh`——keepalived 用 exec 直跑，缺 shebang 会一直 `Exec format error`，脚本给不出结论）；`track_script` **不带 `weight`**——带 `weight -30` 只降权，对端优先级仍低时死机照样持 VIP，不带才在失败时进 FAULT 让位。`interval` 2–30、`fall` 2–10、`rise` 1–10，`timeout` 取 `min(3, interval - 1)`（必须小于 interval）。片段全局段必须写 `global_defs { script_user root; enable_script_security }`（只在健康检查开启时写）：keepalived 2.3 起不开这两行就拒跑脚本，`keepalived -t` 直接 `SECURITY VIOLATION`；漏 `script_user root` 时 `track_script` 被就地摘掉而 `-t` 仍返回 0（更隐蔽）。关键字是 `enable_script_security`，`script_security` 只在报错文案里。开关默认开，关掉退回 M2 语义且界面写明缺口。不判业务端口、不判 WAN/DNS：换端口或某条 WAN 断都不该丢 VIP。
- 健康态只认 journal 里最后一条 `VRRP_Script(ostium_health)` 的 succeeded/failed，读不到给 `unknown`；不得用「unit active」推断脚本结论。`script_state` 与 `role` 是两件事，界面分别显示。
- 单播对端（`26.14.3` 起）：0–3 个 IPv4，非空时写 `unicast_peer`（应对交换机不放行 VRRP 组播 `224.0.0.18` 的双主风险），为空即组播；对端不得等于本机接口地址或 VIP、不得重复、不得落保留段/组播段。**两端必须配同一份列表**，单边配置等于单边听不到，界面必须写明；服务端无法验证对端，不得暗示「填了就生效」。
- 界面（HA 卡）：表单控件宽度上限 360px（不随卡片拉成长廊）；640 断点以下标签改顶置、控件铺满；**预演清单不放进 `n-form-item`**——form-item 的行高由标签高度定死，清单只要超过一行就溢出卡片底部（1440 档实测被裁 88px、三行看不到），要按同一条 160 标签栏自排（`.ha-preview-row`），高度随内容长。
- 边界：**现场不具备双机条件**（只有 220 一台，没有第二台 Ostium 主机）——「双机真机互备」不作出口判据、不写进验收记录与 CHANGELOG，也不得表述为「双机已验证」；接管演示用 veth + netns 里的第二个 keepalived 做实合成对端，验收记录必须逐条标注「合成对端，非第二台真机」。条件不具备时单机仍要做的语义覆盖：合成对端也带健康脚本跑双向抢占与回切、`fall/rise` 各跑一组极值、多对端并发含一个不可达地址。不做 `notify` 脚本、不做 `sync_group`、不验跨网段/跨 NAT 的单播、不做带 `weight` 的健康降权档位、不做 IPv6 VIP、不做进程外定时回滚；健康脚本不判数据面（面板活着但上不了网不会让出 VIP）。

## 12. 变更记录

| 时间 | 任务 | 变更 |
| --- | --- | --- |
| 2026-12-15 20:40 | ZeroTier 应用收口 | 建立本文件；纳入历轮应用图标、页头、页签、开关、边距、窄窗口与各应用专属要求 |
| 2026-12-15 23:30 | ZeroTier 多网络 + Tailscale tailnet | 两条组网要求写死：多网络列表与 leave/join 对账、tailnet 账号列表与切换；进度只在 PROGRESS §1.2 更新，Wave 完成才打 `wave-N` tag |
| 2026-12-16 00:00 | 前置收口与实机验收 | ZeroTier 双网络 join/leave 与计数实测通过；Tailscale 同账号 no-op、错误 id 400、详情页 Tailnet 区块与 `align-items:start` 收口；跨 tailnet 实切待第二账号 |
| 2026-12-16 04:05 | Wave 0 端口 owner | 新增 `/system/ports` 与应用页「端口占用」卡；端口归属唯一来源写进 §10 规则 7，含 15 字节 `comm` 截断匹配 |
| 2026-12-16 05:20 | 全应用更新面板收口 | §3 增加「无更新也必须开面板」「指定版本」「更新提醒开关」；新增 `/apps/{kind}/update/apply?version=` 与 `/apps/{kind}/kernel/version` |
| 2026-12-16 08:10 | Wave 0 平台层 | 新增 §10 规则 8 与 §11「平台层」：服务壳/uninstall 保留数据、Compose 目录与校验/删除、备份 tar 与恢复回滚口径 |
| 2026-12-16 10:10 | Ostium 自更新 | 新增 §11「Ostium 自更新」：签名清单、stable/beta、无更新开面板、指定版本、两槽位原子替换、独立 cgroup 探活与自动回滚 |
| 2026-12-16 11:59 | Ostium 自更新发布 | 明确发布只认 CI：tag `v26.2.0` 正式 Release 含 `ostium-update.json` 与签名；220 已从真实 Release 指定版本安装并回滚；Release 二进制 `git=unknown`（CI 未注入 `LANDSCAPE_GIT_SHA`）为已知限制 |
| 2026-12-16 20:40 | WireGuard | 新增 §11「WireGuard」：单 `wg0` hub、私钥不外露、CIDR/端口/地址校验、`wg-quick` 重启与失败回滚、LAN NAT 与 DNS 取接口地址、三块全宽页面 |
| 2026-12-21 03:10 | 静态契约体检 | 仓库根 `contract-probe.json` + `tools/audit.py`（薄壳，判据只在 `ui-feature-audit` 技能里），`.githooks/pre-commit` 追加一步：元素 id / 类名 / 接口路径 / 临时件 / 吞错 / 语法，P0/P1 挡提交。改口径只改 json，不许把判据抄进仓库 |
| 2026-12-16 22:10 | WireGuard 收口 | 220 前端热替换到 `a97d1d4d…`，`/wireguard` 上线；真握手 3s、`ping 10.66.0.1` 3/3；页面新增/导出/删除对端 E2E 通过；限制：`wg-quick@wg0` 未启用，整机重启不会自动拉起 |
| 2026-12-17 08:10 | Wave 2 统一应用门户 | 新增 §11「应用门户」：`/portal` + `/portal/<id>/`、`portal.json` 注册表、60 s 票据换 8 h scoped Cookie、反代只走 loopback 且禁止跟跳 3xx、表格/表单控件口径 |
| 2026-12-17 09:20 | Wave 2 AdGuard Home | 新增 §11「AdGuard Home」：不替代内置 DNS、53 独占、固定 5353/3000、过滤上游与 300 ms 回退、官方二进制安装与指定版本更新 |
| 2026-12-17 11:58 | Wave 2 DNS 过滤上游 | 过滤钩子落地：`adguard_filter`/`adguard_port` 三处配置贯通，保存前 2 s 探测、运行期 300 ms/ServFail/截断回退，过滤结果不入 Ostium 缓存；前端 DNS 缓存卡加开关与端口 |
| 2026-12-17 13:50 | Wave 2 AdGuard 安装与门户 | 官方 Release 1.0.2 在 220 安装成功，`checksums.txt` 的 `./` 前缀已兼容；仅监听 `127.0.0.1:3000/5353`、YAML `0600`；门户票据 → AdGuard 登录页 → `/control/status` 200；过滤命中 `0.0.0.0`、停服回退有效；1.0.1↔1.0.2 升降级与坏版本失败保持原版通过；`/adguard` 更新面板无更新可开、可指定版本、带提醒开关 |
| 2026-12-17 15:10 | Wave 2 Mosquitto | 新增 §11「Mosquitto」：独立 `/mosquitto` 页、Debian apt 版本源、托管 `conf.d/ostium.conf`、密码只存哈希、端口与匿名校验、保存/更新失败回滚、卸载保留配置与数据；页头刷新 → 检查更新 → 启停，更新面板无更新可开、可指定版本、带提醒开关 |
| 2026-12-17 16:20 | Wave 2 Mosquitto 验收 | 补 §7.10 页面卡片禁止 flex 收缩（全站 `.pg-page` 子项 `flex:0 0 auto`）、§7.11 页头/状态卡按钮 32 高；§11 Mosquitto 补 `persistence_location` 禁止重复与首个用户 `-c` 建密码文件 |
| 2026-12-17 16:35 | Wave 2 登录防护 | 新增 §11「登录防护（fail2ban）」：独立 `/guard` 页、三条固定 jail、Ostium/门户登录失败审计日志、忽略私网、nftables 动作回退、封禁表与更新面板口径 |
| 2026-12-17 17:55 | Wave 2 登录防护验收 | 审计日志在启动/保存前自动建 `0600` 文件；`sshd`/Mosquitto 改 systemd journal，`sshd` 覆盖三个 unit、Mosquitto 固定 `mosquitto.service`；补 Tailscale CGNAT 不在默认忽略表的说明；220 验收 55/55、更新行为 12/12 |
| 2026-12-17 23:55 | Wave 3 Compose 模板 | 新增四套模板（netdata/HA/Z2M/ESPHome）与 `open_port` 侧车 `ostium.json`；netdata 从 apt 预设移出改 Compose 外链；IPTV 按真实组播源条件阻塞。Compose 操作列 380、页头/卡内按钮 32、三视口无页面横向溢出；220 netdata `19999` 200、三套模板 `config -q` 通过 |
| 2026-12-18 02:05 | 更新源文案 + 登录防护表格 | 新增 `platform/apt.rs::source_label` 与 `apps/runtime.rs::readable_update_source`，apt / Tailscale / ZeroTier / GitHub Release 不再回显原始 URI；fail2ban / Mosquitto 共用一套来源标签。`/guard` 表头 36 / 行 56、失败与封禁列 76、内距 12、jail 提示单行；三档无页面横向溢出。220 已回读 Guard / Mosquitto / Tailscale / ZeroTier / mihomo / sing-box 来源文案 |
| 2026-12-18 | 配置版本 A1 | 新增 §11「配置版本与变更保护」：快照 `0700`/`0600`、最多 200、只读导出、恢复先校验再 `pre-restore` 备份、写 `ostium_init.toml` 并移除锁、返回 `restart_required`、坏快照不落盘；设置页「数据」组新增配置版本卡 |
| 2026-12-18 | 安全模式 A2 | §11 补安全模式事务：仅覆盖「应用配置版本」这条会重启的路径，60 秒确认、10 秒心跳、独立看门狗超时回滚、启动恢复；横幅高度按实际测量写 `--safe-banner-height`，禁止用固定偏移压住窄屏换行；自动更新检查失败静默，手动检查才在面板内报因 |
| 2026-12-18 14:10 | 变更保护大轮收口 A3 | A1/A2 合并为 `26.3.0`，无新功能代码：13 个 workspace 包与前端版本同步，否则 `cargo check --locked` 失败；220 完成快照 → diff → 安全应用 → 确认 → 配置写入与锁重建 → 普通重启恢复 → 回滚点下载；`/api/version` `26.3.0 / git=c065a59cc`、二进制 sha256 `25f185f0…`；tag `v26.3.0`。限制：只覆盖 `InitConfig`，重启后旧 JWT 失效需重登录 |
| 2026-12-18 14:20 | 进度页 HTML 同步 | `PROGRESS.html` 自 2026-12-17 后未重渲染，根因是 `ci_local.sh` 把 `docs/**` 当无门禁；新增 `docs` 门禁（`render_progress.py --check` 比 md 指纹），`gates_for_range` 命中 `PROGRESS.md`/`PROGRESS.html` 时选它，门禁 14→15；§10 收尾规则要求改 md 同轮重渲染并一起提交 HTML |
| 2026-12-18 15:50 | 告警中心 B1 `26.3.1` | 新增 `/api/v1/system/alerts*` 与 `alerts/store.json`（`0700`/`0600`、500 条、同键 5 分钟合并）；webhook HMAC-SHA256 `timestamp.body`、超时 1–15 秒、重试 0–3；未启用投递标 `skipped`，不伪造已发送；60 秒扫描磁盘（`statvfs`）与 failover 表，证书每 10 分钟；220 已验证合并、签名、`sent`/`failed`、真实磁盘阈值、failover 自检行、已读静音。限制：证书无真实过期样本，webhook 只验本地 mock |
| 2026-12-18 17:05 | 告警中心收口与门禁环境 | `v26.3.1` 打在 `83f4ee89`；`check/clippy/fmt/test-core/test-apps/test-webserver/docs` 全绿，前端三条在 Windows 侧直跑（`vue-tsc` 0 错、`prettier --check` 通过、`vitest` 118 例全过），并格式化 4 个漂移文件。WSL 根盘因目录块校验损坏反复进 `emergency_ro`，`wsl --shutdown` 只能临时恢复，`pnpm` 一次 `mkdir` 即复发；根治需 `e2fsck -f -y -D`，见台账 DP-145 |
| 2026-12-18 18:45 | WSL 构建环境重建 | 旧 `Debian` 保留未删；新建默认发行版 `ostium-build`（Ubuntu 24.04，`C:\WSL\ostium-build`），继承旧 `opt/node`、`.rustup`、`.cargo`，装 `clang-19` 并设 `CLANG`；仓库在 `/home/tyler/ostium`（`b577b0d7`）。`cargo check/fmt/clippy/test-webserver` 与前端 `build/test/format:check` 全绿；旧 Debian 的 254 GB 与历史项目待用户确认后回收 |
| 2026-12-18 19:10 | 旧 WSL 回收 | 旧 `Debian` 已 `wsl --unregister` 并删除 `E:\WSL\Debian`（254 GB，E 盘空闲 20.74 → 213.01 GB）；删除前保留 `~/.ssh`、项目私钥 `ferry-qemu-work/id_ed25519`、脚本与报告到 `C:\WSL\debian-keep`，清单 `C:\WSL\old-debian-inventory-20261218.txt`；`ostium-build` 仍为默认发行版，仓库 `356569a3` 未动 |
| 2026-12-18 19:30 | 新 WSL 迁到 E 盘 | `wsl --manage ostium-build --move E:\WSL\ostium-build`；vhdx 17.69 GB 从 C 移到 E，C 空闲 48.23 → 68.95 GB，E 213.01 → 192.19 GB；`C:\WSL\ostium-build` 残留目录已清，临时包移到 `E:\WSL\archives`；默认发行版、`tyler` 用户与仓库 `71b6a858` 均未变 |
| 2026-12-18 20:45 | 告警中心 B2 `26.3.2` | 告警页 `/alerts`、Webhook/阈值/维护窗口设置、已读/静音、`ack-all`；`MaintenanceWindow` 启用时起止必填、`end > start`、≤7 天、备注 ≤120；总开关关闭或窗口内投递直接 `skipped`，站内事件仍先落库；760 media 的 `.al-head` 隐藏被后置 `.al-row` 覆盖，改用 `.al-table .al-head` 提权；220 验证窗口内 `skipped`、渠道关闭仍落库、`ack-all` 2 条、静音，1440/760/390 无溢出；测试事件归档 `alerts-b2-evidence-20261218-204200.tar.gz`，线上 store 恢复空；tag `v26.3.2`。限制：证书无真实过期样本，webhook 只验本地 mock |
| 2026-12-18 22:10 | 告警中心 B3 `26.4.0` | 无新功能代码，只做版本进位与真实事件验收：220 磁盘阈值 50% 真实读 82%、`POST /api/v1/cert/certs` 导入 2 天到期自签证书、`failover_cursor` 回拨到真实 `failover_event` 窗口（244 行，扫描上限 100 条），落库 8 条/`critical_unacked=6`；有事件态与空态 1440/760/390 无溢出；证据归档 `alerts-b3-evidence-20261218-215832`，测试证书删除、store 空、阈值恢复 90；构建期 E: NTFS 索引损坏致 `SIGBUS`，`chkdsk /spotfix /x` 重挂卷后重跑成功；tag `v26.4.0`。限制：failover 为真实历史回放，未在线切断出口 |
| 2026-12-19 00:13 | 设备治理 C1 `26.4.1` | 连接历史新增 `src_ips` 精确过滤；新增 `GET /api/v1/services/lan_devices/traffic`，按设备当前 IPv4/IPv6 聚合 24h/7d 上下行、包数、连接次数，地址按 200 个一批查询后合并；无行返回 `null`、失败 `available=false`，不伪造 0。设备页桌面 6 列/行 56，≤760 卡片行与短标签，缺失 `—`；流量 5 分钟刷新、设备状态 30 秒刷新；修复 `portal.rs` 三处 OpenAPI 路径参数；220 终版 `git=027413ef3`、二进制 68,071,472 B、sha256 `0b1c335c…`，7d 数值与源地址指标逐字段一致，三档无横向溢出；tag `v26.4.1` |
| 2026-12-19 09:50 | 设备治理 C2b1 `26.4.3` | 管控新增 `schedule` 允许窗口：`days` 0=周一…6=周日、起止分钟、支持跨午夜，空星期/起止相同/越界一律 409；控制新增 `blocked`/`schedule`（`serde(default)` 兼容旧状态），保存算 `blocked` 与下一边界 `until`，30 秒 tick 重算并写 `schedule_blocked`/`schedule_open`，只下发阻断项。设备页“管控”下拉加“按时间表”弹窗（7 个星期复选框、`HH:MM` 输入、跨午夜提示），标签区分“定时放行”success 与“定时暂停…外”warning；中英文 i18n 与 OpenAPI 类型同步。220 实测 08:00–22:00 放行、20:00–06:00 阻断、09:29–09:32 窗口 95 秒后转阻断并写审计、重设后恢复、清理后集合空；三档页面与弹窗无溢出。前端门禁补跑 `pnpm build`，修复 `a1e30a80` 的 SFC 样式残块；终版 `git=a1e30a809`、二进制 68,360,752 B、sha256 `2eac2dc0…`、回滚点 `bak-deploy-a1e30a809-20261219-093002`；tag `v26.4.3`。限制：窗口边界最多 30 秒延迟，未做窗口外新建连接端到端，配额顺延 `26.4.4` |
| 2026-12-19 11:50 | 设备治理 C2b2 `26.4.4` | 管控新增 `quota` 与 `DeviceGuardQuota { limit_bytes > 0 }`：按本地自然日汇总设备当前 IPv4/IPv6 连接历史的 `ingress + egress`，`used >= limit` 阻断，`until` 为下一次本地零点并跨日恢复，换地址不追回旧用量；`DeviceGuardService` 注入 `MetricService`，200 IP/批查询，失败时保存拒绝、tick 保留上次状态不按 0 放行；控制新增 `quota`/`used_bytes`（`serde(default)`），审计 `quota`/`quota_blocked`/`quota_reset`，只下发 `blocked=true`。设备页“管控”加“按每日流量配额”弹窗（GB、两位小数、自然日与当前 IP 说明），标签未超限 success / 用尽 warning；中英文 i18n 与 OpenAPI 类型同步。220（`26.4.4 / git=d54dc2992`）：1 KiB 保存 200、`until=2026-12-20T00:00`、0/缺 quota 409、恢复后控制与 nft 集合空、审计正常；受当日无 LAN 转发流量影响 `used_bytes=0`、`blocked=false`，真实超限阻断与 tick 刷新未实机复现，由 11 条单测覆盖。排查发现 220 LAN→WAN 数据面既有缺口（forward policy drop、无 NAT、br-lan eBPF 丢包），临时规则已清理、eBPF 已恢复。三档页面与弹窗无溢出；二进制 68,402,672 B、sha256 `069e6214…`、回滚点 `bak-deploy-d54dc2992-20261219-110218`、`web=84fb5f3c…`，静态资产缺失 0 / 孤儿 0，`RELEASE-OK`；tag `v26.4.4`。限制：30 秒 tick 最多延迟 30 秒；跨日恢复未真实观察；配额与时间表互斥；完整六项门禁未同轮统一跑，发布 `--skip-ci` |
| 2026-12-19 14:35 | 设备治理 C3 `26.5.0` | 新增 `bpf/route/device_guard.h` 与 `device_guard_blocked_mac`：LAN ingress TC 在广播判断后、路由查表前按源 MAC 命中阻断；命中后按目的地址查 `rt4_lan_map`/`rt6_lan_map`，非 LAN 目的 `TC_ACT_SHOT`，LAN 目的放行，保证面板/DNS/SSH 仍可达；IPv4/IPv6 两条路径都有检查，nft `ostium_device_guard` 保留为非 eBPF 路径兜底。修复“阻断假生效”：发现程序实际使用匿名 map（先 8018 后 8197），pinned `landscape/default` 是另一份（7947/8132），仅 nft 与 pinned 有 MAC 时 `.35` 仍返回 200；去掉该 map 的 `LIBBPF_PIN_BY_NAME`，改由 `pin_and_reuse_map` 显式绑定，并在下发时镜像写入所有同名 `device_guard_bl` 活动 map 实例。220 真实设备 `bc:24:11:de:6f:30` / `192.168.5.35` 端到端：临时 `c3-direct-35` Flow（`flow_id=255`，MAC 匹配，target `ens18` WAN）建立后，基线 HTTP 301；暂停 30 分钟、隔离、时间表 15:21–16:21 外、配额 1 KiB（`used_bytes=292931`）四次均 `rc=28` 超时，三次恢复均回到 301；审计 29 条含 `pause`/`isolate`/`schedule`/`quota`/`resume` 与 `quota_blocked`。截图 `audit-2026-12-19-c3/c3-{open,pause,isolate,schedule,quota}-{1440,760,390}.png` 共 15 张，`pageOverflow=false`、`pageOverflowPx=0`，标签 `暂停至 02:51 PM`/`已隔离`/`定时暂停 · 15:21–16:21 外`/`今日配额用尽 313.41 KB / 1000 B` 正常。清理：临时 Flow `61f0a634-4800-4e7f-bd5d-2e61e5e65f86` 已删除，guard `controls=[]`，nft 三集合空，两份 eBPF map 均 0 元素，旧 `/sys/fs/bpf/device_guard_blocked_mac` 7775 根 pin 已 unlink。220 二进制 68,415,792 B、sha256 `a0b2d152…`、回滚点 `bak-deploy-528d9055d-20261219-141919`、`web=cb9d3994…`，静态资产缺失 0 / 孤儿 0，`RELEASE-OK`。限制：skeleton 未复用 pinned map 的根因未完全定位，当前靠镜像写入保证生效；阻断仅按源 MAC，换 MAC/隐私地址不追；临时直连 Flow 已删，`.35` 回到原“默认 Flow 指向不可达 mihomo”状态；`traffic_24h` 仍为 `null`；`v26.5.0` 已打在 C3 提交并推送 main |
| 2026-12-19 17:30 | 规则链解释 D1 `26.5.1` | 新增 `POST /api/v1/services/routing/trace/rule_chain` 与 `RuleTraceRequest/Response`：`lan_to_wan` 依次解析 Flow、Egress、Firewall、Nat、Dns、Proxy，`wan_to_lan` 只解析入向 Firewall 与静态 NAT；Flow 按运行时 `flow_match_map` 优先、配置推导兜底，IP 优先 MAC、最长前缀、同前缀小 `flow_id`；黑名单按目的 CIDR 命中即阻断，入向 NAT 的 `source_cidr` 拒绝保留 NAT `matched` 且最终 `block`。220 六条已知路径：MAC-only→Flow1/ens18、IP `/24` 压 MAC→Flow2/ens18、`203.0.113.0/24`→`firewall.blacklist`、18080→`.35`→`local`、18081 源不匹配→`static_nat.source_cidr`、`d1-trace.example` DNS redirect→默认 Flow 的 `mihomo-tun`→`proxy`。修复两处解释输出：Flow 阶段补 `rule_name`；DNS redirect 的 `summary` 与 `egress` 改为优先使用 redirect 目标，避免“结论 proxy 但 egress 写原 Flow 的 ens18”。限制：GeoKey 黑名单/DNS 规则、nft 默认 forward 策略、IPv6 静态 NAT、域名解析后的后续路由仍列入 `unknown_reasons`；默认 Flow 指向的 `mihomo-tun` link 不在 WAN 注册表，验收不得为代理路径临时建这种悬空 target 的 Flow——实测会让 ens18 入向 TCP 全部不可达，管理面须改走 Tailscale，见台账 DP-155 |
| 2026-12-19 21:25 | 规则链解释 D2 `26.5.2` | 新增 `/flow/rule-chain` 页面（`routes.rule-chain`，侧栏「分流与出口」组、分流策略之后，图标 `flow`）：页头「清空 / 开始解读」，查询条件卡 + 解读结果卡；覆盖方向、已登记设备快捷填充、源 MAC/IPv4/IPv6、目的域名/IPv4/IPv6/端口/协议，入向多 WAN link。`build_rule_trace_request` 纯函数校验源/目的至少各一，MAC、IPv4、IPv6、端口 0–65535；空查询不猜默认路径，`flow_id` 空串不再误判为 Flow 0。入口只有两处：设备页 `.dm-ops`「规则链」传 `src_mac`+`src_ipv4`，Flow 详情页头「规则链解读」传 `flow_id`；只预填不自动查询，Flow 0 显示「预期 Flow · Flow 0」，结果只比对 Flow 阶段 `rule_name` 给命中/不一致/无法确认。多卡页面修掉全局 `.m3-detail-card { height:100% }` 各撑一屏，`.rc-card` 覆盖 `height:auto`；1440 空态正好一屏，390 查询卡 864、结果页 2210，三档无横向溢出。220 终版 `26.5.2 / git=61096cac1`（68,566,544 B，`sha256=101a4ded…`，`web=a7fa21b1…`，回滚点 `bak-deploy-61096cac1-20261219-212103`）：出向 `.35` + `d1-trace.example:53`→代理 mihomo-tun；入向 `198.51.100.10→10.0.0.220:22/tcp` 命中 `mgmt-wan-22`、最终本机/192.168.5.1、NAT matched；设备入口预填 MAC/IP、Flow 入口预填 0 均回读通过。发布链路同轮修三处：门禁后未同步 `landscape-build` 导致旧树错标 `26.5.1/git=69f2a91db`；只传二进制不传前端导致 `web_index_sha256` 停旧值；补前端时缺 `DOCKER_ARCH` 与 `pnpm_cmd.sh`。均已修并写入发布规则。限制：查询不自动刷新；Flow 详情只比 Flow 阶段；220 无已登记设备，下拉为空属正常；自签 220 控制台有 1 类证书提示，应用脚本 200、无 pageerror；`v26.5.2` 已打并推送 |
| 2026-12-19 22:30 | 规则链解释 D3 `26.6.0` | 大轮收口，无规则链功能改动：版本进位 `Cargo.toml`、`Cargo.lock` 13 个内部 crate、`landscape-webui/package.json` → `26.6.0`（`ab54f551b`）；全量门禁 15 项全绿（章 `sha=ab54f551b`、`2026-12-19T13:57:57Z`），前端 `index-CerQeHkv.js` 4,164.25 kB / `index-CuTh0Ide.css` 380.30 kB，二进制 68,577,808 B、`sha256=3d5b439ecace1493685d342688f5a923a6e5380f54a418a80890d768661a334a`。`release_220.sh` 同步构建副本 + 前端 + `DOCKER_ARCH=amd64` 后部署：`/api/version=26.6.0 / git=ab54f551b / web=c5b671e2… / started_at=1797689633`，远端二进制 sha 一致，静态 7 个引用逐个对齐、prune 2 个 scalar 孤儿（8800K→4868K）、引用缺失 0 / 孤儿 0，回滚点 `bak-deploy-ab54f551b-20261219-221349`。220 只读对拍 6 条路径（`d3-` 夹具：2 Flow、1 黑名单、2 静态 NAT、1 DNS；每条 trace 两次）：MAC→Flow1/`ens18`、IP `/24` 压 MAC→Flow2/`ens18`、`203.0.113.0/24`→`firewall.blacklist`、18080→`.35`→`local`、18081 源不匹配→`static_nat.source_cidr`、`d1-trace.example`→`mihomo-tun`→`proxy`；证据 `all_ok=true`、`wrong_count=0`、`nondeterministic=[]`、`read_only_all=true`、`cleanup_restored=true`、`cleanup_swept=[]`。只读口径为 6 条 trace 前后对 Flow rules / 黑名单 / 静态 NAT / DNS rules 四端点快照要求 `before==after`；验收脚本把 WAN link 字段修为 `attach_iface_name`，`ens18` 成为显式期望出口，避免字段缺失时跳过断言。清理后 Flow 0 / 黑名单 0 / 静态 NAT 3 条原有 / DNS 1 条默认，`d3-` 残留 0。限制：解释器仍只判黑名单阻断，nft 默认 forward、GeoKey、IPv6 静态 NAT、DNS 后路径写 `unknown_reasons`；页面查询不自动刷新；220 无已登记设备。证据 `docs/design/audit-2026-12-19-d3/{d3_accept.py,evidence.json}`；`v26.6.0` 已打在 `ab54f551b` 并推送 |
| 2026-12-20 00:15 | 物理链路诊断 E1 `26.6.1` | 新增 `GET /api/v1/system/link-diagnostics` 与 `landscape-webserver/src/system/link_diag.rs`：只读 `/sys/class/net/*` 的接口分类、ifindex/type/MAC/operstate/carrier/MTU/driver/bus/speed/duplex/link 与 statistics（bytes/packets/errors/dropped/collisions/carrier_changes）；缺失字段 `null`，无 sysfs `available=false` + `read_error`。`ethtool` 只补 sysfs 缺失的协商速率/双工与 `-S` 的 CRC/详细错误；220 无 `ethtool` 时 `ethtool.available=false` 且 `reason` 写明降级，接口 notes 同步。carrier 历史每 15 秒轮询写 `LAND_HOME_PATH/link-diagnostics/history.json`（`0700`/`0600`、原子替换、300 条），窗口内多次翻转只记一条观察事件。220 实测：`available=true`、10 接口，`ens18`/`ens19` physical、carrier=true、carrier_changes=2、speed/duplex=null；`br-lan` speed/duplex=null；`lo` type=772；`mihomo-tun` speed=10000/full；临时 veth `diagveth0` 下/上得到 `down`→`up` 两条历史（carrier_changes 3→4），随后删除 veth、重启清空测试历史（`history=0`、`diagveth=0`）。单测 5 条、`test-webserver` 214 passed / 1 ignored、`check --locked` / `clippy -D warnings` / `fmt` 通过。构建期修复 WSL 根盘 `emergency_ro`：`e2fsck -f -y -D`、清理 195G incremental、移动 `E:\WSL\archives` 到 C、compact 后 E 空闲 3.37→156 GB。220 `26.6.1 / git=1f8dded79 / web=5caacf48… / started_at=1797696713`，二进制 68,773,520 B、`sha256=3f1150c3d2df1dccbce7c19900222ec744bbd8bfb034990d031f6741d25d4967`，回滚点 `bak-deploy-1f8dded79-20261220-000612`，静态缺失 0 / 孤儿 0。证据 `docs/design/audit-2026-12-19-e1/{snapshot-26.6.1.json,evidence.json}`；限制：220 无 ethtool，CRC/真实协商速率本轮不可读，E3 实插拔前需再确认；历史为轮询观察事件，不是逐次内核事件 |
| 2026-12-20 02:00 | 物理链路诊断 E2 `26.6.2` | 新增 `systemLinkDiagnostics.ts`、`lib/network/link_diag.ts`、`stores/linkDiag.ts`、`LinkDiagBadge.vue`、`PhysicalLinkSection.vue`，接入拓扑节点、1440 接口表、760/390 列表与详情。字段按 Rust 结构对齐；15 秒轮询、离开即停、请求 `silent`。判断开补 `carrier=null && operstate=down`；错误只算收/发错误、CRC、冲突，丢包只展示；速率/双工/CRC 为 null 显示 `—`。节点 err 红边框、warn 琥珀边框，断链状态徽标改「链路断开」；桌面表新增「物理链路」列，移动列表 `hide-down`。详情含载波/速率/双工/自动协商/驱动/总线/MAC/MTU、错误与丢包、最近 5 条观察事件；无 ethtool 明示降级；虚拟/桥接显示「链路诊断」与“载波随成员变化”。220 `available=true`、10 接口，`ens18` carrier_changes=2、speed/duplex=null，`ethtool.available=false`；`ens19` admin down 后 carrier=null/operstate=down，`br-lan` 同步 down，UI 红边框+红色「链路断开」+“物理载波断开”，恢复后清理历史，最终 `history=0`、carrier_changes=6。18 张截图（normal/brlan/down 各三档），页面与主内容宽度对齐、无页面横向滚动；1440 的既有 Vue Flow/service-pill 与 390 的既有 service-row 溢出不计本区块；自签 220 每档 1 条 SSL 控制台提示、无 pageerror。链路单测 10 条、全量 Vitest 22 文件/135 例、`vue-tsc`、`npm run build` 通过；15 项门禁全绿（章 `sha=8541389f0`、`2026-12-19T17:22:47Z`）。220 `26.6.2 / git=8541389f0 / web=69280b5a… / started_at=1797702477`，二进制 68,780,816 B、`sha256=bbd7cf99…`，回滚点 `bak-deploy-8541389f0-20261220-014002`，静态缺失 0 / 孤儿 0。限制：220 无 ethtool；仅 admin down/up，真实网线插拔留 E3；证据截图保留清理前历史 |
| 2026-12-20 03:55 | 物理链路诊断 E3 `26.7.0` | 版本进位 `Cargo.toml`/`Cargo.lock` 13 个内部 crate/`package.json`，提交 `c01e05b2`；15 项门禁全绿（章 `sha=c01e05b20`、`2026-12-19T19:12:23Z`），release 二进制 68,773,424 B、`sha256=72a20f66…`。220 安装 `ethtool 6.14.2-1` 后 API `ethtool=true`，但两块网卡均为 Red Hat Virtio（06:12.0/06:13.0），`Speed: Unknown!`、`Duplex: Unknown! (255)`、`-S` 无 CRC；API 保持 `null`、UI `—` 是正确降级。E3.1 真实插拔仍阻塞，不能以 admin down/virtio 冒充。E3.2 18 张截图（normal `ens18`、历史 `br-lan` 4 条观察事件、异常 `ens19`）各 1440/760/390；异常为 admin down 造功能态，已明示非物理。220 `26.7.0 / git=c01e05b20 / web=6da815ab… / started_at=1797709851`，回滚点 `bak-deploy-c01e05b20-20261220-034024`，静态缺失 0/孤儿 0；测试历史已清空，最终 `history=0`、`ens19 up`。证据 `docs/design/audit-2026-12-20-e3/`；tag `v26.7.0` 指向 `c01e05b2` |
| 2026-12-20 06:40 | 访客 / IoT 网络 F1 `26.7.1` | 新增 `landscape-webserver/src/system/guest_network.rs` 与 `/api/v1/system/guest-networks`（GET 清单、POST 创建、DELETE `/{id}` 删除）：VLAN 复用 `create_vlan`、DHCP 复用 `DHCPv4ServerManagerService`，新模块只校验、编排、回滚与 nft 隔离；配置落 `LAND_HOME_PATH/guest_networks.json`，子接口固定 `guest<VLAN ID>`。创建事务「建 VLAN → 拉起接口 → 建 DHCP → 写清单 → 应用 nft」，失败逆序回滚；`create_vlan` 只建 link 不拉起，必须显式 `change_dev_status`。删除「停删 DHCP → 删 VLAN → 移除清单 → 重算 nft」，清单为空时同步删除 `guest_networks.nft`。nft 表 `ostium_guest` forward priority `-10`、policy accept，阻断 `guestN ↔ br-lan` 与同父接口不同访客 VLAN 互访，启动从落盘清单重建。前端新增 `systemGuestNetwork.ts`、`GuestNetwork.vue`、中英 i18n 与路由 `/network/guest-networks`：页头刷新/新建、状态条、卡片列表、三步向导；确认页按后端同一规则预览实际地址池，删除二次确认；空态标题→说明→新建，390 向导底栏「取消左 / 下一步右」，单卡 1440 上限 620px。220 实测 `guest100@ens19 UP`、`192.168.60.1/24`、DHCP `0.0.0.0%guest100:67`、nft 两条 drop；删除后 VLAN/表/规则文件/地址池清空。Playwright 220 E2E 创建→有卡→删除→空态，`createOk=true`、`deleteOk=true`、`bodyHasEmpty=true`，1440/760/390 均 `pageOverflow=false`；`docs/design/audit-2026-12-20-f1/` 10 张截图与 `f1-browser-results.json`。限制：访客跨网段已用 veth + 两个 netns 做正反差分：保留 `ostium_guest` 时双向 100% 丢包；在 `iptables` 加显式 ACCEPT 后仍被 priority `-10` 的 nft 丢弃；删表后双向 0% 丢包；恢复规则文件后再次双向 100% 丢包，证明阻断来自 F1 规则，不是基线 `FORWARD policy drop`。仍非真实物理访客主机；只覆盖 IPv4 与单一 `br-lan`；F2 Wi-Fi AP 阻塞（无无线网卡）。版本 `26.7.1`，release 构建与 220 部署见本轮部署记录 |
| 2026-12-20 15:30 | WAN 故障转移 G2 `26.8.2` | 状态机/阈值/回切迟滞/会话粘性/事件与页面落地；15 项门禁全绿；220 单链路验收通过（`degraded` 10 秒、恢复 6 秒、三类 400）；failover/回切/粘性因无第二上行阻塞，不写已验收；部署脚本退出 1 但服务已换新，前端用 hotswap 补齐；PVE 已全部还原 |
| 2026-12-20 16:27 | C1 24h 缺口定位（无版本进位） | `traffic_24h` 非聚合缺陷：`ip_history_splits_24h_and_7d_windows_for_same_device` 证明窗口切分正确；220 直连 WAN 临时 Flow 让真实设备产生 3 行摘要、API 24h 2124/1212 B；默认 `mihomo-tun` 路径 TCP 20/20 失败、0 行摘要，抓包确认 SYN 进 TUN、SYN-ACK 被 `iptables FORWARD policy DROP` 拦在 TUN→LAN；临时 `-i mihomo-tun -o br-lan ACCEPT` 后 TCP 5/5、24h 13786/8004 B。产品未改防火墙，待拍板是否幂等维护 TUN 回程放行；证据 `docs/design/audit-2026-12-20-c1-24h/`，临时 Flow/netns/规则已清理 |
| 2026-12-20 19:55 | 默认 TUN 回程放行 `26.8.3` | 产品按 `refresh_default_router` + 30 秒复核幂等维护 `-i <TUN> -o <LAN> ACCEPT`，退出即删，Docker 只清理不放行；220 仅 `mihomo-tun→br-lan`，TCP 10/10、24h 13786/8004 B/20 连接，重启重建 |
| 2026-12-20 21:30 | Flow 悬空 target 校验 `26.8.4` | `POST /flow/rules` 校验 Interface target 必须在 `wan_links`；未知 link 400 `flow_rule.unknown_link_target`，Netns 不校验；220 拒 mihomo link、收 ens18 link，删除后无残留 |
| 2026-12-20 22:50 | Flow 出口 UI 收口 `26.8.5` | `/flow` 出口下拉不再追加 `mihomo TUN`，只列持久化 WAN link；`flow_rule.unknown_link_target` 补中英文 i18n，用户侧不再见英文原文与 UUID；三档注入假 TUN 验收：400 中文提示、弹窗不关、规则 0→0，重载后仅 `ens18`、页面无横向溢出；15 项门禁全绿，220 `26.8.5 / git=a9a7a7860`，回滚点 `bak-deploy-a9a7a7860-20261220-224213` |
| 2026-12-21 02:15 | 应用管理页信息补齐 26.8.6 | 应用卡补摘要、能力标签、真实资源占用与接线概览；后端 \apps/runtime.rs\ 新增 \esource\（\systemctl show\ 读 MemoryCurrent/CPUUsageNSec/ActiveEnterTimestampMonotonic，缺值与无上限按未知、不补 0），\list_apps\ 必须透传该字段（首轮漏传，前端恒 null）；前端 \lib/apps/format.ts\ + 3 条单测，栅格断点 1100→720，760 起两列。220 三档 4 卡全渲染，\page_overflow_px=0\、卡片无内部溢出，资源为真实读数；四条应用 impact 均 0，接线显示「无引用」。15 项门禁全绿，产物 69,493,008 B / \sha256=d9526d95…\，220 \26.8.6 / git=1a68ad7de\，回滚点 \bak-deploy-1a68ad7de-20261221-020843\ |
| 2026-12-21 01:40 | WSL 构建盘重建 | \ostium-build\ 的 \ext4.vhdx\ 实为**固定盘**，按 1 TB 虚拟容量预占 251 GB，把 E 盘从 15 GB 剩余打到 0.03 GB，WSL 根分区转只读，门禁全部以 \Read-only file system\ 假失败（\--compact\/\--set-sparse\ 因固定盘被 \ERROR_VIRTUAL_DISK_LIMITATION\ 拒绝）。处置：清理 \E:\ostium-ci\ 与两份 \	arget\（\~/landscape-build/target\ 153 GB、\~/ostium/target\ 87 GB）→ \wsl --export\ 8.6 GB → \--unregister\ → \--import\ 动态盘，vhdx 251 GB → 9.6 GB，E 空闲回到 251 GB；新增 \scripts/wsl_disk_guard.ps1\（阈值 40 GB / 剩余 20 GB，\-Maintain\ 走 fstrim + compact），\elease_220.sh\ 增加构建盘预检与 \CLANG\ 兜底（非登录 shell 读不到 \~/.profile\，eBPF build.rs 会退回 clang 18 直接 panic） |
| 2026-12-21 11:40 | 提交前钩子跨平台 | `pre-commit` 的解释器探测由固定 `command -v python` 改为 `python3 → python → py -3` 依次真跑 `-c 'import sys'`：Windows 上 `python3` 常是商店占位 exe，`command -v` 命中但执行失败，旧写法会把「体检没跑」当「体检通过」。两条分支实测：找到解释器输出「✓ 静态契约通过（python）」，PATH 里无解释器输出「体检本次未执行」。§10 补规则 9：新克隆必须 `git config core.hooksPath .githooks`，告警不等于检查过 |
| 2026-12-21 13:05 | 接线拆入口/出口 + Flow 悬空审计 | 应用卡接线从单一引用计数拆成两行：入口复用 `ss -H -lntup`（`system/ports.rs::listen_binds()`，按 `comm` 15 字节截断 + `a / b` 多属主匹配）并按端口归并，出口走 `app_wiring.transparent_egress` + `/sys/class/net/<iface>` 的 `operstate`/`carrier`，网卡缺失是 `missing` 而非「未接线」；只对「全部网卡 / 网卡不在 / 载波断」标黄，入口与出口分开染色（初版单值 `wiringTone` 会把入口行一起染黄，入口按地址平铺时 ZeroTier 一次刷出 26 个地址，两处均已修）。新增只读 `GET /api/v1/apps/{kind}/connection` 与 `GET /api/v1/flow/rules/audit`（`unknown_link` / `iface_absent`，Netns 只计 `unchecked_targets`，不自动清理）。220 三档 `page_overflow_px=0`、无 console error；`singbox-tun` 网卡真不存在（应用 running=true）故标黄。部署 `26.8.7`，`git=unknown`（构建副本直接跑 cargo，未注入 `LANDSCAPE_GIT_SHA`） |
| 2026-12-21 13:45 | 出口区分 TUN 关闭与网卡丢失 | `apps/connection.rs` 增 `tun_flag()` 读 `apps/<kind>/profile.json` 的 `tun_enabled`，`egress_json(row, tun)` 在网卡缺失且 TUN 关闭时置 `state=disabled` 并回传 `tun_enabled`；前端 `EgressState` 增 `disabled`、文案「应用未开启 TUN」，`wiringWarns()` 不把 `disabled` 算告警（关 TUN 是设计，Flow 风险归悬空出口审计）。sing-box 出口由误报「网卡不在」转为不标黄，标黄行 3→2。构建注入 `LANDSCAPE_GIT_SHA`，`/api/version` 由 `git=unknown` 修为 `git=99d171be3`。部署 `26.8.8`（二进制 69,567,184 B、`web_index_sha256=0954952716337120…`，孤儿 0），三档 `page_overflow_px=0` |
| 2026-12-21 13:55 | TUN 开关单一读法 | 新增 `apps::tun_flag(id) -> Option<bool>`（读 `apps/<kind>/profile.json` 的 `tun_enabled`，读不到返回 `None`），`tun_enabled()`、接线出口 `disabled` 判定、`tun_link::tun_enabled_on_disk()` 全部改为调它，去掉「只认 mihomo」与重复读 profile 两份实现；行为不变（调用点本都只对 mihomo 生效）。部署 `26.8.9 / git=f2fe2b4a6`，二进制 69,571,760 B、`web_index_sha256` 未变，回滚点 `bak-deploy-f2fe2b4a6-20261221-084435` |
| 2026-12-21 14:10 | Flow 悬空黄条解包信封 | `/flow/rules/audit` 回 `{ data: {...} }`，而 `get_flow_audit()` 直接返回响应体、`Flow.vue` 读 `audit.value.dangling`，黄条在真机上从未渲染过（后端单测喂的是解包后的对象，真机 `dangling` 又恰好为空）。新建 `lib/flow/audit.ts`（类型 + `unwrap_audit`，不依赖 axios/router），`api/flow/audit.ts` 只留请求与解包，兼容信封与裸体，补 3 条单测；新增 `verify-dangling.mjs` 以夹具触发黄条（只发 GET、不改 220 数据），三档 40/62/146 高、溢出 0、去掉夹具即消失。部署 `26.8.10 / git=6bfd5765`，`web_index_sha256=16b55f2518777350…`，回滚点 `bak-deploy-6bfd5765-20261221-111254` |
| 2026-12-21 15:20 | 信封解包进 scripts 门禁 | 新增 `scripts/check_envelope.py`：扫 `landscape-webui/src/api/**`，凡 `return/=> <axios 实例>.<get/post/…>(…)` 未解包即判红，裸体文件须在头 12 行写 `// envelope: bare` 并附后端证据；自带 `--self-test` 7 项。真仓 38 处归类：`apps.ts`(32)/`prefs.ts`(3) 经核对为 `Json(...)` 直返，加声明；`network.ts` 3 处 VLAN/boot 走 `LandscapeApiResp::success`，改 `unwrap_body(await …)`。新增 `lib/http/body.ts` 唯一解包器，`unwrap_audit` 改为委托它。并入既有 `scripts` 门禁（项数仍 15），`shellcheck`/`python3` 缺失显式 SKIP；负向反证：塞入直返文件判红退出码 1，删除复绿（65 文件、2 个 bare）。提交 `986625e01`（tag `v26.8.11`），部署 `26.8.11 / git=986625e01`，二进制 69,563,408 B / `sha256=70e4c0d5f2a3fcaa…`、`web_index_sha256=b36d88292776460d…`、`[prune]` 8912K→4980K 缺失 0、回滚点 `bak-deploy-986625e01-20261221-131721`；15 项门禁逐项通过（e2e `TOTAL PASS=108 FAIL=0`，前端单测 155 条） |
| 2026-12-21 16:20 | 构建盘瘦身（不清代码） | 体积源头定案：`target/debug/incremental` 单目录 67 GB、`target/debug` 全树 89 GB、vhdx 102.9 GB。清单后 `rm -rf target/debug/incremental`（纯缓存）→ target 93G→28G、根分区 102G→38G；`fstrim -av` 后 `Optimize-VHD -Mode Full` 压缩 `E:\WSL\ostium-build\ext4.vhdx` 102.9→39.5 GB，E 盘空闲回到 211.95 GB；`wsl_disk_guard.ps1` 体检通过。防复发：`ci_local.sh` 固定 `export CARGO_INCREMENTAL=0`，AGENTS §11 记录该源头 |
| 2026-12-21 17:10 | 磁盘守卫改成双判据 | `wsl_disk_guard.ps1` 默认 `MaxVhdGB` 40→45（40 GB 以下已是地板：target 28 GB + 系统 10 GB，39.25 GB 压不动），新增 `MaxIncrementalGB = 2`：`target/debug/incremental` 超 2 GB 就回收，不看 vhdx 大小（该目录实测几次单 crate check 就涨到 651 MB，67 GB 就是这么来的）。`-Maintain` 现在先清增量缓存再 `fstrim` + compact。实测关增量的代价：单 crate `cargo check` 改一行后重跑 73s→22s（开增量 89s→7s，差约 15s/次），整套 15 项门禁重跑多 1–2 分钟 |
| 2026-12-21 18:20 | 26.8.11 三接口真机验证 | 在 220 实测 `POST /interfaces/vlan`（`br-lan.4001`，父 `br-lan`）、`DELETE /interfaces/vlan/{name}`、`POST /interfaces/{iface}/boot/{bool}`：三者都回 `{"data":null}`（`success(())`），证实 `unwrap_body` 改动正确。VLAN 建删两端同步读回、重删幂等 200；`br-lan` boot true→false→true 已复位；收尾接口集合与默认路由不变。顺带暴露两条既有缺陷：写接口对不存在对象回 200（`change_dev_boot_status` 查不到时 `return;`）、bool 路径参数报错直出 `Invalid URL: Cannot parse value …`。证据 `docs/design/audit-2026-12-21-vlan-boot-api/`（README + `verify-vlan.sh` / `verify-boot.sh` / `iflist.py`），提交 `f4b1d14a`；台账 DP-203 |
| 2026-12-21 18:50 | 命令类接口不再把「没做」报成成功 | 新增 `IfaceError`（`iface.not_found` / 404）与 `IfaceManagerService::ensure_iface_exists`；`change_dev_status` / `change_dev_boot_status` 返回 `Result`，原来的 `return;` 换成兜底 `Err`。新增 `ApiPath<T>` 提取器把 `Path` 解析失败转 `request.invalid_path` / 400，公开文案固定「请求路径参数格式不正确，请检查取值」，框架原文只进 `tracing::debug!`，用在 `/status/{bool}`、`/boot/{bool}`、`/wifi_mode/{WifiMode}`。判据边界：命令类 4xx，删除/清理保持幂等 200。单测 3 条（404 契约、`/boot/True` 走 JSON 信封、`/boot/true` 仍 200）。提交 `0ba6c411`，部署 `26.8.12 / git=0ba6c411d`，二进制 69,573,616 B / `sha256=60595ec0c5…`、`web_index_sha256=481fe13ae6…`，`[prune]` 8912K→4980K 缺失 0，回滚点 `bak-deploy-0ba6c411d-20261221-201559`；220 复验 404/400/200 三态与接口集合全部符合 |
| 2026-12-21 20:45 | 磁盘守卫的回收要自证 | `-Maintain` 里 `wsl --manage --compact` 在这版 WSL 上是空操作：根 `fstrim` 回收 964.6 GiB 后 vhdx 仍是 44.05 GB，体积一个字节没变，脚本却已经把「compact 完成」打出来了。改成回收后比对前后体积，缩不到 0.5 GB 且仍超阈值就明说「compact 未生效」并给出管理员命令 `Optimize-VHD -Path ... -Mode Full`，退出码 1——不再把命令没报错当回收成功 |
| 2026-12-21 22:40 | 查询参数也走领域契约 | 与 26.8.12 同一缺陷类：带类型 `Query<T>` 解析失败时 axum 回纯文本 `Failed to deserialize query string: …`。新增 `LandscapeApiError::QueryRejection`（`request.invalid_query` / 400，公开文案「请求查询参数格式不正确，请检查取值」，原文只进 `tracing::debug!`）与 `ApiQuery<T>` 提取器；52 处 `Query<…>`（23 个文件）全量迁移，同批带类型 `Path<…>` 一并收敛，清掉迁移后未用的 axum `Query`/`Path` 导入。新增 `scripts/check_extractors.py`（`Query<…>` 与带类型 `Path<…>` 判红、`Path<String>` 放行、`--self-test` 9 条断言）并入 `scripts` 门禁，门禁项数仍 15；负向反证注入裸 `Query` 判红、还原复绿。另记运维口径：本机 WSL vhdx 开 sparse 会让 ext4 目录块校验失败转 `emergency_ro`，禁止再开，恢复靠 `e2fsck`（必要时 `-b 32768`） |
| 2026-12-22 12:05 | Wi-Fi 访客 AP F2 `26.8.14` | 新增 `landscape-webserver/src/system/wifi_guest_ap.rs` 与 `GET/PUT/DELETE /api/v1/system/wifi-guest-ap`、`POST …/preview`：输入结构化字段、服务端生成 hostapd 配置；hostapd 交给 `wifi_service`、地址池交给 DHCP 服务、隔离用独立表 `ostium_wifi_guest`；`bootstrap.rs` 追加 `apply_persisted_isolation()`。验收暴露三条真缺陷并修掉：接口未登记 → `change_zone(Lan)`（WAN 分区拒绝、撤销只退自己登记的）；未分区 → `Undefined` 同样登记；`apply` 是 upsert → 必须带库里 Wi-Fi/DHCP 的 `update_at`，否则第二次保存 409。220 用 `mac80211_hwsim` 三 radio：起 AP、两客户端 DHCP 拿租、`isolation=true` 双向计数丢弃 + 客户端互 ping 不通、`false` 时表删 + 互 ping 通、重启后 nft/hostapd/地址恢复、`DELETE` 幂等（二次 404）。门禁 15 项全绿（`sha=141b42c71`），二进制 69,818,832 B / `sha256=d125c75fed0a3274…`，回滚点 `bak-deploy-141b42c71-20261222-113957`。另记两条构建坑：`wsl -- bash -lc '… &'` 的后台任务随会话被杀（改用工具后台任务占住 `wsl.exe`）、往构建副本 `cp` 必须 `md5sum` 双侧核对（否则 check 的是旧文件） |
| 2026-12-22 13:40 | 访客 AP 三档全流程收口 F3 `26.9.0` | 在 `26.9.0` 上把访客 AP 的建/看/改/拆在 1440/760/390 走通，修掉四条真缺陷：① `api/systemWifiGuestAp.ts` 裸 `axios.create` 未接 `applyInterceptors` → 整页 401（新增 `scripts/check_api_interceptors.py` 并入 `scripts` 门禁，`--self-test` 4 条，项数仍 15）；② `n-modal preset="card"` 只写 `max-width` 被内联 `width: calc(100vw - 24px)` 吃掉，1440 撑到 1416（改 `width: min(640px, calc(100vw - 32px))`）；③ 编辑态空口令本应沿用旧口令但后端无条件校验导致 preview/apply 双 400（`validate_input(input, existing)` 兜底 + preview 打码 `********`，单测 13 条）；④ `create_wifi_service` 只 `kill()` 不 `wait()`，每轮重配/拆除留 `<defunct>`（补 `wait()`，实测恒 0）。三档 `page_overflow=0`/`modal_overflow=0`/无 alert，有 STA 客户端现场；门禁 15 项全绿（`sha=de949f025`），二进制 69,813,744 B / `sha256=a948818d9c87ecc1…`、`web_index_sha256=391a4b52…`（前端未改）、回滚点 `bak-deploy-de949f025-20261222-132646`，220 `26.9.0 / git=de949f025`。UPnP 未实现，不以文档口径冒充交付 |
| 2026-12-22 16:00 | WAN 质量策略大轮收口 G3 `26.9.1` | 220 断网验收暴露「面板绿灯、整机无外网」：删掉内核默认路由后状态 27s 内自己回 `normal` 且路由守卫不重装，同时 `wan-quality` 公网 100% 丢包。两条根因——探测走每轮临时 `probe_host/32` 绕开默认路由；`reconcile_kernel_default_ipv4` 只比对内存缓存，外部删路由后缓存仍等于期望值直接 return。修法：core 命中缓存后回读内核实际默认路由再判定（新增 `kernel_default_ipv4_consistent()`，内核读取收进 `RouteTableDataplane::read_kernel_default_ipv4`，单测可注入）；failover 每轮核对默认出口，不一致先 `refresh_default_router()` 再 200ms×10 复核，不绕过唯一写者；事件改按观测事实记 `egress_route_repaired` / `egress_route_lost`（覆写 `state_reason`，不抢状态机）/ `egress_route_restored`。顺手修掉门禁与发布链假绿：`ci_local.sh` / `release_220.sh` 用 `tar` 同步源码保留旧 mtime，cargo 判未变更而跳过重建，新加单测根本没进二进制（171 而非 175），改为共享 `scripts/wsl_sync_lib.sh` + `rsync -rlpc --no-times --delete`（没变的文件不碰、变了的写成当前时间）。220 实测：删默认路由 → 2s 内重装回 `default via 10.0.0.1 dev ens18`，落 1 条 `egress_route_repaired / success`，`state` 保持 `normal`，验收后 failover 回基线 `enabled=false`。门禁 15 项全绿（`sha=c41c48319`），二进制 69,839,568 B / `sha256=b7fb0080…`、`web_index_sha256=684e74c9…`、`[prune]` 8932K→5000K 缺失 0，回滚点 `bak-deploy-c41c48319-20261222-155105`，220 `26.9.1 / git=c41c48319`。边界：单链路只证明「策略与实际出口一致」，主备切换仍缺第二上行（PVE 禁写） |
| 2026-12-22 18:25 | 电源与磁盘健康 H1 `26.9.2` | 新增 §11「电源与磁盘健康（H1 起）」与后端 `system/power_health.rs`（14 条单测）：`upsc` 读 NUT 四态（`LB` 优先 `OB`）、`smartctl -j` 取健康/温度/通电时长/属性 5·197·198 与三项阈值，字段全 `Option`、缺即 `null`；配置与事件 `0700/0600`、`json.tmp` 原子替换、200 条上限、只在状态变化时记。实机逼出四个自身缺陷并修掉：零参 `upsc` 报 `invalid UPS definition`（空名字按默认段 `ups` 查并回写 `name`）、QEMU `temperature.current=0` 被当真实温度（不支持 SMART 时清 `None` + 2 条单测）、工具被卸后 payload 自相矛盾（`snapshot_from` 改写为「未安装」并保留 `/sys` 事实）、前端时间 `toLocaleString` 出美式格式且设置卡铺满整行（`Intl.DateTimeFormat` + 限宽 760）。门禁链另一坑：`landscape-types/node_modules/axios` 符号链接被 rsync 同步进 WSL 造成 axios 双身份、`vue-tsc` 报 `TS2345`，`scripts/wsl_sync_lib.sh` 增 `--exclude=/landscape-types/node_modules`。220 验到三种降级：有工具无设备、工具被卸、盘不支持 SMART，均给真实原因且数值全 `null`。门禁 15 项全绿（`sha=41431f681`），二进制 70,046,032 B / `sha256=08940e10…`、`web_index_sha256=58d70845…`、`[prune]` 8956K→5024K，回滚点 `bak-deploy-41431f681-20261222-182507`，220 `26.9.2 / git=41431f681`。边界：无 UPS、`sda` 是 QEMU 虚拟盘，正样本只由单测与 JSON 夹具覆盖，不用 `dummy-ups` 伪造在线 |
| 2026-12-22 21:40 | 上游可用改动吸收 `26.9.3` | 上游 `4d61c837`→`57e4d7dc` 已走 195 提交 / 1610 文件，我方重叠 225 文件，整仓 merge 不可行，按「取意图不取代码」移植三条：PPPoE 有界指数退避（5→300 秒封顶）+ 载波恢复唤醒（新增 `pppoe_client/carrier.rs`，`RTMGRP_LINK` 只认目标 ifindex 的 down→up）、v4/v6 分族默认出口（`owner_sort_key` 排序取一，v6 与 v4 共用选择器、各取快照不嵌套持锁）、接口 zone/VLAN 归属校验（`iface_ownership.rs` 四个纯函数 + `IfaceError` 1→9 码，替掉 F2 的 `change_zone(Lan)` 补丁）。顺带修 `/proc/net/if_inet6` 字段错位（plen 取第 3 字段）与两处门禁黑洞（`landscape-core` 175 条、`-p landscape --lib` 571 条单测从未进门禁），门禁 15→17，新增 §10 规则 10/11。220 实测：VLAN 归属 23/23（WAN 父口 409、同名 409、同槽 409、子接口拦截两侧 409、`lo`/`br-lan` 422、VID 4095 422、未知对象 404、收尾复原分区）；PPPoE 退避 5→10 秒两档、对端 `ppac` down→up 后 0.00 秒离开退避并落 `previous_retry_count=2`、起 AC 4.3 秒 online 并保持 20 秒、停 AC 回 dialing。门禁 17 项全绿（`sha=9334a3ebf`），二进制 70,108,144 B / `sha256=60912a884c93fb9d…`、`web_index_sha256=ea6c14ae…`，回滚点 `bak-deploy-9334a3ebf-20261222-212252`，220 `26.9.3 / git=9334a3ebf`。边界：v4/v6 分族只有单测（无 IPv6 WAN）；300 秒封顶与 160→300 段只有单测；单臂 `br_lan` 口径未确认且 220 的 LAN 桥是 `br-lan`，该分支实机走不到 |
| 2026-12-23 00:35 | 电源/磁盘事件接进告警中心 H2 `26.10.0` | `alerts.rs` 增 `scan_power_health`/`scan_power_events`（与 `scan_failover` 同构的扫描器 + `power_cursor` 游标；`PowerHealthEvent.seq` 由 `push_event` 递增，`load_events()` 升 `pub(crate)`），首轮无游标按 `(target,kind)` 取最后一条，以免「永远没有 UPS」永不告警；`power_action` 定级：`ups_low_battery` critical、`ups_on_battery`/`ups_unavailable`/`smart_warn` warning、`smart_unavailable` info，`ups_restored`/`smart_clear` 只关同类。**告警口径新增一条**：同一 `dedupe_key` 只要还有未 `resolved` 的告警就不新开（`InsertMode::OnlyWhileUnresolved`），`resolved` 只由系统确认恢复置 true、用户 ack 不算——否则每次重启重放的 `*_unavailable` 会把已 ack 的告警重新点开（`Dedupe` 300 秒窗口的告警疲劳）。前端 `components/overview/PowerHealthSummary.vue` 挂概览「服务健康」与「分流拓扑」之间，60 秒同拉健康与未确认条数。220 验到两条稳态告警、ack/ack-all、重启后 `power_cursor` 6→8 且条数不变、三档无溢出；恢复后再开只有单测，硬件正样本仍缺 |
| 2026-12-23 20:05 | 可观测性导出 J1 `26.11.1` | 新增 `landscape-common/src/observability/{mod,syslog}.rs` 与 `landscape-webserver/src/system/observability/{mod,flow}.rs`、`.../snmp/{mod,ber,mib,usm}.rs`：配置走独立 `LAND_HOME_PATH/observability.json`（`0700`/`0600`、`json.tmp` 原子替换、`ArcSwap` 热生效、`POST /api/v1/system/observability/reload`），`GET` 只回 `community_configured`/`auth_secret_configured`/`priv_secret_configured` 三个布尔。SNMP 只读：Get/GetNext/GetBulk，SET 全拒（v1 `readOnly(4)`、v2c 与 v3 `noAccess(6)`），Trap/Inform 不做，MIB-II `system`/`interfaces`/IPv4 `ipAddrTable` 共 289 条 OID，无 PEN 故 `sysObjectID=zeroDotZero`；USM 三档 + MD5/SHA1/SHA224/256/384/512 + AES-128-CFB/CBC-DES，认证校验是「auth 参数区间就地清零后重算 HMAC」（记 `auth_offset`，不重编码），级别不足回 `usmStatsUnsupportedSecLevels`。远程 syslog 是常驻 `tracing` Layer（registry 只能初始化一次 → 开关必须运行时可改，有界 1024 `try_send`、满丢最旧计 `dropped`、转发器自身 target 跳过防自噬）+ RFC5424；NetFlow v5 靠新增 `FlowTotal`/`collect_flow_totals` 取累计值做差，一条连接拆两条单向记录，`finalized` 末次增量后不进下一轮基线。**220 实机逼出八条真缺陷**（均留单测）：隐私密钥取错来源（用 auth key 当 priv key）、DES 盐/IV 不符 RFC 3414 §8.1.1.1、安全级别可降级、`scopedPduData` 一律 OCTET STRING（明文必须是 ScopedPDU SEQUENCE）、明文 scoped 丢 SEQUENCE 头、回包 HMAC 用错密钥、REPORT 带 priv 位且该签名的要签名、加密盐固定常量改纳秒播种；另修五处测试自错（epoch 差 16 小时、OID 首段非 varint、GETBULK 位置复用、v3 security 只拆一层、NetFlow 布局偏移）。门禁 17 项全绿（`sha=50ab0a1d9`），二进制 71,250,768 B / `sha256=b66ed1c1a51ebce3…`、`web_index_sha256=ae4cde6f…`（J1 未动前端）、`[prune]` 8988K→5056K 缺失 0、回滚点 `bak-deploy-50ab0a1d9-20261224-033906`，220 `26.11.1 / git=50ab0a1d9`。220 官方产物验收：v3 AES 与 DES 正向、walk/bulkwalk 正常、降级 `Unsupported security level`、错口令 `Timeout`、SET `noAccess`、v2c/v1 同套；syslog 189 行（PRI 134、RFC5424）、flow 17 包 / 424 条（`version=5 engine_id=7`）；netns LAN 客户端 ping 2/2 + 出网 301。边界：只做 v5（无 v9/sFlow）、监听固定 `0.0.0.0` 不可选接口、syslog 仅 UDP 无 TLS、未做采样、不发 Trap/Inform |
| 2026-12-24 09:40 | 可观测性导出 J2 `26.11.2` | 新增设置页第 5 组「导出与监控」三卡（`ObservabilityConfigCard.vue` + `LabelHint.vue`、`api/systemObservability.ts`、`stores/observability.ts`、中英 i18n），三元目标测试端点 `POST /system/observability/test/{snmp,syslog,flow}` 统一 200 + `ok`/`unconfirmed`/`failed` 三档结论，探测体改为 `Bytes` 自判空 + `ProbeUpdate` 分段可选（`Option<Json<_>>` 在带 Content-Type 空 body 时必 400）；syslog 加 `RETRY_DELAYS=[200ms,1s]` 与 `retried`/`consecutive_failures`，flow 加 `consecutive_failures`；告警 `SYSLOG_FAILURE_THRESHOLD=5` / `FLOW_FAILURE_THRESHOLD=2`、`observability_plan` 纯函数、`dedupe_key=observability:*`、`OnlyWhileUnresolved` + `close_matched` 自动确认。UDP 失败可见性三轮收敛：未连接 socket 收不到 ICMP → 连接态缓存（首条必成功、重试盖证据）→ 失败态才校验形成自锁，最终 `UdpSink.fresh` 让「新建连接首条无条件校验一次」。220 实测：空 body 200、坏 JSON 400 可读、UDP `unconfirmed`、TCP `ok`、死端口 `failed`、snmp `ok`；死目标下 `failed` 218→249 / `streak=31` / 告警「连续 49 条投递失败（重试 100 次）」，恢复后 `streak=0`、告警自动确认、监听端实收 38 行。门禁 17 项全绿（`sha=55e6eaf58`），二进制 71,382,672 B / `sha256=2da91549…`，回滚点 `bak-deploy-55e6eaf58-20261224-094004`。边界：syslog UDP 只能 `unconfirmed`；三张前端卡无浏览器截图 |
| 2026-12-24 12:30 | 可观测性导出 J3 收口 `26.12.0` | 本轮不加功能：在 220 上用官方产物跑三端实机验收——SNMP v2c 与 v3 authPriv（SHA-256/AES-128）walk `.1.3.6.1.2.1.1` 七行一致、降级回 `Unsupported security level`、`snmpset` 两档 `noAccess`、`snmpbulkwalk ipAddrTable` 正常；syslog UDP+TCP 35 行全合 RFC5424（`PRI=134`、app-name `ostium`、msgid 模块名）；NetFlow v5 收 20 报文 / 540 记录、序号严格递增、正反成对、`failures=0`。断链 140 秒开出 `observability:syslog|flow` 两条告警，恢复 95 秒内 `resolved/ack` 并自动追加确认说明。修掉截图暴露的卡面缺陷（`4ef5cbd2`）：`ObservabilityConfigCard.vue` 新增 `last_error`/`streak`/`failing_now` 三个 computed，`streak>0` 才用告警色，已恢复降为 `--hig-text-2` 并加「上次失败：」前缀，i18n 新增 `obs_last_error_stale`（中英各一条）。版本进位单独成提交 `de5c36b8`，使产物 git 戳、提交、tag 三者一致。门禁 17 项全绿（`sha=4ef5cbd2f`），二进制 71,381,104 B / `sha256=dfb7d42e7fa147dd…`，回滚点 `bak-deploy-4ef5cbd2f-20261224-121007`，`web_index_sha256=910a9968…`；截图落在 `docs/design/audit-2026-12-24-j3/`（1440 / 760 两档，填补 J2 无截图边界）。边界：接收端与设备同机（`127.0.0.1`）未跨机；SNMP 仍绑 `0.0.0.0`；syslog 无 TLS、过滤只有 `min_level`；flow 只有 v5、不采样；阈值（5 条 / 2 轮）仍是实现内定数 |
| 2026-12-24 16:06 | LLDP 被动邻居发现 K1 `26.12.1` | 只做被动收：`system/lldp.rs`（约 700 行、8 条单测）用 `AF_PACKET`/`SOCK_RAW`（`ETH_P_LLDP=0x88CC`）每接口一线程 `recv`、`SO_RCVTIMEO=5s` 节拍，接口从 `/sys/class/net` 取 `type=1` 并跳过 `lo` 与 `veth/docker/virbr/lxcbr` 前缀，supervisor 60 秒补扫；TLV 解 chassis/port/ttl/port desc/sysname/sysdesc/mgmt，ID 子类型 4（MAC）与 7（本地字符串）分类型解、其余十六进制兜底，单层 802.1Q 可剥，长度越界报错不猜，缺 chassis/port/ttl 判坏帧；邻居按 `(iface,chassis_id,port_id)` 归并刷新，`snapshot()` 剔除过期，单条最长 3600 秒、上限 256 条。路由 `path="/lldp"` **必须是一段字面量**（前端 `api.get("")`）：拆成 `/lldp/neighbors` 时契约探针拿不到同名后端路径原子，判 P0「前端调了后端没有的分支」。前端 `LldpNeighborSection.vue` 挂拓扑板卡与详情面板之间，空态按「不支持 / 没在听 / 在听但没收到」分句，`stores/lldpNeighbors.ts` 15 秒轮询、进出页面 START/STOP。截图逼出缺陷并修（`f2362946`）：≤760 表格转纵向只剩一串值，给 `td` 加 `data-label` 用 `::before` 打字段名、内容包 `.lldp__val` 保 `min-width:0`；clippy 两处判红就地修（`min().max()`→`clamp()`、去多余 `as u16`）。发布走 Windows 计划任务持 `wsl.exe`（WSL 3.0.5 没有生效的 `vmIdleTimeout`，最后一个客户端退出即停发行版，后台构建会被连带杀掉），门禁与构建因此能一次跑完。门禁 17 项全绿（`sha=f2362946d`），二进制 71,496,432 B / `sha256=81410b32d487…`、`web_index_sha256=2f5ceaf64d90…`，回滚点 `bak-deploy-f2362946d-20261224-160636`，220 `26.12.1 / git=f2362946d`。220 实测：`listening=7`/枚举 8 口（`wlan2` down 单列原因）、空态正确；临时 `veth`（`lldpt0`/`lldpt1`，名字不带 `veth` 前缀才被枚举）+ netns 从对端注帧后 `02:11:22:33:44:55 / Gi1/0/24 / sw-lab-1 / 192.168.5.2 / ttl=600` 全部落位，`ttl=20` 刷新后 25 秒内剔除回空态；三档截图在 `docs/design/audit-2026-12-24-k1/`。边界：只听不发、无真实交换机对端（厂商 TLV 组合未验）、拓扑画布未把邻居画成节点、`mgmt_addr` 只取第一条、过期只有整条剔除 |
| 2026-12-24 22:15 | 拓扑叠加 LLDP 对端 K2 `26.12.2` | 口径按 A 案：**LLDP 是只读叠加层**，自动对端不改手工接线、手工接线优先，冲突只挂出来不自动改写。归并在 `lib/network/lldp_peers.ts`（纯函数、11 条单测）：按 `chassis_id` 把邻居归成「一台对端」，链接键 `(对端, 本地口, 对端口)` 所以同机箱多口各成一条；同一对端多条邻居按「先到的空值不覆盖后到的非空」合并；`local_of(iface)` 只读注入本机手工归属（`controller`/`zone`/`up`），叠加层不写回。冲突三类：`iface_multi_peer`（一个本地口看得见多台对端，中间有台不说话的交换机）、`peer_multi_iface`（同机箱多口，如双上联）、`peer_on_wan`（对端在 WAN 侧，是上游不是内网）。画布 `NetFlow.vue`+`PeerNode.vue`：对端是本机口右侧虚线卡（`200×96`、列优先、超视口换列），带 `LLDP` 来源徽标与冲突标签，锚点取本地口节点，边虚线；`PeerDetailCard.vue` 写明「只读叠加：由 LLDP 被动发现，不修改本机手工接线」并给机箱 ID / 管理地址 / 系统描述 / 本地口与手工归属（如「桥 br-lan」）/ 对端口 / 剩余有效期；选中对端与选中本机口互斥。截图与现场逼出五条缺陷并全修：首帧 `fit` 早于邻居到达→节点落在视口上方被顶部工具条盖住、点下去命中 `.pg-toolbar` 打不开详情卡（新增 `peers_within_view()`，按 8px 余量核对 `.vue-flow__node-peer` 与容器矩形，越界重排/重 fit）；≤760 换移动列表后叠加整块消失（补同源对端列表 `topology-peer-list` 并接回详情卡）；详情卡头 390 档硬切（说明换行）；接口消失后邻居要等 TTL（改为立刻作废）；桥口瞬时 `ENETDOWN` 被当致命错误（见下条）。**后端同轮修 `spawn_listener` 一错判死**（`aacd0933`）：`recv` 非超时错误就把 `listening=false` 写死并收线程，而 supervisor 见名字还在永不重启——桥口收编进网桥、拓扑变化、无线口重上电都会短暂 `ENETDOWN`，这个口就永久哑掉且 UI 一直挂「收包失败：Network is down」。改为「关套接字 → 退避 2/4/8/16/30 秒 → 重开」，开前先看 `operstate`（`down` 记「接口未启用（down），等链路恢复后自动重连」），恢复后自清错误且不清 `frames`/`last_frame_at`，快照 `last_error` 改为「先接口级、后全局」；新增 3 条单测（退避单调封顶、`EAGAIN/EINTR/WouldBlock` 算节拍而 `ENETDOWN/EBADF` 不算、重连后错误清空计数保留），后端共 11 条。门禁 17 项全绿（`sha=aacd09336`、`time=2026-12-24T13:44:03Z`），二进制 71,502,576 B / `sha256=dedcc22a…`、`web_index_sha256=594a3890…`、静态 `missing:0 / orphan:0`、回滚点 `/root/.ostium/bak-deploy-aacd09336-20261224-220539`，220 `26.12.2 / git=aacd09336`。220 实测：`lanp0`（veth 收编进 `br-lan`）+ netns 注帧，邻居 `sw-lab-1 / Gi1/0/24 / 192.168.5.2 / ttl=600`，本地归属读到手工「桥 br-lan」；`lanp0` down 后 6 秒内 `listening=false`+「接口未启用（down）」，up 后自动回 `listening=true`、`frames` 27→29→32 继续涨、错误清空；短 TTL 注帧 25 秒回空态；三档 1440/760/390 截图 `page_overflow=0`、`card_overflow=0`，证据在 `docs/design/audit-2026-12-24-k2/`（10 张）。边界：只听不发；仍无真实交换机对端（厂商 TLV 组合未验）；画布坐标不持久化；冲突只有三类；`mgmt_addr` 只取第一条；WAN 侧只标注不作判定 |
| 2026-12-25 00:10 | K 大轮收口 `26.13.0` | 本版不含新功能，只把 K1（`26.12.1`）+ K2（`26.12.2`）并成一条对外能力线，并把未结事项写死，避免后面被当成「已经验过真交换机」。对外口径四条：**只听不发**（对端看不到本机，过期取决于对端 TTL）、**只读叠加**（不改手工接线，冲突只挂来源）、降级分三句（不支持 / 没在听 / 在听但没收到）、桥口瞬时 `ENETDOWN` 退避 2/4/8/16/30 秒重连且恢复自清错误、计数不清零。**验收状态：真交换机互通标阻塞**——已过：前端 11 条 + 后端 11 条单测、220 上 veth+netns 合成帧三档截图、桥口抖动自愈实测；未过：与真实交换机/AP 的厂商 TLV 组合互通（缺硬件，不是缺陷未修）。门禁 17 项全绿（`sha=2579a0a0f`、`time=2026-12-24T15:46:29Z`），二进制 71,502,480 B / `sha256=678371de…`、`web_index_sha256=85ca5072…`、静态 `missing:0 / orphan:0`、回滚点 `/root/.ostium/bak-deploy-2579a0a0f-20261225-000839`，220 回读 `26.13.0 / git=2579a0a0f`、LLDP `supported=true / listening=4 / neighbors=0`（夹具已清）。边界：画布坐标不持久化、冲突只有三类、`mgmt_addr` 只取第一条、邻居过期整条剔除无半衰提示、WAN 侧只标注不作判定。结论：LLDP 定位是让拓扑长出手工没记的那部分，不替代手工接线；下一步入口是「自动发现 vs 手工接线差异清单」，属新口径需先拍板 |
| 2026-12-25 04:16 | 差异清单与收编台账 K4 `26.13.1` | 口径：**现实**＝LLDP 被动邻居（本地口 + 机箱 + 对端口），**记录**＝用户确认过的 `LAND_HOME_PATH/topology/peer-claims.json`，差异＝差集，只有三态 `new_links`（发现但没记下来）/ `confirmed_links`（两边都有）/ `vanished_links`（台账有、当前看不见，再分 `iface_absent` 接口不在了 / `not_heard` 接口在但收不到）。**硬边界：收编只写台账，绝不写接口配置**——控制器/分区归属与数据面一律不碰，K2 的「手工接线优先、LLDP 只读叠加」不破；不做「按差异自动生成手工接线」。台账 `(本地口, 机箱 ID, 对端口)` 唯一、上限 512 条、目录 `0700` / 文件 `0600`、同目录 rename 原子替换、坏文件按空表启动。后端 `system/peer_claim.rs`（约 640 行、7 条单测）+ `GET /system/lldp/diff`、`POST /system/lldp/claims`、`DELETE /system/lldp/claims/{id}`，四错误码 `lldp_claim.invalid/conflict/not_found/store_failed` → 400/409/404/500；`app/mod.rs` 里 `peer_claim` 必须 `Arc<>`（直接放值会让 `LandscapeApp: Clone` 编译失败）。前端 `api/systemLldp.ts` 另起 `claimApi` 实例（原实例 baseURL 无尾斜杠，拼子路径会变 `lldpdiff` 也是契约探针的雷区）、`stores/lldpNeighbors.ts` 15 秒轮询一并刷 diff、`PeerDiffPanel.vue` 折叠条「差异清单 N」+ 一行 `未记录 x · 已确认 y · 看不见 z` + 三组列表 + 收编/撤销，读失败「稍后自动重试」，≤760 转两行。**第一次发布（`b7dd93bf`）后 API 验收撞出真缺陷**：删掉 `lanp0` 后 3 秒仍报 `not_heard`——判据读的是监听器接口表（supervisor 每 60 秒补扫），窗口内「接口已没」被说成「收不到帧」；修（`700c654d`）：`diff()` 的 `present` 以内核现况为准（注入式 `IfaceLister`，默认读 `/sys/class/net`），读不到才退回监听器视图（宁可说收不到，不乱报接口没了），补单测 `vanished_reason_follows_live_ifaces_not_listener_snapshot`。220 API 级验收 **32 项全过**（三态计数、收编后 `claim_id`/`note`、权限 700/600、重复 409、空接口/超长备注/控制字符 400、撤销未知 404、停发过 TTL 判 `not_heard`、恢复回 `confirmed` 且台账条数不变、删接口判 `iface_absent`、撤销后归零）。三档 1440/760/390 截图在 `docs/design/audit-2026-12-25-k4/`（面板宽随卡 1152/728/358、`page_overflow=0`、`body_overflow=0`、console error 0、4xx/5xx 0）。门禁 17 项全绿（`sha=700c654d0`、`time=2026-12-24T18:11:25Z`），二进制 71,689,232 B / `sha256=603405fb…`（远端一致）、`web_index_sha256=2b63ad78…`、`[prune]` 9044K→5112K 缺失 0 / 孤儿 0、回滚点 `/root/.ostium/bak-deploy-700c654d0-20261225-022907`，220 回读 `26.13.1 / git=700c654d0`。边界：`note` 只有后端与展示、界面未做备注输入（收编传 `null`）；三态只对账不自动修复；`vanished` 只有两种原因；真交换机互通仍标阻塞 |
| 2026-12-25 09:10 | mDNS 反射 L1 `26.13.2` | 口径三条写死：**默认关闭**（没配置 / 坏文件 / 白名单空 / 接口不足两个，都等于不反射）、**只反射白名单**（报文里出现的每一个服务类型都点名才转发，出现未点名的整条丢弃，不做逐条裁剪）、**不额外占 5353**（`AF_PACKET` 旁路收帧，`binds_5353=false`；Ostium 自身就坐着 `0.0.0.0:5353`，所以口径只能是「不给 5353 增加监听者」，不能写成「没人占 5353」）。实现 `system/mdns_reflect.rs`（约 1200 行、10 条单测）：每接口 `AF_PACKET(ETH_P_IP)` 只吃 `UDP:5353`，`PACKET_IGNORE_OUTGOING` + `sll_pkttype==PACKET_OUTGOING` 双保险丢自己回声（否则出口再收一次成回环），802.1Q 按 `0x8100` 重读 ethertype；转发用单个未 bind 的 `AF_INET` 套接字，`IP_MULTICAST_IF` 指出口地址、TTL=255，出口＝参与接口里除入口外每一个有 IPv4 的口（没有的跳过并记 `last_error`）。白名单条目归一化（大小写 / `.local` / 非法尾缀 400）、子类型归父、`_dns-sd._udp` 不默认放行、上限 32；去重是**窗口**不是记录 TTL（`cache_ttl_secs` 0–60，key=(入口 fd, 载荷哈希)，`0`=不去重，表上限 2048）。接口 `GET/PUT /api/v1/system/mdns-reflect`，错误 `mdns_reflect.invalid`(400) / `mdns_reflect.store_failed`(500)，配置 0700/0600 原子替换、坏文件按关闭启动；`reconcile()` 每秒刷新接口地址，接口晚拿到 IPv4 不需要重存一次。门禁 17 项全绿（`sha=12f1f3cef`），220 `26.13.2 / git=12f1f3cef`、二进制 71,820,176 B / `sha256=17c6900c…`、回滚点 `bak-deploy-12f1f3cef-20261225-084037`，现场验收 30 项全过。边界：只做 IPv4（`ff02::fb` 不做、`ipv6_reflect=false` 明示）、不做 mDNS 代理应答、不做设备级 ACL、真设备（AirPlay / 打印机）跨 VLAN 联调在 L3 |
| 2026-12-25 11:50 | mDNS 反射设置页 L2 `26.13.3` | 界面只在设置页「网络」组加一张整行卡，不新开页面：卡头三态（运行中 / 已停止 / 已关闭）+ 保存，开关行整行可点，接口多选上限 8、选项带 IPv4、无地址当场提示「只能收不能发」，白名单逐条添加（`_xxx._tcp|udp` 校验、去重、上限 32、回车即加、单条可删），去重窗口 0–60 秒，一行七计数 + 最近转发时间 + 「只做 IPv4」，下方「最近事件」20 条可清空。后端补 `events[]`（五种 `kind`、环形 20 条、未点名与去重只计数不记日志）、`candidates[]`（内核现况 + 已配置但已消失）与 `POST /events/clear`（只清事件不动累计计数）。10 秒轮询且草稿脏时不回写。**验收口径沿用 DPP §7.7**：稿侧渲染 `docs/design/audit-2026-12-25-l2/mdns-card-{1440,760,390}.png` + 机侧原图 `mdns-card-220-{1440,760,390}.png`，不拼对照板。机侧截图逼出真缺陷：白名单条目放进 `.n-form-item-blank` 被设置页 `grid-template-rows: 32px auto` 压掉、还叠到「去重窗口」输入框上（1440/760 chip 完全不可见）——条目移进 `#feedback` 行、输入行只留输入框与按钮。边界：只做 IPv4；白名单粒度是服务类型，设备级 ACL 未做；日志只在页面留 20 条、不可导出。`release_220.sh --skip-ci` 上机 `26.13.3 / git=7e535eb82`，回滚点 `bak-deploy-7e535eb82-20261225-112752`。 |
| 2026-12-25 17:05 | mDNS 反射 IPv6 与环路抑制 L3 `26.13.4` | 载荷按族分派：`payload_v4` 原逻辑不变，新增 `payload_v6` 只认固定 40 字节头 + `next_header==UDP(17)` + 目的端口 5353（**扩展头一律不做**，宁可漏转不猜偏移）；采集从 `ETH_P_IP` 改 `ETH_P_ALL`，发送侧新增 `open_send_socket_v6()`（`AF_INET6` + `IPV6_V6ONLY=1`）与 `send_multicast_v6()`（`IPV6_MULTICAST_IF`/`HOPS=255`/`sin6_scope_id` 全按 ifindex，目的 `ff02::fb:5353`），出口按族分派 `enum Exit { V4(Ipv4Addr), V6(u32) }`。**实机验收撞出自我放大的组播风暴**：原去重键 `frame_key(fd, family, payload)` 含入口 fd，自己转出去的帧从另一块网卡回来 fd 变了键就变了，veth/软件网桥成环时自我放大（`ttl=0` 下 10 秒 148784 帧）。新增与用户可调窗口无关的第二层 `LoopGuard`（`payload_fingerprint` **不含 fd**、窗口 2 秒、上限 1024 满时清过期再丢最旧一半，命中只记 `dropped_cache` 不进事件），复验 `seen=2 / reflected=1 / dropped_cache=1`，v4 回归三条各转一次、回声各拦一次。界面修两处：补 `mdns_iface_no_addr` 聚合键（原先直接打出 `config.mdns_ifaces_no_ipv6` 原始 key），并把按族拆句合并成「`mdns-a` 缺少 IPv4、IPv6，只能收不能发」。**发布链两个假绿一并修**：`release_220.sh` 在构建副本里跑时 `ROOT == TREE`、`sync_tree()` 的 rsync 自己同步自己等于没同步（产物是旧代码而 `/api/version` 报新戳），`sync_tree()` 开头加 `readlink -f` 比对并拒绝；`HEAD_SHA` 支持 `LANDSCAPE_GIT_SHA` 注入（副本无 `.git` 时不再 `unknown`）。门禁 17 项全绿（`sha=unknown`，副本无 `.git`），前端三项在收口提交上重跑 PASS（34s/51s/15s）；**从仓库根**发布 `26.13.4 / git=46c42bb3a`，二进制 71,880,016 B / `sha256=8d96b5ef…`、`web_index_sha256=d57d5810…`、`[prune]` 9064K→5132K 缺失 0、回滚点 `bak-deploy-46c42bb3a-20261225-170346`；证据 `docs/design/audit-2026-12-25-l3/` 六张原图（稿侧 + 机侧 1440/760/390）。边界：v6 只透传无扩展头的不分片报文、只发链路本地 `ff02::fb`（无 `ff05::fb`）、2 秒指纹窗口会把正常业务里 2 秒内重复的同一载荷当环路丢掉、白名单粒度仍是服务类型 |
| 2026-12-25 12:55 | 构建盘回收判据修复 | `wsl_disk_guard.ps1` 的增量缓存读数一直是 0：`bash -lc '…'` 经 PowerShell 传进 WSL 后赋值丢失（`$d` 恒空、`[ -d "$d" ]` 恒假），唯一拦增长的判据被静默废掉，`target/debug/incremental` 长到 22.56 GB 而 guard 每轮报「0 GB，无需回收」。改为临时 `.sh` + `bash <脚本>` 执行（`Invoke-InDistro`），读数恢复 22.56 GB，`-Maintain` 清出 23099 MB、`fstrim` + compact 把 vhdx 从 71.38 GB 压到 50.11 GB（E 盘空闲 163.79→184.37 GB）；`MaxVhdGB` 45→65（地板实测 50 GB，低于地板必然常红）；另在 `~/.cargo/config.toml` 加 `[build] incremental = false` 堵住手工 cargo 调用这个漏口 |
| 2026-12-25 20:37 | mDNS 反射源设备准入 L4 `26.13.5` | 两种模式：`open`（默认，不看来源，行为与 `26.13.4` 完全一致）与 `allowlist`（只反射列表内 MAC）。**判定只能取 `sockaddr_ll.sll_addr`**——mDNS 报文在 IPv4/IPv6 头里都没有链路层源地址，所以准入放在解析报文之前，`sll_halen < 6` 一律按拒（拿不到就证明不了它在列表里）。顺序固定「来源准入 → 服务白名单 → 去重 → 环路抑制 → 出口选择」，被来源拒掉的不计 `dropped_not_allowed`，两类拒绝在读数里分开。MAC 归一（`AA-BB-…` / `aabb.ccdd.eeff` / 裸十二位十六进制 → `aa:bb:cc:dd:ee:ff`），全零与广播判非法 400，上限 32 台、归一去重；`allowlist` 模式下列表为空**直接 400**（那不是放松而是「谁都不放」，与空白名单同口径）。`stats` 增 `dropped_source`；事件增 `denied_source` 并按来源节流（同一 MAC 60 秒一条、表上限 128，满了清过期再丢最旧一半），否则一台乱发查询的设备每秒几十条就能把 20 条日志挤满。界面在设置卡白名单与去重窗口之间加「来源设备」两态段选（收在一个底槽里，不铺成一排按钮）+「允许设备」输入行（只在允许列表模式下出现、回车即加、chip 单删、空列表当场提示「列表为空时无法保存」），读数行七计数扩成八，事件类型加「来源未允许」，设计稿同步加段选样式与示例事件。新增 5 条单测（MAC 归一与非法值拒绝、`open`/`allowlist` 判定与拿不到来源按拒、存储层空列表/坏 MAC/去重/上限、未知 `mode` 走领域错误、拒收事件节流与表有界），`cargo test -p landscape-webserver mdns_reflect` 21/21；前端 `vue-tsc --noEmit` 通过。**现场验收揪出并修掉一条契约缺陷**：`mode` 原先是 serde 枚举，非法取值落到框架 `request.invalid_body`（422 + 英文 `unknown variant`），改为字符串 + `validate()` 判定（400 `mdns_reflect.invalid` + 中文原因，大小写与空白容忍、存回规范值）——保存类接口的非法取值不许穿透成框架错误。门禁 17 项全绿（`sha=2c7b36fa2`），从仓库根 `release_220.sh --skip-ci` 上机 `26.13.5 / git=2c7b36fa2`、`web_index_sha256=17f6099c…`、回滚点 `bak-deploy-2c7b36fa2-20261225-224824`；220 现场验收 **46 项全过**（六类非法配置 400、MAC 四种写法归一、允许来源 `reflected+1`、列表外来源 `dropped_source+1` 且不计 `dropped_not_allowed`、同源 60 秒节流、切回 `open` 恢复转发、落盘形状与 0700/0600、收尾删 veth 且 `/proc/net/dev` 无残留、配置复原全关），机侧三档原图 `docs/design/audit-2026-12-25-l4/mdns-card-220-{1440,760,390}.png` 与稿侧三张同目录。边界：列表只认 MAC 没有别名、设备换网卡要重加；不写 eBPF / nft，与设备管控独立；真实 AirPlay / 打印机跨 VLAN 联调仍缺设备 |
| 2026-12-26 02:20 | L 大轮收口 L5 `26.14.0` | 本版不含新功能，只把 L1–L4 并成一条对外能力线「跨 VLAN mDNS 反射」并把边界钉死在专题文档 §9：默认关闭（没配置 / 坏文件 / 白名单空 / 接口不足两个都等于不反射）、只搬白名单里的服务类型、不解析 / 不缓存 / 不代理应答、只两族组播（`224.0.0.251` / `ff02::fb`，不做 `ff05::fb`）、不额外占 5353（`AF_PACKET` 旁路收帧；Ostium 自身坐 5353，口径只能是「不增加监听者」）、三道粒度互不替代（服务类型 → 源 MAC → 固定 2 秒指纹窗口）、不改防火墙 / 接口 / eBPF / nft、两族互不牵连。三处口语文案按住「界面对状态说真话」改：去重窗口原来一句「{n} 秒内只转一次，0 表示不去重」把两种状态压在一行读句里，填 0 之后同一句话仍说「只转一次」，拆成 `mdns_ttl_feedback` / `mdns_ttl_feedback_off` 两键按 `cache_ttl_secs` 是否大于 0 二选一；「列表为空时不允许保存」「列表为空时无法保存」统一成「列表为空时保存会被拒绝」（描述 PUT 回 400 `mdns_reflect.invalid` 的结果，不是界面的禁用态——输入框并不灰）；设计稿 `proposals/mdns-reflect-card.html` 两处示例文字同步。待拍板项收口：「220 上 mDNS 反射现为开启态要不要关回」按**保持默认关闭**处理（默认关闭是产品口径，220 现场已复原全关）。门禁 17 项全绿（`sha=unknown`，构建副本无 `.git`；首跑 `frontend` 判红只因 `mdns_ttl_feedback_off` 单行超宽被 prettier 拦，格式化后全绿）。从仓库根 `release_220.sh --skip-ci` 上机 `26.14.0 / git=37c9ffb36`，二进制 71,924,304 B / `sha256=13cb6efa…`（远端一致）、`web_index_sha256=6b1d4e5b…`、`[prune]` 9068K→5136K 缺失 0 / 孤儿 0、回滚点 `bak-deploy-37c9ffb36-20261226-015838`。取证按 DPP §7.7 两张原图：`docs/design/audit-2026-12-26-l/mdns-card-{1440,760,390}.png`（稿侧 1152×833 / 728×869 / 358×1246）与 `mdns-card-220-{1440,760,390}.png`（机侧 1152×760 / 728×808 / 358×1081），三档 `page_overflow=0`、`raw_key_leak=false`、段选 2 项、chip 5 条、读数八计数齐全（现场真收到 `已收 4 / 来源未允许 4` 并按来源节流出两条 `denied_source`），文案已是新口径。边界：真实 AirPlay / 打印机 / Chromecast 跨 VLAN 联调仍缺设备（只用合成 RFC 6762 报文验收）、列表只认 MAC、IPv6 只透传无扩展头不分片。下一轮入口 M 专业项 `26.14.1` LACP / bonding。 |
| 2026-12-26 21:00 | 双机 HA M2 `26.14.2` | 新增 §11「双机 HA（keepalived / VRRP）」口径：**只接管 VIP**（不同步连接、不接管业务进程）、一台机器只一份托管配置（再启用 409）、托管片段 `/etc/keepalived/ostium.conf` + 托管 unit `ostium-keepalived.service`（`state BACKUP` + 单 VIP + `advert_int 1..10`）、系统自带 `keepalived.service` 在跑就 409、不做 `vrrp_script`/`notify`/`unicast_peer`/`sync_group`/IPv6 VIP。后端 `system/ha.rs`（约 800 行、11 单测）+ `GET/POST/DELETE /api/v1/system/ha`，四错误码 `ha.invalid/conflict/apply_failed/store` → 400/409/500/500，配置 `LAND_HOME_PATH/ha.json`（0600 原子替换），`bootstrap` 启动重建失败只 warn。前端 `HaConfigCard.vue` 挂网络组 `cfg-12`，设计稿 `proposals/ha-card.html`。**220 六轮修补**：VIP 可写成网络/广播地址（补 `ip&mask==ip` 与 `ip|mask==0xffffffff` 两级拒绝）、FAULT/无载波口误读（小写比对 + 候选只列 `carrier==1`）、重启后面板换 JWT 密钥致验收全 401（脚本重登）、对端假阳性（片段写 `state BACKUP`，单机开机也记一条 BACKUP，判据改「先 MASTER 再 BACKUP」）、journal 窗口没生效（`ActiveEnterTimestampUSec` 在 systemd 257 输出为空，改 `ActiveEnterTimestamp --timestamp=unix` 解 `@<秒>`）、合成对端起不来（netns `lo` 未 up、keepalived `-v` 是布尔开关不是 vrrp_pid，改 `-p/-r`）。验收（`26.14.2 / git=59609f681`，回滚点 `bak-deploy-59609f681-20261226-202604`）：API 契约 **58/58**、合成对端接管 **19/19**（veth `ha-h0`↔netns `ha-p0`、VIP `10.90.0.100/24`、对端 priority 200：单机持 VIP → 对端抢走 `role=backup`/`peer=observed` → 撤对端回接 `master`）；门禁 17 项全绿，二进制 72,261,648 B / `sha256=0033831a…`、`web_index_sha256=7934f344…`；三档原图 `docs/design/audit-2026-12-26-m2/`（稿侧 1152×449 / 728×467 / 358×641，机侧 1152×533 / 728×551 / 358×725）。220 发行版 `keepalived.service` 已 `disable --now`（原 `enabled + inactive` 会在开机以发行版配置抢同一 vrid）。边界：无第二台真机，切换只用合成对端证明；不做健康脚本（Ostium 自己挂了 VIP 可能留在死机上）；`DELETE` 与 bonding 同形，只把 `ha.json` 写成 `{"ha":null}` |
| 2026-12-26 13:10 | 链路聚合 LACP / 主备 M1 `26.14.1` | 新增 §11「链路聚合（bonding）」口径：一台机器只一个聚合口（再建 409）、只给 `802.3ad` 与 `active-backup`、只动「空」的口（无地址/无上层/以太网口）、四步事务（add → 逐口 down → 逐口 master → bond up）失败逆序撤回、读数全走 sysfs。后端 `system/bonding.rs` + `GET/POST/DELETE /system/bonding`，配置 `0700/0600` 原子替换、启动按配置重建。220 实机五轮修补：模块按需 `modprobe`、成员判据改「以太网口（`type==1`）」、进聚合前先 `down`、拆分幂等、**IPv6 链路本地不算「口在用」**。验收 29/29 + 重建 + 17/17 全绿（`26.14.1 / git=4019f1287`，回滚点 `bak-deploy-4019f1287-20261226-123459`）；取证 `docs/design/audit-2026-12-26-m1/` 稿侧+机侧三档原图。边界：无真交换机不验 LACP partner、不做 VLAN-on-bond、不自动接 `br-lan`、双机 HA 留 `26.14.2` |
| 2026-12-26 21:35 | 链路聚合卡 390 档对稿 M1-a（无版本进位） | 稿侧 358×362 / 机侧 358×345，描述段 4 行 vs 3 行。**先量两侧同宽同字号排除布局**：稿 `.lede` 324×72、机 `.bond-hint`（`BondingConfigCard.vue:395`）324×54，字号行高都是 12/18。根因是字体栈：稿页旧栈在 Linux 全落空掉到 Liberation/DejaVu，机侧 Naive `v-sans → system-ui` 命中 Noto Sans CJK、中文字宽更紧。归因实验同一页只换字体：只有 `"Noto Sans CJK SC"` 入栈能从 4 行变 3 行（`system-ui` 优先 / 抄 app 原串 / `Inter` 优先均无效），说明不是「越通用越好」而是必须命中 CJK。修法按既有 `ostium-ia.html` / `ostium-login.html` 的写法补 Noto（Windows/macOS 优先项不动，只影响 Linux 渲染）；稿侧重出三档 1152×267 / 728×285 / 358×344，对机侧 1152×268 / 728×286 / 358×345，三档差 1px、390 档两侧正文均 3 行。门禁 17 项全绿（`sha=25e920be4`）。边界：`ha-card.html`（2 处）与 `mdns-reflect-card.html`（1 处）仍是旧栈，登记 M1-b |
| 2026-12-26 22:05 | 稿页字体栈统一 M1-b（无版本进位） | 三处旧栈（`ha-card.html` 的 `body` 与 `.live-iface`、`mdns-reflect-card.html` 的 `body`）统一为 `-apple-system, "Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", "Helvetica Neue", Arial`，与 `bonding-card.html` / `ostium-ia.html` / `ostium-login.html` 同串。改后逐档复量（Linux Chromium DPR 1，元素截图 `.card`）：`ha-card` 1152×449 / 728×467 / 358×641 零变化（卡内没有会因换字而断行的中文段）；`mdns-card` 1152×835 / 728×871 / 358×1266，三档各 +2px，来源是 `.log-head` 35→37——`span` 是内联元素、高度取字体内容区（15→19）而非 `line-height`，换字后数字与西文行盒变高、`flex` 行高随之 +2。**判据修正**：卡高与机侧的差不再硬套「≤1px」——`ha-card` 差 84px 是取证现场 5 条事件对稿页示例 2 条（3 行 × 28），`mdns-card` 差 75/63/185 是稿页 6 条事件、机侧多 2 条 `bullet` 提示，属数据驱动条目数，版式行高与字段摆放一致。220 实时复量（当前关闭态）：`mdns` 1152×632 / 728×680 / 358×856、`ha` 554/572/918、`bond` 420/438/610，`mdns-log-title` 13px/20px。新发现 `M1-c`：mDNS 稿页「参与接口」仍是单行纯文本下拉（`lan0、guest100`），机侧是 chip 多选（`ens18 · 10.0.0.220 ✕`），形态不一致 |
| 2026-12-26 22:20 | mDNS 稿页参与接口形态对齐 M1-c（无版本进位） | 稿页「参与接口」由单行纯文本（`lan0、guest100 ▾`）改为 chip 多选，对齐机侧 Naive `n-select multiple`：`.control--select` → `.control--multi`（32 高框内放 22 高 chip + 单删叉 + 右 `▾`，`gap` 6，chip 复用 `.chip` 底 `var(--subtle)`、11/16）。三档重出 1152×835 / 728×871 / 358×1266，与改前同高——390 档 324 宽下两个 chip 仍单行（`offsetHeight 32 / scrollHeight 30`），无换行无溢出。口径补一条：对稿不能只比宽高与行数，控件形态（下拉 / 多选 chip / 分段选）要逐项比，否则尺寸全对而形态不同 |
| 2026-12-27 04:55 | 双机 HA 健康检查与单播对端 M3 `26.14.3` | 补 §11 口径：健康判据只判 `systemctl is-active --quiet ostium.service`（不判业务端口/WAN/DNS）、`track_script` 故意不带 `weight`（带 weight 只降权、死机仍持 VIP）、`interval` 2–30 / `fall` 2–10 / `rise` 1–10、`timeout=min(3, interval-1)`；单播对端 0–3 个 IPv4、两端必须同配、服务端无法验证对端、不得超过 VIP/本机接口地址/重复/保留段/组播段。后端 `ha.rs` 增 `render_health_script`（首行 `#!/bin/sh`）、`write_health_script`（0600 补 0700）、`script_state_from_journal`，片段健康分支写 `global_defs { script_user root; enable_script_security }`。**220 三轮真缺陷**：`auth_pass` 9 字符撞 `max_auth_len=8`；关键字真名是 `enable_script_security`（`script_security` 报 Unknown keyword），缺 `script_user root` 会摘掉 `track_script` 而 `keepalived -t` 仍 0；脚本缺 shebang 报 `error 8` 在 BACKUP/FAULT 抖动。验收三段全绿（`a` 契约 12 条非法 400 + 合法 200 + 幂等；`b` 6s 让出 VIP / journal FAULT / 脚本 exit 3 / 恢复回位；`c` 合成对端抢走 `role=backup / peer=observed`）。**对稿**：naive `n-form-item` 行高由标签与反馈行定死（`--n-blank-height`/`--n-feedback-height`/`grid-template-rows` 全无效），「将执行」清单三行溢出卡片底、760 档健康三值折行压到「单播对端」——三行改自排（`.ha-preview-row`，160 标签栏 + `min-height:54`）；稿页行高 54 / 数值 160 带步进 / 文本 520，控件宽度归 `Config.vue` 全局类型化口径。行级对稿读数补齐后 1440 792×792、760 898×898 逐行零差，390 稿 1312 / 机 1296（16px 差在内容行反馈行箱）。门禁 17 项全绿（`sha=ccccdb328`），部署 `26.14.3 / git=ccccdb328`、二进制 72,297,680 B / `sha256=8e8e0b8f…`、`web_index_sha256=13c94d06…`、回滚点 `bak-deploy-ccccdb328-20261227-044231`；三档原图 `docs/design/audit-2026-12-26-m3/`。边界：健康不判业务与链路、单播服务端不能验证同配、对端接管只用合成对端证明 |
| 2026-12-27 07:00 | 双机 HA 单机语义补证 M5 `26.14.3` | 无第二台真机条件下补 §11 边界三项实跑（合成对端，非第二台真机）：双向抢占回切 4.4–4.6s 抢走 / 2.7s 让出 / 0.4s 收回、本机视图 `backup→master` 且 `peer=observed`；`interval 2/fall 2/rise 1` 让位 1.86s、`interval 30/fall 10/rise 10` 停面板 60s 仍持 VIP（极值两端 POST 均 200）；三对端含两个不可达 POST 200、unit 不崩、journal 无错误。「可达 vs 不可达」靠两级读数（`ARP who-has` 三目标全重试，`ip proto 112` 只对可解析地址实发），不得表述为「填了就生效」。**口径陷阱**：VRRP 是 IP 协议号 112，非 UDP 112（过滤器写错会 0 包误判未发送）。读数入 `docs/design/audit-2026-12-27-m5/README.md`，未改代码与产物 |
| 2026-12-27 09:20 | 重心转向口径 N1（无版本进位） | 功能线收口后重心改为导航 / 可靠性 / 易用性。导航现状读数：侧栏入口 43（组内 41 + 游离 2）、顶层 8 组 + 2 工具页、组内最大「网络」15 项、页面 64、路由 49；展开态 248px 默认全展开，换页即重置折叠（`OstiumSiderBar.vue:115`），无搜索无收藏。方案：简洁模式 6 区域 21 项（概览 / 上网 / 设备与 Wi-Fi / 安全 / 应用 / 设置）+ 专家模式全量并组内拆分、折叠记忆写 `localStorage`、侧栏搜索 2 字符命中全部页面（⌘K 聚焦）。可靠性四级防线（字段 / 视图 / 动作 / 发布）并把六类已发生误判写成清单（互斥读数并存、推测冒充事实、同语义混词、缺失伪装成值、发布假绿、验收越界）。易用性五项：概览三问、首启 4 步、术语分层、空态给下一步、危险操作影响域 + 回滚点。口径入 `docs/design/refocus-2026-12-27.md`，`TODO.md` 新增 N / R / U 7 条（N1 已完成）；未改代码与产物，三项待拍板在文档 §8 |
| 2026-12-27 09:55 | 重心口径第二版（无版本进位） | 第一版三处偏（双模式是折中、可靠性只写「界面说真话」、易用性跑偏口语化），按用户口径重写：① 导航改**单一结构 + 渐进披露**——不设模式开关，一级 8 项（概览/上网/设备/无线/安全/流量/应用/设置），专业项收进区域内「高级」折叠；判据一级 ≤8、常驻 ≤20、每页 ≤2 跳（高级 ≤3）、折叠跨页保持、旧路由 200。② 可靠性改**四层排查**——L1 存在性（控件→接口→handler→权限→持久化，无实现的控件不显示）、L2 正确性（写动作前后界面/接口/后端三项回读，只认后端）、L3 冲突（每个可写对象一张写入矩阵，判互斥/叠加/覆盖）、L4 消解（单一路径/优先级/互斥禁用并给原因/自动让位手动）；两类误判分治——无据误判（字段带来源、取不到一律未知、互斥报「读数冲突」并停用动作、前端不推断业务）、判据本身错（每条写「什么情况下会错」+ 会红反例用例，先红后绿、同判据只留一处定义）。③ 易用性三条——看得懂靠**可视锚点**（是什么/在哪层/影响谁/当前生效值），不靠换词；每页首屏「当前状态→建议下一步→一步执行」；**可操作的可视化**参考爱快「状态与操作同一张图」，以拓扑页为样板（设备/端口/链路为对象，点即改、有回读）。批次 P1 上网区域 L1+L2 → P2 导航 8 项 → P3 上网+安全 L3+L4 → P4 每页起点 → P5 拓扑样板 → P6 其余区域滚动。`TODO.md` 六条按新口径修订并新增 R3/U3，计数 `39·0·0·26·6`；未改代码与产物 |
| 2026-12-27 11:20 | 界面重排第一版设计稿 N4（无版本进位、未改代码） | 按第二版口径出稿：新稿 `docs/design/proposals/refocus-2026-12-27.html` 由定稿稿 `ostium-ia.html` 复制改造（令牌与组件同源，不改定稿稿）。结构：7 区（概览/上网/设备/安全/流量/应用/设置）、侧栏常驻 19 项、区页内「高级」收 28 项、入口深度 ≤2 跳；区头拆两个热区——名称进区页首页、箭头只展开收起（旧行为把区头当第一项入口）；折叠态写 `localStorage ostium.refocus.open` 跨页保持；侧栏搜索浮层（含别名表：宽带/拨号/无线/映射等口语词命中对应页，⌘K 聚焦、Esc 与 × 关闭）。页面样板：概览（起点三问 + 四统计 + 三对象卡 + 最近事件 + 服务健康）、上网区页（四统计 + 外网/局域网/解析三对象卡 + 上网链路图 + 会断网·不会断网·回滚三档 + 高级 5 项）、拓扑页（三对象卡 + 可点拓扑 + 可改范围）、结构对照（7/19/28/≤2 跳四数与 41 入口去向）。对象卡与拓扑节点共用右侧操作抽屉（`?drw=wan` 可复现）：上方现状读数、中间「可以改」表单、琥珀提示写清断网 5–15 秒与上一值可回滚、底部保存并回读。渲染核验：puppeteer 真视口 1440/760/390 三档 `scrollWidth == 视口宽`（此前用 Chrome headless 截图受最小窗宽 526 影响，390 是假 526 档，已改用 puppeteer 并记入坑）。修出的缺陷：`repeat(n,1fr)` 收 `minmax(0,1fr)`、`.phead>div` 补 `min-width:0`（长 lede 撑横向滚动）、窄屏侧栏返回 `position:fixed`（为搜索浮层加的 `position:relative` 会顶掉抽屉导航）、抽屉 footer 按钮 `nowrap`、抽屉读数两列、统计卡说明窄屏改折行、对象卡只留一颗主按钮（CL3 一屏一个主动作）。`TODO.md` 新增 N4（待验收，计数 `40·0·1·26·6`） |
| 2026-12-27 12:30 | 应用管理页重排方案 N5（无版本进位、未改代码） | 在 N4 稿上重画「应用管理」并出方案文档 docs/design/apps-page-2026-12-27.md。诊断四条：四类不同对象（代理内核 / 组网 / 系统服务包 / 端口）平铺、三种动词（启用 / 安装 / 启动）同级、四张等权卡各写四行整句、引用计数在卡上而清单只在停用弹窗里。结构改为三对象卡（出口 / 接入 / 其他入口）：一角色一卡、卡内放当前实现与备选实现（同时启用 mihomo 与 sing-box 就是争同一出口，按实现铺卡只能事后从端口冲突发现）；《换接管》进抽屉先写代价（中断最长 15 秒、引用随切换指向新内核、原配置保留可切回）。新增出口接入路径画布（内网 → 分流 → mihomo / sing-box → 外网，接入与面板端口挂旁路，点节点开抽屉、虚线=已接线未启用、节点读数是回读值）。冲突检查四条判据（出口双接管 / 远端接入绕过分流 / 端口冲突 / 服务端口与预留不符）各配手工反例；平台服务与端口占用由「同级对象」降为「装之前要看的检查」且只列已占用与冲突。窄档两条：760 卡内宽 680 对表格保底 720 会把最右列（结论 / 操作）裁掉，改 min-width: min(720px,100%)；≤640 三张多列表转逐行卡（标题 + 结论 chip + 标签→值），不再靠横向滑动找结论。当轮修掉：stack 逐行卡复用稿内既有类名 .rt（滑条 10px 轨道）把标题裁成一条线，全部改 `rc-` 前缀；.rc-t .sub 未成行导致「mosquittoMQTT 消息」粘连；服务行操作列补日志 / 卸载文字入口；断网时长口径统一「最长 15 秒」（避免连字符断行）。口径拉平：导航一级由 8 改 7（「无线」并入设备），refocus-2026-12-27.md §1 表按 NAV 重写、§5 待拍板与 TODO N2/N3 同步；TODO.md 新增 N5（待验收，计数 41·0·2·26·6） |
| 2026-12-27 09:54 | 应用管理页 N5 二版（对象优先；无版本进位、未改代码） | 一版被判「比原来还差」：对象被抽象盖住、内部实现写进界面、七段堆叠 2224px、路径图只是示意图。二版按「第一屏就是应用」重画：三档分区（在用 3 / 装了没开 2 / 可以装 3）、一卡一应用（图标 + 用途 + 状态 + 现状一句 + 版本 + 用途标签 + 一态一个动作）、互斥写在对象卡上、端口与引用降为卡上读数，界面不出现接口名与字段名。读数：1440×900 首屏 8 卡全可见、760 两列 5 卡且搜索行不折行（≤820 收一个下拉）、390 单列动作不折行（≤560 只留搜索），三档 `scrollWidth == 视口宽`。另修 §12 三行历史断行与控制字符（用 bash 双引号写含反引号的表格会被当命令替换）。TODO N5 改二版口径 |
| 2026-12-27 10:20 | 应用设置入口收口（无版本进位、未改代码） | 用户问「应用的设置页入口在哪」。读真身确认设置页存在（`views/apps/AppDetail.vue`，`/apps/mihomo` 等四条），但进它的按钮叫「详情」，且 `APP_ROUTE` 只映射 mihomo / sing-box / tailscale / zerotier——adguard / mosquitto / Docker 点「详情」是空动作；侧栏「应用」组的动态子项随启停增减，导航跟着运行状态变。稿上改：卡上「详情」→「设置」，固定在状态动作之后；五个已装应用各有真落点（mihomo / sing-box → `/apps/*`，adguard → AdGuard Home 页、mosquitto → Mosquitto 页、Docker → Docker 管理页），未安装的卡不给「设置」；面包屑支持三段（应用 › 应用管理 › mihomo 设置）；kv 渲染器补 `act` 样式，读数里的「打开日志 / 回滚」是按钮不是纯文本。新出设置页样张五段（只读现状 / 五项设置与保存回读 / 分流规则行内改 / 配置文件），整页 1056 高（真身 AppDetail 自注「整页 3400 多」）；读数 1440×1056 / 760×1542 / 390×1673 三档 `scrollWidth == 视口宽`。TODO 新增 N6（空动作 + 侧栏随状态增减，随 P5 做），计数 42·0·2·26·6 |
| 2026-12-31 19:05 | WSL 构建盘守卫接进发布链（无版本进位、不改产品代码） | 用户问「之前不是给 WSL 设了限制」。实测：限制只写在 `scripts/wsl_disk_guard.ps1`（vhdx ≤ 65 GB / incremental ≤ 2 GB）与 AGENTS 的「收尾跑 guard」约定里，发布链从来不调用它，`release_220.sh` 唯一预检看的是 guest 的 `df /`（虚盘 1007 GB → 报 786 GB 可用，宿主 E: 只剩 5.9 MB 时照样全绿），于是 vhdx 长到 174.38 GB、E: 剩 5.9 MB，发布链在 `cargo build` 中止、WSL `CreateInstance/E_FAIL`。处置：删 `/home/tyler/ostium/target`（旧克隆的 52 GB 缓存）+ `/home/tyler/landscape-build/target/debug`（94 GB）→ `fstrim` → `wsl --manage ostium-build --compact`（本机这版可用）vhdx 174.38 → 28.06 GB、E: 空闲 98.69 → 245.01 GB；`release_220.sh` 的 `check_build_disk` 末尾新增 `check_host_disk`（vhdx > 65 GB 或 `/mnt/e` 剩余 < 20 GB 即 `exit 3`、写 `host_disk_preflight_fail`），会红回放：阈值临时收成 20 GB → rc=3，原值 rc=0；`scripts` 门禁绿。台账 WT-791 |
| 2026-12-31 19:08 | 新增「AGENTS 硬句 → 可执行闸」对照表与门禁（无版本进位、不改产品代码） | 用户指出「定下来的规则不执行，怎么知道产品没忘要求」。处置：`scripts/rule_gates.py` 抽取 AGENTS.md §12 之前含必须/禁止/一律/不得/不允许的硬句 155 条，按行文本 sha1 取 `R-xxxxxxxx` 入 `docs/design/rules-gates.tsv`（有闸 3 / 无闸待补 152 / 人工 0 / 已废 0）；`--md` 生成 `docs/design/rules-gates.md`；接进 `ci_local.sh` 的 `scripts_check`。会红回放：把 `gate:docs` 改成不存在的 `gate:docs-nope` → 「有闸但解析不到」红；删一行 → 「未入表」红；复原 rc=0；`scripts/frontend/frontend-types/docs/frame` 门禁全绿。§12 之前的硬句今后必须入表且标有闸的解析得到 |
| 2026-12-31 19:12 | 硬句对照表完成分拣：155 条定状态 + 每条的补闸方式 | 155 条全部分拣：有闸 3 / 无闸待补 123（其中「静」可静态扫描 17 条、「测」需单测/集成/契约测 106 条，note 列写明断言点）/ 人工 29（视觉、真机、流程类）/ 已废 0。`rule_gates.py --md` 已重生成，`scripts`/`docs` 门禁绿。本批只定状态与补闸方式，不加新闸 |
| 2026-12-31 19:45 | 硬句「静」类补闸 5 条；测试门禁黑洞曝光（7 包 1,000+ 单测从未进门禁） | 新增 `scripts/check_rule_static.py`（自带 `--self-test`，注入违规必须红）：R-d9761c97 `core.hooksPath=.githooks`、R-47cf9817 每个含测试的包都有 `test-*` 门禁、R-1b5c184b 发布先同步副本再编译、R-6bb89386 发布须 `build_webpage.sh`+`deploy --web`、R-354eaaf9 `~/ostium/target` 不得存在，接进 `scripts_check`。顺带查出：workspace 里 gateway/metric/macro/migration/dns/ebpf/protobuf 7 个包有测试但无门禁；补 `test-rest` 覆盖前 5 个（96s 全绿）。dns（428 项，需 CAP_NET_ADMIN 设 SO_MARK）root 下 428 通过、非 root 全挂 EPERM；ebpf（104 项，需 CAP_BPF）root 下 102 过 2 挂（`init_path_creates_all_maps_and_reuses_on_restart`、`map_in_map_outer_is_never_silently_reused`）、非 root 27 项 EPERM——两包仍为缺口，check_rule_static 每次打印 ⏳。另修 `set_socket_mark`：mark=0 直接返回（写 0 也要 CAP_NET_ADMIN，导致 mark-0 UDP 传输测试在非 root 下 EPERM） |
| 2026-12-31 20:30 | 前端硬句补闸 7 条；12 条静类全部落地（7 闸 + 5 转入测得口径） | 新增 `scripts/check_ui_rules.py`（自带 `--self-test`，10 条检查红绿都验过）：R-28cb16e9 间距 4 网格、R-74d0b1c2 圆角五档、R-50b96605 字号档位（禁半像素）、R-1eff5fb4 `.pg-page>*{flex:0 0 auto}` 与卡片禁 `overflow:hidden`、R-7588bf10 `RuleChain .rc-card{height:auto}`、R-ee98c0ed 表格行高 36/40/56 与单元格 12、R-937f462e 图标登记表与 `lucide.gen.ts` 语义一致（硬红）+ 图标位手写 `<path d=>` 记账。存量债走 `docs/design/ui-rules-baseline.tsv` 棘轮（1539 条：间距 1077／字号 313／圆角 104／图标 32／表格 8／卡片裁切 5），只许减不许增，修掉未收基线也红。会红回放已做：注入 `margin:10px`＋`border-radius:12px`＋`font-size:13.5px` → 三条新增违规；基线多留一行 → 未收基线 1。R-2183bc79/R-b751b965/R-1b04da42/R-0b6f2d53/R-f9091e00 五条改判为「测」：需取渲染后 computed 值跨页比对／命中区实测，静态只能猜类名 |
| 2026-12-31 20:50 | 硬句闸接进 GitHub CI（此前只在 ci_local 与本机 pre-push 跑）；配钩子补可执行入口；前端基线迁出 docs；§12 四条时间列按 git 提交时间校正 | `.github/workflows/check.yml` 新增 `rule-gates` job：先 `check_rule_static.py --self-test`（6 条）与 `check_ui_rules.py --self-test`（10 条），再跑两闸本体，只需 python3、不装 rust 工具链。动因：闸只接在 `ci_local.sh`，换机 / 别人 PR / fork 走 CI 时一次都没跑过，规则只对作者本机有效。R-d9761c97 拆两腿：① 恒查 `scripts/install_hooks.sh` 存在、写 `core.hooksPath .githooks`、两个钩子 git 索引模式 100755（该脚本为新增——此前「配钩子」只写在两个钩子文件的注释里，没有可执行入口）；② 非 CI 时再查本机真实配置；CI 判不了的腿（本机 hooksPath、宿主 `~/ostium/target`）打印 `⏭ 不适用`，不当绿占覆盖。`scripts/ui-rules-baseline.tsv` 由 `docs/design/` 迁到 `scripts/`：`paths-ignore` 忽略 `docs/**` 与 `*.md`，基线留在 docs 里则「只改基线」这一步根本不触发 CI。会红回放（CI 侧）：分支注入 `margin:10px`＋`border-radius:12px` 后按 ref dispatch，run 52965963443 的 `rule-gates` failure，日志逐条报 `.grr-replay-probe` 的 margin:10px 与 border-radius:12px 两条新增；同批 main 上 run 52965858206 的 `rule-gates` success；回放分支已删。基线 1,539 行 = 1,523 个不同键 ＋ 16 行同键重复（计数用），棘轮按每键计数比对，两侧一致故绿
| 2026-12-31 21:30 | 硬句「测」类第一批 7 条：`rule_gates.py` 认 `test:<crate>:<测试函数>` 闸令牌，新增「部分」状态 | 闸令牌加一型 `test:`：crate 必须被某个 `test-*` 门禁以 `cargo test -p` 真跑、且 crate 源码里有 `#[test]`/`#[tokio::test]` 标注的同名 fn（`#[cfg(test)] mod tests` 下的普通 fn 不算），自带 `--self-test`（红绿都验：不存在 / 未标注 / 包不在门禁 / 令牌畸形），接进 `scripts_check`。`部分` = 分句只覆盖一部分、未覆盖分句写 note，不计入已覆盖。7 条落地：R-61446d12 Mosquitto 端口/绑定/匿名守卫、R-7b137cb9 fail2ban ignoreip 两条转「有闸」；R-bcf53d81 AdGuard 固定 5353/3000、R-3f1a70f0 上游禁指 :53、R-cb81df26 三条 jail 与端口、R-c9acaaed 审计日志单行格式、R-89b6b42b WireGuard CIDR/端口/对端地址为「部分」（余下分句非单测可覆盖）。为可测提纯：fail2ban `clean_log_field`/`auth_log_line`、mosquitto `anonymous_switch_allowed`/`user_removal_allowed`（原内联判断改调它们）。`test-webserver` 499 通过；变异回放：`valid_port` 下界 1024 改 512 → 该测试失败，还原后通过。表计：有闸 17 / 部分 5 / 无闸待补 104 / 人工 29 / 已废 0。`rule_gates.py` 写表改 `newline="\n"`，避免 Windows 下写 CRLF 把整表 diff 染成改行尾 |
| 2026-12-31 22:05 | 硬句「测」类第二批 9 条：keepalived 6 条、bonding 3 条挂上单测 | keepalived 6 条全挂既有测试（零代码改动）：R-fb7efe1c vrid/priority/VIP/auth_pass、R-265041c1 unicast_peer、R-12f46e2b 健康检查、R-3db45907 读数来源、R-fc45e52a peer=observed、R-2aa88072 健康态取 journal 末条，均「部分」（未覆盖的是 async view_of 兜底与界面文案）。bonding：R-c32cc8b7 转「有闸」——新增 `only_lacp_and_active_backup_among_all_kernel_modes` 枚举内核七种模式只认 802.3ad/active-backup，并用 `include_str!` 把专题文档 `docs/design/bonding-2026-12-26.md` 的五条理由锁进编译（文档挪走或缺理由即红）；R-6038e830「部分」——`block_reason` 拆出纯判据 `block_reason_from(type_id, attached, has_upper, has_address)`，新测覆盖非以太网/桥或聚合口成员/VLAN 上层/有地址与报因顺序；R-a845c1ef「部分」——命名规则与禁自己列成员挂既有测试，409 冲突与先拆再建在 async handler 未覆盖。表计：有闸 18 / 部分 13 / 无闸待补 95 / 人工 29 / 已废 0。test-webserver 501 passed；变异回放：`supported_mode` 放行 balance-rr → 该测试失败，还原后通过 |
| 2026-12-31 22:50 | 硬句「测」类第三批 7 条：device_guard 5 条、访客 Wi-Fi 2 条 | device_guard：R-33667fc2 转「有闸」——新测 `schedule_window_is_half_open_and_rejects_out_of_range_minutes` 锁 `[start, end)` 四界、跨午夜尾段落次日、`start==end`/空星期/星期越界/分钟越界均 Conflict，并挂既有同日/跨午夜与空窗两测；R-5597a80e「部分」——`apply_active` 的过滤闭包提成纯函数 `control_is_blocked`（暂停到期放行、隔离恒阻断、时间表看 blocked 或窗口、配额只认 `blocked=true`），新测覆盖四模式并挂既有最近翻转点与审计环上限；R-67b083bd / R-09562323 / R-f6c30543 为「部分」，分别挂既有暂停到期、配额非零、nft 只建 forward 链三测。访客 Wi-Fi：R-b238ebb6 转「有闸」——`preview` 内联打码提成 `masked_preview_config`，新测断言沿用旧口令时出 `********` 与沿用注记、不含真实口令，搭配既有空口令沿用与短口令拒绝；R-bd92b7bc「部分」挂既有 `ap_isolate` 0/1 与 nft 双向 drop 两测。表计：有闸 20 / 部分 18 / 无闸待补 88 / 人工 29 / 已废 0。test-webserver 504 passed（+3）；变异回放：`Isolate => false` 与删打码分支分别使两新测失败，还原后通过 |
| 2026-12-31 23:10 | 硬句「测」类第四批 7 条：safe_mode 4 条、链路诊断 1 条、电源健康 1 条、访客网地址池 1 条 | safe_mode：心跳续期（`session.heartbeat_at = now`、`session.expires_at = (now + CONFIRM_SECONDS).min(session.max_expires_at)`）四处内联改成纯函数 `extend_heartbeat`，过期判定提成 `is_expired_at`，`heartbeat_extension_is_capped` 改为真调这两个函数并断言 60 秒续期、封顶 30 分钟、到点即过期；R-85bd004c「部分」挂 `session_roundtrip_uses_private_files` 与 `heartbeat_extension_is_capped`，R-44635a03「部分」挂回滚脚本实测与脚本文本契约两测，R-d7fcd55c / R-851cb3e2「部分」挂 `invalid_session_id_is_rejected`。link_diag：新增 `virtual_interfaces_are_not_marked_physical`，用带 `device` 目录的 `ens18`、无 `device` 的 `br-lan`/`veth0`、`type=772` 的 `lo` 断言 physical 与 kind 三值；R-777a2500「部分」。power_health：R-f1b6e247「部分」挂四个 Option/null 与 SMART 占位清空测试。wifi_guest_ap：R-218cafac「部分」挂两条地址池默认区间测试。表计：有闸 20 / 部分 25 / 无闸待补 81 / 人工 29 / 已废 0。test-webserver 505 passed（+1）；变异回放：`extend_heartbeat` 去掉 `.min(max_expires_at)` 与 `physical` 恒为 true 分别使对应测试失败，还原后通过 |
| 2026-12-31 23:35 | 硬句「测」类第五批 4 条：wan_quality 2 条转「有闸」，update 与访客 WiFi 各 1 条「部分」 | wan_quality：`detect_default_route` 拆出纯函数 `parse_default_route(raw)`，默认目标生成拆出 `default_targets_from(route)`，样本入队截断拆出 `record_sample`，同 id 改 host/iface 清旧样本拆出 `changed_target_ids`；新增六测——`default_route_uses_lowest_metric_gateway`（默认路由取 RTF_UP 且 metric 最小，网关小端十六进制解地址）、`default_targets_follow_detected_route`（两目标同绑该 WAN，无路由不造目标）、`config_bounds_targets_ids_hosts_and_iface`（9 个拒/8 个收、id 与 host 字符集、Linux 接口存在性）、`persist_json_writes_private_dir_and_atomic_file`（异步测试目录 0700、文件 0600、无残留 tmp、三文件名）、`history_caps_at_max_and_view_returns_last_120`（725 条截到 720，视图回 120）、`changed_target_ids_reset_only_when_host_or_iface_changes`。R-b61b885e、R-636555d1 → 有闸；R-65d0ec8a（update）→ 部分，挂既有清单校验与 Ed25519 验签三测；R-5dd9c6da（访客 WiFi）→ 部分，挂既有结构化校验与 hostapd.conf 生成三测。表计：有闸 22 / 部分 27 / 无闸待补 77 / 人工 29 / 已废 0。test-webserver 511 passed（+6）；变异回放：样本截断 `>` 改 `>=` 与默认路由 metric 比较反向分别使对应测试失败，还原后通过 |
| 2026-12-31 23:50 | 硬句「测」类第六批：前端 vitest 闸令牌接入，链路诊断 2 条（1 条转有闸、1 条部分） | `rule_gates.py` 认 `vitest:<相对 landscape-webui 的文件>:<标题，空格写 +>`：用例须是文件里写死标题的 `it()/test()` 字面量、frontend-tests 门禁须真跑 `pnpm --filter landscape-webui run test` 且 package.json test 脚本含 vitest，路径逃逸/缺标题/缺文件/门禁未接线均判红，`--self-test` 增至 12 条。新增前端用例「adds up exactly the four error counters and leaves drops out」（rx+tx+collisions+crc=15，rx/tx_dropped 各 100/200 不计）；R-4df1ff6f → 部分（四项累计、丢包不红标、speed null 显 — 已锁，Vue 的 duplex/crc null 展示未单测），R-777a2500 → 有闸（后端 physical/kind + 前端 virtual 档不出红标、不挂徽标）。表计：有闸 23 / 部分 27 / 无闸待补 76 / 人工 29 / 已废 0。frontend-tests 9s 全绿（11 通过）；变异回放：link_diag.ts 去掉 crc_errors 累计 → 新测失败，还原后 11 通过 |
| 2027-01-01 00:05 | 硬句「测」类第七批：wan_quality 状态语义转「有闸」（1 条） | 把 `WanQuality.vue` 内联的 `status_class`/`status_label` 判定提成纯函数 `src/lib/wan/quality_status.ts` 的 `wan_quality_status(master_enabled, target_enabled, loss_pct, last_error)`：总开关或目标关闭优先判 `disabled`；`loss_pct` 仅有限数参与判定（100 → unreachable、>0 → degraded、0 → healthy），缺失/非有限不补 0 也不判正常；无样本时只有 `last_error` 判 unreachable，否则 wait_probe。Vue 改为 `STATUS_CLASS` / `STATUS_KEY` 查表。新增 `quality_status.test.ts` 五测覆盖四态+待探测、缺失与非有限值、停用优先。R-f2e9237b → 有闸。表计：有闸 24 / 部分 27 / 无闸待补 75 / 人工 29 / 已废 0。frontend 19s、frontend-types 29s、frontend-tests 9s（53 文件 439 通过）、scripts 5s、docs 0s 全绿；变异回放：去掉 `!target_enabled` 判定 → 停用优先测试失败，还原后 5 通过 |
| 2027-01-01 00:20 | 硬句「测」类第八批：链路诊断展示口径 2 条转「有闸」（R-4df1ff6f 部分→有闸、R-1508eed5 无闸→有闸） | `link_diag.ts` 新增纯函数 `format_link_counter`（null/undefined/NaN/Infinity 显示 —）、`link_duplex_kind` / `link_duplex_text`（full/half 归并，null/空白显示 —，未知原样）、`link_ethtool_notice_key`（仅 ethtool 明确不可用才返回 `topology.link_diag.no_ethtool`，null/未知不报缺失）；`PhysicalLinkSection.vue` 的 counter/duplex_label/v-if 全部改调这些函数，后端 `notes` 不进模板。`link_diag.test.ts` 增 4 测（计数、双工、无 ethtool 提示中文文案含速率/双工/CRC/不可读，并用 `?raw` 导入组件锁接线与不渲染 notes）。R-4df1ff6f 挂 7 个 vitest 令牌，R-1508eed5 挂 2 个。表计：有闸 26 / 部分 26 / 无闸待补 74 / 人工 29 / 已废 0。frontend 19s、frontend-types 35s、frontend-tests 9s（53 文件 443 通过）；变异回放：`format_link_counter` 去掉 `!Number.isFinite` → 新测 1 failed，还原后 15 通过 |
- 2026-12-27 21:40 设计基准改为 2560×1440 满幅（一型一张 16:9），新增 D5 满幅 / D6 图形化两条判据；图形件（曲线/环形/条形/拓扑/色标/图标）列为布局一等成员
- 2026-12-27 21:40 行密度规则：列表行数按 1440 反算，行数够不拉伸；只有可长行（注意/待办/变更）允许 flex 等分
