<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import type {
  IfaceRealtimeStat,
  LandscapeSystemInfo,
  LanDeviceTrafficView,
  LanDeviceView,
  ServiceStatus,
  WanLinkStatus,
} from "@landscape-router/types/api/schemas";
import type { LandscapeUnitState, LandscapeVersionInfo } from "@/api/sys";
import type { AppInsight, AppSummary } from "@/api/apps";
import type { AppWiring, EgressScope, FailoverEvent } from "@/api/wiring";
import type { PowerHealthSnapshot } from "@/api/systemPowerHealth";
import type { WanQualitySample } from "@/api/systemWanQuality";
import type { LinkDiagnosticsSnapshot } from "@/api/systemLinkDiagnostics";
import type { ConfigRevisionMeta } from "@/api/systemConfigRevision";
import type { AlertEvent } from "@/api/systemAlerts";
import type { AdguardStatus } from "@/api/platformAdguard";
import type { MosquittoStatus } from "@/api/platformMosquitto";
import type { DockerHostStatus } from "@/api/docker";
import type { TrafficSample } from "@/lib/overview";

import type { EgressRow } from "@/components/overview/OverviewEgressCard.vue";
import type { ClientRow } from "@/components/overview/OverviewClientsCard.vue";
import type { AppCell } from "@/components/overview/OverviewAppsCard.vue";
import type { SplitSeg } from "@/components/overview/OverviewSplitCard.vue";
import type { ChangeRow } from "@/components/overview/OverviewChangesCard.vue";

import OverviewStats from "@/components/overview/OverviewStats.vue";
import DeviceVitalsCard from "@/components/overview/DeviceVitalsCard.vue";
import PowerHealthSummary from "@/components/overview/PowerHealthSummary.vue";
import BandwidthChart from "@/components/overview/BandwidthChart.vue";
import ScopeTopology from "@/components/overview/ScopeTopology.vue";
import ServicesHealth from "@/components/overview/ServicesHealth.vue";
import RecentEvents from "@/components/overview/RecentEvents.vue";
import OverviewEgressCard from "@/components/overview/OverviewEgressCard.vue";
import OverviewClientsCard from "@/components/overview/OverviewClientsCard.vue";
import OverviewAppsCard from "@/components/overview/OverviewAppsCard.vue";
import OverviewIssuesCard from "@/components/overview/OverviewIssuesCard.vue";
import OverviewSplitCard from "@/components/overview/OverviewSplitCard.vue";
import OverviewChangesCard from "@/components/overview/OverviewChangesCard.vue";

import { get_sysinfo, get_version_info, get_service_state } from "@/api/sys";
import { list_apps, get_insight } from "@/api/apps";
import {
  get_app_wirings,
  get_scope_snapshot,
  get_failover_events,
} from "@/api/wiring";
import { get_iface_stats, get_metric_status } from "@/api/metric";
import { get_power_health } from "@/api/systemPowerHealth";
import { get_lan_devices, get_lan_device_traffic } from "@/api/lan_device";
import { list_alerts } from "@/api/systemAlerts";
import { get_wan_quality } from "@/api/systemWanQuality";
import {
  get_all_wan_links,
  get_wan_link_status,
} from "@/api/services/wan_link";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import { wan_link_label } from "@/lib/rail/link_rows";
import { list_config_revisions } from "@/api/systemConfigRevision";
import { get_adguard } from "@/api/platformAdguard";
import { get_mosquitto } from "@/api/platformMosquitto";
import { get_docker_container_summarys, get_docker_host } from "@/api/docker";
import { getWebAccessConfig } from "@/api/web_access";
import {
  appendSample,
  formatRate,
  pickRateScale,
  sumIfaceStats,
  wiringHealthy,
} from "@/lib/overview";
import { useSysInfo } from "@/stores/systeminfo";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import { numOrNull, sumOrNull } from "@/lib/network/aggregate";
import { errorText } from "@/lib/http/error";

const { t, locale } = useI18n({ useScope: "global" });
const router = useRouter();
const sysinfo = useSysInfo();

const info = ref<LandscapeSystemInfo>();
const versionInfo = ref<LandscapeVersionInfo | null>(null);
const service = ref<LandscapeUnitState>();
const panelPort = ref(6443);
const metricState = ref<ServiceStatus>();
const wirings = ref<AppWiring[]>([]);
const scopes = ref<EgressScope[]>([]);
const apps = ref<AppSummary[]>([]);
const events = ref<FailoverEvent[]>([]);
const samples = ref<TrafficSample[]>([]);
const degraded = ref(false);
const loadError = ref("");
const loading = ref(true);
const powerHealth = ref<PowerHealthSnapshot | null>(null);
const powerAlerts = ref(0);
const onlineDevices = ref<number | null>(null);

/** 出口的当前速率直接取 iface_stats 的瞬时 bps，不靠前后两帧相减。 */
const ifaceStats = ref<IfaceRealtimeStat[]>([]);
/** 设备清单（名字）与 24h 流量（字节）分两个接口，按 entry_id 归并。 */
const lanDevices = ref<LanDeviceView[]>([]);
const lanTraffic = ref<LanDeviceTrafficView[]>([]);
/** 待处理：告警中心未确认项；接口失败时只报「读不到」，不说「没有」。 */
const alerts = ref<AlertEvent[]>([]);
const alertTotals = ref({ total: 0, unacked: 0, critical: 0 });
const alertsDegraded = ref(false);

/** 首屏唯一主行动（U1-F1）：有没确认的告警就去告警中心，否则去看接线。 */
const nextAction = computed(() =>
  alertTotals.value.unacked > 0
    ? { label: t("overview_ext.next_alerts"), to: { name: "routes.alerts" } }
    : { label: t("overview_ext.next_wiring"), to: { name: "routes.wiring" } },
);

/** 分流：代理内核自己的规则命中，按 target 归类成代理 / 直连 / 阻断。 */
const insight = ref<AppInsight | null>(null);
const revisions = ref<ConfigRevisionMeta[]>([]);
const revisionMax = ref(0);
const wanQuality = ref<WanQualitySample | null>(null);
const wanLinks = ref<Awaited<ReturnType<typeof get_all_wan_links>>>([]);
const wanStatuses = ref<Map<string, WanLinkStatus>>(new Map());
const linkDiag = ref<LinkDiagnosticsSnapshot | null>(null);
const adguard = ref<AdguardStatus | null>(null);
const mosquitto = ref<MosquittoStatus | null>(null);
const dockerHost = ref<DockerHostStatus | null>(null);
// Docker 这一格写容器数，不写「运行中」：左栏 docker 行给的就是 `N 容器`，
// 同一件事在两处必须是同一个读数，不能一处给数、一处给兜底词。
const dockerContainers = ref<number | null>(null);

const defaultScope = computed(
  () =>
    scopes.value.find((s) => s.scope_kind === "default_lan") ||
    scopes.value[0] ||
    null,
);

function appName(kind?: string | null) {
  if (!kind) return "";
  return apps.value.find((a) => a.kind === kind)?.name || kind;
}

/**
 * 出口身份：scope 快照里记的是 wiring_id，但有的部署写的是接口名。
 * 两种都认，避免把「正在出去的那条」判成「其他」。
 */
function wiringMatches(w: AppWiring, key?: string | null) {
  if (!key) return false;
  return w.wiring_id === key || (w.iface_name || "") === key;
}

const activeWiring = computed(
  () =>
    wirings.value.find((w) =>
      wiringMatches(w, defaultScope.value?.active_egress),
    ) || null,
);

const exitName = computed(() => {
  if (!activeWiring.value) return "—";
  return `${appName(activeWiring.value.app_id)} · ${activeWiring.value.iface_name || "--"}`;
});

const exitSubtitle = computed(() => {
  if (!activeWiring.value) return t("sysinfo.overview.not_wired");
  const addr = activeWiring.value.subnet || "--";
  return `${addr} · :${activeWiring.value.mixed_port ?? "--"}`;
});

const exitActive = computed(
  () =>
    Boolean(activeWiring.value) &&
    wiringHealthy(activeWiring.value?.health_json) &&
    defaultScope.value?.state !== "both_down",
);

const panelRunning = computed(() => service.value?.active === "active");

// ───────────────────────────────────────────── T1 hero 的五格读数

/** 最近一个采样点的实时速率（bps），没有采样就给 null，不写 0。 */
const liveNow = computed(() => {
  const last = samples.value[samples.value.length - 1];
  if (!last) return { down: null as number | null, up: null as number | null };
  return { down: last.down, up: last.up };
});

const heroScale = computed(() =>
  pickRateScale(Math.max(liveNow.value.down ?? 0, liveNow.value.up ?? 0)),
);

const heroDown = computed(() =>
  liveNow.value.down === null
    ? "—"
    : formatRate(liveNow.value.down, heroScale.value),
);
const heroUp = computed(() =>
  liveNow.value.up === null
    ? "—"
    : formatRate(liveNow.value.up, heroScale.value),
);
const heroUnit = computed(() => heroScale.value.unit);

const heroRtt = computed(() => {
  const v = wanQuality.value?.rtt_avg_ms;
  return v === null || v === undefined ? "—" : v.toFixed(1);
});
const heroLoss = computed(() => {
  const v = wanQuality.value?.loss_pct;
  return v === null || v === undefined ? "—" : v.toFixed(1);
});
/** f-t1 首砖属于一条真实 WAN 链路：优先在用，其次第一条。 */
const primaryWanLink = computed(() => {
  const links = wanLinks.value;
  if (!links.length) return null;
  return (
    links.find((l) => wanStatuses.value.get(l.id)?.state === "running") ||
    links[0]
  );
});
const heroWanTitle = computed(() =>
  primaryWanLink.value
    ? wan_link_label(primaryWanLink.value)
    : t("sysinfo.overview.bandwidth"),
);
const heroWanTypeShort = computed(() => {
  const l = primaryWanLink.value;
  if (!l) return "";
  const k = l.kind?.t;
  if (k === "pppd" || k === "pppoe_native") return "PPPoE";
  const m = l.v4?.model?.t;
  if (m === "ipcp") return "PPPoE";
  if (m === "dhcp_client") return "DHCP";
  if (m === "static") return t("sysinfo.overview.hero_type_static");
  return "WAN";
});
const heroWanConnSecs = computed<number | null>(() => {
  const l = primaryWanLink.value;
  const hist = linkDiag.value?.history;
  if (!l || !hist?.length) return null;
  const names = [l.section_iface_name(), l.attach_iface_name].filter(Boolean);
  const evs = hist
    .filter((h) => h.carrier && names.includes(h.iface))
    .map((h) => {
      const raw = Number(h.at);
      return raw > 1e12 ? raw : raw * 1000;
    })
    .filter((v) => Number.isFinite(v) && v > 0)
    .sort((a, b) => b - a);
  if (!evs.length) return null;
  const secs = Math.max(0, (Date.now() - evs[0]) / 1000);
  return secs;
});
const heroWanSub = computed(() => {
  const l = primaryWanLink.value;
  if (!l) return t("sysinfo.overview.hero_no_wan");
  const parts = [
    heroWanTypeShort.value,
    l.attach_iface_name || l.section_iface_name(),
  ];
  if (l.mss?.enable && l.mss.clamp_size) {
    parts.push(t("sysinfo.overview.hero_mss", { n: l.mss.clamp_size }));
  }
  if (heroWanConnSecs.value !== null) {
    const d = Math.floor(heroWanConnSecs.value / 86400);
    if (d >= 1) parts.push(t("sysinfo.overview.hero_conn_days", { n: d }));
    else
      parts.push(
        t("sysinfo.overview.hero_conn_hours", {
          n: Math.max(1, Math.floor(heroWanConnSecs.value / 3600)),
        }),
      );
  }
  return parts.filter(Boolean).join(" · ");
});
const heroWanTo = computed(() =>
  primaryWanLink.value
    ? { name: "routes.link", params: { id: primaryWanLink.value.id } }
    : null,
);
/** 单 WAN 时在线设备都经它出去；多 WAN 无按链路归属字段，不编造数字。 */
const heroHosts = computed(() => {
  const l = primaryWanLink.value;
  if (!l || onlineDevices.value === null) return "—";
  if (wanStatuses.value.get(l.id)?.state !== "running") return "—";
  if (wanLinks.value.length !== 1) return "—";
  return String(onlineDevices.value);
});
const heroHostsUnit = computed(() =>
  heroHosts.value === "—" ? "" : t("sysinfo.overview.hero_hosts_unit"),
);
const heroDropsText = computed(() => {
  const l = primaryWanLink.value;
  const hist = linkDiag.value?.history;
  if (!l || !hist) return "—";
  const names = [l.section_iface_name(), l.attach_iface_name].filter(Boolean);
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  const times = hist
    .filter((h) => !h.carrier && names.includes(h.iface))
    .map((h) => {
      const raw = Number(h.at);
      return raw > 1e12 ? raw : raw * 1000;
    })
    .filter((v) => Number.isFinite(v) && v >= midnight.getTime())
    .sort((a, b) => a - b)
    .map((v) => {
      const d = new Date(v);
      return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
    });
  if (!times.length) return t("sysinfo.overview.hero_drops_none");
  const shown = times.slice(0, 3).join(" / ");
  const more = times.length > 3 ? ` +${times.length - 3}` : "";
  return t("sysinfo.overview.hero_drops", {
    n: times.length,
    times: shown + more,
  });
});

/** 顶条 CPU / 内存读数与「这台设备」砖同源，缺采样给破折号。 */
const topCpu = computed(() => {
  if (sysinfo.lastSampleAt === undefined) return "—";
  const raw = Number(sysinfo.router_status.global_cpu_info ?? NaN);
  if (!Number.isFinite(raw)) return "—";
  return `${Math.round(Math.max(0, Math.min(100, raw)))}%`;
});
const topMem = computed(() => {
  const mem = sysinfo.router_status.mem;
  const total = Number(mem?.total_mem ?? 0);
  const used = Number(mem?.used_mem ?? 0);
  if (!(total > 0)) return "—";
  return `${Math.round(Math.min(100, (used / total) * 100))}%`;
});
function expandOverview() {
  document
    .querySelector(".pg-overview .ov-more")
    ?.scrollIntoView({ behavior: "smooth", block: "start" });
}

// ───────────────────────────────────────────── 出口砖

/**
 * 每口的总速率（入+出）。任一侧缺读数 → 整口未知，
 * 不把缺的那侧当 0 加出一个偏小的数（`lib/network/aggregate.ts`）。
 */
const ifaceBps = computed(() => {
  const map = new Map<number, number | null>();
  for (const item of ifaceStats.value) {
    const stats = item.stats;
    if (!stats) continue;
    map.set(
      Number(item.ifindex),
      sumOrNull([numOrNull(stats.ingress_bps), numOrNull(stats.egress_bps)]),
    );
  }
  return map;
});

const egressRows = computed<EgressRow[]>(() => {
  const active = defaultScope.value?.active_egress;
  const standby = defaultScope.value?.standby_egress;
  return wirings.value.map((w) => {
    const ifindex = w.last_ifindex ?? w.health_json?.ifindex ?? null;
    const alive = w.health_json?.process_alive;
    return {
      id: w.wiring_id,
      name: appName(w.app_id),
      iface: w.iface_name || "—",
      role: wiringMatches(w, active)
        ? "active"
        : wiringMatches(w, standby)
          ? "standby"
          : "other",
      health: alive === true ? "alive" : alive === false ? "down" : "unknown",
      bps: ifindex === null ? null : (ifaceBps.value.get(ifindex) ?? null),
    } as EgressRow;
  });
});

// ───────────────────────────────────────────── 接入设备砖（24h 字节 Top5）

const clientRows = computed<ClientRow[]>(() => {
  const nameOf = new Map<string, string>();
  for (const d of lanDevices.value) {
    nameOf.set(d.entry_id, d.display_name || d.hostname || "");
  }
  const list = lanTraffic.value
    .map((item) => {
      const stat = item.traffic_24h;
      const bytes = stat
        ? sumOrNull([
            numOrNull(stat.ingress_bytes),
            numOrNull(stat.egress_bytes),
          ])
        : null;
      return {
        key: item.entry_id,
        name: nameOf.get(item.entry_id) || item.ipv4 || item.mac || "",
        ip: item.ipv4 || item.mac || "",
        bytes,
      };
    })
    .filter((row) => row.bytes !== null && row.bytes > 0)
    .sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0));

  const peak = list[0]?.bytes ?? 0;
  const pct = (bytes: number | null) =>
    peak > 0
      ? Math.max(
          bytes && bytes > 0 ? 3 : 0,
          Math.round(((bytes ?? 0) / peak) * 100),
        )
      : 0;

  const rows: ClientRow[] = list.slice(0, 5).map((row) => ({
    ...row,
    pct: pct(row.bytes),
  }));
  const rest = list.slice(5);
  if (rest.length) {
    const sum = rest.reduce((n, row) => n + (row.bytes ?? 0), 0);
    rows.push({
      key: "__other",
      name: t("overview_ext.clients_other", { n: rest.length }),
      ip: "",
      bytes: sum,
      pct: pct(sum),
      other: true,
    });
  }
  return rows;
});

const trafficTotal = computed(() =>
  lanTraffic.value.length ? lanTraffic.value.length : null,
);

// ───────────────────────────────────────────── 应用砖

const appCells = computed<AppCell[]>(() => {
  // 一条应用只出一格：`/apps` 已经是全量清单（mihomo / sing-box / tailscale / zerotier /
  // adguard / mosquitto / docker），下面那三段只是在同一个 key 上换成更细的读数
  // （版本·端口 / 账号数 / 容器运行时），覆盖而不是再 push 一格。
  const cells = new Map<string, AppCell>();
  const badge: Record<string, string> = {
    mihomo: "mi",
    "sing-box": "sb",
    tailscale: "ts",
    zerotier: "zt",
  };
  for (const app of apps.value) {
    const mb = app.resource?.memory_bytes;
    cells.set(app.kind, {
      key: app.kind,
      name: app.name,
      badge: badge[app.kind] ?? app.kind.slice(0, 2),
      summary: app.running
        ? mb
          ? `${Math.round(mb / 1048576)} MB`
          : t("overview_ext.app_running")
        : app.enabled
          ? t("overview_ext.app_stopped")
          : t("overview_ext.app_off"),
      tone: app.running ? "ok" : app.enabled ? "idle" : "off",
    });
  }
  if (adguard.value) {
    cells.set("adguard", {
      key: "adguard",
      name: "AdGuard Home",
      badge: "ag",
      summary: adguard.value.running
        ? `v${adguard.value.current_version} · :${adguard.value.dns_port}`
        : adguard.value.installed
          ? t("overview_ext.app_stopped")
          : t("overview_ext.app_off"),
      tone: adguard.value.running
        ? "ok"
        : adguard.value.installed
          ? "idle"
          : "off",
    });
  }
  if (mosquitto.value) {
    cells.set("mosquitto", {
      key: "mosquitto",
      name: "Mosquitto",
      badge: "mo",
      summary: mosquitto.value.running
        ? t("overview_ext.mqtt_users", {
            n: mosquitto.value.users?.length ?? 0,
          })
        : mosquitto.value.installed
          ? t("overview_ext.app_stopped")
          : t("overview_ext.app_off"),
      tone: mosquitto.value.running
        ? "ok"
        : mosquitto.value.installed
          ? "idle"
          : "off",
    });
  }
  if (dockerHost.value) {
    cells.set("docker", {
      key: "docker",
      name: "Docker",
      badge: "do",
      summary: dockerHost.value.active
        ? dockerContainers.value === null
          ? t("overview_ext.app_running")
          : t("routes.rail_app_containers", { n: dockerContainers.value })
        : dockerHost.value.installed
          ? t("overview_ext.app_stopped")
          : t("overview_ext.app_off"),
      tone: dockerHost.value.active
        ? "ok"
        : dockerHost.value.installed
          ? "idle"
          : "off",
    });
  }
  return Array.from(cells.values());
});

const appRunning = computed(
  () => appCells.value.filter((cell) => cell.tone === "ok").length,
);

// ───────────────────────────────────────────── 分流 / 阻断砖

/**
 * 规则命中数逐条转可空：读不到就是未知，不折成 0。
 * 有一条读不到，分流占比与命中合计都算不出来——那就不画占比、写清原因，
 * 不要用「已知部分」硬凑 100%（`lib/network/aggregate.ts`）。
 */
const ruleHits = computed(() =>
  (insight.value?.rules ?? []).map((rule) => ({
    target: (rule.target || "").toUpperCase(),
    hits: numOrNull(rule.hits),
  })),
);
const splitHitsUnknown = computed(() =>
  ruleHits.value.some((rule) => rule.hits === null),
);

const splitSegs = computed<SplitSeg[]>(() => {
  if (!insight.value?.active || !ruleHits.value.length) return [];
  if (splitHitsUnknown.value) return [];
  let proxy = 0;
  let direct = 0;
  let block = 0;
  for (const rule of ruleHits.value) {
    const hits = rule.hits ?? 0;
    if (rule.target === "DIRECT") direct += hits;
    else if (rule.target.startsWith("REJECT") || rule.target === "BLOCK")
      block += hits;
    else proxy += hits;
  }
  const total = proxy + direct + block;
  if (total <= 0) return [];
  const pct = (n: number) => Math.round((n / total) * 100);
  return [
    {
      key: "proxy",
      label: t("overview_ext.split_proxy"),
      pct: pct(proxy),
      color: "#2563eb",
    },
    {
      key: "direct",
      label: t("overview_ext.split_direct"),
      pct: pct(direct),
      color: "#16a34a",
    },
    {
      key: "block",
      label: t("overview_ext.split_block"),
      pct: pct(block),
      color: "#dc2626",
    },
  ];
});

const splitAvailable = computed(() => splitSegs.value.length > 0);
const splitReason = computed(() => {
  if (splitAvailable.value) return "";
  if (!insight.value) return t("overview_ext.split_unread");
  if (!insight.value.active) {
    return insight.value.reason || t("overview_ext.split_kernel_off");
  }
  if (splitHitsUnknown.value) return t("overview_ext.split_hits_unknown");
  return t("overview_ext.split_no_hits");
});
const splitHits = computed(() => {
  if (!ruleHits.value.length) return null;
  return sumOrNull(ruleHits.value.map((rule) => rule.hits));
});

// ───────────────────────────────────────────── 最近变更砖

const changeRows = computed<ChangeRow[]>(() =>
  revisions.value.slice(0, 8).map((rev) => ({
    id: rev.id,
    at: Number(rev.created_at) || 0,
    reason: rev.reason || t("overview_ext.change_anonymous"),
    current: rev.current,
  })),
);

async function load_static() {
  let infoError: unknown = null;
  try {
    info.value = await get_sysinfo();
  } catch (error) {
    /* 概览不因单卡接口失败而空白 */
    infoError = error;
  }
  loadError.value = infoError
    ? errorText(infoError) || t("common.load_error")
    : "";
  try {
    versionInfo.value = await get_version_info();
  } catch {
    /* 版本接口失败时退回 system/info 的版本号 */
  }
  try {
    wirings.value = await get_app_wirings();
  } catch {
    /* 保留上一次接线快照 */
  }
  try {
    const snapshot = await get_scope_snapshot();
    scopes.value = snapshot.items;
  } catch {
    /* 保留上一次作用域快照 */
  }
  try {
    const web = await getWebAccessConfig();
    panelPort.value = web.live_https_port;
  } catch {
    /* 端口接口失败时保留上一次值 */
  }
  try {
    apps.value = await list_apps();
  } catch {
    /* 应用目录不可用时只显示面板行 */
  }
  await load_events();
  await load_devices();
}

/** 在线设备数与 24h 流量只随静态刷新取，不跟着 1 秒采样跑。 */
async function load_devices() {
  const [list, traffic] = await Promise.all([
    get_lan_devices().catch(() => null),
    get_lan_device_traffic().catch(() => null),
  ]);
  if (list) {
    lanDevices.value = list;
    onlineDevices.value = list.filter((d) => d.online).length;
  }
  if (traffic) {
    lanTraffic.value = traffic.items ?? [];
  }
}

/** 概览上这几块不必跟秒级节拍：30 s 够看，别把四个接口拖成轮询源。 */
async function load_panels() {
  const [
    alertList,
    revisionList,
    quality,
    ag,
    mq,
    docker,
    dockerList,
    insightSnap,
    allWanLinks,
    statusMap,
    diagSnap,
  ] = await Promise.all([
    list_alerts({ unacked: true, limit: 5 }).catch(() => null),
    list_config_revisions().catch(() => null),
    get_wan_quality().catch(() => null),
    get_adguard().catch(() => null),
    get_mosquitto().catch(() => null),
    get_docker_host().catch(() => null),
    get_docker_container_summarys().catch(() => null),
    get_insight("mihomo").catch(() => null),
    get_all_wan_links().catch(() => null),
    get_wan_link_status().catch(() => null),
    get_link_diagnostics().catch(() => null),
  ]);

  alertsDegraded.value = alertList === null;
  if (alertList) {
    alerts.value = alertList.events ?? [];
    alertTotals.value = {
      total: alertList.total ?? alerts.value.length,
      unacked: alertList.unacked ?? alerts.value.length,
      critical: alertList.critical_unacked ?? 0,
    };
  }

  if (revisionList) {
    revisions.value = revisionList.revisions ?? [];
    revisionMax.value = revisionList.max_revisions ?? 0;
  }

  if (quality) {
    const target = quality.targets?.find((item) => item.latest) ?? null;
    wanQuality.value = target?.latest ?? null;
  }
  if (allWanLinks) wanLinks.value = allWanLinks;
  if (statusMap) wanStatuses.value = statusMap;
  if (diagSnap) linkDiag.value = diagSnap;

  adguard.value = ag;
  mosquitto.value = mq;
  dockerHost.value = docker;
  dockerContainers.value = dockerList === null ? null : dockerList.length;
  insight.value = insightSnap;
}

async function load_status() {
  const [svc, metric] = await Promise.all([
    get_service_state().catch(() => null),
    get_metric_status().catch(() => null),
  ]);
  if (svc) service.value = svc;
  if (metric) metricState.value = metric;
}

async function load_events() {
  const scopeId = defaultScope.value?.scope_id;
  if (!scopeId) return;
  try {
    const page = await get_failover_events(scopeId, { limit: 20, offset: 0 });
    events.value = page.items;
  } catch {
    /* 事件面板保留上一次结果 */
  }
}

/**
 * 电源 / 磁盘摘要只读快照，不触发采集；告警条数只统计告警中心里 source=power 的未确认项，
 * 与电源页的原始事件分开表达——一个是「发生过什么」，一个是「还需不需要人处理」。
 */
async function load_power() {
  const [snapshot, alertsResp] = await Promise.all([
    get_power_health().catch(() => null),
    list_alerts({ source: "power", unacked: true, limit: 1 }).catch(() => null),
  ]);
  if (snapshot) powerHealth.value = snapshot;
  if (alertsResp) powerAlerts.value = alertsResp.unacked;
}

async function load_live() {
  let failed = false;
  const stats = await get_iface_stats().catch(() => {
    failed = true;
    return null;
  });
  degraded.value = failed;
  if (!stats || !stats.length) return;
  ifaceStats.value = stats;

  const raw = Math.max(
    ...stats.map((item) => Number(item.last_report_time) || 0),
  );
  const at = raw > 0 ? (raw > 1e12 ? raw : raw * 1000) : Date.now();
  const sum = sumIfaceStats(stats);
  samples.value = appendSample(
    samples.value,
    {
      at,
      down: sum.down,
      up: sum.up,
      // 目标排行已归连接指标的「目的 IP」维度，概览只保留带宽曲线。
      ips: [],
    },
    60,
  );
}

async function refresh() {
  loading.value = true;
  try {
    await load_static();
    await load_status();
    await load_live();
    await load_power();
    await load_panels();
  } finally {
    loading.value = false;
  }
}

let tick: ReturnType<typeof setInterval> | undefined;
let statusTick: ReturnType<typeof setInterval> | undefined;
let eventTick: ReturnType<typeof setInterval> | undefined;
let powerTick: ReturnType<typeof setInterval> | undefined;
let panelTick: ReturnType<typeof setInterval> | undefined;

/* 视觉基线 f-t1：顶条读数（网速/CPU/内存/待处理）与时间刷新、全部展开。 */
watch(
  () => [
    heroDown.value,
    heroUp.value,
    heroUnit.value,
    topCpu.value,
    topMem.value,
    alertTotals.value.unacked,
    locale.value,
  ],
  () => {
    set_page_topbar({
      statusText: "",
      meta: [],
      metrics: [
        {
          key: "net",
          label: t("overview_ext.top_net"),
          value: `${heroDown.value}↓ ${heroUp.value}↑ ${heroUnit.value}`,
        },
        { key: "cpu", label: t("overview_ext.top_cpu"), value: topCpu.value },
        { key: "mem", label: t("overview_ext.top_mem"), value: topMem.value },
        {
          key: "pending",
          label: t("overview_ext.top_pending"),
          value: String(alertTotals.value.unacked),
        },
      ],
      actions: [
        {
          key: "expand",
          label: t("overview_ext.expand_all"),
          onClick: expandOverview,
        },
      ],
      refresh,
    });
  },
  { immediate: true },
);

onMounted(async () => {
  await refresh();
  tick = window.setInterval(load_live, 1000);
  statusTick = window.setInterval(load_status, 10_000);
  eventTick = window.setInterval(load_events, 30_000);
  panelTick = window.setInterval(load_panels, 30_000);
  // 电源采集间隔最短 30 秒，概览按 60 秒读一次足够，别把 NUT/smartctl 拖成轮询源。
  powerTick = window.setInterval(load_power, 60_000);
});

onBeforeUnmount(() => {
  clear_page_topbar();
  if (tick) window.clearInterval(tick);
  if (statusTick) window.clearInterval(statusTick);
  if (eventTick) window.clearInterval(eventTick);
  if (powerTick) window.clearInterval(powerTick);
  if (panelTick) window.clearInterval(panelTick);
});
</script>

<template>
  <n-flex vertical :wrap="false" class="pg-page pg-overview">
    <div class="ov-bar">
      <h1 class="ov-bar-t">{{ t("routes.dashboard") }}</h1>
      <span class="ov-bar-lede">{{ t("sysinfo.overview_lede") }}</span>
      <span class="sp" />
      <RouterLink
        class="ov-target-link"
        :to="{ name: 'routes.connect-dst' }"
        custom
        v-slot="{ href, navigate }"
      >
        <n-button text tag="a" :href="href" @click="navigate">
          {{ t("sysinfo.overview.open_targets") }}
        </n-button>
      </RouterLink>
      <n-button type="primary" size="small" @click="router.push(nextAction.to)">
        {{ nextAction.label }}
      </n-button>
      <PageFresh @refresh="refresh" />
    </div>
    <n-spin v-if="loading" :description="t('common.loading')" />
    <n-alert v-if="loadError" type="error" :bordered="false" class="ov-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refresh()">
        {{ t("common.retry") }}
      </button>
    </n-alert>
    <div class="ov-grid">
      <section class="ov-card ov-span-hero ov-hero">
        <div class="ov-card-h ov-hero-head">
          <div class="t">{{ heroWanTitle }}</div>
          <span class="n ov-hero-sub">{{ heroWanSub }}</span>
          <span class="sp"></span>
          <RouterLink v-if="heroWanTo" class="ov-hero-link" :to="heroWanTo"
            >{{ t("sysinfo.overview.hero_link") }} →</RouterLink
          >
        </div>
        <div class="ov-card-b">
          <div class="ov-hero-kv">
            <div class="kv">
              <span class="k">{{ t("sysinfo.overview.down") }}</span>
              <span class="v big"
                >{{ heroDown }}<em>{{ heroUnit }}</em></span
              >
            </div>
            <div class="kv">
              <span class="k">{{ t("sysinfo.overview.up") }}</span>
              <span class="v big"
                >{{ heroUp }}<em>{{ heroUnit }}</em></span
              >
            </div>
            <div class="kv">
              <span class="k">{{ t("overview_ext.hero_rtt") }}</span>
              <span class="v mid">{{ heroRtt }}<em>ms</em></span>
            </div>
            <div class="kv">
              <span class="k">{{ t("overview_ext.hero_loss") }}</span>
              <span class="v mid">{{ heroLoss }}<em>%</em></span>
            </div>
            <div class="kv">
              <span class="k">{{ t("overview_ext.hero_exit") }}</span>
              <span class="v mid"
                >{{ heroHosts
                }}<em v-if="heroHostsUnit">{{ heroHostsUnit }}</em></span
              >
            </div>
          </div>
          <BandwidthChart :samples="samples" />
          <div class="ov-cap ov-hero-foot">
            <span class="ov-hero-scope"
              ><span class="ov-dot is-mint"></span
              >{{ t("sysinfo.overview.band_scope") }}</span
            >
            <span class="ov-hero-drops"
              ><span class="ov-dot is-bad"></span>{{ heroDropsText }}</span
            >
          </div>
        </div>
      </section>

      <DeviceVitalsCard :power="powerHealth" :online-count="onlineDevices" />

      <OverviewEgressCard :rows="egressRows" />

      <OverviewClientsCard
        :rows="clientRows"
        :online="onlineDevices"
        :total="trafficTotal"
      />

      <OverviewAppsCard
        :cells="appCells"
        :running="appRunning"
        :known="appCells.length"
      />

      <OverviewIssuesCard
        :alerts="alerts"
        :unacked="alertTotals.unacked"
        :total="alertTotals.total"
        :critical="alertTotals.critical"
        :degraded="alertsDegraded"
      />

      <OverviewSplitCard
        :available="splitAvailable"
        :reason="splitReason"
        :segs="splitSegs"
        :hits="splitHits"
        :conns="insight?.totals?.connections ?? null"
        :rules="insight?.rules?.length ?? 0"
      />

      <OverviewChangesCard :rows="changeRows" :max="revisionMax" />
    </div>

    <div class="ov-more">
      <div class="ov-more-h">{{ t("overview_ext.more_title") }}</div>
      <OverviewStats
        :info="info"
        :service="service"
        :version-info="versionInfo"
        :metric-state="metricState"
        :degraded="degraded"
        :exit-name="exitName"
        :exit-subtitle="exitSubtitle"
        :exit-active="exitActive"
      />
      <div class="ov-grid">
        <section class="ov-card ov-io-card">
          <div class="ov-card-h">
            <div class="t">{{ t("sysinfo.overview.events") }}</div>
            <span class="n">{{ t("sysinfo.overview.events_note") }}</span>
            <span class="sp"></span>
          </div>
          <div class="ov-card-b">
            <RecentEvents :events="events" :wirings="wirings" :limit="3" />
          </div>
        </section>

        <section class="ov-card ov-io-card">
          <div class="ov-card-h">
            <div class="t">{{ t("sysinfo.overview.services") }}</div>
            <span class="n">{{ t("sysinfo.overview.services_note") }}</span>
            <span class="sp"></span>
          </div>
          <div class="ov-card-b">
            <ServicesHealth
              :wirings="wirings"
              :apps="apps"
              :panel-running="panelRunning"
              :panel-port="panelPort"
            />
          </div>
        </section>

        <PowerHealthSummary
          class="ov-span-1"
          :snapshot="powerHealth"
          :power-alerts="powerAlerts"
        />

        <section class="ov-card ov-span-1">
          <div class="ov-card-h">
            <div class="t">{{ t("sysinfo.overview.topology") }}</div>
            <span class="n">{{ t("sysinfo.overview.topology_note") }}</span>
            <span class="sp"></span>
          </div>
          <div class="ov-card-b">
            <ScopeTopology
              :scope="defaultScope"
              :wirings="wirings"
              :apps="apps"
            />
          </div>
        </section>
      </div>
    </div>
  </n-flex>
</template>

<style scoped>
.ov-target-link {
  flex: none;
}
@media (max-width: 600px) {
  .ov-target-link {
    display: none;
  }
}
</style>
