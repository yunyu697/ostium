<script setup lang="ts">
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
/**
 * `/links/:id/quality` — 链路 · 单链路质量（T5 单功能页，帧 `docs/design/v0/screens.html` f-t5 L957–L1132）。
 *
 * 帧骨架（逐件可回读）：
 *   L993 crumb「链路 · WAN1 质量」（父级由 `stores/pageObject` 登记）
 *   L994 mini「现在 9.4ms · 丢包 0.0%」　L996 窗口 24 小时　L997 近 7 天　L998 导出 CSV
 *   L1001 读数砖 150：平均延迟 / 最差 / 平均抖动 / 丢包率 / 超阈次数
 *   L1011 图砖 356：y 轴 40 + 三线（延迟 / 抖动 / 丢包）同轴 + 阈值虚线 + 最差点标注
 *   L1037 底部：分段统计（52 头条 + 34 表头 + 6 段 × ≥96 + 44 底注）+ 记录砖 520
 *
 * 降级逐条写进 `LANDING §6.38`（本页不编数）：
 *   1) 「近 7 天」：后端 `window_secs` 钳 3600–86400 → 置灰并写上限；
 *   2) 「最近 12 条记录」：后端无链路事件流 → 取告警中心最近 12 条，按来源给出口；
 *   3) 段内「这 3 次断开都在这一段」：断开不在分段的字段里 → 段行只写最差点；
 *   4) 「导出 CSV」：后端无导出接口 → 用本页 24 小时桶在本地生成。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { NButton, NSpin, useMessage } from "naive-ui";

import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";
import { get_all_wan_links } from "@/api/services/wan_link";
import {
  get_wan_quality,
  get_wan_quality_history,
  type WanQualityBucketView,
  type WanQualityHistory,
  type WanQualitySegmentView,
  type WanQualitySnapshot,
  type WanQualityTargetView,
} from "@/api/systemWanQuality";
import { list_alerts, type AlertEvent } from "@/api/systemAlerts";
import type { WanLink } from "@/lib/wan/wan_link";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import { qualityNowKind, qualityTone } from "@/lib/links/quality";

const { t, locale } = useI18n();
const route = useRoute();
const router = useRouter();
const message = useMessage();

/** 帧窗口固定 24 小时；后端上限也是 86400，7 天在服务端拿不到。 */
const WINDOW_SECS = 86400;
const PLOT_W = 1400;
const PLOT_H = 200;
/** 丢包贴着底走，占底部 26px 带，和延迟/抖动共用一条时间轴。 */
const LOSS_BAND = 26;

const loading = ref(true);
const loadError = ref("");
const historyError = ref("");
const link = ref<WanLink | null>(null);
const target = ref<WanQualityTargetView | null>(null);
const latest = ref<{
  rtt: number | null;
  loss: number | null;
  jitter: number | null;
} | null>(null);
const history = ref<WanQualityHistory | null>(null);
const intervalSecs = ref(20);
const records = ref<AlertEvent[]>([]);
const recordsError = ref("");
const segOnly = ref(false);
const hover = ref<{ x: number; label: string } | null>(null);
const chartBox = ref<HTMLElement | null>(null);
const chartCard = ref<HTMLElement | null>(null);

const linkId = computed(() => String(route.params.id ?? ""));

function shortName(l: {
  name?: string | null;
  attach_iface_name?: string | null;
}): string {
  const full = (l.name || l.attach_iface_name || "").trim();
  return full.split(/\s+/)[0] || full;
}

function ms(sec: number): number {
  return sec > 1e12 ? sec : sec * 1000;
}

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

/** 图内 x 轴标签（帧是整点）：00 / 03 / 06 … */
function hourLabel(sec: number): string {
  const d = new Date(ms(sec));
  return pad(d.getHours());
}

function clockLabel(sec: number): string {
  const d = new Date(ms(sec));
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function dayLabel(sec: number): string {
  const d = new Date(ms(sec));
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function spanLabel(start: number, end: number): string {
  return `${clockLabel(start)}–${clockLabel(end)}`;
}

function num(v: number | null | undefined, digits = 1): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  return v.toFixed(digits);
}

/* ---------------- 顶条 ---------------- */

const nowKind = computed(() => qualityNowKind(latest.value));
const nowText = computed(() => {
  const s = latest.value;
  if (nowKind.value === "none") return t("link_quality.now_none");
  if (nowKind.value === "partial")
    return t("link_quality.now_partial", { rtt: num(s?.rtt ?? null) });
  return t("link_quality.now_ok", {
    rtt: num(s?.rtt ?? null),
    loss: num(s?.loss ?? null, 1),
  });
});

const anchor_effective = computed(() => {
  if (loading.value && !link.value)
    return t("link_quality.anchor_effective_loading");
  if (loadError.value) return t("link_quality.anchor_effective_unknown");
  if (!link.value) return t("link_quality.anchor_effective_missing");
  if (!target.value) return t("link_quality.anchor_effective_no_target");
  return t("link_quality.anchor_effective", {
    target: target.value.label || target.value.host || "—",
    now: nowText.value,
  });
});
const anchor_steps = computed(() => [
  { label: t("link_quality.anchor_step_link") },
  { label: t("link_quality.anchor_step_target"), active: true },
  { label: t("link_quality.anchor_step_read") },
]);
/** 状态灯三态：缺丢包不落绿档（`lib/links/quality.ts`） */
const nowTone = computed(() =>
  qualityTone(latest.value, history.value?.thresholds),
);

/* ---------------- 读数砖 ---------------- */

const thresholds = computed(
  () => history.value?.thresholds ?? { rtt_ms: 20, loss_pct: 1, jitter_ms: 3 },
);
const summary = computed(() => history.value?.summary ?? null);
const segCount = computed(() => history.value?.segments.length ?? 0);

const peakText = computed(() => {
  const s = summary.value;
  if (!s || s.rtt_max_ms === null) return t("link_quality.sum_peak_none");
  const at = s.worst_at === null ? "—" : clockLabel(s.worst_at);
  return t("link_quality.sum_peak", { v: num(s.rtt_max_ms), at });
});

const coverText = computed(() => {
  const c = history.value?.coverage;
  if (!c) return "";
  return t("link_quality.chart_cover", {
    covered: c.covered_buckets,
    expected: c.expected_buckets,
  });
});

/* ---------------- 图表 ---------------- */

const yMax = computed(() => {
  const worst = summary.value?.rtt_max_ms ?? 0;
  const jitter = summary.value?.jitter_avg_ms ?? 0;
  const base = Math.max(worst, jitter, thresholds.value.rtt_ms * 1.2, 24);
  return Math.ceil(base / 8) * 8;
});

const chart = computed(() => {
  const hist = history.value;
  const list = hist?.series ?? [];
  if (!hist || !list.length) return null;
  const bucket = hist.bucket_secs || 300;
  const end = list[list.length - 1].start + bucket;
  const start = end - hist.window_secs;

  const xOf = (ts: number) =>
    Math.max(0, Math.min(PLOT_W, ((ts - start) / hist.window_secs) * PLOT_W));
  const yMs = (value: number) =>
    PLOT_H - (Math.min(Math.max(value, 0), yMax.value) / yMax.value) * PLOT_H;
  const yLoss = (value: number) =>
    PLOT_H -
    2 -
    Math.min(
      Math.max(value, 0) / Math.max(thresholds.value.loss_pct, 0.01),
      1,
    ) *
      LOSS_BAND;

  /* 空档：连续两桶内算连续，超过就断笔——不给缺数据的时间段连一条假线。 */
  const gap = bucket * 2;
  const build = (
    pick: (b: WanQualityBucketView) => number | null,
    yOf: (v: number) => number,
  ): {
    d: string;
    dots: { x: number; y: number; b: WanQualityBucketView }[];
  } => {
    let d = "";
    let open = false;
    let lastTs = 0;
    const dots: { x: number; y: number; b: WanQualityBucketView }[] = [];
    for (const b of list) {
      const v = pick(b);
      if (v === null || v === undefined) {
        open = false;
        continue;
      }
      const x = xOf(b.start);
      const y = yOf(v);
      if (!open || b.start - lastTs > gap)
        d += `M${x.toFixed(1)},${y.toFixed(1)}`;
      else d += `L${x.toFixed(1)},${y.toFixed(1)}`;
      open = true;
      lastTs = b.start;
      dots.push({ x, y, b });
    }
    return { d, dots };
  };

  const rtt = build((b) => b.rtt_avg_ms, yMs);
  const jit = build((b) => b.jitter_avg_ms, yMs);
  const loss = build((b) => b.loss_pct, yLoss);

  const yTicks = [yMax.value, (yMax.value * 2) / 3, yMax.value / 3, 0].map(
    (v) => ({ v, y: yMs(v) }),
  );
  const xTicks = Array.from({ length: 9 }, (_, i) => {
    const ts = start + (hist.window_secs / 8) * i;
    return {
      ts,
      x: xOf(ts),
      label: i === 8 ? t("link_quality.chart_now") : hourLabel(ts),
    };
  });

  const peak =
    hist.summary.worst_at !== null && hist.summary.rtt_max_ms !== null
      ? {
          x: xOf(hist.summary.worst_at),
          y: yMs(hist.summary.rtt_max_ms),
          label: `${clockLabel(hist.summary.worst_at)} · ${num(hist.summary.rtt_max_ms)}ms`,
        }
      : null;

  const firstLoss = loss.dots.find((d) => (d.b.loss_pct ?? 0) > 0) ?? null;
  const lossMark = firstLoss
    ? {
        x: firstLoss.x,
        y: firstLoss.y,
        label: `${clockLabel(firstLoss.b.start)} · 丢包 ${num(firstLoss.b.loss_pct, 1)}%`,
      }
    : null;

  return {
    start,
    end,
    bucket,
    window_secs: hist.window_secs,
    list,
    rtt: rtt.d,
    jit: jit.d,
    loss: loss.d,
    yTicks,
    xTicks,
    peak,
    lossMark,
    thrY: yMs(thresholds.value.rtt_ms),
    lossThrY: yLoss(thresholds.value.loss_pct),
  };
});

function onMove(ev: MouseEvent) {
  const c = chart.value;
  const box = chartBox.value;
  if (!c || !box) return;
  const rect = box.getBoundingClientRect();
  if (rect.width <= 0) return;
  const ratio = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
  const ts = c.start + c.window_secs * ratio;
  const idx = Math.max(
    0,
    Math.min(c.list.length - 1, Math.floor((ts - c.start) / c.bucket)),
  );
  const b = c.list[idx];
  if (!b) return;
  const at = clockLabel(b.start);
  const label =
    b.samples > 0
      ? t("link_quality.chart_tip", {
          at,
          rtt: num(b.rtt_avg_ms),
          jit: num(b.jitter_avg_ms),
          loss: num(b.loss_pct, 1),
        })
      : t("link_quality.chart_tip_miss", { at });
  hover.value = { x: ratio * 100, label };
}

function onLeave() {
  hover.value = null;
}

/* ---------------- 分段 ---------------- */

const segments = computed<WanQualitySegmentView[]>(() => {
  const list = (history.value?.segments ?? []).filter((s) => s.samples > 0);
  const sorted = [...list].sort((a, b) => {
    if (b.over !== a.over) return b.over - a.over;
    return (b.rtt_max_ms ?? 0) - (a.rtt_max_ms ?? 0);
  });
  return segOnly.value ? sorted.filter((s) => s.over > 0) : sorted;
});

const segBase = computed(() => summary.value?.rtt_avg_ms ?? null);

function deltaOf(s: WanQualitySegmentView): string {
  if (s.rtt_avg_ms === null || segBase.value === null)
    return t("link_quality.seg_delta_none");
  const d = s.rtt_avg_ms - segBase.value;
  const sign = d >= 0 ? "+" : "−";
  return t("link_quality.seg_delta", { sign, v: Math.abs(d).toFixed(1) });
}

function deltaTone(s: WanQualitySegmentView): string {
  if (s.rtt_avg_ms === null || segBase.value === null) return "is-mut";
  const d = s.rtt_avg_ms - segBase.value;
  if (d >= 1) return "is-warn";
  if (d <= -0.5) return "is-ok";
  return "is-mut";
}

function segWorst(s: WanQualitySegmentView): string {
  if (s.rtt_max_ms === null) return t("link_quality.seg_worst_none");
  const at = s.worst_at === null ? "—" : clockLabel(s.worst_at);
  return t("link_quality.seg_worst", { at, v: num(s.rtt_max_ms) });
}

const segFoot = computed(() => {
  const list = (history.value?.segments ?? []).filter((s) => s.samples > 0);
  if (!list.length) return t("link_quality.seg_foot_none");
  const shortest = Math.min(...list.map((s) => (s.end - s.start) / 3600));
  return t("link_quality.seg_foot", {
    n: list.length,
    h: shortest.toFixed(1).replace(/\.0$/, ""),
    secs: intervalSecs.value,
  });
});

/* ---------------- 记录 ---------------- */

const recRows = computed(() =>
  [...records.value].sort((a, b) => ms(b.last_at) - ms(a.last_at)).slice(0, 12),
);

function recDot(e: AlertEvent): string {
  if (e.resolved) return "is-ok";
  if (e.severity === "critical") return "is-bad";
  if (e.severity === "warning") return "is-warn";
  return "is-idle";
}

/** 来源只认能真跳的：质量 → 本页曲线，链路 → 设置页；其余给「—」不假装可点。 */
function recAction(e: AlertEvent): "curve" | "set" | "" {
  const s = `${e.source} ${e.kind}`.toLowerCase();
  if (s.includes("quality")) return "curve";
  if (s.includes("wan") || s.includes("link")) return "set";
  return "";
}

function recSub(e: AlertEvent): string {
  const parts = [dayLabel(e.last_at)];
  if (e.detail) parts.push(e.detail);
  if (e.count > 1) parts.push(t("link_quality.rec_count", { n: e.count }));
  return parts.join(" · ");
}

function goCurve() {
  chartCard.value?.scrollIntoView({ behavior: "smooth", block: "center" });
}

function goSet() {
  router.push({ name: "routes.link-settings", params: { id: linkId.value } });
}

/* ---------------- 导出 ---------------- */

function exportCsv() {
  const list = chart.value?.list ?? [];
  if (!list.length) {
    message.warning(t("link_quality.export_empty"));
    return;
  }
  const rows = [
    "start,time,samples,rtt_avg_ms,rtt_max_ms,jitter_avg_ms,loss_pct,over",
  ];
  for (const b of list) {
    rows.push(
      [
        b.start,
        clockLabel(b.start),
        b.samples,
        b.rtt_avg_ms ?? "",
        b.rtt_max_ms ?? "",
        b.jitter_avg_ms ?? "",
        b.loss_pct ?? "",
        b.over,
      ].join(","),
    );
  }
  const name = `${shortName(link.value ?? { name: "link" })}-quality-24h.csv`;
  const blob = new Blob([`\ufeff${rows.join("\n")}`], {
    type: "text/csv;charset=utf-8",
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
  message.success(t("link_quality.export_ok", { n: list.length }));
}

/* ---------------- 载入 ---------------- */

async function load() {
  loading.value = true;
  loadError.value = "";
  historyError.value = "";
  recordsError.value = "";
  const [linksR, qR, alertsR] = await Promise.allSettled([
    get_all_wan_links(),
    get_wan_quality(),
    list_alerts({ limit: 12 }),
  ]);

  if (linksR.status === "fulfilled") {
    const hit = (linksR.value ?? []).find((l) => l.id === linkId.value) ?? null;
    link.value = hit;
    if (hit) {
      set_page_object(
        t("link_quality.crumb_parent"),
        `${shortName(hit)} ${t("link_quality.crumb_current")}`,
      );
    }
  } else {
    loadError.value = String(
      (linksR as PromiseRejectedResult).reason?.message ?? linksR,
    );
  }

  if (qR.status === "rejected") {
    const msg = String((qR as PromiseRejectedResult).reason?.message ?? qR);
    if (!loadError.value) loadError.value = msg;
  }

  if (qR.status === "fulfilled") {
    const snap = qR.value as WanQualitySnapshot;
    intervalSecs.value = snap.interval_secs || 20;
    const names = link.value
      ? [
          link.value.section_iface_name(),
          link.value.attach_iface_name || link.value.section_iface_name(),
        ]
      : [];
    const hit =
      (snap.targets ?? []).find((x) => names.includes(x.iface)) ?? null;
    target.value = hit;
    latest.value = hit
      ? {
          rtt: hit.latest?.rtt_avg_ms ?? null,
          loss: hit.latest?.loss_pct ?? null,
          jitter: hit.latest?.jitter_ms ?? null,
        }
      : null;
    if (hit) {
      try {
        history.value = await get_wan_quality_history(hit.id, WINDOW_SECS);
      } catch (err: any) {
        historyError.value = err?.displayed
          ? t("common.see_notice")
          : (err?.message ?? String(err));
      }
    }
  }

  if (alertsR.status === "fulfilled") {
    records.value = alertsR.value.events ?? [];
  } else {
    recordsError.value = t("link_quality.rec_error");
  }

  loading.value = false;
}

/* 视觉基线 f-t5：实时状态、窗口、近 7 天/导出 CSV/调阈值在顶条，宽屏隐藏页内重复页头。 */
watch(
  () => [
    link.value?.name,
    nowText.value,
    nowTone.value,
    Boolean(chart.value),
    locale.value,
  ],
  () => {
    if (!link.value) {
      clear_page_topbar();
      return;
    }
    set_page_topbar({
      statusText: nowText.value,
      statusTone: nowTone.value,
      meta: [`${t("link_quality.win_label")} ${t("link_quality.win_24h")}`],
      metrics: [],
      note: "",
      actions: [
        {
          key: "win7d",
          label: t("link_quality.win_7d"),
          disabled: true,
          onClick: () => undefined,
        },
        {
          key: "export",
          label: t("link_quality.export_csv"),
          disabled: !chart.value,
          onClick: exportCsv,
        },
        {
          key: "thresholds",
          label: t("link_quality.act_thresholds"),
          primary: true,
          onClick: () => router.push({ name: "routes.wan-quality" }),
        },
      ],
      refresh: null,
    });
  },
  { immediate: true },
);

onMounted(load);
onBeforeUnmount(() => {
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page lq-page pg-wide">
    <div class="pg-head lq-head">
      <div class="lq-mini">
        <span class="lq-now">
          <span class="lq-dot" :class="`is-${nowTone}`"></span>
          {{ nowText }}
        </span>
        <span class="lq-win"
          >{{ t("link_quality.win_label") }}
          <b>{{ t("link_quality.win_24h") }}</b></span
        >
      </div>
      <div class="lq-tools">
        <n-button secondary disabled :title="t('link_quality.win_7d_off')">
          {{ t("link_quality.win_7d") }}
        </n-button>
        <n-button secondary :disabled="!chart" @click="exportCsv">
          {{ t("link_quality.export_csv") }}
        </n-button>
        <n-button
          type="primary"
          @click="router.push({ name: 'routes.wan-quality' })"
        >
          {{ t("link_quality.act_thresholds") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      v-if="link"
      :what="t('link_quality.anchor_what')"
      :layer="t('link_quality.anchor_layer')"
      :impact="t('link_quality.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="loadError" class="lq-error">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="load()">
        {{ t("common.retry") }}
      </button>
    </div>

    <div v-if="!link && !loading" class="lq-missing">
      <OverviewEmpty
        :title="t('link_quality.notfound_title')"
        :hint="t('link_quality.notfound_hint')"
        :label="t('link_quality.notfound_action')"
        to="/links"
      />
    </div>

    <div v-else-if="link && !loading && !target" class="lq-missing">
      <OverviewEmpty
        :title="t('link_quality.no_target_title')"
        :hint="t('link_quality.no_target_hint')"
        :label="t('link_quality.no_target_action')"
        to="/network/wan-quality"
      />
    </div>

    <div v-else-if="loading" class="lq-spin">
      <n-spin size="small" :description="t('common.loading')" />
    </div>

    <div v-else class="lq-body">
      <!-- 读数砖 150 -->
      <section class="lq-brick lq-sum">
        <div class="lq-bh">
          <span class="t">{{ t("link_quality.sum_t") }}</span>
          <span class="s">
            {{
              t("link_quality.sum_s", {
                rtt: thresholds.rtt_ms,
                loss: thresholds.loss_pct,
              })
            }}
          </span>
          <span class="r">{{ peakText }}</span>
        </div>
        <div class="lq-kvs">
          <div class="lq-kv">
            <span class="k">{{ t("link_quality.sum_avg") }}</span>
            <span class="lq-big">
              {{ num(summary?.rtt_avg_ms)
              }}<span class="u">{{ t("link_quality.unit_ms") }}</span>
            </span>
          </div>
          <div class="lq-kv">
            <span class="k">{{ t("link_quality.sum_max") }}</span>
            <span class="lq-mid">
              {{ num(summary?.rtt_max_ms)
              }}<span class="u">{{ t("link_quality.unit_ms") }}</span>
            </span>
          </div>
          <div class="lq-kv">
            <span class="k">{{ t("link_quality.sum_jitter") }}</span>
            <span class="lq-mid">
              {{ num(summary?.jitter_avg_ms)
              }}<span class="u">{{ t("link_quality.unit_ms") }}</span>
            </span>
          </div>
          <div class="lq-kv">
            <span class="k">{{ t("link_quality.sum_loss") }}</span>
            <span class="lq-mid">
              {{ num(summary?.loss_pct, 2)
              }}<span class="u">{{ t("link_quality.unit_pct") }}</span>
            </span>
          </div>
          <div class="lq-kv">
            <span class="k">{{ t("link_quality.sum_over") }}</span>
            <span class="lq-mid">
              {{ summary?.over ?? "—"
              }}<span class="u">{{ t("link_quality.unit_n") }}</span>
            </span>
          </div>
        </div>
      </section>

      <!-- 图砖 356 -->
      <section ref="chartCard" class="lq-brick lq-chartb">
        <div class="lq-bh">
          <span class="t">{{ t("link_quality.chart_t") }}</span>
          <span class="s">{{ t("link_quality.chart_s") }}</span>
          <span class="r">{{ t("link_quality.chart_r") }}</span>
        </div>
        <div v-if="historyError" class="lq-inline-error">
          <span>{{ t("link_quality.load_fail") }} · {{ historyError }}</span>
          <button type="button" class="list-act" @click="load()">
            {{ t("common.retry") }}
          </button>
        </div>
        <div v-else-if="!chart" class="lq-plot-wait">
          {{ t("link_quality.loading") }}
        </div>
        <div v-else class="lq-plot">
          <div class="lq-yaxis">
            <span
              v-for="tick in chart.yTicks"
              :key="tick.v"
              :style="{ top: `${(tick.y / PLOT_H) * 100}%` }"
            >
              {{ tick.v.toFixed(0) }}
            </span>
          </div>
          <div
            ref="chartBox"
            class="lq-svgwrap"
            @mousemove="onMove"
            @mouseleave="onLeave"
          >
            <svg
              class="lq-svg"
              :viewBox="`0 0 ${PLOT_W} ${PLOT_H}`"
              preserveAspectRatio="none"
              role="img"
              :aria-label="t('link_quality.chart_t')"
            >
              <line
                v-for="tick in chart.yTicks"
                :key="`g${tick.v}`"
                x1="0"
                :y1="tick.y"
                :x2="PLOT_W"
                :y2="tick.y"
                class="lq-grid"
              />
              <line
                v-for="tick in chart.xTicks"
                :key="`v${tick.ts}`"
                :x1="tick.x"
                y1="0"
                :x2="tick.x"
                :y2="PLOT_H"
                class="lq-vgrid"
              />
              <line
                x1="0"
                :y1="chart.thrY"
                :x2="PLOT_W"
                :y2="chart.thrY"
                class="lq-thr"
              />
              <text
                :x="PLOT_W - 4"
                :y="chart.thrY - 5"
                class="lq-thr-txt"
                text-anchor="end"
              >
                {{ t("link_quality.chart_thr", { v: thresholds.rtt_ms }) }}
              </text>
              <line
                x1="0"
                :y1="chart.lossThrY"
                :x2="PLOT_W"
                :y2="chart.lossThrY"
                class="lq-thr"
              />
              <path :d="chart.jit" class="lq-line is-jit" />
              <path :d="chart.loss" class="lq-line is-loss" />
              <path :d="chart.rtt" class="lq-line is-rtt" />
              <line
                v-if="chart.peak"
                :x1="chart.peak.x"
                y1="0"
                :x2="chart.peak.x"
                :y2="PLOT_H"
                class="lq-mark"
              />
              <circle
                v-if="chart.peak"
                :cx="chart.peak.x"
                :cy="chart.peak.y"
                r="4"
                class="lq-peak-dot"
              />
              <text
                v-if="chart.peak"
                :x="chart.peak.x + 10"
                :y="chart.peak.y - 8"
                class="lq-peak-txt"
              >
                {{ chart.peak.label }}
              </text>
              <text
                v-if="chart.lossMark"
                :x="chart.lossMark.x + 10"
                :y="PLOT_H - 8"
                class="lq-loss-txt"
              >
                {{ chart.lossMark.label }}
              </text>
            </svg>
            <div v-if="hover" class="lq-tip" :style="{ left: `${hover.x}%` }">
              {{ hover.label }}
            </div>
          </div>
        </div>
        <div class="lq-xaxis">
          <span
            v-for="tick in chart?.xTicks ?? []"
            :key="`x${tick.ts}`"
            :style="{ left: `${(tick.x / PLOT_W) * 100}%` }"
          >
            {{ tick.label }}
          </span>
        </div>
        <div class="lq-cover">{{ coverText }}</div>
      </section>

      <!-- 底部：分段统计 + 记录 -->
      <div class="lq-bottom">
        <section class="lq-brick lq-seg">
          <div class="lq-seg__head">
            <span class="t">{{ t("link_quality.seg_t") }}</span>
            <span class="s">{{ t("link_quality.seg_s") }}</span>
            <span class="sp"></span>
            <span
              class="lq-chip"
              :class="{ 'is-on': !segOnly }"
              @click="segOnly = false"
            >
              {{ t("link_quality.seg_all") }}
            </span>
            <span
              class="lq-chip"
              :class="{ 'is-on': segOnly }"
              @click="segOnly = true"
            >
              {{ t("link_quality.seg_over") }}
            </span>
          </div>
          <div class="lq-tblh">
            <span style="width: 190px">{{
              t("link_quality.seg_col_span")
            }}</span>
            <span style="width: 130px; text-align: right">{{
              t("link_quality.seg_col_avg")
            }}</span>
            <span style="width: 130px; text-align: right">{{
              t("link_quality.seg_col_max")
            }}</span>
            <span style="width: 110px; text-align: right">{{
              t("link_quality.seg_col_jit")
            }}</span>
            <span style="width: 110px; text-align: right">{{
              t("link_quality.seg_col_loss")
            }}</span>
            <span style="width: 120px; text-align: right">{{
              t("link_quality.seg_col_over")
            }}</span>
            <span style="flex: 1">{{ t("link_quality.seg_col_delta") }}</span>
          </div>
          <div v-if="!segments.length" class="lq-seg__empty">
            <span>{{
              segOnly
                ? t("link_quality.seg_empty_over")
                : t("link_quality.seg_foot_none")
            }}</span>
            <button type="button" class="list-act" @click="load()">
              {{ t("common.refresh") }}
            </button>
          </div>
          <div
            v-for="s in segments"
            :key="s.start"
            class="lq-trow"
            :class="{ 'is-worst': s.over > 0 }"
          >
            <span style="width: 190px; font-weight: 650">{{
              spanLabel(s.start, s.end)
            }}</span>
            <span style="width: 130px; text-align: right">{{
              num(s.rtt_avg_ms)
            }}</span>
            <span style="width: 130px; text-align: right; font-weight: 650">{{
              num(s.rtt_max_ms)
            }}</span>
            <span style="width: 110px; text-align: right">{{
              num(s.jitter_avg_ms)
            }}</span>
            <span style="width: 110px; text-align: right"
              >{{ num(s.loss_pct, 1) }}%</span
            >
            <span
              style="width: 120px; text-align: right"
              :class="{ 'is-warn-txt': s.over > 0 }"
            >
              {{ s.over }}
            </span>
            <span class="lq-delta" :class="deltaTone(s)">
              <div>{{ deltaOf(s) }}</div>
              <div class="sub">{{ segWorst(s) }}</div>
            </span>
          </div>
          <div class="lq-seg__foot">{{ segFoot }}</div>
        </section>

        <section class="lq-brick lq-rec">
          <div class="lq-bh lq-rec__head">
            <span class="t">{{ t("link_quality.rec_t") }}</span>
            <span class="s">{{ t("link_quality.rec_s") }}</span>
            <span
              class="r link"
              @click="router.push({ name: 'routes.alerts' })"
            >
              {{ t("link_quality.rec_all") }}
            </span>
          </div>
          <div class="lq-rec__head2">{{ t("link_quality.rec_src") }}</div>
          <div v-if="recordsError" class="lq-inline-error">
            <span>{{ recordsError }}</span>
            <button type="button" class="list-act" @click="load()">
              {{ t("common.retry") }}
            </button>
          </div>
          <div v-else-if="!recRows.length" class="lq-empty-plot">
            <span>{{ t("link_quality.rec_empty") }}</span>
            <router-link class="list-act" to="/alerts">
              {{ t("link_quality.rec_empty_action") }}
            </router-link>
          </div>
          <div v-else class="lq-rec__list">
            <div v-for="e in recRows" :key="e.id" class="lq-issue">
              <span class="lq-dot" :class="recDot(e)"></span>
              <span class="tx">
                <div>{{ e.title || e.kind }}</div>
                <div class="sub">{{ recSub(e) }}</div>
              </span>
              <span v-if="recAction(e) === 'curve'" class="go" @click="goCurve">
                {{ t("link_quality.rec_look_curve") }}
              </span>
              <span
                v-else-if="recAction(e) === 'set'"
                class="go"
                @click="goSet"
              >
                {{ t("link_quality.rec_look_set") }}
              </span>
              <span v-else class="go is-off">{{
                t("link_quality.rec_none")
              }}</span>
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>

<style scoped>
.lq-page {
  display: flex;
  flex-direction: column;
  /* 全站 .pg-page 带 gap:20px !important；帧这页砖间距是 12，必须同权重压回 */
  gap: 12px !important;
  height: 100%;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
}

.lq-head {
  align-items: center;
}

.lq-mini {
  display: flex;
  align-items: center;
  gap: 16px;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
  min-width: 0;
}

.lq-now {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.lq-win b {
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}

.lq-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 999px;
  background: var(--v0-faint, #98a1ad);
}

.lq-dot.is-ok {
  background: var(--v0-ok, #15803d);
}

.lq-dot.is-warn {
  background: var(--v0-warn, #b45309);
}

.lq-dot.is-bad {
  background: var(--v0-bad, #b91c1c);
}

.lq-tools {
  display: flex;
  align-items: center;
  gap: 8px;
}

.lq-error,
.lq-inline-error {
  font-size: 12px;
  color: var(--v0-bad, #b91c1c);
}

.lq-missing {
  padding: 40px 0;
}

.lq-spin {
  padding: 40px;
  display: flex;
  justify-content: center;
}

.lq-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  /* 全站 .pg-page > * 是 flex:0 0 auto，会把本主体压成内容高、让底部砖拿不到剩余；
     这里要同权重抢回剩余高度。 */
  flex: 1 1 0 !important;
  min-height: 0 !important;
}

.lq-brick {
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 16px;
  padding: 14px 20px;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.lq-bh {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 8px;
}

.lq-bh .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}

.lq-bh .s {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-bh .r {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-bh .r.link {
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
}

/* 读数砖 150 */
.lq-sum {
  flex: 0 0 150px;
}

.lq-kvs {
  display: flex;
  align-items: flex-end;
  gap: 40px;
  flex: 1;
}

.lq-kv {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.lq-kv .k {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-big {
  font-size: 40px;
  font-weight: 650;
  line-height: 1;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
}

.lq-mid {
  font-size: 26px;
  font-weight: 650;
  line-height: 1.1;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
}

.lq-big .u,
.lq-mid .u {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--v0-faint, #98a1ad);
  margin-left: 2px;
}

/* 图砖 356 */
.lq-chartb {
  flex: 0 0 356px;
  min-height: 0;
  overflow: hidden;
}

.lq-empty-plot,
.lq-plot-wait {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}

.lq-plot {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: 8px;
}

.lq-yaxis {
  width: 40px;
  position: relative;
  text-align: right;
  font-size: 10px;
  color: var(--v0-faint, #98a1ad);
}

.lq-yaxis span {
  position: absolute;
  right: 0;
  transform: translateY(-50%);
}

.lq-svgwrap {
  flex: 1;
  min-width: 0;
  min-height: 0;
  position: relative;
}

.lq-svg {
  display: block;
  width: 100%;
  height: 100%;
}

.lq-grid {
  stroke: #e6ebf2;
  stroke-width: 1;
  vector-effect: non-scaling-stroke;
}

.lq-vgrid {
  stroke: #edf1f7;
  stroke-width: 1;
  vector-effect: non-scaling-stroke;
}

.lq-thr {
  stroke: var(--v0-warn, #b45309);
  stroke-width: 1;
  stroke-dasharray: 5 5;
  vector-effect: non-scaling-stroke;
}

.lq-thr-txt {
  font-size: 10px;
  fill: var(--v0-warn, #b45309);
}

.lq-line {
  fill: none;
  stroke-width: 2;
  vector-effect: non-scaling-stroke;
}

.lq-line.is-rtt {
  stroke: var(--v0-acc, #2563eb);
  stroke-width: 2.5;
}

.lq-line.is-jit {
  stroke: #e8a33d;
}

.lq-line.is-loss {
  stroke: var(--v0-bad, #b91c1c);
}

.lq-mark {
  stroke: var(--v0-acc, #2563eb);
  stroke-width: 1;
  stroke-dasharray: 3 3;
  vector-effect: non-scaling-stroke;
}

.lq-peak-dot {
  fill: #fff;
  stroke: var(--v0-acc, #2563eb);
  stroke-width: 2;
}

.lq-peak-txt {
  font-size: 11px;
  fill: var(--v0-acc, #2563eb);
}

.lq-loss-txt {
  font-size: 11px;
  fill: var(--v0-bad, #b91c1c);
}

.lq-tip {
  position: absolute;
  top: -6px;
  transform: translate(-50%, -100%);
  background: rgba(22, 27, 35, 0.92);
  color: #fff;
  font-size: 11px;
  padding: 5px 8px;
  border-radius: 6px;
  white-space: nowrap;
  pointer-events: none;
  z-index: 2;
}

.lq-xaxis {
  position: relative;
  flex: 0 0 18px;
  height: 18px;
  margin-left: 48px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  padding-top: 6px;
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-xaxis span {
  position: absolute;
  transform: translateX(-50%);
  white-space: nowrap;
}

.lq-xaxis span:first-child {
  transform: none;
}

.lq-xaxis span:last-child {
  transform: translateX(-100%);
}

.lq-cover {
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
  margin-top: 2px;
}

/* 底部 */
.lq-bottom {
  flex: 1 1 0;
  min-height: 0;
  display: flex;
  gap: 12px;
}

.lq-seg {
  flex: 1;
  min-width: 0;
  padding: 0;
  overflow: hidden;
}

.lq-seg__head {
  height: 52px;
  flex: 0 0 52px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}

.lq-seg__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}

.lq-seg__head .s {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-seg__head .sp {
  flex: 1;
}

.lq-chip {
  height: 30px;
  padding: 0 12px;
  display: inline-flex;
  align-items: center;
  border-radius: 8px;
  border: 1px solid var(--v0-line, #e2e7ee);
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
  cursor: pointer;
  user-select: none;
}

.lq-chip.is-on {
  background: var(--v0-acc, #2563eb);
  border-color: var(--v0-acc, #2563eb);
  color: #fff;
}

.lq-tblh {
  height: 34px;
  flex: 0 0 34px;
  display: flex;
  align-items: center;
  border-bottom: 1px solid var(--v0-line, #e2e7ee);
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
  background: var(--v0-line2, #f1f4f8);
}

.lq-tblh span,
.lq-trow > span {
  padding: 0 12px;
  flex: 0 0 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.lq-trow {
  flex: 1 1 0;
  min-height: 0;
  display: flex;
  align-items: center;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
}

.lq-trow.is-worst {
  background: #f7f9fc;
  box-shadow: inset 3px 0 0 var(--v0-warn, #b45309);
}

.lq-trow .is-warn-txt {
  color: var(--v0-warn, #b45309);
}

.lq-delta {
  flex: 1 1 auto !important;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 11.5px;
  white-space: normal !important;
}

.lq-delta .sub {
  color: var(--v0-faint, #98a1ad);
}

.lq-delta.is-warn {
  color: var(--v0-warn, #b45309);
}

.lq-delta.is-ok {
  color: var(--v0-ok, #15803d);
}

.lq-delta.is-mut {
  color: var(--v0-mut, #6a7480);
}

.lq-seg__empty {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}

.lq-seg__foot {
  height: 44px;
  flex: 0 0 44px;
  display: flex;
  align-items: center;
  padding: 0 20px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

/* 记录砖 520 */
.lq-rec {
  flex: 0 0 520px;
  padding: 0;
}

.lq-rec__head {
  height: 52px;
  flex: 0 0 52px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 20px;
  margin-bottom: 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}

.lq-rec__head2 {
  flex: 0 0 auto;
  padding: 6px 20px;
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
}

.lq-rec__list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 20px;
}

.lq-issue {
  display: flex;
  align-items: center;
  gap: 10px;
  /* 帧是 8px 0；改 6 让 12 条在 754 高的砖里一屏放完（8 会多出 26 要内滚半行） */
  padding: 6px 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}

.lq-issue:last-child {
  border-bottom: none;
}

.lq-issue .tx {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  color: var(--v0-txt, #161b23);
}

.lq-issue .tx .sub {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
  margin-top: 2px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.lq-issue .go {
  font-size: 11.5px;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  flex: 0 0 auto;
}

.lq-issue .go.is-off {
  color: var(--v0-faint, #98a1ad);
  cursor: default;
}

.lq-dot.is-idle {
  background: var(--v0-faint, #98a1ad);
}

/* 宽屏时 12 条记录在大砖里均分，不出内滚；窄档砖矮，保留滚动 */
@media (min-width: 1521px) {
  .lq-issue {
    flex: 1 1 0;
    min-height: 0;
  }
}

@media (max-width: 1520px) {
  /* 窄档堆叠：底部两块改为按内容定高，让整页滚动，而不是把分段表裁在主体里 */
  .lq-body {
    flex: 0 0 auto !important;
  }

  .lq-bottom {
    flex: 0 0 auto;
    flex-direction: column;
  }

  .lq-seg {
    flex: 0 0 auto;
    height: 706px;
    min-height: 706px;
  }

  .lq-rec {
    flex: 0 0 auto;
    max-height: 460px;
  }

  .lq-chartb {
    flex: 0 0 320px;
  }

  .lq-trow {
    min-height: 96px;
    max-height: 96px;
  }
}
</style>
