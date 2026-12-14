<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { ref, computed, reactive, onMounted, onScopeDispose, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute } from "vue-router";
import { createConnectionFilter } from "@/lib/metric/connectionFilter";
import { useLatestHistoryQuery } from "@/composables/useLatestHistoryQuery";
import { get_connect_history } from "@/api/metric";
import { formatSize, formatCount } from "@/lib/util";
import { useMetricStore } from "@/stores/status_metric";
import { useFrontEndStore } from "@/stores/front_end_config";
import ConnectList from "@/components/metric/connect/ConnectList.vue";
import FlowSelect from "@/components/flow/FlowSelect.vue";
import type { ConnectHistoryStatus } from "@landscape-router/types/api/schemas";
import { usePreferenceStore } from "@/stores/preference";
import { Renew } from "@vicons/carbon";
import ConnectViewSwitcher from "@/components/metric/connect/ConnectViewSwitcher.vue";

const prefStore = usePreferenceStore();
const metricStore = useMetricStore();
const route = useRoute();
const { t } = useI18n();

const frontEndStore = useFrontEndStore();

// 1. Declare all base reactive states.
const historicalData = ref<ConnectHistoryStatus[]>([]);
const matchedTotal = ref(0);
const timeRange = ref<number | string | null>(300); // default 5 minutes (300s)
const historyFilter = reactive(createConnectionFilter());
// 与后端 sqlite 查询偏移上限保持一致,防止翻页超过 offset clamp 后重复展示同一页。
const MAX_PAGE_OFFSET = 10_000;

const pagination = reactive({
  page: 1,
  pageSize: 50, // Default 50
  itemCount: 0,
  showSizePicker: true,
  pageSizes: [50, 100, 200],
  "onUpdate:page": (page: number) => {
    pagination.page = page;
    fetchHistory();
  },
  onUpdatePageSize: (pageSize: number) => {
    pagination.pageSize = pageSize;
    pagination.page = 1;
    fetchHistory();
  },
});
const sortKey = computed(() => frontEndStore.history_conn_sort_key);
const sortOrder = computed(() => frontEndStore.history_conn_sort_order);

// Global history stats
const globalStats = computed(() => metricStore.global_history_stats);
const { loading, failed, hasResult, run, invalidate } = useLatestHistoryQuery();

// Custom time range.
const useCustomTimeRange = ref(false);
const customTimeRange = ref<[number, number] | null>(null);

// 2. Option constants
const protocolOptions = computed(() => [
  { label: t("metric.connect.all_types"), value: null },
  { label: "TCP", value: 6 },
  { label: "UDP", value: 17 },
  { label: "ICMP", value: 1 },
  { label: "ICMPv6", value: 58 },
]);

// Direction options.
const gressOptions = computed(() => [
  { label: t("metric.connect.all_types"), value: null },
  { label: t("metric.connect.filter.gress_egress"), value: 1 },
  { label: t("metric.connect.filter.gress_ingress"), value: 0 },
]);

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

// 3. Data fetching actions
let debounceTimer: ReturnType<typeof setTimeout> | undefined;
onScopeDispose(() => clearTimeout(debounceTimer));
const fetchHistory = () => {
  clearTimeout(debounceTimer);
  let startTime: number | undefined;
  let endTime: number | undefined;

  if (useCustomTimeRange.value && customTimeRange.value) {
    // Use custom time range.
    startTime = customTimeRange.value[0];
    endTime = customTimeRange.value[1];
  } else if (timeRange.value !== null && timeRange.value !== "custom") {
    // Use relative time range.
    startTime = Date.now() - (timeRange.value as number) * 1000;
  }

  return run(
    () =>
      get_connect_history({
        start_time: startTime,
        end_time: endTime,
        limit: pagination.pageSize,
        offset: (pagination.page - 1) * pagination.pageSize,
        src_ip: historyFilter.src_ip || undefined,
        dst_ip: historyFilter.dst_ip || undefined,
        port_start: historyFilter.port_start || undefined,
        port_end: historyFilter.port_end || undefined,
        l3_proto: historyFilter.l3_proto || undefined,
        l4_proto: historyFilter.l4_proto || undefined,
        flow_id: historyFilter.flow_id ?? undefined,
        gress: historyFilter.gress ?? undefined,
        ifindex: historyFilter.ifindex ?? undefined,
        sort_key: sortKey.value,
        sort_order: sortOrder.value,
      }),
    (response) => {
      const itemCount = Math.min(response.total, MAX_PAGE_OFFSET);
      // 过滤条件收紧导致 total 缩小后,若当前页已越界则回到最后一页并重新请求:
      // 程序赋值不会触发 onUpdate:page,否则列表停留在越界页(空白/陈旧数据)。
      const maxPage = Math.max(1, Math.ceil(itemCount / pagination.pageSize));
      if (pagination.page > maxPage) {
        pagination.page = maxPage;
        void fetchHistory();
        return;
      }
      historicalData.value = response.items;
      matchedTotal.value = response.total;
      pagination.itemCount = itemCount;
    },
  );
};

const resetHistoryFilter = () => {
  Object.assign(historyFilter, createConnectionFilter());
  pagination.page = 1;
  fetchHistory();
};

const handleSearchTuple = (history: ConnectHistoryStatus) => {
  historyFilter.src_ip = history.src_ip;
  historyFilter.dst_ip = history.dst_ip;
  historyFilter.port_start = history.src_port;
  historyFilter.port_end = history.dst_port;
  historyFilter.ifindex = history.ifindex;
};

function queryString(value: unknown) {
  const raw = Array.isArray(value) ? value[0] : value;
  return typeof raw === "string" && raw.length > 0 ? raw : undefined;
}

function queryNumber(value: unknown) {
  const raw = queryString(value);
  if (raw === undefined) return null;
  const parsed = Number(raw);
  return Number.isFinite(parsed) ? parsed : null;
}

// 4. Computed values
const historyTotalStats = computed(() => {
  const stats = {
    totalIngressBytes: 0,
    totalEgressBytes: 0,
    totalIngressPkts: 0,
    totalEgressPkts: 0,
  };
  historicalData.value.forEach((item) => {
    stats.totalIngressBytes += item.total_ingress_bytes || 0;
    stats.totalEgressBytes += item.total_egress_bytes || 0;
    stats.totalIngressPkts += item.total_ingress_pkts || 0;
    stats.totalEgressPkts += item.total_egress_pkts || 0;
  });
  return stats;
});

// 5. Watchers & lifecycle
// Watch time range selection and toggle custom mode.
watch(timeRange, (newVal) => {
  if (newVal === "custom") {
    useCustomTimeRange.value = true;
  } else {
    useCustomTimeRange.value = false;
    customTimeRange.value = null;
    pagination.page = 1;
    fetchHistory();
  }
});

// Watch custom range changes.
watch(customTimeRange, () => {
  if (useCustomTimeRange.value && customTimeRange.value) {
    pagination.page = 1;
    fetchHistory();
  }
});

// Auto-query on sort changes.
watch([sortKey, sortOrder], () => {
  pagination.page = 1;
  fetchHistory();
});

// Debounced query: trigger 800ms after typing stops.
watch(
  historyFilter,
  () => {
    invalidate();
    if (debounceTimer) {
      clearTimeout(debounceTimer);
    }
    debounceTimer = setTimeout(() => {
      pagination.page = 1;
      fetchHistory();
    }, 800); // 800ms delay
  },
  { deep: true, flush: "sync" },
);

onMounted(() => {
  // Initialize filters from route query params.
  const srcIp = queryString(route.query.src_ip);
  const dstIp = queryString(route.query.dst_ip);
  const portStart = queryNumber(route.query.port_start);
  const portEnd = queryNumber(route.query.port_end);
  const flowId = queryNumber(route.query.flow_id);
  const ifindex = queryNumber(route.query.ifindex);

  if (srcIp) historyFilter.src_ip = srcIp;
  if (dstIp) historyFilter.dst_ip = dstIp;
  if (portStart !== null) historyFilter.port_start = portStart;
  if (portEnd !== null) historyFilter.port_end = portEnd;
  if (flowId !== null) historyFilter.flow_id = flowId;
  if (ifindex !== null) historyFilter.ifindex = ifindex;

  metricStore.UPDATE_GLOBAL_HISTORY_STATS();
  fetchHistory();
});
</script>

<template>
  <div class="pg-page history-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("metric.connect.title") }}</h1>
        <div class="pg-lede">{{ t("metric.connect.page_lede_history") }}</div>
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

    <div class="conn-bar">
      <n-input
        v-model:value="historyFilter.src_ip"
        :placeholder="$t('metric.connect.filter.src_ip')"
        clearable
        style="width: 120px"
      />
      <n-input
        v-model:value="historyFilter.dst_ip"
        :placeholder="$t('metric.connect.filter.dst_ip')"
        clearable
        style="width: 120px"
      />
      <n-input-group style="width: 190px">
        <n-input-number
          v-model:value="historyFilter.port_start"
          :placeholder="$t('metric.connect.filter.port_start')"
          :show-button="false"
          clearable
        />
        <n-input-group-label>=></n-input-group-label>
        <n-input-number
          v-model:value="historyFilter.port_end"
          :placeholder="$t('metric.connect.filter.port_end')"
          :show-button="false"
          clearable
        />
      </n-input-group>
      <n-select
        v-model:value="historyFilter.l4_proto"
        :placeholder="$t('metric.connect.filter.proto')"
        :options="protocolOptions"
        clearable
        style="width: 110px"
      />
      <n-select
        v-model:value="historyFilter.gress"
        :placeholder="$t('metric.connect.filter.gress')"
        :options="gressOptions"
        clearable
        style="width: 100px"
      />
      <FlowSelect v-model="historyFilter.flow_id" width="110px" />

      <n-select
        v-model:value="timeRange"
        :options="timeRangeOptions"
        style="width: 140px"
      />

      <!-- Custom range picker -->
      <n-date-picker
        v-if="useCustomTimeRange"
        v-model:value="customTimeRange"
        type="datetimerange"
        clearable
        style="width: 360px"
        format="yyyy-MM-dd HH:mm"
        :is-date-disabled="(ts: number) => ts > Date.now()"
        :time-picker-props="{ timeZone: prefStore.timezone }"
      />

      <n-button-group>
        <n-button
          @click="fetchHistory"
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
        <n-button @click="resetHistoryFilter">{{
          $t("metric.connect.stats.reset")
        }}</n-button>
      </n-button-group>
    </div>

    <!-- 匹配总数 / 本页上传 / 本页下载 / 上传包 / 下载包：五项按最小宽自动折行，
         1440 下正好一行五张。 -->
    <div v-if="hasResult" class="pg-stats pg-stats--5">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-text">
            <svg viewBox="0 0 24 24">
              <circle cx="7" cy="8" r="2.5" />
              <circle cx="17" cy="16" r="2.5" />
              <path d="M9 9.5 15 14.5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.stat_matched") }}</span>
        </div>
        <div class="v">{{ matchedTotal }}</div>
        <div class="f">
          {{
            $t("metric.connect.stats.matches_on_page", {
              count: historicalData.length,
            })
          }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-up">
            <svg viewBox="0 0 24 24">
              <path d="M12 19V6M6 11l6-5 6 5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.stats.page_egress") }}</span>
        </div>
        <div class="v">
          {{ formatSize(historyTotalStats.totalEgressBytes) }}
        </div>
        <div class="f">{{ $t("metric.connect.stat_page_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-down">
            <svg viewBox="0 0 24 24">
              <path d="M12 5v13M6 13l6 5 6-5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.stats.page_ingress") }}</span>
        </div>
        <div class="v">
          {{ formatSize(historyTotalStats.totalIngressBytes) }}
        </div>
        <div class="f">{{ $t("metric.connect.stat_page_note") }}</div>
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
          <span class="k">{{
            $t("metric.connect.stats.page_ingress_pkts")
          }}</span>
        </div>
        <div class="v is-text">
          {{ formatCount(historyTotalStats.totalIngressPkts) }} pkt
        </div>
        <div class="f">{{ $t("metric.connect.stat_page_note") }}</div>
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
          <span class="k">{{
            $t("metric.connect.stats.page_egress_pkts")
          }}</span>
        </div>
        <div class="v is-text">
          {{ formatCount(historyTotalStats.totalEgressPkts) }} pkt
        </div>
        <div class="f">{{ $t("metric.connect.stat_page_note") }}</div>
      </div>
    </div>

    <n-card size="small" class="pg-card conn-card">
      <ConnectList
        mode="history"
        :items="historicalData"
        :show-empty="hasResult && !loading && !failed && !historicalData.length"
        v-model:sort-key="frontEndStore.history_conn_sort_key"
        v-model:sort-order="frontEndStore.history_conn_sort_order"
        @filter="handleSearchTuple"
      />
    </n-card>
    <n-pagination
      v-if="pagination.itemCount > pagination.pageSize"
      v-bind="pagination"
      class="conn-pager"
    />
  </div>
</template>

<style scoped>
.conn-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}
.conn-card {
  flex: 0 0 auto;
  min-height: 300px;
  /* 页头 56 + 维度条 34 + 工具栏 32 + 五张统计卡 134 + 四处 16 间距 + 分页条 40
     ≈ 460，余下给表格卡，保证 900 高视口下分页条不被裁掉。 */
  height: clamp(300px, calc(100vh - 500px), 720px);
}
.conn-card :deep(.n-card-content) {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 0;
  box-sizing: border-box;
  min-height: 0;
}
.conn-pager {
  align-self: flex-end;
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
/* 390 下统计卡（5 张竖排）与筛选器已占满一屏，根容器原本 overflow:hidden，
   连接表格被 flex 压到 0 高且无法滚动查看——整张表看不见（实测 listH=0、
   tableH=0，而内容宽 1002 仍在）。与 LiveMetric 的 .live-page 对齐：窄屏允许
   纵向滚动、子项不收缩，并给表格一个可用下限。见 LS-36。 */
@media (max-width: 768px) {
  .history-page {
    overflow-y: auto;
  }
  .history-page > * {
    flex-shrink: 0;
  }
  .history-page :deep(.connection-list) {
    min-height: 240px;
  }
  .conn-bar {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .conn-bar > * {
    width: 100% !important;
    min-width: 0;
  }
  .conn-card {
    height: 60vh;
  }
}
</style>
