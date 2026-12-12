<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type {
  LandscapeSystemInfo,
  ServiceStatus,
} from "@landscape-router/types/api/schemas";
import type { LandscapeUnitState, LandscapeVersionInfo } from "@/api/sys";

const props = withDefaults(
  defineProps<{
    info?: LandscapeSystemInfo;
    service?: LandscapeUnitState;
    versionInfo?: LandscapeVersionInfo | null;
    metricState?: ServiceStatus;
    degraded?: boolean;
    exitName?: string;
    exitSubtitle?: string;
    exitActive?: boolean;
  }>(),
  {
    info: undefined,
    service: undefined,
    versionInfo: null,
    metricState: undefined,
    degraded: false,
    exitName: "",
    exitSubtitle: "--",
    exitActive: false,
  },
);

const { t } = useI18n({ useScope: "global" });
const now = ref(Date.now());
let tick: ReturnType<typeof setInterval> | undefined;

onMounted(() => {
  tick = setInterval(() => (now.value = Date.now()), 1000);
});
onBeforeUnmount(() => {
  if (tick) clearInterval(tick);
});

const healthy = computed(
  () =>
    props.service?.active === "active" &&
    props.metricState?.t === "running" &&
    !props.degraded,
);

const stateText = computed(() => {
  if (!props.service?.active || props.service.active === "unknown")
    return t("sysinfo.state_unknown");
  if (healthy.value) return t("sysinfo.state_ok");
  if (props.service.active !== "active") return t("sysinfo.state_stopped");
  return t("sysinfo.state_warn");
});

const stateChip = computed(() => {
  if (healthy.value)
    return { text: t("sysinfo.overview.chip_ok"), tone: "mint" as const };
  if (props.degraded)
    return {
      text: t("sysinfo.overview.chip_sampling"),
      tone: "amber" as const,
    };
  if (props.service?.active !== "active")
    return { text: t("sysinfo.overview.chip_service"), tone: "coral" as const };
  return { text: t("sysinfo.overview.chip_metric"), tone: "amber" as const };
});

function clock(ts?: number | null) {
  if (!ts) return "--";
  const d = new Date(ts * 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

const startedAt = computed(() => clock(props.info?.start_at));
const serviceStartedAt = computed(() => clock(props.versionInfo?.started_at));

const uptime = computed(() => {
  if (!props.info?.start_at) return null;
  const s = Math.max(
    0,
    Math.floor((now.value - props.info.start_at * 1000) / 1000),
  );
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d > 0) return { v: `${d}`, u: t("sysinfo.day_hour", { h }) };
  if (h > 0) return { v: `${h}`, u: t("sysinfo.hour_min", { m }) };
  return { v: `${m}`, u: t("sysinfo.minute") };
});

const version = computed(
  () => props.versionInfo?.version || props.info?.landscape_version || "--",
);
const gitShort = computed(() =>
  props.versionInfo?.git ? props.versionInfo.git.slice(0, 9) : "",
);
const webShort = computed(() =>
  props.versionInfo?.web_index_sha256
    ? props.versionInfo.web_index_sha256.slice(0, 8)
    : "",
);
const versionFoot = computed(() => {
  if (!gitShort.value && !webShort.value) return "--";
  return [
    gitShort.value ? `git ${gitShort.value}` : "",
    webShort.value
      ? `${t("sysinfo.overview.static_page")} ${webShort.value}`
      : "",
  ]
    .filter(Boolean)
    .join(" · ");
});
</script>

<template>
  <div class="pg-stats ov-stats">
    <div class="pg-stat">
      <div class="tp">
        <span class="ico" :data-tone="healthy ? 'ok' : 'warn'">
          <svg viewBox="0 0 24 24">
            <path
              d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"
            />
          </svg>
        </span>
        <span class="k">{{ t("sysinfo.run_state") }}</span>
      </div>
      <div class="v">{{ stateText }}</div>
      <div class="f">
        <span class="ov-chip" :class="`is-${stateChip.tone}`">
          <span class="ov-dot" :class="`is-${stateChip.tone}`"></span>
          {{ stateChip.text }}
        </span>
        <span class="ov-foot">
          {{
            t("sysinfo.overview.service_started", { time: serviceStartedAt })
          }}
        </span>
      </div>
    </div>

    <div class="pg-stat">
      <div class="tp">
        <span class="ico" data-tone="prim">
          <svg viewBox="0 0 24 24">
            <circle cx="12" cy="12" r="10" />
            <path d="M12 6v6l4 2" />
          </svg>
        </span>
        <span class="k">{{ t("sysinfo.uptime") }}</span>
      </div>
      <div class="v">
        <template v-if="uptime">
          {{ uptime.v }}<span class="u">{{ uptime.u }}</span>
        </template>
        <span v-else class="u">--</span>
      </div>
      <div class="f">{{ t("sysinfo.started_at") }} {{ startedAt }}</div>
    </div>

    <div class="pg-stat">
      <div class="tp">
        <span class="ico" data-tone="prim">
          <svg viewBox="0 0 24 24">
            <path
              d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z"
            />
            <path
              d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12"
            />
            <path
              d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"
            />
          </svg>
        </span>
        <span class="k">{{ t("sysinfo.version") }}</span>
      </div>
      <div class="v">{{ version }}</div>
      <div class="f mono">{{ versionFoot }}</div>
    </div>

    <div class="pg-stat">
      <div class="tp">
        <span class="ico" :data-tone="exitActive ? 'ok' : 'gray'">
          <svg viewBox="0 0 24 24">
            <path d="M4 12h12" />
            <path d="m12 7 5 5-5 5" />
            <path d="M20 5v14" />
          </svg>
        </span>
        <span class="k">{{ t("sysinfo.current_exit") }}</span>
      </div>
      <div class="v is-text">{{ exitName || t("sysinfo.exit_none") }}</div>
      <div class="f mono">{{ exitSubtitle }}</div>
    </div>
  </div>
</template>
