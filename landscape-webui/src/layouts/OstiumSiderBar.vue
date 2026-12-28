/**
 * 左栏 = 对象树（N2）。结构照定稿帧 `docs/design/v0/screens.html` 的 `.tree` 段：
 *   brand（L13）→ 4 枚筛选 chip（L14）→ 6 组（L15/20/24/30/34/39）
 *   → 对象行（IC 徽标 + 名称 + 右缘读数，L16–41）→ 底注（L42）
 * 尺寸全部走 --v0-rail-* / --v0-row-tree 令牌（帧闸 frame:check 逐条对帧校验）。
 *
 * 过渡期兜底（用户 2026-12-28 认可）：底注下方一行「全部页面 ·N」，展开成现有页面清单。
 * 为什么要有：21 行对象树落地后，52 页里只有少数路由能直接点到，其余页在帧里应挂在
 * 各对象的家页分区里，而那些家页还没有。没有兜底就是一次可达性倒退。
 * 退场条件：每个页面都被某个对象家页收进分区后删掉本兜底（TODO.md N2 记挂）。
 */
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { useMediaQuery } from "@vueuse/core";
import CopyRight from "@/components/CopyRight.vue";
import OstiumMark from "@/components/brand/OstiumMark.vue";
import { useAppsCatalog } from "@/stores/apps_catalog";
import { get_status } from "@/api/apps";
import { get_docker_container_summarys } from "@/api/docker";
import type { AppKind } from "@/api/apps";
import { useAppsRuntimeStore } from "@/stores/apps_runtime";
import { useLanDeviceStore } from "@/stores/lan_device";
import { useSysInfo } from "@/stores/systeminfo";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import { ifaces } from "@/api/network";
import { get_iface_stats } from "@/api/metric";
import { list_alerts } from "@/api/systemAlerts";
import {
  download_config_revision,
  list_config_revisions,
  type ConfigRevisionMeta,
} from "@/api/systemConfigRevision";
import type { NetDev } from "@/lib/network/dev";
import type { IfaceRealtimeStat } from "@landscape-router/types/api/schemas";
import { navigation, type NavigationItem } from "@/router/navigation";
import {
  APP_BADGE,
  APP_ROUTE_ALL,
  RAIL_GROUPS,
  RAIL_NOTE_KEY,
  badgeOfIface,
  type RailFilter,
  type RailGroup,
  type RailRow,
} from "@/router/object_tree";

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

/* ─────────────── 读数（取不到就是「未知」，不写 0、不写占位符） ─────────────── */

const ifaceList = ref<NetDev[]>([]);
const ifaceStats = ref<IfaceRealtimeStat[]>([]);
const alarmUnacked = ref<number | null>(null);
const revisions = ref<ConfigRevisionMeta[]>([]);
const revisionsLoadFailed = ref(false);
/** 应用行读数（帧 L25–29）：只有「一次请求就能拿到」的才出，取不到就不显示读数。
 *  接了两项：Tailscale 对端数（`/apps/tailscale/status` 的 `tailscale.peer_count`）、
 *  Docker 容器数（`/docker/containers` 的条数）。其余三项判死不接，理由见 LANDING §6.41。 */
const appRail = ref<Record<string, string>>({});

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
    case "iface-rate":
      // 行 key 形如 wan1 / ifc3，取尾部序号；旧写法 slice(4) 对 wan/ifc 两种前缀都不对
      return formatBps(
        rateByIndex.value.get(Number(row.key.replace(/^[^0-9]+/, ""))),
      );
    case "lan-hosts":
      return t("routes.rail_hosts", { n: lanDevices.devices.length });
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
    case "rules":
      // 帧 L31–33 是规则条数（2180 / 1180 / 760）。判死不接（LANDING §6.41）：
      // 要出这个数得新增后端只读接口去读内核控制器的 `/rules`，而本机唯一能编译后端
      // 的副本落后三十多批、全量重同步 + 编译的代价远超三行导航装饰；且「规则条数」
      // 与用户真正关心的「规则在吃流量」不是一回事，后者在 mihomo 家页已有命中榜。
      // 帧里没有「未知」这两个字，所以这里不出读数，而不是写「未知」占位。
      return "";
    case "nodes":
      // 帧 L40 是「9 节点」。拓扑节点数是拓扑页画布的构图产物（链路 + 设备 + LLDP
      // 对端 + 容器网段一起算），侧栏要出这个数就得把拓扑页的算法搬进导航栏，
      // 两处算法必然漂移，于是判死不出读数（LANDING §6.41）。
      return "";
    default:
      return "";
  }
}

/* ─────────────── 动态行：对象实例来自后端 ─────────────── */

const isWan = (d: NetDev) =>
  /^wan/i.test(d.name) || /^ppp/i.test(d.name) || String(d.zone_type) === "wan";
const isBridge = (d: NetDev) => String(d.dev_kind) === "bridge";
const isPhysical = (d: NetDev) =>
  !isBridge(d) && String(d.dev_kind) !== "vlan" && !/^ppp/i.test(d.name);

const wanRows = computed<RailRow[]>(() =>
  ifaceList.value
    .filter((d) => isWan(d) && !isBridge(d))
    .map((d, i) => ({
      key: "wan" + d.index,
      label: (d.wan_link?.name || d.name).toUpperCase(),
      badge: badgeOfIface(d.name, i + 1),
      // 帧 L16–17 的 WAN 行是链路对象，落它的家页（T2 清单，帧 f-t2）
      name: "routes.links",
      reading: "iface-rate",
      filter: "link",
      frame: "L16–17 WAN 行",
    })),
);

const lanRows = computed<RailRow[]>(() =>
  ifaceList.value
    .filter((d) => isBridge(d) && String(d.zone_type) === "lan")
    .map((d, i) => ({
      key: "lan" + d.index,
      label: d.name,
      badge: badgeOfIface(d.name, i + 3),
      name: "routes.lan-devices",
      reading: "lan-hosts",
      filter: "device",
      frame: "L18–19 LAN / 桥接行",
    })),
);

const ifaceRows = computed<RailRow[]>(() =>
  ifaceList.value
    .filter((d) => isPhysical(d) && !isWan(d))
    .map((d, i) => ({
      key: "ifc" + d.index,
      label: d.wifi_info?.name || d.name,
      badge: badgeOfIface(d.name, i + 1),
      name: "routes.net-settings",
      reading: "iface-rate",
      filter: "device",
      frame: "L21–23 接口行",
    })),
);

const appRows = computed<RailRow[]>(() =>
  appsCatalog.enabledKinds.flatMap((kind) => {
    const name = APP_ROUTE_ALL[kind];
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

function rowsOf(group: RailGroup): RailRow[] {
  if (group.dynamic === "link") return [...wanRows.value, ...lanRows.value];
  if (group.dynamic === "iface") return ifaceRows.value;
  if (group.dynamic === "app") return appRows.value;
  return group.rows ?? [];
}

/* ─────────────── 筛选 chip（帧 L14：全部 / 链路 / 设备 / 应用） ─────────────── */

const filter = ref<"all" | RailFilter>("all");
const allRows = computed(() => RAIL_GROUPS.flatMap((g) => rowsOf(g)));
const counts = computed(() => ({
  all: allRows.value.length,
  link: allRows.value.filter((r) => r.filter === "link").length,
  device: allRows.value.filter((r) => r.filter === "device").length,
  app: allRows.value.filter((r) => r.filter === "app").length,
}));

const visibleGroups = computed(() =>
  RAIL_GROUPS.map((g) => ({
    ...g,
    rows: rowsOf(g).filter(
      (r) => filter.value === "all" || r.filter === filter.value,
    ),
  })).filter((g) => g.rows.length > 0),
);

/* ─────────────── 选中态与跳转 ─────────────── */

const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

/** 帧 L25 只有一行是 on 态：同名的多行（直连/代理/阻断 → /flow，固件/关于 → /about）
 *  只点亮第一行，不让三行同时变蓝。 */
const onKey = computed(() => {
  const rows = allRows.value;
  const hit = rows.find(
    (r) =>
      !r.action &&
      r.name &&
      (r.name === activeMenu.value || r.name === String(route.name)),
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
  if (row.name) router.push({ name: row.name });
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

/** 应用行读数：只接「一次请求能拿到」的两项，且只在应用启用时才问。
 *  Tailscale 走 `/apps/tailscale/status`（对端数在快照里），Docker 走 `/docker/containers`
 *  的条数；两项都是单请求，不轮询。取不到就让那一行退回运行态，不写「未知」。 */
async function loadAppReadings() {
  const kinds = appsCatalog.enabledKinds;
  if (kinds.includes("tailscale")) {
    void get_status("tailscale")
      .then((s) => {
        const n = s?.tailscale?.peer_count;
        if (typeof n === "number") {
          appRail.value = { ...appRail.value, tailscale: t("routes.rail_app_peers", { n }) };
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

async function loadObjects() {
  const [list, statsResp, alertResp] = await Promise.all([
    ifaces().catch(() => null),
    get_iface_stats().catch(() => null),
    list_alerts({ unacked: true, limit: 1 }).catch(() => null),
  ]);
  if (list) ifaceList.value = list;
  if (statsResp) ifaceStats.value = statsResp;
  alarmUnacked.value = alertResp ? Number(alertResp.unacked ?? 0) : null;

  try {
    const rev = await list_config_revisions();
    revisions.value = rev.revisions ?? [];
    revisionsLoadFailed.value = false;
  } catch {
    revisionsLoadFailed.value = true;
  }

  void appsCatalog.LOAD().then(() => loadAppReadings()).catch(() => undefined);
  void appsRuntime.LOAD();
  void lanDevices.UPDATE_INFO().catch(() => undefined);
  void sysInfo.UPDATE_INFO().catch(() => undefined);
  void updateStore.ensureFresh().catch(() => undefined);
}

let rateTimer: number | undefined;

onMounted(() => {
  void loadObjects();
  // 速率是唯一需要持续刷的读数：5s 一次，只问 iface_stats 一个接口
  rateTimer = window.setInterval(() => {
    if (document.hidden) return;
    void get_iface_stats()
      .then((s) => {
        ifaceStats.value = s;
      })
      .catch(() => undefined);
  }, 5000);
});

onBeforeUnmount(() => {
  if (rateTimer) window.clearInterval(rateTimer);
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
      >×</button>
    </div>

    <div v-if="expanded && view === 'tree'" class="rt-chips">
      <button
        class="rt-chip"
        :class="{ 'is-on': filter === 'all' }"
        @click="filter = 'all'"
      >
        {{ t("routes.rail_all") }} {{ counts.all }}
      </button>
      <button
        class="rt-chip"
        :class="{ 'is-on': filter === 'link' }"
        @click="filter = 'link'"
      >
        {{ t("routes.rail_link") }} {{ counts.link }}
      </button>
      <button
        class="rt-chip"
        :class="{ 'is-on': filter === 'device' }"
        @click="filter = 'device'"
      >
        {{ t("routes.rail_device") }} {{ counts.device }}
      </button>
      <button
        class="rt-chip"
        :class="{ 'is-on': filter === 'app' }"
        @click="filter = 'app'"
      >
        {{ t("routes.rail_app") }} {{ counts.app }}
      </button>
    </div>

    <div class="rt-scroll">
      <template v-if="view === 'tree'">
        <div v-for="group in visibleGroups" :key="group.key" class="rt-group">
          <div v-if="expanded" class="rt-grp">{{ t(group.labelKey) }}</div>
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
            <span v-if="expanded && row.reading && readingOf(row)" class="rt-val">{{
              readingOf(row)
            }}</span>
          </button>
        </div>

        <p v-if="expanded && !allRows.length" class="rt-empty">
          {{ t("routes.rail_empty") }}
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
</template>
