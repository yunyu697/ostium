<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useSysInfo } from "@/stores/systeminfo";
import { useFrontEndStore } from "@/stores/front_end_config";
import type { UsageSample } from "@/lib/overview";
import UsageChart from "./UsageChart.vue";

const { t } = useI18n({ useScope: "global" });
const sysinfo = useSysInfo();
const frontEndStore = useFrontEndStore();

/** 曲线直接读后端常驻历史，切页回来仍是同一条，不从 1 个点重铺。 */
const samples = computed<UsageSample[]>(() =>
  sysinfo.hostHistory.samples.map((s) => ({ at: s.at, value: s.cpu })),
);
const windowSize = computed(() => sysinfo.hostHistory.capacity || 20);
const cpus = computed(() => sysinfo.router_status.cpus);
const cpuCount = computed(() => cpus.value.length);
const cpuModel = computed(() => {
  const brand = cpus.value[0]?.brand ?? "";
  if (!frontEndStore.presentation_mode) return brand;
  const firstSpace = brand.indexOf(" ");
  return firstSpace > 0 ? `${brand.slice(0, firstSpace)} ***` : brand;
});
const globalUsage = computed(() => sysinfo.router_status.global_cpu_info ?? 0);
const globalTemp = computed(() => sysinfo.router_status.global_cpu_temp);
const load = computed(() => sysinfo.router_status.load_avg);

const note = computed(() => {
  if (sysinfo.sampleFailed) return t("common.sample_failed");
  const parts = [];
  if (cpuCount.value) parts.push(`${cpuCount.value} ${t("sysinfo.cores")}`);
  if (cpuModel.value) parts.push(cpuModel.value);
  return parts.join(" · ") || "--";
});
const hasSample = computed(() => sysinfo.lastSampleAt !== undefined);
</script>

<template>
  <section class="ov-card">
    <div class="ov-card-h">
      <div class="t">CPU</div>
      <span class="n">{{ note }}</span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <UsageChart
        :samples="samples"
        :label="t('sysinfo.overview.usage_rate')"
        tone="primary"
        :window-size="windowSize"
        :height="160"
      />
      <div class="ov-metrics is-compact">
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.total_cpu_usage") }}</div>
          <div class="v">
            {{ hasSample ? globalUsage.toFixed(1) : "--"
            }}<span class="u">%</span>
          </div>
        </div>
        <div class="ov-metric">
          <div class="k">{{ t("sysinfo.cpu_temp") }}</div>
          <div v-if="globalTemp" class="v">
            {{ globalTemp.toFixed(1) }}<span class="u">°C</span>
          </div>
          <div v-else class="v empty">N/A</div>
        </div>
        <div class="ov-metric">
          <div class="k">
            {{ t("sysinfo.average_load") }} {{ t("sysinfo.load_1m") }}
          </div>
          <div class="v">{{ hasSample ? load.one : "--" }}</div>
        </div>
        <div class="ov-metric">
          <div class="k">
            {{ t("sysinfo.average_load") }} {{ t("sysinfo.load_5m") }}
          </div>
          <div class="v">{{ hasSample ? load.five : "--" }}</div>
        </div>
      </div>
    </div>
  </section>
</template>
