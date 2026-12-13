<script lang="ts" setup>
import type {
  DHCPv4ServiceConfig,
  EnrolledDevice,
  ServiceStatus,
} from "@landscape-router/types/api/schemas";
import { Renew, Settings } from "@vicons/carbon";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import {
  get_all_dhcp_v4_status,
  get_iface_dhcp_v4_config,
} from "@/api/services/dhcp_v4";
import { is_test_iface, type NetDev } from "@/lib/network/dev";
import type { WanLink } from "@/lib/wan/wan_link";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useLanDeviceStore } from "@/stores/lan_device";

const { t } = useI18n();
const router = useRouter();
const store = useIfaceNodeStore();
const enrolledDeviceStore = useEnrolledDeviceStore();
const lanDeviceStore = useLanDeviceStore();
const frontEndStore = useFrontEndStore();

const loading = ref(false);
const error = ref("");
const updatedAt = ref(0);

const dhcpStatus = ref<Map<string, ServiceStatus>>(new Map());
const dhcpConfigs = ref<Map<string, DHCPv4ServiceConfig>>(new Map());

type IfaceRole =
  "server" | "client" | "static" | "pppoe" | "follow" | "app" | "none";
type IfaceState = "connected" | "running" | "degraded" | "down" | "unknown";

interface IfaceRow {
  name: string;
  sub: string;
  address: string;
  role: IfaceRole;
  lease: string;
  state: IfaceState;
  ops: "iface" | "apps";
}

function serviceRunning(status: ServiceStatus | undefined): boolean {
  return status?.t === "running";
}

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    const [, , , statusMap] = await Promise.all([
      store.UPDATE_INFO(),
      lanDeviceStore.UPDATE_INFO(),
      enrolledDeviceStore.UPDATE_INFO(),
      get_all_dhcp_v4_status(),
    ]);
    dhcpStatus.value = statusMap;

    const entries = await Promise.all(
      Array.from(statusMap.keys()).map(async (iface) => {
        try {
          return [iface, await get_iface_dhcp_v4_config(iface)] as const;
        } catch {
          return null;
        }
      }),
    );
    const configs = new Map<string, DHCPv4ServiceConfig>();
    for (const entry of entries) {
      if (entry) configs.set(entry[0], entry[1]);
    }
    dhcpConfigs.value = configs;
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

function poolSize(config: DHCPv4ServiceConfig | undefined): number {
  if (!config) return 0;
  const start = ipv4ToInt(config.config.ip_range_start);
  const end = config.config.ip_range_end
    ? ipv4ToInt(config.config.ip_range_end)
    : null;
  if (start === null || end === null || end <= start) return 0;
  return end - start;
}

function cidrText(address: string): string {
  const [ip, bitsText] = address.split("/");
  const bits = Number(bitsText);
  const value = ipv4ToInt(ip);
  if (value === null || !Number.isInteger(bits) || bits < 0 || bits > 32) {
    return address;
  }
  if (bits === 0) return `0.0.0.0/0`;
  const mask = (0xffffffff << (32 - bits)) >>> 0;
  const base = value & mask;
  const parts = [
    (base >>> 24) & 255,
    (base >>> 16) & 255,
    (base >>> 8) & 255,
    base & 255,
  ];
  return `${parts.join(".")}/${bits}`;
}

function linkFor(dev: NetDev): WanLink | undefined {
  return store.pppd_links.find(
    (link) =>
      link.attach_iface_name === dev.name || link.ppp_iface_name === dev.name,
  );
}

function wanAddress(link: WanLink | undefined): string {
  if (!link || !link.v4.enable) return "";
  const model = link.v4.model;
  if (model.t === "static") return `${model.ipv4}/${model.ipv4_mask}`;
  if (model.t === "dhcp_client") return t("ip_alloc.dhcp_auto");
  if (model.t === "ipcp") return t("ip_alloc.dial_auto");
  return "";
}

function serverAddress(name: string): string {
  const config = dhcpConfigs.value.get(name);
  if (!config) return "";
  return `${config.config.server_ip_addr}/${config.config.network_mask}`;
}

function parentBridgeAddress(dev: NetDev): string {
  if (!dev.controller_name) return "";
  return serverAddress(dev.controller_name);
}

function addressFor(dev: NetDev): string {
  const wiring = store.app_wiring_by_iface.get(dev.name);
  if (wiring?.subnet) return wiring.subnet;

  const linkAddress = wanAddress(linkFor(dev));
  if (linkAddress) return linkAddress;

  const ownServer = serverAddress(dev.name);
  if (ownServer) return ownServer;

  const inherited = parentBridgeAddress(dev);
  if (inherited) return t("ip_alloc.inherit", { cidr: cidrText(inherited) });

  return "—";
}

function roleFor(dev: NetDev): IfaceRole {
  if (store.app_wiring_by_iface.has(dev.name)) return "app";
  if (dhcpConfigs.value.has(dev.name)) return "server";
  if (dev.controller_name) return "follow";

  const link = linkFor(dev);
  if (link?.v4.enable) {
    const model = link.v4.model;
    if (model.t === "dhcp_client") return "client";
    if (model.t === "ipcp") return "pppoe";
    if (model.t === "static") return "static";
  }
  return "none";
}

function stateFor(dev: NetDev, role: IfaceRole): IfaceState {
  if (role === "app") {
    const wiring = store.app_wiring_by_iface.get(dev.name);
    if (wiring?.state === "active") return "running";
    if (wiring?.state === "degraded") return "degraded";
    return "unknown";
  }
  if (role === "server" && serviceRunning(dhcpStatus.value.get(dev.name))) {
    return "running";
  }
  if (dev.dev_status.t === "up" && dev.carrier) return "connected";
  if (dev.dev_status.t === "down") return "down";
  return "unknown";
}

function sublineFor(dev: NetDev, role: IfaceRole): string {
  if (is_test_iface(dev.name)) return t("common.test_port");
  if (role === "app") {
    const wiring = store.app_wiring_by_iface.get(dev.name);
    return t("ip_alloc.sub_app", { app: wiring?.app_id ?? "" });
  }
  if (dev.dev_kind === "bridge") return t("ip_alloc.sub_bridge");
  if (dev.controller_name) {
    return t("ip_alloc.sub_member", { br: dev.controller_name });
  }
  if (dev.zone_type === "wan") return t("ip_alloc.sub_wan");
  if (dev.dev_kind === "veth") return t("ip_alloc.sub_veth");
  if (dev.dev_kind === "tun") return t("ip_alloc.sub_tun");
  return t("ip_alloc.sub_eth");
}

function leaseCountFor(name: string): number {
  return lanDeviceStore.devices.filter(
    (device) => device.dhcp_lease && device.iface_name === name,
  ).length;
}

function leaseTextFor(dev: NetDev, role: IfaceRole): string {
  if (role !== "server") return "—";
  const config = dhcpConfigs.value.get(dev.name);
  const capacity = poolSize(config);
  return `${leaseCountFor(dev.name)} / ${capacity}`;
}

const rows = computed<IfaceRow[]>(() => {
  const rank: Record<IfaceRole, number> = {
    static: 0,
    server: 1,
    client: 2,
    pppoe: 3,
    follow: 4,
    app: 5,
    none: 6,
  };
  return store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => {
      const role = roleFor(dev);
      return {
        name: dev.name,
        sub: sublineFor(dev, role),
        address: addressFor(dev),
        role,
        lease: leaseTextFor(dev, role),
        state: stateFor(dev, role),
        ops: role === "app" ? "apps" : "iface",
      } satisfies IfaceRow;
    })
    .sort((a, b) => {
      const byRole = rank[a.role] - rank[b.role];
      if (byRole !== 0) return byRole;
      return a.name.localeCompare(b.name);
    });
});

const serverConfigs = computed(() =>
  Array.from(dhcpConfigs.value.values()).filter((config) => config.enable),
);

const serverNames = computed(() =>
  Array.from(dhcpConfigs.value.entries())
    .filter(([, config]) => config.enable)
    .map(([name]) => name),
);

const clientCount = computed(
  () =>
    store.pppd_links.filter(
      (link) => link.v4.enable && link.v4.model.t === "dhcp_client",
    ).length,
);

const poolTotal = computed(() =>
  serverConfigs.value.reduce((sum, config) => sum + poolSize(config), 0),
);

const leaseTotal = computed(() =>
  serverNames.value.reduce((sum, name) => sum + leaseCountFor(name), 0),
);

const runningServices = computed(
  () => Array.from(dhcpStatus.value.values()).filter(serviceRunning).length,
);

const primaryServer = computed(() => serverNames.value[0] ?? "");

const stats = computed(() => ({
  pools: serverConfigs.value.length,
  leases: leaseTotal.value,
  capacity: poolTotal.value,
  staticBindings: enrolledDeviceStore.bindings.length,
  running: runningServices.value,
  services: dhcpStatus.value.size,
}));

const statPoolFoot = computed(() =>
  t("ip_alloc.stat_pool_foot", {
    servers: stats.value.pools,
    clients: clientCount.value,
  }),
);

const statLeaseFoot = computed(() => {
  if (stats.value.pools === 0) return t("ip_alloc.stat_lease_none");
  return t("ip_alloc.stat_lease_foot", {
    iface: primaryServer.value || "—",
    pool: stats.value.capacity,
  });
});

const statStaticFoot = computed(() =>
  stats.value.staticBindings > 0
    ? t("ip_alloc.stat_static_foot")
    : t("ip_alloc.stat_static_none"),
);

const statServiceFoot = computed(() =>
  t("ip_alloc.stat_service_foot", {
    n: stats.value.services,
    iface: primaryServer.value || "—",
  }),
);

const serviceValue = computed(() =>
  stats.value.running > 0 ? t("ip_alloc.running") : t("ip_alloc.stopped"),
);

const poolCaption = computed(() =>
  t("ip_alloc.pool_caption", { iface: primaryServer.value || "br-lan" }),
);

const updatedText = computed(() =>
  updatedAt.value ? new Date(updatedAt.value).toLocaleTimeString() : "",
);

function roleLabel(role: IfaceRole): string {
  return t(`ip_alloc.role_${role}`);
}

function stateLabel(state: IfaceState): string {
  return t(`ip_alloc.state_${state}`);
}

function openOps(row: IfaceRow) {
  if (row.ops === "apps") {
    router.push("/apps/manage");
    return;
  }
  router.push({ path: "/net-settings", query: { iface: row.name } });
}

const sortedBindings = computed(() =>
  [...enrolledDeviceStore.bindings].sort((a, b) => {
    const left = a.ipv4 ?? a.ipv6 ?? "";
    const right = b.ipv4 ?? b.ipv6 ?? "";
    return left.localeCompare(right, undefined, { numeric: true });
  }),
);

function bindingName(binding: EnrolledDevice): string {
  return (
    binding.name ||
    binding.hostname ||
    binding.fake_name ||
    binding.remark ||
    "—"
  );
}

function bindingAddress(binding: EnrolledDevice): string {
  const raw = binding.ipv4 || binding.ipv6 || "";
  return raw ? frontEndStore.MASK_INFO(raw) : "—";
}

function bindingState(binding: EnrolledDevice): "active" | "waiting" {
  if (!binding.iface_name) return "active";
  return serviceRunning(dhcpStatus.value.get(binding.iface_name))
    ? "active"
    : "waiting";
}

function goDevices() {
  router.push("/mac-binding");
}
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("ip_alloc.title") }}</div>
        <div class="pg-lede">{{ t("ip_alloc.lede") }}</div>
      </div>
      <span class="pg-sp" />
      <div class="pg-actions">
        <span v-if="updatedText" class="pg-updated">{{
          t("ip_alloc.updated", { time: updatedText })
        }}</span>
        <n-button :loading="loading" @click="refresh">
          <template #icon>
            <n-icon><Renew /></n-icon>
          </template>
          {{ t("common.refresh") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="error" type="error" :title="t('ip_alloc.error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="ip-error-text">{{ error }}</span>
        <n-button size="tiny" @click="refresh">{{
          t("ip_alloc.retry")
        }}</n-button>
      </n-flex>
    </n-alert>

    <n-spin :show="loading" :description="t('ip_alloc.loading')">
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <rect x="4" y="6" width="16" height="12" rx="2" />
                  <path d="M8 20h8M12 18v2" />
                </svg>
              </span>
              <span class="k">{{ t("ip_alloc.stat_pool") }}</span>
            </div>
            <div class="v">{{ stats.pools }}</div>
            <div class="f">{{ statPoolFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M5 4h14v16H5z" />
                  <path d="M9 8h6M9 12h6M9 16h3" />
                </svg>
              </span>
              <span class="k">{{ t("ip_alloc.stat_lease") }}</span>
            </div>
            <div class="v">{{ stats.leases }} / {{ stats.capacity }}</div>
            <div class="f">{{ statLeaseFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M12 21s7-5.2 7-11a7 7 0 10-14 0c0 5.8 7 11 7 11z" />
                  <circle cx="12" cy="10" r="2.4" />
                </svg>
              </span>
              <span class="k">{{ t("ip_alloc.stat_static") }}</span>
            </div>
            <div class="v">{{ stats.staticBindings }}</div>
            <div class="f">{{ statStaticFoot }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="warn">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="3" />
                  <path
                    d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1"
                  />
                </svg>
              </span>
              <span class="k">{{ t("ip_alloc.stat_service") }}</span>
            </div>
            <div class="v ip-service-value">{{ serviceValue }}</div>
            <div class="f">{{ statServiceFoot }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card ip-card">
          <template #header>
            <div class="ip-card-title">
              <strong>{{ t("ip_alloc.card_ifaces") }}</strong>
              <span class="ip-card-hint">{{
                t("ip_alloc.card_ifaces_hint")
              }}</span>
            </div>
          </template>

          <div
            class="ip-table"
            role="table"
            :aria-label="t('ip_alloc.card_ifaces')"
          >
            <div class="ip-head" role="row">
              <span role="columnheader">{{ t("ip_alloc.col_iface") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_address") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_role") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_lease") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_state") }}</span>
              <span role="columnheader" class="ip-head-ops">{{
                t("ip_alloc.col_ops")
              }}</span>
            </div>

            <div v-for="row in rows" :key="row.name" class="ip-row" role="row">
              <div class="ip-cell ip-name" role="cell">
                <span class="ip-mono ip-iface">{{ row.name }}</span>
                <span class="ip-sub">{{ row.sub }}</span>
              </div>
              <div
                class="ip-cell ip-address"
                role="cell"
                :data-label="t('ip_alloc.col_address')"
              >
                <span class="ip-mono">{{ row.address }}</span>
              </div>
              <div
                class="ip-cell ip-role"
                role="cell"
                :data-label="t('ip_alloc.col_role')"
              >
                <span class="ip-role-text">{{ roleLabel(row.role) }}</span>
              </div>
              <div
                class="ip-cell ip-lease"
                role="cell"
                :data-label="t('ip_alloc.col_lease')"
              >
                <span class="ip-mono">{{ row.lease }}</span>
              </div>
              <div
                class="ip-cell ip-state"
                role="cell"
                :data-label="t('ip_alloc.col_state')"
              >
                <span class="ip-status" :data-state="row.state">
                  <span class="ip-status-dot"></span>
                  {{ stateLabel(row.state) }}
                </span>
              </div>
              <div class="ip-cell ip-ops" role="cell">
                <n-button
                  text
                  type="primary"
                  size="small"
                  @click="openOps(row)"
                >
                  {{
                    row.ops === "apps"
                      ? t("ip_alloc.action_apps")
                      : t("ip_alloc.action_iface")
                  }}
                </n-button>
              </div>
            </div>
          </div>
          <div class="ip-caption">{{ poolCaption }}</div>
        </n-card>

        <n-card class="m3-detail-card ip-card">
          <template #header>
            <div class="ip-card-title">
              <strong>{{ t("ip_alloc.card_static") }}</strong>
              <span class="ip-card-hint">{{
                t("ip_alloc.card_static_hint")
              }}</span>
            </div>
          </template>

          <n-empty
            v-if="!loading && sortedBindings.length === 0"
            :description="t('ip_alloc.static_empty')"
            class="ip-empty"
          >
            <template #extra>
              <n-flex vertical align="center" :size="10">
                <span class="ip-empty-hint">{{
                  t("ip_alloc.static_empty_hint")
                }}</span>
                <n-button size="small" @click="goDevices">
                  <template #icon>
                    <n-icon><Settings /></n-icon>
                  </template>
                  {{ t("ip_alloc.action_devices") }}
                </n-button>
              </n-flex>
            </template>
          </n-empty>

          <div
            v-else-if="sortedBindings.length > 0"
            class="ip-table"
            role="table"
            :aria-label="t('ip_alloc.card_static')"
          >
            <div class="ip-head ip-static-grid" role="row">
              <span role="columnheader">{{ t("ip_alloc.col_mac") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_address") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_iface") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_note") }}</span>
              <span role="columnheader">{{ t("ip_alloc.col_state") }}</span>
            </div>
            <div
              v-for="binding in sortedBindings"
              :key="binding.id"
              class="ip-row ip-static-grid"
              role="row"
            >
              <span class="ip-cell ip-mono" role="cell">{{
                frontEndStore.MASK_INFO(binding.mac)
              }}</span>
              <span
                class="ip-cell ip-mono"
                role="cell"
                :data-label="t('ip_alloc.col_address')"
                >{{ bindingAddress(binding) }}</span
              >
              <span
                class="ip-cell ip-mono"
                role="cell"
                :data-label="t('ip_alloc.col_iface')"
                >{{ binding.iface_name || t("ip_alloc.all_ifaces") }}</span
              >
              <span
                class="ip-cell"
                role="cell"
                :data-label="t('ip_alloc.col_note')"
                >{{ bindingName(binding) }}</span
              >
              <span
                class="ip-cell"
                role="cell"
                :data-label="t('ip_alloc.col_state')"
              >
                <n-tag
                  size="small"
                  :type="
                    bindingState(binding) === 'active' ? 'success' : 'warning'
                  "
                  :bordered="false"
                >
                  {{
                    bindingState(binding) === "active"
                      ? t("ip_alloc.binding_active")
                      : t("ip_alloc.binding_waiting")
                  }}
                </n-tag>
              </span>
            </div>
          </div>
        </n-card>
      </n-flex>
    </n-spin>
  </div>
</template>

<style scoped>
.ip-error-text {
  min-width: 0;
  word-break: break-word;
}

.ip-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.ip-card-title strong {
  font-size: 16px;
  font-weight: 600;
}

.ip-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.ip-service-value {
  font-size: 24px;
  line-height: 1.2;
}

.ip-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.ip-head,
.ip-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.6fr) minmax(0, 1.6fr) minmax(0, 1.25fr)
    minmax(0, 0.95fr) 100px 96px;
  align-items: center;
  gap: 16px;
}

.ip-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.ip-head-ops {
  text-align: right;
}

.ip-row {
  height: 62px;
  padding: 0 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.ip-cell {
  min-width: 0;
}

.ip-name {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.ip-iface {
  font-size: 14px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ip-sub {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.ip-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.ip-address {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ip-role-text {
  font-size: 12px;
  color: var(--n-text-color-2);
}

.ip-ops {
  display: flex;
  justify-content: flex-end;
}

.ip-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--n-text-color-2);
  white-space: nowrap;
}

.ip-status-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.ip-status[data-state="connected"] .ip-status-dot,
.ip-status[data-state="running"] .ip-status-dot {
  background: var(--n-success-color);
}

.ip-status[data-state="degraded"] .ip-status-dot {
  background: var(--n-warning-color);
}

.ip-status[data-state="down"] .ip-status-dot {
  background: var(--n-text-color-3);
}

.ip-caption {
  padding-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.ip-empty {
  padding: 36px 0 8px;
}

.ip-empty-hint {
  max-width: 440px;
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.6;
  text-align: center;
}

.ip-static-grid {
  grid-template-columns:
    minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 0.9fr)
    minmax(0, 1.25fr) 104px;
}

@media (max-width: 760px) {
  .ip-head {
    display: none;
  }

  .ip-row {
    height: auto;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .ip-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .ip-name {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }

  .ip-address,
  .ip-role,
  .ip-lease,
  .ip-state {
    font-size: 12px;
    color: var(--n-text-color-2);
    justify-content: flex-start;
  }

  .ip-address::before,
  .ip-role::before,
  .ip-lease::before,
  .ip-state::before {
    content: attr(data-label);
    flex: 0 0 80px;
    color: var(--n-text-color-3);
  }

  .ip-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .ip-static-grid.ip-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
