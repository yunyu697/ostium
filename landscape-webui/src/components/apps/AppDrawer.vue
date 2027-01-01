<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { NDrawer, NDrawerContent } from "naive-ui";
import {
  create_import,
  enable_app,
  get_catalog,
  get_config,
  get_import_origin,
  get_logs,
  get_profile,
  get_status,
  preview_profile,
  refresh_rule_sets,
  run_probes,
  save_profile,
  stop_app,
  type AppCatalog,
  type AppKind,
  type AppProbeResult,
  type AppRuntimeStatus,
  type CompileResult,
  type EnableStep,
  type TailscalePlanResult,
  type ZerotierPlanResult,
} from "@/api/apps";
import {
  catSummary as catSummaryOf,
  catProbe as catProbeOf,
  catScene,
  catRuleSet,
  catFix,
} from "@/data/catalog-i18n";
import { capabilitiesOf } from "@/apps/capabilities";

const props = defineProps<{
  show: boolean;
  kind: AppKind;
  /** 嵌进应用页的分区时置 true：不渲染抽屉外壳，只出内容 */
  inline?: boolean;
  /** inline 时只显示这一段，其余 section 收起来 */
  only?: "settings" | "rules" | "config";
}>();
/** 后端 `DEFAULT_PRIMARY_PORT` 的前端镜像；只用于后端没回值时的兜底。 */
const ZT_DEFAULT_PORT = 9994;
const emit = defineEmits<{
  (e: "update:show", v: boolean): void;
  (e: "saved"): void;
}>();

const { t } = useI18n();

// 后端 catalog 的业务文案（简介/场景/规则集/修复/探测项）走翻译层，未命中回退原文
const catSummary = (fb: string) => catSummaryOf(props.kind, fb);
const catProbe = (key: string, fb: string) => catProbeOf(props.kind, key, fb);
/** 两内核共用 profile 模型，差异只读这里的能力位，不在模板里按 kind 写分支。 */
const caps = computed(() => capabilitiesOf(props.kind));

const visible = computed({
  get: () => props.show,
  set: (v: boolean) => emit("update:show", v),
});

const catalog = ref<AppCatalog | null>(null);
const profile = reactive<any>({});
const loading = ref(false);
const busy = ref(false);
const tab = ref("basic");
const result = ref<CompileResult | null>(null);
const plan = ref<TailscalePlanResult | ZerotierPlanResult | null>(null);
const rs_refreshing = ref(false);
type RuleSetCacheItem = {
  tag: string;
  exists: boolean;
  bytes: number;
  updated_at: number;
};
const rs_cache = ref<RuleSetCacheItem[]>([]);

/// axios 拦截器已经把后端的拒绝理由拆成 `response.data` 再 reject，所以 catch 到的
/// 可能就是一段裸字符串；只读 `e.response.data` 会把它整个丢掉。
function apiErrorText(e: any): string {
  if (typeof e === "string") return e;
  if (typeof e?.response?.data === "string") return e.response.data;
  return e?.message ?? "";
}

// 运行态：装没装、跑没跑、探得通不通
const status = ref<AppRuntimeStatus | null>(null);
const probes = ref<AppProbeResult[]>([]);
const steps = ref<EnableStep[]>([]);
const logsText = ref("");
const showLogs = ref(false);
const enabling = ref(false);
const probing = ref(false);

/** 只有代理内核走接入源 + 规则 + 配置文件；两个组网应用共用「连接」一段。 */
const isProxy = computed(() => caps.value.proxy);
const isTailscale = computed(() => caps.value.mesh === "tailscale");
const isZerotier = computed(() => caps.value.mesh === "zerotier");

/** 网络 ID 是 16 位十六进制；这里只给即时反馈，真正对账仍以后端 normalized 为准。 */
const ztNetworks = computed(() => {
  const lines = String(profile.networks_text ?? "")
    .split(/\r?\n/)
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);
  const valid: string[] = [];
  const invalid: string[] = [];
  for (const line of lines) {
    if (!/^[0-9a-f]{16}$/.test(line)) {
      if (!invalid.includes(line)) invalid.push(line);
      continue;
    }
    if (!valid.includes(line)) valid.push(line);
  }
  return { valid, invalid };
});

/** 出口节点只列「可作出口」的在线对端；当前值即使不在列表里也要留住。 */
const exitOptions = computed(() => {
  const peers = (status.value?.tailscale?.peers ?? []).filter(
    (p) => p.exit_node_option,
  );
  const opts = peers.map((p) => ({
    label: p.hostname || p.ips?.[0] || p.id,
    // CLI 只吃 IP 或 base name，DNS 全名带尾点不会被当成节点名。
    value: p.hostname || p.ips?.[0] || p.id,
  }));
  const cur = String(profile.exit_node ?? "").trim();
  if (cur && !opts.some((o) => o.value === cur)) {
    opts.unshift({ label: cur, value: cur });
  }
  return opts;
});

// 状态本身信息量大：版本串里只有版本号有用，其余塞进 title
const stateText = computed(() =>
  status.value?.active
    ? t("apps.state_running")
    : status.value?.installed
      ? t("apps.drawer.state_installed_stopped")
      : t("apps.state_absent"),
);
const stateTone = computed(() =>
  status.value?.active
    ? "is-live"
    : status.value?.installed
      ? "is-idle"
      : "is-off",
);
const versionShort = computed(() => {
  const raw = status.value?.version ?? "";
  const hit = raw.match(/\bv?\d+\.\d+\.\d+\b/);
  return hit ? hit[0] : raw;
});

const targets = computed(() => [
  { label: t("apps.drawer.target_auto"), value: "auto" },
  { label: t("apps.drawer.target_proxy"), value: "proxy" },
  { label: t("apps.drawer.target_media"), value: "media" },
  { label: t("apps.drawer.target_ai"), value: "ai" },
  { label: t("apps.drawer.target_direct"), value: "direct" },
  { label: t("apps.drawer.target_reject"), value: "reject" },
]);

function targetLabel(v?: string | null) {
  return (
    targets.value.find((x) => x.value === v)?.label ??
    t("apps.drawer.target_auto")
  );
}

const kindOptions = computed(() => [
  { label: t("apps.drawer.match_domain_suffix"), value: "domain_suffix" },
  { label: t("apps.drawer.match_domain"), value: "domain" },
  { label: t("apps.drawer.match_domain_keyword"), value: "domain_keyword" },
  { label: t("apps.drawer.match_ip_cidr"), value: "ip_cidr" },
  { label: t("apps.drawer.match_geosite"), value: "geosite" },
  { label: t("apps.drawer.match_geoip"), value: "geoip" },
]);

// 高级里的四件事各自独立成段，用同一排小标签切换。
// 顺序按「先选规则，再管配置」：规则集 → 修复 → 规则包 → 配置。
// 导入不是平级分区，它只是「配置」里的一种来源，跟保存、切换并列。
type SubId = "rules" | "fixes" | "packs" | "config";
const subs = computed<{ id: SubId; label: string }[]>(() => [
  { id: "rules", label: t("apps.drawer.sub_rules") },
  { id: "fixes", label: t("apps.drawer.sub_fixes") },
  { id: "packs", label: t("apps.drawer.sub_packs") },
  { id: "config", label: t("apps.drawer.sub_config") },
]);
const sub = ref<SubId>("rules");

// 应用页的分区比抽屉页签更细：一个分区可能要几段抽屉内容拼起来。
// 抽屉里仍按页签走，inline 时按 only 决定谁露面。
function showPane(id: "basic" | "scene" | "advanced"): boolean {
  if (!props.inline) return tab.value === id;
  if (props.only === "settings")
    return id === "basic" || (isProxy.value && id === "scene");
  if (props.only === "rules" || props.only === "config")
    return id === "advanced";
  return true;
}
function showSub(id: SubId): boolean {
  if (!props.inline) return sub.value === id;
  if (props.only === "rules") return id !== "config";
  if (props.only === "config") return id === "config";
  return true;
}

// 影响面只在抬头写一次，不再用一排 chip 占掉一整块
const impactSummary = computed(() => {
  if (isZerotier.value) return t("apps.drawer.zt_impact");
  if (!isProxy.value) return t("apps.drawer.status_after_login");
  const rs = (profile.rule_sets ?? []).length;
  const fx = (profile.fixes ?? []).length;
  const count = ruleCount.value
    ? t("apps.drawer.impact_count", { n: ruleCount.value })
    : t("apps.drawer.impact_pending");
  return t("apps.drawer.impact", { rules: rs, fixes: fx, count });
});

/// 分段控件：左右键可切，不用鼠标也能走完
function stepSeg<T extends { id: string }>(
  list: T[],
  cur: string,
  delta: number,
): string {
  const i = list.findIndex((x) => x.id === cur);
  const next = (i + delta + list.length) % list.length;
  return list[next].id;
}
function onSegKey(e: KeyboardEvent) {
  if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
  e.preventDefault();
  const order = [
    "basic",
    ...(isProxy.value && catalog.value?.spec.scenes.length ? ["scene"] : []),
    ...(isProxy.value ? ["advanced"] : []),
  ];
  const next = stepSeg(
    order.map((id) => ({ id })),
    tab.value,
    e.key === "ArrowRight" ? 1 : -1,
  );
  tab.value = next;
  (document.getElementById(`seg-${next}`) as HTMLElement | null)?.focus();
}
function onSubKey(e: KeyboardEvent) {
  if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
  e.preventDefault();
  const next = stepSeg(
    subs.value,
    sub.value,
    e.key === "ArrowRight" ? 1 : -1,
  ) as SubId;
  sub.value = next;
  (document.getElementById(`sub-${next}`) as HTMLElement | null)?.focus();
}

// 配置文件库：一个应用存多份，只有「当前」那份参与编译
const fileInput = ref<HTMLInputElement | null>(null);
const dragging = ref(false);
const pasteOpen = ref(false);
const pasteText = ref("");
const editingId = ref("");

function importList(): any[] {
  if (!Array.isArray(profile.imports)) profile.imports = [];
  return profile.imports;
}
function importLineCount(raw?: string) {
  return String(raw ?? "").trim() ? String(raw).split("\n").length : 0;
}
function importSize(raw?: string) {
  const n = new Blob([String(raw ?? "")]).size;
  if (!n) return "0 KB";
  return n >= 1024 * 1024
    ? `${(n / 1024 / 1024).toFixed(1)} MB`
    : `${Math.max(1, Math.round(n / 1024))} KB`;
}
function importDate(ts?: number) {
  if (!ts) return t("apps.drawer.early_import");
  const d = new Date(ts * 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}
const activeImport = computed(
  () => importList().find((c) => c.id === profile.active_import) ?? null,
);

// 入库时先跑一次覆写（原件留档在服务端），库里存的直接是覆写件，
// 以后切换、保存都不再重算，也不会因为覆写规则变化而内容漂移。
async function addImport(
  name: string,
  raw: string,
  source: string,
  normalize = true,
) {
  const text = String(raw ?? "");
  if (!text.trim()) return;
  try {
    const r = await create_import(props.kind, {
      name: name || undefined,
      content: text,
      source,
      normalize,
    });
    const list = importList();
    list.push({
      id: r.id,
      source_name: r.source_name,
      raw: r.effective,
      imported_at: r.imported_at,
      source: r.source || source,
      schema: r.schema,
      overwrite_count: r.overrides?.length ?? 0,
      warnings: r.warnings ?? [],
    });
    if (
      !profile.active_import ||
      !list.some((c) => c.id === profile.active_import)
    ) {
      profile.active_import = list[list.length - 1].id;
    }
    if (r.overrides?.length) {
      window.$message?.success(
        t("apps.drawer.msg_imported_overridden", { n: r.overrides.length }),
      );
    } else {
      window.$message?.success(t("apps.drawer.msg_imported"));
    }
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ?? e?.message ?? t("apps.drawer.msg_import_failed"),
    );
  }
}
function setActiveImport(id: string) {
  profile.active_import = id;
}
/// 配置库的任何一次改动都要立刻落盘，不能只改界面
async function persistLibrary(okMsg: string, failMsg: string) {
  try {
    await save_profile(props.kind, buildPayload());
    window.$message?.success(okMsg);
    emit("saved");
  } catch (e: any) {
    const detail =
      typeof e?.response?.data === "string" ? e.response.data : e?.message;
    window.$message?.error(detail ?? failMsg);
    load();
  }
}

async function removeImport(id: string) {
  const list = importList();
  const hit = list.find((c) => c.id === id);
  const idx = list.findIndex((c) => c.id === id);
  if (idx < 0) return;
  if (profile.active_import === id) {
    window.$message?.warning(t("apps.drawer.msg_active_delete_blocked"));
    return;
  }
  list.splice(idx, 1);
  await persistLibrary(
    t("apps.drawer.msg_deleted", {
      name: hit?.source_name || t("apps.drawer.config_word"),
    }),
    t("apps.drawer.msg_delete_failed"),
  );
}

async function commitRename() {
  const id = editingId.value;
  if (!id) return;
  editingId.value = "";
  const hit = importList().find((c) => c.id === id);
  if (!hit) return;
  const name =
    String(hit.source_name ?? "").trim() || t("apps.drawer.unnamed_config");
  hit.source_name = name;
  await persistLibrary(
    t("apps.drawer.msg_renamed", { name }),
    t("apps.drawer.msg_rename_failed"),
  );
}
function addPasted() {
  const text = pasteText.value.trim();
  if (!text) return;
  addImport(t("apps.drawer.paste_config_name"), text, "paste");
  pasteText.value = "";
  pasteOpen.value = false;
}

// —— 原件：只读留档，看内容 / 下载 ——
const originOpen = ref(false);
const originName = ref("");
const originText = ref("");
const originLoading = ref(false);

async function openOrigin(c: any) {
  originName.value = c.source_name || t("apps.drawer.unnamed_config");
  originText.value = "";
  originOpen.value = true;
  originLoading.value = true;
  try {
    const r = await get_import_origin(props.kind, c.id);
    originText.value = r?.exists ? r.content : t("apps.drawer.origin_empty");
  } catch (e: any) {
    originText.value = t("apps.drawer.origin_read_failed", {
      msg: e?.message ?? "",
    });
  } finally {
    originLoading.value = false;
  }
}
function downloadOrigin() {
  if (!originText.value.trim()) return;
  const blob = new Blob([originText.value], {
    type: "text/plain;charset=utf-8",
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `${originName.value.replace(/[\\/:*?"<>|]/g, "_")}.origin.yaml`;
  a.click();
  URL.revokeObjectURL(url);
}

// —— 配置：保存当前运行配置 / 切换 / 下载 ——
const saveOpen = ref(false);
const saveName = ref("");
const switching = ref("");

function defaultSaveName() {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return t("apps.drawer.runtime_config_name", {
    md: `${p(d.getMonth() + 1)}-${p(d.getDate())}`,
    hm: `${p(d.getHours())}:${p(d.getMinutes())}`,
  });
}
function openSave() {
  saveName.value = defaultSaveName();
  saveOpen.value = true;
}

/// 把磁盘上真正在跑的那份配置读回来，存进库里（不是拿界面表单重新拼一遍）
async function saveRunning() {
  const name = saveName.value.trim() || defaultSaveName();
  busy.value = true;
  try {
    const r = await get_config(props.kind);
    if (!r?.content?.trim()) {
      window.$message?.warning(t("apps.drawer.msg_no_config_yet"));
      return;
    }
    // 运行态配置本身就是成品，不再走一遍覆写
    await addImport(name, r.content, "runtime", false);
    saveOpen.value = false;
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ??
        e?.message ??
        t("apps.drawer.msg_read_runtime_failed"),
    );
  } finally {
    busy.value = false;
  }
}

/// 切换 = 把它设成运行配置：写盘并重载，和「保存并生效」同一条链路
async function switchTo(c: any) {
  if (c.id === profile.active_import) return;
  switching.value = c.id;
  profile.active_import = c.id;
  try {
    await runEnable(c.source_name || t("apps.drawer.unnamed_config"));
  } finally {
    switching.value = "";
  }
}

function downloadImport(c: any) {
  const raw = String(c.raw ?? "");
  if (!raw.trim()) return;
  const ext = caps.value.configExt;
  const safe = String(c.source_name || "config").replace(/[\\/:*?"<>|]/g, "_");
  const blob = new Blob([raw], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `${safe}.${ext}`;
  a.click();
  URL.revokeObjectURL(url);
}

// 规则包：每个包的粘贴面板与未识别策略聚合
const packUi = reactive<
  Record<
    number,
    { paste: boolean; text: string; unknown: Record<string, number> }
  >
>({});

function packState(i: number) {
  if (!packUi[i]) packUi[i] = { paste: false, text: "", unknown: {} };
  return packUi[i];
}

// 策略别名表：用户粘进来的第三列千奇百怪，这里把能认的认下来
const TARGET_ALIAS: Record<string, string> = {
  DIRECT: "direct",
  直连: "direct",
  "🎯 全球直连": "direct",
  REJECT: "reject",
  "REJECT-DROP": "reject",
  拦截: "reject",
  "🛑 广告拦截": "reject",
  广告拦截: "reject",
  PROXY: "proxy",
  代理: "proxy",
  节点选择: "proxy",
  "🚀 节点选择": "proxy",
  "🚀 代理": "proxy",
  "LAND-PROXY": "proxy",
  SELECT: "proxy",
  AUTO: "auto",
  自动选择: "auto",
  "♻️ 自动选择": "auto",
  "LAND-MEDIA": "media",
  流媒体: "media",
  "📺 流媒体": "media",
  "LAND-AI": "ai",
  AI: "ai",
  "AI 服务": "ai",
  "🤖 AI服务": "ai",
};

const KIND_MAP: Record<string, string> = {
  DOMAIN: "domain",
  "DOMAIN-SUFFIX": "domain_suffix",
  "DOMAIN-KEYWORD": "domain_keyword",
  "IP-CIDR": "ip_cidr",
  GEOSITE: "geosite",
  GEOIP: "geoip",
};

function mapTarget(raw: string): string | null {
  const s = raw.trim();
  return TARGET_ALIAS[s] ?? TARGET_ALIAS[s.toUpperCase()] ?? null;
}

/// 解析多行规则：能认的直接成条目，认不出的策略名聚合成组，交给用户点一次
function parseRuleText(text: string) {
  const rules: any[] = [];
  const unknown: Record<string, number> = {};
  let unsupported = 0;
  for (const line of text.split("\n")) {
    const s = line.trim();
    if (!s || s.startsWith("#") || s.startsWith("//")) continue;
    const parts = s.split(",").map((x) => x.trim());
    const kind = KIND_MAP[parts[0]?.toUpperCase() ?? ""];
    if (!kind || parts.length < 2 || !parts[1]) {
      unsupported += 1;
      continue;
    }
    const rawTarget = parts[2] ?? "";
    const target = rawTarget ? mapTarget(rawTarget) : null;
    if (rawTarget && !target)
      unknown[rawTarget] = (unknown[rawTarget] ?? 0) + 1;
    rules.push({
      kind,
      value: parts[1],
      target,
      pending: target ? undefined : rawTarget || undefined,
      no_resolve: parts.slice(3).includes("no-resolve"),
    });
  }
  return { rules, unknown, unsupported };
}

function resetProxyProfile() {
  Object.assign(profile, {
    subscription: { kind: "provider", url: "", interval_hours: 12 },
    scene: "smart",
    rule_sets: [],
    fixes: [],
    custom_rule_sets: [],
    imports: [],
    active_import: "",
    imported: null,
    tun_enabled: false,
  });
}

async function load() {
  loading.value = true;
  result.value = null;
  plan.value = null;
  try {
    const [cat, prof] = await Promise.all([
      get_catalog(props.kind),
      get_profile(props.kind),
    ]);
    catalog.value = cat;
    get_status(props.kind)
      .then((st) => (status.value = st))
      .catch(() => (status.value = null));
    const p = prof.profile ?? {};
    rs_cache.value =
      props.kind === "sing-box" ? (prof.rule_sets_cache ?? []) : [];
    if (props.kind === "tailscale") {
      Object.assign(profile, {
        auth_key: "",
        accept_routes: false,
        advertise_subnets: [],
        exit_node: "",
        advertise_exit_node: false,
        accept_dns: false,
        ssh: false,
        panel_access: true,
        ...p,
      });
      if (Array.isArray(profile.advertise_subnets)) {
        profile.subnet_text = profile.advertise_subnets.join("\n");
      }
    } else if (props.kind === "zerotier") {
      Object.assign(profile, {
        networks_text: "",
        primary_port: ZT_DEFAULT_PORT,
        allow_global: false,
        allow_default_route: false,
        allow_dns: false,
        panel_access: true,
        ...p,
      });
      profile.networks_text = (
        Array.isArray(p.networks) ? p.networks : []
      ).join("\n");
    } else {
      resetProxyProfile();
      Object.assign(profile, p);
      if (!caps.value.clashSubscription) {
        // sing-box 只认节点链接 / 导入 JSON；旧档案里残留的 provider 不能让它继续生效
        profile.sub_mode = "nodes";
        profile.node_text = (p.subscription?.links ?? []).join("\n");
      } else if (p.subscription?.kind === "provider") {
        profile.sub_mode = "provider";
      } else if (p.subscription?.kind === "nodes") {
        profile.sub_mode = "nodes";
        profile.node_text = (p.subscription.links ?? []).join("\n");
      } else {
        profile.sub_mode = "provider";
      }
      // 配置文件库：老版本只有单份 imported，读进来时补成一条，用户看到的还是同一份
      const legacy = p.imported?.raw?.trim()
        ? [
            {
              id: "cfg-legacy",
              source_name:
                p.imported.source_name || t("apps.drawer.legacy_config"),
              raw: p.imported.raw,
              imported_at: 0,
              source: "legacy",
            },
          ]
        : [];
      profile.imports = (Array.isArray(p.imports) ? p.imports : []).map(
        (c: any, i: number) => ({
          id: c.id || `cfg-${i + 1}`,
          source_name: c.source_name || t("apps.drawer.config_n", { n: i + 1 }),
          raw: String(c.raw ?? ""),
          imported_at: Number(c.imported_at ?? 0),
          source: c.source || "",
          // 这两项丢了会把覆写件当原件再覆写一次
          schema: Number(c.schema ?? 0),
          overwrite_count: Number(c.overwrite_count ?? 0),
        }),
      );
      if (!profile.imports.length && legacy.length) profile.imports = legacy;
      profile.active_import =
        p.active_import &&
        profile.imports.some((c: any) => c.id === p.active_import)
          ? p.active_import
          : (profile.imports[0]?.id ?? "");
    }
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ?? e?.message ?? t("apps.drawer.msg_load_failed"),
    );
  } finally {
    loading.value = false;
  }
}

watch(
  () => [props.show, props.kind] as const,
  ([v]) => {
    // 嵌在应用页里时不靠 show 驱动：挂载就得把配置读出来
    if (!v && !props.inline) return;
    tab.value =
      props.only === "rules" || props.only === "config" ? "advanced" : "basic";
    sub.value = props.only === "config" ? "config" : "rules";
    probes.value = [];
    steps.value = [];
    logsText.value = "";
    showLogs.value = false;
    load();
  },
  { immediate: true },
);

function syncSubscription() {
  if (!isProxy.value) return;
  if (profile.sub_mode === "nodes") {
    profile.subscription = {
      kind: "nodes",
      links: String(profile.node_text ?? "")
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean),
    };
  } else {
    profile.subscription = {
      kind: "provider",
      url: String(profile.subscription?.url ?? "").trim(),
      interval_hours: 12,
    };
  }
}

function buildPayload() {
  if (isProxy.value) {
    syncSubscription();
    // 配置文件库：只把有内容的条目写回，当前项必须指向库内存在的一条
    profile.imports = importList()
      .filter((c) => String(c.raw ?? "").trim())
      .map((c) => ({
        id: c.id,
        source_name:
          String(c.source_name ?? "").trim() || t("apps.drawer.unnamed_config"),
        raw: c.raw,
        imported_at: Number(c.imported_at ?? 0),
        source: c.source ?? "",
        // schema / 覆写条数必须原样带回去，否则服务端会把覆写件当成原件再覆写一次
        schema: Number(c.schema ?? 0),
        overwrite_count: Number(c.overwrite_count ?? 0),
      }));
    profile.active_import =
      profile.imports.find((c: any) => c.id === profile.active_import)?.id ??
      profile.imports[0]?.id ??
      null;
    profile.imported = null;
    // 规则包落盘：包级出口是持久字段；规则出口留空表示跟随本包
    profile.custom_rule_sets = (profile.custom_rule_sets ?? []).map(
      (p: any) => ({
        name: String(p.name ?? "").trim() || t("apps.drawer.unnamed_pack"),
        enabled: p.enabled !== false,
        target: p.target ?? null,
        rules: (p.rules ?? [])
          .filter((r: any) => String(r.value ?? "").trim())
          .map((r: any) => ({
            kind: r.kind,
            value: String(r.value).trim(),
            target: r.target ?? null,
            no_resolve: !!r.no_resolve,
          })),
      }),
    );
    return {
      subscription: profile.subscription,
      scene: profile.scene,
      rule_sets: profile.rule_sets,
      fixes: profile.fixes,
      custom_rule_sets: profile.custom_rule_sets,
      imports: profile.imports,
      active_import: profile.active_import,
      tun_enabled: caps.value.tun ? !!profile.tun_enabled : false,
    };
  }
  if (isZerotier.value) {
    return {
      networks: String(profile.networks_text ?? "")
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean),
      allow_global: !!profile.allow_global,
      allow_default_route: !!profile.allow_default_route,
      allow_dns: !!profile.allow_dns,
      primary_port: Number(profile.primary_port ?? ZT_DEFAULT_PORT),
      panel_access: !!profile.panel_access,
    };
  }
  return {
    auth_key: profile.auth_key || null,
    accept_routes: profile.accept_routes,
    advertise_subnets: String(profile.subnet_text ?? "")
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean),
    exit_node: profile.exit_node || null,
    advertise_exit_node: profile.advertise_exit_node,
    accept_dns: profile.accept_dns,
    ssh: profile.ssh,
    panel_access: profile.panel_access !== false,
  };
}

async function runPreview() {
  busy.value = true;
  try {
    const r = await preview_profile(props.kind, buildPayload());
    if (!isProxy.value) {
      plan.value = r as TailscalePlanResult | ZerotierPlanResult;
    } else {
      result.value = r as CompileResult;
    }
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ?? e?.message ?? t("apps.drawer.msg_preview_failed"),
    );
  } finally {
    busy.value = false;
  }
}

async function runSave() {
  busy.value = true;
  try {
    const r = await save_profile(props.kind, buildPayload());
    if (!isProxy.value) {
      plan.value = r as TailscalePlanResult | ZerotierPlanResult;
    } else {
      result.value = r as CompileResult;
    }
    window.$message?.success(t("apps.drawer.msg_saved"));
    emit("saved");
    refreshCacheMeta();
  } catch (e: any) {
    // 后端的拒绝理由（比如"新配置没通过内核校验，已保留上一份可运行的"）在 response.data 里，
    // 只取 e.message 会退化成 "Request failed with status code 400"。
    const detail = apiErrorText(e);
    window.$message?.error(detail || t("apps.drawer.msg_save_failed"));
  } finally {
    busy.value = false;
  }
}

function applyCompile(r: any) {
  if (!isProxy.value)
    plan.value = r as TailscalePlanResult | ZerotierPlanResult;
  else result.value = r as CompileResult;
}

async function refreshStatus() {
  try {
    status.value = await get_status(props.kind);
  } catch {
    status.value = null;
  }
}

/// 只刷新规则集缓存的 stat 信息，不碰表单，避免把未保存的编辑覆盖掉。
async function refreshCacheMeta() {
  if (props.kind !== "sing-box") return;
  try {
    const p = await get_profile(props.kind);
    rs_cache.value = p.rule_sets_cache ?? [];
  } catch {
    // 读不到就保留旧值，下一次打开抽屉会重新取
  }
}

/// 启用：保存 → 安装 → 登记单元。**不启动**，启动是应用页自己顶部的事。
async function runEnable(switchLabel?: string) {
  enabling.value = true;
  steps.value = [];
  probes.value = [];
  showLogs.value = false;
  try {
    const r = await enable_app(props.kind, buildPayload());
    steps.value = r.steps ?? [];
    status.value = r.status ?? status.value;
    if (r.compile) applyCompile(r.compile);
    const bad = steps.value.filter((x) => !x.ok);
    if (bad.length)
      window.$message?.warning(
        t("apps.drawer.msg_check_failed", { name: bad[0].name }),
      );
    else
      window.$message?.success(
        switchLabel
          ? t("apps.drawer.msg_enabled_switch", { name: switchLabel })
          : t("apps.drawer.msg_enabled"),
      );
    emit("saved");
    refreshCacheMeta();
  } catch (e: any) {
    const detail = apiErrorText(e);
    window.$message?.error(detail || t("apps.drawer.msg_enable_failed"));
    refreshStatus();
  } finally {
    enabling.value = false;
  }
}

async function runProbe() {
  probing.value = true;
  try {
    probes.value = await run_probes(props.kind);
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ?? e?.message ?? t("apps.drawer.msg_probe_failed"),
    );
  } finally {
    probing.value = false;
  }
}

async function doStop() {
  try {
    await stop_app(props.kind);
    window.$message?.success(t("apps.drawer.msg_stopped"));
    await refreshStatus();
  } catch (e: any) {
    window.$message?.error(
      e?.response?.data ?? e?.message ?? t("apps.drawer.msg_stop_failed"),
    );
  }
}

async function doLogs() {
  showLogs.value = !showLogs.value;
  if (!showLogs.value) return;
  try {
    logsText.value =
      (await get_logs(props.kind, 120)) || t("apps.drawer.msg_no_logs");
  } catch {
    logsText.value = t("apps.drawer.msg_logs_failed");
  }
}

function toggleRuleSet(id: string, on: boolean) {
  const list: any[] = profile.rule_sets ?? [];
  if (on) {
    if (!list.some((x) => x.id === id)) list.push({ id, target: null });
  } else {
    profile.rule_sets = list.filter((x) => x.id !== id);
    return;
  }
  profile.rule_sets = list;
}

function ruleSetChecked(id: string) {
  return (profile.rule_sets ?? []).some((x: any) => x.id === id);
}

function ruleSetTarget(id: string) {
  return (
    (profile.rule_sets ?? []).find((x: any) => x.id === id)?.target ?? null
  );
}

/// 预设推荐的出口，来自后端 catalog 的 default_target
function ruleSetPreset(id: string): string {
  const rs = (catalog.value?.rule_sets ?? []).find((x: any) => x.id === id);
  return rs?.default_target ?? "auto";
}

/// 下拉里显示生效值：用户没改过就显示预设，改过就显示改过的
function ruleSetEffective(id: string) {
  return ruleSetTarget(id) ?? ruleSetPreset(id);
}

function setRuleSetTarget(id: string, v: string | null) {
  const item = (profile.rule_sets ?? []).find((x: any) => x.id === id);
  if (!item) return;
  // 选回预设值就存 null，界面上继续带「推荐」标记
  item.target = !v || v === ruleSetPreset(id) ? null : v;
}

function resetRuleSetTarget(id: string) {
  const item = (profile.rule_sets ?? []).find((x: any) => x.id === id);
  if (item) item.target = null;
}

function ageLabel(ts: number): string {
  const s = Math.max(0, Math.floor(Date.now() / 1000) - ts);
  if (s < 60) return t("apps.drawer.rs_age_now");
  if (s < 3600) return t("apps.drawer.rs_age_min", { n: Math.floor(s / 60) });
  if (s < 86400)
    return t("apps.drawer.rs_age_hour", { n: Math.floor(s / 3600) });
  return t("apps.drawer.rs_age_day", { n: Math.floor(s / 86400) });
}

function cacheSize(n: number): string {
  if (!n) return "0 KB";
  return n >= 1024 * 1024
    ? `${(n / 1024 / 1024).toFixed(1)} MB`
    : `${Math.max(1, Math.round(n / 1024))} KB`;
}

/// 规则集缓存只对 sing-box 有意义；显示当前配置引用到的份数与最老一份的年龄。
const rsCacheText = computed(() => {
  // 没勾任何规则集时，编译仍会带 geosite-cn/geoip-cn 两条基线；此时不显示缓存摘要，
  // 否则空表单也会报「缺 2 份」，看起来像配置坏了。
  if (!(profile.rule_sets ?? []).length) return "";
  const list = rs_cache.value;
  if (!list.length) return "";
  const missing = list.filter((x) => !x.exists).length;
  if (missing) return t("apps.drawer.rs_cache_missing", { n: missing });
  const stamps = list.map((x) => x.updated_at).filter((n) => n > 0);
  if (!stamps.length)
    return t("apps.drawer.rs_cache_unknown", { n: list.length });
  return t("apps.drawer.rs_cache_age", {
    n: list.length,
    age: ageLabel(Math.min(...stamps)),
  });
});

const rsCacheDetail = computed(() =>
  rs_cache.value
    .map((x) =>
      x.exists
        ? `${x.tag} · ${cacheSize(x.bytes)} · ${ageLabel(x.updated_at)}`
        : `${x.tag} · ${t("apps.drawer.rs_cache_item_missing")}`,
    )
    .join("\n"),
);

/// 保存时只在缓存缺失时补下，用户想拿规则集的最新版本时走这个入口。
/// 只改 `rule-sets/` 下的缓存文件，不动 profile，也不重启内核。
async function refreshRuleSets() {
  if (rs_refreshing.value) return;
  rs_refreshing.value = true;
  try {
    const r = await refresh_rule_sets(props.kind, buildPayload());
    rs_cache.value = (r.items ?? []).map((x) => ({
      tag: x.tag,
      exists: true,
      bytes: x.bytes,
      updated_at: x.updated_at || Math.floor(Date.now() / 1000),
    }));
    if (r.count > 0) {
      window.$message?.success(
        t("apps.drawer.rs_refresh_done", { n: r.count }),
      );
    } else {
      window.$message?.info(t("apps.drawer.rs_refresh_empty"));
    }
  } catch (e: any) {
    const detail = apiErrorText(e);
    window.$message?.error(detail || t("apps.drawer.rs_refresh_failed"));
  } finally {
    rs_refreshing.value = false;
  }
}

function toggleFix(id: string, on: boolean) {
  const list = new Set<string>(profile.fixes ?? []);
  if (on) list.add(id);
  else list.delete(id);
  profile.fixes = Array.from(list);
}

function fixChecked(id: string) {
  return (profile.fixes ?? []).includes(id);
}

// —— 规则包 ——
function packs(): any[] {
  if (!Array.isArray(profile.custom_rule_sets)) profile.custom_rule_sets = [];
  return profile.custom_rule_sets;
}

function addPack() {
  packs().push({
    name: t("apps.drawer.pack_default_name", { n: packs().length + 1 }),
    enabled: true,
    rules: [],
  });
}

function removePack(index: number) {
  packs().splice(index, 1);
  delete packUi[index];
}

function addRuleToPack(index: number) {
  packs()[index].rules.push({
    kind: "domain_suffix",
    value: "",
    target: null,
    no_resolve: false,
  });
}

function removeRule(index: number, ri: number) {
  packs()[index].rules.splice(ri, 1);
}

/// 包级出口是持久字段，直接读 pack.target
function packTarget(pack: any): string | null {
  return pack?.target ?? null;
}

/// 改包级出口只写包，不动已经单独设过的规则
function setPackTarget(index: number, v: string | null) {
  packs()[index].target = v ?? null;
}

/// 被单独设过出口的规则条数，用来提示它们不吃包级出口
function overriddenCount(index: number) {
  return (packs()[index]?.rules ?? []).filter((r: any) => !!r.target).length;
}

function applyPaste(index: number) {
  const st = packState(index);
  const pack = packs()[index];
  const parsed = parseRuleText(st.text);
  if (!parsed.rules.length && !parsed.unsupported) {
    window.$message?.warning(t("apps.drawer.msg_no_rules_parsed"));
    return;
  }
  pack.rules.push(...parsed.rules);
  // 多次粘贴时把未识别项累加，别把上一次的丢了
  st.unknown = { ...st.unknown, ...parsed.unknown };
  st.text = "";
  st.paste = false;
  const names = Object.keys(parsed.unknown);
  if (parsed.unsupported) {
    window.$message?.warning(
      t("apps.drawer.msg_unsupported", { n: parsed.unsupported }),
    );
  } else if (names.length) {
    window.$message?.warning(
      t("apps.drawer.msg_unknown_policies", { n: names.length }),
    );
  } else {
    window.$message?.success(
      t("apps.drawer.msg_rules_added", { n: parsed.rules.length }),
    );
  }
}

/// 用户为某个未识别策略名选好出口，整组规则一次改完
function resolveUnknown(index: number, name: string, v: string) {
  const st = packState(index);
  for (const r of packs()[index].rules) {
    if (!r.target && r.pending === name) {
      r.target = v;
      r.pending = undefined;
    }
  }
  delete st.unknown[name];
}

function pendingCount() {
  return packs().reduce(
    (n: number, p: any) =>
      n + (p.rules ?? []).filter((r: any) => !r.target).length,
    0,
  );
}

// —— 配置文件库 ——
function pickFile() {
  fileInput.value?.click();
}

async function readFile(file: File) {
  const text = await file.text();
  if (!text.trim()) {
    window.$message?.warning(
      t("apps.drawer.msg_empty_file", { name: file.name }),
    );
    return;
  }
  addImport(file.name, text, "upload");
}

async function onFilePick(e: Event) {
  const input = e.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  for (const f of files) await readFile(f);
  input.value = "";
}

async function onDrop(e: DragEvent) {
  dragging.value = false;
  const files = Array.from(e.dataTransfer?.files ?? []);
  for (const f of files) await readFile(f);
}

const ruleCount = computed(() => {
  if (!isProxy.value) return 0;
  return result.value?.total_rules ?? 0;
});
</script>

<template>
  <!-- inline：只出内容，外壳交给应用页的分区；否则就是一整个抽屉 -->
  <component
    :is="inline ? 'div' : NDrawer"
    :class="[
      { 'app-inline': inline, 'app-single-pane': inline && !isProxy },
      inline && only ? `app-only-${only}` : '',
    ]"
    v-bind="
      inline
        ? {}
        : { show: visible, width: 'min(720px, 100vw)', placement: 'right' }
    "
    @update:show="(v: boolean) => emit('update:show', v)"
  >
    <component
      :is="inline ? 'div' : NDrawerContent"
      class="app-drawer-content"
      :native-scrollbar="false"
      :closable="!inline"
    >
      <template v-if="!inline" #header>
        <n-flex align="center" :size="10">
          <strong>{{ catalog?.spec.name ?? kind }}</strong>
          <span class="app-help">{{
            result?.ready || plan?.ready
              ? t("apps.drawer.configured")
              : t("apps.drawer.unconfigured")
          }}</span>
        </n-flex>
      </template>

      <n-spin :show="loading">
        <div class="app-drawer" v-if="catalog">
          <!-- 运行态与页签属于抽屉自己的壳；应用页有独立的状态条和分区 -->
          <div v-if="!inline" class="runtime-card" :class="stateTone">
            <div class="runtime-main">
              <div class="runtime-state">
                <strong>{{ stateText }}</strong>
                <span class="runtime-meta">
                  <span
                    v-if="versionShort"
                    :title="status?.version ?? undefined"
                    >{{ versionShort }}</span
                  >
                  <span v-if="status?.listen">{{
                    t("apps.drawer.listening", { addr: status.listen })
                  }}</span>
                </span>
              </div>
              <n-flex :size="6">
                <n-button size="small" :loading="probing" @click="runProbe">{{
                  t("apps.drawer.probe")
                }}</n-button>
                <n-button size="small" @click="doLogs">{{
                  t("apps.drawer.logs")
                }}</n-button>
                <n-button
                  size="small"
                  :disabled="!status?.active"
                  @click="doStop"
                  >{{ t("apps.stop") }}</n-button
                >
              </n-flex>
            </div>

            <div v-if="steps.length" class="status-grid">
              <div
                v-for="(s, i) in steps"
                :key="i"
                class="status-item"
                :class="s.ok ? 'ok' : 'bad'"
              >
                <strong>{{ s.name }}</strong>
                <span>{{ s.detail }}</span>
              </div>
            </div>

            <div v-if="probes.length" class="status-grid">
              <div
                v-for="p in probes"
                :key="p.key"
                class="status-item"
                :class="p.ok ? 'ok' : 'bad'"
              >
                <strong>{{ catProbe(p.key, p.label) }}</strong>
                <span>{{ p.detail }}</span>
              </div>
            </div>

            <pre v-if="showLogs" class="log-box">{{ logsText }}</pre>
          </div>

          <!-- 分段控件：容器一层填充，选中段自身成胶囊；与全站按钮同一套形状 -->
          <nav
            v-if="!inline"
            class="seg"
            role="tablist"
            :aria-label="t('apps.drawer.aria_segments')"
            @keydown="onSegKey"
          >
            <button
              id="seg-basic"
              role="tab"
              class="seg__item"
              :aria-selected="tab === 'basic'"
              :tabindex="tab === 'basic' ? 0 : -1"
              @click="tab = 'basic'"
            >
              {{ t("apps.drawer.tab_basic") }}
            </button>
            <button
              v-if="isProxy && (catalog?.spec.scenes ?? []).length"
              id="seg-scene"
              role="tab"
              class="seg__item"
              :aria-selected="tab === 'scene'"
              :tabindex="tab === 'scene' ? 0 : -1"
              @click="tab = 'scene'"
            >
              {{ t("apps.drawer.tab_scene") }}
            </button>
            <button
              id="seg-advanced"
              role="tab"
              class="seg__item"
              :aria-selected="tab === 'advanced'"
              :tabindex="tab === 'advanced' ? 0 : -1"
              @click="tab = 'advanced'"
            >
              {{ t("apps.drawer.tab_advanced") }}
            </button>
          </nav>

          <section
            v-show="showPane('basic')"
            class="pane"
            role="tabpanel"
            aria-labelledby="seg-basic"
          >
            <header class="pane-head">
              <h2>
                {{
                  isProxy
                    ? t("apps.drawer.basic_title_proxy")
                    : kind === "tailscale"
                      ? t("apps.drawer.ts_title")
                      : t("apps.drawer.zt_title")
                }}
              </h2>
            </header>

            <template v-if="isProxy">
              <div
                v-if="caps.clashSubscription"
                class="seg seg--inline app-mode"
                role="group"
                :aria-label="t('apps.drawer.aria_source')"
              >
                <button
                  class="seg__item"
                  :aria-pressed="profile.sub_mode !== 'nodes'"
                  @click="profile.sub_mode = 'provider'"
                >
                  {{ t("apps.drawer.src_subscription") }}
                </button>
                <button
                  class="seg__item"
                  :aria-pressed="profile.sub_mode === 'nodes'"
                  @click="profile.sub_mode = 'nodes'"
                >
                  {{ t("apps.drawer.src_nodes") }}
                </button>
              </div>
              <n-input
                v-if="profile.sub_mode !== 'nodes'"
                v-model:value="profile.subscription.url"
                placeholder="https://…/subscribe?token=…"
                clearable
              />
              <n-input
                v-else
                v-model:value="profile.node_text"
                type="textarea"
                :autosize="{ minRows: 4, maxRows: 10 }"
                :placeholder="t('apps.drawer.nodes_placeholder')"
              />
              <n-flex
                v-if="caps.tun"
                align="center"
                justify="space-between"
                :size="16"
                class="app-row form-switch-row"
              >
                <div class="app-label">{{ t("apps.drawer.tun_label") }}</div>
                <n-switch v-model:value="profile.tun_enabled" />
              </n-flex>
            </template>

            <template v-else-if="isTailscale">
              <div class="ts-cols">
                <div class="ts-col">
                  <div>
                    <div class="app-label">{{ t("apps.drawer.auth_key") }}</div>
                    <n-input
                      v-model:value="profile.auth_key"
                      type="password"
                      show-password-on="click"
                      :placeholder="t('apps.drawer.auth_key_placeholder')"
                      clearable
                    />
                    <div class="app-help">
                      {{ t("apps.drawer.auth_key_note") }}
                    </div>
                  </div>
                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div class="app-label">
                      {{ t("apps.drawer.accept_routes") }}
                    </div>
                    <n-switch v-model:value="profile.accept_routes" />
                  </n-flex>

                  <div>
                    <div class="app-label">
                      {{ t("apps.drawer.subnet_label") }}
                    </div>
                    <n-input
                      v-model:value="profile.subnet_text"
                      type="textarea"
                      :autosize="{ minRows: 2, maxRows: 5 }"
                      :placeholder="t('apps.drawer.subnet_placeholder')"
                    />
                  </div>

                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row ts-ssh form-switch-row"
                  >
                    <div class="app-label">
                      {{ t("apps.drawer.ssh_login") }}
                    </div>
                    <n-switch v-model:value="profile.ssh" />
                  </n-flex>
                </div>

                <div class="ts-col">
                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.panel_access") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.panel_access_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.panel_access" />
                  </n-flex>

                  <div>
                    <div class="app-label">
                      {{ t("apps.drawer.exit_node") }}
                    </div>
                    <n-auto-complete
                      v-model:value="profile.exit_node"
                      :options="exitOptions"
                      :placeholder="t('apps.drawer.exit_node_placeholder')"
                      clearable
                      :input-props="{ autocomplete: 'off' }"
                    />
                    <div v-if="exitOptions.length === 0" class="app-help">
                      {{ t("apps.drawer.exit_node_none") }}
                    </div>
                  </div>

                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.advertise_exit_node") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.advertise_exit_node_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.advertise_exit_node" />
                  </n-flex>

                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.accept_dns") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.accept_dns_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.accept_dns" />
                  </n-flex>
                </div>
              </div>
            </template>

            <template v-else-if="isZerotier">
              <div class="ts-cols">
                <div class="ts-col">
                  <div>
                    <div class="app-label">
                      {{ t("apps.drawer.networks_label") }}
                    </div>
                    <n-input
                      v-model:value="profile.networks_text"
                      type="textarea"
                      :autosize="{ minRows: 3, maxRows: 7 }"
                      :placeholder="t('apps.drawer.networks_placeholder')"
                    />
                    <div class="app-help">
                      {{
                        t("apps.drawer.networks_count", {
                          n: ztNetworks.valid.length,
                        })
                      }}
                    </div>
                    <div
                      v-if="ztNetworks.invalid.length"
                      class="app-help zt-bad"
                    >
                      {{
                        t("apps.drawer.networks_invalid", {
                          ids: ztNetworks.invalid.join("、"),
                        })
                      }}
                    </div>
                  </div>
                  <div>
                    <div class="app-label">
                      {{ t("apps.drawer.port_label") }}
                    </div>
                    <n-input-number
                      v-model:value="profile.primary_port"
                      :min="1024"
                      :max="65535"
                      :step="1"
                      class="zt-port"
                    />
                    <div class="app-help">
                      {{ t("apps.drawer.port_note") }}
                    </div>
                  </div>
                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.allow_global") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.allow_global_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.allow_global" />
                  </n-flex>
                </div>

                <div class="ts-col">
                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.allow_default") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.allow_default_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.allow_default_route" />
                  </n-flex>

                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.allow_dns") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.allow_dns_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.allow_dns" />
                  </n-flex>

                  <n-flex
                    align="center"
                    justify="space-between"
                    :size="16"
                    class="app-row form-switch-row"
                  >
                    <div>
                      <div class="app-label">
                        {{ t("apps.drawer.zt_panel_access") }}
                      </div>
                      <div class="app-help">
                        {{ t("apps.drawer.zt_panel_access_note") }}
                      </div>
                    </div>
                    <n-switch v-model:value="profile.panel_access" />
                  </n-flex>
                </div>
              </div>
            </template>
          </section>

          <section
            v-if="isProxy && (catalog?.spec.scenes ?? []).length"
            v-show="showPane('scene')"
            class="pane"
            role="tabpanel"
            aria-labelledby="seg-scene"
          >
            <header class="pane-head">
              <h2>{{ t("apps.drawer.scene_title") }}</h2>
            </header>
            <n-grid
              cols="1 480:2"
              :x-gap="12"
              :y-gap="0"
              role="radiogroup"
              aria-labelledby="seg-scene"
            >
              <n-grid-item v-for="s in catalog?.spec.scenes ?? []" :key="s.id">
                <div
                  class="scene-card"
                  :class="{ active: profile.scene === s.id }"
                  role="radio"
                  :aria-checked="profile.scene === s.id"
                  tabindex="0"
                  @click="profile.scene = s.id"
                  @keydown.enter.prevent="profile.scene = s.id"
                  @keydown.space.prevent="profile.scene = s.id"
                >
                  <span class="scene-radio" aria-hidden="true"></span>
                  <span class="scene-copy">
                    <strong>{{ catScene(s.id, "name", s.name) }}</strong>
                    <span>{{ catScene(s.id, "desc", s.desc) }}</span>
                  </span>
                </div>
              </n-grid-item>
            </n-grid>
          </section>

          <section
            v-if="isProxy"
            v-show="showPane('advanced')"
            class="pane"
            role="tabpanel"
            aria-labelledby="seg-advanced"
          >
            <div v-if="isProxy" class="stack">
              <nav
                v-if="!inline"
                class="seg seg--sub"
                role="tablist"
                :aria-label="t('apps.drawer.aria_advanced')"
                @keydown="onSubKey"
              >
                <button
                  v-for="s in subs"
                  :id="`sub-${s.id}`"
                  :key="s.id"
                  role="tab"
                  class="seg__item"
                  :aria-selected="sub === s.id"
                  :tabindex="sub === s.id ? 0 : -1"
                  @click="sub = s.id"
                >
                  {{ s.label }}
                </button>
              </nav>

              <section
                v-show="showSub('rules')"
                class="pane-block pane-block--rules"
                role="tabpanel"
              >
                <div class="block-line">
                  <strong class="block-title">{{
                    t("apps.drawer.sub_rules")
                  }}</strong>
                  <span class="block-meta">
                    <n-flex align="center" :size="8" :wrap="false">
                      <span>{{
                        t("apps.drawer.rules_count", {
                          on: (profile.rule_sets ?? []).length,
                          total: (catalog?.rule_sets ?? []).length,
                        })
                      }}</span>
                      <n-button
                        v-if="
                          kind === 'sing-box' &&
                          (profile.rule_sets ?? []).length
                        "
                        size="tiny"
                        quaternary
                        :loading="rs_refreshing"
                        :title="t('apps.drawer.rs_refresh_hint')"
                        @click="refreshRuleSets"
                      >
                        {{ t("apps.drawer.rs_refresh") }}
                      </n-button>
                    </n-flex>
                  </span>
                </div>
                <p
                  v-if="rsCacheText"
                  class="rs-cache-line"
                  :title="rsCacheDetail"
                >
                  {{ rsCacheText }}
                </p>
                <div class="section-body">
                  <div class="rule-list">
                    <div
                      v-for="rs in catalog?.rule_sets ?? []"
                      :key="rs.id"
                      class="rule-item"
                      :class="{ 'is-on': ruleSetChecked(rs.id) }"
                      role="checkbox"
                      :aria-checked="ruleSetChecked(rs.id)"
                      tabindex="0"
                      @click="toggleRuleSet(rs.id, !ruleSetChecked(rs.id))"
                      @keydown.space.prevent="
                        toggleRuleSet(rs.id, !ruleSetChecked(rs.id))
                      "
                      @keydown.enter.prevent="
                        toggleRuleSet(rs.id, !ruleSetChecked(rs.id))
                      "
                    >
                      <span
                        class="rule-mark"
                        :class="{ 'is-on': ruleSetChecked(rs.id) }"
                        aria-hidden="true"
                        >{{ ruleSetChecked(rs.id) ? "✓" : "" }}</span
                      >
                      <span class="rule-main">
                        <strong class="rule-name">{{
                          catRuleSet(rs.id, "name", rs.name)
                        }}</strong>
                        <span class="rule-note">{{
                          catRuleSet(rs.id, "note", rs.note)
                        }}</span>
                      </span>
                      <span class="rule-side" @click.stop>
                        <template v-if="ruleSetChecked(rs.id)">
                          <n-tag
                            v-if="ruleSetTarget(rs.id) === null"
                            size="tiny"
                            round
                            >{{ t("apps.drawer.recommended") }}</n-tag
                          >
                          <n-select
                            size="small"
                            class="rule-side__select"
                            :value="ruleSetEffective(rs.id)"
                            :options="targets"
                            @update:value="
                              (v: string) => setRuleSetTarget(rs.id, v)
                            "
                          />
                        </template>
                        <span v-else class="rule-off">{{
                          t("apps.drawer.not_enabled")
                        }}</span>
                      </span>
                    </div>
                  </div>
                </div>
              </section>

              <div class="rules-side">
                <section
                  v-show="showSub('fixes')"
                  class="pane-block pane-block--fixes"
                  role="tabpanel"
                >
                  <div class="block-line">
                    <strong class="block-title">{{
                      t("apps.drawer.sub_fixes")
                    }}</strong>
                    <span class="block-meta">{{
                      t("apps.drawer.fixes_count", {
                        n: (profile.fixes ?? []).length,
                      })
                    }}</span>
                  </div>
                  <div class="section-body">
                    <div class="rule-list">
                      <div
                        v-for="f in catalog?.fixes ?? []"
                        :key="f.id"
                        class="rule-item rule-item--plain"
                        :class="{ 'is-on': fixChecked(f.id) }"
                        role="checkbox"
                        :aria-checked="fixChecked(f.id)"
                        tabindex="0"
                        @click="toggleFix(f.id, !fixChecked(f.id))"
                        @keydown.space.prevent="
                          toggleFix(f.id, !fixChecked(f.id))
                        "
                        @keydown.enter.prevent="
                          toggleFix(f.id, !fixChecked(f.id))
                        "
                      >
                        <span
                          class="rule-mark"
                          :class="{ 'is-on': fixChecked(f.id) }"
                          aria-hidden="true"
                          >{{ fixChecked(f.id) ? "✓" : "" }}</span
                        >
                        <span class="rule-main">
                          <strong class="rule-name">{{
                            catFix(f.id, "name", f.name)
                          }}</strong>
                          <span class="rule-note">{{
                            catFix(f.id, "symptom", f.symptom)
                          }}</span>
                        </span>
                      </div>
                    </div>
                  </div>
                </section>

                <section
                  v-show="showSub('packs')"
                  class="pane-block pane-block--packs"
                  role="tabpanel"
                >
                  <div class="block-line">
                    <strong class="block-title">{{
                      t("apps.drawer.sub_packs")
                    }}</strong>
                    <span class="block-meta">{{
                      t("apps.drawer.packs_count", {
                        n: (profile.custom_rule_sets ?? []).length,
                      })
                    }}</span>
                  </div>
                  <div class="section-body">
                    <div
                      v-for="(pack, pi) in profile.custom_rule_sets ?? []"
                      :key="pi"
                      class="pack-card"
                    >
                      <div class="pack-head">
                        <n-input
                          v-model:value="pack.name"
                          size="small"
                          :placeholder="t('apps.drawer.pack_name_placeholder')"
                          class="pack-name"
                        />
                        <n-switch v-model:value="pack.enabled" size="small" />
                        <n-button
                          size="tiny"
                          quaternary
                          @click="removePack(Number(pi))"
                          >{{ t("apps.drawer.delete") }}</n-button
                        >
                      </div>

                      <div class="pack-target">
                        <span class="row-hint">{{
                          t("apps.drawer.pack_default_target")
                        }}</span>
                        <n-select
                          size="small"
                          class="row-select"
                          :value="packTarget(pack)"
                          :options="targets"
                          clearable
                          :placeholder="t('apps.drawer.target_auto')"
                          @update:value="
                            (v: string | null) => setPackTarget(Number(pi), v)
                          "
                        />
                        <span class="row-hint">
                          {{ t("apps.drawer.pack_default_hint")
                          }}<template v-if="overriddenCount(Number(pi))">{{
                            t("apps.drawer.pack_default_overridden", {
                              n: overriddenCount(Number(pi)),
                            })
                          }}</template>
                        </span>
                      </div>

                      <div
                        v-for="(count, name) in packState(Number(pi)).unknown"
                        :key="name"
                        class="unknown-row"
                      >
                        <div class="unknown-text">
                          <span>{{ t("apps.drawer.unknown_strategy") }}</span>
                          <code>{{ name }}</code>
                          <span>{{
                            t("apps.drawer.unknown_count", { n: count })
                          }}</span>
                        </div>
                        <n-select
                          size="small"
                          class="row-select"
                          :options="targets"
                          :placeholder="t('apps.drawer.pick_target')"
                          @update:value="
                            (v: string) =>
                              resolveUnknown(Number(pi), String(name), v)
                          "
                        />
                      </div>

                      <div
                        v-for="(r, ri) in pack.rules"
                        :key="ri"
                        class="rule-row"
                      >
                        <n-select
                          size="small"
                          class="rule-kind"
                          v-model:value="r.kind"
                          :options="kindOptions"
                        />
                        <n-input
                          v-model:value="r.value"
                          size="small"
                          placeholder="example.com"
                        />
                        <n-select
                          size="small"
                          class="rule-target"
                          v-model:value="r.target"
                          :options="targets"
                          clearable
                          :placeholder="t('apps.drawer.follow_pack')"
                        />
                        <n-button
                          size="tiny"
                          quaternary
                          @click="removeRule(Number(pi), Number(ri))"
                          >{{ t("apps.drawer.remove_rule") }}</n-button
                        >
                      </div>

                      <div class="pack-actions">
                        <n-button
                          size="small"
                          dashed
                          @click="addRuleToPack(Number(pi))"
                          >{{ t("apps.drawer.add_rule") }}</n-button
                        >
                        <n-button
                          size="small"
                          dashed
                          @click="
                            packState(Number(pi)).paste = !packState(Number(pi))
                              .paste
                          "
                        >
                          {{ t("apps.drawer.paste_many") }}
                        </n-button>
                      </div>

                      <div
                        v-if="packState(Number(pi)).paste"
                        class="pack-paste"
                      >
                        <n-input
                          v-model:value="packState(Number(pi)).text"
                          type="textarea"
                          :autosize="{ minRows: 5, maxRows: 12 }"
                          :placeholder="
                            t('apps.drawer.paste_rules_placeholder')
                          "
                        />
                        <n-flex justify="end" :size="8">
                          <n-button
                            size="small"
                            text
                            @click="packState(Number(pi)).paste = false"
                          >
                            {{ t("apps.drawer.cancel") }}
                          </n-button>
                          <n-button
                            size="small"
                            type="primary"
                            @click="applyPaste(Number(pi))"
                          >
                            {{ t("apps.drawer.parse_add") }}
                          </n-button>
                        </n-flex>
                      </div>
                    </div>

                    <n-button size="small" dashed block @click="addPack">{{
                      t("apps.drawer.new_pack")
                    }}</n-button>
                    <p v-if="pendingCount()" class="row-warn">
                      {{ t("apps.drawer.pending_warn", { n: pendingCount() }) }}
                    </p>
                  </div>
                </section>
              </div>

              <section
                v-show="showSub('config')"
                class="pane-block pane-block--config"
                role="tabpanel"
              >
                <div class="block-line">
                  <p class="pane-desc">
                    {{ t("apps.drawer.config_desc") }}
                  </p>
                  <span class="block-meta">
                    {{
                      t("apps.drawer.config_count", { n: importList().length })
                    }}<template v-if="activeImport">{{
                      t("apps.drawer.config_current", {
                        name: activeImport.source_name,
                      })
                    }}</template>
                  </span>
                </div>

                <div class="cfg-save">
                  <template v-if="saveOpen">
                    <n-input
                      v-model:value="saveName"
                      size="small"
                      class="cfg-save-name"
                      :placeholder="t('apps.drawer.config_name_placeholder')"
                      @keyup.enter="saveRunning"
                    />
                    <n-button size="small" text @click="saveOpen = false">{{
                      t("apps.drawer.cancel")
                    }}</n-button>
                    <n-button
                      size="small"
                      type="primary"
                      :loading="busy"
                      @click="saveRunning"
                      >{{ t("apps.drawer.save") }}</n-button
                    >
                  </template>
                  <template v-else>
                    <n-button
                      size="small"
                      secondary
                      :loading="busy"
                      @click="openSave"
                    >
                      {{ t("apps.drawer.save_running") }}
                    </n-button>
                    <span class="app-help">{{
                      t("apps.drawer.save_running_note")
                    }}</span>
                  </template>
                </div>

                <div v-if="importList().length" class="cfg-list">
                  <div
                    v-for="c in importList()"
                    :key="c.id"
                    class="cfg-card"
                    :class="{ 'is-active': c.id === profile.active_import }"
                  >
                    <div class="cfg-main">
                      <div class="cfg-head">
                        <n-input
                          v-if="editingId === c.id"
                          v-model:value="c.source_name"
                          size="tiny"
                          class="cfg-name-input"
                          @keyup.enter="commitRename"
                          @blur="commitRename"
                        />
                        <strong v-else>{{
                          c.source_name || t("apps.drawer.unnamed_config")
                        }}</strong>
                        <span
                          v-if="c.id === profile.active_import"
                          class="cfg-badge"
                          >{{ t("apps.drawer.current") }}</span
                        >
                      </div>
                      <span class="cfg-meta">
                        {{
                          t("apps.drawer.lines", { n: importLineCount(c.raw) })
                        }}
                        · {{ importSize(c.raw) }} ·
                        {{ importDate(c.imported_at) }}
                        <template v-if="c.overwrite_count">{{
                          t("apps.drawer.overwritten", { n: c.overwrite_count })
                        }}</template>
                        <template v-else-if="c.source === 'runtime'">{{
                          t("apps.drawer.runtime_export")
                        }}</template>
                      </span>
                    </div>
                    <div class="cfg-actions">
                      <n-button
                        size="tiny"
                        text
                        :disabled="c.id === profile.active_import || enabling"
                        :loading="switching === c.id"
                        @click.stop="switchTo(c)"
                      >
                        {{ t("apps.drawer.switch_to") }}
                      </n-button>
                      <n-button
                        size="tiny"
                        text
                        @click.stop="downloadImport(c)"
                        >{{ t("apps.drawer.download") }}</n-button
                      >
                      <n-button size="tiny" text @click.stop="openOrigin(c)">{{
                        t("apps.drawer.origin")
                      }}</n-button>
                      <n-button
                        size="tiny"
                        text
                        @click.stop="editingId = c.id"
                        >{{ t("apps.drawer.rename") }}</n-button
                      >
                      <n-popconfirm @positive-click="removeImport(c.id)">
                        <template #trigger>
                          <n-button
                            size="tiny"
                            text
                            :disabled="c.id === profile.active_import"
                            @click.stop
                          >
                            {{ t("apps.drawer.delete") }}
                          </n-button>
                        </template>
                        {{
                          t("apps.drawer.delete_confirm", {
                            name:
                              c.source_name || t("apps.drawer.unnamed_config"),
                          })
                        }}
                      </n-popconfirm>
                    </div>
                  </div>
                </div>
                <p v-else class="app-help">{{ t("apps.drawer.no_config") }}</p>

                <div class="cfg-import">
                  <div class="cfg-subhead">
                    {{ t("apps.drawer.import_section") }}
                  </div>
                  <div
                    class="drop-zone"
                    :class="{ 'is-drag': dragging }"
                    @dragover.prevent="dragging = true"
                    @dragleave="dragging = false"
                    @drop.prevent="onDrop"
                    @click="pickFile"
                  >
                    <strong>{{ t("apps.drawer.drop_title") }}</strong>
                    <span class="app-help">{{
                      t("apps.drawer.drop_note")
                    }}</span>
                  </div>
                  <input
                    ref="fileInput"
                    type="file"
                    multiple
                    accept=".yaml,.yml,.conf,.txt,.json"
                    class="hidden-input"
                    @change="onFilePick"
                  />
                  <n-button size="small" text @click="pasteOpen = !pasteOpen">
                    {{
                      pasteOpen
                        ? t("apps.drawer.collapse_paste")
                        : t("apps.drawer.paste_content")
                    }}
                  </n-button>
                  <template v-if="pasteOpen">
                    <n-input
                      v-model:value="pasteText"
                      type="textarea"
                      :autosize="{ minRows: 5, maxRows: 12 }"
                      :placeholder="t('apps.drawer.paste_config_placeholder')"
                    />
                    <n-flex justify="end">
                      <n-button
                        size="small"
                        :disabled="!pasteText.trim()"
                        @click="addPasted"
                      >
                        {{ t("apps.drawer.add_to_list") }}
                      </n-button>
                    </n-flex>
                  </template>
                </div>
              </section>
            </div>
          </section>

          <div v-if="result" class="result-block">
            <n-flex align="center" :size="8" class="result-head">
              <strong>{{ t("apps.drawer.compiled") }}</strong>
              <n-tag size="small">{{
                t("apps.drawer.result_rules", { n: result.total_rules })
              }}</n-tag>
              <n-tag size="small" v-if="result.proxy_count">{{
                t("apps.drawer.result_exits", { n: result.proxy_count })
              }}</n-tag>
            </n-flex>
            <n-flex :size="6" class="layer-list">
              <n-tag
                v-for="l in result.layers"
                :key="l.name"
                size="small"
                round
              >
                {{ l.name }} · {{ l.count }}
              </n-tag>
            </n-flex>
            <n-alert
              v-for="(w, i) in result.warnings"
              :key="i"
              type="warning"
              :show-icon="true"
              class="result-alert"
            >
              {{ w }}
            </n-alert>
            <div v-if="result.overrides?.length" class="override-list">
              <div class="app-label">{{ t("apps.drawer.overrides") }}</div>
              <div
                v-for="(o, i) in result.overrides"
                :key="i"
                class="override-row"
              >
                <code>{{ o.field }}</code>
                <n-tag size="tiny">{{ o.action }}</n-tag>
                <span>{{ o.reason }}</span>
              </div>
            </div>
            <div v-if="result.config_path" class="app-help">
              {{ t("apps.drawer.written_to", { path: result.config_path }) }}
            </div>
          </div>

          <div v-if="plan" class="result-block">
            <div class="result-head">
              <strong>{{ t("apps.drawer.commands") }}</strong>
            </div>
            <div v-for="(c, i) in plan.commands" :key="i" class="cmd-row">
              <code>{{ c.program }} {{ c.args.join(" ") }}</code>
              <span class="app-help">{{ c.note }}</span>
            </div>
            <n-alert
              v-for="(w, i) in plan.warnings"
              :key="i"
              type="warning"
              :show-icon="true"
              class="result-alert"
            >
              {{ w }}
            </n-alert>
          </div>
        </div>
      </n-spin>

      <!-- 内嵌时没有 footer 插槽，操作条直接跟在内容后面 -->
      <n-flex
        v-if="inline"
        justify="flex-end"
        align="center"
        class="drawer-foot drawer-foot--inline"
      >
        <n-flex v-if="sub !== 'config'" :size="12">
          <n-button size="small" :loading="busy" @click="runPreview">{{
            t("apps.drawer.preview")
          }}</n-button>
          <n-button size="small" :loading="busy" @click="runSave">{{
            t("apps.drawer.save_only")
          }}</n-button>
          <n-button
            size="small"
            type="primary"
            :loading="enabling"
            @click="runEnable"
          >
            {{ t("apps.drawer.save_apply") }}
          </n-button>
        </n-flex>
      </n-flex>

      <template v-if="!inline" #footer>
        <n-flex justify="space-between" align="center" class="drawer-foot">
          <span class="foot-hint">
            {{
              sub === "config"
                ? t("apps.drawer.foot_config_saved")
                : impactSummary
            }}
          </span>
          <n-flex v-if="sub !== 'config'" :size="12">
            <n-button :loading="busy" @click="runPreview">{{
              t("apps.drawer.preview")
            }}</n-button>
            <n-button :loading="busy" @click="runSave">{{
              t("apps.drawer.save_only")
            }}</n-button>
            <n-button type="primary" :loading="enabling" @click="runEnable">
              {{ t("apps.drawer.save_apply") }}
            </n-button>
          </n-flex>
        </n-flex>
      </template>
    </component>
  </component>

  <n-modal
    v-model:show="originOpen"
    preset="card"
    :title="t('apps.drawer.origin_title', { name: originName })"
    class="origin-modal"
    style="width: min(720px, 92vw)"
  >
    <div class="origin-body">
      <p class="app-help">
        {{ t("apps.drawer.origin_note") }}
      </p>
      <n-input
        :value="originText"
        type="textarea"
        readonly
        :autosize="{ minRows: 12, maxRows: 22 }"
        :loading="originLoading"
        :placeholder="t('apps.drawer.loading')"
      />
    </div>
    <template #footer>
      <n-flex justify="end" :size="8">
        <n-button size="small" @click="originOpen = false">{{
          t("apps.drawer.close")
        }}</n-button>
        <n-button
          size="small"
          :disabled="!originText.trim()"
          @click="downloadOrigin"
        >
          {{ t("apps.drawer.download_origin") }}
        </n-button>
      </n-flex>
    </template>
  </n-modal>
</template>

<style scoped>
.zt-bad {
  color: var(--hig-err);
}
/* 与 Sluice 同一套做法：页面 surface-low，卡片升到 surface-lowest；
   层高只靠色阶，不画描边、不加外发光；主色只出现在「选中」和「主行动」两处。
   间距只用 8 / 12 / 16 / 24 四档，圆角只用 12（小件）与 16（区块）。 */
.app-drawer {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
/* 抽屉本身就是「页面表面」：亮暗都取 surface，卡片才往上抬一档。
   否则暗色下抽屉被抬成 container，卡片反而比底更暗，层高就反了。 */
.app-drawer-content {
  background: var(--m3-surface);
}
/* 内嵌到应用页时，页面背景才是底；再铺一层 surface 会把卡片与空白区连成一张大白纸 */
.app-inline .app-drawer-content {
  background: transparent;
}
/* 动作条是内容之后的一层，不是卡片的一部分：必须和最后一张卡留出同组间距，
   否则右栏卡片底边会直接贴住按钮。 */
.app-inline .drawer-foot--inline {
  margin-top: 16px;
}

/* 状态块：整块一个色调，状态字不染彩色 */
.runtime-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 16px;
  border-radius: 16px;
  background: var(--m3-surface-container);
  transition: background-color 0.22s cubic-bezier(0.2, 0, 0, 1);
}
.runtime-card.is-live {
  background: color-mix(in srgb, var(--m3-success) 9%, var(--m3-card-bg));
}
.runtime-card.is-off {
  background: color-mix(in srgb, var(--m3-error) 7%, var(--m3-card-bg));
}
.runtime-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px;
}
.runtime-state {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.runtime-state strong {
  font-size: 19px;
  line-height: 26px;
  font-weight: 500;
  letter-spacing: -0.2px;
  color: var(--m3-on-surface);
}
.runtime-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}
.status-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
  gap: 8px;
}
.status-item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 12px;
  border-radius: 12px;
  background: color-mix(in srgb, var(--m3-card-bg) 70%, transparent);
}
.status-item strong {
  font-size: 13px;
  line-height: 18px;
  font-weight: 500;
}
.status-item span {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}
.status-item.bad {
  background: color-mix(in srgb, var(--m3-error) 12%, var(--m3-card-bg));
}
.log-box {
  margin: 0;
  max-height: 220px;
  overflow: auto;
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--m3-surface-high);
  color: var(--m3-on-surface);
  font-family: var(--m3-font-mono, ui-monospace, monospace);
  font-size: 11.5px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
}

/* ---- 分段控件：容器一层填充，选中段自身成胶囊；与全站按钮同一套形状 ---- */
.seg {
  display: flex;
  gap: 2px;
  height: 40px;
  padding: 2px;
  border-radius: 999px;
  background: var(--m3-surface-container);
  overflow-x: auto;
  scrollbar-width: none;
}
.seg::-webkit-scrollbar {
  display: none;
}
.seg__item {
  flex: 1 0 auto;
  min-width: 84px;
  height: 36px;
  padding: 0 16px;
  border: 0;
  border-radius: 999px;
  background: transparent;
  color: var(--m3-on-surface-variant);
  font: inherit;
  font-size: 13.5px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background-color 0.22s cubic-bezier(0.2, 0, 0, 1),
    color 0.22s cubic-bezier(0.2, 0, 0, 1);
}
.seg__item:hover {
  background: color-mix(in srgb, var(--m3-on-surface) 6%, transparent);
}
.seg__item[aria-selected="true"],
.seg__item[aria-pressed="true"] {
  background: var(--m3-primary-container);
  color: var(--m3-on-primary-container);
}
.seg__item:focus-visible {
  outline: 2px solid var(--m3-primary);
  outline-offset: 2px;
}
/* 行内小分段：与主分段同族，只矮一档 */
.seg--inline {
  width: max-content;
  max-width: 100%;
  height: 36px;
}
.seg--inline .seg__item {
  min-width: 0;
  height: 32px;
  font-size: 13px;
}
/* 二级标签：等宽四段，间距统一 4px；不再按文字长短各自撑宽，
   否则选中块一宽一窄，看着像没对齐 */
.seg--sub {
  height: 32px;
  gap: 4px;
  padding: 0;
  background: none;
  border-radius: 0;
  margin-bottom: 8px;
}
.seg--sub .seg__item {
  flex: 1 1 0;
  min-width: 0;
  height: 32px;
  padding: 0 8px;
  border-radius: 999px;
  background: var(--m3-surface-container);
  font-size: 12.5px;
  text-align: center;
}
.seg--sub .seg__item[aria-selected="true"] {
  background: var(--m3-primary-container);
  color: var(--m3-on-primary-container);
}

/* ---- 分页：抬头一行字重、一行说明，再进内容 ---- */
.pane {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
/* 高级页里「规则集 / 修复建议」是两块独立内容，必须留出组间距 */
.stack {
  display: flex;
  flex-direction: column;
  gap: 18px;
}

/* 设置页：基础 / 场景两块各自成半宽卡，宽屏不再是一张被拉满的长卡。 */
.app-inline.app-only-settings .app-drawer {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
  align-items: start;
}
.app-inline.app-only-settings .pane {
  padding: 20px 22px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--m3-card-bg);
  align-self: start;
  height: auto;
}
/* 只有一个设置分区（Tailscale）时不再留半屏空白：卡片拉满内容宽，
   卡内表单分两列，左右列与页头、动作条同一条左右沿。 */
.app-inline.app-single-pane .app-drawer {
  grid-template-columns: minmax(0, 1fr);
}
.ts-cols {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 24px;
  align-items: start;
}
.ts-col {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}
/* 端口只占一行宽度上限，拉满 720px 会看起来像一个可填长文本的框。 */
.zt-port {
  width: 180px;
  max-width: 100%;
}
@media (max-width: 1100px) {
  .ts-cols {
    grid-template-columns: minmax(0, 1fr);
  }
  .ts-col {
    display: contents;
  }
  .ts-ssh {
    order: 7;
  }
}
/* 规则页：左半「规则集」单列到底，右半修复建议与规则包依次紧排。
   右栏必须自己成栈，不能把规则包压到与左栏同高，否则中间会空出一大段。 */
.app-only-rules .stack {
  display: grid;
  grid-template-columns: minmax(0, 1.18fr) minmax(0, 0.82fr);
  gap: 16px;
  align-items: start;
}
.app-only-rules .stack > .pane-block--rules {
  grid-column: 1;
  grid-row: 1;
}
.app-only-rules .stack > .rules-side {
  grid-column: 2;
  grid-row: 1;
  display: flex;
  flex-direction: column;
  gap: 16px;
  align-items: stretch;
  min-width: 0;
}
/* 右栏包在 rules-side 里，拿不到 .stack > .pane-block 的白卡规则；
   不补这一条，左栏是白卡、右栏是灰底裸块，同页两种容器。 */
.app-only-rules .rules-side > .pane-block {
  padding: 16px;
  border: 1px solid var(--hig-separator);
  background: var(--m3-card-bg);
}
@media (max-width: 1100px) {
  .app-inline.app-only-settings .app-drawer {
    grid-template-columns: minmax(0, 1fr);
  }
  .app-only-rules .stack {
    display: flex;
    flex-direction: column;
    align-items: stretch;
  }
  .app-only-rules .stack > .pane-block--rules,
  .app-only-rules .stack > .rules-side {
    grid-column: auto;
    grid-row: auto;
  }
}
.pane-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}
.pane-head h2 {
  margin: 0;
  font-size: 16px;
  line-height: 24px;
  font-weight: 500;
  letter-spacing: 0.1px;
  color: var(--m3-on-surface);
}
.pane-meta {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
  text-align: right;
  max-width: 60%;
}
.pane-desc {
  margin: -4px 0 0;
  color: var(--m3-on-surface-variant);
  font-size: 12.5px;
  line-height: 19px;
}
.pane-block {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px;
  border-radius: var(--hig-r-card);
  background: var(--m3-surface-container);
}
/* 去壳之后规则页只剩分组底板：底板自己抬到卡片色并补细边，
   靠「组」分层，而不是再套一层整页白卡。 */
.stack > .pane-block {
  padding: 16px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--m3-card-bg);
}
.pane-block--flat {
  padding: 16px;
  border-radius: var(--hig-r-card);
  background: var(--m3-card-bg);
}
.block-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  margin-top: 2px;
}
/* 抬头已被二级标签接管，这里只剩「一句说明 + 右侧计数」 */
.block-line {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  margin-top: 2px;
}
.block-line .pane-desc {
  margin: 0;
}
.block-title {
  font-size: 13.5px;
  line-height: 20px;
  font-weight: 600;
  color: var(--m3-on-surface);
}
.block-line .block-meta {
  flex: none;
  white-space: nowrap;
}
.rs-cache-line {
  margin: 4px 0 0;
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}
.block-head h3 {
  margin: 0;
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  letter-spacing: 0.2px;
  color: var(--m3-on-surface);
}
.block-meta {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}

/* ---- 文本档位：只有三档，避免字号越加越多 ---- */
.app-hint {
  margin: 0 0 12px;
  color: var(--m3-on-surface-variant);
  font-size: 13px;
  line-height: 20px;
}
.app-help {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 18px;
}
.app-label {
  margin-bottom: 6px;
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
  font-weight: 500;
  letter-spacing: 0.2px;
}
.app-row {
  gap: 16px;
}
.app-row > :first-child {
  flex: 1 1 auto;
  min-width: 0;
}
.app-mode {
  margin-bottom: 12px;
}

/* ---- 场景选项：一层里的单选控件，不再是小卡片 ---- */
.scene-card {
  display: grid;
  grid-template-columns: 16px minmax(0, 1fr);
  align-items: start;
  gap: 10px;
  padding: 10px 6px;
  border-radius: 0;
  border: 0;
  border-bottom: 1px solid var(--hig-separator);
  background: transparent;
  cursor: pointer;
  transition: background-color 0.18s cubic-bezier(0.2, 0, 0, 1);
}
.scene-card:hover {
  background: color-mix(in srgb, var(--m3-primary) 6%, transparent);
}
.scene-card:focus-visible {
  outline: 2px solid var(--m3-primary);
  outline-offset: 2px;
}
.scene-card.active {
  background: transparent;
}
.scene-radio {
  width: 16px;
  height: 16px;
  margin-top: 2px;
  border: 1.5px solid var(--hig-text3);
  border-radius: 999px;
  box-sizing: border-box;
}
.scene-card.active .scene-radio {
  border-color: var(--m3-primary);
  background: var(--m3-primary);
  box-shadow: inset 0 0 0 3px var(--m3-secondary-container);
}
.scene-copy {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.scene-card strong {
  font-size: 13.5px;
  line-height: 20px;
  font-weight: 500;
  color: var(--m3-on-surface);
}
.scene-card.active strong {
  color: var(--m3-on-secondary-container);
  font-weight: 600;
}
.scene-copy > span {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 18px;
}
.scene-card.active .scene-copy > span {
  color: color-mix(in srgb, var(--m3-on-secondary-container) 80%, transparent);
}

/* 规则与修复：不再一层卡套一层卡，直接在同一块里排成分隔行。
   选中与否只改行底色和左侧标记，行高保持稳定，选项不会再高低不齐。 */
.rule-list {
  display: flex;
  flex-direction: column;
  margin: 0 -4px;
}
.rule-item {
  display: grid;
  grid-template-columns: 20px minmax(0, 1fr) minmax(150px, 196px);
  align-items: center;
  gap: 12px;
  padding: 10px 8px 10px 4px;
  border-top: 0.5px solid var(--hig-separator);
  cursor: pointer;
  transition: background-color 0.18s ease;
}
.rule-item:first-child {
  border-top: 0;
}
.rule-item:hover {
  background: color-mix(in srgb, var(--m3-on-surface) 4%, transparent);
}
.rule-item.is-on {
  background: color-mix(in srgb, var(--m3-primary) 7%, transparent);
}
.rule-item:focus-visible {
  outline: 2px solid var(--m3-primary);
  outline-offset: -2px;
}
.rule-item--plain {
  grid-template-columns: 20px minmax(0, 1fr);
}
.rule-mark {
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  border: 1.5px solid var(--m3-outline);
  color: transparent;
  font-size: 10.5px;
  line-height: 1;
  transition:
    background-color 0.18s ease,
    border-color 0.18s ease,
    color 0.18s ease;
}
.rule-item.is-on .rule-mark {
  background: var(--m3-primary);
  border-color: var(--m3-primary);
  color: var(--m3-on-primary);
}
.rule-main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.rule-name {
  font-size: 13.5px;
  line-height: 20px;
  font-weight: 500;
  color: var(--m3-on-surface);
}
.rule-item.is-on .rule-name {
  font-weight: 600;
}
.rule-note {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 18px;
}
.rule-side {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
  min-width: 0;
}
.rule-side__select {
  width: 146px;
  flex: none;
}
.rule-off {
  padding: 2px 9px;
  border: 1px solid var(--hig-separator);
  border-radius: 999px;
  background: var(--hig-subtle);
  color: var(--m3-on-surface-variant);
  font-size: 11px;
  line-height: 16px;
  opacity: 0.82;
  white-space: nowrap;
}
.section-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

/* ---- 导入：虚线只作提示，仍是发丝级 ---- */
.drop-zone {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 20px;
  border-radius: 12px;
  border: 1px dashed
    color-mix(in srgb, var(--m3-outline-variant) 70%, transparent);
  background: var(--m3-card-bg);
  cursor: pointer;
  text-align: center;
  transition: background-color 0.22s cubic-bezier(0.2, 0, 0, 1);
}
.drop-zone:hover,
.drop-zone.is-drag {
  background: var(--m3-surface-container);
}
.hidden-input {
  display: none;
}
.import-chip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 12px;
  background: var(--m3-card-bg);
}
.import-chip strong {
  font-size: 13.5px;
  line-height: 20px;
  font-weight: 500;
}

/* 配置文件库：一份一行，当前那份换填充，其余保持中性 */
/* 配置页：说明单独占一行，份数与当前项另起一行，避免挤进句子里 */
.pane-block--config .block-line {
  flex-wrap: wrap;
  row-gap: 2px;
}
.pane-block--config .block-line .pane-desc {
  flex: 1 1 100%;
}
.cfg-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.cfg-card {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--m3-card-bg);
  transition: background-color 0.2s cubic-bezier(0.2, 0, 0, 1);
}
.cfg-card:hover {
  background: var(--m3-surface-lowest);
}
.cfg-card.is-active {
  background: var(--m3-secondary-container);
}
.cfg-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.cfg-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.cfg-head strong {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 13.5px;
  line-height: 20px;
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cfg-badge {
  flex: none;
  padding: 1px 8px;
  border-radius: 999px;
  background: var(--m3-surface-lowest);
  color: var(--m3-on-secondary-container);
  font-size: 11.5px;
  line-height: 18px;
}
.cfg-meta {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}
.cfg-actions {
  flex: none;
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 12px;
}
.cfg-actions :deep(.n-button) {
  /* padding:0 + tiny 文本按钮只剩 11px 高、22px 宽，文字被 overflow 裁掉（如「切换」需 27px） */
  padding: 0 6px;
  min-height: 24px;
  border-radius: var(--hig-r-6);
  font-size: 12px;
}
.cfg-name-input {
  max-width: 220px;
}
/* 配置页：保存一排、列表一列、导入一块，三块之间统一 12px */
.pane-block--config {
  gap: 12px;
}
.cfg-save {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 28px;
}
.cfg-save-name {
  flex: 1;
  max-width: 320px;
}
.cfg-import {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--m3-outline-variant);
}
.cfg-subhead {
  color: var(--m3-on-surface);
  font-size: 12.5px;
  line-height: 18px;
  font-weight: 600;
}
.cfg-add {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 2px;
}

/* ---- 规则包 ---- */
.pack-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border-radius: 12px;
  background: var(--m3-card-bg);
}
.pack-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.pack-name {
  flex: 1;
}
.pack-target {
  display: flex;
  align-items: center;
  gap: 8px;
}
.rule-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.rule-kind {
  width: 104px;
  flex: none;
}
.rule-target {
  width: 96px;
  flex: none;
}
.pack-actions {
  display: flex;
  gap: 12px;
}
.pack-paste {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.unknown-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 10px;
  border-radius: 10px;
  background: var(--m3-surface-container);
}
.unknown-text {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  min-width: 0;
}
.unknown-text code {
  padding: 1px 4px;
  border-radius: 4px;
  background: var(--m3-surface-low);
  font-family: var(--m3-font-mono, ui-monospace, monospace);
  font-size: 11px;
}
.row-select {
  width: 124px;
  flex: none;
}
.row-hint {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 18px;
}
.row-warn {
  margin: 4px 0 0;
  color: var(--m3-error);
  font-size: 12px;
  line-height: 18px;
}

/* ---- 结果 ---- */
.result-block {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 16px;
  border-radius: 16px;
  background: var(--m3-surface-container);
}
.result-head {
  align-items: center;
}
.layer-list {
  flex-wrap: wrap;
}
.result-alert {
  border-radius: 12px;
}
.override-row {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 4px 0;
  font-size: 12px;
}
.override-row span {
  color: var(--m3-on-surface-variant);
  line-height: 1.6;
}
.cmd-row {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px 0;
}
.cmd-row code {
  font-family: var(--m3-font-mono, ui-monospace, monospace);
  font-size: 12px;
  word-break: break-all;
}
.foot-hint {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  line-height: 16px;
}

/* 宽屏把「名称 / 说明」拆成两列，行不再被整页宽度拉成一条空表。
   900 以下仍用上下两行，避免说明被压成省略号。 */
@media (min-width: 900px) {
  .rule-item {
    grid-template-columns: 20px minmax(140px, 190px) minmax(0, 1fr) minmax(
        146px,
        150px
      );
    column-gap: 14px;
    min-height: 60px;
    padding: 12px 6px 12px 4px;
  }
  .rule-item--plain {
    grid-template-columns: 20px minmax(140px, 190px) minmax(0, 1fr);
  }
  .rule-main {
    display: grid;
    grid-column: 2 / 4;
    grid-template-columns: minmax(120px, 190px) minmax(0, 1fr);
    align-items: baseline;
    column-gap: 14px;
  }
  .rule-side {
    grid-column: 4;
  }
  .rule-name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rule-note {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    white-space: normal;
  }
}

/* ---- 窄屏：场景卡单列；规则 / 修复行改成两段，选中项出口控件落到说明下面 ---- */
@media (max-width: 560px) {
  .rule-item {
    grid-template-columns: 20px minmax(0, 1fr) auto;
    align-items: start;
    gap: 10px;
    padding: 12px 6px 12px 4px;
  }
  /* 未启用时状态胶囊跟标题同一行，别让“未启用”单独再占一行；
     选中后需要出口下拉，才落回说明下面。 */
  .rule-item:not(.is-on) .rule-side {
    grid-column: 3;
    grid-row: 1;
    align-self: start;
    justify-content: flex-end;
    margin-top: 0;
  }
  .rule-item.is-on .rule-side {
    grid-column: 2 / -1;
    grid-row: 2;
  }
  .rule-side__select {
    width: min(220px, 72%);
    min-width: 150px;
  }
  /* 未选中时仍保留可点的状态标记，靠空勾和“未启用”胶囊看懂 */
  .rule-off {
    display: inline-flex;
  }
  .row-select {
    width: 132px;
  }
  .rule-kind {
    width: 88px;
  }
  .rule-target {
    width: 82px;
  }
  .app-mode {
    width: 100%;
  }
  /* 只有“说明 + 计数”并存时才需要上下两段；
     规则集/修复/规则包现在只剩标题与计数，放回同一行，别把计数做成第二行注释。 */
  .block-line:has(.pane-desc) {
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
  }
  .block-line:not(:has(.pane-desc)) {
    flex-direction: row;
    align-items: baseline;
    gap: 8px;
  }
  .block-line .block-meta {
    white-space: normal;
  }
  /* 配置卡在窄屏把「名称 / 说明」被右侧五个文字按钮挤成一截「m…」；
     改成上下两段，名称拿整行，动作另起一行 */
  .cfg-card {
    flex-direction: column;
    align-items: stretch;
  }
  .cfg-actions {
    justify-content: flex-start;
  }
}
</style>
