<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import type {
  LandscapeSystemInfo,
  ServiceStatus,
} from "@landscape-router/types/api/schemas";
import type { LandscapeUnitState, LandscapeVersionInfo } from "@/api/sys";
import type { AppSummary } from "@/api/apps";
import type { AppWiring, EgressScope, FailoverEvent } from "@/api/wiring";
import type { PowerHealthSnapshot } from "@/api/systemPowerHealth";
import type { TrafficSample } from "@/lib/overview";

import OverviewStats from "@/components/overview/OverviewStats.vue";
import DeviceVitalsCard from "@/components/overview/DeviceVitalsCard.vue";
import PowerHealthSummary from "@/components/overview/PowerHealthSummary.vue";
import BandwidthChart from "@/components/overview/BandwidthChart.vue";
import ScopeTopology from "@/components/overview/ScopeTopology.vue";
import ServicesHealth from "@/components/overview/ServicesHealth.vue";
import RecentEvents from "@/components/overview/RecentEvents.vue";

import { get_sysinfo, get_version_info, get_service_state } from "@/api/sys";
import { list_apps } from "@/api/apps";
import {
  get_app_wirings,
  get_scope_snapshot,
  get_failover_events,
} from "@/api/wiring";
import { get_iface_stats, get_metric_status } from "@/api/metric";
import { get_power_health } from "@/api/systemPowerHealth";
import { get_lan_devices } from "@/api/lan_device";
import { list_alerts } from "@/api/systemAlerts";
import { getWebAccessConfig } from "@/api/web_access";
import { appendSample, sumIfaceStats, wiringHealthy } from "@/lib/overview";

const { t } = useI18n({ useScope: "global" });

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
const powerHealth = ref<PowerHealthSnapshot | null>(null);
const powerAlerts = ref(0);
const onlineDevices = ref<number | null>(null);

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

const activeWiring = computed(
  () =>
    wirings.value.find(
      (w) => w.wiring_id === defaultScope.value?.active_egress,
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

/**
 * 卡片宽度不是写死的 1/2 栏：按实际内容决定。
 * - CPU / 内存固定半栏，两张曲线卡并排；
 * - 带宽、拓扑需要 1080 画布 / 长轴，固定整栏；
 * - 最近事件与服务健康各半栏；
 * - 目标流量排行不在概览重复展示，入口指向连接指标的「目的 IP」页。
 */
let tick: ReturnType<typeof setInterval> | undefined;
let statusTick: ReturnType<typeof setInterval> | undefined;
let eventTick: ReturnType<typeof setInterval> | undefined;
let powerTick: ReturnType<typeof setInterval> | undefined;

async function load_static() {
  try {
    info.value = await get_sysinfo();
  } catch {
    /* 概览不因单卡接口失败而空白 */
  }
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

/** 在线设备数只随静态刷新取一次，不跟着 1 秒采样跑。 */
async function load_devices() {
  try {
    const list = await get_lan_devices();
    onlineDevices.value = list.filter((d) => d.online).length;
  } catch {
    /* 取不到就留 null，格子里显示 --，不拿 0 冒充 */
  }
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
  const [snapshot, alerts] = await Promise.all([
    get_power_health().catch(() => null),
    list_alerts({ source: "power", unacked: true, limit: 1 }).catch(() => null),
  ]);
  if (snapshot) powerHealth.value = snapshot;
  if (alerts) powerAlerts.value = alerts.unacked;
}

async function load_live() {
  let failed = false;
  const ifaceStats = await get_iface_stats().catch(() => {
    failed = true;
    return null;
  });
  degraded.value = failed;
  if (!ifaceStats || !ifaceStats.length) return;

  const raw = Math.max(
    ...ifaceStats.map((item) => Number(item.last_report_time) || 0),
  );
  const at = raw > 0 ? (raw > 1e12 ? raw : raw * 1000) : Date.now();
  const sum = sumIfaceStats(ifaceStats);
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
  await load_static();
  await load_status();
  await load_live();
  await load_power();
}

onMounted(async () => {
  await refresh();
  tick = window.setInterval(load_live, 1000);
  statusTick = window.setInterval(load_status, 10_000);
  eventTick = window.setInterval(load_events, 30_000);
  // 电源采集间隔最短 30 秒，概览按 60 秒读一次足够，别把 NUT/smartctl 拖成轮询源。
  powerTick = window.setInterval(load_power, 60_000);
});

onBeforeUnmount(() => {
  if (tick) window.clearInterval(tick);
  if (statusTick) window.clearInterval(statusTick);
  if (eventTick) window.clearInterval(eventTick);
  if (powerTick) window.clearInterval(powerTick);
});
</script>

<template>
  <n-flex vertical :wrap="false" class="pg-page pg-overview">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("routes.dashboard") }}</h1>
        <div class="pg-lede">{{ t("sysinfo.overview_lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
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
    </div>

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
      <section class="ov-card ov-span-hero ov-hero">
        <div class="ov-card-h">
          <div class="t">{{ t("sysinfo.overview.bandwidth") }}</div>
          <span class="n">{{ t("sysinfo.overview.bandwidth_note") }}</span>
          <span class="sp"></span>
        </div>
        <div class="ov-card-b">
          <BandwidthChart :samples="samples" />
          <div class="ov-cap">
            <span class="ov-dot is-mint"></span>
            {{ t("sysinfo.overview.band_scope") }}
          </div>
        </div>
      </section>

      <DeviceVitalsCard :power="powerHealth" :online-count="onlineDevices" />

      <section class="ov-card ov-span-1 ov-io-card">
        <div class="ov-card-h">
          <div class="t">{{ t("sysinfo.overview.events") }}</div>
          <span class="n">{{ t("sysinfo.overview.events_note") }}</span>
          <span class="sp"></span>
        </div>
        <div class="ov-card-b">
          <RecentEvents :events="events" :wirings="wirings" :limit="3" />
        </div>
      </section>

      <section class="ov-card ov-span-1 ov-io-card">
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
        class="ov-span-2"
        :snapshot="powerHealth"
        :power-alerts="powerAlerts"
      />

      <section class="ov-card ov-span-2">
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
