<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

export interface SplitSeg {
  key: string;
  label: string;
  pct: number;
  color: string;
}

const props = defineProps<{
  available: boolean;
  /** 不可用时的原因原文（后端给的，不自己编）。 */
  reason: string;
  segs: SplitSeg[];
  /** 命中合计（可空）；读不到给 null。 */
  hits: number | null;
  conns: number | null;
  /** 规则条目数。 */
  rules: number;
}>();

const { t } = useI18n({ useScope: "global" });

const R = 57;
const C = 2 * Math.PI * R;

/** 三段弧首尾相接：每段从上一段的终点开始画。 */
const arcs = computed(() => {
  let offset = 0;
  return props.segs.map((seg) => {
    const len = Math.round((seg.pct / 100) * C);
    const arc = {
      key: seg.key,
      color: seg.color,
      len,
      rest: Math.round(C - len),
      rotate: -90 + offset * 3.6,
      pct: seg.pct,
    };
    offset += seg.pct;
    return arc;
  });
});

const proxyPct = computed(() => props.segs[0]?.pct ?? 0);

function num(v: number | null) {
  if (v === null) return "—";
  if (v >= 1e6) return `${(v / 1e6).toFixed(1)}M`;
  if (v >= 1e3) return `${(v / 1e3).toFixed(1)}K`;
  return String(v);
}
</script>

<template>
  <section class="ov-card ov-span-third ov-split">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.split_title") }}</div>
      <span class="n">
        {{
          props.available
            ? t("overview_ext.split_note", { n: num(props.hits) })
            : t("overview_ext.split_off")
        }}
      </span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <div v-if="props.available && props.segs.length" class="ov-sp-body">
        <svg class="ov-sp-ring" viewBox="0 0 150 150" role="img">
          <circle
            cx="75"
            cy="75"
            :r="R"
            fill="none"
            stroke="#f1f4f8"
            stroke-width="17"
          />
          <circle
            v-for="arc in arcs"
            :key="arc.key"
            cx="75"
            cy="75"
            :r="R"
            fill="none"
            :stroke="arc.color"
            stroke-width="17"
            :stroke-dasharray="`${arc.len} ${arc.rest}`"
            :transform="`rotate(${arc.rotate} 75 75)`"
          />
          <text x="75" y="72" text-anchor="middle" class="ov-sp-big">
            {{ proxyPct }}%
          </text>
          <text x="75" y="90" text-anchor="middle" class="ov-sp-sub">
            {{ t("overview_ext.split_center") }}
          </text>
        </svg>
        <div class="ov-sp-list">
          <div v-for="seg in props.segs" :key="seg.key" class="ov-sp-row">
            <span class="dt" :style="{ background: seg.color }"></span>
            <span class="nm">{{ seg.label }}</span>
            <span class="v">{{ seg.pct }}%</span>
          </div>
          <div class="ov-sp-foot">
            <span>{{ t("overview_ext.split_rules", { n: props.rules }) }}</span>
            <span>{{
              t("overview_ext.split_conns", { n: num(props.conns) })
            }}</span>
          </div>
        </div>
      </div>
      <div v-else class="ov-eg-empty">
        {{ props.reason || t("overview_ext.split_unavailable") }}
        <router-link
          class="ov-link"
          :to="{ name: 'routes.rules', params: { scope: 'proxy' } }"
        >
          {{ t("overview_ext.split_empty_action") }}
        </router-link>
      </div>
    </div>
  </section>
</template>
