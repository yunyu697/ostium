<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useSysInfo } from "@/stores/systeminfo";
import type { UsageSample } from "@/lib/overview";
import UsageChart from "./UsageChart.vue";

const { t } = useI18n({ useScope: "global" });
const sysinfo = useSysInfo();

/** 曲线直接读后端常驻历史，切页回来仍是同一条，不从 1 个点重铺。 */
const samples = computed<UsageSample[]>(() =>
  sysinfo.hostHistory.samples.map((s) => ({ at: s.at, value: s.mem })),
);
const windowSize = computed(() => sysinfo.hostHistory.capacity || 20);
const formatGB = (bytes: number) => (bytes / 1024 / 1024 / 1024).toFixed(2);
const mem = computed(() => sysinfo.router_status.mem);
const total = computed(() => mem.value.total_mem ?? 0);
const used = computed(() => mem.value.used_mem ?? 0);
const free = computed(() => Math.max(0, total.value - used.value));
const percent = computed(() =>
  total.value > 0 ? (used.value / total.value) * 100 : 0,
);
const swapTotal = computed(() => mem.value.total_swap ?? 0);
const swapUsed = computed(() => mem.value.used_swap ?? 0);
const swapPercent = computed(() =>
  swapTotal.value > 0 ? (swapUsed.value / swapTotal.value) * 100 : 0,
);

const hasSample = computed(() => sysinfo.lastSampleAt !== undefined);
const note = computed(() =>
  total.value > 0
    ? `${formatGB(used.value)} / ${formatGB(total.value)} GB`
    : "--",
);
</script>

<template>
  <section class="ov-card">
    <div class="ov-card-h">
      <div class="t">{{ t("sysinfo.mem") }}</div>
      <span class="n">{{ note }}</span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <UsageChart
        :samples="samples"
        :label="t('sysinfo.memory_usage')"
        tone="series2"
        :window-size="windowSize"
        :height="160"
      />
      <div class="ov-metrics is-compact">
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.memory_usage") }}</div>
          <div class="v">
            {{ hasSample ? percent.toFixed(1) : "--" }}<span class="u">%</span>
          </div>
        </div>
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.used") }}</div>
          <div class="v">
            {{ hasSample ? formatGB(used) : "--" }}<span class="u">GB</span>
          </div>
        </div>
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.free") }}</div>
          <div class="v">
            {{ hasSample ? formatGB(free) : "--" }}<span class="u">GB</span>
          </div>
        </div>
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.swap_usage") }}</div>
          <div class="v">
            {{ hasSample && swapTotal > 0 ? swapPercent.toFixed(1) : "--"
            }}<span class="u">%</span>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
