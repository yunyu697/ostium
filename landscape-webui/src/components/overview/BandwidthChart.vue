<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { TrafficSample } from "@/lib/overview";
import {
  formatAxisTick,
  formatRate,
  niceMax,
  pickRateScale,
} from "@/lib/overview";

const props = withDefaults(
  defineProps<{
    samples: TrafficSample[];
    windowSeconds?: number;
  }>(),
  { windowSeconds: 60 },
);

const { t } = useI18n({ useScope: "global" });
const hoverIndex = ref<number | null>(null);
const gradientId = `ov-bw-${Math.random().toString(36).slice(2, 9)}`;

const count = computed(() => Math.min(props.samples.length, 60));
const latest = computed(() => props.samples[props.samples.length - 1]);
const peakBps = computed(() =>
  Math.max(0, ...props.samples.map((s) => Math.max(s.down, s.up))),
);
const meanDown = computed(() => {
  if (!count.value) return 0;
  const sum = props.samples.reduce((acc, s) => acc + s.down, 0);
  return sum / count.value;
});
const scale = computed(() => pickRateScale(peakBps.value));
const topBps = computed(() => niceMax(peakBps.value));
const topValue = computed(() => topBps.value / scale.value.divisor);

const points = computed(() =>
  props.samples.map((sample, i) => {
    const slot = 60 - count.value + i;
    return {
      x: (slot / 59) * 1000,
      down: 200 - (sample.down / topBps.value) * 200,
      up: 200 - (sample.up / topBps.value) * 200,
      at: sample.at,
      sample,
    };
  }),
);

function path(key: "down" | "up") {
  return points.value
    .map((p, i) => `${i ? "L" : "M"}${p.x.toFixed(1)} ${p[key].toFixed(1)}`)
    .join(" ");
}

const areaPath = computed(() => {
  if (points.value.length < 2) return "";
  const first = points.value[0];
  const last = points.value[points.value.length - 1];
  return `${path("down")} L${last.x.toFixed(1)} 200 L${first.x.toFixed(1)} 200 Z`;
});

const axisTicks = computed(() =>
  [1, 0.75, 0.5, 0.25, 0].map((ratio) =>
    formatAxisTick(topValue.value * ratio || 0),
  ),
);

const currentDown = computed(() =>
  latest.value ? formatRate(latest.value.down, scale.value) : "--",
);
const currentUp = computed(() =>
  latest.value ? formatRate(latest.value.up, scale.value) : "--",
);
const peakText = computed(() =>
  count.value ? formatRate(peakBps.value, scale.value) : "--",
);
const meanText = computed(() =>
  count.value ? formatRate(meanDown.value, scale.value) : "--",
);
/** 窗口内最高点：hero 要在曲线上标出来，而不是只在头上给一个数。 */
const peakPoint = computed(() => {
  if (!count.value) return null;
  let best = 0;
  props.samples.forEach((s, i) => {
    const cur = Math.max(s.down, s.up);
    const top = Math.max(props.samples[best].down, props.samples[best].up);
    if (cur > top) best = i;
  });
  return points.value[best] ?? null;
});

const spanText = computed(() =>
  count.value < 60
    ? t("sysinfo.overview.sampling", { n: count.value, total: 60 })
    : t("sysinfo.overview.span_full"),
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
    down: formatRate(p.sample.down, scale.value),
    up: formatRate(p.sample.up, scale.value),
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
  <div class="ov-lc">
    <div class="ov-lc-head">
      <span class="ov-legend">
        <i class="is-down"></i>{{ t("sysinfo.overview.down") }}
        <b>{{ currentDown }}</b>
        <span class="ov-unit">{{ scale.unit }}</span>
      </span>
      <span class="ov-legend">
        <i class="is-up"></i>{{ t("sysinfo.overview.up") }}
        <b>{{ currentUp }}</b>
        <span class="ov-unit">{{ scale.unit }}</span>
      </span>
      <div class="ov-lc-meta">
        <span
          >{{ t("sysinfo.overview.peak") }} <b>{{ peakText }}</b></span
        >
        <span
          >{{ t("sysinfo.overview.mean") }} <b>{{ meanText }}</b></span
        >
        <span>{{ spanText }}</span>
      </div>
    </div>

    <div class="ov-lc-plate">
      <div class="ov-lc-axis">
        <span v-for="(tick, i) in axisTicks" :key="i">{{ tick }}</span>
      </div>
      <div
        class="ov-lc-area"
        @mousemove="onMove"
        @mouseleave="hoverIndex = null"
      >
        <div v-if="!count" class="ov-lc-empty">
          {{ t("sysinfo.overview.no_samples") }}
        </div>
        <svg
          viewBox="0 0 1000 200"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <defs>
            <linearGradient :id="gradientId" x1="0" y1="0" x2="0" y2="1">
              <stop
                offset="0"
                stop-color="var(--hig-accent)"
                stop-opacity=".26"
              />
              <stop
                offset="1"
                stop-color="var(--hig-accent)"
                stop-opacity="0"
              />
            </linearGradient>
          </defs>
          <g class="ov-lc-grid">
            <line x1="0" y1="0.5" x2="1000" y2="0.5" />
            <line x1="0" y1="50" x2="1000" y2="50" />
            <line x1="0" y1="100" x2="1000" y2="100" />
            <line x1="0" y1="150" x2="1000" y2="150" />
          </g>
          <path v-if="areaPath" :d="areaPath" :fill="`url(#${gradientId})`" />
          <path
            v-if="points.length > 1"
            class="ov-lc-line is-down"
            :d="path('down')"
          />
          <path
            v-if="points.length > 1"
            class="ov-lc-line is-up"
            :d="path('up')"
          />
          <g v-if="peakPoint" class="ov-lc-peak">
            <line :x1="peakPoint.x" y1="0" :x2="peakPoint.x" y2="200" />
            <circle :cx="peakPoint.x" :cy="peakPoint.down" r="4.5" />
          </g>
          <circle
            v-if="points.length"
            class="ov-lc-dot is-down"
            :cx="points[points.length - 1].x"
            :cy="points[points.length - 1].down"
            r="3.6"
          />
          <circle
            v-if="points.length"
            class="ov-lc-dot is-up"
            :cx="points[points.length - 1].x"
            :cy="points[points.length - 1].up"
            r="3.6"
          />
        </svg>
        <div
          v-if="peakPoint"
          class="ov-lc-peak-tag"
          :style="{
            left: `${(peakPoint.x / 1000) * 100}%`,
            top: `${(peakPoint.down / 200) * 100}%`,
          }"
        >
          {{
            t("sysinfo.overview.peak_at", {
              v: peakText,
              time: timeOf(peakPoint.at),
            })
          }}
        </div>
        <div v-if="tip" class="ov-lc-tip" :style="{ left: tip.left }">
          <span>{{ tip.time }}</span>
          <b>{{ t("sysinfo.overview.down") }} {{ tip.down }}</b>
          <b>{{ t("sysinfo.overview.up") }} {{ tip.up }}</b>
        </div>
      </div>
    </div>
    <div class="ov-lc-x">
      <span>-60s</span><span>-45s</span><span>-30s</span><span>-15s</span>
      <span>{{ t("sysinfo.overview.now") }}</span>
    </div>
  </div>
</template>
