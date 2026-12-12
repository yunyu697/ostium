<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { UsageSample } from "@/lib/overview";

const props = withDefaults(
  defineProps<{
    samples: UsageSample[];
    label: string;
    unit?: string;
    max?: number;
    windowSize?: number;
    height?: number;
    tone?: "primary" | "series2";
  }>(),
  {
    unit: "%",
    max: 100,
    windowSize: 20,
    height: 160,
    tone: "primary",
  },
);

const { t } = useI18n({ useScope: "global" });
const hoverIndex = ref<number | null>(null);
const gradientId = `ov-usage-${Math.random().toString(36).slice(2, 9)}`;
const color = computed(() =>
  props.tone === "series2" ? "var(--hig-series-2)" : "var(--hig-accent)",
);

const count = computed(() => Math.min(props.samples.length, props.windowSize));
const latest = computed(() => props.samples[props.samples.length - 1]);
const peak = computed(() => Math.max(0, ...props.samples.map((s) => s.value)));
const mean = computed(() => {
  if (!count.value) return 0;
  return props.samples.reduce((acc, s) => acc + s.value, 0) / count.value;
});
const current = computed(() => latest.value?.value ?? 0);

const points = computed(() =>
  props.samples.map((sample, i) => {
    const slot = props.windowSize - count.value + i;
    return {
      x: (slot / (props.windowSize - 1)) * 1000,
      y:
        160 -
        (Math.min(props.max, Math.max(0, sample.value)) / props.max) * 160,
      at: sample.at,
      value: sample.value,
    };
  }),
);

const path = computed(() =>
  points.value
    .map((p, i) => `${i ? "L" : "M"}${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
    .join(" "),
);
const area = computed(() => {
  if (points.value.length < 2) return "";
  const first = points.value[0];
  const last = points.value[points.value.length - 1];
  return `${path.value} L${last.x.toFixed(1)} 160 L${first.x.toFixed(1)} 160 Z`;
});
const axisTicks = computed(() =>
  [1, 0.75, 0.5, 0.25, 0].map((ratio) => `${Math.round(props.max * ratio)}`),
);
const spanText = computed(() =>
  count.value < props.windowSize
    ? t("sysinfo.overview.sampling", {
        n: count.value,
        total: props.windowSize,
      })
    : t("sysinfo.overview.last_samples", { n: props.windowSize }),
);

function timeOf(at: number) {
  return new Date(at).toLocaleTimeString("zh-CN", { hour12: false });
}

const tip = computed(() => {
  if (hoverIndex.value == null) return null;
  const p = points.value[hoverIndex.value];
  if (!p) return null;
  return {
    left: `${Math.min(96, Math.max(4, (p.x / 1000) * 100))}%`,
    time: timeOf(p.at),
    value: p.value.toFixed(1),
  };
});

function onMove(event: MouseEvent) {
  if (!points.value.length) return;
  const el = event.currentTarget as HTMLElement;
  const rect = el.getBoundingClientRect();
  const x = ((event.clientX - rect.left) / rect.width) * 1000;
  let nearest = 0;
  let delta = Infinity;
  points.value.forEach((p, i) => {
    const d = Math.abs(p.x - x);
    if (d < delta) {
      delta = d;
      nearest = i;
    }
  });
  hoverIndex.value = nearest;
}
</script>

<template>
  <div class="ov-lc is-compact">
    <div class="ov-lc-head">
      <span class="ov-legend">
        <i :style="{ background: color }"></i>{{ label }}
        <b>{{ current.toFixed(1) }}</b>
        <span class="ov-unit">{{ unit }}</span>
      </span>
      <div class="ov-lc-meta">
        <span>
          {{ t("sysinfo.overview.peak") }}
          <b>{{ peak.toFixed(1) }}</b>
        </span>
        <span>
          {{ t("sysinfo.overview.mean") }}
          <b>{{ mean.toFixed(1) }}</b>
        </span>
        <span>{{ spanText }}</span>
      </div>
    </div>

    <div class="ov-lc-plate">
      <div class="ov-lc-axis" :style="{ height: `${height}px` }">
        <span v-for="(tick, i) in axisTicks" :key="i">{{ tick }}</span>
      </div>
      <div
        class="ov-lc-area"
        :style="{ height: `${height}px` }"
        @mousemove="onMove"
        @mouseleave="hoverIndex = null"
      >
        <div v-if="!count" class="ov-lc-empty">
          {{ t("sysinfo.overview.no_samples") }}
        </div>
        <svg
          viewBox="0 0 1000 160"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <defs>
            <linearGradient :id="gradientId" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" :stop-color="color" stop-opacity=".24" />
              <stop offset="1" :stop-color="color" stop-opacity="0" />
            </linearGradient>
          </defs>
          <g class="ov-lc-grid">
            <line x1="0" y1="0.5" x2="1000" y2="0.5" />
            <line x1="0" y1="40" x2="1000" y2="40" />
            <line x1="0" y1="80" x2="1000" y2="80" />
            <line x1="0" y1="120" x2="1000" y2="120" />
          </g>
          <path v-if="area" :d="area" :fill="`url(#${gradientId})`" />
          <path
            v-if="points.length > 1"
            class="ov-lc-line"
            :style="{ stroke: color }"
            :d="path"
          />
          <circle
            v-if="points.length"
            class="ov-lc-dot"
            :style="{ fill: color }"
            :cx="points[points.length - 1].x"
            :cy="points[points.length - 1].y"
            r="3.6"
          />
        </svg>
        <div v-if="tip" class="ov-lc-tip" :style="{ left: tip.left }">
          <span>{{ tip.time }}</span>
          <b>{{ tip.value }}{{ unit }}</b>
        </div>
      </div>
    </div>
  </div>
</template>
