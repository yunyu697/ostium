<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { ref, computed, onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { useMetricStore } from "@/stores/status_metric";
import { useHistoryIpStats } from "@/composables/useHistoryIpStats";
import { formatSize } from "@/lib/util";
import { Renew } from "@vicons/carbon";
import HistoryIpStatsList from "@/components/metric/connect/history/HistoryIpStatsList.vue";
import ConnectViewSwitcher from "@/components/metric/connect/ConnectViewSwitcher.vue";
import FlowSelect from "@/components/flow/FlowSelect.vue";
import type {
  ConnectSortKey,
  SortOrder,
} from "@landscape-router/types/api/schemas";
import { usePreferenceStore } from "@/stores/preference";

const { direction } = defineProps<{ direction: "src" | "dst" }>();

const metricStore = useMetricStore();
const prefStore = usePreferenceStore();
const route = useRoute();
const { t } = useI18n();

const { stats, loading, failed, hasResult, query, invalidate } =
  useHistoryIpStats(direction);

const timeRange = ref<number | "custom" | null>(300); // default 5 minutes
const queryLimit = ref<number | null>(100);
const initialFlow = route.query.flow_id;
const flowId = ref<number | null>(
  typeof initialFlow === "string" && /^\d+$/.test(initialFlow)
    ? Number(initialFlow)
    : null,
);
const ipSearch = ref(typeof route.query.ip === "string" ? route.query.ip : "");
const useCustomTimeRange = computed(() => timeRange.value === "custom");
const customTimeRange = ref<[number, number] | null>(null);

// Sort state
const sortKey = ref<ConnectSortKey>("egress");
const sortOrder = ref<SortOrder>("desc");

const globalStats = computed(() => metricStore.global_history_stats);

/** 三个合计只对本次查询结果求和（limit 可能截断），文案里也写清口径。 */
const rangeTotals = computed(() => {
  const rows = stats.value ?? [];
  return rows.reduce(
    (acc, row) => {
      acc.conns += row.connect_count || 0;
      acc.egress += row.total_egress_bytes || 0;
      acc.ingress += row.total_ingress_bytes || 0;
      return acc;
    },
    { conns: 0, egress: 0, ingress: 0 },
  );
});

const timeRangeOptions = computed(() => [
  { label: t("metric.connect.filter.last_5m"), value: 300 },
  { label: t("metric.connect.filter.last_15m"), value: 900 },
  { label: t("metric.connect.filter.last_1h"), value: 3600 },
  { label: t("metric.connect.filter.last_6h"), value: 21600 },
  { label: t("metric.connect.filter.last_24h"), value: 86400 },
  { label: t("metric.connect.filter.last_3d"), value: 259200 },
  { label: t("metric.connect.filter.custom_range"), value: "custom" },
  { label: t("metric.connect.filter.all_status"), value: null },
]);

const limitOptions = computed(() => [
  { label: t("metric.connect.filter.limit_100"), value: 100 },
  { label: t("metric.connect.filter.limit_500"), value: 500 },
  { label: t("metric.connect.filter.limit_1000"), value: 1000 },
  { label: t("metric.connect.filter.unlimited"), value: null },
]);

function fetchStats() {
  const range = timeRange.value;
  const custom = range === "custom" ? customTimeRange.value : null;
  return query({
    start_time:
      typeof range === "number" ? Date.now() - range * 1000 : custom?.[0],
    end_time: custom?.[1],
    limit: queryLimit.value ?? undefined,
    flowId: flowId.value,
    ip: ipSearch.value,
    sort_key: sortKey.value,
    sort_order: sortOrder.value,
  });
}

const handleSortChange = ({
  key,
  order,
}: {
  key: ConnectSortKey;
  order: SortOrder;
}) => {
  sortKey.value = key;
  sortOrder.value = order;
  fetchStats();
};

watch(
  timeRange,
  (range) => {
    if (range !== "custom") customTimeRange.value = null;
  },
  { flush: "sync" },
);

watch(
  [timeRange, queryLimit, flowId, customTimeRange],
  ([range], [previousRange]) => {
    if (range === "custom" && previousRange !== "custom") return;
    return fetchStats();
  },
);

// Debounced query
watch(ipSearch, (_, __, onCleanup) => {
  invalidate();
  const timer = setTimeout(fetchStats, 600);
  onCleanup(() => clearTimeout(timer));
});

onMounted(() => {
  fetchStats();
  if (!metricStore.global_history_stats || metricStore.globalStatsFailed) {
    metricStore.UPDATE_GLOBAL_HISTORY_STATS();
  }
});
</script>

<template>
  <div class="pg-page history-ip-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">
          {{ $t(`metric.connect.stats.history_${direction}`) }}
        </h1>
        <div class="pg-lede">{{ $t("metric.connect.page_lede_history") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button
          v-if="metricStore.globalStatsFailed"
          type="error"
          secondary
          size="small"
          :loading="metricStore.globalStatsLoading"
          @click="metricStore.UPDATE_GLOBAL_HISTORY_STATS()"
        >
          {{ t("metric.connect.history_state.totals_failed") }}
        </n-button>
        <n-tooltip v-else trigger="hover">
          <template #trigger>
            <n-button
              secondary
              :loading="metricStore.globalStatsLoading"
              @click="metricStore.UPDATE_GLOBAL_HISTORY_STATS(true)"
            >
              <template #icon>
                <n-icon><Renew /></n-icon>
              </template>
              {{ t("metric.connect.stats.refresh_summary") }}
            </n-button>
          </template>
          {{ t("metric.connect.stats.last_summary_time") }}:
          <n-time
            v-if="globalStats && globalStats.last_calculate_time > 0"
            :time="globalStats.last_calculate_time"
            format="yyyy-MM-dd HH:mm:ss"
          />
          <span v-else>--</span>
        </n-tooltip>
      </div>
    </div>

    <ConnectViewSwitcher />

    <div class="ip-bar">
      <n-input
        v-model:value="ipSearch"
        :placeholder="$t(`metric.connect.filter.search_${direction}`)"
        clearable
        style="width: 180px"
        :disabled="loading"
      />
      <FlowSelect v-model="flowId" :disabled="loading" width="130px" />
      <n-select
        v-model:value="timeRange"
        :options="timeRangeOptions"
        :disabled="loading"
        style="width: 150px"
      />
      <n-date-picker
        v-if="useCustomTimeRange"
        v-model:value="customTimeRange"
        type="datetimerange"
        :disabled="loading"
        clearable
        style="width: 360px"
        format="yyyy-MM-dd HH:mm"
        :is-date-disabled="(ts: number) => ts > Date.now()"
        :time-picker-props="{ timeZone: prefStore.timezone }"
      />
      <n-select
        v-model:value="queryLimit"
        :options="limitOptions"
        :disabled="loading"
        style="width: 150px"
      />
      <n-button
        @click="fetchStats"
        :type="failed ? 'error' : 'primary'"
        :loading="loading"
        >{{
          $t(
            failed
              ? "metric.connect.history_state.failed"
              : "metric.connect.stats.query",
          )
        }}</n-button
      >
    </div>

    <div v-if="hasResult" class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-text">
            <svg viewBox="0 0 24 24">
              <circle cx="7" cy="8" r="2.5" />
              <circle cx="17" cy="16" r="2.5" />
              <path d="M9 9.5 15 14.5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.stat_nodes") }}</span>
        </div>
        <div class="v">{{ stats.length }}</div>
        <div class="f">{{ $t("metric.connect.stat_query_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-text">
            <svg viewBox="0 0 24 24">
              <path d="M4 8h16M4 16h16" />
              <circle cx="9" cy="8" r="1.2" />
              <circle cx="15" cy="16" r="1.2" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.col.total_conns") }}</span>
        </div>
        <div class="v">{{ rangeTotals.conns }}</div>
        <div class="f">{{ $t("metric.connect.stat_query_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-up">
            <svg viewBox="0 0 24 24">
              <path d="M12 19V6M6 11l6-5 6 5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.col.total_egress") }}</span>
        </div>
        <div class="v">{{ formatSize(rangeTotals.egress) }}</div>
        <div class="f">{{ $t("metric.connect.stat_query_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-down">
            <svg viewBox="0 0 24 24">
              <path d="M12 5v13M6 13l6 5 6-5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.col.total_ingress") }}</span>
        </div>
        <div class="v">{{ formatSize(rangeTotals.ingress) }}</div>
        <div class="f">{{ $t("metric.connect.stat_query_note") }}</div>
      </div>
    </div>

    <n-spin :show="loading">
      <HistoryIpStatsList
        v-if="hasResult"
        :stats="stats"
        :title="$t(`metric.connect.stats.history_${direction}`)"
        :show-geo-lookup="direction === 'dst'"
        :ip-label="$t(`metric.connect.col.${direction}_ip`)"
        :sort-key="sortKey"
        :sort-order="sortOrder"
        @update:sort="handleSortChange"
        @search:ip="(ip) => (ipSearch = ip)"
      />
    </n-spin>
  </div>
</template>

<style scoped>
.ip-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}
/* 与连接表同一套方向语义：上行强调青、下行成功绿。 */
.tone-up {
  color: var(--hig-accent);
}
.tone-down {
  color: var(--hig-ok);
}
.tone-text {
  color: var(--hig-text2);
}
@media (max-width: 760px) {
  .ip-bar {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .ip-bar > * {
    width: 100% !important;
    min-width: 0;
  }
}
</style>
