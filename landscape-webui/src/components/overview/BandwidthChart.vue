<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { CurveDot, TrafficSample } from "@/lib/overview";
import {
  curveRuns,
  curveY,
  formatAxisTick,
  formatRate,
  meanReading,
  niceMax,
  peakReading,
  pickRateScale,
  runAreaPath,
  runLinePath,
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
/** 峰值只按读到的读数取；一个都没读到 → null，hero 写「—」而不是「0」。 */
const peakBps = computed(() => peakReading(props.samples) ?? 0);
const meanDown = computed(() => meanReading(props.samples, "down"));
const scale = computed(() => pickRateScale(peakBps.value));
const topBps = computed(() => niceMax(peakBps.value));
const topValue = computed(() => topBps.value / scale.value.divisor);

/** 每一条曲线各自成序列：读数为空的位置留 null，交给 `curveRuns` 断开。 */
function dotsOf(key: "down" | "up"): Array<CurveDot | null> {
  return props.samples.map((sample, i) => {
    const slot = 60 - count.value + i;
    const y = curveY(sample[key], topBps.value);
    return y === null ? null : { x: (slot / 59) * 1000, y };
  });
}

const downDots = computed(() => dotsOf("down"));
const upDots = computed(() => dotsOf("up"));

const downRuns = computed(() => curveRuns(downDots.value));
const upRuns = computed(() => curveRuns(upDots.value));

/** 段内 ≥2 点画线，孤立的单点画成小圆点——读数不丢，也不拉假线。 */
const downLines = computed(() =>
  downRuns.value.map(runLinePath).filter((d) => d !== ""),
);
const upLines = computed(() =>
  upRuns.value.map(runLinePath).filter((d) => d !== ""),
);
const downDotsAlone = computed(() =>
  downRuns.value.filter((run) => run.length === 1).map((run) => run[0]),
);
const upDotsAlone = computed(() =>
  upRuns.value.filter((run) => run.length === 1).map((run) => run[0]),
);
const areas = computed(() =>
  downRuns.value.map((run) => runAreaPath(run)).filter((d) => d !== ""),
);
/** 有几秒没读到读数：曲线断开多少处，页面上要明说，别让人以为是零流量。 */
const gapCount = computed(
  () => props.samples.filter((s) => s.down === null || s.up === null).length,
);

/** 末点的圆点：取最后一个「读到的」点，末端那一秒缺采样时不画在 0 上。 */
function lastDot(dots: Array<CurveDot | null>): CurveDot | null {
  for (let i = dots.length - 1; i >= 0; i -= 1) {
    const dot = dots[i];
    if (dot) return dot;
  }
  return null;
}
const lastDownDot = computed(() => lastDot(downDots.value));
const lastUpDot = computed(() => lastDot(upDots.value));

const axisTicks = computed(() =>
  [1, 0.75, 0.5, 0.25, 0].map((ratio) =>
    formatAxisTick(topValue.value * ratio || 0),
  ),
);

const currentDown = computed(() =>
  latest.value && latest.value.down !== null
    ? formatRate(latest.value.down, scale.value)
    : "—",
);
const currentUp = computed(() =>
  latest.value && latest.value.up !== null
    ? formatRate(latest.value.up, scale.value)
    : "—",
);
const peakText = computed(() =>
  count.value ? formatRate(peakBps.value, scale.value) : "—",
);
const meanText = computed(() =>
  count.value && meanDown.value !== null
    ? formatRate(meanDown.value, scale.value)
    : "—",
);
/** 窗口内最高点：hero 要在曲线上标出来，而不是只在头上给一个数。 */
const peakPoint = computed(() => {
  if (!count.value) return null;
  let best = -1;
  let bestValue: number | null = null;
  props.samples.forEach((s, i) => {
    for (const value of [s.down, s.up]) {
      if (value === null) continue;
      if (bestValue === null || value > bestValue) {
        bestValue = value;
        best = i;
      }
    }
  });
  if (best < 0) return null;
  const y = curveY(bestValue, topBps.value);
  if (y === null) return null;
  const slot = 60 - count.value + best;
  return { x: (slot / 59) * 1000, y, at: props.samples[best].at };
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
  const sample = props.samples[hoverIndex.value];
  if (!sample) return null;
  const slot = 60 - count.value + hoverIndex.value;
  const x = (slot / 59) * 1000;
  return {
    left: `${Math.min(96, Math.max(4, (x / 1000) * 100))}%`,
    time: timeOf(sample.at),
    down: sample.down === null ? "—" : formatRate(sample.down, scale.value),
    up: sample.up === null ? "—" : formatRate(sample.up, scale.value),
  };
});

function onMove(event: MouseEvent) {
  if (!count.value) return;
  const el = event.currentTarget as HTMLElement;
  const rect = el.getBoundingClientRect();
  const x = ((event.clientX - rect.left) / rect.width) * 1000;
  let nearest = 0;
  let delta = Infinity;
  props.samples.forEach((_, i) => {
    const slot = 60 - count.value + i;
    const d = Math.abs((slot / 59) * 1000 - x);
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
      <!-- 上下行的当前值已在砖顶五格里给了，这里只留「哪条线是谁」的色标，不重复第二个读数。 -->
      <span class="ov-legend">
        <i class="is-down"></i>{{ t("sysinfo.overview.down") }}
      </span>
      <span class="ov-legend">
        <i class="is-up"></i>{{ t("sysinfo.overview.up") }}
      </span>
      <!-- 峰值已在曲线上的标注点给出，这里不再重复第二个「峰值」。 -->
      <div class="ov-lc-meta">
        <span
          >{{ t("sysinfo.overview.mean") }} <b>{{ meanText }}</b></span
        >
        <span v-if="gapCount > 0" class="ov-lc-gap">{{
          t("sysinfo.overview.gap_hint", { n: gapCount })
        }}</span>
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
          <router-link class="ov-link" to="/links">
            {{ t("sysinfo.overview.bw_empty_action") }}
          </router-link>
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
          <path
            v-for="(d, i) in areas"
            :key="`ar-${i}`"
            :d="d"
            :fill="`url(#${gradientId})`"
          />
          <path
            v-for="(d, i) in downLines"
            :key="`dl-${i}`"
            class="ov-lc-line is-down"
            :d="d"
          />
          <path
            v-for="(d, i) in upLines"
            :key="`ul-${i}`"
            class="ov-lc-line is-up"
            :d="d"
          />
          <circle
            v-for="(dot, i) in downDotsAlone"
            :key="`dd-${i}`"
            class="ov-lc-dot is-down"
            :cx="dot.x"
            :cy="dot.y"
            r="3.6"
          />
          <circle
            v-for="(dot, i) in upDotsAlone"
            :key="`ud-${i}`"
            class="ov-lc-dot is-up"
            :cx="dot.x"
            :cy="dot.y"
            r="3.6"
          />
          <g v-if="peakPoint" class="ov-lc-peak">
            <line :x1="peakPoint.x" y1="0" :x2="peakPoint.x" y2="200" />
            <circle :cx="peakPoint.x" :cy="peakPoint.y" r="4.5" />
          </g>
          <circle
            v-if="lastDownDot"
            class="ov-lc-dot is-down"
            :cx="lastDownDot.x"
            :cy="lastDownDot.y"
            r="3.6"
          />
          <circle
            v-if="lastUpDot"
            class="ov-lc-dot is-up"
            :cx="lastUpDot.x"
            :cy="lastUpDot.y"
            r="3.6"
          />
        </svg>
        <div
          v-if="peakPoint"
          class="ov-lc-peak-tag"
          :style="{
            /* 峰值常落在最近一点（x≈1000），标签再居中就会越出砖右边界被裁；
             * 位置夹到 88%，竖虚线仍指真实峰点。 */
            left: `${Math.min(88, (peakPoint.x / 1000) * 100)}%`,
            top: `${(peakPoint.y / 200) * 100}%`,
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
