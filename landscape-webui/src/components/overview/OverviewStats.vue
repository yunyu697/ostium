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
    return { text: t("sysinfo.overview.chip_ok"), tone: "ok" as const };
  if (props.degraded)
    return {
      text: t("sysinfo.overview.chip_sampling"),
      tone: "warn" as const,
    };
  if (props.service?.active !== "active")
    return { text: t("sysinfo.overview.chip_service"), tone: "bad" as const };
  return { text: t("sysinfo.overview.chip_metric"), tone: "warn" as const };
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
const webGitShort = computed(() =>
  props.versionInfo?.web_git ? props.versionInfo.web_git.slice(0, 9) : "",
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
    webGitShort.value
      ? `${t("sysinfo.overview.web_git")} ${webGitShort.value}`
      : "",
    webShort.value
      ? `${t("sysinfo.overview.static_page")} ${webShort.value}`
      : "",
  ]
    .filter(Boolean)
    .join(" · ");
});
</script>

<template>
  <!--
    读数条，不是四张卡：稿 T1 顶部就一条「现在」，四项并排、点带阈值色。
    卡会吃掉一整行高度、还把「这台设备」的读数拆成两处；条只占 44。
  -->
  <div class="ov-strip">
    <span class="si">
      <span class="ov-dot" :class="`is-${stateChip.tone}`"></span>
      <span class="k">{{ t("sysinfo.run_state") }}</span>
      <span class="v">{{ stateText }}</span>
      <span
        class="ov-chip"
        :class="`is-${stateChip.tone}`"
        :title="
          t('sysinfo.overview.service_started', { time: serviceStartedAt })
        "
        >{{ stateChip.text }}</span
      >
    </span>
    <span class="sep"></span>
    <span class="si">
      <span class="k">{{ t("sysinfo.uptime") }}</span>
      <span class="v">
        <template v-if="uptime"
          >{{ uptime.v }}<i class="u">{{ uptime.u }}</i></template
        >
        <template v-else>--</template>
      </span>
      <span class="foot">{{ t("sysinfo.started_at") }} {{ startedAt }}</span>
    </span>
    <span class="sep"></span>
    <span class="si">
      <span class="k">{{ t("sysinfo.version") }}</span>
      <span class="v">{{ version }}</span>
      <span class="foot mono">{{ versionFoot }}</span>
    </span>
    <span class="sep"></span>
    <span class="si">
      <span class="ov-dot" :class="exitActive ? 'is-ok' : 'is-idle'"></span>
      <span class="k">{{ t("sysinfo.current_exit") }}</span>
      <span class="v">{{ exitName || t("sysinfo.exit_none") }}</span>
      <span class="foot mono">{{ exitSubtitle }}</span>
    </span>
    <span v-if="!healthy" class="hint">
      <span class="ov-dot is-warn"></span>
      {{ t("sysinfo.overview.strip_hint_degraded") }}
    </span>
  </div>
</template>
