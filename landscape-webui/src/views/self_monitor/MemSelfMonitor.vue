<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { ref, computed, onMounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useMetricAutoRefresh } from "@/composables/useMetricAutoRefresh";
import {
  HelpCircleOutline,
  PulseOutline,
  TimeOutline,
} from "@vicons/ionicons5";
import {
  get_memory_modules,
  get_memory_modules_history,
  get_memory_history,
} from "@/api/self_monitor";
import type {
  MemorySnapshot,
  MemorySeriesResponse,
  MemHistoryResponse,
} from "@landscape-router/types/api/schemas";
import { formatSize } from "@/lib/util";
import { useCapabilityStore } from "@/stores/capability";
import { usePreferenceStore } from "@/stores/preference";
import { useQueryState } from "@/composables/useQueryState";
import MemLineChart from "@/components/self_monitor/mem/MemLineChart.vue";
import MemSubsystemTable from "@/components/self_monitor/mem/MemSubsystemTable.vue";

const { t } = useI18n();
const capabilityStore = useCapabilityStore();
const prefStore = usePreferenceStore();

const DEFAULT_TOP_N = 3;

const hasPersistent = computed(() => capabilityStore.HAS("metric_persistent"));
const hasMemTrack = computed(() => capabilityStore.HAS("mem_track"));

const activeTab = useQueryState("tab", "live", ["live", "history"]);

const snapshot = ref<MemorySnapshot | null>(null);
const liveResp = ref<MemorySeriesResponse | null>(null);
const liveLoading = ref(false);

const liveWindow = ref(300);
const liveWindowOptions = computed(() => [
  { label: t("self_monitor.mem.last_5m"), value: 300 },
  { label: t("self_monitor.mem.last_15m"), value: 900 },
  { label: t("self_monitor.mem.last_30m"), value: 1800 },
  { label: t("self_monitor.mem.last_1h"), value: 3600 },
]);

const fetchSnapshot = async () => {
  try {
    snapshot.value = await get_memory_modules();
  } catch (e) {
    console.error(e);
  }
};

const fetchLiveSeries = async () => {
  try {
    liveResp.value = await get_memory_modules_history({
      limit: liveWindow.value,
    });
  } catch (e) {
    console.error(e);
  }
};

const refreshLive = async () => {
  if (liveLoading.value) return;
  liveLoading.value = true;
  try {
    await Promise.all([fetchSnapshot(), fetchLiveSeries()]);
  } finally {
    liveLoading.value = false;
  }
};

useMetricAutoRefresh(
  refreshLive,
  liveLoading,
  () => activeTab.value === "live" && hasMemTrack.value,
);

const meta = computed(() => snapshot.value?.meta);

const trackingDisabled = computed(() => !hasMemTrack.value);

const untracked = computed(() => {
  const value = meta.value?.untracked_bytes;
  if (value === null || value === undefined) return "--";
  const sign = value > 0 ? "+" : "";
  return `${sign}${formatSize(value)}`;
});

const compositionRows = computed(() => {
  const comp = snapshot.value?.meta?.composition;
  if (!comp) return [];
  const rows: Array<{ label: string; value: string }> = [
    {
      label: t("self_monitor.mem.comp_heap"),
      value: formatSize(comp.heap_rss_bytes),
    },
    {
      label: t("self_monitor.mem.comp_thread_stacks"),
      value: formatSize(comp.thread_stacks_rss_bytes),
    },
    {
      label: t("self_monitor.mem.comp_file_backed"),
      value: formatSize(comp.file_backed_rss_bytes),
    },
    {
      label: t("self_monitor.mem.comp_other_anon"),
      value: formatSize(comp.other_anon_rss_bytes),
    },
  ];
  rows.push({
    label: t("self_monitor.mem.comp_bpf"),
    value: formatSize(comp.bpf_rss_bytes ?? 0),
  });
  return rows;
});

const allocatorRows = computed(() => {
  const comp = snapshot.value?.meta?.composition;
  if (!comp) return [];
  const rows: Array<{ label: string; value: string }> = [];
  if (comp.malloc_in_use_bytes != null) {
    rows.push({
      label: t("self_monitor.mem.comp_malloc_in_use"),
      value: formatSize(comp.malloc_in_use_bytes),
    });
  }
  if (comp.malloc_free_held_bytes != null) {
    rows.push({
      label: t("self_monitor.mem.comp_malloc_free_held"),
      value: formatSize(comp.malloc_free_held_bytes),
    });
  }
  if (comp.header_overhead_bytes != null) {
    rows.push({
      label: t("self_monitor.mem.comp_header_overhead"),
      value: formatSize(comp.header_overhead_bytes),
    });
  }
  if (comp.c_heap_estimated_bytes != null) {
    rows.push({
      label: t("self_monitor.mem.comp_c_heap"),
      value: formatSize(comp.c_heap_estimated_bytes),
    });
  }
  return rows;
});

const liveChartSeries = computed(() => {
  const resp = liveResp.value;
  if (!resp || resp.timestamps.length === 0) return [];
  const result = resp.series
    .map((s) => ({
      name: s.subsystem,
      data: resp.timestamps.map(
        (ts, i) => [ts, s.points[i]?.[2] ?? 0] as [number, number],
      ),
    }))
    .filter((s) => s.data.some(([, v]) => v > 0));
  if (resp.meta && resp.meta.length > 0) {
    const rss: [number, number][] = [];
    resp.timestamps.forEach((ts, i) => {
      const rssBytes = resp.meta![i]?.process_rss_bytes;
      if (typeof rssBytes === "number") {
        rss.push([ts, rssBytes]);
      }
    });
    if (rss.length > 0) {
      result.push({ name: t("self_monitor.mem.process_rss"), data: rss });
    }
  }
  return result;
});

const liveHidden = computed<string[]>(() => {
  const resp = liveResp.value;
  if (!resp) return [];
  const latest = new Map<string, number>();
  for (const s of resp.series) {
    const last = s.points.length > 0 ? s.points[s.points.length - 1][2] : 0;
    latest.set(s.subsystem, last);
  }
  const ranked = [...latest.entries()]
    .filter(([, v]) => v > 0)
    .sort((a, b) => b[1] - a[1]);
  const top = new Set(ranked.slice(0, DEFAULT_TOP_N).map(([name]) => name));
  return [...latest.keys()].filter((name) => !top.has(name));
});

const historyResp = ref<MemHistoryResponse | null>(null);
const historyLoading = ref(false);
const historyLoaded = ref(false);
const historyError = ref(false);

const timeRange = ref<number | string | null>(86400);
const useCustomTimeRange = ref(false);
const customTimeRange = ref<[number, number] | null>(null);

const metricMode = ref("live_avg");
const metricModeOptions = computed(() => [
  { label: t("self_monitor.mem.mode_live_avg"), value: "live_avg" },
  { label: t("self_monitor.mem.mode_live_max"), value: "live_max" },
  { label: t("self_monitor.mem.mode_alloc"), value: "alloc" },
  { label: t("self_monitor.mem.mode_free"), value: "free" },
]);

const METRIC_MODE_INDEX: Record<string, number> = {
  live_avg: 0,
  live_max: 1,
  alloc: 2,
  free: 3,
};

const timeRangeOptions = computed(() => [
  { label: t("self_monitor.mem.last_1h"), value: 3600 },
  { label: t("self_monitor.mem.last_6h"), value: 21600 },
  { label: t("self_monitor.mem.last_24h"), value: 86400 },
  { label: t("self_monitor.mem.last_3d"), value: 259200 },
  { label: t("self_monitor.mem.custom_range"), value: "custom" },
]);

const selectedSubsystems = ref<string[]>([]);

const PROCESS_SUBSYSTEM = "(process)";

const subsystemLabel = (name: string) =>
  name === PROCESS_SUBSYSTEM ? t("self_monitor.mem.process_rss") : name;

const subsystemOptions = computed(() =>
  (historyResp.value?.series ?? []).map((s) => ({
    label: subsystemLabel(s.subsystem),
    value: s.subsystem,
  })),
);

const fetchHistory = async () => {
  if (!hasPersistent.value) return;
  historyLoading.value = true;
  historyError.value = false;
  try {
    let start_time = 0;
    let end_time = 0;
    if (useCustomTimeRange.value && customTimeRange.value) {
      start_time = customTimeRange.value[0];
      end_time = customTimeRange.value[1];
    } else if (typeof timeRange.value === "number") {
      start_time = Date.now() - timeRange.value * 1000;
    }
    historyResp.value = await get_memory_history({
      start_time,
      end_time,
      limit: 0,
    });
    historyLoaded.value = true;
  } catch (e) {
    console.error(e);
    historyError.value = true;
  } finally {
    historyLoading.value = false;
  }
};

const historyChartSeries = computed(() => {
  const resp = historyResp.value;
  if (!resp || resp.timestamps.length === 0) return [];
  const idx = METRIC_MODE_INDEX[metricMode.value] ?? 0;
  const filter = selectedSubsystems.value;
  return resp.series
    .filter((s) => filter.length === 0 || filter.includes(s.subsystem))
    .map((s) => ({
      name: subsystemLabel(s.subsystem),
      data: resp.timestamps.map(
        (ts, i) => [ts, s.points[i]?.[idx] ?? 0] as [number, number],
      ),
    }));
});

const historyHidden = computed<string[]>(() => {
  const ranked = historyChartSeries.value
    .map((s) => ({
      name: s.name,
      peak: s.data.reduce((max, [, v]) => (v > max ? v : max), 0),
    }))
    .sort((a, b) => b.peak - a.peak);
  const top = new Set(ranked.slice(0, DEFAULT_TOP_N).map((s) => s.name));
  return ranked.filter((s) => !top.has(s.name)).map((s) => s.name);
});

watch(timeRange, (newVal) => {
  if (newVal === "custom") {
    useCustomTimeRange.value = true;
  } else {
    useCustomTimeRange.value = false;
    customTimeRange.value = null;
    fetchHistory();
  }
});

watch(customTimeRange, () => {
  if (useCustomTimeRange.value && customTimeRange.value) {
    fetchHistory();
  }
});

watch(activeTab, (tab) => {
  if (tab === "live") refreshLive();
  if (tab === "history" && hasPersistent.value && !historyLoaded.value) {
    fetchHistory();
  }
});

onMounted(() => {
  capabilityStore.LOAD();
  refreshLive();
});
</script>

<template>
  <div class="pg-page mem-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("self_monitor.mem.title") }}</h1>
        <div class="pg-lede">{{ t("self_monitor.mem.page_lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-tooltip trigger="hover">
          <template #trigger>
            <n-tag size="small" :bordered="false" type="success">
              {{ t("self_monitor.mem.enabled") }}
            </n-tag>
          </template>
          {{ t("self_monitor.mem.enabled_tip") }}
        </n-tooltip>
      </div>
    </div>

    <div v-if="trackingDisabled" class="pg-sec__empty">
      <n-empty :description="t('self_monitor.mem.need_mem_track')" />
    </div>

    <template v-else>
      <div class="pg-stats">
        <div class="pg-stat">
          <div class="tp">
            <span
              class="ico"
              style="
                background: color-mix(
                  in srgb,
                  var(--hig-accent) 12%,
                  transparent
                );
                color: var(--hig-accent);
              "
            >
              <svg viewBox="0 0 24 24">
                <rect x="4" y="6" width="16" height="12" rx="2" />
                <path d="M8 6V4M16 6V4M8 20v-2M16 20v-2" />
              </svg>
            </span>
            <span class="k">{{ t("self_monitor.mem.process_rss") }}</span>
          </div>
          <div class="v">
            {{
              meta?.process_rss_bytes != null
                ? formatSize(meta.process_rss_bytes)
                : "—"
            }}
          </div>
          <div class="f">{{ t("self_monitor.mem.rss_note") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span
              class="ico"
              style="
                background: color-mix(
                  in srgb,
                  var(--hig-text3) 12%,
                  transparent
                );
                color: var(--hig-text2);
              "
            >
              <svg viewBox="0 0 24 24">
                <path d="M12 3 4 7v10l8 4 8-4V7z" />
                <path d="M4 7l8 4 8-4" />
              </svg>
            </span>
            <span class="k">{{ t("self_monitor.mem.process_vsz") }}</span>
          </div>
          <div class="v">
            {{
              meta?.process_virtual_bytes != null
                ? formatSize(meta.process_virtual_bytes)
                : "—"
            }}
          </div>
          <div class="f">{{ t("self_monitor.mem.vsz_note") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span
              class="ico"
              style="
                background: color-mix(in srgb, var(--hig-ok) 12%, transparent);
                color: var(--hig-ok);
              "
            >
              <svg viewBox="0 0 24 24">
                <ellipse cx="12" cy="6" rx="7" ry="3" />
                <path d="M5 6v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6" />
                <path d="M5 12v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6" />
              </svg>
            </span>
            <span class="k">{{ t("self_monitor.mem.total_live") }}</span>
          </div>
          <div class="v" style="color: var(--hig-ok)">
            {{
              meta?.total_live_bytes != null
                ? formatSize(meta.total_live_bytes)
                : "—"
            }}
          </div>
          <div class="f">
            {{
              t("self_monitor.mem.total_live_note", {
                count: snapshot?.modules?.length ?? 0,
              })
            }}
          </div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span
              class="ico"
              style="
                background: color-mix(
                  in srgb,
                  var(--hig-warn) 12%,
                  transparent
                );
                color: var(--hig-warn);
              "
            >
              <svg viewBox="0 0 24 24">
                <circle cx="12" cy="12" r="8" />
                <path d="M9.5 9.5a2.5 2.5 0 1 1 3.6 2.3c-.7.4-1.1 1-1.1 1.7" />
                <path d="M12 17h.01" />
              </svg>
            </span>
            <span class="k">{{ t("self_monitor.mem.untracked") }}</span>
          </div>
          <div
            class="v"
            :style="{
              color:
                (meta?.untracked_bytes ?? 0) > 0
                  ? 'var(--hig-warn)'
                  : 'var(--hig-text)',
            }"
          >
            {{ untracked }}
          </div>
          <div class="f">
            <n-tooltip trigger="hover">
              <template #trigger>
                <span class="mem-help">
                  <n-icon size="14"><HelpCircleOutline /></n-icon>
                  {{ t("self_monitor.mem.untracked_note") }}
                </span>
              </template>
              <n-flex vertical size="small">
                <span>{{ t("self_monitor.mem.untracked_tip") }}</span>
                <template v-if="compositionRows.length > 0">
                  <n-divider style="margin: 4px 0" />
                  <div style="font-weight: 600; margin-bottom: 2px">
                    {{ t("self_monitor.mem.composition") }}
                  </div>
                  <n-flex
                    v-for="row in compositionRows"
                    :key="row.label"
                    justify="space-between"
                    size="large"
                    style="gap: 24px"
                  >
                    <span>{{ row.label }}</span>
                    <span style="font-weight: 600">{{ row.value }}</span>
                  </n-flex>
                  <n-divider style="margin: 4px 0" />
                  <div v-if="meta?.composition?.pss_bytes != null">
                    {{ t("self_monitor.mem.comp_pss") }}:
                    {{ formatSize(meta.composition.pss_bytes) }}
                  </div>
                  <div v-if="meta?.composition?.bpf_pss_bytes != null">
                    {{ t("self_monitor.mem.comp_bpf_pss") }}:
                    {{ formatSize(meta.composition.bpf_pss_bytes) }}
                  </div>
                  <span>{{ t("self_monitor.mem.comp_pss_tip") }}</span>
                  <template v-if="allocatorRows.length > 0">
                    <n-divider style="margin: 4px 0" />
                    <strong>{{ t("self_monitor.mem.allocator") }}</strong>
                    <span>{{ t("self_monitor.mem.allocator_tip") }}</span>
                    <n-flex
                      v-for="row in allocatorRows"
                      :key="row.label"
                      justify="space-between"
                      size="large"
                    >
                      <span>{{ row.label }}</span>
                      <strong>{{ row.value }}</strong>
                    </n-flex>
                  </template>
                </template>
              </n-flex>
            </n-tooltip>
          </div>
        </div>
      </div>

      <div
        class="pg-switch mem-switch"
        role="radiogroup"
        :aria-label="t('self_monitor.mem.title')"
      >
        <label>
          <input
            v-model="activeTab"
            type="radio"
            name="mem-view"
            value="live"
          />
          <n-icon :component="PulseOutline" :size="16" aria-hidden="true" />
          <span>{{ t("self_monitor.mem.live") }}</span>
        </label>
        <label v-if="hasPersistent">
          <input
            v-model="activeTab"
            type="radio"
            name="mem-view"
            value="history"
          />
          <n-icon :component="TimeOutline" :size="16" aria-hidden="true" />
          <span>{{ t("self_monitor.mem.history") }}</span>
        </label>
      </div>

      <div v-if="activeTab === 'live'" class="mem-pane">
        <div class="mem-bar">
          <n-select
            v-model:value="liveWindow"
            :options="liveWindowOptions"
            style="width: 140px"
            :disabled="liveLoading"
            @update:value="refreshLive"
          />
          <n-tooltip trigger="hover">
            <template #trigger>
              <span class="mem-help">
                <n-icon :size="14"><HelpCircleOutline /></n-icon>
              </span>
            </template>
            {{ t("self_monitor.mem.legend_hint") }}
          </n-tooltip>
        </div>

        <n-card size="small" class="mem-chart">
          <MemLineChart
            v-if="liveChartSeries.length > 0"
            :series="liveChartSeries"
            :x-axis-title="t('self_monitor.mem.time_window')"
            :y-axis-title="t('self_monitor.mem.live_bytes')"
            :value-formatter="formatSize"
            :hidden-by-default="liveHidden"
            :dashed-names="[t('self_monitor.mem.process_rss')]"
            height="280px"
          />
          <n-empty
            v-else
            :description="t('self_monitor.mem.live_empty')"
            class="mem-chart__empty"
          />
        </n-card>

        <n-card size="small" class="mem-table">
          <MemSubsystemTable :modules="snapshot?.modules ?? []" />
        </n-card>
      </div>

      <div
        v-else-if="activeTab === 'history' && hasPersistent"
        class="mem-pane"
      >
        <div class="mem-bar">
          <n-select
            v-model:value="timeRange"
            :options="timeRangeOptions"
            style="width: 140px"
          />
          <n-date-picker
            v-if="useCustomTimeRange"
            v-model:value="customTimeRange"
            type="datetimerange"
            clearable
            style="width: 300px"
            format="yyyy-MM-dd HH:mm"
            :is-date-disabled="(ts: number) => ts > Date.now()"
            :time-picker-props="{ timeZone: prefStore.timezone }"
          />
          <n-select
            v-model:value="metricMode"
            :options="metricModeOptions"
            style="width: 160px"
          />
          <n-select
            v-model:value="selectedSubsystems"
            multiple
            clearable
            filterable
            max-tag-count="responsive"
            :options="subsystemOptions"
            :placeholder="t('self_monitor.mem.all_subsystems')"
            style="width: 260px"
          />
          <n-button
            type="primary"
            :loading="historyLoading"
            @click="fetchHistory"
          >
            {{ t("self_monitor.mem.query") }}
          </n-button>
          <n-tooltip trigger="hover">
            <template #trigger>
              <span class="mem-help">
                <n-icon :size="14"><HelpCircleOutline /></n-icon>
              </span>
            </template>
            <div>{{ t("self_monitor.mem.legend_hint") }}</div>
            <div>{{ t("self_monitor.mem.zero_fill_tip") }}</div>
          </n-tooltip>
        </div>

        <n-card size="small" class="mem-chart mem-chart--history">
          <MemLineChart
            v-if="historyChartSeries.length > 0"
            :series="historyChartSeries"
            :x-axis-title="t('self_monitor.mem.time_range')"
            :y-axis-title="
              metricMode === 'alloc' || metricMode === 'free'
                ? t('self_monitor.mem.bytes_per_min')
                : t('self_monitor.mem.live_bytes')
            "
            :value-formatter="formatSize"
            :hidden-by-default="historyHidden"
            height="360px"
          />
          <n-empty
            v-else-if="historyError"
            :description="t('self_monitor.mem.query_failed')"
            class="mem-chart__empty"
          />
          <n-empty
            v-else-if="historyLoaded"
            :description="t('self_monitor.mem.history_empty')"
            class="mem-chart__empty"
          />
          <div v-else class="mem-chart__loading">
            <n-spin size="small" :description="t('common.loading')" />
          </div>
        </n-card>
      </div>
    </template>
  </div>
</template>

<style scoped>
.mem-page {
  min-width: 0;
}
/* 一栏到底：工具条 → 曲线卡 → 明细表卡。曲线与表格都给固定高度，
   页面在 900 高的窗口里滚动，而不是把图挤成一条线（旧版靠 flex:1 撑满）。 */
.mem-pane {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}
.mem-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}
.mem-help {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--hig-text3);
  font-size: 12px;
  cursor: help;
}
.mem-chart :deep(.n-card-content) {
  padding: 8px;
}
.mem-chart__empty {
  min-height: 280px;
  justify-content: center;
}
.mem-chart--history :deep(.n-card-content) {
  min-height: 360px;
}
.mem-chart__loading {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 360px;
}
/* 表格卡与其它页的 .pg-card 同口径：卡片兜边、表头表行沿用全局 32 行高、横向内距 20。
   高度要压在 n-card 根上：内容层给 height 只在不带 flex 的 n-card 里生效，
   n-card 自身仍是内容高度，表格 flex-height 就塌成表头一条（DT-746）。 */
.mem-table {
  height: 380px;
}
.mem-table :deep(.n-card-content) {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 0;
  box-sizing: border-box;
  min-height: 0;
}
.mem-table :deep(.n-card-content) > * {
  flex: 1;
  min-height: 0;
}
</style>
