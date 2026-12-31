<script lang="ts" setup>
import type {
  LanRouteMode,
  RouteStatusView,
} from "@landscape-router/types/api/schemas";
import { Renew } from "@vicons/carbon";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import { get_route_status } from "@/api/route/status";
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { is_test_iface, type NetDev } from "@/lib/network/dev";
import { useIfaceNodeStore } from "@/stores/iface_node";

const { t } = useI18n();
const router = useRouter();
const store = useIfaceNodeStore();

const loading = ref(false);
const error = ref("");
const updatedAt = ref(0);

const status = ref<RouteStatusView>({
  ipv4_wan: [],
  ipv6_wan: [],
  ipv4_lan: [],
  ipv6_lan: [],
});

type IfaceState = "connected" | "running" | "degraded" | "down" | "unknown";

interface IfaceRouteRow {
  name: string;
  sub: string;
  defaults: string[];
  entries: number;
  role: string;
  state: IfaceState;
  ops: "iface" | "apps";
}

interface RouteRow {
  id: string;
  family: 4 | 6;
  dest: string;
  mask: string;
  prefix: number;
  gateway: string;
  iface: string;
  source: string;
  kind: "default" | "unicast";
}

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    const [, data] = await Promise.all([
      store.UPDATE_INFO(),
      get_route_status(),
    ]);
    status.value = data;
    updatedAt.value = Date.now();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

let timer: number | null = null;
onMounted(async () => {
  await refresh();
  timer = window.setInterval(refresh, 30_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
});

function ipv4ToInt(ip: string): number | null {
  const parts = ip.trim().split(".");
  if (parts.length !== 4) return null;
  const nums = parts.map((part) => Number(part));
  if (nums.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return null;
  return ((nums[0] << 24) >>> 0) + (nums[1] << 16) + (nums[2] << 8) + nums[3];
}

function v4Network(ip: string, prefix: number): string {
  const value = ipv4ToInt(ip);
  if (value === null) return ip;
  if (prefix === 0) return "0.0.0.0";
  const mask = (0xffffffff << (32 - prefix)) >>> 0;
  const base = value & mask;
  const parts = [
    (base >>> 24) & 255,
    (base >>> 16) & 255,
    (base >>> 8) & 255,
    base & 255,
  ];
  return parts.join(".");
}

function entriesFor(name: string): number {
  return (
    status.value.ipv4_wan.filter((row) => row.info.iface_name === name).length +
    status.value.ipv6_wan.filter((row) => row.info.iface_name === name).length +
    status.value.ipv4_lan.filter((row) => row.info.iface_name === name).length +
    status.value.ipv6_lan.filter((row) => row.key.iface_name === name).length
  );
}

function hasDefault(name: string): boolean {
  return [...status.value.ipv4_wan, ...status.value.ipv6_wan].some(
    (row) =>
      row.info.iface_name === name &&
      (row.info.default_route || row.info.lan_only_default),
  );
}

function isApp(dev: NetDev): boolean {
  return store.app_wiring_by_iface.has(dev.name);
}

function sublineFor(dev: NetDev): string {
  if (is_test_iface(dev.name)) return t("common.test_port");
  if (isApp(dev)) return t("routing_forward.sub_app");
  if (dev.dev_kind === "bridge") return t("routing_forward.sub_lan");
  if (dev.controller_name) {
    return t("routing_forward.sub_member", { br: dev.controller_name });
  }
  if (dev.zone_type === "wan") return t("routing_forward.sub_wan");
  if (dev.dev_kind === "veth") return t("routing_forward.sub_veth");
  if (dev.dev_kind === "tun") return t("routing_forward.sub_tun");
  return t("routing_forward.sub_eth");
}

/**
 * `ipv4_wan` 的一行里本页只读两个字段。显式声明形状：生成的 schema 若变宽（或在
 * 未生成 types 的机器上为 `any`），回调参数会落成隐式 any，CI 的 `vue-tsc` 会红。
 */
interface WanRouteInfoRow {
  info?: { iface_name?: string; lan_only_default?: boolean };
}

function roleFor(dev: NetDev): string {
  if (isApp(dev)) {
    const lanOnly = status.value.ipv4_wan.some(
      (row: WanRouteInfoRow) =>
        row.info?.iface_name === dev.name && !!row.info?.lan_only_default,
    );
    return lanOnly
      ? t("routing_forward.role_app_lan")
      : t("routing_forward.role_app");
  }
  if (hasDefault(dev.name)) return t("routing_forward.role_default");
  if (dev.controller_name) return t("routing_forward.role_member");
  if (dev.dev_kind === "bridge") return t("routing_forward.role_lan");
  return t("routing_forward.role_none");
}

function stateFor(dev: NetDev): IfaceState {
  if (isApp(dev)) {
    const wiring = store.app_wiring_by_iface.get(dev.name);
    if (wiring?.state === "active") return "running";
    if (wiring?.state === "degraded") return "degraded";
    return "unknown";
  }
  if (dev.dev_status.t === "up" && dev.carrier) return "connected";
  if (dev.dev_status.t === "down") return "down";
  return "unknown";
}

function defaultRoutesFor(dev: NetDev): string[] {
  const lines: string[] = [];
  for (const row of status.value.ipv4_wan) {
    if (row.info.iface_name !== dev.name) continue;
    if (!row.info.default_route && !row.info.lan_only_default) continue;
    if (row.info.dev_only_nexthop) {
      lines.push(t("routing_forward.dev_only", { gw: row.info.gateway_ip }));
    } else {
      lines.push(row.info.gateway_ip);
    }
  }
  for (const row of status.value.ipv6_wan) {
    if (row.info.iface_name !== dev.name || !row.info.default_route) continue;
    lines.push(row.info.gateway_ip);
  }
  if (lines.length > 0) return Array.from(new Set(lines));
  if (dev.controller_name) {
    return [t("routing_forward.follow", { iface: dev.controller_name })];
  }
  return ["—"];
}

const rows = computed<IfaceRouteRow[]>(() => {
  const rank: Record<string, number> = {
    default: 0,
    lan: 1,
    app: 2,
    member: 3,
    none: 4,
  };
  return store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => {
      const role = roleFor(dev);
      let kind = "none";
      if (isApp(dev)) kind = "app";
      else if (hasDefault(dev.name)) kind = "default";
      else if (dev.controller_name) kind = "member";
      else if (dev.dev_kind === "bridge") kind = "lan";
      return {
        name: dev.name,
        sub: sublineFor(dev),
        defaults: defaultRoutesFor(dev),
        entries: entriesFor(dev.name),
        role,
        state: stateFor(dev),
        ops: isApp(dev) ? "apps" : "iface",
        kind,
      } satisfies IfaceRouteRow & { kind: string };
    })
    .sort((a, b) => {
      const byEntries = b.entries - a.entries;
      if (byEntries !== 0) return byEntries;
      const byRank = (rank[a.kind] ?? 4) - (rank[b.kind] ?? 4);
      if (byRank !== 0) return byRank;
      return a.name.localeCompare(b.name);
    });
});

const counts = computed(() => ({
  v4: status.value.ipv4_wan.length + status.value.ipv4_lan.length,
  v6: status.value.ipv6_wan.length + status.value.ipv6_lan.length,
}));

const totalEntries = computed(() => counts.value.v4 + counts.value.v6);

const defaultIfaces = computed(() => {
  const names = new Set<string>();
  for (const row of [...status.value.ipv4_wan, ...status.value.ipv6_wan]) {
    if (row.info.default_route) names.add(row.info.iface_name);
  }
  return Array.from(names);
});

const lanOnlyIfaces = computed(() => {
  const names = new Set<string>();
  for (const row of status.value.ipv4_wan) {
    if (row.info.lan_only_default) names.add(row.info.iface_name);
  }
  return Array.from(names);
});

const defaultValue = computed(() =>
  defaultIfaces.value.length > 0 ? defaultIfaces.value.join(" / ") : "—",
);

const defaultFoot = computed(() =>
  lanOnlyIfaces.value.length > 0
    ? t("routing_forward.stat_default_foot", {
        lan: lanOnlyIfaces.value.join(" / "),
      })
    : t("routing_forward.stat_default_foot_none"),
);

const carrierNames = computed(() => {
  const names = new Set<string>();
  for (const row of status.value.ipv4_wan) names.add(row.info.iface_name);
  for (const row of status.value.ipv6_wan) names.add(row.info.iface_name);
  for (const row of status.value.ipv4_lan) names.add(row.info.iface_name);
  for (const row of status.value.ipv6_lan) names.add(row.key.iface_name);
  return Array.from(names).filter(Boolean);
});

const carrierFoot = computed(() =>
  carrierNames.value.length > 0 ? carrierNames.value.join(" · ") : "—",
);

const noRouteCount = computed(
  () => rows.value.filter((row) => row.entries === 0).length,
);

const noRouteFoot = computed(() =>
  noRouteCount.value > 0
    ? t("routing_forward.stat_no_route_foot")
    : t("routing_forward.stat_no_route_foot_none"),
);

function isWanReachable(mode: LanRouteMode): boolean {
  return mode === "WanReachable";
}

function routeRowsFor(): RouteRow[] {
  const list: RouteRow[] = [];

  for (const row of status.value.ipv4_lan) {
    list.push({
      id: `v4-lan-${row.owner}-${row.info.iface_ip}`,
      family: 4,
      dest: v4Network(row.info.iface_ip, row.info.prefix),
      mask: `/${row.info.prefix}`,
      prefix: row.info.prefix,
      gateway: "—",
      iface: row.info.iface_name,
      source: isWanReachable(row.info.mode)
        ? t("routing_forward.source_wan")
        : t("routing_forward.source_lan"),
      kind: "unicast",
    });
  }

  for (const row of status.value.ipv4_wan) {
    if (row.info.default_route || row.info.lan_only_default) {
      list.push({
        id: `v4-wan-${row.info.iface_name}-${row.info.gateway_ip}`,
        family: 4,
        dest: "0.0.0.0",
        mask: "/0",
        prefix: 0,
        gateway: row.info.dev_only_nexthop ? "—" : row.info.gateway_ip,
        iface: row.info.iface_name,
        source: row.info.lan_only_default
          ? t("routing_forward.source_app")
          : t("routing_forward.source_default"),
        kind: "default",
      });
    } else {
      list.push({
        id: `v4-wan-${row.info.iface_name}-${row.info.iface_ip}`,
        family: 4,
        dest: row.info.iface_ip,
        mask: "—",
        prefix: 0,
        gateway: row.info.gateway_ip,
        iface: row.info.iface_name,
        source: t("routing_forward.source_wan"),
        kind: "unicast",
      });
    }
  }

  for (const row of status.value.ipv6_lan) {
    list.push({
      id: `v6-lan-${row.key.iface_name}-${row.key.subnet}`,
      family: 6,
      dest: row.key.subnet,
      mask: `/${row.key.prefix_len}`,
      prefix: row.key.prefix_len,
      gateway: "—",
      iface: row.key.iface_name,
      source: isWanReachable(row.info.mode)
        ? t("routing_forward.source_wan_v6")
        : t("routing_forward.source_lan"),
      kind: "unicast",
    });
  }

  for (const row of status.value.ipv6_wan) {
    if (row.info.default_route) {
      list.push({
        id: `v6-wan-${row.info.iface_name}-${row.info.gateway_ip}`,
        family: 6,
        dest: "::",
        mask: "/0",
        prefix: 0,
        gateway: row.info.dev_only_nexthop ? "—" : row.info.gateway_ip,
        iface: row.info.iface_name,
        source: t("routing_forward.source_upstream_v6"),
        kind: "default",
      });
    } else {
      list.push({
        id: `v6-wan-${row.info.iface_name}-${row.info.iface_ip}`,
        family: 6,
        dest: row.info.iface_ip,
        mask: "—",
        prefix: 0,
        gateway: row.info.gateway_ip,
        iface: row.info.iface_name,
        source: t("routing_forward.source_wan_v6"),
        kind: "unicast",
      });
    }
  }

  return list.sort((a, b) => {
    if (a.family !== b.family) return a.family - b.family;
    if (a.kind !== b.kind) return a.kind === "default" ? 1 : -1;
    return b.prefix - a.prefix;
  });
}

const routeRows = computed(() => routeRowsFor());

const updatedText = computed(() =>
  updatedAt.value
    ? new Date(updatedAt.value).toLocaleTimeString([], { hour12: false })
    : "",
);

function stateLabel(state: IfaceState): string {
  return t(`routing_forward.state_${state}`);
}

function typeLabel(kind: RouteRow["kind"]): string {
  return kind === "default"
    ? t("routing_forward.type_default")
    : t("routing_forward.type_unicast");
}

function openOps(row: IfaceRouteRow) {
  if (row.ops === "apps") {
    router.push("/apps/manage");
    return;
  }
  router.push({ path: "/net-settings", query: { iface: row.name } });
}

/* U3-F5 概念锚点：四段解释 + 路径条，生效值只报真读数。 */
const anchor_effective = computed(() => {
  if (error.value && totalEntries.value === 0) {
    return t("routing_forward.anchor_effective_unknown");
  }
  if (loading.value && totalEntries.value === 0) {
    return t("routing_forward.anchor_effective_loading");
  }
  if (totalEntries.value === 0) {
    return t("routing_forward.anchor_effective_empty");
  }
  return t("routing_forward.anchor_effective_loaded", {
    v4: counts.value.v4,
    v6: counts.value.v6,
    defaults: defaultIfaces.value.length,
  });
});

const anchor_steps = computed(() => [
  { label: t("routing_forward.anchor_step_dst") },
  { label: t("routing_forward.anchor_step_table"), active: true },
  { label: t("routing_forward.anchor_step_iface") },
  { label: t("routing_forward.anchor_step_default") },
]);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("routing_forward.title") }}</h1>
        <div class="pg-lede">{{ t("routing_forward.lede") }}</div>
      </div>
      <span class="pg-sp" />
      <PageFresh @refresh="refresh" />
    </div>

    <ConceptAnchor
      :what="t('routing_forward.anchor_what')"
      :layer="t('routing_forward.anchor_layer')"
      :impact="t('routing_forward.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="error" type="error" :title="t('routing_forward.error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="rf-error-text">{{ error }}</span>
        <n-button size="tiny" @click="refresh">{{
          t("routing_forward.retry")
        }}</n-button>
      </n-flex>
    </n-alert>

    <n-spin :show="loading" :description="t('routing_forward.loading')">
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="6" cy="6" r="2.2" />
                  <circle cx="18" cy="18" r="2.2" />
                  <path d="M8 7.5l8 9M6 8.2V18h9.5" />
                </svg>
              </span>
              <span class="k">{{ t("routing_forward.stat_entries") }}</span>
            </div>
            <div class="v">{{ totalEntries }}</div>
            <div class="f">
              {{
                t("routing_forward.stat_entries_foot", {
                  v4: counts.v4,
                  v6: counts.v6,
                })
              }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h13M13 8l4 4-4 4" />
                  <path d="M4 6h6M4 18h6" />
                </svg>
              </span>
              <span class="k">{{ t("routing_forward.stat_default") }}</span>
            </div>
            <div class="v">{{ defaultValue }}</div>
            <div class="f">{{ defaultFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <rect x="4" y="4" width="16" height="6" rx="2" />
                  <rect x="4" y="14" width="16" height="6" rx="2" />
                  <path d="M8 7h8M8 17h8" />
                </svg>
              </span>
              <span class="k">{{ t("routing_forward.stat_carriers") }}</span>
            </div>
            <div class="v">{{ carrierNames.length }}</div>
            <div class="f">{{ carrierFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="7" />
                  <path d="M7.6 16.4L16.4 7.6" />
                </svg>
              </span>
              <span class="k">{{ t("routing_forward.stat_no_route") }}</span>
            </div>
            <div class="v">{{ noRouteCount }}</div>
            <div class="f">{{ noRouteFoot }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card rf-card">
          <template #header>
            <div class="rf-card-title">
              <strong>{{ t("routing_forward.card_ifaces") }}</strong>
            </div>
          </template>

          <div
            v-if="rows.length > 0"
            class="rf-table"
            role="table"
            :aria-label="t('routing_forward.card_ifaces')"
          >
            <div class="rf-head" role="row">
              <span role="columnheader">{{
                t("routing_forward.col_iface")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_default")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_entries")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_role")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_state")
              }}</span>
              <span role="columnheader" class="rf-head-ops">{{
                t("routing_forward.col_ops")
              }}</span>
            </div>

            <div v-for="row in rows" :key="row.name" class="rf-row" role="row">
              <div class="rf-cell rf-name" role="cell">
                <span class="rf-mono rf-iface">{{ row.name }}</span>
                <span class="rf-sub">{{ row.sub }}</span>
              </div>
              <div
                class="rf-cell rf-default"
                role="cell"
                :data-label="t('routing_forward.col_default')"
              >
                <div class="rf-default-lines">
                  <span
                    v-for="line in row.defaults"
                    :key="line"
                    class="rf-mono rf-default-line"
                    :title="line"
                    >{{ line }}</span
                  >
                </div>
              </div>
              <div
                class="rf-cell rf-entries"
                role="cell"
                :data-label="t('routing_forward.col_entries')"
              >
                <span>{{ row.entries }}</span>
              </div>
              <div
                class="rf-cell rf-role"
                role="cell"
                :data-label="t('routing_forward.col_role')"
              >
                <span>{{ row.role }}</span>
              </div>
              <div
                class="rf-cell rf-state"
                role="cell"
                :data-label="t('routing_forward.col_state')"
              >
                <span class="rf-status" :data-state="row.state">
                  <span class="rf-status-dot"></span>
                  {{ stateLabel(row.state) }}
                </span>
              </div>
              <div class="rf-cell rf-ops" role="cell">
                <n-button
                  text
                  type="primary"
                  size="small"
                  @click="openOps(row)"
                >
                  {{
                    row.ops === "apps"
                      ? t("routing_forward.action_apps")
                      : t("routing_forward.action_iface")
                  }}
                </n-button>
              </div>
            </div>
          </div>
          <n-empty
            v-else
            size="small"
            class="rf-empty"
            :description="t('routing_forward.empty_ifaces')"
          />
        </n-card>

        <n-card class="m3-detail-card rf-card">
          <template #header>
            <div class="rf-card-title">
              <strong>{{ t("routing_forward.card_routes") }}</strong>
            </div>
          </template>

          <div
            v-if="routeRows.length > 0"
            class="rf-table"
            role="table"
            :aria-label="t('routing_forward.card_routes')"
          >
            <div class="rf-head rf-route-grid" role="row">
              <span role="columnheader">{{
                t("routing_forward.col_dest")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_mask")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_gateway")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_iface")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_source")
              }}</span>
              <span role="columnheader">{{
                t("routing_forward.col_type")
              }}</span>
            </div>

            <div
              v-for="row in routeRows"
              :key="row.id"
              class="rf-row rf-route-grid"
              role="row"
            >
              <span
                class="rf-cell rf-mono rf-dest"
                role="cell"
                :data-label="t('routing_forward.col_dest')"
                >{{ row.dest }}</span
              >
              <span
                class="rf-cell rf-mono rf-mask"
                role="cell"
                :data-label="t('routing_forward.col_mask')"
                >{{ row.mask }}</span
              >
              <span
                class="rf-cell rf-mono rf-gateway"
                role="cell"
                :data-label="t('routing_forward.col_gateway')"
                >{{ row.gateway }}</span
              >
              <span
                class="rf-cell rf-mono rf-route-iface"
                role="cell"
                :data-label="t('routing_forward.col_iface')"
                >{{ row.iface }}</span
              >
              <span
                class="rf-cell rf-source"
                role="cell"
                :data-label="t('routing_forward.col_source')"
                >{{ row.source }}</span
              >
              <span
                class="rf-cell rf-kind"
                role="cell"
                :data-label="t('routing_forward.col_type')"
                >{{ typeLabel(row.kind) }}</span
              >
            </div>
          </div>
          <n-empty
            v-else
            size="small"
            class="rf-empty"
            :description="t('routing_forward.empty_routes')"
          />

          <div class="rf-caption">
            {{ t("routing_forward.caption_routes") }}
          </div>
        </n-card>
      </n-flex>
    </n-spin>
  </div>
</template>

<style scoped>
.rf-error-text {
  min-width: 0;
  word-break: break-word;
}

.rf-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.rf-card-title strong {
  font-size: 16px;
  font-weight: 600;
}

.rf-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.rf-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.rf-head,
.rf-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.45fr) minmax(0, 1.5fr) 64px minmax(0, 1.2fr)
    100px 92px;
  align-items: center;
  gap: 16px;
}

.rf-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.rf-head-ops {
  text-align: right;
}

.rf-row {
  height: 63px;
  padding: 0 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.rf-cell {
  min-width: 0;
}

.rf-name {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.rf-iface {
  font-size: 14px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rf-sub {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.rf-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.rf-default {
  min-width: 0;
}

.rf-default-lines {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.rf-default-line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--n-text-color-2);
}

.rf-role,
.rf-source {
  font-size: 12px;
  color: var(--n-text-color-2);
}

.rf-ops {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}

.rf-state {
  white-space: nowrap;
}

.rf-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--n-text-color-2);
}

.rf-status-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.rf-status[data-state="connected"] .rf-status-dot,
.rf-status[data-state="running"] .rf-status-dot {
  background: var(--n-success-color);
}

.rf-status[data-state="degraded"] .rf-status-dot {
  background: var(--n-warning-color);
}

.rf-status[data-state="down"] .rf-status-dot {
  background: var(--n-text-color-3);
}

.rf-route-grid {
  grid-template-columns:
    minmax(0, 1.45fr) 64px minmax(0, 1.35fr) minmax(0, 1.1fr)
    minmax(0, 1.35fr) 84px;
}

.rf-kind {
  font-size: 12px;
  color: var(--n-text-color-3);
}

.rf-caption {
  padding-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.rf-empty {
  padding: 36px 0 8px;
}

@media (max-width: 900px) {
  .rf-head {
    display: none;
  }

  .rf-row {
    height: auto;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .rf-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .rf-name {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }

  .rf-default {
    align-items: center;
    flex-direction: row;
    justify-content: space-between;
  }

  .rf-default-lines {
    align-items: flex-end;
    text-align: right;
  }

  .rf-default::before,
  .rf-entries::before,
  .rf-role::before,
  .rf-state::before,
  .rf-dest::before,
  .rf-mask::before,
  .rf-route-iface::before,
  .rf-gateway::before,
  .rf-source::before,
  .rf-kind::before {
    content: attr(data-label);
    flex: 0 0 80px;
    color: var(--n-text-color-3);
    text-align: left;
  }

  .rf-entries,
  .rf-role,
  .rf-state,
  .rf-dest,
  .rf-mask,
  .rf-route-iface,
  .rf-gateway,
  .rf-source,
  .rf-kind {
    font-size: 12px;
    color: var(--n-text-color-2);
    justify-content: flex-start;
  }

  .rf-route-grid.rf-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  .rf-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }
}
</style>
