// envelope: bare —— 本文件全部接口对应 `landscape-webserver/src/apps/`（`mod.rs` / `connection.rs` /
// `runtime.rs`），路由一律 `Json(...)` 直返裸体，不含 `{ data }` 信封。新增接口若改用
// `LandscapeApiResp::success`，须删掉本行并让调用点走 `unwrap_body(...)`。
import axios from "axios";
import { applyInterceptors } from "@/api";

const appsAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/apps", timeout: 60000 }),
);

export type AppKind = "mihomo" | "sing-box" | "tailscale" | "zerotier";

export interface AppResource {
  /** 应用 cgroup 累计 CPU 时间，单位纳秒；未运行时为 null。 */
  cpu_nsec?: number | null;
  /** 应用 cgroup 当前内存，单位字节；未运行时为 null。 */
  memory_bytes?: number | null;
  /** 本次运行已持续秒数；未运行时为 null。 */
  uptime_secs?: number | null;
}

export interface AppSummary {
  kind: AppKind;
  name: string;
  summary: string;
  configured: boolean;
  ready: boolean;
  /** 是否在系统里：由 apps/{kind}/state.json 决定，后端缺省为 true。停用后配置仍在，configured 不变。 */
  enabled: boolean;
  running: boolean;
  installed?: boolean;
  listening?: boolean;
  version?: string | null;
  resource?: AppResource;
  minimal: AppField[];
  probes: { key: string; label: string }[];
}

export interface AppField {
  key: string;
  label: string;
  kind: "text" | "secret" | "textarea" | "switch";
  required: boolean;
  help: string;
}

export interface AppSpec {
  id: string;
  name: string;
  summary: string;
  minimal: AppField[];
  scenes: { id: string; name: string; desc: string }[];
  slots: { key: string; label: string; desc: string }[];
  probes: { key: string; label: string }[];
}

export interface RuleSetMeta {
  id: string;
  name: string;
  note: string;
  default_target: string;
}

export interface FixMeta {
  id: string;
  name: string;
  symptom: string;
}

export interface AppCatalog {
  kind: AppKind;
  spec: AppSpec;
  rule_sets: RuleSetMeta[];
  fixes: FixMeta[];
  config_path: string | null;
}

export interface CompileLayer {
  name: string;
  count: number;
}

export interface CompileOverride {
  field: string;
  action: string;
  reason: string;
}

export interface CompileResult {
  ready: boolean;
  layers: CompileLayer[];
  overrides: CompileOverride[];
  warnings: string[];
  total_rules: number;
  proxy_count: number;
  config_path?: string;
  profile_path?: string;
}

export interface TailscalePlanResult {
  ready: boolean;
  warnings: string[];
  commands: { program: string; args: string[]; note: string }[];
  profile_path?: string;
}

export interface TailscalePeer {
  id: string;
  hostname: string;
  dns_name: string;
  os: string;
  ips: string[];
  online: boolean;
  exit_node: boolean;
  exit_node_option: boolean;
  relay: string;
  cur_addr: string;
}

export interface TailscalePrefs {
  route_all: boolean;
  exit_node_id: string;
  advertise_routes: string[];
  advertise_exit_node: boolean;
  accept_routes: boolean;
  accept_dns: boolean;
  ssh: boolean;
}

export interface TailscaleTailnet {
  id: string;
  nickname: string;
  tailnet: string;
  account: string;
  selected: boolean;
}

/** `status --json` + `debug prefs` 收敛后的运行态；界面只读这一份，不再各自解析。 */
export interface TailscaleStatus {
  available: boolean;
  backend_state: string;
  auth_url: string;
  error?: string;
  device: {
    hostname: string;
    dns_name: string;
    os: string;
    ips: string[];
    relay: string;
    online: boolean;
  };
  account: { login_name: string; display_name: string };
  tailnets: TailscaleTailnet[];
  active_tailnet: string | null;
  peers: TailscalePeer[];
  peer_count: number;
  online_peers: number;
  exit_node: string;
  prefs: TailscalePrefs;
}

export interface TailscaleLoginResult {
  ok: boolean;
  needs_login: boolean;
  login_url: string;
  detail: string;
  tailscale: TailscaleStatus;
}

/** ZeroTier 的一个已加入网络；`status=OK` 才代表 Central 已授权且下发了配置。 */
export interface ZerotierNetwork {
  nwid: string;
  name: string;
  status: string;
  type: string;
  assigned: string[];
  mac: string;
  device: string;
  mtu: number | null;
  dhcp: boolean;
}

export interface ZerotierPeer {
  address: string;
  role: string;
  version: string;
  latency: number | null;
  direct: boolean;
  tunneled: boolean;
  path: string;
}

/** `zerotier-cli info/listnetworks/listpeers` 收敛后的运行态，界面只读这一份。 */
export interface ZerotierStatus {
  available: boolean;
  /** Online / Offline / Unreachable / NotInstalled */
  backend_state: string;
  error?: string;
  node_id: string;
  online: boolean;
  version: string;
  primary_port: number | null;
  tcp_fallback: boolean;
  networks: ZerotierNetwork[];
  network_count: number;
  authorized_count: number;
  peers: ZerotierPeer[];
  peer_count: number;
  direct_peers: number;
}

/** ZeroTier 保存/预览返回的命令计划；网络与端口来自 profile。 */
export interface ZerotierPlanResult {
  ready: boolean;
  warnings: string[];
  commands: { program: string; args: string[]; note: string }[];
  networks: string[];
  primary_port: number;
  profile_path?: string;
}

export async function list_apps(): Promise<AppSummary[]> {
  // baseURL 是 /api/v1/apps，这里不能带 "/"：/api/v1/apps/ 会落到 SPA 兜底页拿到 index.html。
  const data: any = await appsAxios.get("");
  return data.apps;
}

export async function get_catalog(kind: AppKind): Promise<AppCatalog> {
  return appsAxios.get(`/${kind}/catalog`);
}

export async function get_profile(kind: AppKind): Promise<any> {
  return appsAxios.get(`/${kind}/profile`);
}

export async function preview_profile(
  kind: AppKind,
  profile: any,
): Promise<CompileResult | TailscalePlanResult | ZerotierPlanResult> {
  return appsAxios.post(`/${kind}/preview`, profile);
}

export async function save_profile(
  kind: AppKind,
  profile: any,
): Promise<CompileResult | TailscalePlanResult | ZerotierPlanResult> {
  return appsAxios.put(`/${kind}/profile`, profile);
}

export interface AppConfigText {
  path: string | null;
  content: string;
  exists: boolean;
  format?: string;
}

/// 读回当前生效的配置文件全文（「保存当前运行配置」与下载用）。
export async function get_config(kind: AppKind): Promise<AppConfigText> {
  return appsAxios.get(`/${kind}/config`);
}

export interface ImportResult {
  id: string;
  source_name: string;
  source: string;
  imported_at: number;
  schema: number;
  origin_path: string;
  effective: string;
  overrides: { field: string; action: string; reason: string }[];
  warnings: string[];
}

/// 新建一份导入配置：原件留档，同时跑一次覆写，回传覆写件。
export async function create_import(
  kind: AppKind,
  body: {
    name?: string;
    content: string;
    source?: string;
    normalize?: boolean;
  },
): Promise<ImportResult> {
  return appsAxios.post(`/${kind}/imports`, body);
}

/// 读回原件（看 diff、下载用）；服务端不可逆删除，只读。
export async function get_import_origin(
  kind: AppKind,
  id: string,
): Promise<{ content: string; exists: boolean; path: string }> {
  return appsAxios.get(`/${kind}/imports/${id}/origin`);
}

// ---------------------------------------------------------------- 运行态

export interface AppRuntimeStatus {
  kind: AppKind;
  service: string;
  installed: boolean;
  binary: string;
  version: string | null;
  active: boolean;
  enabled: boolean;
  listening: boolean;
  listen: string | null;
  /** Tailscale 没有监听端口，真正的运行态在这份快照里。 */
  tailscale?: TailscaleStatus;
  /** ZeroTier 的控制面在本地端口，网络与对端同样只认这份快照。 */
  zerotier?: ZerotierStatus;
}

export interface AppProbeResult {
  key: string;
  label: string;
  ok: boolean;
  detail: string;
  ms?: number;
}

export interface EnableStep {
  name: string;
  ok: boolean;
  detail: string;
}

export interface EnableReport {
  steps: EnableStep[];
  probes: AppProbeResult[];
  status: AppRuntimeStatus;
  compile?: CompileResult | TailscalePlanResult | ZerotierPlanResult;
}

export async function get_status(kind: AppKind): Promise<AppRuntimeStatus> {
  return appsAxios.get(`/${kind}/status`);
}

export async function install_app(kind: AppKind): Promise<any> {
  return appsAxios.post(`/${kind}/install`);
}

export async function start_app(kind: AppKind): Promise<any> {
  return appsAxios.post(`/${kind}/start`);
}

export async function stop_app(kind: AppKind): Promise<any> {
  return appsAxios.post(`/${kind}/stop`);
}

/** 走 Tailscale 的登录/重新授权；没填 key 时返回一条浏览器授权链接。 */
export async function login_tailscale(): Promise<TailscaleLoginResult> {
  return appsAxios.post(`/tailscale/login`, undefined, { timeout: 30000 });
}

export interface TailnetSwitchResult {
  ok: boolean;
  needs_login: boolean;
  detail: string;
  tailscale: TailscaleStatus;
}

/** 切到已登录的另一个 tailnet；id 来自状态里的 tailnets。 */
export async function switch_tailnet(id: string): Promise<TailnetSwitchResult> {
  return appsAxios.post(`/tailscale/switch`, { id }, { timeout: 30000 });
}

/** 一条「指着这个应用」的数据面配置。停用会把它置灰，真正启动后再放回去。 */
export interface AppImpactItem {
  source: "flow" | "dst_ip" | "static_nat4";
  id: string;
  label: string;
  flow_id?: number;
  enabled: boolean;
}

export interface AppImpact {
  total: number;
  flows: AppImpactItem[];
  dst_ips: AppImpactItem[];
  static_nat4: AppImpactItem[];
  /** 已经置灰、等着应用下次启动时恢复的条数 */
  pending_restore: number;
}

export async function disable_app(kind: AppKind): Promise<any> {
  return appsAxios.post(`/${kind}/disable`);
}

/** 停用前的影响面：哪些数据面配置正指着这个应用（只读）。 */
export async function get_app_impact(kind: AppKind): Promise<AppImpact> {
  return appsAxios.get(`/${kind}/impact`);
}

/** 入口侧一条真实监听；`scope` 由后端按绑定地址判定，前端不再二次猜。 */
export interface AppEntryBind {
  port: number;
  proto: string;
  addr: string;
  scope: "loopback" | "all" | "ip";
}

export interface AppConnection {
  kind: AppKind;
  entry: {
    items: AppEntryBind[];
    /** `ss` 读不到时是 `unavailable`，此时不能说「没监听」。 */
    probe: "ss" | "unavailable";
    error?: string;
  };
  egress: {
    supported: boolean;
    iface?: string;
    link_id?: string | null;
    state?: string | null;
    /** 应用 profile 里的 TUN 开关；`false` 表示该 TUN 本来就不会被创建。 */
    tun_enabled?: boolean | null;
    iface_present?: boolean | null;
    operstate?: string | null;
    carrier?: boolean | null;
    error?: string;
  };
}

export async function get_app_connection(
  kind: AppKind,
): Promise<AppConnection> {
  return appsAxios.get(`/${kind}/connection`);
}

export async function get_logs(kind: AppKind, lines = 100): Promise<string> {
  const data: any = await appsAxios.get(`/${kind}/logs`, { params: { lines } });
  return data.lines;
}

export async function run_probes(kind: AppKind): Promise<AppProbeResult[]> {
  const data: any = await appsAxios.post(`/${kind}/probes`);
  return data.probes;
}

/** 应用自带的出口网卡（mihomo 的 TUN）。 */
export interface AppTunLink {
  available: boolean;
  /** 流规则里引用它的 link_id（后端固定，不随启停变化） */
  id: string;
  iface: string;
}

/**
 * 只有网卡真的在、TUN 开关也开着时 `available` 才为真。
 * 界面据此决定要不要把这一项加进出口候选，避免给出一个选了就不通的选项。
 */
export async function get_tun_link(kind: AppKind): Promise<AppTunLink> {
  return appsAxios.get(`/${kind}/tun-link`);
}

export async function enable_app(
  kind: AppKind,
  profile: any,
): Promise<EnableReport> {
  return appsAxios.post(`/${kind}/enable`, profile, { timeout: 600000 });
}

/** 重新启用：配置不动，只装回来并登记，不启动。 */
export async function reenable_app(kind: AppKind): Promise<any> {
  return appsAxios.post(`/${kind}/reenable`, undefined, { timeout: 600000 });
}

/** 卸载：停掉 + 删应用与全部数据 + 摘单元，不可恢复。 */
export async function uninstall_app(kind: AppKind): Promise<any> {
  return appsAxios.delete(`/${kind}`, { timeout: 120000 });
}

// ---------------------------------------------------------------- 可观测性

export interface InsightNode {
  name: string;
  type: string;
  alive: boolean;
  delay: number | null;
  /// 上一次健康检查的时间（epoch 秒）；从没测过是 null。
  tested_at: number | null;
  /// 上一次检查是失败（超时/拒绝），和“没测过”不是一回事。
  last_failed: boolean;
  upload: number;
  download: number;
  connections: number;
}

export interface InsightGroup {
  name: string;
  type: string;
  now: string;
  /** `now` 顺着嵌套组解析后的叶子节点；为空表示该组还没选中任何出口。 */
  now_leaf?: string;
  nodes: number;
}

export interface InsightConnection {
  host: string;
  network: string;
  dest: string;
  source: string;
  rule: string;
  node: string;
  target: string;
  upload: number;
  download: number;
  start: string;
}

export interface InsightRule {
  rule: string;
  hits: number;
  target: string;
}

export interface AppInsight {
  kind: AppKind;
  active: boolean;
  ready?: boolean;
  /** 是否有配置的代理节点；空节点时为 false，即使控制器仍可读。 */
  proxy_ready?: boolean;
  /** 控制器接口是否可读；与是否有代理节点分开。 */
  api_ready?: boolean;
  reason?: string;
  version?: string | null;
  mode?: string;
  listen?: string;
  selected?: string;
  selected_group?: string;
  groups?: InsightGroup[];
  nodes?: InsightNode[];
  dns?: { mihomo_enabled: boolean; note: string };
  totals?: {
    connections: number;
    upload: number;
    download: number;
    memory: number;
  };
  rules?: InsightRule[];
  connections?: InsightConnection[];
  errors?: string[];
  generated_at: number;
}

/// 运行态快照。应用没起来时也会正常返回，`active` 为假，不抛异常。
export async function get_insight(kind: AppKind): Promise<AppInsight> {
  return appsAxios.get(`/${kind}/insight`);
}

/// 让内核把节点重测一遍；返回按延迟排好的结果。
export async function run_speedtest(kind: AppKind): Promise<{
  ok: boolean;
  reason?: string;
  results: { name: string; delay: number | null }[];
}> {
  return appsAxios.post(`/${kind}/insight/speedtest`, null, { timeout: 60000 });
}

/// 强制重下当前表单勾选的远程规则集，返回实际更新的条目。
export async function refresh_rule_sets(
  kind: AppKind,
  profile: any,
): Promise<{
  ok: boolean;
  count: number;
  items: { tag: string; bytes: number; updated_at: number }[];
}> {
  return appsAxios.post(`/${kind}/rule-sets/refresh`, profile, {
    timeout: 60000,
  });
}

// ---------------------------------------------------------------- 导航读数

/** 左栏「规则 · 3 组」三行的数：主出口内核落盘配置里的规则三类。 */
export interface AppRuleReadouts {
  /** 这份数出自哪个内核（mihomo / sing-box），界面据此写「来自谁」。 */
  kind: AppKind;
  file: string;
  direct: number;
  proxy: number;
  block: number;
  total: number;
}

/**
 * 主出口内核的规则三类。`rules: null` 表示「没有启用的代理内核」或「配置文件读不到」，
 * 两种情况都不出数——不写 0 条，因为 0 条是一个合法事实。
 */
export async function get_apps_readouts(): Promise<{
  rules: AppRuleReadouts | null;
}> {
  return appsAxios.get("/readouts");
}

/** 规则归类。左栏三行、规则页三枚 chip、接口的 `scope` 参数共用这一组词。 */
export type AppRuleScope = "direct" | "proxy" | "block";

/** 规则清单里的一行：类型 / 匹配内容 / 去向 / 归类，`index` 是内核配置里的序位（1 起）。 */
export interface AppRuleItem {
  index: number;
  type: string;
  value: string;
  target: string;
  scope: AppRuleScope;
}

/** 规则清单：与 `/readouts` 同一份解析、同一个主出口内核。 */
export interface AppRulesPage {
  kind: AppKind;
  file: string;
  /** 本次过滤的归类；不传时是 `null`（全部）。 */
  scope: AppRuleScope | null;
  total: number;
  counts: { direct: number; proxy: number; block: number };
  /** 本次给了多少行（服务端上限 500） */
  shown: number;
  /** 超过上限被截断；界面要明说，不静默少行 */
  truncated: boolean;
  items: AppRuleItem[];
}

/**
 * 主出口内核的规则清单。`rules: null` 与 `/readouts` 同义：没有启用的代理内核、
 * 或配置文件读不到——此时整组不出数，不写 0 条。
 */
export async function get_apps_rules(
  scope?: AppRuleScope,
): Promise<{ rules: AppRulesPage | null }> {
  return appsAxios.get("/rules", { params: scope ? { scope } : {} });
}

// ---------------------------------------------------------------- 内核版本

/** 更新通道：稳定版 / 预览版（预发布）。 */
export type KernelChannel = "stable" | "preview";

export interface KernelRelease {
  tag?: string;
  version?: string;
  published_at?: string;
  prerelease?: boolean;
  size?: number | null;
  asset?: string | null;
  /** 比本机装的新（或通道不同），界面据此标「有更新」 */
  newer?: boolean;
  /** 盘上的缓存已过期（不是刚查到的），界面要标「上次数据」 */
  stale?: boolean;
  /** 这份数据是什么时候查到的（unix 秒），界面写「上次数据 · 3 小时前」 */
  fetched_at?: number;
  /** 盘上连缓存都没有：后端没联网，等一次 refresh 才有结果 */
  pending?: boolean;
  /** 这次刷新失败的原因（数据仍是上次那份，界面不换掉它） */
  refresh_error?: string | null;
  error?: string;
}

export interface KernelMirrorScore {
  name: string;
  ok: boolean;
  http: number;
  bytes: number;
  ms: number;
  bps: number;
}

/** 本机这一份内核的来路，写在 apps/{kind}/kernel-installed.json。 */
export interface KernelManifest {
  version?: string | null;
  tag?: string | null;
  /** stable / preview / upload / rollback */
  channel?: string | null;
  sha256?: string | null;
  source?: string | null;
  installed_at?: number;
}

/** 一份可回滚的旧内核（bin/<binary>.bak-<时间戳>）。 */
export interface KernelBackup {
  file: string;
  size: number;
  time: number;
  /** 跑 `-v` 读出来的版本行；备份坏了会是 null */
  version: string | null;
}

export interface KernelJob {
  running: boolean;
  ok: boolean | null;
  /** upgrade / rollback / upload */
  job_kind: string;
  /** queued / resolving / probing / downloading / verifying / backing_up / quiescing / installing / restarting / gating / rolling_back / reconciling / done / failed */
  stage: string;
  progress: number;
  message: string;
  /** 只有 upgrade 有值；rollback/upload 为 null */
  channel: string | null;
  from: string | null;
  to: string | null;
  mirror: string | null;
  mirrors: KernelMirrorScore[];
  bytes: number | null;
  sha256: string | null;
  started_at: number;
  finished_at: number | null;
  /** 停服到重新开始监听之间的毫秒数 */
  downtime_ms: number | null;
  /** 升级前出口通不通（服务本来没跑就是 null） */
  egress_before: boolean | null;
  /** 升级后出口通不通 */
  egress_after: boolean | null;
  /** 因为出口没通被自动回滚了 */
  rolled_back: boolean;
  /** 包从哪来：镜像名 / upload / rollback */
  source: string | null;
  /** 什么都没换就结束了（上传的包与本机字节一致等） */
  skipped: boolean;
  error: string | null;
}

export interface AppUpdateInfo {
  supported: boolean;
  reason?: string;
  installed: string | null;
  latest: string | null;
  update_available: boolean;
  source: string | null;
  /** 代理应用首屏还没上游缓存时为 true，界面挂骨架而不是「查询失败」 */
  pending?: boolean;
  checked_at?: number;
  cached?: boolean;
  cache_age_secs?: number;
  /** 官方源里可选的版本；代理应用只给稳定/预览两个通道版本 */
  versions?: string[];
}

/** 只查版本，不下载。refresh=false 只读服务端缓存，用于页面自动检查。 */
export async function check_app_update(
  kind: AppKind,
  refresh = true,
): Promise<AppUpdateInfo> {
  return appsAxios.get(`/${kind}/update`, {
    params: refresh ? undefined : { refresh: false },
    timeout: 120000,
  });
}

export interface AppUpdateApplyResult {
  ok: boolean;
  from: string | null;
  to: string | null;
  downtime_ms: number;
  restarted: boolean;
  restart_error?: string | null;
  binary?: string;
}

/** 组网应用更新：可指定官方目录里的版本；留空装最新版。 */
export async function apply_app_update(
  kind: AppKind,
  version?: string,
): Promise<AppUpdateApplyResult> {
  return appsAxios.post(`/${kind}/update/apply`, null, {
    params: version ? { version } : undefined,
    timeout: 300000,
  });
}

export interface KernelInfo {
  kind: AppKind;
  supported?: boolean;
  reason?: string;
  installed: {
    version: string | null;
    binary: string;
    size: number | null;
    /** 文件在 ≠ 能跑；截断的内核这里会是 false */
    binary_ok?: boolean;
    manifest?: KernelManifest | null;
  };
  /** 可回滚的备份，按时间倒序，最多 3 条 */
  backups?: KernelBackup[];
  stable?: KernelRelease;
  preview?: KernelRelease;
  job?: KernelJob;
  /** 盘上还没有缓存，需要带 `refresh=true` 再拉一次（前端据此自动补一次、并挂「检查中」） */
  checking?: boolean;
}

/** `refresh` 用于用户主动点「检查更新」：绕过后端 10 分钟缓存重查上游。 */
export async function get_kernel(
  kind: AppKind,
  refresh = false,
): Promise<KernelInfo> {
  return appsAxios.get(`/${kind}/kernel`, {
    params: refresh ? { refresh: true } : undefined,
    timeout: 120000,
  });
}

/** 起一次升级。后端立刻返回作业快照，真正干活在后台，进度靠轮询。 */
export async function start_kernel_upgrade(
  kind: AppKind,
  channel: KernelChannel,
  force = false,
): Promise<KernelJob> {
  return appsAxios.post(`/${kind}/kernel/upgrade`, { channel, force });
}

export async function get_kernel_upgrade(kind: AppKind): Promise<KernelJob> {
  return appsAxios.get(`/${kind}/kernel/upgrade`);
}

/** 安装指定 GitHub tag 的内核；允许降级和同版本重装。 */
export async function start_kernel_version(
  kind: AppKind,
  version: string,
): Promise<KernelJob> {
  return appsAxios.post(`/${kind}/kernel/version`, { version });
}

/** 面板重启后核对中断的作业。只读取实际状态，不自动重装/回滚。 */
export async function reconcile_kernel(kind: AppKind): Promise<KernelJob> {
  return appsAxios.post(`/${kind}/kernel/upgrade/reconcile`);
}

/** 回滚到上一份备份。同样起一个后台作业，进度用 `get_kernel_upgrade` 轮询。 */
export async function start_kernel_rollback(kind: AppKind): Promise<KernelJob> {
  return appsAxios.post(`/${kind}/kernel/rollback`);
}

/**
 * 离线安装：把本地内核包（.gz / .tar.gz，或直接是二进制）传上去。
 * 走原始 body，不是 multipart；`sha256` 可选，带上就逐字节核对。
 */
export async function upload_kernel(
  kind: AppKind,
  file: File,
  opts: { sha256?: string; force?: boolean } = {},
): Promise<KernelJob> {
  return appsAxios.post(`/${kind}/kernel/upload`, file, {
    headers: { "Content-Type": "application/octet-stream" },
    params: {
      filename: file.name,
      ...(opts.sha256 ? { sha256: opts.sha256 } : {}),
      ...(opts.force ? { force: true } : {}),
    },
    timeout: 300000,
  });
}
