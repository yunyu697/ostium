<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { ref, computed, onMounted } from "vue";
import type { IpRealtimeStat } from "@landscape-router/types/api/schemas";
import { useRoute } from "vue-router";
import {
  get_connects_info,
  get_src_ip_stats,
  get_dst_ip_stats,
} from "@/api/metric";
import { useMetricAutoRefresh } from "@/composables/useMetricAutoRefresh";
import { useAsyncState } from "@vueuse/core";
import { formatRate, formatPackets } from "@/lib/util";
import { Renew } from "@vicons/carbon";
import IpStatsList from "@/components/metric/connect/live/IpStatsList.vue";
import DstTopTalkers from "@/components/metric/connect/live/DstTopTalkers.vue";
import ConnectViewSwitcher from "@/components/metric/connect/ConnectViewSwitcher.vue";
import FlowSelect from "@/components/flow/FlowSelect.vue";

const { direction } = defineProps<{ direction: "src" | "dst" }>();

const {
  state: sample,
  isLoading,
  execute: refresh,
} = useAsyncState(
  async () => {
    const [connections, ipStats] = await Promise.all([
      get_connects_info(),
      direction === "src" ? get_src_ip_stats() : get_dst_ip_stats(),
    ]);
    return { connections, ipStats };
  },
  { connections: [], ipStats: [] },
  { resetOnExecute: false },
);
useMetricAutoRefresh(refresh, isLoading);

const route = useRoute();

const ipFilter = ref("");
const flowFilter = ref<number | null>(null);

function resetFilters() {
  ipFilter.value = "";
  flowFilter.value = null;
}

const stats = computed(() => {
  // 如果没有任何过滤，优先使用后端提供的预聚合数据 (性能更好)
  if (!ipFilter.value && flowFilter.value === null) {
    return sample.value.ipStats;
  }

  // 如果有过滤（特别是 Flow 过滤），我们需要从原始连接数据中进行实时聚合
  const connections = sample.value.connections;
  const aggregatedMap = new Map<string, IpRealtimeStat & { flow_id: number }>();

  connections.forEach((conn) => {
    const ip = direction === "src" ? conn.src_ip : conn.dst_ip;
    if (
      ipFilter.value &&
      !ip.toLowerCase().includes(ipFilter.value.toLowerCase())
    )
      return;
    if (flowFilter.value !== null && conn.flow_id !== flowFilter.value) return;

    // 以 (IP, FlowID) 为键进行聚合，保持与历史记录一致
    const key = `${ip}_${conn.flow_id}`;
    let item = aggregatedMap.get(key);
    if (!item) {
      item = {
        ip,
        flow_id: conn.flow_id,
        stats: {
          active_conns: 0,
          ingress_bps: 0,
          egress_bps: 0,
          ingress_pps: 0,
          egress_pps: 0,
        },
      };
      aggregatedMap.set(key, item);
    }

    item.stats.active_conns += 1;
    item.stats.ingress_bps += conn.ingress_bps || 0;
    item.stats.egress_bps += conn.egress_bps || 0;
    item.stats.ingress_pps += conn.ingress_pps || 0;
    item.stats.egress_pps += conn.egress_pps || 0;
  });

  return Array.from(aggregatedMap.values());
});

// 系统全局汇总
const systemStats = computed(() => {
  const stats = {
    ingressBps: 0,
    egressBps: 0,
    ingressPps: 0,
    egressPps: 0,
    count: 0,
  };
  sample.value.connections.forEach((item) => {
    stats.ingressBps += item.ingress_bps || 0;
    stats.egressBps += item.egress_bps || 0;
    stats.ingressPps += item.ingress_pps || 0;
    stats.egressPps += item.egress_pps || 0;
    stats.count++;
  });
  return stats;
});

onMounted(() => {
  if (route.query.ip) ipFilter.value = route.query.ip as string;
  if (route.query.flow_id)
    flowFilter.value = parseInt(route.query.flow_id as string);
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">
          {{ $t(`metric.connect.stats.live_${direction}`) }}
        </h1>
        <div class="pg-lede">{{ $t("metric.connect.page_lede_live") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button secondary :loading="isLoading" @click="refresh()">
          <template #icon>
            <n-icon><Renew /></n-icon>
          </template>
          {{ $t("metric.connect.stats.refresh_sample") }}
        </n-button>
      </div>
    </div>

    <ConnectViewSwitcher />

    <div class="ip-bar">
      <n-input
        v-model:value="ipFilter"
        :placeholder="$t(`metric.connect.filter.search_${direction}`)"
        clearable
        style="width: 220px"
      />
      <FlowSelect v-model="flowFilter" width="150px" />
      <n-button
        v-if="ipFilter || flowFilter !== null"
        quaternary
        @click="resetFilters"
        >{{ $t("metric.connect.reset") }}</n-button
      >
    </div>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-text">
            <svg viewBox="0 0 24 24">
              <circle cx="7" cy="8" r="2.5" />
              <circle cx="17" cy="16" r="2.5" />
              <path d="M9 9.5 15 14.5" />
            </svg>
          </span>
          <span class="k">{{
            $t("metric.connect.stats.total_active_conns")
          }}</span>
        </div>
        <div class="v">{{ systemStats.count }}</div>
        <div class="f">{{ $t("metric.connect.stat_sessions_note") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-up">
            <svg viewBox="0 0 24 24">
              <path d="M12 19V6M6 11l6-5 6 5" />
            </svg>
          </span>
          <span class="k">{{ $t("metric.connect.stats.total_egress") }}</span>
        </div>
        <div class="v">{{ formatRate(systemStats.egressBps) }}</div>
        <div class="f">
          {{
            $t("metric.connect.stat_pps", {
              v: formatPackets(systemStats.egressPps),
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
          <span class="k">{{ $t("metric.connect.stats.total_ingress") }}</span>
        </div>
        <div class="v">{{ formatRate(systemStats.ingressBps) }}</div>
        <div class="f">
          {{
            $t("metric.connect.stat_pps", {
              v: formatPackets(systemStats.ingressPps),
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
          <span class="k">{{ $t("metric.connect.stat_packets") }}</span>
        </div>
        <div class="v is-text">
          ↓ {{ formatPackets(systemStats.ingressPps) }} · ↑
          {{ formatPackets(systemStats.egressPps) }}
        </div>
        <div class="f">{{ $t("metric.connect.stat_packets_note") }}</div>
      </div>
    </div>

    <DstTopTalkers v-if="direction === 'dst'" :stats="stats" />

    <IpStatsList
      :stats="stats"
      :title="$t(`metric.connect.stats.live_${direction}`)"
      :show-geo-lookup="direction === 'dst'"
      :ip-label="$t(`metric.connect.col.${direction}_ip`)"
      @search:ip="(ip) => (ipFilter = ip)"
    />
  </div>
</template>

<style scoped>
.ip-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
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
</style>
