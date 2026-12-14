<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { ArrowDown, ArrowUp, Renew } from "@vicons/carbon";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { get_iface_stats } from "@/api/metric";
import { useMetricAutoRefresh } from "@/composables/useMetricAutoRefresh";
import { useAsyncState } from "@vueuse/core";
import ConnectViewSwitcher from "@/components/metric/connect/ConnectViewSwitcher.vue";
import { formatPackets, formatRate } from "@/lib/util";

const { t } = useI18n();
const {
  state: ifaceStats,
  isLoading,
  execute: refresh,
} = useAsyncState(get_iface_stats, [], { resetOnExecute: false });
useMetricAutoRefresh(refresh, isLoading);

const ifaceNodeStore = useIfaceNodeStore();

const ifaceRows = computed(() =>
  [...ifaceStats.value].sort(
    (a, b) =>
      (b.stats.egress_bps || 0) +
      (b.stats.ingress_bps || 0) -
      ((a.stats.egress_bps || 0) + (a.stats.ingress_bps || 0)),
  ),
);

const totalStats = computed(() => {
  const stats = {
    ingressBps: 0,
    egressBps: 0,
    ingressPps: 0,
    egressPps: 0,
    activeConns: 0,
  };
  ifaceRows.value.forEach((item) => {
    stats.ingressBps += item.stats.ingress_bps || 0;
    stats.egressBps += item.stats.egress_bps || 0;
    stats.ingressPps += item.stats.ingress_pps || 0;
    stats.egressPps += item.stats.egress_pps || 0;
    stats.activeConns += item.stats.active_conns || 0;
  });
  return stats;
});

function ifaceName(ifindex: number) {
  return ifaceNodeStore.FIND_DEV_BY_IFINDEX(ifindex)?.name ?? `#${ifindex}`;
}

const totalPps = computed(() => ({
  ingress: formatPackets(totalStats.value.ingressPps),
  egress: formatPackets(totalStats.value.egressPps),
}));

onMounted(async () => {
  await ifaceNodeStore.UPDATE_INFO();
});
</script>

<template>
  <div class="pg-page iface-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("metric.connect.title") }}</h1>
        <div class="pg-lede">{{ t("metric.connect.page_lede_live") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button secondary :loading="isLoading" @click="refresh()">
          <template #icon>
            <n-icon><Renew /></n-icon>
          </template>
          {{ t("metric.connect.stats.refresh_sample") }}
        </n-button>
      </div>
    </div>

    <ConnectViewSwitcher />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico tone-accent">
            <svg viewBox="0 0 24 24">
              <rect x="4" y="4" width="16" height="16" rx="2" />
              <path d="M4 10h16M10 10v10" />
            </svg>
          </span>
          <span class="k">{{
            t("metric.connect.stats.total_active_ifaces")
          }}</span>
        </div>
        <div class="v">{{ ifaceRows.length }}</div>
        <div class="f">{{ t("metric.connect.stat_ifaces_note") }}</div>
      </div>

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
            t("metric.connect.stats.total_active_conns")
          }}</span>
        </div>
        <div class="v">{{ totalStats.activeConns }}</div>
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
          {{ t("metric.connect.stat_pps", { v: totalPps.egress }) }}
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
          {{ t("metric.connect.stat_pps", { v: totalPps.ingress }) }}
        </div>
      </div>
    </div>

    <div class="pg-sec">
      <div class="pg-sec__head">
        {{ t("metric.connect.stats.live_iface") }}
      </div>
      <n-card size="small" class="pg-card iface-card">
        <div v-if="!ifaceRows.length" class="pg-sec__empty">
          {{ t("metric.connect.iface_empty") }}
        </div>
        <div v-for="item in ifaceRows" :key="item.ifindex" class="if-row">
          <div class="if-id">
            <span class="if-name">{{ ifaceName(item.ifindex) }}</span>
            <span class="if-tag">ifindex {{ item.ifindex }}</span>
            <span class="if-conn">
              {{ t("metric.connect.col.active_conns") }} ·
              {{ item.stats.active_conns }}
            </span>
          </div>
          <div class="if-rates">
            <div class="if-rate">
              <n-icon class="tone-up" size="18"><ArrowUp /></n-icon>
              <div class="if-num">
                <span class="v">{{ formatRate(item.stats.egress_bps) }}</span>
                <span class="f">{{
                  formatPackets(item.stats.egress_pps)
                }}</span>
              </div>
            </div>
            <div class="if-rate">
              <n-icon class="tone-down" size="18"><ArrowDown /></n-icon>
              <div class="if-num">
                <span class="v">{{ formatRate(item.stats.ingress_bps) }}</span>
                <span class="f">{{
                  formatPackets(item.stats.ingress_pps)
                }}</span>
              </div>
            </div>
          </div>
        </div>
      </n-card>
    </div>
  </div>
</template>

<style scoped>
.iface-page {
  min-width: 0;
}
.iface-card :deep(.n-card-content) {
  padding: 0;
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.if-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 18px;
  min-width: 0;
}
.if-row + .if-row {
  border-top: 1px solid var(--hig-separator);
}
.if-id {
  display: flex;
  align-items: center;
  gap: 8px 10px;
  min-width: 0;
  flex-wrap: wrap;
}
.if-name {
  font-size: 15px;
  font-weight: 600;
  color: var(--hig-text);
}
.if-tag {
  height: 20px;
  padding: 0 8px;
  display: inline-flex;
  align-items: center;
  border-radius: 999px;
  background: var(--hig-subtle);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1;
  font-variant-numeric: tabular-nums;
}
.if-conn {
  font-size: 12px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}
.if-rates {
  display: flex;
  align-items: center;
  gap: 24px;
  flex: none;
}
.if-rate {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 150px;
}
.if-num {
  display: flex;
  flex-direction: column;
  line-height: 1.2;
}
.if-num .v {
  font-size: 14px;
  font-weight: 600;
  color: var(--hig-text);
  font-variant-numeric: tabular-nums;
}
.if-num .f {
  font-size: 11px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}
/* 与连接表同一套方向语义：上行强调青、下行成功绿。 */
.tone-accent {
  color: var(--hig-accent);
}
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
  .if-row {
    flex-direction: column;
    align-items: flex-start;
  }
  .if-rate {
    width: auto;
  }
}
</style>
