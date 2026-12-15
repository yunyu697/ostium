<script lang="ts" setup>
import type {
  LanRouteMode,
  RouteOwner,
  RouteStatusView,
  Ipv4LanRouteEntry,
  Ipv6LanRouteEntry,
  WanRouteEntry,
} from "@landscape-router/types/api/schemas";
import { get_route_status } from "@/api/route/status";
import { link_label } from "@/lib/wan/wan_link";
import { useWanLinkStore } from "@/stores/wan_link";
import { NTag, type DataTableColumns } from "naive-ui";
import { computed, h, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const wanLinkStore = useWanLinkStore();

const loading = ref(false);
const status = ref<RouteStatusView>({
  ipv4_wan: [],
  ipv6_wan: [],
  ipv4_lan: [],
  ipv6_lan: [],
});

/** 四个分区：v4/v6 × 上游/内网。一屏只挂一张表，靠左栏切换。 */
const SECS = ["v4-wan", "v6-wan", "v4-lan", "v6-lan"] as const;
type Sec = (typeof SECS)[number];

const SEC_LABEL: Record<Sec, string> = {
  "v4-wan": "route_status.ipv4_wan",
  "v6-wan": "route_status.ipv6_wan",
  "v4-lan": "route_status.ipv4_lan",
  "v6-lan": "route_status.ipv6_lan",
};

function is_sec(v: unknown): v is Sec {
  return typeof v === "string" && (SECS as readonly string[]).includes(v);
}

const sec = ref<Sec>(is_sec(route.query.tab) ? route.query.tab : "v4-wan");

watch(
  () => route.query.tab,
  (v) => {
    if (is_sec(v)) sec.value = v;
  },
);

function pick(id: Sec) {
  sec.value = id;
  router.replace({ query: { ...route.query, tab: id } });
}

function owner_label(owner: RouteOwner): string {
  if ("Link" in owner) {
    return link_label(wanLinkStore.links, owner.Link) || owner.Link;
  }
  return `netns:${owner.Netns}`;
}

function mode_label(mode: LanRouteMode): string {
  if (mode === "Reachable") {
    return t("route_status.mode_reachable");
  }
  if (mode === "WanReachable") {
    return t("route_status.mode_wan_reachable");
  }
  return t("route_status.mode_next_hop", {
    ip: mode.NextHop.next_hop_ip,
  });
}

// 表格卡内宽 = 1152（内容宽）− 200（左栏）− 16（间距）− 2（卡片左右各 1px 描边）= 934；
// 每套列宽求和必须正好 934，否则 table-layout: fixed 会把末列裁掉、或挤出 2px 横向滚动条（DT-751/753）。
const TABLE_W = 934;

const wan_columns = computed<DataTableColumns<WanRouteEntry>>(() => [
  {
    title: t("route_status.owner"),
    key: "owner",
    width: 160,
    ellipsis: { tooltip: true },
    render: (row) => owner_label(row.owner),
  },
  {
    // mihomo_tun 这类长网卡名在 96 会被折成两行、行高从 32 变 50，所以给到 120 且单行省略
    title: t("route_status.iface"),
    key: "iface_name",
    width: 120,
    ellipsis: { tooltip: true },
    render: (row) => row.info.iface_name,
  },
  {
    title: t("route_status.iface_ip"),
    key: "iface_ip",
    width: 148,
    ellipsis: { tooltip: true },
    render: (row) => row.info.iface_ip,
  },
  {
    title: t("route_status.gateway_ip"),
    key: "gateway_ip",
    width: 148,
    ellipsis: { tooltip: true },
    render: (row) => row.info.gateway_ip,
  },
  {
    title: t("route_status.weight"),
    key: "weight",
    width: 72,
    render: (row) => row.info.weight,
  },
  {
    title: t("route_status.health"),
    key: "health",
    width: 92,
    render: (row) => {
      switch (row.health) {
        case "healthy":
          return h(NTag, { size: "small", type: "success" }, () =>
            t("route_status.health_healthy"),
          );
        case "unhealthy":
          return h(NTag, { size: "small", type: "error" }, () =>
            t("route_status.health_unhealthy"),
          );
        case "unknown":
          return h(NTag, { size: "small" }, () =>
            t("route_status.health_unknown"),
          );
        default:
          return "-";
      }
    },
  },
  {
    title: t("route_status.default_route"),
    key: "default_route",
    width: 108,
    render: (row) =>
      row.info.default_route
        ? h(NTag, { size: "small", type: "success" }, () =>
            t("route_status.default_route"),
          )
        : "-",
  },
  {
    title: t("route_status.source"),
    key: "is_docker",
    width: 86,
    render: (row) =>
      row.info.is_docker
        ? h(NTag, { size: "small", type: "info" }, () =>
            t("route_status.docker"),
          )
        : "-",
  },
]);

const lan_v4_columns = computed<DataTableColumns<Ipv4LanRouteEntry>>(() => [
  {
    title: t("route_status.owner"),
    key: "owner",
    width: 240,
    ellipsis: { tooltip: true },
  },
  {
    title: t("route_status.iface"),
    key: "iface_name",
    width: 112,
    ellipsis: { tooltip: true },
    render: (row) => row.info.iface_name,
  },
  {
    title: t("route_status.subnet"),
    key: "subnet",
    width: 296,
    ellipsis: { tooltip: true },
    render: (row) => `${row.info.iface_ip}/${row.info.prefix}`,
  },
  {
    title: t("route_status.mode"),
    key: "mode",
    width: 286,
    ellipsis: { tooltip: true },
    render: (row) => mode_label(row.info.mode),
  },
]);

const lan_v6_columns = computed<DataTableColumns<Ipv6LanRouteEntry>>(() => [
  {
    title: t("route_status.iface"),
    key: "iface_name",
    width: 112,
    ellipsis: { tooltip: true },
    render: (row) => row.key.iface_name,
  },
  {
    title: t("route_status.subnet"),
    key: "subnet",
    width: 288,
    ellipsis: { tooltip: true },
    render: (row) => `${row.key.subnet}/${row.key.prefix_len}`,
  },
  {
    title: t("route_status.iface_ip"),
    key: "iface_ip",
    width: 246,
    ellipsis: { tooltip: true },
    render: (row) => row.info.iface_ip,
  },
  {
    title: t("route_status.mode"),
    key: "mode",
    width: 288,
    ellipsis: { tooltip: true },
    render: (row) => mode_label(row.info.mode),
  },
]);

const table = computed(() => {
  switch (sec.value) {
    case "v6-wan":
      return {
        cols: wan_columns.value as DataTableColumns<any>,
        data: status.value.ipv6_wan as any[],
        empty: t("route_status.empty_ipv6_wan"),
      };
    case "v4-lan":
      return {
        cols: lan_v4_columns.value as DataTableColumns<any>,
        data: status.value.ipv4_lan as any[],
        empty: t("route_status.empty_ipv4_lan"),
      };
    case "v6-lan":
      return {
        cols: lan_v6_columns.value as DataTableColumns<any>,
        data: status.value.ipv6_lan as any[],
        empty: t("route_status.empty_ipv6_lan"),
      };
    default:
      return {
        cols: wan_columns.value as DataTableColumns<any>,
        data: status.value.ipv4_wan as any[],
        empty: t("route_status.empty_ipv4_wan"),
      };
  }
});

// ---------------------------------------------------------------- 页头与统计
const counts = computed(() => ({
  "v4-wan": status.value.ipv4_wan.length,
  "v6-wan": status.value.ipv6_wan.length,
  "v4-lan": status.value.ipv4_lan.length,
  "v6-lan": status.value.ipv6_lan.length,
}));

const wan_total = computed(
  () => counts.value["v4-wan"] + counts.value["v6-wan"],
);
const lan_total = computed(
  () => counts.value["v4-lan"] + counts.value["v6-lan"],
);

const lede = computed(() =>
  t("route_status.page_lede", { wan: wan_total.value, lan: lan_total.value }),
);

const default_count = computed(
  () =>
    [...status.value.ipv4_wan, ...status.value.ipv6_wan].filter(
      (row) => row.info.default_route,
    ).length,
);

const health_counts = computed(() => {
  const rows = [...status.value.ipv4_wan, ...status.value.ipv6_wan];
  const ok = rows.filter((row) => row.health === "healthy").length;
  const bad = rows.filter((row) => row.health === "unhealthy").length;
  return { ok, bad, unk: rows.length - ok - bad };
});

const iface_count = computed(() => {
  const names = new Set<string>();
  for (const row of [...status.value.ipv4_wan, ...status.value.ipv6_wan]) {
    if (row.info.iface_name) names.add(row.info.iface_name);
  }
  return names.size;
});

async function refresh() {
  try {
    loading.value = true;
    await wanLinkStore.UPDATE_INFO();
    status.value = await get_route_status();
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h2 class="pg-title">{{ t("route_status.page_title") }}</h2>
        <div class="pg-lede">{{ lede }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <span class="pg-sp" />
    </div>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 19V9M12 19V5M19 19v-6" />
            </svg>
          </span>
          <span class="k">{{ t("route_status.stat_wan") }}</span>
        </div>
        <div class="v">{{ wan_total }}</div>
        <div class="f">
          {{
            t("route_status.stat_wan_note", {
              v4: counts["v4-wan"],
              v6: counts["v6-wan"],
            })
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12l4 4 10-10" />
            </svg>
          </span>
          <span class="k">{{ t("route_status.stat_default") }}</span>
        </div>
        <div class="v">{{ default_count }}</div>
        <div class="f">
          {{
            t("route_status.stat_default_note", {
              ok: health_counts.ok,
              bad: health_counts.bad,
              unk: health_counts.unk,
            })
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="4" y="4" width="16" height="7" rx="2" />
              <rect x="4" y="13" width="16" height="7" rx="2" />
            </svg>
          </span>
          <span class="k">{{ t("route_status.stat_lan") }}</span>
        </div>
        <div class="v">{{ lan_total }}</div>
        <div class="f">
          {{
            t("route_status.stat_lan_note", {
              v4: counts["v4-lan"],
              v6: counts["v6-lan"],
            })
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="5" y="9" width="14" height="6" rx="2" />
              <path d="M9 12h5M3 12h2M19 12h2" />
            </svg>
          </span>
          <span class="k">{{ t("route_status.stat_iface") }}</span>
        </div>
        <div class="v">{{ iface_count }}</div>
        <div class="f">
          {{ t("route_status.stat_iface_note", { n: iface_count }) }}
        </div>
      </div>
    </div>

    <div class="pg-split">
      <nav class="pg-nav" :aria-label="t('route_status.sec_nav')">
        <button
          v-for="id in SECS"
          :key="id"
          class="pg-nav__item"
          :class="{ 'is-on': sec === id }"
          type="button"
          :aria-current="sec === id ? 'page' : undefined"
          @click="pick(id)"
        >
          <span class="pg-nav__t">{{ t(SEC_LABEL[id]) }}</span>
          <span class="pg-nav__n">{{ counts[id] }}</span>
        </button>
      </nav>

      <n-card class="pg-card" :bordered="false">
        <template #header>
          <span>
            {{ t(SEC_LABEL[sec]) }}
            <span class="pg-note">{{
              t("route_status.count_note", { n: counts[sec] })
            }}</span>
          </span>
        </template>
        <div class="table-scroll">
          <n-spin :show="loading" :description="t('common.loading')">
            <n-data-table
              :columns="table.cols"
              :data="table.data"
              :bordered="false"
              :single-line="true"
              :scroll-x="TABLE_W"
            >
              <template #empty>
                <n-empty
                  size="small"
                  class="table-empty"
                  :description="table.empty"
                />
              </template>
            </n-data-table>
          </n-spin>
        </div>
      </n-card>
    </div>
  </div>
</template>

<style scoped>
.table-empty :deep(.n-empty__description) {
  /* 窄屏下固定列宽会把 n-empty 撑出容器，连带表格容器横向溢出 */
  max-width: min(520px, 100%);
  margin: 0 auto;
}
</style>
