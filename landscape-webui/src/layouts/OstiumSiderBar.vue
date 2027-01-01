/** * 左栏 = 对象树（N2）。结构照定稿帧 `docs/design/v0/screens.html` 的 `.tree`
* 段：brand（L13）→ 内联筛选（类型下拉 + 实时搜索 + 计数，帧 p-rail-filter-*） *
→ 对象行（IC 徽标 + 名称 + 右缘读数）→ 底注（L42）。 * 尺寸全部走 --v0-rail-* /
--v0-row-tree 令牌（帧闸 frame:check 逐条对帧校验）。 * 过渡期兜底（用户
2026-12-28 认可）：底注下方一行「全部页面 ·N」，展开成现有页面清单； *
退场条件与 N72 内联筛选、高级筛选落点见 TODO.md。 */
<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { useMediaQuery } from "@vueuse/core";
import CopyRight from "@/components/CopyRight.vue";
import OstiumMark from "@/components/brand/OstiumMark.vue";
import { useAppsCatalog } from "@/stores/apps_catalog";
import {
  get_apps_readouts,
  get_status,
  type AppRuleReadouts,
} from "@/api/apps";
import { get_adguard_stats } from "@/api/platformAdguard";
import { get_mosquitto_subscriptions } from "@/api/platformMosquitto";
import { get_docker_container_summarys } from "@/api/docker";
import type { AppKind } from "@/api/apps";
import { useAppsRuntimeStore } from "@/stores/apps_runtime";
import { useLanDeviceStore } from "@/stores/lan_device";
import { useSysInfo } from "@/stores/systeminfo";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useLldpStore } from "@/stores/lldpNeighbors";
import { useTopologyPeerStore } from "@/stores/topologyPeers";
import { topology_node_count } from "@/lib/topology/node_count";
import { ifaces } from "@/api/network";
import { get_iface_stats } from "@/api/metric";
import {
  get_link_diagnostics,
  type LinkInterface,
} from "@/api/systemLinkDiagnostics";
import { get_all_wan_links } from "@/api/services/wan_link";
import {
  duplicate_ifindex,
  format_port_rate,
  iface_facts,
  port_reading,
  split_iface_rows,
} from "@/lib/rail/iface_rows";
import {
  BRIDGE_BADGE,
  LAN_BADGE,
  bridge_label,
  bridge_port_count,
  lan_label,
  pick_ipv4,
  wan_badge,
  wan_link_active,
  wan_reading,
} from "@/lib/rail/link_rows";
import { get_runtime_ip_addresses } from "@/api/services/ip_config";
import { list_alerts } from "@/api/systemAlerts";
import {
  download_config_revision,
  list_config_revisions,
  type ConfigRevisionMeta,
} from "@/api/systemConfigRevision";
import type { NetDev } from "@/lib/network/dev";
import type { IfaceRealtimeStat } from "@landscape-router/types/api/schemas";
import {
  appRouteOf,
  navigation,
  type NavigationItem,
} from "@/router/navigation";
import {
  APP_BADGE,
  RAIL_GROUPS,
  RAIL_NOTE_KEY,
  badgeOfIface,
  railRowMatches,
  type RailFilter,
  type RailGroup,
  type RailRow,
} from "@/router/object_tree";
import {
  finderItemMatches,
  finderStatusOf,
  type RailFinderItem,
  type RailFinderStatus,
} from "@/lib/rail/finder";

const props = defineProps<{ mobile: boolean }>();
const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const open = defineModel<boolean>("open", { default: false });

const wide = useMediaQuery("(min-width: 1200px)");
const expanded = computed(() => props.mobile || wide.value);

const appsCatalog = useAppsCatalog();
const appsRuntime = useAppsRuntimeStore();
const lanDevices = useLanDeviceStore();
const sysInfo = useSysInfo();
const updateStore = useSystemUpdateStore();
// 拓扑读数与拓扑页共用这两个 store：节点数必须是同一份数据、同一条构图规则。
const ifaceNodeStore = useIfaceNodeStore();
const lldpStore = useLldpStore();
const peerStore = useTopologyPeerStore();

/* ─────────────── 读数（取不到就是「未知」，不写 0、不写占位符） ─────────────── */

const ifaceList = ref<NetDev[]>([]);
const ifaceStats = ref<IfaceRealtimeStat[]>([]);
/** 硬件口事实的唯一来源：`link-diagnostics` 的 `physical` / 协商速率 / sysfs 差分吞吐。 */
const linkDiag = ref<LinkInterface[]>([]);
/** 链路行来自链路对象（WanLink），不再拿「zone=wan 的端口」冒充链路。 */
const wanLinks = ref<
  {
    id: string;
    name: string;
    isp?: string;
    rated_mbps?: number;
    link_chain_id?: number;
    attach_iface_name: string;
    active?: boolean;
  }[]
>([]);
/** LAN 行的运行时地址（`/services/ip/runtime-addresses/{iface}` 实读），按接口名索引。 */
const lanIps = ref<Record<string, string>>({});
const alarmUnacked = ref<number | null>(null);
const revisions = ref<ConfigRevisionMeta[]>([]);
const revisionsLoadFailed = ref(false);
/** 应用行读数（帧 L25–29）：一次请求就能拿到的才出，取不到就不显示读数。
 *  mihomo / sing-box 出内存（`GET /apps` 的 `resource.memory_bytes`，systemd 的 MemoryCurrent）、
 *  AdGuard 出拦截率（`/platform/adguard/stats`）、Mosquitto 出订阅数（`/platform/mosquitto/subscriptions`）、
 *  Tailscale 出对端数（`/apps/tailscale/status`）、Docker 出容器数（`/docker/containers`）。 */
const appRail = ref<Record<string, string>>({});
/** 规则三类（帧 L31–33）：`null` 表示没有启用的代理内核或配置读不到，此时整组不出数。 */
const ruleRail = ref<AppRuleReadouts | null>(null);

/** 速率只认 iface_stats（后端实时读数）；没采到就是未知。 */
const rateByIndex = computed(() => {
  const map = new Map<number, number>();
  for (const item of ifaceStats.value) {
    const stats = item.stats;
    if (!stats) continue;
    const total =
      (Number(stats.ingress_bps) || 0) + (Number(stats.egress_bps) || 0);
    map.set(Number(item.ifindex), total);
  }
  return map;
});

function formatBps(bps: number | undefined): string {
  // 没采到才是未知；采到 0 就是 0，不能把「没流量」写成「读不到」
  if (bps === undefined || !Number.isFinite(bps)) return "未知";
  if (bps >= 1e9) return `${(bps / 1e9).toFixed(bps >= 1e10 ? 0 : 1)}G↓`;
  if (bps >= 1e6) return `${(bps / 1e6).toFixed(bps >= 1e8 ? 0 : 1)}M↓`;
  if (bps >= 1e3) return `${(bps / 1e3).toFixed(0)}K↓`;
  return `${Math.round(bps)}↓`;
}

const uptimeDays = computed(() => {
  const secs = Number(sysInfo.router_status?.uptime ?? 0);
  return secs > 0 ? Math.floor(secs / 86400) : null;
});

const updateText = computed(() => {
  if (!updateStore.status) return "未知";
  if (updateStore.available) return t("routes.rail_update_ok");
  return t("routes.rail_update_latest");
});

function readingOf(row: RailRow): string {
  switch (row.reading) {
    case "iface-rate": {
      // 有 ifindex 的行直接用它；旧式 `wan1 / ifc3` 键按尾部序号取（兼容静态构造的行）
      const idx =
        row.ifindex ?? Number(String(row.key).replace(/^[^0-9]+/, ""));
      return formatBps(rateByIndex.value.get(idx));
    }
    case "iface-port": {
      // 帧 L21–23：硬件口读数是「协商速率 + 双工」，其次才是吞吐；两个来源都没有就不出数。
      const facts = ifaceFacts.value.find((f) => f.index === row.ifindex);
      if (!facts) return "";
      const r = port_reading(facts);
      if (r.kind === "link") {
        return r.duplex
          ? t("routes.rail_iface_link_duplex", {
              speed: r.speed,
              duplex: t(`routes.rail_duplex_${r.duplex}`),
            })
          : r.speed;
      }
      if (r.kind === "rate") return format_port_rate(r.bps);
      return "";
    }
    case "wan-link": {
      // 帧 L16–17：链路在跑给吞吐（`862↓`），没在跑给「待机」，在跑但没采到吞吐就不出数。
      const r = wan_reading(row.standby !== true, row.bps ?? null);
      if (r.kind === "standby") return t("routes.rail_wan_standby");
      if (r.kind === "rate") return formatBps(r.bps);
      return "";
    }
    case "lan-hosts":
      return t("routes.rail_hosts", { n: lanDevices.devices.length });
    case "bridge-ports":
      return t("routes.rail_bridge_ports", { n: row.ports ?? 0 });
    case "app-run": {
      // 先给帧里的那种读数（节点 / 容器），拿不到才退回运行态
      const extra = appRail.value[row.appKind ?? ""];
      if (extra) return extra;
      return appsRuntime.isRunning(row.appKind ?? "")
        ? t("routes.rail_app_on")
        : t("routes.rail_app_off");
    }
    case "alerts":
      return alarmUnacked.value === null
        ? ""
        : t("routes.rail_alerts", { n: alarmUnacked.value });
    case "backups":
      return revisionsLoadFailed.value
        ? ""
        : t("routes.rail_backups", { n: revisions.value.length });
    case "update":
      return updateText.value;
    case "uptime":
      return uptimeDays.value === null
        ? ""
        : t("routes.rail_uptime", { n: uptimeDays.value });
    case "rules": {
      // 帧 L31–33 是规则三类条数（直连 / 代理 / 阻断）。一次 `/apps/readouts` 拿三类，
      // 「主出口内核是谁」由后端按帧的应用序位选一次，前端不自己再排一遍。
      // 没有启用的代理内核、或配置文件读不到时整组不出数——0 条是合法事实，不能拿它冒充读不到。
      const counts = ruleRail.value;
      if (!counts) return "";
      if (row.key === "rule-direct") return String(counts.direct);
      if (row.key === "rule-proxy") return String(counts.proxy);
      if (row.key === "rule-block") return String(counts.block);
      return "";
    }
    case "nodes": {
      // 帧 L40 是「9 节点」。数与画布同源：同一份 store、同一条构图规则
      // （`lib/topology/node_count.ts` 说明核心块何时存在）。接口还没读到时不出数——
      // 那时画布本身也是空的。
      if (ifaceNodeStore.loadState !== "ready") return "";
      const nodes = topology_node_count(
        ifaceNodeStore.visible_net_devs.length,
        peerStore.peers.length,
      );
      // 画布一个节点都没有时不出数：0 个节点是「没读到」，不是一条事实。
      if (nodes <= 0) return "";
      return t("routes.rail_nodes", { n: nodes });
    }
    default:
      return "";
  }
}

/* ─────────────── 动态行：对象实例来自后端 ─────────────── */

const isBridge = (d: NetDev) => String(d.dev_kind) === "bridge";

/** 硬件口事实：成员判据只认 `link-diagnostics.physical`，不在这里另排一套名字规则。 */
const ifaceFacts = computed(() => iface_facts(ifaceList.value, linkDiag.value));

/** 两组的切分：链路行来自 WanLink，物理口行是「硬件口 − 已被链路占用的口」。 */
const ifaceSplit = computed(() =>
  split_iface_rows(wanLinks.value, ifaceFacts.value),
);

const wanRows = computed<RailRow[]>(() =>
  ifaceSplit.value.wan.map((slot, i) => {
    // 吞吐与端口行同源（`link-diagnostics` 的 sysfs 差分），在跑才谈吞吐；
    // 没在跑的链路是「待机」，不给数字。
    const facts = slot.facts;
    const bps =
      facts && facts.rx_bps !== null && facts.tx_bps !== null
        ? facts.rx_bps + facts.tx_bps
        : (facts?.rx_bps ?? facts?.tx_bps ?? null);
    const active = slot.link?.active !== false;
    return {
      key: slot.key,
      ifindex: slot.ifindex,
      label: slot.label,
      badge: wan_badge(slot.link?.link_chain_id, i + 1),
      // 帧 L16–17 的 WAN 行是链路对象，落它的家页（T2 清单，帧 f-t2）
      name: "routes.links",
      reading: "wan-link" as const,
      bps,
      standby: !active,
      filter: "link" as const,
      frame: "L16–17 WAN 行",
    };
  }),
);

/** 帧 L18：`LAN 192.168.10.1 / 34 台`——地址是运行时地址，台数是设备目录条数。 */
const lanRows = computed<RailRow[]>(() =>
  ifaceList.value
    .filter((d) => isBridge(d) && String(d.zone_type) === "lan")
    .map((d) => ({
      key: "lan" + d.index,
      label: lan_label(lanIps.value[d.name]),
      badge: LAN_BADGE,
      name: "routes.lan-devices",
      reading: "lan-hosts" as const,
      filter: "link" as const,
      frame: "L18 LAN 行",
    })),
);

/** 帧 L19：`br-lan 桥接 / 4 口`——口数是挂在桥下面的接口数，与接口页同源。 */
const bridgeRows = computed<RailRow[]>(() =>
  ifaceList.value
    .filter((d) => isBridge(d) && String(d.zone_type) === "lan")
    .map((d) => ({
      key: "br" + d.index,
      ifindex: d.index,
      label: bridge_label(d.name),
      badge: BRIDGE_BADGE,
      name: "routes.net-settings",
      // 桥是对象：落接口清单并定位到这张桥（同一路由的另一行是接口行，不比查询串会点谁亮谁错）
      query: { iface: d.name },
      reading: "bridge-ports" as const,
      ports: bridge_port_count(d.index, ifaceList.value),
      filter: "link" as const,
      frame: "L19 桥接行",
    })),
);

const ifaceRows = computed<RailRow[]>(() =>
  ifaceSplit.value.port.map((slot, i) => ({
    key: slot.key,
    ifindex: slot.ifindex,
    label: slot.label,
    badge: badgeOfIface(slot.facts?.name ?? slot.label, i + 1),
    name: "routes.net-settings",
    // 落接口清单并定位到这张口；`label` 带「· 2.5G」后缀，查询串只认接口名
    query: { iface: slot.facts?.name ?? slot.label },
    reading: "iface-port",
    filter: "device",
    frame: "L21–23 接口行",
  })),
);

/** 同一对象不许在左栏出现两次（N63 那种「两处各补一行」的缺陷，靠这条闸拦）。 */
const duplicatedIface = computed(() =>
  duplicate_ifindex([
    ...wanRows.value,
    ...bridgeRows.value,
    ...ifaceRows.value,
  ]),
);

const appRows = computed<RailRow[]>(() =>
  appsCatalog.enabledKinds.flatMap((kind) => {
    const name = appRouteOf(kind);
    if (!name) return [];
    return [
      {
        key: "app-" + kind,
        label: kind,
        badge: APP_BADGE[kind] ?? kind.slice(0, 2),
        name,
        reading: "app-run" as const,
        appKind: kind as AppKind,
        filter: "app" as const,
        frame: "L25–29 应用行",
      },
    ];
  }),
);

/** 组标题「应用 · 运行 N」的 N：与行内运行态同一个判据（appsRuntime.isRunning），不另算一套。 */
const appsRunningCount = computed(
  () =>
    appRows.value.filter((r) => appsRuntime.isRunning(r.appKind ?? "")).length,
);

function rowsOf(group: RailGroup): RailRow[] {
  if (group.dynamic === "link")
    return [...wanRows.value, ...lanRows.value, ...bridgeRows.value];
  if (group.dynamic === "iface") return ifaceRows.value;
  if (group.dynamic === "app") return appRows.value;
  return group.rows ?? [];
}

/* ─────────────── 左栏内联筛选：类型下拉 + 实时搜索（帧 p-rail-filter-*） ─────────────── */

const filter = ref<"all" | RailFilter>("all");
const railSearch = ref("");
const typeMenuOpen = ref(false);
const railRoot = ref<HTMLElement | null>(null);

const TYPE_KEYS: { value: "all" | RailFilter; labelKey: string }[] = [
  { value: "all", labelKey: "routes.rail_type_all" },
  { value: "link", labelKey: "routes.rail_link" },
  { value: "device", labelKey: "routes.rail_device" },
  { value: "policy", labelKey: "routes.rail_type_policy" },
  { value: "app", labelKey: "routes.rail_app" },
  { value: "service", labelKey: "routes.rail_type_service" },
];

const allRows = computed(() => RAIL_GROUPS.flatMap((g) => rowsOf(g)));
const counts = computed(() => ({
  all: allRows.value.length,
  link: allRows.value.filter((r) => r.filter === "link").length,
  device: allRows.value.filter((r) => r.filter === "device").length,
  policy: allRows.value.filter((r) => r.filter === "policy").length,
  app: allRows.value.filter((r) => r.filter === "app").length,
  service: allRows.value.filter((r) => r.filter === "service").length,
}));
const typeOptions = computed(() =>
  TYPE_KEYS.map((opt) => ({ ...opt, count: counts.value[opt.value] })),
);
const activeTypeLabel = computed(() =>
  t(
    TYPE_KEYS.find((opt) => opt.value === filter.value)?.labelKey ??
      TYPE_KEYS[0].labelKey,
  ),
);

function rowSearchText(row: RailRow): string {
  return [
    row.labelKey ? t(row.labelKey) : "",
    row.label ?? "",
    row.badge,
    readingOf(row),
  ]
    .join(" ")
    .toLowerCase();
}

function rowMatches(row: RailRow): boolean {
  if (filter.value !== "all" && row.filter !== filter.value) return false;
  const q = railSearch.value.trim().toLowerCase();
  if (!q) return true;
  return rowSearchText(row).includes(q);
}

const visibleGroups = computed(() =>
  RAIL_GROUPS.map((g) => ({
    ...g,
    rows: rowsOf(g).filter(rowMatches),
  })).filter((g) => g.rows.length > 0),
);
const resultCount = computed(() =>
  visibleGroups.value.reduce((sum, g) => sum + g.rows.length, 0),
);

function typeLabelKeyOf(value?: RailFilter): string {
  return (
    TYPE_KEYS.find((opt) => opt.value === value)?.labelKey ??
    "routes.rail_type_service"
  );
}

/* ─────────────── 高级筛选（帧 p-finder-*）：只列对象，不列页面 ─────────────── */

const STATUS_KEYS: { value: RailFinderStatus; labelKey: string }[] = [
  { value: "active", labelKey: "routes.rail_finder_status_active" },
  { value: "standby", labelKey: "routes.rail_finder_status_standby" },
  { value: "error", labelKey: "routes.rail_finder_status_error" },
  { value: "stopped", labelKey: "routes.rail_finder_status_stopped" },
];

const finderOpen = ref(false);
const finderQuery = ref("");
const finderType = ref<"all" | RailFilter>("all");
const finderStatus = ref<"all" | RailFinderStatus>("all");
const finderActive = ref(0);
const finderInput = ref<HTMLInputElement | null>(null);

const finderItems = computed<RailFinderItem[]>(() =>
  RAIL_GROUPS.flatMap((g) =>
    rowsOf(g)
      .filter((row) => !row.action && !!row.name)
      .map((row) => {
        const failed = row.filter === "app" && !!appsCatalog.error;
        const running =
          row.filter === "app" && !!row.appKind
            ? appsRuntime.isRunning(row.appKind)
            : false;
        const status = finderStatusOf(row, running, failed);
        const searchText = [
          row.labelKey ? t(row.labelKey) : "",
          row.label ?? "",
          row.badge,
          readingOf(row),
          t(g.labelKey),
          t(typeLabelKeyOf(row.filter)),
          t(
            STATUS_KEYS.find((s) => s.value === status)?.labelKey ??
              STATUS_KEYS[0].labelKey,
          ),
        ]
          .join(" ")
          .toLowerCase();
        return {
          key: row.key,
          groupKey: g.key,
          groupLabelKey: g.labelKey,
          row,
          status,
          searchText,
        };
      }),
  ),
);

const finderTypeCounts = computed<Record<"all" | RailFilter, number>>(() => ({
  all: finderItems.value.length,
  link: finderItems.value.filter((it) => it.row.filter === "link").length,
  device: finderItems.value.filter((it) => it.row.filter === "device").length,
  policy: finderItems.value.filter((it) => it.row.filter === "policy").length,
  app: finderItems.value.filter((it) => it.row.filter === "app").length,
  service: finderItems.value.filter((it) => it.row.filter === "service").length,
}));

const finderStatusCounts = computed<Record<"all" | RailFinderStatus, number>>(
  () => ({
    all: finderItems.value.length,
    active: finderItems.value.filter((it) => it.status === "active").length,
    standby: finderItems.value.filter((it) => it.status === "standby").length,
    error: finderItems.value.filter((it) => it.status === "error").length,
    stopped: finderItems.value.filter((it) => it.status === "stopped").length,
  }),
);

const finderFilteredGroups = computed(() =>
  RAIL_GROUPS.map((g) => ({
    key: g.key,
    labelKey: g.labelKey,
    items: finderItems.value.filter(
      (it) =>
        it.groupKey === g.key &&
        finderItemMatches(
          it,
          finderType.value,
          finderStatus.value,
          finderQuery.value,
        ),
    ),
  })).filter((g) => g.items.length > 0),
);

const finderFlat = computed(() =>
  finderFilteredGroups.value.flatMap((g) => g.items),
);
const finderActiveItem = computed(
  () => finderFlat.value[finderActive.value] ?? null,
);
const finderIsFiltered = computed(
  () =>
    finderType.value !== "all" ||
    finderStatus.value !== "all" ||
    finderQuery.value.trim() !== "",
);

function statusLabelKey(status: RailFinderStatus): string {
  return (
    STATUS_KEYS.find((s) => s.value === status)?.labelKey ??
    STATUS_KEYS[0].labelKey
  );
}

function openFinder() {
  typeMenuOpen.value = false;
  finderOpen.value = true;
  void nextTick(() => finderInput.value?.focus());
}

function closeFinder() {
  finderOpen.value = false;
}

function clearFinder() {
  finderQuery.value = "";
  finderType.value = "all";
  finderStatus.value = "all";
}

function setFinderActive(item: RailFinderItem) {
  const idx = finderFlat.value.findIndex((it) => it.key === item.key);
  if (idx >= 0) finderActive.value = idx;
}

function openFinderItem(item: RailFinderItem) {
  closeFinder();
  openRow(item.row);
}

function onFinderKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.preventDefault();
    closeFinder();
    return;
  }
  if (!finderFlat.value.length) return;
  if (e.key === "ArrowDown") {
    e.preventDefault();
    finderActive.value = (finderActive.value + 1) % finderFlat.value.length;
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    finderActive.value =
      (finderActive.value - 1 + finderFlat.value.length) %
      finderFlat.value.length;
  } else if (e.key === "Enter") {
    e.preventDefault();
    if (finderActiveItem.value) openFinderItem(finderActiveItem.value);
  }
}

watch([finderQuery, finderType, finderStatus], () => {
  finderActive.value = 0;
});

function chooseType(value: "all" | RailFilter) {
  filter.value = value;
  typeMenuOpen.value = false;
}

function closeTypeMenuOnOutside(e: MouseEvent) {
  if (!typeMenuOpen.value) return;
  if (railRoot.value && !railRoot.value.contains(e.target as Node)) {
    typeMenuOpen.value = false;
  }
}

function closeTypeMenuOnEsc(e: KeyboardEvent) {
  if (e.key === "Escape") typeMenuOpen.value = false;
}

/* ─────────────── 选中态与跳转 ─────────────── */

const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

/** 帧 L25 只有一行是 on 态。判据在 `object_tree.railRowMatches` 里，组件只取第一次命中
 *  （固件/关于两行同落 `/about`；规则三行虽同名但各带 `params.scope`，按参数区分）。 */
const onKey = computed(() => {
  const hit = allRows.value.find((r) =>
    railRowMatches(
      r,
      String(route.name),
      route.params,
      activeMenu.value,
      route.query,
    ),
  );
  return hit?.key ?? null;
});

function isOn(row: RailRow): boolean {
  return row.key === onKey.value;
}

function openRow(row: RailRow) {
  open.value = false;
  if (row.action === "export-config") {
    void exportConfig();
    return;
  }
  if (row.name)
    router.push({ name: row.name, params: row.params, query: row.query });
}

/** 帧「导出配置」= 取最近一份配置版本下载；没有版本就不动，并给出原因。 */
async function exportConfig() {
  if (!revisions.value.length) {
    window.$message?.warning(t("routes.rail_export_none"));
    return;
  }
  const latest = revisions.value[0];
  try {
    await download_config_revision(latest);
  } catch {
    window.$message?.error(t("routes.rail_export_fail"));
  }
}

/* ─────────────── 过渡期兜底：全部页面 ─────────────── */

const view = ref<"tree" | "all">("tree");
const pageGroups = computed<NavigationItem[]>(() =>
  navigation.filter((g) => g.children?.length || g.name),
);

function openPage(name: string) {
  open.value = false;
  view.value = "tree";
  router.push({ name });
}

/* ─────────────── 数据装载 ─────────────── */

/** 应用行读数：只在应用启用时才问，取不到就让那一行退回运行态，不写「未知」。
 *
 *  内存（帧 L25「86MB」）不加新接口：`GET /apps` 的 `resource.memory_bytes` 就是 systemd
 *  的 `MemoryCurrent`，服务跑着才有值、没跑是 null。再加一个「内核自报内存」的口子，
 *  两处数字必然不一样，界面还得回答「到底看哪个」。
 *  只对代理内核取内存：AdGuard 行要的是拦截率、Mosquitto 行要的是订阅数，同一个
 *  `resource` 也覆盖这两个服务，不设边界就会把它们的行写成 MB。 */
const MEMORY_KINDS: AppKind[] = ["mihomo", "sing-box"];

async function loadAppReadings() {
  const kinds = appsCatalog.enabledKinds;

  for (const app of appsCatalog.apps) {
    if (!MEMORY_KINDS.includes(app.kind)) continue;
    const bytes = app?.resource?.memory_bytes;
    if (typeof bytes !== "number" || bytes <= 0) continue;
    appRail.value = {
      ...appRail.value,
      [app.kind]: t("routes.rail_app_mem", {
        n: Math.round(bytes / (1024 * 1024)),
      }),
    };
  }

  if (kinds.includes("adguard")) {
    void get_adguard_stats()
      .then((s) => {
        // `available` 为假是「这台机器读不到」（老装实例没留密码、服务没跑），
        // 此时让这一行退回运行态，不拿 0% 冒充「一条没拦」。
        if (!s?.available || s.blocked_percent === null) return;
        appRail.value = {
          ...appRail.value,
          adguard: t("routes.rail_app_blocked", { n: s.blocked_percent }),
        };
      })
      .catch(() => undefined);
  }

  if (kinds.includes("mosquitto")) {
    void get_mosquitto_subscriptions()
      .then((s) => {
        if (!s?.available || typeof s.count !== "number") return;
        appRail.value = {
          ...appRail.value,
          mosquitto: t("routes.rail_app_subs", { n: s.count }),
        };
      })
      .catch(() => undefined);
  }

  if (kinds.includes("tailscale")) {
    void get_status("tailscale")
      .then((s) => {
        const n = s?.tailscale?.peer_count;
        if (typeof n === "number") {
          appRail.value = {
            ...appRail.value,
            tailscale: t("routes.rail_app_peers", { n }),
          };
        }
      })
      .catch(() => undefined);
  }
  if (kinds.includes("docker")) {
    void get_docker_container_summarys()
      .then((list) => {
        if (!Array.isArray(list)) return;
        appRail.value = {
          ...appRail.value,
          docker: t("routes.rail_app_containers", { n: list.length }),
        };
      })
      .catch(() => undefined);
  }
}

/**
 * LAN 行的地址：只对本机 zone=lan 的桥问运行时地址，拿 netlink 实读的 IPv4。
 * 地址每次随对象清单一起刷（与端口读数同一次 15s 节拍），读不到就只留 `LAN`，不编地址。
 */
async function loadLanIps() {
  const bridges = ifaceList.value
    .filter((d) => isBridge(d) && String(d.zone_type) === "lan")
    .map((d) => d.name);
  if (bridges.length === 0) return;
  const settled = await Promise.all(
    bridges.map((name) =>
      get_runtime_ip_addresses(name)
        .then((addrs) => [name, pick_ipv4(addrs)] as const)
        .catch(() => [name, null] as const),
    ),
  );
  const next: Record<string, string> = {};
  for (const [name, ip] of settled) {
    if (ip) next[name] = ip;
  }
  lanIps.value = next;
}

async function loadObjects() {
  const [list, statsResp, alertResp, diag, wan] = await Promise.all([
    ifaces().catch(() => null),
    get_iface_stats().catch(() => null),
    list_alerts({ unacked: true, limit: 1 }).catch(() => null),
    // 只读 sysfs：左栏是常驻组件，不能每次刷新都起一排 ethtool 进程。
    get_link_diagnostics({ ethtool: false }).catch(() => null),
    get_all_wan_links().catch(() => null),
  ]);
  if (list) ifaceList.value = list;
  if (statsResp) ifaceStats.value = statsResp;
  alarmUnacked.value = alertResp ? Number(alertResp.unacked ?? 0) : null;
  linkDiag.value = diag?.interfaces ?? [];
  wanLinks.value = (wan ?? []).map((l) => ({
    id: l.id,
    name: l.name,
    isp: l.isp,
    rated_mbps: l.rated_mbps,
    link_chain_id: l.link_chain_id,
    attach_iface_name: l.attach_iface_name,
    // 「在跑 / 待机」与后端 `WanLinkConfig::active()` 同一口径
    active: wan_link_active(l),
  }));
  void loadLanIps();

  try {
    const rev = await list_config_revisions();
    revisions.value = rev.revisions ?? [];
    revisionsLoadFailed.value = false;
  } catch {
    revisionsLoadFailed.value = true;
  }

  void appsCatalog
    .LOAD()
    .then(() => loadAppReadings())
    .catch(() => undefined);
  void appsRuntime.LOAD();
  void lanDevices.UPDATE_INFO().catch(() => undefined);
  void sysInfo.UPDATE_INFO().catch(() => undefined);
  void updateStore.ensureFresh().catch(() => undefined);

  // 规则三类：一次请求，主出口内核由后端按帧序选，前端不重复实现这条选择。
  void get_apps_readouts()
    .then((resp) => {
      ruleRail.value = resp?.rules ?? null;
    })
    .catch(() => undefined);

  // 拓扑读数：和拓扑页共用 store。已经读过就不再重复拉那一串接口。
  // 代价是首次进面板会多问一次 `ifaces()`（本函数上面已经拉过一份）；为了「同一个数
  // 只能有一个算法」这个前提，宁可多这一次请求：拿侧栏自己那份 ifaceList 再算一遍，
  // 就等于把画布的构图规则抄到第二处。
  if (ifaceNodeStore.loadState !== "ready") {
    void ifaceNodeStore.UPDATE_INFO().catch(() => undefined);
  }
  void lldpStore.UPDATE_INFO();
}

let rateTimer: number | undefined;
let portTimer: number | undefined;

onMounted(() => {
  void loadObjects();
  document.addEventListener("click", closeTypeMenuOnOutside);
  document.addEventListener("keydown", closeTypeMenuOnEsc);
  // 速率是唯一需要持续刷的读数：5s 一次，只问 iface_stats 一个接口
  rateTimer = window.setInterval(() => {
    if (document.hidden) return;
    void get_iface_stats()
      .then((s) => {
        ifaceStats.value = s;
      })
      .catch(() => undefined);
  }, 5000);
  // 端口读数按后端 15s 采样窗口走，跟着它刷；只读 sysfs，不开 ethtool。
  portTimer = window.setInterval(() => {
    if (document.hidden) return;
    void get_link_diagnostics({ ethtool: false })
      .then((d) => {
        linkDiag.value = d?.interfaces ?? [];
      })
      .catch(() => undefined);
    void loadLanIps();
  }, 15000);
});

onBeforeUnmount(() => {
  document.removeEventListener("click", closeTypeMenuOnOutside);
  document.removeEventListener("keydown", closeTypeMenuOnEsc);
  if (rateTimer) window.clearInterval(rateTimer);
  if (portTimer) window.clearInterval(portTimer);
});

// DEV 里同一网口出现两行立刻喊一声；产物里这条闸由 lib/rail 的单测兜（值闸看不见它）。
watch(duplicatedIface, (dups) => {
  if (import.meta.env.DEV && dups.length) {
    console.warn(`[rail] 同一网口出现两行：ifindex ${dups.join(", ")}`);
  }
});

// 换页只重读一次对象清单（折叠状态不再随换页清空——N2 判据要求跨页保持）
watch(
  () => route.fullPath,
  () => {
    if (!expanded.value) return;
    void get_iface_stats()
      .then((s) => {
        ifaceStats.value = s;
      })
      .catch(() => undefined);
  },
);
</script>

<template>
  <div
    v-if="mobile"
    class="rail-scrim"
    :class="{ show: open }"
    aria-hidden="true"
    @click="open = false"
  />

  <nav
    ref="railRoot"
    class="m3-rail rt-rail"
    id="primary-navigation"
    tabindex="-1"
    :class="{
      'is-expanded': expanded,
      'is-compact': !expanded,
      'is-mobile': mobile,
      'is-open': mobile && open,
    }"
    :inert="mobile && !open"
    :aria-label="t('common.main_nav')"
  >
    <div class="rt-brand">
      <div class="rt-brand__mark" aria-hidden="true"><OstiumMark /></div>
      <div v-if="expanded" class="rt-brand__text">
        <strong>Ostium</strong>
      </div>
      <button
        v-if="mobile"
        class="rail-toggle rt-close"
        :aria-label="t('common.close_nav')"
        @click="open = false"
      >
        ×
      </button>
    </div>

    <div v-if="expanded && view === 'tree'" class="rt-filter">
      <div class="rt-filter__row">
        <button
          type="button"
          class="rt-fsel"
          :class="{ 'is-on': filter !== 'all' }"
          role="combobox"
          :aria-expanded="typeMenuOpen"
          aria-haspopup="listbox"
          :aria-label="t('routes.rail_type_label')"
          @click.stop="typeMenuOpen = !typeMenuOpen"
        >
          <span class="rt-fsel__txt">{{ activeTypeLabel }}</span>
          <svg
            viewBox="0 0 12 12"
            width="12"
            height="12"
            fill="none"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="M3 4.5 6 7.5 9 4.5" />
          </svg>
        </button>
        <label class="rt-fsearch">
          <svg
            viewBox="0 0 16 16"
            width="13"
            height="13"
            fill="none"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            aria-hidden="true"
          >
            <circle cx="7" cy="7" r="4.2" />
            <path d="M10.3 10.3 14 14" />
          </svg>
          <input
            v-model="railSearch"
            type="search"
            :placeholder="t('routes.rail_search_ph')"
            :aria-label="t('routes.rail_search_ph')"
          />
        </label>
      </div>
      <div
        v-if="typeMenuOpen"
        class="rt-fmenu"
        role="listbox"
        :aria-label="t('routes.rail_type_label')"
      >
        <button
          v-for="opt in typeOptions"
          :key="opt.value"
          type="button"
          class="rt-fmi"
          :class="{ 'is-on': filter === opt.value }"
          role="option"
          :aria-selected="filter === opt.value"
          @click.stop="chooseType(opt.value)"
        >
          <span>{{ t(opt.labelKey) }}</span>
          <span class="rt-fmi__c">{{ opt.count }}</span>
        </button>
      </div>
      <div class="rt-fmeta">
        <span class="rt-fcount">
          {{ t("routes.rail_count", { n: resultCount, m: counts.all }) }}
        </span>
        <button
          type="button"
          class="rt-fadv"
          :class="{ 'is-on': finderOpen }"
          :aria-expanded="finderOpen"
          @click="openFinder"
        >
          <svg
            viewBox="0 0 16 16"
            width="12"
            height="12"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            aria-hidden="true"
          >
            <path d="M2 4h4M8 4h6M2 8h8M12 8h2M2 12h2M6 12h8" />
          </svg>
          {{ t("routes.rail_adv_filter") }}
        </button>
      </div>
    </div>

    <div class="rt-scroll">
      <template v-if="view === 'tree'">
        <div v-for="group in visibleGroups" :key="group.key" class="rt-group">
          <div v-if="expanded" class="rt-grp">
            {{ t(group.labelKey) }}
            <span v-if="group.key === 'apps'">{{
              appsCatalog.loaded ? appsRunningCount : "—"
            }}</span>
            <span
              v-if="group.key === 'apps' && appsCatalog.error"
              class="rt-err"
              :title="appsCatalog.error"
              >未取到</span
            >
          </div>
          <button
            v-for="row in group.rows"
            :key="row.key"
            class="rt-obj"
            :class="{ 'is-on': isOn(row) }"
            :aria-current="isOn(row) ? 'page' : undefined"
            :title="row.labelKey ? t(row.labelKey) : row.label"
            @click="openRow(row)"
          >
            <span class="rt-badge">{{ row.badge }}</span>
            <span v-if="expanded" class="rt-nm">
              {{ row.labelKey ? t(row.labelKey) : row.label }}
            </span>
            <span
              v-if="expanded && row.reading && readingOf(row)"
              class="rt-val"
              >{{ readingOf(row) }}</span
            >
          </button>
        </div>

        <p v-if="expanded && !visibleGroups.length" class="rt-empty">
          {{
            allRows.length
              ? t("routes.rail_search_empty")
              : t("routes.rail_empty")
          }}
        </p>
      </template>

      <template v-else>
        <div class="rt-grp">{{ t("routes.rail_all_pages") }}</div>
        <template v-for="group in pageGroups" :key="group.name">
          <div v-if="group.children?.length" class="rt-grp rt-grp--sub">
            {{ t(group.name) }}
          </div>
          <button
            v-for="item in group.children?.length ? group.children : [group]"
            :key="item.name"
            class="rt-obj"
            :class="{ 'is-on': String(item.name) === activeMenu }"
            @click="openPage(item.name)"
          >
            <span class="rt-badge rt-badge--dot">{{
              t(item.name).slice(0, 2)
            }}</span>
            <span class="rt-nm">{{ t(item.name) }}</span>
          </button>
        </template>
      </template>
    </div>

    <div class="rt-foot">
      <template v-if="expanded">
        <p class="rt-note">{{ t(RAIL_NOTE_KEY) }}</p>
        <button
          class="rt-allbtn"
          @click="view = view === 'tree' ? 'all' : 'tree'"
        >
          {{
            view === "tree"
              ? t("routes.rail_all_pages_n", { n: counts.all })
              : t("routes.rail_back_tree")
          }}
        </button>
      </template>
      <CopyRight v-if="mobile" :icon="true" />
    </div>
  </nav>

  <Teleport to="body">
    <div
      v-if="finderOpen"
      class="rt-finder-scrim"
      role="presentation"
      @click.self="closeFinder"
    >
      <div
        class="rt-finder"
        role="dialog"
        aria-modal="true"
        :aria-label="t('routes.rail_finder_title')"
        @keydown="onFinderKeydown"
      >
        <div class="rt-finder__h">
          <div class="rt-finder__title">
            {{ t("routes.rail_finder_title") }}
          </div>
          <label class="rt-finder__search">
            <svg
              viewBox="0 0 16 16"
              width="15"
              height="15"
              fill="none"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              aria-hidden="true"
            >
              <circle cx="7" cy="7" r="4.2" />
              <path d="M10.3 10.3 14 14" />
            </svg>
            <input
              ref="finderInput"
              v-model="finderQuery"
              type="search"
              :placeholder="t('routes.rail_finder_ph')"
              :aria-label="t('routes.rail_finder_ph')"
            />
          </label>
          <button type="button" class="rt-finder__esc" @click="closeFinder">
            {{ t("routes.rail_finder_esc") }}
          </button>
        </div>

        <div class="rt-finder__body">
          <aside class="rt-finder__side">
            <div class="rt-finder__sec">
              <div class="rt-finder__ft">{{ t("routes.rail_type_label") }}</div>
              <div class="rt-finder__chips">
                <button
                  v-for="opt in TYPE_KEYS"
                  :key="opt.value"
                  type="button"
                  class="rt-fchip"
                  :class="{ 'is-on': finderType === opt.value }"
                  :aria-pressed="finderType === opt.value"
                  @click="finderType = opt.value"
                >
                  {{ t(opt.labelKey) }} {{ finderTypeCounts[opt.value] }}
                </button>
              </div>
            </div>
            <div class="rt-finder__sec">
              <div class="rt-finder__ft">
                {{ t("routes.rail_finder_status") }}
              </div>
              <div class="rt-finder__chips">
                <button
                  type="button"
                  class="rt-fchip"
                  :class="{ 'is-on': finderStatus === 'all' }"
                  :aria-pressed="finderStatus === 'all'"
                  @click="finderStatus = 'all'"
                >
                  {{ t("routes.rail_type_all") }} {{ finderStatusCounts.all }}
                </button>
                <button
                  v-for="opt in STATUS_KEYS"
                  :key="opt.value"
                  type="button"
                  class="rt-fchip"
                  :class="{ 'is-on': finderStatus === opt.value }"
                  :aria-pressed="finderStatus === opt.value"
                  @click="finderStatus = opt.value"
                >
                  {{ t(opt.labelKey) }} {{ finderStatusCounts[opt.value] }}
                </button>
              </div>
            </div>
            <div class="rt-finder__sec">
              <div class="rt-finder__ft">{{ t("routes.rail_finder_how") }}</div>
              <p class="rt-finder__help">{{ t("routes.rail_finder_help") }}</p>
            </div>
          </aside>

          <div class="rt-finder__list">
            <template v-if="finderFlat.length">
              <template v-for="group in finderFilteredGroups" :key="group.key">
                <div class="rt-finder__grp">{{ t(group.labelKey) }}</div>
                <button
                  v-for="item in group.items"
                  :key="item.key"
                  type="button"
                  class="rt-frow"
                  :class="{ 'is-active': finderActiveItem?.key === item.key }"
                  @mouseenter="setFinderActive(item)"
                  @click="openFinderItem(item)"
                >
                  <span class="rt-fic">{{ item.row.badge }}</span>
                  <span class="rt-fnm">{{
                    item.row.labelKey ? t(item.row.labelKey) : item.row.label
                  }}</span>
                  <span class="rt-fmeta2">
                    {{ t(item.groupLabelKey) }} ·
                    {{ t(typeLabelKeyOf(item.row.filter)) }}
                  </span>
                  <span class="rt-fst">
                    <span class="rt-fdot" :class="`is-${item.status}`"></span>
                    {{ t(statusLabelKey(item.status)) }}
                  </span>
                  <span class="rt-frv">{{
                    item.row.reading ? readingOf(item.row) : ""
                  }}</span>
                </button>
              </template>
            </template>
            <div v-else class="rt-fempty">
              <div class="rt-fempty__t">
                {{ t("routes.rail_finder_empty") }}
              </div>
              <div>
                {{
                  t("routes.rail_finder_empty_desc", {
                    type: t(
                      typeLabelKeyOf(
                        finderType === "all" ? undefined : finderType,
                      ),
                    ),
                    status:
                      finderStatus === "all"
                        ? t("routes.rail_type_all")
                        : t(statusLabelKey(finderStatus)),
                  })
                }}
              </div>
              <button type="button" class="rt-fempty__btn" @click="clearFinder">
                {{ t("routes.rail_finder_clear") }}
              </button>
            </div>
          </div>
        </div>

        <div class="rt-finder__f">
          <span>
            {{
              t("routes.rail_finder_foot", {
                n: finderFlat.length,
                m: finderItems.length,
              })
            }}
            ·
            {{
              finderIsFiltered
                ? t("routes.rail_finder_filtered")
                : t("routes.rail_finder_unfiltered")
            }}
          </span>
          <span class="rt-finder__hint">
            {{ t("routes.rail_finder_hint") }}
          </span>
        </div>
      </div>
    </div>
  </Teleport>
</template>
