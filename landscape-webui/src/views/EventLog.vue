<script setup lang="ts">
/**
 * `/alerts` — 事件日志（T7 时序页，帧 `docs/design/v0/screens.html` f-t7 L1325–L1522）。
 *
 * 帧骨架（逐件可回读）：
 *   L1358 单级 crumb「事件日志」　L1359 mini「昨夜 12 条 · 最严重 2 条」
 *   L1361–1364 四枚 chip（全部 / 严重 / 警告 / 信息，各带条数）+「导出」
 *   L1367 时间砖 300：三行（严重 / 警告 / 信息）× 24 小时散点，2 小时一格，
 *        蓝带 = 当前查看的小时，bh 右「03 点最密 · 4 条」，底部图例 + 蓝带说明
 *   L1403 明细砖：52 头条（「03:00–04:00 中的 4 条」+ 两枚对象 chip）+ 当小时行
 *        + 40 分段头「今天其余 8 条 · 新→旧」+ 其余行 + 44 底注
 *   行：74 时间 / dot / 130 对象 / flex 描述 / 78 备注 / 38 高出口按钮
 *
 * 与帧不同的三处（都写进 `LANDING §6.39`）：
 *   1) 顶条多一枚「告警设置」——帧里没有，但 webhook / 扫描阈值 / 维护窗口三块后端能力
 *      （原 `/alerts` 页）必须留入口，否则就是功能倒退；入口落到 `/alerts/settings`。
 *   2) 两枚对象 chip 从「只看 WAN1 / 只看应用」改为「只看链路 / 只看系统」：本系统事件源
 *      只有 failover 与 system/disk/cert/power/observability，按 WAN 与应用筛不出任何行。
 *   3) 落点时间取 `first_at`（告警是「同一去重键合并、count 累加」的聚合体，没有单次事件流）；
 *      行内「共 N 次」「已恢复」都由 `count` / `resolved` 派生，不编造单次时间。
 */
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  NButton,
  NDrawer,
  NDrawerContent,
  NDropdown,
  NSpin,
  useMessage,
} from "naive-ui";
import {
  ack_alert,
  list_alerts,
  silence_alert,
  type AlertEvent,
  type AlertSeverity,
} from "@/api/systemAlerts";

const { t } = useI18n();
const router = useRouter();
const message = useMessage();

const events = ref<AlertEvent[]>([]);
const loading = ref(true);
const loadError = ref("");

/** 三档严重度的行序：0 = 严重（帧 L1372 顶行）、1 = 警告、2 = 信息 */
const ROWS: AlertSeverity[] = ["critical", "warning", "info"];
const ROW_TOP: Record<AlertSeverity, string> = {
  critical: "16%",
  warning: "50%",
  info: "84%",
};

const now = ref(Date.now());
const today_start = computed(() => {
  const d = new Date(now.value);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
});

/** 只有今天的事件落在 24 小时轴上；更早的在底注里给数 */
const today_events = computed(() =>
  events.value.filter((e) => e.first_at * 1000 >= today_start.value),
);

const sevFilter = ref<"all" | AlertSeverity>("all");
const objFilter = ref<"" | "link" | "sys">("");

const counts = computed(() => {
  const c = {
    all: today_events.value.length,
    critical: 0,
    warning: 0,
    info: 0,
  };
  for (const e of today_events.value) c[e.severity] += 1;
  return c;
});

const severest = computed(() =>
  counts.value.critical > 0 ? counts.value.critical : counts.value.warning,
);

function hourOf(ts_secs: number): number {
  return new Date(ts_secs * 1000).getHours();
}

/** 每小时条数：蓝带位置与「N 点最密」都从这里来 */
const hourly = computed(() => {
  const h = new Array(24).fill(0) as number[];
  for (const e of today_events.value) h[hourOf(e.first_at)] += 1;
  return h;
});

const dense_hour = computed(() => {
  let best = 0;
  for (let i = 1; i < 24; i += 1)
    if (hourly.value[i] > hourly.value[best]) best = i;
  return best;
});

const hour_sel = ref<number>(dense_hour.value);

/** 对象归属：链路（failover）与系统（其余源），两枚 chip 与行内「对象」列共用 */
function objOf(e: AlertEvent): "link" | "sys" {
  return e.source === "failover" ? "link" : "sys";
}

function passes(e: AlertEvent): boolean {
  if (sevFilter.value !== "all" && e.severity !== sevFilter.value) return false;
  if (objFilter.value && objOf(e) !== objFilter.value) return false;
  return true;
}

/** 轴上的散点：x 按当日内时刻，y 按严重度三行（帧 L1378 的 16% / 50% / 84%） */
const dots = computed(() =>
  today_events.value.filter(passes).map((e) => {
    const x = ((e.first_at * 1000 - today_start.value) / 86_400_000) * 100;
    return {
      id: e.id,
      sev: e.severity,
      x: Math.min(99.9, Math.max(0.1, x)),
      y: ROW_TOP[e.severity],
    };
  }),
);

/** 帧只标 3 条（2 红 1 橙）：所有严重（最多 2 条）+ 首条警告 */
const marks = computed(() => {
  const list = today_events.value.filter(passes);
  const out: {
    id: string;
    x: number;
    y: string;
    sev: AlertSeverity;
    text: string;
  }[] = [];
  const crit = list.filter((e) => e.severity === "critical").slice(0, 2);
  const warn = list.filter((e) => e.severity === "warning").slice(0, 1);
  for (const e of [...crit, ...warn]) {
    const x = ((e.first_at * 1000 - today_start.value) / 86_400_000) * 100;
    out.push({
      id: e.id,
      x: Math.min(99.9, Math.max(0.1, x)),
      y: e.severity === "critical" ? "1%" : "32%",
      sev: e.severity,
      text: `${clockShort(e)} ${shortTitle(e)}`,
    });
  }
  return out;
});

const hour_events = computed(() =>
  today_events.value.filter(
    (e) => hourOf(e.first_at) === hour_sel.value && passes(e),
  ),
);

const rest_events = computed(() =>
  today_events.value.filter(
    (e) => hourOf(e.first_at) !== hour_sel.value && passes(e),
  ),
);

function pad(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

function clockShort(e: AlertEvent): string {
  const d = new Date(e.first_at * 1000);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function clockFull(ts: number): string {
  const d = new Date(ts * 1000);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function shortTitle(e: AlertEvent): string {
  const s = e.title.replace(/\s+/g, " ").trim();
  return s.length > 12 ? `${s.slice(0, 12)}…` : s;
}

function rangeOf(h: number): string {
  return `${pad(h)}:00–${pad((h + 1) % 24)}:00`;
}

/** 对象列文案：按 source（+ observability 的 kind）落到人能认的对象名 */
function objName(e: AlertEvent): string {
  if (e.source === "failover") return t("event_log.obj_link");
  if (e.source === "power") return t("event_log.obj_power");
  if (e.source === "disk") return t("event_log.obj_disk");
  if (e.source === "cert") return t("event_log.obj_cert");
  if (e.source === "observability")
    return e.kind.startsWith("syslog")
      ? t("event_log.obj_syslog")
      : t("event_log.obj_flow");
  if (e.source === "test") return t("event_log.obj_test");
  return t("event_log.obj_system");
}

/** 备注列：帧的四类（今夜第 N 次 / 已恢复 / 已自愈 / 例行）都由和与状态派生 */
function noteOf(e: AlertEvent): string {
  if (e.count > 1) return t("event_log.note_times", { n: e.count });
  if (e.resolved) return t("event_log.note_resolved");
  if (e.acknowledged) return t("event_log.note_acked");
  if (e.silenced_until && e.silenced_until * 1000 > now.value)
    return t("event_log.note_silenced");
  return t("event_log.note_open");
}

/** 出口：帧「看曲线 / 看改动 / 看上游 / 看租约 / 看备份 / 看域名 / 看进程 / 去认领」的等价目标 */
const OUTLETS: Record<string, { key: string; to: string }> = {
  failover: { key: "event_log.out_switch", to: "/switch-log" },
  power: { key: "event_log.out_power", to: "/system/power-health" },
  disk: { key: "event_log.out_disk", to: "/system/power-health" },
  cert: { key: "event_log.out_cert", to: "/domains/certs" },
  observability: { key: "event_log.out_cfg", to: "/config" },
  system: { key: "event_log.out_diag", to: "/about" },
};

function outOf(e: AlertEvent): { key: string; to: string } | null {
  return OUTLETS[e.source] ?? null;
}

function goOutlet(e: AlertEvent) {
  const o = outOf(e);
  if (o) router.push(o.to);
}

const drawer = ref<AlertEvent | null>(null);
const busy = ref("");

function openRow(e: AlertEvent) {
  drawer.value = e;
}

async function ackOne(e: AlertEvent) {
  busy.value = e.id;
  try {
    await ack_alert(e.id);
    e.acknowledged = true;
    message.success(t("event_log.acked"));
  } catch {
    message.error(t("event_log.ack_fail"));
  } finally {
    busy.value = "";
  }
}

async function silenceOne(seconds: number) {
  const e = drawer.value;
  if (!e) return;
  busy.value = e.id;
  try {
    await silence_alert(e.id, seconds);
    e.silenced_until = Math.floor(Date.now() / 1000) + seconds;
    message.success(t("event_log.silenced"));
  } catch {
    message.error(t("event_log.ack_fail"));
  } finally {
    busy.value = "";
  }
}

const silenceOptions = computed(() => [
  { label: t("alerts.silence_1h"), key: 3600 },
  { label: t("alerts.silence_24h"), key: 86400 },
  { label: t("alerts.silence_7d"), key: 604800 },
]);

/** 段头 + 蓝带说明共用的「当前小时」描述 */
const band_note = computed(() => {
  const list = today_events.value.filter(
    (e) => hourOf(e.first_at) === hour_sel.value,
  );
  const c = list.filter((e) => e.severity === "critical").length;
  const w = list.filter((e) => e.severity === "warning").length;
  const i = list.filter((e) => e.severity === "info").length;
  return t("event_log.band_note", {
    range: rangeOf(hour_sel.value),
    n: list.length,
    c,
    w,
    i,
  });
});

const densest_text = computed(() =>
  hourly.value[dense_hour.value] > 0
    ? t("event_log.timeline_r", {
        h: pad(dense_hour.value),
        n: hourly.value[dense_hour.value],
      })
    : t("event_log.timeline_r_empty"),
);

function exportCsv() {
  const rows = today_events.value
    .slice()
    .sort((a, b) => b.first_at - a.first_at);
  const head = [
    "time",
    "severity",
    "source",
    "kind",
    "title",
    "count",
    "resolved",
    "acknowledged",
  ];
  const body = rows.map((e) => [
    clockFull(e.first_at),
    e.severity,
    e.source,
    e.kind,
    e.title.replace(/,/g, "，"),
    String(e.count),
    e.resolved ? "1" : "0",
    e.acknowledged ? "1" : "0",
  ]);
  const csv = [head.join(","), ...body.map((r) => r.join(","))].join("\n");
  const blob = new Blob([`\ufeff${csv}`], { type: "text/csv;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `events-${new Date(now.value).toISOString().slice(0, 10)}.csv`;
  a.click();
  URL.revokeObjectURL(url);
  message.success(t("event_log.export_done", { n: rows.length }));
}

async function load() {
  loading.value = true;
  loadError.value = "";
  try {
    const res = await list_alerts({ limit: 200 });
    events.value = res.events;
    now.value = Date.now();
    hour_sel.value = dense_hour.value;
  } catch {
    loadError.value = t("event_log.load_fail");
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="pg-page ev-page pg-wide">
    <div class="pg-head ev-head">
      <!-- mini 与 chip 同一组：全站 .pg-head > :first-child 是 flex:1 1 320，拆开后 chip 会被顶到右缘 -->
      <div class="ev-head-left">
        <div class="ev-mini">
          {{ t("event_log.meta", { n: counts.all, m: severest }) }}
        </div>
        <div class="ev-chips">
          <button
            type="button"
            class="ev-chip"
            :class="{ on: sevFilter === 'all' }"
            @click="sevFilter = 'all'"
          >
            {{ t("event_log.chip_all", { n: counts.all }) }}
          </button>
          <button
            type="button"
            class="ev-chip"
            :class="{ on: sevFilter === 'critical' }"
            @click="sevFilter = 'critical'"
          >
            {{ t("event_log.chip_critical", { n: counts.critical }) }}
          </button>
          <button
            type="button"
            class="ev-chip"
            :class="{ on: sevFilter === 'warning' }"
            @click="sevFilter = 'warning'"
          >
            {{ t("event_log.chip_warning", { n: counts.warning }) }}
          </button>
          <button
            type="button"
            class="ev-chip"
            :class="{ on: sevFilter === 'info' }"
            @click="sevFilter = 'info'"
          >
            {{ t("event_log.chip_info", { n: counts.info }) }}
          </button>
        </div>
      </div>
      <div class="ev-tools">
        <n-button secondary @click="exportCsv">{{
          t("event_log.export")
        }}</n-button>
        <n-button secondary @click="router.push('/alerts/settings')">
          {{ t("event_log.settings") }}
        </n-button>
      </div>
    </div>

    <div v-if="loadError" class="ev-error">{{ loadError }}</div>

    <div v-if="loading" class="ev-spin">
      <n-spin size="small" :description="t('common.loading')" />
    </div>

    <template v-else>
      <!-- 时间砖 300（帧 L1367） -->
      <section class="ev-brick ev-time">
        <div class="ev-bh">
          <span class="t">{{
            t("event_log.timeline_t", { n: counts.all })
          }}</span>
          <span class="s">{{ t("event_log.timeline_s") }}</span>
          <span class="r">{{ densest_text }}</span>
        </div>
        <div class="ev-plot-row">
          <div class="ev-rows">
            <span>{{ t("event_log.row_critical") }}</span>
            <span>{{ t("event_log.row_warning") }}</span>
            <span>{{ t("event_log.row_info") }}</span>
          </div>
          <div class="ev-axis-wrap">
            <div class="ev-plot">
              <div class="ev-grid"></div>
              <div class="ev-split" style="top: 52px"></div>
              <div class="ev-split" style="top: 104px"></div>
              <div
                class="ev-band"
                :style="{
                  left: `${(hour_sel / 24) * 100}%`,
                  width: `${100 / 24}%`,
                }"
              ></div>
              <button
                v-for="d in dots"
                :key="d.id"
                type="button"
                class="ev-dot"
                :class="`is-${d.sev}`"
                :style="{ left: `${d.x}%`, top: d.y }"
                @click="openRow(today_events.find((e) => e.id === d.id)!)"
              ></button>
              <span
                v-for="m in marks"
                :key="`m-${m.id}`"
                class="ev-mark"
                :class="`is-${m.sev}`"
                :style="{ left: `${m.x}%`, top: m.y }"
                >{{ m.text }}</span
              >
            </div>
            <div class="ev-xaxis">
              <span v-for="h in [0, 3, 6, 9, 12, 15, 18, 21, 24]" :key="h">{{
                h === 24 ? "24" : pad(h)
              }}</span>
            </div>
          </div>
        </div>
        <div class="ev-legend">
          <span
            ><i class="ev-dot-legend is-critical"></i
            >{{ t("event_log.chip_critical", { n: counts.critical }) }}</span
          >
          <span
            ><i class="ev-dot-legend is-warning"></i
            >{{ t("event_log.chip_warning", { n: counts.warning }) }}</span
          >
          <span
            ><i class="ev-dot-legend is-info"></i
            >{{ t("event_log.chip_info", { n: counts.info }) }}</span
          >
          <span class="ev-band-note">{{ band_note }}</span>
        </div>
      </section>

      <!-- 明细砖（帧 L1403） -->
      <section class="ev-brick flat ev-list">
        <div class="ev-list-head">
          <span class="t">{{
            t("event_log.hour_t", {
              range: rangeOf(hour_sel),
              n: hour_events.length,
            })
          }}</span>
          <span class="s">{{ t("event_log.hour_s") }}</span>
          <span class="ev-sp"></span>
          <button
            type="button"
            class="ev-chip"
            :class="{ on: objFilter === 'link' }"
            @click="objFilter = objFilter === 'link' ? '' : 'link'"
          >
            {{ t("event_log.chip_only_link") }}
          </button>
          <button
            type="button"
            class="ev-chip"
            :class="{ on: objFilter === 'sys' }"
            @click="objFilter = objFilter === 'sys' ? '' : 'sys'"
          >
            {{ t("event_log.chip_only_sys") }}
          </button>
        </div>

        <div class="ev-hour-rows">
          <div
            v-for="e in hour_events"
            :key="e.id"
            class="ev-row"
            @click="openRow(e)"
          >
            <span class="ev-time-cell">{{ clockFull(e.first_at) }}</span>
            <span class="ev-sev-dot" :class="`is-${e.severity}`"></span>
            <span class="ev-obj">{{ objName(e) }}</span>
            <span class="ev-desc" :title="e.detail || e.title">{{
              e.title
            }}</span>
            <span class="ev-note">{{ noteOf(e) }}</span>
            <span class="ev-out">
              <n-button
                v-if="outOf(e)"
                size="small"
                secondary
                @click.stop="goOutlet(e)"
                >{{ t(outOf(e)!.key) }}</n-button
              >
              <span v-else class="ev-out-none">—</span>
            </span>
          </div>
          <div v-if="hour_events.length === 0" class="ev-empty">
            {{ t("event_log.hour_empty") }}
          </div>
        </div>

        <div class="ev-rest-head">
          <span class="t">{{
            t("event_log.rest_head", { n: rest_events.length })
          }}</span>
          <span class="s">{{ t("event_log.rest_note") }}</span>
        </div>

        <div class="ev-rest-rows">
          <div
            v-for="e in rest_events"
            :key="e.id"
            class="ev-row"
            @click="openRow(e)"
          >
            <span class="ev-time-cell">{{ clockFull(e.first_at) }}</span>
            <span class="ev-sev-dot" :class="`is-${e.severity}`"></span>
            <span class="ev-obj">{{ objName(e) }}</span>
            <span class="ev-desc" :title="e.detail || e.title">{{
              e.title
            }}</span>
            <span class="ev-note">{{ noteOf(e) }}</span>
            <span class="ev-out">
              <n-button
                v-if="outOf(e)"
                size="small"
                secondary
                @click.stop="goOutlet(e)"
                >{{ t(outOf(e)!.key) }}</n-button
              >
              <span v-else class="ev-out-none">—</span>
            </span>
          </div>
          <div v-if="rest_events.length === 0" class="ev-empty">
            {{ t("event_log.rest_empty") }}
          </div>
        </div>

        <div class="ev-foot">
          <span>{{
            t("event_log.foot", {
              n: counts.all,
              m: hour_events.length + rest_events.length,
            })
          }}</span>
          <span class="ev-foot-hint">{{ t("event_log.foot_hint") }}</span>
        </div>
      </section>
    </template>

    <n-drawer
      :width="420"
      :show="!!drawer"
      placement="right"
      @update:show="
        (v: boolean) => {
          if (!v) drawer = null;
        }
      "
    >
      <n-drawer-content v-if="drawer" closable @close="drawer = null">
        <template #header>{{ t("event_log.drawer_t") }}</template>
        <div class="ev-detail">
          <div class="ev-detail-row">
            <span class="k">{{ t("event_log.d_first") }}</span>
            <span class="v">{{ clockFull(drawer.first_at) }}</span>
          </div>
          <div class="ev-detail-row">
            <span class="k">{{ t("event_log.d_last") }}</span>
            <span class="v">{{ clockFull(drawer.last_at) }}</span>
          </div>
          <div class="ev-detail-row">
            <span class="k">{{ t("event_log.d_sev") }}</span>
            <span class="v">{{ t(`event_log.sev_${drawer.severity}`) }}</span>
          </div>
          <div class="ev-detail-row">
            <span class="k">{{ t("event_log.d_obj") }}</span>
            <span class="v">{{ objName(drawer) }}</span>
          </div>
          <div class="ev-detail-row">
            <span class="k">{{ t("event_log.d_count") }}</span>
            <span class="v">{{ drawer.count }}</span>
          </div>
          <div class="ev-detail-title">{{ drawer.title }}</div>
          <div v-if="drawer.detail" class="ev-detail-body">
            {{ drawer.detail }}
          </div>
          <div class="ev-detail-actions">
            <n-button
              v-if="!drawer.acknowledged"
              size="small"
              type="primary"
              :loading="busy === drawer.id"
              @click="ackOne(drawer)"
              >{{ t("alerts.ack") }}</n-button
            >
            <n-dropdown
              trigger="click"
              :options="silenceOptions"
              @select="(key: string | number) => silenceOne(Number(key))"
            >
              <n-button size="small" secondary>{{
                t("alerts.silence")
              }}</n-button>
            </n-dropdown>
            <n-button
              v-if="outOf(drawer)"
              size="small"
              secondary
              @click="goOutlet(drawer)"
            >
              {{ t(outOf(drawer)!.key) }}
            </n-button>
          </div>
        </div>
      </n-drawer-content>
    </n-drawer>
  </div>
</template>

<style scoped>
.ev-page {
  display: flex;
  flex-direction: column;
  /* 全站 .pg-page 带 gap:20px !important；帧这页砖间距是 12 */
  gap: 12px !important;
  height: 100%;
  min-height: 0;
  padding: 12px !important;
  overflow-y: auto;
  overflow-x: hidden;
}

.ev-head {
  align-items: center;
  gap: 12px;
}

.ev-head-left {
  display: flex;
  align-items: center;
  gap: 16px;
  min-width: 0;
}

.ev-mini {
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
  white-space: nowrap;
}

.ev-chips {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.ev-chip {
  height: 28px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--v0-line, #e2e7ee);
  background: #fff;
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
  cursor: pointer;
  white-space: nowrap;
}

.ev-chip.on {
  border-color: #2563eb;
  background: #f1f6ff;
  color: #25508f;
}

.ev-sp {
  flex: 1;
  min-width: 0;
}

.ev-tools {
  display: flex;
  gap: 8px;
}

.ev-error {
  padding: 8px 12px;
  border-radius: 10px;
  background: #fdf2f2;
  color: #b91c1c;
  font-size: 12.5px;
}

.ev-spin {
  display: flex;
  justify-content: center;
  padding: 40px 0;
}

.ev-brick {
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 16px;
  padding: 14px 20px;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.ev-brick.flat {
  padding: 0;
}

.ev-bh {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 8px;
}

.ev-bh .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}

.ev-bh .s {
  font-size: 11.5px;
  color: #98a1ad;
}

.ev-bh .r {
  margin-left: auto;
  font-size: 11.5px;
  color: #6a7480;
}

/* 时间砖 300：四周内距 14/20，bh 之后图区吃满 */
.ev-time {
  /* 全站 .pg-page > * 是 flex:0 0 auto，不压回就拿不到帧里的 300 */
  flex: 0 0 300px !important;
  min-height: 0;
}

.ev-plot-row {
  display: flex;
  gap: 14px;
  flex: 1;
  min-height: 0;
}

.ev-rows {
  width: 44px;
  height: 156px;
  display: grid;
  grid-template-rows: repeat(3, 1fr);
  align-items: center;
  padding-right: 6px;
  text-align: right;
  font-size: 10.5px;
  color: #98a1ad;
}

.ev-axis-wrap {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.ev-plot {
  position: relative;
  height: 156px;
  border-radius: 8px;
  background: #fbfcfe;
  overflow: hidden;
}

.ev-grid {
  position: absolute;
  inset: 0;
  background: repeating-linear-gradient(
    90deg,
    rgba(226, 231, 238, 0.9) 0 1px,
    transparent 1px 8.3333%
  );
}

.ev-split {
  position: absolute;
  left: 0;
  right: 0;
  height: 1px;
  background: #eef1f6;
}

.ev-band {
  position: absolute;
  top: 0;
  bottom: 0;
  background: rgba(37, 99, 235, 0.06);
  border-left: 1px solid rgba(37, 99, 235, 0.25);
  border-right: 1px solid rgba(37, 99, 235, 0.25);
}

.ev-dot {
  position: absolute;
  transform: translate(-50%, -50%);
  border-radius: 50%;
  border: 0;
  padding: 0;
  cursor: pointer;
}

.ev-dot.is-critical {
  width: 11px;
  height: 11px;
  background: #b91c1c;
}

.ev-dot.is-warning {
  width: 9px;
  height: 9px;
  background: #b45309;
}

.ev-dot.is-info {
  width: 7px;
  height: 7px;
  background: #9aa6b6;
}

.ev-mark {
  position: absolute;
  transform: translateX(-50%);
  font-size: 10.5px;
  white-space: nowrap;
  pointer-events: none;
}

.ev-mark.is-critical {
  color: #b91c1c;
}

.ev-mark.is-warning {
  color: #b45309;
}

.ev-xaxis {
  display: flex;
  justify-content: space-between;
  font-size: 10px;
  color: #98a1ad;
  padding-top: 5px;
}

.ev-legend {
  display: flex;
  align-items: center;
  gap: 26px;
  font-size: 10.5px;
  color: #6a7480;
  padding-top: 6px;
  /* 帧里图例贴砖底，余量留在图区之下（plot 156 不拉伸） */
  margin-top: auto;
}

.ev-dot-legend {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  margin-right: 6px;
}

.ev-dot-legend.is-critical {
  background: #b91c1c;
}

.ev-dot-legend.is-warning {
  background: #b45309;
}

.ev-dot-legend.is-info {
  background: #9aa6b6;
}

.ev-band-note {
  margin-left: auto;
  color: #2563eb;
}

/* 明细砖：吃满剩余 */
.ev-list {
  flex: 1 1 0 !important;
  min-height: 0 !important;
  overflow: hidden;
}

.ev-list-head {
  height: 52px;
  flex: 0 0 52px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line, #e2e7ee);
}

.ev-list-head .t {
  font-size: 15px;
  font-weight: 650;
}

.ev-list-head .s {
  font-size: 11.5px;
  color: #98a1ad;
}

.ev-hour-rows {
  flex: 1 1 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow-y: auto;
}

.ev-row {
  flex: 1 1 0;
  min-height: 56px;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line, #e2e7ee);
  background: none;
  border-left: 0;
  border-right: 0;
  border-top: 0;
  width: 100%;
  text-align: left;
  cursor: pointer;
}

.ev-row:hover {
  background: #f7f9fc;
}

.ev-time-cell {
  width: 74px;
  flex: 0 0 74px;
  font-size: 12px;
  color: #98a1ad;
  font-variant-numeric: tabular-nums;
}

.ev-sev-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 50%;
}

.ev-sev-dot.is-critical {
  background: #b91c1c;
}

.ev-sev-dot.is-warning {
  background: #b45309;
}

.ev-sev-dot.is-info {
  background: #9aa6b6;
  opacity: 0.75;
}

.ev-obj {
  width: 130px;
  flex: 0 0 130px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ev-desc {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ev-note {
  width: 78px;
  flex: 0 0 78px;
  font-size: 11.5px;
  color: #98a1ad;
  white-space: nowrap;
}

.ev-out {
  flex: 0 0 auto;
}

.ev-out-none {
  display: inline-block;
  width: 60px;
  text-align: center;
  font-size: 11.5px;
  color: #c3ccd9;
}

.ev-rest-head {
  height: 40px;
  flex: 0 0 40px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 20px;
  background: #f7f9fc;
  border-top: 1px solid var(--v0-line, #e2e7ee);
  border-bottom: 1px solid var(--v0-line, #e2e7ee);
}

.ev-rest-head .t {
  font-size: 12px;
  font-weight: 650;
}

.ev-rest-head .s {
  font-size: 11.5px;
  color: #98a1ad;
}

.ev-rest-rows {
  flex: 0 0 536px;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow-y: auto;
}

.ev-foot {
  height: 44px;
  flex: 0 0 44px;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 0 20px;
  border-top: 1px solid var(--v0-line, #e2e7ee);
  font-size: 11.5px;
  color: #98a1ad;
}

.ev-foot-hint {
  margin-left: auto;
}

.ev-empty {
  padding: 18px 20px;
  font-size: 12px;
  color: #98a1ad;
}

.ev-detail {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.ev-detail-row {
  display: flex;
  gap: 12px;
  font-size: 12.5px;
}

.ev-detail-row .k {
  width: 90px;
  flex: 0 0 90px;
  color: #98a1ad;
}

.ev-detail-row .v {
  color: var(--v0-txt, #161b23);
}

.ev-detail-title {
  font-size: 13px;
  font-weight: 650;
  padding-top: 4px;
}

.ev-detail-body {
  font-size: 12.5px;
  color: #6a7480;
  line-height: 1.6;
  white-space: pre-wrap;
}

.ev-detail-actions {
  display: flex;
  gap: 8px;
  padding-top: 6px;
}

/* 窄档：整页滚动，两砖按内容定高（明细砖不再抢剩余） */
@media (max-width: 1520px) {
  .ev-list {
    flex: 0 0 auto !important;
  }

  .ev-hour-rows {
    flex: 0 0 auto;
  }

  .ev-row {
    min-height: 56px;
    flex: 0 0 auto;
  }

  .ev-rest-rows {
    flex: 0 0 auto;
    max-height: 468px;
  }
}

/* 窄窗：读数 + 4 枚严重度 chip 一行放不下，允许折行，不让页面 overflow-x:hidden 把 chip 裁掉。 */
@media (max-width: 760px) {
  .ev-head-left {
    flex-wrap: wrap;
    row-gap: 8px;
  }

  .ev-chips {
    flex-wrap: wrap;
  }
}
</style>
