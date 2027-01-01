<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, reactive, ref, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute } from "vue-router";
import { get_connects_info } from "@/api/metric";
import { useMobileLayout } from "@/composables/useMobileLayout";
import { Filter, Renew, ArrowRight } from "@vicons/carbon";
import { useMetricAutoRefresh } from "@/composables/useMetricAutoRefresh";
import { useAsyncState } from "@vueuse/core";
import { useFrontEndStore } from "@/stores/front_end_config";
import { createConnectionFilter } from "@/lib/metric/connectionFilter";
import type { ConnectRealtimeStatus } from "@landscape-router/types/api/schemas";
import { formatRate, formatPackets } from "@/lib/util";
import ConnectList from "@/components/metric/connect/ConnectList.vue";
import FlowSelect from "@/components/flow/FlowSelect.vue";
import ConnectViewSwitcher from "@/components/metric/connect/ConnectViewSwitcher.vue";

const {
  state: connections,
  isLoading,
  isReady,
  execute: refresh,
} = useAsyncState(get_connects_info, [], { resetOnExecute: false });
useMetricAutoRefresh(refresh, isLoading);

const frontEndStore = useFrontEndStore();
const route = useRoute();
const { t } = useI18n();

// Live filter state
const liveFilter = reactive(createConnectionFilter());
const mobile = useMobileLayout();
const filtersOpen = ref(false);
const filterCount = computed(
  () =>
    Object.values(liveFilter).filter((value) => value !== null && value !== "")
      .length,
);
const showFilters = computed(() => !mobile.value || filtersOpen.value);

// Protocol options
const protocolOptions = computed(() => [
  { label: t("metric.connect.all_types"), value: null },
  { label: "TCP", value: 6 },
  { label: "UDP", value: 17 },
  { label: "ICMP", value: 1 },
  { label: "ICMPv6", value: 58 },
]);

// IP type options
const ipTypeOptions = computed(() => [
  { label: t("metric.connect.all_types"), value: null },
  { label: "IPv4", value: 0 },
  { label: "IPv6", value: 1 },
]);

// Direction options
const gressOptions = computed(() => [
  { label: t("metric.connect.all_types"), value: null },
  { label: t("metric.connect.filter.gress_egress"), value: 1 },
  { label: t("metric.connect.filter.gress_ingress"), value: 0 },
]);

// Sorting state
const sortKey = computed(() => frontEndStore.conn_sort_key);
const sortOrder = computed(() => frontEndStore.conn_sort_order);

const resetLiveFilter = () => {
  Object.assign(liveFilter, createConnectionFilter());
};

const handleSearchTuple = (conn: ConnectRealtimeStatus) => {
  liveFilter.src_ip = conn.src_ip;
  liveFilter.dst_ip = conn.dst_ip;
  liveFilter.port_start = conn.src_port;
  liveFilter.port_end = conn.dst_port;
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

// Calculate filtered and sorted connection metrics
const filteredConnectMetrics = computed(() => {
  const filtered = connections.value.filter((item) => {
    if (liveFilter.src_ip && !item.src_ip.includes(liveFilter.src_ip))
      return false;
    if (liveFilter.dst_ip && !item.dst_ip.includes(liveFilter.dst_ip))
      return false;
    if (
      liveFilter.port_start !== null &&
      item.src_port !== liveFilter.port_start
    )
      return false;
    if (liveFilter.port_end !== null && item.dst_port !== liveFilter.port_end)
      return false;
    if (liveFilter.l3_proto !== null && item.l3_proto !== liveFilter.l3_proto)
      return false;
    if (liveFilter.l4_proto !== null && item.l4_proto !== liveFilter.l4_proto)
      return false;
    if (liveFilter.flow_id !== null && item.flow_id !== liveFilter.flow_id)
      return false;
    if (liveFilter.gress !== null && item.gress !== liveFilter.gress)
      return false;
    if (liveFilter.ifindex !== null && item.ifindex !== liveFilter.ifindex)
      return false;
    return true;
  });

  return filtered.sort((a, b) => {
    let result = 0;
    if (sortKey.value === "time") {
      const timeA = a.last_report_time || a.create_time_ms || 0;
      const timeB = b.last_report_time || b.create_time_ms || 0;
      result = timeA - timeB;
    } else if (sortKey.value === "duration") {
      const durationA = Math.max(
        0,
        (a.last_report_time || a.create_time_ms) - a.create_time_ms,
      );
      const durationB = Math.max(
        0,
        (b.last_report_time || b.create_time_ms) - b.create_time_ms,
      );
      result = durationA - durationB;
    } else if (sortKey.value === "port") {
      result = (a.src_port || 0) - (b.src_port || 0);
    } else if (sortKey.value === "ingress") {
      result = (a.ingress_bps || 0) - (b.ingress_bps || 0);
    } else if (sortKey.value === "egress") {
      result = (a.egress_bps || 0) - (b.egress_bps || 0);
    }
    return sortOrder.value === "asc" ? result : -result;
  });
});

// Filtered data summary
const totalStats = computed(() => {
  const stats = {
    ingressBps: 0,
    egressBps: 0,
    ingressPps: 0,
    egressPps: 0,
    count: 0,
  };
  filteredConnectMetrics.value.forEach((item) => {
    stats.ingressBps += item.ingress_bps || 0;
    stats.egressBps += item.egress_bps || 0;
    stats.ingressPps += item.ingress_pps || 0;
    stats.egressPps += item.egress_pps || 0;
    stats.count++;
  });
  return stats;
});

onMounted(() => {
  // Initialize filters from route query
  const srcIp = queryString(route.query.src_ip);
  const dstIp = queryString(route.query.dst_ip);
  const portStart = queryNumber(route.query.port_start);
  const portEnd = queryNumber(route.query.port_end);
  const flowId = queryNumber(route.query.flow_id);
  const ifindex = queryNumber(route.query.ifindex);

  if (srcIp) liveFilter.src_ip = srcIp;
  if (dstIp) liveFilter.dst_ip = dstIp;
  if (portStart !== null) liveFilter.port_start = portStart;
  if (portEnd !== null) liveFilter.port_end = portEnd;
  if (flowId !== null) liveFilter.flow_id = flowId;
  if (ifindex !== null) liveFilter.ifindex = ifindex;
});
</script>

<template>
  <div class="pg-page live-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("metric.connect.title") }}</h1>
        <div class="pg-lede">{{ t("metric.connect.page_lede_live") }}</div>
      </div>
      <PageFresh @refresh="refresh()" />
    </div>

    <n-spin v-if="isLoading" :description="t('common.loading')" />

    <ConnectViewSwitcher />

    <n-flex v-if="mobile" align="center" size="small">
      <n-button
        secondary
        :type="filterCount ? 'primary' : 'default'"
        :aria-expanded="filtersOpen"
        aria-controls="live-filters"
        @click="filtersOpen = !filtersOpen"
      >
        <template #icon><n-icon :component="Filter" /></template>
        {{ t("common.filters")
        }}<template v-if="filterCount"> ({{ filterCount }})</template>
      </n-button>
      <n-text v-if="filterCount" depth="3"
        >{{ t("metric.connect.stats.filter_total") }} ·
        {{ totalStats.count }}</n-text
      >
    </n-flex>
    <div v-show="showFilters" id="live-filters" class="live-filters">
      <n-input
        v-model:value="liveFilter.src_ip"
        :placeholder="$t('metric.connect.filter.src_ip')"
        clearable
        style="width: 150px"
      />
      <n-input
        v-model:value="liveFilter.dst_ip"
        :placeholder="$t('metric.connect.filter.dst_ip')"
        clearable
        style="width: 150px"
      />
      <n-input-group style="width: 200px">
        <n-input-number
          v-model:value="liveFilter.port_start"
          :placeholder="$t('metric.connect.filter.port_start')"
          :show-button="false"
          clearable
        />
        <n-input-group-label class="port-sep" aria-hidden="true">
          <n-icon :component="ArrowRight" :size="14" />
        </n-input-group-label>
        <n-input-number
          v-model:value="liveFilter.port_end"
          :placeholder="$t('metric.connect.filter.port_end')"
          :show-button="false"
          clearable
        />
      </n-input-group>
      <n-select
        v-model:value="liveFilter.l4_proto"
        :placeholder="$t('metric.connect.filter.proto')"
        :options="protocolOptions"
        clearable
        style="width: 120px"
      />
      <n-select
        v-model:value="liveFilter.l3_proto"
        :placeholder="$t('metric.connect.filter.l3_proto')"
        :options="ipTypeOptions"
        clearable
        style="width: 100px"
      />
      <n-select
        v-model:value="liveFilter.gress"
        :placeholder="$t('metric.connect.filter.gress')"
        :options="gressOptions"
        clearable
        style="width: 100px"
      />
      <FlowSelect v-model="liveFilter.flow_id" width="110px" />

      <n-button-group v-if="!mobile">
        <n-button @click="resetLiveFilter">{{
          $t("metric.connect.reset")
        }}</n-button>
      </n-button-group>
    </div>

    <div v-if="showFilters" class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-text">
            <svg viewBox="0 0 24 24">
              <circle cx="7" cy="8" r="2.5" />
              <circle cx="17" cy="16" r="2.5" />
              <path d="M9 9.5 15 14.5" />
            </svg>
          </span>
          <span class="k">{{ t("metric.connect.stats.filter_total") }}</span>
        </div>
        <div class="v">{{ totalStats.count }}</div>
        <div class="f">{{ t("metric.connect.stat_sessions_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-up">
            <svg viewBox="0 0 24 24">
              <path d="M12 19V6M6 11l6-5 6 5" />
            </svg>
          </span>
          <span class="k">{{ t("metric.connect.stats.total_egress") }}</span>
        </div>
        <div class="v">{{ formatRate(totalStats.egressBps) }}</div>
        <div class="f">
          {{
            t("metric.connect.stat_pps", {
              v: formatPackets(totalStats.egressPps),
            })
          }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-down">
            <svg viewBox="0 0 24 24">
              <path d="M12 5v13M6 13l6 5 6-5" />
            </svg>
          </span>
          <span class="k">{{ t("metric.connect.stats.total_ingress") }}</span>
        </div>
        <div class="v">{{ formatRate(totalStats.ingressBps) }}</div>
        <div class="f">
          {{
            t("metric.connect.stat_pps", {
              v: formatPackets(totalStats.ingressPps),
            })
          }}
        </div>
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
          <span class="k">{{ t("metric.connect.stat_packets") }}</span>
        </div>
        <div class="v is-text">
          ↓ {{ formatPackets(totalStats.ingressPps) }} · ↑
          {{ formatPackets(totalStats.egressPps) }}
        </div>
        <div class="f">{{ t("metric.connect.stat_packets_note") }}</div>
      </div>
    </div>

    <n-card size="small" class="pg-card conn-card">
      <ConnectList
        mode="live"
        :items="filteredConnectMetrics"
        :show-empty="mobile && isReady && filteredConnectMetrics.length === 0"
        v-model:sort-key="frontEndStore.conn_sort_key"
        v-model:sort-order="frontEndStore.conn_sort_order"
        @filter="handleSearchTuple"
      />
    </n-card>
  </div>
</template>

<style scoped>
.live-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}
/* 端口区间用裸箭头分隔，不再给符号套一个带边框的输入框壳。 */
.port-sep {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  min-width: 20px;
  padding: 0;
  border: 0 !important;
  background: transparent !important;
  box-shadow: none !important;
  color: var(--hig-text3);
}
/* 方向配色沿用连接表既有语义（上行=强调青、下行=成功绿），不在统计卡另起一套。 */
.tone-up {
  background: color-mix(in srgb, var(--hig-accent) 12%, transparent);
  color: var(--hig-accent);
}
.tone-down {
  background: color-mix(in srgb, var(--hig-ok) 12%, transparent);
  color: var(--hig-ok);
}
.tone-text {
  background: color-mix(in srgb, var(--hig-text3) 12%, transparent);
  color: var(--hig-text2);
}
.live-page {
  min-width: 0;
  overflow: hidden;
}
/* 连接表：卡片兜边，正文零内距，表头/分隔线由 ConnectList 自己画。 */
.conn-card {
  flex: 1 1 auto;
  min-height: 0;
}
.conn-card :deep(.n-card-content) {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 0;
  box-sizing: border-box;
  min-height: 0;
}
@media (max-width: 768px) {
  .live-page {
    overflow-y: auto;
  }
  .live-page > * {
    flex-shrink: 0;
  }
  .live-page :deep(.connection-list) {
    min-height: 180px;
  }
  .conn-card {
    flex: none;
    height: 60vh;
  }
  .live-filters {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .live-filters > * {
    width: 100% !important;
    min-width: 0;
  }
  .live-filters > .n-input-group {
    grid-column: span 2;
  }
}
</style>
