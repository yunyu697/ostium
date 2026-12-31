<script lang="ts" setup>
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NInput,
  NInputNumber,
  NSwitch,
  useMessage,
} from "naive-ui";

import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_wan_quality,
  get_wan_quality_history,
  probe_wan_quality,
  save_wan_quality,
  type WanQualityHistory,
  type WanQualitySample,
  type WanQualitySegmentView,
  type WanQualitySnapshot,
  type WanQualityTargetInput,
  type WanQualityTargetView,
} from "@/api/systemWanQuality";
import { list_alerts, type AlertEvent } from "@/api/systemAlerts";
import {
  wan_quality_status,
  type WanQualityStatus,
} from "@/lib/wan/quality_status";

interface TargetDraft {
  id: string;
  label: string;
  host: string;
  iface: string;
  enabled: boolean;
}

const { t, locale } = useI18n();
const message = useMessage();

const empty_snapshot = (): WanQualitySnapshot => ({
  enabled: false,
  interval_secs: 30,
  updated_at: null,
  targets: [],
  probe_available: false,
});

const snapshot = ref<WanQualitySnapshot>(empty_snapshot());
const draft = reactive<{
  enabled: boolean;
  interval_secs: number | null;
  targets: TargetDraft[];
}>({
  enabled: false,
  interval_secs: 30,
  targets: [],
});
const loading = ref(false);
const loaded = ref(false);
const probing = ref(false);
const saving = ref(false);
const loadError = ref("");
const formError = ref("");
const historyId = ref("");
let timer: number | undefined;

const targets = computed(() => snapshot.value.targets);
const enabledTargets = computed(() =>
  targets.value.filter((item) => item.enabled),
);
/* 目标由 A2 现状表选中（点一行 → historyId）；D 段不再按目标切，
 * 所以原来段头的目标下拉在 N42 一起退场，选择入口只剩 A2 一处。 */
const historyTarget = computed(
  () =>
    targets.value.find((item) => item.id === historyId.value) ??
    targets.value[0] ??
    null,
);
/* T5 D 段（N42）：最近记录改由告警事件承载——稿写「只记异常与恢复」，
 * 全站唯一有恢复语义的事件源是告警中心（`/system/alerts` 的 `events[].resolved`）。
 * 告警按 dedupe_key 合并：合并只更新 `last_at`、不动它在库里的位置，
 * 所以必须先按 `last_at` 重排再截 12 条，否则「5 分钟前又发生一次」会被埋在旧位置。 */
const records = ref<AlertEvent[]>([]);
const recordsLoading = ref(false);
const recordsError = ref("");
const recordRows = computed(() =>
  [...records.value]
    .sort((a, b) => (b.last_at ?? 0) - (a.last_at ?? 0))
    .slice(0, 12),
);
const canProbe = computed(
  () => snapshot.value.probe_available && enabledTargets.value.length > 0,
);

const anchor_effective = computed(() => {
  if (!loaded.value) return t("wan_quality.anchor_effective_loading");
  if (loadError.value) return t("wan_quality.anchor_effective_unknown");
  return t("wan_quality.anchor_effective", {
    state: snapshot.value.enabled ? t("wan_quality.on") : t("wan_quality.off"),
    interval: snapshot.value.interval_secs,
    n: enabledTargets.value.length,
    total: targets.value.length,
  });
});
const anchor_steps = computed(() => [
  { label: t("wan_quality.anchor_step_target") },
  { label: t("wan_quality.anchor_step_probe"), active: true },
  { label: t("wan_quality.anchor_step_read") },
]);
/* 动作区要写明代价：一轮 ICMP 对每个启用目标发一包，按目标数估个上界。 */
const probe_secs = computed(() => Math.max(2, enabledTargets.value.length * 2));

/* 改动计数按字段与线上生效值逐个深比（N23 口径）：改回原值必须归零，
 * 不用 dirty 布尔——布尔会让「改完又改回来」永远停在脏态。目标按 id 对齐，
 * 新增 / 删除各计 1 项。 */
const changed_count = computed(() => {
  const snap = snapshot.value;
  let n = 0;
  if (draft.enabled !== snap.enabled) n += 1;
  if ((draft.interval_secs ?? 0) !== snap.interval_secs) n += 1;
  const byId = new Map(snap.targets.map((item) => [item.id, item]));
  const seen = new Set<string>();
  for (const item of draft.targets) {
    if (!item.id) {
      n += 1;
      continue;
    }
    seen.add(item.id);
    const base = byId.get(item.id);
    if (!base) {
      n += 1;
      continue;
    }
    if (item.label.trim() !== base.label) n += 1;
    if (item.host.trim() !== base.host) n += 1;
    if ((item.iface || "").trim() !== (base.iface || "")) n += 1;
    if (item.enabled !== base.enabled) n += 1;
  }
  for (const id of byId.keys()) if (!seen.has(id)) n += 1;
  return n;
});

/* 窄档收列（CONTROLS §3-14）：1152 下 9 列会把名称压到 105px。收掉「接口」与
 * 「抖动」两列——接口在配置段里逐行都写（留空即系统路由），抖动是三个读数里最次要的。 */
const narrow = ref(false);
function sync_narrow() {
  narrow.value = window.innerWidth < 1520;
}

const now_cols = computed<ListColumn[]>(() => {
  const cols: ListColumn[] = [
    { key: "name", label: t("wan_quality.target_name"), w: "minmax(0,1.2fr)" },
    { key: "host", label: t("wan_quality.target_host"), w: "minmax(0,1.5fr)" },
  ];
  if (!narrow.value)
    cols.push({
      key: "iface",
      label: t("wan_quality.target_iface"),
      w: "120px",
    });
  cols.push(
    { key: "status", label: t("wan_quality.status"), w: "112px" },
    {
      key: "rtt",
      label: t("wan_quality.latency"),
      w: "96px",
      align: "right",
    },
    { key: "loss", label: t("wan_quality.loss"), w: "88px", align: "right" },
  );
  if (!narrow.value)
    cols.push({
      key: "jitter",
      label: t("wan_quality.jitter"),
      w: "96px",
      align: "right",
    });
  cols.push(
    { key: "spark", label: t("wan_quality.trend"), w: "142px" },
    {
      key: "seen",
      label: t("wan_quality.latest"),
      w: "132px",
      align: "right",
    },
  );
  return cols;
});

const edit_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("wan_quality.target_name"), w: "minmax(0,1fr)" },
  { key: "host", label: t("wan_quality.target_host"), w: "minmax(0,1.3fr)" },
  { key: "iface", label: t("wan_quality.target_iface"), w: "minmax(0,1fr)" },
  { key: "on", label: t("wan_quality.target_on"), w: "64px", align: "right" },
  {
    key: "act",
    label: t("wan_quality.target_actions"),
    w: "64px",
    align: "right",
  },
]);

onMounted(() => {
  sync_narrow();
  window.addEventListener("resize", sync_narrow);
  load();
  timer = window.setInterval(() => {
    if (!document.hidden) {
      load(true);
      if (historyId.value) void load_history(true);
    }
  }, 30000);
});

onUnmounted(() => {
  window.removeEventListener("resize", sync_narrow);
  if (timer !== undefined) window.clearInterval(timer);
});

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_wan_quality();
    snapshot.value = data;
    /* 有未保存改动时不拿轮询结果覆盖输入框（每 30 秒一次轮询会把正在编辑的字吞掉）。 */
    if (!silent || changed_count.value === 0) apply_draft(data);
    if (
      !historyId.value ||
      !data.targets.some((item) => item.id === historyId.value)
    ) {
      historyId.value = data.targets[0]?.id ?? "";
    }
    if (historyId.value) void load_history(true);
    /* 记录段与目标现状同一轮取：刷新键与 30 秒轮询都走这里，两个段不会一新一旧。 */
    void load_records(silent);
  } catch (err: any) {
    if (!silent)
      loadError.value = error_text(err) || t("wan_quality.load_failed");
  } finally {
    if (!silent) loading.value = false;
    loaded.value = true;
  }
}

function apply_draft(data: WanQualitySnapshot) {
  draft.enabled = data.enabled;
  draft.interval_secs = data.interval_secs;
  draft.targets = data.targets.map((item) => ({
    id: item.id,
    label: item.label,
    host: item.host,
    iface: item.iface,
    enabled: item.enabled,
  }));
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function discard() {
  apply_draft(snapshot.value);
  formError.value = "";
}

function add_target() {
  if (draft.targets.length >= 8) {
    formError.value = t("wan_quality.max_targets");
    return;
  }
  draft.targets.push({ id: "", label: "", host: "", iface: "", enabled: true });
  formError.value = "";
}

function remove_target(index: number) {
  draft.targets.splice(index, 1);
  formError.value = "";
}

function pick_target(key: string) {
  historyId.value = key;
}

function validate(): boolean {
  formError.value = "";
  const interval = draft.interval_secs;
  if (
    interval === null ||
    !Number.isInteger(interval) ||
    interval < 5 ||
    interval > 300
  ) {
    formError.value = t("wan_quality.invalid_interval");
    return false;
  }
  if (draft.targets.length > 8) {
    formError.value = t("wan_quality.max_targets");
    return false;
  }
  const ids = new Set<string>();
  for (const item of draft.targets) {
    if (!item.label.trim() || !item.host.trim()) {
      formError.value = t("wan_quality.invalid_target");
      return false;
    }
    if (item.id && ids.has(item.id)) {
      formError.value = t("wan_quality.duplicate_id");
      return false;
    }
    if (item.id) ids.add(item.id);
  }
  return true;
}

async function save() {
  if (!validate()) return;
  saving.value = true;
  try {
    const payload = {
      enabled: draft.enabled,
      interval_secs: draft.interval_secs as number,
      targets: draft.targets.map<WanQualityTargetInput>((item) => ({
        id: item.id || null,
        label: item.label.trim(),
        host: item.host.trim(),
        iface: item.iface.trim() || null,
        enabled: item.enabled,
      })),
    };
    const data = await save_wan_quality(payload);
    snapshot.value = data;
    apply_draft(data);
    message.success(t("wan_quality.save_ok"));
  } catch (err: any) {
    formError.value = error_text(err) || t("wan_quality.save_failed");
  } finally {
    saving.value = false;
  }
}

async function probe() {
  if (!canProbe.value) return;
  probing.value = true;
  try {
    const data = await probe_wan_quality();
    snapshot.value = data;
    if (changed_count.value === 0) apply_draft(data);
    message.success(t("wan_quality.probe_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wan_quality.probe_failed"));
  } finally {
    probing.value = false;
  }
}

/* 状态不用胶囊：行内色点 + 文字（v0-list.css 的 .list-st）。一列胶囊会把表右缘变成色块。 */
const STATUS_CLASS: Record<WanQualityStatus, string> = {
  healthy: "",
  degraded: "is-warn",
  unreachable: "is-bad",
  disabled: "is-off",
  wait_probe: "is-off",
};
const STATUS_KEY: Record<WanQualityStatus, string> = {
  healthy: "wan_quality.healthy",
  degraded: "wan_quality.degraded",
  unreachable: "wan_quality.unreachable",
  disabled: "wan_quality.disabled",
  wait_probe: "wan_quality.wait_probe",
};

function target_status(target: WanQualityTargetView): WanQualityStatus {
  return wan_quality_status(
    snapshot.value.enabled,
    target.enabled,
    target.latest?.loss_pct,
    target.last_error,
  );
}

function status_class(target: WanQualityTargetView): string {
  return STATUS_CLASS[target_status(target)];
}

function status_label(target: WanQualityTargetView): string {
  return t(STATUS_KEY[target_status(target)]);
}

function format_time(sec: number | null | undefined): string {
  if (!sec) return "—";
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  return new Intl.DateTimeFormat(lang, {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(new Date(sec * 1000));
}

function format_ms(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(2)} ${t("wan_quality.ms")}`;
}

function format_loss(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(1)}%`;
}

function iface_text(target: WanQualityTargetView): string {
  return target.iface || t("wan_quality.target_iface_ph");
}

/* 趋势是行内迷你柱：高度=延迟、颜色=丢包（10 笔，约 5 分钟）。不把每个目标做成一张卡——
 * 8 个目标就是 8 张卡，页高翻三倍且首屏看不到配置。 */
function spark(target: WanQualityTargetView) {
  const samples = target.samples.slice(-10);
  const values = samples
    .map((item) => item.rtt_avg_ms)
    .filter((item): item is number => item !== null);
  const max = Math.max(...values, 1);
  return samples.map((item: WanQualitySample) => ({
    key: item.ts,
    h:
      item.rtt_avg_ms === null
        ? 3
        : 4 + Math.round((item.rtt_avg_ms / max) * 12),
    tone: item.loss_pct >= 100 ? "is-bad" : item.loss_pct > 0 ? "is-warn" : "",
    title: `${format_time(item.ts)} · ${format_loss(item.loss_pct)} · ${format_ms(item.rtt_avg_ms)}`,
  }));
}

/* ---- 24 小时质量（N39b）：后端按 5 分钟一桶算好 series / segments / coverage，
 * 前端只画与排版，不自己聚合、不给空档补 0 点。 ---- */
const history = ref<WanQualityHistory | null>(null);
const historyLoading = ref(false);
const historyError = ref("");
const WINDOW_SECS = 86400;

const series = computed(() => history.value?.series ?? []);
const thresholds = computed(
  () => history.value?.thresholds ?? { rtt_ms: 20, loss_pct: 1, jitter_ms: 3 },
);
const coveragePct = computed(() => {
  const cov = history.value?.coverage;
  if (!cov || !cov.expected_buckets) return 0;
  return Math.round((cov.covered_buckets / cov.expected_buckets) * 100);
});
const coveragePartial = computed(() => coveragePct.value < 90);

async function load_history(silent = false) {
  const target = historyTarget.value;
  if (!target) {
    history.value = null;
    return;
  }
  if (!silent) historyLoading.value = true;
  historyError.value = "";
  try {
    history.value = await get_wan_quality_history(target.id, WINDOW_SECS);
  } catch (err: any) {
    if (!silent)
      historyError.value = error_text(err) || t("wan_quality.load_failed");
  } finally {
    if (!silent) historyLoading.value = false;
  }
}

watch(historyId, () => void load_history());

/* ---- D 段记录：告警事件（异常与恢复） ---- */
async function load_records(silent = false) {
  if (!silent) recordsLoading.value = true;
  recordsError.value = "";
  try {
    const data = await list_alerts({ limit: 12 });
    records.value = data.events ?? [];
  } catch (err: any) {
    /* 取不到事件要把话说在段里：静默成空态会让「没有异常」和「读不到」变成同一句话。 */
    recordsError.value = error_text(err) || t("wan_quality.records_error");
  } finally {
    if (!silent) recordsLoading.value = false;
  }
}

/* 色点三档取告警语义：恢复=绿、critical=红、warning=琥珀、其余（info / 已静音）灰。
 * 恢复优先于级别——同一条「主备出口同时不可用」恢复之后不再是红的。 */
function record_dot(event: AlertEvent): string {
  if (event.resolved) return "is-ok";
  if (event.severity === "critical") return "is-bad";
  if (event.severity === "warning") return "is-warn";
  return "";
}

const RECORD_SOURCE: Record<string, string> = {
  failover: "src_failover",
  disk: "src_disk",
  cert: "src_cert",
  power: "src_power",
  observability: "src_observability",
  system: "src_system",
  test: "src_test",
};

function record_source(event: AlertEvent): string {
  const key = RECORD_SOURCE[event.source];
  return key ? t(`wan_quality.${key}`) : event.source;
}

/* 次行只写「时间 · 细节」：细节来自告警后端拼好的 detail，前端不再加解读。
 * 累计次数只在 >1 时出现——每条都写「累计 1 次」是给读者加噪声。 */
function record_sub(event: AlertEvent): string {
  const parts = [format_time(event.last_at)];
  if (event.detail) parts.push(event.detail);
  if (event.count > 1)
    parts.push(t("wan_quality.records_count", { n: event.count }));
  return parts.join(" · ");
}

/* 绘图区高度 200 与稿 #f-t5 一致；丢包没有 ms 量纲，贴底用 0–阈值 的满量程单独缩放，
 * 图注写明这一点，避免把「丢包线贴着 0」读成「延迟 0」。 */
const PLOT_H = 200;
const PLOT_W = 1000;
const LOSS_BAND = 26;

const chartYMax = computed(() => {
  const worst = history.value?.summary.rtt_max_ms ?? 0;
  const base = Math.max(worst, thresholds.value.rtt_ms * 1.2, 24);
  return Math.ceil(base / 8) * 8;
});

const chart = computed(() => {
  const hist = history.value;
  const list = series.value;
  if (!hist || !list.length) return null;
  const bucket = hist.bucket_secs || 300;
  const end = list[list.length - 1].start + bucket;
  const start = end - hist.window_secs;
  const xOf = (ts: number) =>
    Math.max(0, Math.min(PLOT_W, ((ts - start) / hist.window_secs) * PLOT_W));
  const yMs = (value: number) =>
    PLOT_H - (Math.min(value, chartYMax.value) / chartYMax.value) * PLOT_H;
  const yLoss = (value: number) =>
    PLOT_H -
    2 -
    Math.min(value / Math.max(thresholds.value.loss_pct, 0.01), 1) * LOSS_BAND;
  /* 空档：连续两桶内算连续，超过就断开重新起笔——不给缺数据的时间段连一条假线。 */
  const gap = bucket * 2;
  const paths: { tone: string; d: string }[] = [];
  const build = (
    tone: string,
    pick: (row: (typeof list)[number]) => number | null,
    yMap: (value: number) => number,
  ) => {
    let d = "";
    let prev: number | null = null;
    for (const row of list) {
      const value = pick(row);
      if (value === null || value === undefined) {
        prev = null;
        continue;
      }
      d += `${prev !== null && row.start - prev <= gap ? " L" : " M"}${xOf(row.start).toFixed(1)},${yMap(value).toFixed(1)}`;
      prev = row.start;
    }
    if (d.trim()) paths.push({ tone, d: d.trim() });
  };
  build("rtt", (row) => row.rtt_avg_ms, yMs);
  build("jitter", (row) => row.jitter_avg_ms, yMs);
  build("loss", (row) => row.loss_pct, yLoss);

  const yTicks = [
    chartYMax.value,
    (chartYMax.value * 2) / 3,
    chartYMax.value / 3,
    0,
  ].map((value) => ({ value, y: yMs(value) }));
  const step = hist.window_secs / 8;
  const xTicks = Array.from({ length: 8 }, (_, index) => {
    const ts = start + step * index;
    return { ts, x: xOf(ts), label: clock_label(ts) };
  });
  xTicks.push({ ts: end, x: PLOT_W, label: t("wan_quality.now") });
  const worst =
    hist.summary.worst_at !== null && hist.summary.rtt_max_ms !== null
      ? {
          x: xOf(hist.summary.worst_at),
          y: yMs(hist.summary.rtt_max_ms),
          label: `${clock_label(hist.summary.worst_at)} · ${hist.summary.rtt_max_ms.toFixed(1)} ms`,
        }
      : null;
  return { paths, yTicks, xTicks, worst, thrY: yMs(thresholds.value.rtt_ms) };
});

function clock_label(sec: number): string {
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  return new Intl.DateTimeFormat(lang, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(sec * 1000));
}

/* 24h 窗口会跨天，同一钟点会出现两次（昨天 12:00–16:00 与今天 12:00–16:00），
 * 不是今天的段前面带日期，避免同一张表里两行看起来一模一样。 */
function seg_time(segment: WanQualitySegmentView): string {
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  const startDate = new Date(segment.start * 1000);
  const endDate = new Date((segment.end - 1) * 1000);
  const today = new Date();
  const sameDay =
    startDate.getFullYear() === today.getFullYear() &&
    startDate.getMonth() === today.getMonth() &&
    startDate.getDate() === today.getDate();
  const hm = (date: Date) =>
    new Intl.DateTimeFormat(lang, {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(date);
  const prefix = sameDay
    ? ""
    : `${String(startDate.getMonth() + 1).padStart(2, "0")}-${String(
        startDate.getDate(),
      ).padStart(2, "0")} `;
  return `${prefix}${hm(startDate)}–${hm(endDate)}`;
}

/* 分段统计只列有样本的段；最差那段排最前（按段内 rtt_max 降序，无延迟的段垫底）。 */
const segment_rows = computed(() => {
  const hist = history.value;
  if (!hist) return [];
  const avg = hist.summary.rtt_avg_ms;
  return hist.segments
    .filter((segment) => segment.samples > 0)
    .map((segment) => ({
      key: `${segment.start}`,
      time: seg_time(segment),
      complete: segment.complete,
      avg: segment.rtt_avg_ms,
      worst: segment.rtt_max_ms,
      jitter: segment.jitter_avg_ms,
      loss: segment.loss_pct,
      over: segment.over,
      worst_at: segment.worst_at,
      delta:
        segment.rtt_avg_ms !== null && avg !== null
          ? segment.rtt_avg_ms - avg
          : null,
    }))
    .sort((left, right) => {
      const lw = left.worst ?? -1;
      const rw = right.worst ?? -1;
      return rw - lw;
    });
});

const best_segment_key = computed(() => {
  const rows = segment_rows.value.filter((row) => row.avg !== null);
  if (rows.length < 2) return "";
  return [...rows].sort((left, right) => (left.avg ?? 0) - (right.avg ?? 0))[0]
    .key;
});

function num(value: number | null | undefined, digits = 1): string {
  return value === null || value === undefined ? "—" : value.toFixed(digits);
}

function signed(value: number | null): string {
  if (value === null) return "—";
  const sign = value >= 0 ? "+" : "−";
  return `${sign}${Math.abs(value).toFixed(1)}`;
}
</script>

<template>
  <div class="pg-page wq-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wan_quality.title") }}</h1>
        <div class="pg-lede">{{ t("wan_quality.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading || probing" @click="load()">
          {{ t("wan_quality.refresh") }}
        </n-button>
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">{{
            changed_count
              ? t("wan_quality.dirty_n", { n: changed_count })
              : t("wan_quality.saved_none")
          }}</span>
          <n-button
            quaternary
            :disabled="saving || changed_count === 0"
            @click="discard"
          >
            {{ t("wan_quality.discard") }}
          </n-button>
          <n-button
            type="primary"
            :loading="saving"
            :disabled="changed_count === 0"
            @click="save"
          >
            {{ saving ? t("wan_quality.saving") : t("wan_quality.save") }}
          </n-button>
        </div>
      </div>
    </div>

    <ConceptAnchor
      :what="t('wan_quality.anchor_what')"
      :layer="t('wan_quality.anchor_layer')"
      :impact="t('wan_quality.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="loadError" type="error" class="wq-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="load()">
        {{ t("common.retry") }}
      </button>
    </n-alert>
    <n-alert v-if="!snapshot.probe_available" type="warning" class="wq-alert">
      {{ t("wan_quality.ping_off") }}
    </n-alert>

    <!-- A 现场读数：四项，取不到写「—」不写 0 -->
    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3 12h4l3-7 4 14 3-7h4" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.enabled") }}</span>
        </div>
        <div class="v wq-ell">
          {{ snapshot.enabled ? t("wan_quality.on") : t("wan_quality.off") }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.interval") }}</span>
        </div>
        <div class="v">{{ snapshot.interval_secs }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="3" />
              <circle cx="12" cy="12" r="7" />
              <circle cx="12" cy="12" r="11" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.targets") }}</span>
        </div>
        <div class="v wq-ell">
          {{ enabledTargets.length }} / {{ targets.length }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4v6" />
              <path d="M6 10h12" />
              <path d="M5 14h14v6H5z" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.updated") }}</span>
        </div>
        <div class="v wq-ell">
          {{
            snapshot.updated_at
              ? format_time(snapshot.updated_at)
              : t("wan_quality.never")
          }}
        </div>
      </div>
    </div>

    <!-- A2 目标现状：一行一个目标；点一行把它带到下面的最近记录 -->
    <section class="pg-sec pg-sec--panel wq-now">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_now") }}
        <span class="pg-note">{{ t("wan_quality.now_note") }}</span>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="now_cols"
          :rows="targets"
          density="line"
          :selected="historyId"
          :loading="loading"
          :row-key="(row: any) => row.id"
          :empty-title="t('wan_quality.no_targets')"
          :empty-hint="t('wan_quality.no_targets_hint')"
          :empty-label="t('wan_quality.add_target')"
          empty-clickable
          @empty-action="add_target"
          @select="pick_target"
        >
          <template #cell-name="{ row }">
            <span class="wq-name">{{ row.label }}</span>
          </template>
          <template #cell-host="{ row }">
            <span class="wq-mono">{{ row.host }}</span>
          </template>
          <template #cell-iface="{ row }">
            <span class="wq-dim">{{ iface_text(row) }}</span>
          </template>
          <template #cell-status="{ row }">
            <span class="list-st" :class="status_class(row)">
              {{ status_label(row) }}
            </span>
          </template>
          <template #cell-rtt="{ row }">
            {{ format_ms(row.latest?.rtt_avg_ms) }}
          </template>
          <template #cell-loss="{ row }">
            {{ format_loss(row.latest?.loss_pct) }}
          </template>
          <template #cell-jitter="{ row }">
            {{ format_ms(row.latest?.jitter_ms) }}
          </template>
          <template #cell-spark="{ row }">
            <div class="wq-spark" :title="t('wan_quality.trend_hint')">
              <span
                v-for="bar in spark(row)"
                :key="bar.key"
                class="wq-spark__b"
                :class="bar.tone"
                :style="{ height: `${bar.h}px` }"
                :title="bar.title"
              />
              <span v-if="!row.samples.length" class="wq-spark__none">—</span>
            </div>
          </template>
          <template #cell-seen="{ row }">
            <span class="wq-dim">{{ format_time(row.latest?.ts) }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- 24 小时质量（N39b）：概览 5 读数 → 三线图 → 分段统计；读数、分段、覆盖率全来自 history 接口 -->
    <section class="pg-sec pg-sec--panel wq-24">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_24h") }}
        <span class="pg-note">
          {{
            t("wan_quality.th_note", {
              rtt: thresholds.rtt_ms,
              loss: thresholds.loss_pct,
              jitter: thresholds.jitter_ms,
            })
          }}
        </span>
        <div class="pg-sec__act">
          <span v-if="historyTarget" class="list-chip">{{
            historyTarget.label
          }}</span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="wq-kv">
          <div class="wq-kv__i">
            <span class="wq-kv__k">{{ t("wan_quality.k_avg") }}</span>
            <span class="wq-kv__v"
              >{{ num(history?.summary.rtt_avg_ms)
              }}<span class="wq-kv__u">ms</span></span
            >
          </div>
          <div class="wq-kv__i">
            <span class="wq-kv__k">{{ t("wan_quality.k_worst") }}</span>
            <span class="wq-kv__v"
              >{{ num(history?.summary.rtt_max_ms)
              }}<span class="wq-kv__u">ms</span></span
            >
          </div>
          <div class="wq-kv__i">
            <span class="wq-kv__k">{{ t("wan_quality.k_jitter") }}</span>
            <span class="wq-kv__v"
              >{{ num(history?.summary.jitter_avg_ms)
              }}<span class="wq-kv__u">ms</span></span
            >
          </div>
          <div class="wq-kv__i">
            <span class="wq-kv__k">{{ t("wan_quality.k_loss") }}</span>
            <span class="wq-kv__v"
              >{{ num(history?.summary.loss_pct)
              }}<span class="wq-kv__u">%</span></span
            >
          </div>
          <div class="wq-kv__i">
            <span class="wq-kv__k">{{ t("wan_quality.k_over") }}</span>
            <span class="wq-kv__v"
              >{{ history?.summary.over ?? "—"
              }}<span class="wq-kv__u">{{
                t("wan_quality.unit_times")
              }}</span></span
            >
          </div>
          <div class="wq-legend">
            <span class="wq-legend__i is-rtt">{{
              t("wan_quality.legend_rtt")
            }}</span>
            <span class="wq-legend__i is-jitter">{{
              t("wan_quality.legend_jitter")
            }}</span>
            <span class="wq-legend__i is-loss">{{
              t("wan_quality.legend_loss")
            }}</span>
          </div>
        </div>

        <div v-if="historyError" class="wq-msg">
          <span>{{ historyError }}</span>
          <button type="button" class="list-act" @click="load_history()">
            {{ t("common.retry") }}
          </button>
        </div>
        <div v-else-if="!chart" class="wq-chart__empty">
          <span class="wq-chart__empty-t">
            {{
              historyLoading
                ? t("wan_quality.chart_loading")
                : t("wan_quality.chart_empty")
            }}
          </span>
          <span v-if="!historyLoading" class="wq-dim">{{
            t("wan_quality.chart_empty_hint")
          }}</span>
          <button
            v-if="!historyLoading"
            type="button"
            class="list-act"
            @click="add_target"
          >
            {{ t("wan_quality.add_target") }}
          </button>
        </div>
        <template v-else>
          <div class="wq-chart">
            <div class="wq-chart__y">
              <span
                v-for="tick in chart.yTicks"
                :key="tick.value"
                :style="{ top: `${(tick.y / PLOT_H) * 100}%` }"
                >{{ tick.value.toFixed(0) }}</span
              >
            </div>
            <svg
              class="wq-chart__svg"
              :viewBox="`0 0 ${PLOT_W} ${PLOT_H}`"
              preserveAspectRatio="none"
              role="img"
              :aria-label="t('wan_quality.chart_title')"
            >
              <line
                v-for="tick in chart.yTicks"
                :key="`g${tick.value}`"
                x1="0"
                :y1="tick.y"
                :x2="PLOT_W"
                :y2="tick.y"
                class="wq-chart__grid"
              />
              <line
                v-for="tick in chart.xTicks"
                :key="`v${tick.ts}`"
                :x1="tick.x"
                y1="0"
                :x2="tick.x"
                :y2="PLOT_H"
                class="wq-chart__vgrid"
              />
              <line
                x1="0"
                :y1="chart.thrY"
                :x2="PLOT_W"
                :y2="chart.thrY"
                class="wq-chart__thr"
              />
              <path
                v-for="path in chart.paths"
                :key="path.tone"
                :class="`wq-chart__line is-${path.tone}`"
                :d="path.d"
                fill="none"
              />
              <circle
                v-if="chart.worst"
                :cx="chart.worst.x"
                :cy="chart.worst.y"
                r="3.5"
                class="wq-chart__dot"
              />
            </svg>
          </div>
          <div class="wq-chart__x">
            <span
              v-for="tick in chart.xTicks"
              :key="`x${tick.ts}`"
              :style="{ left: `${(tick.x / PLOT_W) * 100}%` }"
              >{{ tick.label }}</span
            >
          </div>
          <div class="wq-chart__note">
            <span class="pg-note">{{
              t("wan_quality.chart_note", {
                loss: thresholds.loss_pct,
              })
            }}</span>
            <span v-if="chart.worst" class="wq-chart__worst">
              {{ t("wan_quality.worst_tag") }} · {{ chart.worst.label }}
            </span>
          </div>
        </template>

        <div v-if="history" class="wq-cov">
          <span class="list-chip" :data-tone="coveragePartial ? 'warn' : ''">
            {{
              t("wan_quality.cov_note", {
                covered: history.coverage.covered_buckets,
                expected: history.coverage.expected_buckets,
                pct: coveragePct,
                n: history.coverage.samples,
              })
            }}
          </span>
          <span v-if="coveragePartial" class="wq-dim">{{
            t("wan_quality.cov_partial")
          }}</span>
        </div>

        <div class="wq-seg">
          <div class="wq-seg__h">
            <span class="wq-seg__t">{{ t("wan_quality.seg_title") }}</span>
            <span class="pg-note">{{ t("wan_quality.seg_note") }}</span>
          </div>
          <div class="wq-seg__row is-head">
            <span class="wq-seg__c is-time">{{
              t("wan_quality.seg_time")
            }}</span>
            <span class="wq-seg__c is-num">{{ t("wan_quality.seg_avg") }}</span>
            <span class="wq-seg__c is-num">{{
              t("wan_quality.seg_worst")
            }}</span>
            <span class="wq-seg__c is-narrow">{{
              t("wan_quality.seg_jitter")
            }}</span>
            <span class="wq-seg__c is-narrow">{{
              t("wan_quality.seg_loss")
            }}</span>
            <span class="wq-seg__c is-over">{{
              t("wan_quality.seg_over")
            }}</span>
            <span class="wq-seg__c is-delta">{{
              t("wan_quality.seg_delta")
            }}</span>
          </div>
          <div
            v-for="(row, index) in segment_rows"
            :key="row.key"
            class="wq-seg__row"
            :data-worst="String(index === 0)"
          >
            <span class="wq-seg__c is-time">
              {{ row.time }}
              <span v-if="!row.complete" class="wq-seg__badge">{{
                t("wan_quality.seg_partial")
              }}</span>
            </span>
            <span class="wq-seg__c is-num">{{ num(row.avg) }}</span>
            <span class="wq-seg__c is-num is-strong">{{ num(row.worst) }}</span>
            <span class="wq-seg__c is-narrow">{{ num(row.jitter) }}</span>
            <span class="wq-seg__c is-narrow">{{ num(row.loss) }}%</span>
            <span class="wq-seg__c is-over" :data-over="String(row.over > 0)">{{
              row.over
            }}</span>
            <span class="wq-seg__c is-delta">
              <span
                class="wq-seg__d"
                :data-sign="row.delta === null ? '' : row.delta > 0 ? '+' : '−'"
                >{{ signed(row.delta) }}ms</span
              >
              <span
                v-if="index === 0 && row.worst_at !== null"
                class="wq-seg__d2"
              >
                {{ t("wan_quality.worst_tag") }}
                {{ clock_label(row.worst_at) }} · {{ num(row.worst) }}ms
              </span>
              <span
                v-else-if="row.key === best_segment_key"
                class="wq-seg__d2 is-best"
                >{{ t("wan_quality.seg_best") }}</span
              >
              <span v-else class="wq-seg__d2" />
            </span>
          </div>
          <div v-if="!segment_rows.length" class="wq-seg__empty">
            <span>{{ t("wan_quality.seg_empty") }}</span>
            <button type="button" class="list-act" @click="load_history()">
              {{ t("common.refresh") }}
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- B 配置卡：一组参数改完才生效，保存线在页头 -->
    <section class="pg-sec pg-sec--panel wq-cfg">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_cfg") }}
        <span class="pg-note">{{ t("wan_quality.cfg_note") }}</span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("wan_quality.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("wan_quality.enabled") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.enabled" />
            </div>
            <span class="form-hint">{{ t("wan_quality.enabled_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wan_quality.interval") }}</span>
            <div class="form-ctl">
              <n-input-number
                v-model:value="draft.interval_secs"
                :min="5"
                :max="300"
                :show-button="false"
              />
            </div>
            <span class="form-hint">{{ t("wan_quality.interval_hint") }}</span>
          </div>
        </div>

        <div class="form-group">
          {{ t("wan_quality.targets") }}
          <span class="form-group__act">
            <button
              type="button"
              class="list-act"
              :disabled="draft.targets.length >= 8"
              @click="add_target"
            >
              {{ t("wan_quality.add_target") }}
            </button>
          </span>
        </div>

        <ListTable
          class="wq-tgt"
          :cols="edit_cols"
          :rows="draft.targets"
          density="line"
          :row-key="(row: any, i: number) => row.id || `new-${i}`"
          :empty-title="t('wan_quality.no_targets')"
          :empty-hint="t('wan_quality.targets_hint')"
          :empty-label="t('wan_quality.add_target')"
          empty-clickable
          @empty-action="add_target"
        >
          <template #cell-name="{ row }">
            <n-input
              v-model:value="row.label"
              :placeholder="t('wan_quality.target_name')"
              maxlength="32"
            />
          </template>
          <template #cell-host="{ row }">
            <n-input
              v-model:value="row.host"
              :placeholder="t('wan_quality.target_host')"
              maxlength="253"
            />
          </template>
          <template #cell-iface="{ row }">
            <n-input
              v-model:value="row.iface"
              :placeholder="t('wan_quality.target_iface_ph')"
            />
          </template>
          <template #cell-on="{ row }">
            <n-switch v-model:value="row.enabled" />
          </template>
          <template #cell-act="{ row, index }">
            <button
              type="button"
              class="list-act is-danger"
              @click="remove_target(index)"
            >
              {{ t("wan_quality.remove") }}
            </button>
          </template>
        </ListTable>
        <div v-if="formError" class="wq-msg">{{ formError }}</div>
      </div>
    </section>

    <!-- C 动作区：一处出口 + 写明代价 -->
    <section class="pg-sec pg-sec--panel wq-actsec">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_probe") }}
        <div class="pg-sec__act">
          <button
            type="button"
            class="list-act"
            :disabled="!canProbe || probing"
            @click="probe"
          >
            {{ probing ? t("wan_quality.probing") : t("wan_quality.probe") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="wq-act">
          <span class="wq-act__t">
            {{
              canProbe
                ? t("wan_quality.probe_note", {
                    n: enabledTargets.length,
                    secs: probe_secs,
                  })
                : t("wan_quality.probe_none")
            }}
          </span>
          <span v-if="historyTarget" class="wq-dim wq-act__r">{{
            t("wan_quality.samples_n", { n: historyTarget.samples.length })
          }}</span>
        </div>
        <div v-if="historyTarget?.last_error" class="wq-msg">
          {{ t("wan_quality.error") }} · {{ historyTarget.last_error }}
        </div>
      </div>
    </section>

    <!-- D 最近记录（N42）：事件流，只记异常与恢复；稿 12 条、时间在左 -->
    <section class="pg-sec pg-sec--panel wq-rec">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_records") }}
        <span class="pg-note">{{ t("wan_quality.records_note") }}</span>
        <div class="pg-sec__act">
          <router-link class="list-act is-muted" to="/alerts">
            {{ t("wan_quality.records_all") }} →
          </router-link>
        </div>
      </div>
      <div class="pg-sec__body">
        <div v-if="recordsError" class="wq-msg">
          <span>{{ t("wan_quality.records_error") }} · {{ recordsError }}</span>
          <button type="button" class="list-act" @click="load_records()">
            {{ t("common.retry") }}
          </button>
        </div>
        <div v-else-if="!recordRows.length" class="wq-rec-empty">
          <div class="t">
            {{
              recordsLoading
                ? t("wan_quality.chart_loading")
                : t("wan_quality.records_empty")
            }}
          </div>
          <div v-if="!recordsLoading" class="h">
            {{ t("wan_quality.records_empty_hint") }}
          </div>
          <router-link v-if="!recordsLoading" class="list-act" to="/alerts">
            {{ t("wan_quality.records_empty_action") }}
          </router-link>
        </div>
        <div v-else class="wq-rec-list">
          <div v-for="ev in recordRows" :key="ev.id" class="wq-rec-row">
            <span class="wq-rec-dot" :class="record_dot(ev)" />
            <span class="wq-rec-tx">
              <span class="wq-rec-t">{{ ev.title }}</span>
              <span class="wq-rec-s" :title="record_sub(ev)">{{
                record_sub(ev)
              }}</span>
            </span>
            <span class="wq-rec-r">
              <span v-if="ev.resolved" class="wq-rec-ok">{{
                t("wan_quality.records_resolved")
              }}</span>
              <span class="wq-rec-src">{{ record_source(ev) }}</span>
            </span>
          </div>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.wq-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}

.wq-page > * {
  flex: 0 0 auto;
}

.wq-alert {
  margin: 0;
}

/* 段体 flush：段体内的行表不再自带边框圆角（砖套砖），框由段体自己给。 */
.wq-page :deep(.list-table) {
  border: 0;
  border-radius: 0;
  background: transparent;
}

.wq-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
}

.wq-mono {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
}

.wq-dim {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
}

.wq-ell {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 行内迷你柱：只有高度与颜色两件事，不给坐标轴（它不是图表，是一行的趋势缩略）。 */
.wq-spark {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 18px;
}

.wq-spark__b {
  flex: 1 1 0;
  min-width: 2px;
  border-radius: 1px;
  background: var(--v0-ok, #15803d);
}

.wq-spark__b.is-warn {
  background: var(--v0-warn, #b45309);
}

.wq-spark__b.is-bad {
  background: var(--v0-bad, #b91c1c);
}

.wq-spark__none {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}

/* 目标编辑行：56 高的行里放 40 高输入框，与字段行控件同档。 */
.wq-tgt :deep(.n-input) {
  height: 40px;
  box-sizing: border-box;
}

.wq-tgt :deep(.n-input .n-input__input-el) {
  font-size: 12.5px;
}

.wq-tgt :deep(.list-row) {
  cursor: default;
}

.wq-act {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 28px;
}

.wq-act__t {
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--v0-mut, #6a7480);
}

.wq-act__r {
  margin-left: auto;
}

.wq-msg {
  margin-top: 8px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--v0-bad, #b91c1c);
}

/* 记录段（N42）：一行一条事件 = 色点 + 标题/次行 + 右缘（恢复徽标 + 来源）。
 * 不做行表：事件没有列可比，套 7 列轨道只会把标题挤成半行；
 * 行高按内容（标题 13 + 次行 11.5），12 条约 560，与稿的 3 行砖同量级。 */
.wq-rec-list {
  display: flex;
  flex-direction: column;
}

.wq-rec-row {
  display: grid;
  grid-template-columns: 8px minmax(0, 1fr) auto;
  align-items: start;
  column-gap: 10px;
  padding: 9px 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}

.wq-rec-row:last-child {
  border-bottom: 0;
}

.wq-rec-dot {
  width: 7px;
  height: 7px;
  margin-top: 6px;
  border-radius: 50%;
  background: var(--v0-idle, #b9c2ce);
}

.wq-rec-dot.is-ok {
  background: var(--v0-ok, #15803d);
}

.wq-rec-dot.is-warn {
  background: var(--v0-warn, #b45309);
}

.wq-rec-dot.is-bad {
  background: var(--v0-bad, #b91c1c);
}

.wq-rec-tx {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 3px;
}

.wq-rec-t {
  font-size: 13px;
  font-weight: 650;
  line-height: 1.3;
  color: var(--v0-txt, #161b23);
  /* 告警标题来自后端（含证书 id 等长串）：一行装不下就截，全文进 title。 */
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wq-rec-s {
  font-size: 11.5px;
  line-height: 1.4;
  color: var(--v0-mut, #6a7480);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wq-rec-r {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-top: 2px;
  font-size: 11.5px;
  line-height: 1.4;
  white-space: nowrap;
}

.wq-rec-ok {
  color: var(--v0-ok, #15803d);
}

.wq-rec-src {
  color: var(--v0-faint, #98a1ad);
}

.wq-rec-empty {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 18px 0;
}

.wq-rec-empty .t {
  font-size: 13px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}

.wq-rec-empty .h {
  font-size: 11.5px;
  line-height: 1.6;
  color: var(--v0-mut, #6a7480);
}

/* 24 小时段（N39b）：读数 → 三线图 → 分段统计，三段共用一张卡，内部用分隔线分组。
 * 丢包没有 ms 量纲，线贴底另按 0–阈值满量程缩放，图注明写，不靠读者猜。 */
.wq-kv {
  display: flex;
  flex-wrap: wrap;
  gap: 20px;
  align-items: flex-end;
  padding: 14px 16px 6px;
}

.wq-kv__i {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 92px;
}

.wq-kv__k {
  font-size: var(--v0-fs-aux, 12px);
  color: var(--v0-mut, #6a7480);
}

.wq-kv__v {
  font-size: 24px;
  font-weight: 600;
  line-height: 1.15;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
}

.wq-kv__u {
  margin-left: 3px;
  font-size: 12px;
  font-weight: 400;
  color: var(--v0-mut, #6a7480);
}

.wq-legend {
  margin-left: auto;
  display: flex;
  gap: 14px;
  align-items: center;
}

.wq-legend__i {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--v0-mut, #6a7480);
}

.wq-legend__i::before {
  content: "";
  width: 14px;
  height: 2px;
  border-radius: 1px;
}

.wq-legend__i.is-rtt::before {
  background: #2563eb;
}

.wq-legend__i.is-jitter::before {
  background: #e8a33d;
}

.wq-legend__i.is-loss::before {
  background: #b91c1c;
}

.wq-chart {
  position: relative;
  padding: 6px 16px 0 44px;
}

.wq-chart__y {
  position: absolute;
  left: 6px;
  top: 6px;
  width: 34px;
  height: 200px;
}

.wq-chart__y span {
  position: absolute;
  right: 0;
  transform: translateY(-50%);
  font-size: 10px;
  color: var(--v0-faint, #98a1ad);
  font-variant-numeric: tabular-nums;
}

.wq-chart__svg {
  display: block;
  width: 100%;
  height: 200px;
}

.wq-chart__grid {
  stroke: var(--v0-line, #e6ebf2);
  stroke-width: 1;
}

.wq-chart__vgrid {
  stroke: var(--v0-line2, #edf1f7);
  stroke-width: 1;
}

.wq-chart__line.is-rtt {
  stroke: #2563eb;
  stroke-width: 2.5;
}

.wq-chart__line.is-jitter {
  stroke: #e8a33d;
  stroke-width: 2;
}

.wq-chart__line.is-loss {
  stroke: #b91c1c;
  stroke-width: 2;
}

.wq-chart__dot {
  fill: var(--v0-panel, #ffffff);
  stroke: #2563eb;
  stroke-width: 2;
}

.wq-chart__thr {
  stroke: #b45309;
  stroke-width: 1;
  stroke-dasharray: 5 5;
}

.wq-chart__x {
  position: relative;
  height: 22px;
  margin: 0 16px 0 44px;
  border-top: 1px solid var(--v0-line2, #edf1f7);
}

.wq-chart__x span {
  position: absolute;
  top: 6px;
  transform: translateX(-50%);
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wq-chart__x span:first-child {
  transform: none;
}

.wq-chart__x span:last-child {
  transform: translateX(-100%);
}

.wq-chart__note {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 6px 16px 0 44px;
}

.wq-chart__worst {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--v0-mut, #6a7480);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wq-chart__empty {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 26px 16px 22px 44px;
}

.wq-chart__empty-t {
  font-size: 13px;
  color: var(--v0-txt, #161b23);
}

.wq-cov {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  padding: 10px 16px 0;
}

.wq-cov .wq-dim {
  font-size: 12px;
}

.wq-seg {
  margin-top: 14px;
  border-top: 1px solid var(--v0-line, #e6ebf2);
}

.wq-seg__h {
  display: flex;
  align-items: baseline;
  gap: 10px;
  padding: 12px 16px 8px;
}

.wq-seg__t {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
}

.wq-seg__row {
  display: grid;
  grid-template-columns: 190px 130px 130px 110px 110px 120px minmax(0, 1fr);
  align-items: center;
  min-height: 44px;
  padding: 0 16px;
  border-bottom: 1px solid var(--v0-line2, #edf1f7);
  font-size: 12.5px;
  color: var(--v0-txt, #161b23);
}

.wq-seg__row.is-head {
  min-height: 34px;
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
}

.wq-seg__row[data-worst="true"] {
  background: #f7f9fc;
  box-shadow: inset 3px 0 0 #b45309;
}

.wq-seg__c {
  min-width: 0;
}

.wq-seg__c.is-time {
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.wq-seg__c.is-num,
.wq-seg__c.is-narrow,
.wq-seg__c.is-over {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.wq-seg__c.is-strong {
  font-weight: 600;
}

.wq-seg__c.is-over[data-over="true"] {
  color: #b45309;
}

.wq-seg__badge {
  margin-left: 6px;
  padding: 0 4px;
  border: 1px solid var(--v0-line, #e6ebf2);
  border-radius: 6px;
  font-size: 11px;
  color: var(--v0-mut, #6a7480);
}

.wq-seg__c.is-delta {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding-left: 8px;
}

.wq-seg__c.is-delta > .wq-seg__d[data-sign="+"] {
  color: #b45309;
}

.wq-seg__c.is-delta > .wq-seg__d[data-sign="−"] {
  color: var(--v0-ok, #15803d);
}

.wq-seg__d2 {
  min-height: 14px;
  font-size: 11.5px;
  color: var(--v0-mut, #6a7480);
}

.wq-seg__d2.is-best {
  color: var(--v0-ok, #15803d);
}

.wq-seg__empty {
  padding: 16px;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
}

@media (max-width: 1500px) {
  .wq-seg__row {
    grid-template-columns: 152px 92px 92px 84px 84px 84px minmax(0, 1fr);
    font-size: 12px;
  }
}
</style>
