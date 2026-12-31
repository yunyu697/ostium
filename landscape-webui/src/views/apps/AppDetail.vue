<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import PageTabs from "@/components/layout/PageTabs.vue";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useDialog, useMessage } from "naive-ui";
import { useRoute, useRouter } from "vue-router";

import {
  apply_app_update,
  check_app_update,
  get_kernel,
  get_kernel_upgrade,
  get_logs,
  get_status,
  login_tailscale,
  reconcile_kernel,
  start_app,
  start_kernel_rollback,
  start_kernel_upgrade,
  start_kernel_version,
  stop_app,
  switch_tailnet,
  upload_kernel,
  type AppKind,
  type AppRuntimeStatus,
  type AppUpdateApplyResult,
  type AppUpdateInfo,
  type KernelBackup,
  type KernelChannel,
  type KernelInfo,
  type KernelJob,
  type TailscaleStatus,
  type ZerotierStatus,
} from "@/api/apps";
import { useAppsCatalog } from "@/stores/apps_catalog";
import AppDrawer from "@/components/apps/AppDrawer.vue";
import MihomoInsight from "@/views/apps/MihomoInsight.vue";
import TailscalePanel from "@/views/apps/TailscalePanel.vue";
import ZeroTierPanel from "@/views/apps/ZeroTierPanel.vue";
import { capabilitiesOf } from "@/apps/capabilities";
import { dash_missing, ratio_text } from "@/lib/apps/status";

const props = defineProps<{ kind: AppKind }>();
/** 页签与观测是否有内容，由能力表决定，不在模板里散落 kind 判断。 */
const caps = computed(() => capabilitiesOf(props.kind));

const { t, locale } = useI18n();
const route = useRoute();
const router = useRouter();
const message = useMessage();
const dialog = useDialog();
const catalog = useAppsCatalog();

const status = ref<AppRuntimeStatus | null>(null);
const busy = ref(false);
const switchBusy = ref(false);

const summary = computed(() => catalog.apps.find((a) => a.kind === props.kind));

/** 五态：跑没跑 → 装没装（没装再看有没有残留配置）→ 启用没 */
const installed = computed(
  () => status.value?.installed ?? summary.value?.installed ?? false,
);
const phase = computed(() => {
  if (status.value?.active) return "running";
  if (!installed.value)
    return summary.value?.configured ? "residual" : "absent";
  if (summary.value?.enabled) return "enabled";
  return "stopped";
});
const running = computed(() => phase.value === "running");

// 分区按功能排：先设置、再规则、再配置文件，运行期信息与日志放后面。
// Tailscale 没有代理规则/配置文件产物，它自己的功能面就是「连接 + 节点」，
// 页签跟着能力走，不能把 mihomo 的五个页签硬套上去。
const PROXY_TABS = ["settings", "rules", "config", "insight", "log"] as const;
const TAILSCALE_TABS = ["overview", "nodes", "settings", "log"] as const;
const ZEROTIER_TABS = [
  "overview",
  "networks",
  "peers",
  "settings",
  "log",
] as const;
type TabId =
  | (typeof PROXY_TABS)[number]
  | (typeof TAILSCALE_TABS)[number]
  | (typeof ZEROTIER_TABS)[number];
const tabIds = computed<readonly TabId[]>(() => {
  if (caps.value.mesh === "tailscale") return TAILSCALE_TABS;
  if (caps.value.mesh === "zerotier") return ZEROTIER_TABS;
  return PROXY_TABS;
});
const defaultTab = computed<TabId>(() =>
  caps.value.mesh ? "overview" : "settings",
);
const tabs = computed(() =>
  tabIds.value.map((id) => ({ id, label: t(`apps.sec_${id}`) })),
);
// 信息面只在跑起来之后才有内容，未运行时导航项置灰
const tabOff = (id: TabId) => id === "insight" && !running.value;

function tabAvailable(id: string): id is TabId {
  return (tabIds.value as readonly string[]).includes(id);
}

const tab = ref<TabId>(
  typeof route.query.tab === "string" &&
    tabAvailable(route.query.tab) &&
    !tabOff(route.query.tab)
    ? route.query.tab
    : defaultTab.value,
);

watch(
  () => route.query.tab,
  (v) => {
    if (typeof v === "string" && tabAvailable(v) && !tabOff(v)) {
      tab.value = v;
    }
  },
);

/** 页内分区只切页签，一次只渲染一个分区，页面不再是一条长列表。 */
function pick(id: TabId) {
  if (!tabAvailable(id) || tabOff(id)) return;
  tab.value = id;
  router.replace({ query: { ...route.query, tab: id } });
}

function pickTab(id: string) {
  if (tabAvailable(id)) pick(id);
}

onMounted(() => {
  const q = route.query.tab;
  if (typeof q === "string" && tabAvailable(q) && !tabOff(q)) {
    tab.value = q;
  } else {
    tab.value = defaultTab.value;
  }
});

// 页头副标题：状态 · 版本 · 监听
const verShort = computed(() => {
  const v = status.value?.version;
  if (!v) return "—";
  return (v.match(/\bv?\d+\.\d+\.\d+\b/) ?? [v])[0];
});
const binName = computed(() => {
  const b = status.value?.binary;
  if (!b) return "—";
  return b.split("/").filter(Boolean).pop() ?? b;
});
const listenAddr = computed(() => status.value?.listen || "—");

/**
 * T3 家页页头：对象栏。页面回答「这个对象现在是什么状态」，
 * 所以状态用一枚 chip + 一句现状，而不是把状态散在四张读数里。
 */
const stateChip = computed(() => {
  switch (phase.value) {
    case "running":
      return { key: "apps.state_running", tone: "is-running" };
    case "enabled":
      return { key: "apps.state_enabled", tone: "is-enabled" };
    case "stopped":
      return { key: "apps.state_stopped", tone: "" };
    case "residual":
      return { key: "apps.state_residual", tone: "is-residual" };
    default:
      return { key: "apps.state_absent", tone: "" };
  }
});

/** 现状一句：说清「跑没跑 · 端口开不开」，缺字段时只说确定的那半句。 */
const lede = computed(() => {
  switch (phase.value) {
    case "running":
      // 组网类没有监听端口这回事，别拿「没报监听地址」当状态句（§3-11）
      if (props.kind === "tailscale" || props.kind === "zerotier")
        return t("apps.lede_running_mesh");
      return listenAddr.value !== "—"
        ? t("apps.lede_running", { listen: listenAddr.value })
        : t("apps.lede_running_noport");
    case "enabled":
      return t("apps.lede_enabled");
    case "stopped":
      return t("apps.lede_stopped");
    case "residual":
      return t("apps.lede_residual");
    default:
      return t("apps.lede_absent");
  }
});

/** Tailscale 的运行态不是「端口在不在」：登录到哪个 tailnet、本机 IP、在线节点。 */
const ts = computed<TailscaleStatus | null>(
  () => status.value?.tailscale ?? null,
);
const tsStateLabel = computed(() => {
  switch (ts.value?.backend_state) {
    case "Running":
      return t("apps.ts.state_running");
    case "NeedsLogin":
      return t("apps.ts.state_needs_login");
    case "Starting":
      return t("apps.ts.state_starting");
    case "Stopped":
      return t("apps.ts.state_stopped");
    case "Unreachable":
      return t("apps.ts.state_unreachable");
    case "NotInstalled":
      return t("apps.ts.state_not_installed");
    default:
      return ts.value?.backend_state || "—";
  }
});
const tsDeviceIp = computed(() => dash_missing(ts.value?.device.ips?.[0]));
const tsPeerRatio = computed(() =>
  ratio_text(ts.value?.online_peers, ts.value?.peer_count),
);
const tsExitText = computed(() =>
  ts.value?.exit_node
    ? t("apps.ts.exit_to", { name: ts.value.exit_node })
    : t("apps.ts.exit_none"),
);
const loginBusy = ref(false);

/** ZeroTier 的页头只看这四件事：连上没有、节点 ID、控制端口、吃到几个网络。 */
const zt = computed<ZerotierStatus | null>(
  () => status.value?.zerotier ?? null,
);
const ztStateLabel = computed(() => {
  switch (zt.value?.backend_state) {
    case "Online":
      return t("apps.zt.state_online");
    case "Offline":
      return t("apps.zt.state_offline");
    case "Unreachable":
      return t("apps.zt.state_unreachable");
    case "NotInstalled":
      return t("apps.zt.state_not_installed");
    default:
      return zt.value?.backend_state || "—";
  }
});
const ztNodeId = computed(() => dash_missing(zt.value?.node_id));
const ztPort = computed(() =>
  zt.value?.primary_port == null ? "—" : String(zt.value.primary_port),
);
const ztListen = computed(() =>
  zt.value?.primary_port == null ? "—" : `127.0.0.1:${zt.value.primary_port}`,
);
const ztNetRatio = computed(() =>
  ratio_text(zt.value?.authorized_count, zt.value?.network_count),
);
const ztPeerSummary = computed(() =>
  t("apps.zt.peer_count", {
    n: zt.value?.peer_count ?? 0,
    direct: zt.value?.direct_peers ?? 0,
  }),
);

/** 生成一次浏览器授权链接；填了 auth key 的话这里直接完成登录。 */
async function login() {
  loginBusy.value = true;
  try {
    const r = await login_tailscale();
    if (r.ok) message.success(t("apps.ts.login_ok"));
    else if (r.login_url) message.warning(t("apps.ts.login_link_ready"));
    else message.warning(r.detail || t("apps.ts.login_failed"));
  } catch (e: any) {
    message.error(
      typeof e?.response?.data === "string"
        ? e.response.data
        : (e?.message ?? t("apps.ts.login_failed")),
    );
  } finally {
    loginBusy.value = false;
    await refresh();
  }
}

async function switchTailnet(id: string) {
  switchBusy.value = true;
  try {
    const r = await switch_tailnet(id);
    if (r.ok) message.success(t("apps.ts.tailnet_switch_ok"));
    else if (r.needs_login)
      message.warning(t("apps.ts.tailnet_switch_needs_login"));
    else message.warning(r.detail || t("apps.ts.tailnet_switch_failed"));
  } catch (e: any) {
    // 通过被切走的 tailnet 访问面板时，请求可能先断；不要把它误报成配置失败。
    message.warning(
      typeof e?.response?.data === "string"
        ? e.response.data
        : t("apps.ts.tailnet_switch_maybe_disconnected"),
    );
  } finally {
    switchBusy.value = false;
    await refresh();
  }
}

async function refreshNodes() {
  try {
    status.value = await get_status(props.kind);
  } catch {
    // 保留上一份读数，别把节点列表清空
  }
}
async function refresh() {
  try {
    status.value = await get_status(props.kind);
  } catch {
    status.value = null;
  }
  await catalog.LOAD(true);
}

/** 页面常驻时状态会过期：「更新于」不刷新、内核挂了页面仍显示运行中。 */
let statusTimer: ReturnType<typeof setInterval> | undefined;
async function pollStatus() {
  if (busy.value) return;
  try {
    status.value = await get_status(props.kind);
  } catch {
    // 瞬时失败保留上一次读数，不把「运行中」误判成已停
  }
}

async function toggle() {
  busy.value = true;
  try {
    if (running.value) {
      await stop_app(props.kind);
      message.success(t("apps.stop_ok"));
    } else {
      const r: any = await start_app(props.kind);
      if (r?.login && r.login.ok === false)
        message.warning(String(r.login.detail ?? ""));
      else message.success(t("apps.start_ok"));
      // 停用时置灰的引用只有等这一刻才放回去：启动失败时后端会留下 pending。
      const restored = r?.impact_restore?.restored ?? 0;
      if (restored > 0)
        message.info(t("apps.impact_restored", { n: restored }));
      const waiting = r?.impact_pending ?? 0;
      if (waiting > 0)
        message.warning(t("apps.impact_pending", { n: waiting }));
    }
  } catch (e: any) {
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
  } finally {
    busy.value = false;
    await refresh();
  }
}

// ---------------------------------------------------------------- 内核版本

const kernelOpen = ref(false);
const kernelInfo = ref<KernelInfo | null>(null);
const kernelBusy = ref(false);
/** 联网查上游的那一段：界面只挂「检查中」，不复用 loading 骨架。 */
const kernelChecking = ref(false);
const kernelChannel = ref<KernelChannel>("stable");
const kernelJob = ref<KernelJob | null>(null);
let kernelTimer: ReturnType<typeof setInterval> | undefined;
let kernelNotified = 0;

const kernelRunning = computed(() => kernelJob.value?.running ?? false);
const kernelProgress = computed(() =>
  Math.max(0, Math.min(100, kernelJob.value?.progress ?? 0)),
);
const kernelSupported = computed(() => kernelInfo.value?.supported !== false);
const kernelBackups = computed<KernelBackup[]>(
  () => kernelInfo.value?.backups ?? [],
);
/** 装的是预发布版：界面上要给一条「切回稳定版」的正路，不能只靠用户自己想。 */
const kernelIsPreview = computed(() =>
  /(alpha|beta|rc|dev|preview|nightly)/i.test(
    kernelInfo.value?.installed.version ?? "",
  ),
);

/** 页头「检查更新」：代理应用打开内核弹窗，mesh 应用打开同一套布局的更新面板。 */
const updateBusy = ref(false);
const updateInfo = ref<AppUpdateInfo | null>(null);
const updateChecked = ref(false);
const meshUpdateOpen = ref(false);
const meshApplyBusy = ref(false);
const meshResult = ref<AppUpdateApplyResult | null>(null);
const meshError = ref("");
const targetVersion = ref<string | null>(null);

const UPDATE_NOTIFY_KEY = `ostium.apps.update.notify.${props.kind}`;
const updateNotify = ref(localStorage.getItem(UPDATE_NOTIFY_KEY) !== "0");
function saveUpdateNotify(on: boolean) {
  localStorage.setItem(UPDATE_NOTIFY_KEY, on ? "1" : "0");
  if (on && !updateChecked.value) void autoCheckUpdate();
}

const updateVersions = computed(() => {
  const all = [...(updateInfo.value?.versions ?? [])];
  if (updateInfo.value?.latest) all.unshift(updateInfo.value.latest);
  return [...new Set(all)].filter(Boolean);
});
const versionOptions = computed(() =>
  updateVersions.value.map((v) => ({ label: v, value: v })),
);
const kernelVersionOptions = computed(() => {
  const all = new Set(updateVersions.value);
  const installed = kernelInfo.value?.installed.version;
  if (installed) all.add(installed);
  return [...all].map((v) => ({ label: v, value: v }));
});
const targetVersionLabel = computed(
  () => targetVersion.value || updateInfo.value?.latest || "",
);

const updateNotice = computed(
  () =>
    updateNotify.value &&
    !!updateInfo.value?.update_available &&
    !!updateInfo.value?.latest,
);
const updateButtonText = computed(() =>
  updateNotice.value
    ? t("apps.update_btn_new", { v: updateInfo.value?.latest || "—" })
    : t("apps.check_update"),
);
/** 内核更新源：只取官方 GitHub Release，不把镜像地址写成更新源。 */
const kernelSource = computed(() =>
  props.kind === "sing-box"
    ? "GitHub Release (SagerNet/sing-box)"
    : "GitHub Release (MetaCubeX/mihomo)",
);

async function checkUpdate(refresh = true, silent = false) {
  if (updateBusy.value) return;
  // 手动点按钮：先打开面板再查，不管是否支持、有没有新版、甚至接口失败都要看到面板。
  if (!silent) {
    targetVersion.value = null;
    if (caps.value.mesh) {
      meshResult.value = null;
      meshError.value = "";
      meshUpdateOpen.value = true;
    } else {
      openKernel();
    }
  }
  updateBusy.value = true;
  try {
    const info = await check_app_update(props.kind, refresh);
    updateInfo.value = info;
    if (!info.supported) {
      if (!silent) message.warning(info.reason || t("apps.update_unsupported"));
      return;
    }
    if (info.pending) {
      if (!silent) message.info(t("apps.update_pending"));
      return;
    }
    if (!info.update_available) {
      if (!silent)
        message.success(
          t("apps.update_latest", { version: info.latest || "—" }),
        );
      return;
    }
    if (!silent)
      message.info(
        t("apps.update_available", {
          latest: info.latest || "—",
          installed: info.installed || "—",
        }),
      );
  } catch (e: any) {
    if (!silent)
      message.error(
        String(e?.response?.data ?? e?.message ?? e) || t("apps.update_failed"),
      );
  } finally {
    updateBusy.value = false;
  }
}

/** 进入页面先读一次服务端缓存，有新版本就把页头按钮换文案；不弹窗、不打断操作。 */
async function autoCheckUpdate() {
  if (updateChecked.value || !updateNotify.value) return;
  updateChecked.value = true;
  await checkUpdate(false, true);
  // 代理应用首次没有上游缓存时会返回 pending：后台补一次回源，按钮随后自己亮。
  if (updateInfo.value?.pending) {
    setTimeout(() => void checkUpdate(true, true), 1200);
  }
}

async function applyMeshUpdate(version?: string) {
  meshApplyBusy.value = true;
  meshError.value = "";
  try {
    meshResult.value = await apply_app_update(props.kind, version || undefined);
    const r = meshResult.value;
    message.success(
      r.from && r.from !== r.to
        ? t("apps.update.done", { from: r.from, to: r.to || "—" })
        : t("apps.update.done_reinstall", { v: r.to || "—" }),
    );
    await refresh();
    await checkUpdate(false, true);
  } catch (e: any) {
    meshError.value = String(e?.response?.data ?? e?.message ?? e);
  } finally {
    meshApplyBusy.value = false;
  }
}

const channels = computed(() => [
  { id: "stable" as KernelChannel, rel: kernelInfo.value?.stable },
  { id: "preview" as KernelChannel, rel: kernelInfo.value?.preview },
]);

const stageText = computed(() => {
  const j = kernelJob.value;
  if (!j) return "";
  return t(`apps.kernel.stage_${j.stage || "queued"}`);
});

/** 后端给的版本是整行 banner（`Mihomo Meta v1.19.34 linux amd64…`），界面只留号。
 *  统一去掉前导 `v`：否则 `v1.19.34` 与清单里的 `1.19.34` 判等失败，
 *  同版本重装会被说成「升级到」。
 *  预发布版没有数字版本（只有 `alpha-<短哈希>`），也要认出来——
 *  否则整行 banner 会被当成版本号塞进「已从 … 升级到 …」。 */
function shortVersion(s?: string | null) {
  if (!s) return "";
  const num = s.match(/\bv?(\d+\.\d+\.\d+[-\w.]*)/);
  if (num) return num[1];
  const pre = s.match(/\b(?:alpha|beta|rc)[-.]?[0-9a-f]{6,}/i);
  if (pre) return pre[0].toLowerCase();
  if (/prerelease-alpha/i.test(s)) return "alpha";
  return s;
}

/** 当前装的那份加 `v` 前缀（v1.19.34），预发布版本身就是字符串，不加。 */
function vLabel(s?: string | null) {
  const v = shortVersion(s);
  if (!v) return "";
  return /^\d/.test(v) ? `v${v}` : v;
}

function fmtBytes(n?: number | null) {
  if (n == null || n <= 0) return "—";
  const mb = n / 1048576;
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(n / 1024)} KB`;
}

function fmtBps(n?: number | null) {
  if (!n || n <= 0) return "—";
  return `${(n / 1048576).toFixed(1)} MB/s`;
}

function fmtDate(s?: string) {
  if (!s) return "";
  const d = new Date(s);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleDateString();
}

/** 后端给的是 epoch 秒。 */
function fmtSecs(n?: number | null) {
  if (!n) return "";
  return new Date(n * 1000).toLocaleDateString();
}

/** 「上次数据 · 3 小时前」里的那段。缓存数据到底多旧决定了它还值不值得信，
 *  只写「上次数据」用户没法判断。用 Intl 走当前语言，别自己拼中文。 */
function fmtAge(n?: number | null) {
  if (!n) return "";
  const diff = Math.max(0, Math.floor(Date.now() / 1000 - n));
  if (diff < 60) return t("apps.kernel.age_now");
  const rtf = new Intl.RelativeTimeFormat(
    locale.value.startsWith("en") ? "en" : "zh-CN",
    {
      numeric: "auto",
    },
  );
  if (diff < 3600) return rtf.format(-Math.floor(diff / 60), "minute");
  if (diff < 86400) return rtf.format(-Math.floor(diff / 3600), "hour");
  return rtf.format(-Math.floor(diff / 86400), "day");
}

/** 作业收尾时间要带时分，不然分不清「刚才失败」还是「上次失败」。 */
function fmtClock(n?: number | null) {
  if (!n) return "";
  const d = new Date(n * 1000);
  const p = (x: number) => String(x).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 上游失败原文里是整条镜像 URL + curl 退出码，直接铺在弹窗里会折成一团。
 *  网络类失败收成一句人话，原文留给 title，别丢证据。 */
function errText(msg: string) {
  if (/curl|请求 https?:|timed out|Could not connect|连接/i.test(msg)) {
    return t("apps.kernel.refresh_error_net");
  }
  return msg.length > 80 ? `${msg.slice(0, 80)}…` : msg;
}

const egressBeforeText = computed(() => {
  const v = kernelJob.value?.egress_before;
  return v == null
    ? "—"
    : v
      ? t("apps.kernel.egress_ok")
      : t("apps.kernel.egress_fail");
});
const egressAfterText = computed(() => {
  const v = kernelJob.value?.egress_after;
  return v == null
    ? "—"
    : v
      ? t("apps.kernel.egress_ok")
      : t("apps.kernel.egress_fail");
});

function stopKernelPoll() {
  if (kernelTimer) {
    clearInterval(kernelTimer);
    kernelTimer = undefined;
  }
}

function startKernelPoll() {
  stopKernelPoll();
  kernelTimer = setInterval(async () => {
    try {
      const job = await get_kernel_upgrade(props.kind);
      kernelJob.value = job;
      if (
        !job.running &&
        job.finished_at &&
        job.finished_at !== kernelNotified
      ) {
        kernelNotified = job.finished_at;
        stopKernelPoll();
        if (job.ok) {
          message.success(
            t("apps.kernel.toast_ok", { v: shortVersion(job.to) || "—" }),
          );
          await refresh();
          // 装完必须重查：装的是哪一版会改变「有更新」的判定，缓存的旧值不能沿用
          void loadKernel(true);
        } else {
          message.error(t("apps.kernel.toast_fail"));
        }
      }
    } catch {
      // 轮询失败不打扰用户，下一次再来
    }
  }, 800);
}

/** 首屏只用盘上的缓存（毫秒级，不联网）；缓存缺或过期才补一次联网刷新。
 *  以前一进弹窗就同步等上游，4.5 秒里界面写着「未安装 / 查询失败」——
 *  一个自己会变错的结论。宁可能先看旧值 + 「检查中」，不要先给一句假话。 */
async function loadKernel(refreshUpstream = false) {
  if (refreshUpstream) kernelChecking.value = true;
  else kernelBusy.value = true;
  try {
    const info = await get_kernel(props.kind, refreshUpstream);
    kernelInfo.value = info;
    if (!info.preview || info.preview.error) {
      if (kernelChannel.value === "preview") kernelChannel.value = "stable";
    }
  } catch (e: any) {
    // 已经有数据时刷新失败不弹错：旧值还在，报错只会盖住它
    if (!kernelInfo.value)
      message.error(String(e?.response?.data ?? e?.message ?? e));
  } finally {
    kernelBusy.value = false;
    kernelChecking.value = false;
  }
}

/** 通道数据需要补一次联网：盘上没缓存，或缓存已过期。 */
function kernelNeedsRefresh(info: KernelInfo | null) {
  if (!info) return false;
  if (info.checking) return true;
  return [info.stable, info.preview].some(
    (r) => r && !r.error && (r.pending || r.stale),
  );
}

async function openKernel() {
  kernelOpen.value = true;
  await loadKernel(false);
  // 不 await：弹窗先用缓存/骨架画出来，「检查中」自己会结束
  if (kernelNeedsRefresh(kernelInfo.value)) void loadKernel(true);
  try {
    kernelJob.value = await get_kernel_upgrade(props.kind);
    if (kernelJob.value.running) startKernelPoll();
  } catch {
    kernelJob.value = null;
  }
}

async function doUpgrade(force = false) {
  kernelBusy.value = true;
  try {
    kernelJob.value = await start_kernel_upgrade(
      props.kind,
      kernelChannel.value,
      force,
    );
    kernelNotified = 0;
    startKernelPoll();
  } catch (e: any) {
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
  } finally {
    kernelBusy.value = false;
  }
}

/** 装指定 tag：允许降级，不与「已是最新」短路冲突。 */
async function doExactVersion() {
  const v = (targetVersion.value || "").trim();
  if (!v) {
    message.warning(t("apps.update.version_ph"));
    return;
  }
  kernelBusy.value = true;
  try {
    kernelJob.value = await start_kernel_version(props.kind, v);
    kernelNotified = 0;
    startKernelPoll();
  } catch (e: any) {
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
  } finally {
    kernelBusy.value = false;
  }
}

async function doReconcile() {
  kernelBusy.value = true;
  try {
    kernelJob.value = await reconcile_kernel(props.kind);
    kernelNotified = 0;
    if (kernelJob.value.running) startKernelPoll();
    if (kernelJob.value.ok === true)
      message.success(t("apps.kernel.reconcile_ok"));
    else message.warning(t("apps.kernel.reconcile_fail"));
    await loadKernel(true);
  } catch (e: any) {
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
  } finally {
    kernelBusy.value = false;
  }
}

/** 回滚：后端会先把当前这份再备份一份，所以来回都能走。 */
function doRollback(b: KernelBackup) {
  dialog.warning({
    title: t("apps.kernel.rollback_confirm_title"),
    content: t("apps.kernel.rollback_confirm", {
      v: vLabel(b.version) || b.file,
    }),
    positiveText: t("apps.kernel.rollback_btn"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      kernelBusy.value = true;
      try {
        kernelJob.value = await start_kernel_rollback(props.kind);
        kernelNotified = 0;
        startKernelPoll();
      } catch (e: any) {
        const msg = e?.response?.data ?? e?.message ?? String(e);
        message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
      } finally {
        kernelBusy.value = false;
      }
    },
  });
}

/** 预发布版装上去后想回稳定版，走这条路，而不是让用户自己猜「重装」是不是回到稳定。 */
function doSwitchStable() {
  dialog.warning({
    title: t("apps.kernel.switch_stable"),
    content: t("apps.kernel.switch_stable_confirm"),
    positiveText: t("apps.kernel.start"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => {
      kernelChannel.value = "stable";
      return doUpgrade(true);
    },
  });
}

/** 本地算 sha256：让后端能逐字节核对，传坏了当场报错而不是装上去。 */
async function sha256OfFile(f: File): Promise<string> {
  const buf = await f.arrayBuffer();
  const digest = await crypto.subtle.digest("SHA-256", buf);
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

/** 离线安装：外网全挂时把内核包传上来，走同一套校验 + 备份 + 出口闸门。 */
async function doUpload({ file, onFinish, onError }: any) {
  const raw: File | undefined = file?.file;
  if (!raw) {
    onError?.();
    return;
  }
  kernelBusy.value = true;
  try {
    const sha = await sha256OfFile(raw);
    kernelJob.value = await upload_kernel(props.kind, raw, { sha256: sha });
    kernelNotified = 0;
    startKernelPoll();
    onFinish?.();
  } catch (e: any) {
    onError?.();
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(typeof msg === "string" ? msg : JSON.stringify(msg));
  } finally {
    kernelBusy.value = false;
  }
}

watch(kernelOpen, (on) => {
  if (!on) stopKernelPoll();
});

// ---------------------------------------------------------------- 日志
const logText = ref("");
const follow = ref(true);
let logTimer: ReturnType<typeof setInterval> | undefined;

async function loadLogs() {
  if (!follow.value) return;
  try {
    logText.value = await get_logs(props.kind, 200);
  } catch {
    // 日志拿不到不该打扰用户，面板里留空即可
  }
}

// 日志卡常驻在页面上（不再靠页签触发），所以只要页面在就轮询；follow 关闭后不再拉取。
loadLogs();
logTimer = setInterval(loadLogs, 3000);

onBeforeUnmount(() => {
  if (logTimer) clearInterval(logTimer);
  if (statusTimer) clearInterval(statusTimer);
});

(async () => {
  await refresh();
  if (installed.value) await autoCheckUpdate();
})();
statusTimer = setInterval(pollStatus, 5000);
</script>

<template>
  <div class="pg-page app-page">
    <div class="pg-head app-head">
      <div class="app-head__main">
        <div class="app-title-row">
          <h1 class="pg-title">
            {{ t(`routes.app-${kind === "sing-box" ? "singbox" : kind}`) }}
          </h1>
          <span class="app-head__chip" :class="stateChip.tone">{{
            t(stateChip.key)
          }}</span>
          <span v-if="verShort !== '—'" class="app-head__ver mono">{{
            verShort
          }}</span>
        </div>
        <div class="pg-lede">{{ lede }}</div>
      </div>
      <div class="app-head__tools">
        <PageFresh />
        <div class="app-head__actions">
          <n-button
            v-if="
              kind === 'tailscale' &&
              ts &&
              (ts.backend_state === 'NeedsLogin' || ts.auth_url)
            "
            size="small"
            type="primary"
            :loading="loginBusy"
            @click="login"
          >
            {{ t("apps.ts.login") }}
          </n-button>
          <n-button
            v-if="installed"
            size="small"
            :type="updateNotice ? 'primary' : 'default'"
            :title="
              updateNotice
                ? t('apps.update_available', {
                    latest: updateInfo?.latest || '—',
                    installed: updateInfo?.installed || '—',
                  })
                : undefined
            "
            :loading="updateBusy"
            :disabled="updateBusy"
            @click="checkUpdate()"
          >
            {{ updateButtonText }}
          </n-button>
          <n-button
            size="small"
            :type="running ? 'default' : 'primary'"
            :disabled="phase === 'absent' || phase === 'residual'"
            :loading="busy"
            @click="toggle"
          >
            {{ running ? t("apps.stop") : t("apps.start") }}
          </n-button>
        </div>
      </div>
    </div>

    <!-- 四张 stat：只放真字段，缺值说缺值 -->
    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M8 12l3 3 5-6" />
            </svg>
          </span>
          <span class="k">{{ t("apps.stat_state") }}</span>
        </div>
        <div class="v" :class="{ 'is-text': !!caps.mesh }">
          {{
            kind === "tailscale"
              ? tsStateLabel
              : kind === "zerotier"
                ? ztStateLabel
                : t(`apps.state_${phase}`)
          }}
        </div>
        <div class="f mono">{{ status?.service || "—" }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 7h16M4 12h10M4 17h6" />
            </svg>
          </span>
          <span class="k">{{
            kind === "tailscale"
              ? t("apps.ts.stat_device")
              : kind === "zerotier"
                ? t("apps.zt.node_id")
                : t("apps.stat_version")
          }}</span>
        </div>
        <div class="v mono" :class="{ 'is-text': !!caps.mesh }">
          {{
            kind === "tailscale"
              ? ts?.device.hostname || "—"
              : kind === "zerotier"
                ? ztNodeId
                : verShort
          }}
        </div>
        <div class="f mono">
          {{
            kind === "tailscale"
              ? ts?.device.dns_name || "—"
              : kind === "zerotier"
                ? `${t("apps.zt.version")} ${verShort}`
                : binName
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="4" y="9" width="16" height="7" rx="2" />
              <path d="M8 12h8" />
            </svg>
          </span>
          <span class="k">{{
            kind === "tailscale"
              ? t("apps.ts.stat_ip")
              : kind === "zerotier"
                ? t("apps.zt.port")
                : t("apps.stat_listen")
          }}</span>
        </div>
        <div class="v mono is-text">
          {{
            kind === "tailscale"
              ? tsDeviceIp
              : kind === "zerotier"
                ? ztListen
                : listenAddr
          }}
        </div>
        <div class="f">
          {{
            kind === "tailscale"
              ? `${t("apps.ts.version")} ${verShort}`
              : kind === "zerotier"
                ? zt?.online
                  ? t("apps.zt.state_online")
                  : t("apps.zt.state_offline")
                : status?.listening
                  ? t("apps.stat_listen_on")
                  : t("apps.stat_listen_off")
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="warn">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4v8" />
              <path d="M7 9a6 6 0 1 0 10 0" />
            </svg>
          </span>
          <span class="k">{{
            kind === "tailscale"
              ? t("apps.ts.stat_peers")
              : kind === "zerotier"
                ? t("apps.zt.col_network")
                : t("apps.stat_autostart")
          }}</span>
        </div>
        <div class="v">
          {{
            kind === "tailscale"
              ? tsPeerRatio
              : kind === "zerotier"
                ? ztNetRatio
                : status?.enabled
                  ? t("apps.stat_on")
                  : t("apps.stat_off")
          }}
        </div>
        <div class="f">
          {{
            kind === "tailscale"
              ? tsExitText
              : kind === "zerotier"
                ? ztPeerSummary
                : status?.enabled
                  ? t("apps.stat_autostart_on")
                  : t("apps.stat_autostart_off")
          }}
        </div>
      </div>
    </div>

    <!-- 页内分区：顶部胶囊切页签，一次只显示一个分区。
         之前左栏导航 + 五个分区上下排开，光「设置」就 875 高，整页 3400 多。 -->
    <div class="app-tabs">
      <PageTabs
        :items="tabs.map((x) => ({ ...x, disabled: tabOff(x.id as TabId) }))"
        :model-value="tab"
        @update:model-value="pickTab"
      />
    </div>

    <div class="app-body">
      <div
        v-if="caps.mesh === 'tailscale' && tab === 'overview'"
        class="app-bare"
      >
        <TailscalePanel
          :ts="ts"
          pane="overview"
          :busy="loginBusy || switchBusy"
          @login="login"
          @switch="switchTailnet"
          @refresh="refreshNodes"
        />
      </div>

      <div v-if="caps.mesh === 'tailscale' && tab === 'nodes'" class="app-bare">
        <TailscalePanel
          :ts="ts"
          pane="nodes"
          @login="login"
          @refresh="refreshNodes"
        />
      </div>

      <div
        v-if="caps.mesh === 'zerotier' && tab === 'overview'"
        class="app-bare"
      >
        <ZeroTierPanel :zt="zt" pane="overview" @refresh="refreshNodes" />
      </div>

      <div
        v-if="caps.mesh === 'zerotier' && tab === 'networks'"
        class="app-bare"
      >
        <ZeroTierPanel :zt="zt" pane="networks" @refresh="refreshNodes" />
      </div>

      <div v-if="caps.mesh === 'zerotier' && tab === 'peers'" class="app-bare">
        <ZeroTierPanel :zt="zt" pane="peers" @refresh="refreshNodes" />
      </div>

      <div v-show="tab === 'settings'" class="app-bare">
        <AppDrawer
          inline
          only="settings"
          :show="true"
          :kind="kind"
          @saved="refresh"
        />
      </div>

      <!-- 规则页不再套外层白卡：分组底板本身已经是容器，
           再来一层页壳只会多一层边和一圈空内距。 -->
      <div v-if="caps.proxy && tab === 'rules'" class="app-bare">
        <AppDrawer
          inline
          only="rules"
          :show="true"
          :kind="kind"
          @saved="refresh"
        />
      </div>

      <div v-if="caps.proxy && tab === 'config'" class="app-bare">
        <AppDrawer
          inline
          only="config"
          :show="true"
          :kind="kind"
          @saved="refresh"
        />
      </div>

      <n-card
        v-show="tab === 'insight'"
        class="pg-card app-card"
        :bordered="false"
      >
        <div class="app-pane">
          <MihomoInsight v-if="caps.insight && running" :kind="kind" />
          <p v-else-if="!caps.insight" class="panel-empty">
            {{ t("apps.sec_insight_na") }}
          </p>
          <p v-else class="panel-empty">{{ t("apps.sec_insight_off") }}</p>
        </div>
      </n-card>

      <n-card v-show="tab === 'log'" class="pg-card app-card" :bordered="false">
        <div class="app-pane">
          <div class="log-tools">
            <n-checkbox v-model:checked="follow">{{
              t("apps.log_follow")
            }}</n-checkbox>
            <n-button size="tiny" quaternary @click="logText = ''">{{
              t("apps.log_clear")
            }}</n-button>
          </div>
          <pre v-if="logText.trim()" class="log-box">{{ logText }}</pre>
          <p v-else class="panel-empty">{{ t("apps.log_empty") }}</p>
        </div>
      </n-card>
    </div>

    <!-- 组网应用更新：与内核面板同一套行/值/徽标布局，去掉通道、镜像和备份 -->
    <n-modal
      v-model:show="meshUpdateOpen"
      preset="card"
      class="kh-modal"
      :title="t('apps.update.title')"
      :bordered="false"
      :style="{ width: '560px', maxWidth: '94vw' }"
    >
      <p v-if="updateInfo && !updateInfo.supported" class="kh-empty">
        {{ updateInfo.reason }}
      </p>
      <template v-else>
        <p v-if="updateBusy" class="kh-checking">
          <i class="kh-spin" />{{ t("apps.update.checking") }}
        </p>
        <div class="kh-rows">
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.current") }}</span>
            <span class="kh-v">
              <i v-if="!updateInfo" class="kh-skel" />
              <template v-else-if="updateInfo.installed">
                {{ updateInfo.installed }}
              </template>
              <span v-else class="kh-dim">{{ t("apps.kernel.none") }}</span>
            </span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.latest") }}</span>
            <span class="kh-v">
              <i v-if="!updateInfo || updateInfo.pending" class="kh-skel" />
              <template v-else-if="updateInfo.latest">
                <span>{{ updateInfo.latest }}</span>
                <em v-if="updateInfo.update_available" class="kh-badge">
                  {{ t("apps.update.newer") }}
                </em>
                <span v-if="updateInfo.cached" class="kh-dim">
                  {{ t("apps.update.cached") }}
                  <template v-if="fmtAge(updateInfo.checked_at)">
                    · {{ fmtAge(updateInfo.checked_at) }}
                  </template>
                </span>
              </template>
              <span v-else class="kh-dim">
                {{ t("apps.kernel.query_failed") }}
              </span>
            </span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.source") }}</span>
            <span class="kh-v kh-dim">{{ updateInfo?.source || "—" }}</span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.version") }}</span>
            <span class="kh-v">
              <n-select
                v-model:value="targetVersion"
                size="small"
                clearable
                filterable
                tag
                :options="versionOptions"
                :placeholder="updateInfo?.latest || t('apps.update.version_ph')"
                style="width: 220px"
              />
              <span class="kh-dim">{{ t("apps.update.version_hint") }}</span>
            </span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.notify") }}</span>
            <span class="kh-v">
              <n-switch
                size="small"
                :value="updateNotify"
                @update:value="saveUpdateNotify"
              />
              <span class="kh-dim">{{ t("apps.update.notify_hint") }}</span>
            </span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.source") }}</span>
            <span class="kh-v kh-dim">{{ kernelSource }}</span>
          </div>
        </div>

        <div class="kh-pick">
          <span class="kh-dim">{{ t("apps.update.hint_mesh") }}</span>
        </div>

        <div v-if="meshResult" class="kh-job">
          <p class="kh-ok">
            {{
              meshResult.from && meshResult.from !== meshResult.to
                ? t("apps.update.done", {
                    from: meshResult.from,
                    to: meshResult.to || "—",
                  })
                : t("apps.update.done_reinstall", {
                    v: meshResult.to || "—",
                  })
            }}
            · {{ meshResult.downtime_ms }} ms
          </p>
          <p v-if="meshResult.restart_error" class="kh-warn">
            {{
              t("apps.update.restart_failed", {
                msg: meshResult.restart_error,
              })
            }}
          </p>
          <p v-else-if="!meshResult.restarted" class="kh-dim">
            {{ t("apps.update.was_stopped") }}
          </p>
        </div>
        <pre v-if="meshError" class="kh-err">{{ errText(meshError) }}</pre>

        <div class="kh-acts">
          <n-button
            size="small"
            quaternary
            :loading="updateBusy"
            :disabled="meshApplyBusy"
            @click="checkUpdate()"
          >
            {{ t("apps.kernel.recheck") }}
          </n-button>
          <n-button
            size="small"
            :disabled="meshApplyBusy || !updateInfo?.installed"
            @click="applyMeshUpdate(updateInfo?.installed || undefined)"
          >
            {{ t("apps.kernel.reinstall") }}
          </n-button>
          <n-button
            v-if="updateInfo?.update_available || targetVersion"
            size="small"
            type="primary"
            :loading="meshApplyBusy"
            :disabled="!!updateInfo?.pending || meshApplyBusy"
            @click="applyMeshUpdate(targetVersion || undefined)"
          >
            {{
              meshApplyBusy
                ? t("apps.update.applying")
                : targetVersion
                  ? t("apps.update.apply", { v: targetVersion })
                  : updateInfo?.latest
                    ? t("apps.update.apply", { v: updateInfo.latest })
                    : t("apps.kernel.start")
            }}
          </n-button>
        </div>
      </template>
    </n-modal>

    <!-- 内核版本：查上游 → 选通道 / 指定版本 → 下载校验 → 换内核 -->
    <n-modal
      v-model:show="kernelOpen"
      preset="card"
      class="kh-modal"
      :title="t('apps.kernel.title')"
      :bordered="false"
      :style="{ width: '560px', maxWidth: '94vw' }"
    >
      <p v-if="kernelInfo && !kernelSupported" class="kh-empty">
        {{ kernelInfo.reason }}
      </p>

      <template v-else>
        <p v-if="kernelChecking" class="kh-checking">
          <i class="kh-spin" />{{ t("apps.kernel.checking") }}
        </p>
        <div class="kh-rows">
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.kernel.current") }}</span>
            <span class="kh-v">
              <!-- 还没拿到首次数据：挂骨架，别先写「未安装」——那是个还没成立的结论 -->
              <i v-if="!kernelInfo" class="kh-skel" />
              <template v-else-if="vLabel(kernelInfo.installed.version)">
                {{ vLabel(kernelInfo.installed.version) }}
              </template>
              <span v-else class="kh-dim">{{ t("apps.kernel.none") }}</span>
            </span>
          </div>
          <div v-for="c in channels" :key="c.id" class="kh-row">
            <span class="kh-k">{{ t(`apps.kernel.ch_${c.id}`) }}</span>
            <span class="kh-v">
              <i
                v-if="!kernelInfo || !c.rel || c.rel.pending"
                class="kh-skel"
              />
              <template v-else-if="!c.rel.error">
                <span>{{ c.rel.version || "—" }}</span>
                <em v-if="c.rel.newer" class="kh-badge">{{
                  t("apps.kernel.newer")
                }}</em>
                <span class="kh-dim">
                  {{ fmtDate(c.rel.published_at) }}
                  <template v-if="c.rel.size">
                    · {{ fmtBytes(c.rel.size) }}</template
                  >
                </span>
                <span v-if="c.rel.stale" class="kh-dim">
                  {{ t("apps.kernel.stale_hint") }}
                  <template v-if="fmtAge(c.rel.fetched_at)">
                    · {{ fmtAge(c.rel.fetched_at) }}</template
                  >
                </span>
                <!-- 刷新失败但旧值还在：说出原因，别让「重新检查」看起来毫无反应 -->
                <span
                  v-if="c.rel.refresh_error"
                  class="kh-dim kh-warn"
                  :title="c.rel.refresh_error"
                >
                  {{
                    t("apps.kernel.refresh_error", {
                      msg: errText(c.rel.refresh_error),
                    })
                  }}
                </span>
              </template>
              <span v-else class="kh-dim">{{
                t("apps.kernel.query_failed")
              }}</span>
            </span>
          </div>
        </div>

        <div class="kh-pick">
          <n-radio-group
            v-model:value="kernelChannel"
            size="small"
            :disabled="kernelRunning"
          >
            <n-radio value="stable">{{ t("apps.kernel.ch_stable") }}</n-radio>
            <n-radio
              value="preview"
              :disabled="
                !kernelInfo?.preview ||
                !!kernelInfo.preview.error ||
                !!kernelInfo.preview.pending
              "
            >
              {{ t("apps.kernel.ch_preview") }}
            </n-radio>
          </n-radio-group>
          <span class="kh-dim">{{ t("apps.kernel.hint") }}</span>
          <!-- 预览版查不到时把原因说出来：只灰掉一个单选框，用户会以为是「不支持」 -->
          <span v-if="kernelInfo?.preview?.error" class="kh-dim">
            {{
              t("apps.kernel.preview_error", { msg: kernelInfo.preview.error })
            }}
          </span>
        </div>

        <div class="kh-rows">
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.version") }}</span>
            <span class="kh-v">
              <n-select
                v-model:value="targetVersion"
                size="small"
                clearable
                filterable
                tag
                :options="kernelVersionOptions"
                :placeholder="t('apps.update.version_ph')"
                :disabled="kernelRunning"
                style="width: 220px"
              />
              <span class="kh-dim">{{ t("apps.update.version_hint") }}</span>
            </span>
          </div>
          <div class="kh-row">
            <span class="kh-k">{{ t("apps.update.notify") }}</span>
            <span class="kh-v">
              <n-switch
                size="small"
                :value="updateNotify"
                @update:value="saveUpdateNotify"
              />
              <span class="kh-dim">{{ t("apps.update.notify_hint") }}</span>
            </span>
          </div>
        </div>

        <div
          v-if="kernelJob && (kernelJob.running || kernelJob.finished_at)"
          class="kh-job"
        >
          <n-progress
            type="line"
            :percentage="kernelProgress"
            :height="6"
            :show-indicator="false"
            :status="kernelJob.ok === false ? 'error' : 'default'"
          />
          <div class="kh-job__line">
            <span>{{ stageText }}</span>
            <span v-if="kernelRunning && kernelJob.mirror" class="kh-dim">{{
              kernelJob.mirror
            }}</span>
            <span v-if="kernelRunning && kernelJob.bytes" class="kh-dim">
              {{ fmtBytes(kernelJob.bytes) }}
            </span>
            <span v-if="!kernelRunning && kernelJob.finished_at" class="kh-dim">
              {{ fmtClock(kernelJob.finished_at) }}
            </span>
          </div>

          <p v-if="!kernelJob.running && kernelJob.ok === true" class="kh-ok">
            <!-- 回滚 / 重装 / 上传都不是「升级」，文案不能跟着走升级那套，不然就是说谎 -->
            <template v-if="kernelJob.skipped">
              {{
                t("apps.kernel.same_bytes", {
                  v: shortVersion(kernelJob.to) || "—",
                })
              }}
            </template>
            <template v-else-if="!kernelJob.from">
              {{
                t("apps.kernel.done_install", {
                  v: shortVersion(kernelJob.to) || "—",
                })
              }}
            </template>
            <template v-else-if="kernelJob.job_kind === 'rollback'">
              {{
                t("apps.kernel.done_rollback", {
                  v: shortVersion(kernelJob.to) || "—",
                  ms: kernelJob.downtime_ms ?? 0,
                })
              }}
            </template>
            <template v-else-if="kernelJob.job_kind === 'upload'">
              {{
                t("apps.kernel.done_upload", {
                  v: shortVersion(kernelJob.to) || "—",
                  ms: kernelJob.downtime_ms ?? 0,
                })
              }}
            </template>
            <template
              v-else-if="
                shortVersion(kernelJob.from) === shortVersion(kernelJob.to)
              "
            >
              {{
                t("apps.kernel.done_reinstall", {
                  v: shortVersion(kernelJob.to) || "—",
                  ms: kernelJob.downtime_ms ?? 0,
                })
              }}
            </template>
            <template v-else>
              {{
                t("apps.kernel.done", {
                  from: shortVersion(kernelJob.from) || "—",
                  to: shortVersion(kernelJob.to) || "—",
                  ms: kernelJob.downtime_ms ?? 0,
                })
              }}
            </template>
          </p>
          <!-- 起来了 ≠ 能用：把出口闸门的实测结果摊开，不用用户自己去试能不能上网。
               没测过就别摆两条横杠：skipped 没换内核、服务本来没跑也没有基线。 -->
          <p
            v-if="
              !kernelJob.running &&
              kernelJob.ok === true &&
              !kernelJob.skipped &&
              (kernelJob.egress_before != null ||
                kernelJob.egress_after != null)
            "
            class="kh-dim"
          >
            {{
              t("apps.kernel.egress", {
                before: egressBeforeText,
                after: egressAfterText,
              })
            }}
          </p>
          <pre v-if="kernelJob.error" class="kh-err">{{ kernelJob.error }}</pre>
          <p v-if="kernelJob.stage === 'reconciling'" class="kh-dim">
            {{ t("apps.kernel.reconcile_hint") }}
          </p>

          <details
            v-if="kernelJob.mirrors && kernelJob.mirrors.length"
            class="kh-mirrors"
          >
            <summary>
              {{
                t("apps.kernel.mirrors", {
                  ok: kernelJob.mirrors.filter((m) => m.ok).length,
                  n: kernelJob.mirrors.length,
                })
              }}
            </summary>
            <ul>
              <li v-for="m in kernelJob.mirrors" :key="m.name">
                <span class="kh-m" :class="{ 'is-bad': !m.ok }">{{
                  m.name
                }}</span>
                <span class="kh-dim">
                  {{ m.ok ? fmtBps(m.bps) : t("apps.kernel.mirror_down") }}
                </span>
              </li>
            </ul>
          </details>
        </div>

        <!-- 退路：旧内核备份 + 外网全挂时的本地上传 -->
        <div class="kh-sec">
          <div class="kh-sec__head">
            <span class="kh-k">{{ t("apps.kernel.backups") }}</span>
            <n-upload
              :show-file-list="false"
              :custom-request="doUpload"
              :disabled="kernelRunning"
              accept=".gz,.tgz,application/gzip"
            >
              <n-button size="tiny" quaternary :disabled="kernelRunning">
                {{ t("apps.kernel.upload") }}
              </n-button>
            </n-upload>
          </div>
          <p class="kh-dim">{{ t("apps.kernel.upload_hint") }}</p>
          <div v-if="kernelBackups.length" class="kh-mirrors kh-bk">
            <ul>
              <li v-for="b in kernelBackups" :key="b.file">
                <span class="kh-m">{{ vLabel(b.version) || b.file }}</span>
                <span class="kh-dim"
                  >{{ fmtBytes(b.size) }} · {{ fmtSecs(b.time) }}</span
                >
                <n-button
                  size="tiny"
                  tertiary
                  :disabled="kernelRunning"
                  @click="doRollback(b)"
                >
                  {{ t("apps.kernel.rollback_btn") }}
                </n-button>
              </li>
            </ul>
          </div>
          <p v-else class="kh-dim">{{ t("apps.kernel.rollback_none") }}</p>
        </div>

        <div class="kh-acts">
          <n-button
            v-if="kernelJob?.stage === 'reconciling'"
            size="small"
            type="primary"
            :loading="kernelBusy"
            @click="doReconcile"
          >
            {{ t("apps.kernel.reconcile_btn") }}
          </n-button>
          <n-button
            size="small"
            quaternary
            :loading="kernelBusy || kernelChecking"
            :disabled="kernelRunning"
            @click="loadKernel(true)"
          >
            {{ t("apps.kernel.recheck") }}
          </n-button>
          <n-button
            v-if="kernelIsPreview"
            size="small"
            :disabled="kernelRunning"
            @click="doSwitchStable"
          >
            {{ t("apps.kernel.switch_stable") }}
          </n-button>
          <n-button
            size="small"
            :disabled="kernelRunning || !kernelInfo?.installed.version"
            @click="doUpgrade(true)"
          >
            {{ t("apps.kernel.reinstall") }}
          </n-button>
          <n-button
            size="small"
            type="primary"
            :loading="kernelBusy || kernelRunning"
            :disabled="!kernelSupported"
            @click="targetVersion ? doExactVersion() : doUpgrade(false)"
          >
            {{
              kernelRunning
                ? t("apps.kernel.working")
                : targetVersion
                  ? t("apps.update.apply", { v: targetVersion })
                  : t("apps.kernel.start")
            }}
          </n-button>
        </div>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
/* 页壳（.pg-page/.pg-head/.pg-title/.pg-lede/.pg-stats/.pg-stat）由 hig.css 统一给，
   这里只管页内分区：顶部胶囊 + 单张分区卡。 */
/* 应用详情不能自己再开一层滚动：
   全站滚动由 MainLayout 的 Naive 滚动容器承担，这里再 overflow-y:auto 会多出一条
   贴着内容右缘的原生滚动条，既错位又比全站滚动条丑。让页面自然增高即可。 */
.app-page {
  min-height: 0;
  overflow: visible;
}

.app-tabs {
  margin-top: 0;
}

/* 一次只显示一个分区；卡片沿用全站 .pg-card 的边与圆角，
   内容自己给内距，避免默认 n-card 24 的外壳。 */
.app-body {
  margin-top: 0;
  min-width: 0;
}

.app-card {
  border-radius: var(--hig-r-card);
}

/* 设置 / 规则两页的分区自己就是卡片，外层不再套白卡；
   app-bare 只做容器，不给内距，避免卡片再内缩一层。 */
.app-bare {
  min-width: 0;
  padding: 0;
}

.app-pane {
  padding: 20px 24px 22px;
}

/* 分区内容统一走 .app-pane 的内距；不要再给某个分区加 flush/0 内距，
   否则说明文字会直接贴到卡片圆角上。 */
/* 标题行里的状态胶囊：合同 chip = 22 高 / 999 圆角 / 11 字 14 行 */
.app-title-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

/* 页头只分两块：左边标题/状态，右边刷新与动作。刷新不再漂在标题后面。 */
.app-head__main {
  min-width: 0;
}

.app-head__tools {
  margin-left: auto;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
  flex-wrap: wrap;
  min-width: 0;
}
.app-head__actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
.app-head__chip {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 500;
  line-height: 14px;
  background: var(--hig-subtle);
  color: var(--hig-text2);
}
.app-head__chip.is-running {
  background: color-mix(in srgb, var(--hig-ok) 14%, var(--hig-card));
  color: color-mix(in srgb, var(--hig-ok) 78%, #000);
}
.app-head__chip.is-enabled {
  background: color-mix(in srgb, var(--hig-warn) 14%, var(--hig-card));
  color: var(--hig-warn);
}
.app-head__chip.is-residual {
  box-shadow: inset 0 0 0 1px var(--hig-border);
}
/* 版本号跟标题同一行、贴 chip 右侧：等宽字、中性色，不抢状态。 */
.app-head__ver {
  font-size: 12px;
  color: var(--hig-text3);
  letter-spacing: 0.01em;
}
.app-card__t {
  font-size: 16px;
  font-weight: 600;
  color: var(--hig-text);
}
.app-card__n {
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 500;
}
.app-act {
  border-radius: var(--hig-r-ctl);
}

/* ---- 内核版本弹窗 ---- */
.kh-rows {
  display: grid;
  gap: 8px;
  margin-bottom: 14px;
}
.kh-row {
  display: flex;
  align-items: baseline;
  gap: 12px;
  font-size: 13px;
}
.kh-k {
  flex: 0 0 72px;
  color: var(--m3-on-surface-variant);
}
.kh-v {
  display: flex;
  align-items: baseline;
  gap: 8px;
  flex-wrap: wrap;
  font-variant-numeric: tabular-nums;
}
.kh-dim {
  color: var(--m3-on-surface-variant);
  font-size: 12px;
}
/* 检查中：只表达「还在查」，不占位、不改其它行的高度 */
.kh-checking {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: -4px 0 10px;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.kh-spin {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  border: 1.5px solid currentColor;
  border-top-color: transparent;
  animation: kh-spin 0.8s linear infinite;
}
@keyframes kh-spin {
  to {
    transform: rotate(360deg);
  }
}
/* 骨架：首屏还没有数据时用它占位，避免先画一句会变错的结论 */
.kh-skel {
  display: inline-block;
  width: 84px;
  height: 12px;
  border-radius: 4px;
  background: color-mix(in srgb, var(--m3-on-surface-variant) 18%, transparent);
  animation: kh-pulse 1.2s ease-in-out infinite;
}
.kh-warn {
  color: var(--m3-error, #b3261e);
}
@keyframes kh-pulse {
  50% {
    opacity: 0.45;
  }
}
.kh-badge {
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-style: normal;
  background: color-mix(
    in srgb,
    var(--m3-primary) 14%,
    var(--m3-surface-lowest)
  );
  color: var(--m3-primary);
}
.kh-pick {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
  padding: 10px 0 12px;
  border-top: 1px solid var(--m3-outline-variant);
}
.kh-job {
  display: grid;
  gap: 8px;
  padding: 12px;
  border-radius: var(--m3-radius-control);
  background: var(--m3-surface-high);
}
.kh-job__line {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 12px;
}
.kh-ok {
  margin: 0;
  font-size: 12px;
  color: color-mix(in srgb, var(--m3-success, #2f9e44) 80%, #000);
}
.kh-err {
  margin: 0;
  max-height: 168px;
  overflow: auto;
  padding: 8px 10px;
  border-radius: 8px;
  background: color-mix(in srgb, #b3261e 8%, var(--m3-surface-lowest));
  color: #b3261e;
  font-size: 12px;
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
}
.kh-mirrors {
  font-size: 12px;
}
.kh-mirrors summary {
  cursor: pointer;
  color: var(--m3-on-surface-variant);
}
.kh-mirrors ul {
  margin: 8px 0 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: 4px;
}
.kh-mirrors li {
  display: flex;
  justify-content: space-between;
  gap: 12px;
}
.kh-m.is-bad {
  text-decoration: line-through;
  color: var(--m3-on-surface-variant);
}
/* 备份行：版本 / 体积时间 / 回滚 三段靠左成列，按钮顶到最右。
   沿用 .kh-mirrors li 的 space-between 会把中间那段推到 154px 开外，看着像缺列。 */
.kh-bk li {
  justify-content: flex-start;
  gap: 10px;
}
.kh-bk li > :last-child {
  margin-left: auto;
}
.kh-acts {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 16px;
}
.kh-sec {
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--m3-outline-variant);
  display: grid;
  gap: 6px;
}
.kh-sec__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
/* naive 的 upload 触发器默认撑满可用宽度（实测 428px），space-between 照样把按钮留在左边，
   右侧空一大片，「上传内核包」还会黏在「旧内核备份」后面。 */
.kh-sec__head :deep(.n-upload),
.kh-sec__head :deep(.n-upload-trigger) {
  flex: 0 0 auto;
  width: auto;
}
.kh-empty {
  margin: 0;
  padding: 24px 0;
  text-align: center;
  color: var(--m3-on-surface-variant);
  font-size: 13px;
}
.panel-empty {
  margin: 0;
  padding: 40px 0;
  text-align: center;
  color: var(--m3-on-surface-variant);
}
.log-tools {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}
.log-box {
  margin: 0;
  padding: 12px 14px;
  max-height: 60vh;
  overflow: auto;
  border-radius: 12px;
  background: var(--m3-surface-container);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
}
@media (max-width: 760px) {
  /* 刷新固定在标题行右上，不再作为动作区后面的第三行；
     否则 641–760 会多出一条“更新于 + 刷新”，390 又会和两枚动作按钮叠在一起。 */
  .app-head {
    position: relative;
  }
  .app-head__main {
    padding-right: 116px;
  }
  .app-head__tools :deep(.pg-fresh) {
    position: absolute;
    top: 0;
    right: 0;
    margin: 0;
    z-index: 2;
  }
  .app-head__tools :deep(.pg-fresh__btn) {
    height: 32px;
    min-height: 32px;
  }
  .app-head__tools {
    flex: 1 1 100%;
    margin-left: 0;
  }
  .app-head__actions {
    flex: 1 1 100%;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .app-head__actions :deep(.n-button) {
    width: auto;
  }
}
@media (max-width: 640px) {
  /* 窄屏只留刷新图标，标题只需让出 44px。 */
  .app-head__main {
    padding-right: 44px;
  }
}

@media (max-width: 720px) {
  .app-pane {
    padding: 16px;
  }
}
</style>
