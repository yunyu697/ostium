<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { TrafficSample } from "@/lib/overview";
import { buildTopTalkers, formatRate, pickRateScale } from "@/lib/overview";

const props = withDefaults(
  defineProps<{ samples: TrafficSample[]; limit?: number }>(),
  { limit: 5 },
);

const { t } = useI18n({ useScope: "global" });
const rows = computed(() => buildTopTalkers(props.samples, props.limit));
const legendMax = computed(() =>
  Math.max(1, ...rows.value.map((r) => r.down + r.up)),
);
const scale = computed(() => pickRateScale(legendMax.value));

function width(value: number) {
  return `${Math.min(100, (value / legendMax.value) * 100).toFixed(1)}%`;
}
function left(value: number) {
  return `${Math.min(100, (value / legendMax.value) * 100).toFixed(1)}%`;
}
</script>

<template>
  <div class="ov-hbars">
    <div class="ov-hlg">
      <span><i class="sw is-down"></i>{{ t("sysinfo.overview.down") }}</span>
      <span><i class="sw is-up"></i>{{ t("sysinfo.overview.up") }}</span>
      <span class="sp"></span>
      <span>{{ t("sysinfo.overview.total") }} {{ scale.unit }}</span>
    </div>

    <div v-if="rows.length" class="ov-hrows">
      <div
        v-for="row in rows"
        :key="row.other ? '__other' : row.ip"
        class="ov-hrow"
      >
        <div class="ov-hhead">
          <b :class="{ mono: !row.other }">
            {{ row.other ? t("sysinfo.overview.other_target") : row.ip }}
          </b>
          <span class="sp"></span>
          <em>{{ formatRate(row.total, scale) }}</em>
          <i>{{ scale.unit }}</i>
        </div>
        <div
          class="ov-ht"
          :title="
            row.other
              ? t('sysinfo.overview.other_target')
              : `${row.ip} · ${t('sysinfo.overview.down')} ${formatRate(row.down, scale)}${scale.unit} · ${t('sysinfo.overview.up')} ${formatRate(row.up, scale)}${scale.unit}`
          "
        >
          <i class="d" :style="{ width: width(row.down) }"></i>
          <i
            class="u"
            :style="{ left: left(row.down), width: width(row.up) }"
          ></i>
        </div>
        <div class="ov-hsub">
          {{ t("sysinfo.overview.down") }} {{ formatRate(row.down, scale) }} ·
          {{ t("sysinfo.overview.up") }} {{ formatRate(row.up, scale) }}
        </div>
      </div>
    </div>

    <div v-else class="ov-empty">
      {{ t("sysinfo.overview.top_empty") }}
      <router-link class="ov-link" :to="{ name: 'routes.mac-binding' }">
        {{ t("overview_ext.clients_open") }}
      </router-link>
    </div>

    <div class="ov-cap">
      <span class="ov-dot is-gray"></span>
      {{ t("sysinfo.overview.source_dst") }}
    </div>
  </div>
</template>
