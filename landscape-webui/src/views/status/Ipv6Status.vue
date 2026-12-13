<script lang="ts" setup>
import { Renew } from "@vicons/carbon";
import type {
  ApiLanIPv6ServiceConfigV2 as LanIPv6ServiceConfigV2,
  IPV6PDPrefixStatus,
  RouteStatusView,
  RuntimeIpAddress,
} from "@landscape-router/types/api/schemas";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import { get_all_lan_ipv6_configs } from "@/api/services/lan_ipv6";
import { get_all_ipv6pd_prefix_status } from "@/api/services/ipv6pd";
import { get_runtime_ip_addresses } from "@/api/services/ip_config";
import { get_route_status } from "@/api/route/status";
import { is_test_iface, type NetDev } from "@/lib/network/dev";
import { link_label } from "@/lib/wan/wan_link";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useWanLinkStore } from "@/stores/wan_link";

const { t } = useI18n();
const router = useRouter();
const store = useIfaceNodeStore();
const wanStore = useWanLinkStore();

const loading = ref(false);
const error = ref("");
const updatedAt = ref(0);
const pdMap = ref<Map<string, IPV6PDPrefixStatus>>(new Map());
const lanConfigs = ref<Map<string, LanIPv6ServiceConfigV2>>(new Map());
const runtime = ref<Map<string, RuntimeIpAddress[]>>(new Map());
const routeStatus = ref<RouteStatusView>({
  ipv4_wan: [],
  ipv6_wan: [],
  ipv4_lan: [],
  ipv6_lan: [],
});

type IfaceState = "connected" | "running" | "degraded" | "down" | "unknown";

interface V6Row {
  name: string;
  sub: string;
  addresses: string[];
  source: string;
  ra: string;
  state: IfaceState;
  ops: "iface" | "apps";
  rank: number;
}

function isLinkLocal(address: string): boolean {
  return address.toLowerCase().startsWith("fe80:");
}

function isIpv6(address: string): boolean {
  return address.includes(":");
}

function isGlobalV6(entry: RuntimeIpAddress): boolean {
  return isIpv6(entry.address) && !isLinkLocal(entry.address);
}

function addressText(entry: RuntimeIpAddress): string {
  return `${entry.address}/${entry.prefix_length}`;
}

function v6AddressesFor(name: string): RuntimeIpAddress[] {
  return (runtime.value.get(name) ?? []).filter((each) => isIpv6(each.address));
}

function isApp(dev: NetDev): boolean {
  return store.app_wiring_by_iface.has(dev.name);
}

function sublineFor(dev: NetDev): string {
  if (is_test_iface(dev.name)) return t("common.test_port");
  if (isApp(dev)) return t("ipv6_status.sub_app");
  if (dev.dev_kind === "bridge") return t("ipv6_status.sub_lan");
  if (dev.controller_name) {
    return t("ipv6_status.sub_member");
  }
  if (dev.zone_type === "wan") return t("ipv6_status.sub_wan");
  if (dev.dev_kind === "veth") return t("ipv6_status.sub_veth");
  if (dev.dev_kind === "tun") return t("ipv6_status.sub_tun");
  return t("ipv6_status.sub_eth");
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

function sourceFor(dev: NetDev, entries: RuntimeIpAddress[]): string {
  if (is_test_iface(dev.name)) return t("common.test_port");
  if (isApp(dev)) return t("ipv6_status.source_app");
  if (dev.dev_kind === "veth") return t("ipv6_status.source_veth");
  if (dev.controller_name) {
    return t("ipv6_status.source_member", { iface: dev.controller_name });
  }
  const global = entries.filter(isGlobalV6);
  if (global.length > 0) {
    return global.some((each) => each.is_permanent)
      ? t("ipv6_status.source_static")
      : t("ipv6_status.source_dynamic");
  }
  return t("ipv6_status.source_link");
}

function lanConfigFor(name: string): LanIPv6ServiceConfigV2 | undefined {
  return lanConfigs.value.get(name);
}

function lanRaText(): string {
  const config = lanConfigFor("br-lan");
  if (config) {
    const interval = config.config.ad_interval;
    const na = config.config.ra_flag.managed_address_config
      ? t("ipv6_status.ra_on")
      : t("ipv6_status.ra_na_off");
    if (interval !== undefined) {
      return t("ipv6_status.ra_format", { interval, na });
    }
    return `NA ${na}`;
  }
  return t("ipv6_status.ra_off");
}

function raFor(dev: NetDev): string {
  if (isApp(dev)) return t("ipv6_status.ra_app");
  if (dev.controller_name) {
    return t("ipv6_status.ra_follow", { iface: dev.controller_name });
  }
  if (dev.dev_kind === "bridge") return lanRaText();
  if (dev.dev_kind === "veth") return t("ipv6_status.dash");
  return t("ipv6_status.dash");
}

function rankFor(dev: NetDev): number {
  if (dev.name === "ens18" || dev.zone_type === "wan") return 0;
  if (dev.dev_kind === "bridge") return 1;
  if (dev.controller_name) return 2;
  if (isApp(dev)) return 3;
  if (dev.dev_kind === "veth") return 4;
  return 5;
}

const rows = computed<V6Row[]>(() => {
  return store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => {
      const entries = v6AddressesFor(dev.name);
      return {
        name: dev.name,
        sub: sublineFor(dev),
        addresses: entries
          .slice()
          .sort(
            (a, b) =>
              Number(isLinkLocal(a.address)) - Number(isLinkLocal(b.address)),
          )
          .map(addressText),
        source: sourceFor(dev, entries),
        ra: raFor(dev),
        state: stateFor(dev),
        ops: isApp(dev) ? "apps" : "iface",
        rank: rankFor(dev),
      } satisfies V6Row;
    })
    .sort((a, b) => {
      if (a.rank !== b.rank) return a.rank - b.rank;
      return a.name.localeCompare(b.name, undefined, { numeric: true });
    });
});

const ifaceNames = computed(() =>
  store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => dev.name),
);

const globalIfaces = computed(() =>
  rows.value
    .filter((row) => (runtime.value.get(row.name) ?? []).some(isGlobalV6))
    .map((row) => row.name),
);

const globalFoot = computed(() =>
  globalIfaces.value.length > 0
    ? t("ipv6_status.stat_global_foot", {
        ifaces: globalIfaces.value.join(" · "),
      })
    : t("ipv6_status.stat_global_none_foot"),
);

const brLanGlobal = computed(() =>
  (runtime.value.get("br-lan") ?? []).filter(isGlobalV6),
);
const lanService = computed(() => lanConfigFor("br-lan"));
const lanEnabled = computed(() => lanService.value?.enable === true);

const lanFoot = computed(() =>
  lanEnabled.value
    ? t("ipv6_status.stat_lan_on_foot", { iface: "br-lan" })
    : t("ipv6_status.stat_lan_off_foot", { iface: "br-lan" }),
);

const prefixRows = computed(() =>
  Array.from(pdMap.value.entries())
    .map(([key, status]) => ({
      key,
      label: link_label(wanStore.links, key) || key,
      status,
    }))
    .filter((row) => row.status.actual_prefix.prefix_ip)
    .sort((a, b) => a.label.localeCompare(b.label)),
);

const pdCount = computed(() => prefixRows.value.length);

const pdFoot = computed(() =>
  pdCount.value > 0
    ? t("ipv6_status.stat_pd_foot", { count: pdCount.value })
    : t("ipv6_status.stat_pd_none_foot"),
);

const v6RouteCount = computed(
  () => routeStatus.value.ipv6_wan.length + routeStatus.value.ipv6_lan.length,
);

const routeFoot = computed(() =>
  t("ipv6_status.stat_routes_foot", {
    wan: routeStatus.value.ipv6_wan.length,
    lan: routeStatus.value.ipv6_lan.length,
  }),
);

const lanPrefixText = computed(() => {
  const first = brLanGlobal.value[0];
  return first ? addressText(first) : t("ipv6_status.lan_unset");
});

const lanKv = computed(() => {
  const config = lanService.value;
  const interval = config?.config.ad_interval;
  const na = config
    ? config.config.ra_flag.managed_address_config
      ? t("ipv6_status.ra_on")
      : t("ipv6_status.ra_na_off")
    : t("ipv6_status.dash");
  const groups = config?.config.prefix_groups?.length ?? 0;
  return [
    { k: t("ipv6_status.lan_iface"), v: "br-lan" },
    { k: t("ipv6_status.lan_prefix"), v: lanPrefixText.value },
    {
      k: t("ipv6_status.lan_ra"),
      v: interval !== undefined ? `${interval}s` : t("ipv6_status.dash"),
    },
    { k: t("ipv6_status.lan_na"), v: na },
    {
      k: t("ipv6_status.lan_groups"),
      v: config
        ? t("ipv6_status.group_count", { count: groups })
        : t("ipv6_status.dash"),
    },
  ];
});

const lanNote = computed(() =>
  lanEnabled.value ? t("ipv6_status.lan_note_on") : t("ipv6_status.lan_note"),
);

const updatedText = computed(() =>
  updatedAt.value
    ? new Date(updatedAt.value).toLocaleTimeString([], { hour12: false })
    : "",
);

function prefixText(status: IPV6PDPrefixStatus): string {
  const prefix = status.actual_prefix;
  return `${prefix.prefix_ip}/${prefix.prefix_len}`;
}

function pdValid(status: IPV6PDPrefixStatus): boolean {
  const prefix = status.actual_prefix;
  return prefix.last_update_time + prefix.valid_lifetime * 1000 > Date.now();
}

function stateLabel(state: IfaceState): string {
  return t(`ipv6_status.state_${state}`);
}

function openOps(row: V6Row) {
  if (row.ops === "apps") {
    router.push("/apps/manage");
    return;
  }
  router.push({ path: "/net-settings", query: { iface: row.name } });
}

async function loadRuntime() {
  const names = ifaceNames.value;
  if (names.length === 0) return;
  const values = await Promise.all(
    names.map(async (name) => {
      try {
        const entries = await get_runtime_ip_addresses(name);
        return [name, entries] as const;
      } catch {
        return [name, [] as RuntimeIpAddress[]] as const;
      }
    }),
  );
  runtime.value = new Map(values);
  updatedAt.value = Date.now();
}

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    const [, pd, lan, route] = await Promise.all([
      store.UPDATE_INFO(),
      get_all_ipv6pd_prefix_status(),
      get_all_lan_ipv6_configs().catch(() => [] as LanIPv6ServiceConfigV2[]),
      get_route_status(),
      wanStore.UPDATE_INFO(),
    ]);
    pdMap.value = pd;
    lanConfigs.value = new Map(lan.map((each) => [each.iface_name, each]));
    routeStatus.value = route;

    const devices = store.visible_net_devs.filter(
      (dev) => dev.dev_type?.toLowerCase() !== "loopback",
    );
    if (devices.length === 0) {
      await nextTick();
    }
    await loadRuntime();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

let timer: number | null = null;
watch(ifaceNames, (names, prev) => {
  if (names.join("|") !== (prev ?? []).join("|")) {
    void loadRuntime();
  }
});
onMounted(async () => {
  await refresh();
  timer = window.setInterval(refresh, 30_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("ipv6_status.title") }}</div>
        <div class="pg-lede">{{ t("ipv6_status.lede") }}</div>
      </div>
      <span class="pg-sp" />
      <div class="pg-actions">
        <span v-if="updatedText" class="pg-updated">{{
          t("routing_forward.updated", { time: updatedText })
        }}</span>
        <n-button :loading="loading" @click="refresh">
          <template #icon>
            <n-icon><Renew /></n-icon>
          </template>
          {{ t("common.refresh") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="error" type="error" :title="t('ipv6_status.error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="v6-error-text">{{ error }}</span>
        <n-button size="tiny" @click="refresh">{{
          t("ipv6_status.retry")
        }}</n-button>
      </n-flex>
    </n-alert>

    <n-spin :show="loading" :description="t('ipv6_status.loading')">
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h16M12 4v16" />
                  <circle cx="12" cy="12" r="8" />
                </svg>
              </span>
              <span class="k">{{ t("ipv6_status.stat_pd") }}</span>
            </div>
            <div class="v" :class="{ 'is-text': pdCount === 0 }">
              {{ pdCount > 0 ? pdCount : t("ipv6_status.stat_pd_none") }}
            </div>
            <div class="f">{{ pdFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="8" />
                  <path
                    d="M4.2 12h15.6M12 4a13 13 0 000 16M12 4a13 13 0 010 16"
                  />
                </svg>
              </span>
              <span class="k">{{ t("ipv6_status.stat_global") }}</span>
            </div>
            <div class="v">{{ globalIfaces.length }}</div>
            <div class="f">{{ globalFoot }}</div>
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
              <span class="k">{{ t("ipv6_status.stat_lan") }}</span>
            </div>
            <div class="v is-text">
              {{
                lanEnabled
                  ? t("ipv6_status.stat_lan_on")
                  : t("ipv6_status.stat_lan_off")
              }}
            </div>
            <div class="f">{{ lanFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h13M13 8l4 4-4 4" />
                  <path d="M4 6h6M4 18h6" />
                </svg>
              </span>
              <span class="k">{{ t("ipv6_status.stat_routes") }}</span>
            </div>
            <div class="v">{{ v6RouteCount }}</div>
            <div class="f">{{ routeFoot }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card v6-card">
          <template #header>
            <div class="v6-card-title">
              <strong>{{ t("ipv6_status.card_ifaces") }}</strong>
              <span class="v6-card-hint">{{
                t("ipv6_status.card_ifaces_hint")
              }}</span>
            </div>
          </template>

          <div
            v-if="rows.length > 0"
            class="v6-table"
            role="table"
            :aria-label="t('ipv6_status.card_ifaces')"
          >
            <div class="v6-head" role="row">
              <span role="columnheader">{{ t("ipv6_status.col_iface") }}</span>
              <span role="columnheader">{{
                t("ipv6_status.col_address")
              }}</span>
              <span role="columnheader">{{ t("ipv6_status.col_source") }}</span>
              <span role="columnheader">{{ t("ipv6_status.col_ra") }}</span>
              <span role="columnheader">{{ t("ipv6_status.col_state") }}</span>
              <span role="columnheader" class="v6-head-ops">{{
                t("ipv6_status.col_ops")
              }}</span>
            </div>

            <div v-for="row in rows" :key="row.name" class="v6-row" role="row">
              <div class="v6-cell v6-name" role="cell">
                <span class="v6-mono v6-iface">{{ row.name }}</span>
                <span class="v6-sub">{{ row.sub }}</span>
              </div>
              <div
                class="v6-cell v6-address"
                role="cell"
                :data-label="t('ipv6_status.col_address')"
              >
                <div class="v6-address-lines">
                  <span
                    v-for="line in row.addresses"
                    :key="line"
                    class="v6-mono v6-address-line"
                    :title="line"
                    >{{ line }}</span
                  >
                  <span v-if="row.addresses.length === 0" class="v6-muted">{{
                    t("ipv6_status.dash")
                  }}</span>
                </div>
              </div>
              <div
                class="v6-cell v6-source"
                role="cell"
                :data-label="t('ipv6_status.col_source')"
              >
                <span>{{ row.source }}</span>
              </div>
              <div
                class="v6-cell v6-ra"
                role="cell"
                :data-label="t('ipv6_status.col_ra')"
              >
                <span>{{ row.ra }}</span>
              </div>
              <div
                class="v6-cell v6-state"
                role="cell"
                :data-label="t('ipv6_status.col_state')"
              >
                <span class="v6-status" :data-state="row.state">
                  <span class="v6-status-dot"></span>
                  {{ stateLabel(row.state) }}
                </span>
              </div>
              <div class="v6-cell v6-ops" role="cell">
                <n-button
                  text
                  type="primary"
                  size="small"
                  @click="openOps(row)"
                >
                  {{
                    row.ops === "apps"
                      ? t("ipv6_status.action_apps")
                      : t("ipv6_status.action_iface")
                  }}
                </n-button>
              </div>
            </div>
          </div>
          <n-empty
            v-else
            size="small"
            class="v6-empty"
            :description="t('ipv6_status.empty_ifaces')"
          />

          <div class="v6-caption">
            {{ t("ipv6_status.caption_ifaces") }}
          </div>
        </n-card>

        <n-card class="m3-detail-card v6-card">
          <template #header>
            <div class="v6-card-title">
              <strong>{{ t("ipv6_status.card_prefix") }}</strong>
              <span class="v6-card-hint">{{
                t("ipv6_status.card_prefix_hint")
              }}</span>
            </div>
          </template>

          <div class="v6-prefix-grid">
            <section class="v6-prefix-col">
              <div class="v6-subhead">{{ t("ipv6_status.pd_title") }}</div>
              <div v-if="prefixRows.length > 0" class="v6-pd-list">
                <div v-for="row in prefixRows" :key="row.key" class="v6-pd-row">
                  <div class="v6-pd-top">
                    <span class="v6-mono v6-pd-label">{{ row.label }}</span>
                    <n-tag
                      size="small"
                      :bordered="false"
                      :type="pdValid(row.status) ? 'success' : 'default'"
                    >
                      {{
                        pdValid(row.status)
                          ? t("ipv6_status.pd_valid_tag")
                          : t("ipv6_status.pd_expired_tag")
                      }}
                    </n-tag>
                  </div>
                  <div class="v6-mono v6-pd-prefix">
                    {{ prefixText(row.status) }}
                  </div>
                  <div class="v6-pd-meta">
                    {{ t("ipv6_status.pd_expected") }}
                    /{{ row.status.expected_pd_len }}
                    <n-tag
                      :bordered="false"
                      size="small"
                      :type="
                        row.status.meets_expected_pd_len ? 'success' : 'warning'
                      "
                    >
                      {{
                        row.status.meets_expected_pd_len
                          ? t("ipv6_status.pd_len_ok")
                          : t("ipv6_status.pd_len_short")
                      }}
                    </n-tag>
                  </div>
                  <div class="v6-pd-meta">
                    {{ t("ipv6_status.pd_lifetime") }}
                    <DurationTime
                      :seconds="row.status.actual_prefix.valid_lifetime"
                      mode="detailed"
                    />
                    · {{ t("ipv6_status.pd_preferred") }}
                    <DurationTime
                      :seconds="row.status.actual_prefix.preferred_lifetime"
                      mode="detailed"
                    />
                  </div>
                </div>
              </div>
              <n-empty
                v-else
                size="small"
                class="v6-pd-empty"
                :description="t('ipv6_status.pd_empty')"
              />
            </section>

            <section class="v6-prefix-col v6-lan-col">
              <div class="v6-subhead">{{ t("ipv6_status.lan_title") }}</div>
              <dl class="v6-kv">
                <div v-for="item in lanKv" :key="item.k" class="v6-kv-row">
                  <dt>{{ item.k }}</dt>
                  <dd class="v6-mono">{{ item.v }}</dd>
                </div>
              </dl>
              <div class="v6-note">{{ lanNote }}</div>
            </section>
          </div>
        </n-card>
      </n-flex>
    </n-spin>
  </div>
</template>

<style scoped>
.v6-error-text {
  min-width: 0;
  word-break: break-word;
}

.v6-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.v6-card-title strong {
  font-size: 16px;
  font-weight: 600;
}

.v6-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.v6-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.v6-head,
.v6-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.15fr) minmax(0, 2.1fr) minmax(0, 1.1fr)
    minmax(0, 1.1fr) 92px 92px;
  align-items: center;
  gap: 16px;
}

.v6-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.v6-head-ops {
  text-align: right;
}

.v6-row {
  min-height: 66px;
  padding: 10px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.v6-cell {
  min-width: 0;
}

.v6-name {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.v6-iface {
  font-size: 14px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.v6-sub {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.v6-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.v6-address-lines {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.v6-address-line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--n-text-color-2);
}

.v6-muted {
  color: var(--n-text-color-3);
}

.v6-source,
.v6-ra {
  font-size: 12px;
  color: var(--n-text-color-2);
}

.v6-state {
  white-space: nowrap;
}

.v6-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--n-text-color-2);
}

.v6-status-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.v6-status[data-state="connected"] .v6-status-dot,
.v6-status[data-state="running"] .v6-status-dot {
  background: var(--n-success-color);
}

.v6-status[data-state="degraded"] .v6-status-dot {
  background: var(--n-warning-color);
}

.v6-status[data-state="down"] .v6-status-dot {
  background: var(--n-text-color-3);
}

.v6-ops {
  display: flex;
  justify-content: flex-end;
}

.v6-caption {
  padding-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.v6-empty {
  padding: 36px 0 8px;
}

.v6-prefix-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 24px;
}

.v6-prefix-col {
  min-width: 0;
}

.v6-lan-col {
  border-left: 1px solid var(--n-border-color);
  padding-left: 24px;
}

.v6-subhead {
  color: var(--n-text-color-2);
  font-size: 13px;
  font-weight: 600;
  margin-bottom: 12px;
}

.v6-pd-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.v6-pd-row {
  min-width: 0;
}

.v6-pd-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.v6-pd-label {
  font-size: 13px;
  font-weight: 600;
}

.v6-pd-prefix {
  margin-top: 4px;
  color: var(--n-text-color-2);
}

.v6-pd-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.v6-pd-empty {
  padding: 20px 0;
}

.v6-kv {
  margin: 0;
}

.v6-kv-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
  min-height: 32px;
  padding: 6px 0;
  border-bottom: 1px solid var(--n-border-color);
}

.v6-kv-row:first-child {
  border-top: 1px solid var(--n-border-color);
}

.v6-kv dt {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.v6-kv dd {
  margin: 0;
  min-width: 0;
  text-align: right;
  color: var(--n-text-color-2);
}

.v6-note {
  margin-top: 12px;
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.6;
}

@media (max-width: 1100px) {
  .v6-prefix-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .v6-lan-col {
    border-left: 0;
    padding-left: 0;
    border-top: 1px solid var(--n-border-color);
    padding-top: 18px;
  }
}

@media (max-width: 760px) {
  .v6-head {
    display: none;
  }

  .v6-row {
    min-height: 0;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .v6-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .v6-name {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }

  .v6-address {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .v6-address-lines {
    align-items: flex-end;
    text-align: right;
  }

  .v6-address::before,
  .v6-source::before,
  .v6-ra::before,
  .v6-state::before {
    content: attr(data-label);
    flex: 0 0 80px;
    color: var(--n-text-color-3);
    text-align: left;
  }

  .v6-source,
  .v6-ra,
  .v6-state {
    justify-content: flex-start;
    font-size: 12px;
  }

  .v6-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .v6-kv-row {
    align-items: flex-start;
  }

  .v6-kv dd {
    max-width: 62%;
    text-align: left;
    word-break: break-all;
  }
}
</style>
