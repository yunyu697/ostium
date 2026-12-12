<script setup lang="ts">
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { IpRealtimeStat } from "@landscape-router/types/api/schemas";
import type { TrafficSample } from "@/lib/overview";
import { appendSample, toIpRates } from "@/lib/overview";
import TopTalkers from "@/components/overview/TopTalkers.vue";

const props = defineProps<{ stats: IpRealtimeStat[] }>();
const { t } = useI18n({ useScope: "global" });

/**
 * 目的 IP 的前 5 位在连接指标页里算，概览不再承担分析职责。
 * 采样跟页面 3 s 刷新走，20 点 ≈ 60 s 均值；刷新页面会重新积累，
 * 但这里看的是“当前流量排行”，不是长期统计。
 */
const samples = ref<TrafficSample[]>([]);
watch(
  () => props.stats,
  (stats) => {
    if (!stats.length) return;
    const down = stats.reduce(
      (sum, item) => sum + (Number(item.stats?.ingress_bps) || 0),
      0,
    );
    const up = stats.reduce(
      (sum, item) => sum + (Number(item.stats?.egress_bps) || 0),
      0,
    );
    samples.value = appendSample(
      samples.value,
      { at: Date.now(), down, up, ips: toIpRates(stats) },
      20,
    );
  },
  { immediate: true },
);
</script>

<template>
  <div class="pg-sec dst-top">
    <div class="pg-sec__head">
      {{ t("metric.connect.stats.dst_top") }}
      <span class="pg-sec__note">{{
        t("metric.connect.stats.dst_top_note")
      }}</span>
    </div>
    <n-card size="small" class="pg-card">
      <TopTalkers :samples="samples" :limit="5" />
    </n-card>
  </div>
</template>
