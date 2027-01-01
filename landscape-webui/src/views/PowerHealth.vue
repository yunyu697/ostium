<script lang="ts" setup>
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NInput,
  NSelect,
  NSwitch,
  useMessage,
} from "naive-ui";

import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_power_health,
  refresh_power_health,
  save_power_health,
  type PowerHealthConfig,
  type PowerHealthEvent,
  type PowerHealthSnapshot,
} from "@/api/systemPowerHealth";

const { t, locale } = useI18n();
const message = useMessage();

const empty_config = (): PowerHealthConfig => ({
  enabled: true,
  interval_secs: 60,
  ups_enabled: true,
  ups_name: "",
  disk_enabled: true,
  disk_device: "",
  smart_temp_max_c: 55,
  smart_reallocated_max: 0,
  smart_pending_max: 0,
  smart_uncorrectable_max: 0,
});

const empty_snapshot = (): PowerHealthSnapshot => ({
  config: empty_config(),
  ups: {
    available: false,
    tool_present: false,
    reason: null,
    name: "",
    state: "unavailable",
    status_flags: [],
    on_battery: false,
    low_battery: false,
    charge_pct: null,
    runtime_secs: null,
    load_pct: null,
    input_voltage: null,
    battery_voltage: null,
    manufacturer: null,
    model: null,
    status_text: null,
  },
  disk: {
    available: false,
    tool_present: false,
    reason: null,
    device: "",
    model: null,
    serial: null,
    size_bytes: null,
    smart_supported: null,
    health_passed: null,
    temperature_c: null,
    power_on_hours: null,
    reallocated_sectors: null,
    pending_sectors: null,
    uncorrectable_sectors: null,
    warn_reasons: [],
    state: "unavailable",
  },
  disks: [],
  events: [],
  updated_at: null,
  upsc_present: false,
  smartctl_present: false,
});

const snapshot = ref<PowerHealthSnapshot>(empty_snapshot());
const draft = reactive<PowerHealthConfig>(empty_config());
const loading = ref(false);
const checking = ref(false);
const saving = ref(false);
const loadError = ref("");
const formError = ref("");
let timer: number | undefined;

const ups = computed(() => snapshot.value.ups);
const disk = computed(() => snapshot.value.disk);
const events = computed(() => snapshot.value.events);
/* A2 段当前选中对象：点一行即换对象，D 段记录跟着换（不另设第二次选择）。 */
const picked = ref<"ups" | "disk">("ups");
const toolsMissing = computed(
  () => !snapshot.value.upsc_present || !snapshot.value.smartctl_present,
);

const deviceOptions = computed(() => {
  const auto = { label: t("power_health.disk_device_auto"), value: "" };
  const items = snapshot.value.disks.map((item) => ({
    label: `${item.name}${item.model ? " · " + item.model : ""}`,
    value: item.name,
  }));
  return [auto, ...items];
});

/* 改动计数按字段与线上生效值逐个比（N23 口径）：改回原值必须归零，
 * 不用 dirty 布尔——布尔会让「改完又改回来」永远停在脏态。 */
const changed_count = computed(() => {
  const base = snapshot.value.config;
  let n = 0;
  if (draft.enabled !== base.enabled) n += 1;
  if ((draft.interval_secs ?? 0) !== base.interval_secs) n += 1;
  if (draft.ups_enabled !== base.ups_enabled) n += 1;
  if (draft.ups_name.trim() !== base.ups_name) n += 1;
  if (draft.disk_enabled !== base.disk_enabled) n += 1;
  if (draft.disk_device !== base.disk_device) n += 1;
  if ((draft.smart_temp_max_c ?? 0) !== base.smart_temp_max_c) n += 1;
  if ((draft.smart_reallocated_max ?? 0) !== base.smart_reallocated_max) n += 1;
  if ((draft.smart_pending_max ?? 0) !== base.smart_pending_max) n += 1;
  if ((draft.smart_uncorrectable_max ?? 0) !== base.smart_uncorrectable_max)
    n += 1;
  return n;
});

/* 动作区的可用条件：采样打开，且至少一个对象被采集、对应工具在位。
 * 不具备时同一位置显式禁用并说明缺什么，不隐藏按钮（§3-22 c）。 */
const can_check = computed(() => {
  if (!draft.enabled) return false;
  const want_ups = draft.ups_enabled && snapshot.value.upsc_present;
  const want_disk = draft.disk_enabled && snapshot.value.smartctl_present;
  return want_ups || want_disk;
});

/* 记录段数据：只留被选中对象（A2 段点行即换对象），按时间倒序取 5 条（T5 D 段 ≤5 条、时间在左）。 */
/* 记录段数据：只留被选中对象（A2 段点行即换对象），按时间倒序取 5 条（T5 D 段 ≤5 条、时间在左）。 */
const eventRows = computed(() =>
  [...events.value]
    .filter((row) => row.target === picked.value)
    .sort((a, b) => b.ts - a.ts)
    .slice(0, 5),
);

const pickedAvailable = computed(() =>
  picked.value === "ups"
    ? snapshot.value.ups.available
    : snapshot.value.disk.available,
);

/* 记录段空态分两种大现场、再按对象分两种小现场：采样关掉（先去配置段开），
 * 采样开着但这个对象还没有事件（状态变化时才记录）。 */
const eventsEmptyTitle = computed(() => {
  if (!snapshot.value.config.enabled) return t("power_health.events_off");
  return t("power_health.empty_events");
});
const eventsEmptyHint = computed(() => {
  if (!snapshot.value.config.enabled) return t("power_health.events_off_hint");
  if (!pickedAvailable.value) return t("power_health.empty_events_offline");
  return t("power_health.empty_events_hint");
});

/* 在用的采样对象数：配置里开了、且对应工具在位（工具不在位时采样会报错）。 */
const targets_count = computed(() => {
  let n = 0;
  if (draft.ups_enabled && snapshot.value.upsc_present) n += 1;
  if (draft.disk_enabled && snapshot.value.smartctl_present) n += 1;
  return n;
});

/* 现场明细只两行（UPS / 磁盘）：T5 的 A 段是「一页一件事」的现状，不是清单页，
 * 两个对象正好一行一个。 */
function tone_class(state: string) {
  if (state === "online" || state === "healthy") return "";
  if (state === "on_battery" || state === "warn") return "is-warn";
  if (state === "low_battery") return "is-bad";
  return "is-off";
}

const nowRows = computed(() => {
  const u = snapshot.value.ups;
  const d = snapshot.value.disk;
  return [
    {
      key: "ups",
      name: t("power_health.target_ups"),
      state: ups_state_text(),
      tone: u.available ? tone_class(u.state) : "is-off",
      main: u.available
        ? `${charge_text()} · ${fmt_runtime(u.runtime_secs)}`
        : "—",
      extra: u.available
        ? [
            `${t("power_health.load")} ${fmt_pct(u.load_pct)}`,
            fmt_volt(u.input_voltage),
            u.status_text,
          ]
            .filter(Boolean)
            .join(" · ")
        : "",
      /* 「告警原因」列只写命中阈值的原因：OL CHRG 这类原始状态是读数，进「附加」列，
       * 挂在告警列会让人以为正常供电是告警。 */
      warn: u.available
        ? u.low_battery
          ? t("power_health.warn_low_battery")
          : u.on_battery
            ? t("power_health.warn_on_battery")
            : t("power_health.no_warns")
        : (u.reason ?? t("power_health.unavailable")),
    },
    {
      key: "disk",
      name: t("power_health.target_disk"),
      state: disk_state_text(),
      tone: d.available ? tone_class(d.state) : "is-off",
      main: d.available
        ? `${fmt_num(d.temperature_c, ` ${t("power_health.unit_deg")}`)} · ${
            d.power_on_hours === null
              ? "—"
              : `${d.power_on_hours} ${t("power_health.unit_hours")}`
          }`
        : "—",
      extra: d.available
        ? [d.device, d.model, fmt_bytes(d.size_bytes)]
            .filter(Boolean)
            .join(" · ")
        : "",
      warn: d.available
        ? d.warn_reasons.length
          ? d.warn_reasons.join("；")
          : t("power_health.no_warns")
        : (d.reason ?? t("power_health.unavailable")),
    },
  ];
});

const now_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("power_health.col_target"), w: "96px" },
  { key: "state", label: t("power_health.state"), w: "112px" },
  { key: "main", label: t("power_health.col_main"), w: "minmax(0,0.9fr)" },
  { key: "extra", label: t("power_health.col_extra"), w: "minmax(0,1.1fr)" },
  { key: "warn", label: t("power_health.warns"), w: "minmax(0,1.4fr)" },
]);

function pick_target(key: string) {
  if (key === "ups" || key === "disk") picked.value = key;
}

const event_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("power_health.col_time"), w: "160px" },
  { key: "target", label: t("power_health.col_target"), w: "84px" },
  { key: "kind", label: t("power_health.col_kind"), w: "132px" },
  { key: "level", label: t("power_health.col_level"), w: "88px" },
  { key: "detail", label: t("power_health.col_detail"), w: "minmax(0,1fr)" },
]);

onMounted(() => {
  load();
  timer = window.setInterval(() => {
    if (!document.hidden) load(true);
  }, 30000);
});

onUnmounted(() => {
  if (timer !== undefined) window.clearInterval(timer);
});

function apply_draft(config: PowerHealthConfig) {
  draft.enabled = config.enabled;
  draft.interval_secs = config.interval_secs;
  draft.ups_enabled = config.ups_enabled;
  draft.ups_name = config.ups_name;
  draft.disk_enabled = config.disk_enabled;
  draft.disk_device = config.disk_device;
  draft.smart_temp_max_c = config.smart_temp_max_c;
  draft.smart_reallocated_max = config.smart_reallocated_max;
  draft.smart_pending_max = config.smart_pending_max;
  draft.smart_uncorrectable_max = config.smart_uncorrectable_max;
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_power_health();
    snapshot.value = data;
    /* 有未保存改动时不拿轮询结果覆盖输入框（30 秒一次的轮询会把正在编辑的字吞掉）。 */
    if (!silent || changed_count.value === 0) apply_draft(data.config);
  } catch (err: any) {
    if (!silent)
      loadError.value = error_text(err) || t("power_health.load_failed");
  } finally {
    if (!silent) loading.value = false;
  }
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function discard() {
  apply_draft(snapshot.value.config);
  formError.value = "";
}

async function check_now() {
  checking.value = true;
  formError.value = "";
  try {
    const data = await refresh_power_health();
    snapshot.value = data;
    /* 采样不改配置，但服务端会回带 config；按深比结果决定是否回填，避免把未保存改动吞掉。 */
    if (changed_count.value === 0) apply_draft(data.config);
  } catch (err: any) {
    formError.value = error_text(err) || t("power_health.load_failed");
  } finally {
    checking.value = false;
  }
}

async function save() {
  saving.value = true;
  formError.value = "";
  try {
    const data = await save_power_health({
      ...draft,
      ups_name: draft.ups_name.trim(),
      disk_device: draft.disk_device,
    });
    snapshot.value = data;
    apply_draft(data.config);
    message.success(t("power_health.saved"));
  } catch (err: any) {
    formError.value = error_text(err) || t("power_health.save_failed");
  } finally {
    saving.value = false;
  }
}

function fmt_num(value: number | null, unit = "", digits = 0) {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(digits)}${unit}`;
}

function fmt_pct(value: number | null) {
  return fmt_num(value, t("power_health.unit_pct"), 0);
}

/* 数值字段统一用 n-input：n-input-number 只在 blur/回车才提交，用户改完直接点保存会吞值，
 * 且同页与 /network/wan-quality 的字段行（n-input + 后缀）不同形。这里只取数字。 */
function num_of(v: string | number): number {
  const n = Number(String(v).replace(/[^\d.-]/g, ""));
  return Number.isFinite(n) ? n : 0;
}

function fmt_runtime(seconds: number | null) {
  if (seconds === null || seconds === undefined) return "—";
  if (seconds >= 3600) {
    return `${(seconds / 3600).toFixed(1)} ${t("power_health.unit_hours")}`;
  }
  return `${Math.round(seconds / 60)} ${t("power_health.unit_min")}`;
}

function fmt_volt(value: number | null) {
  return fmt_num(value, ` ${t("power_health.unit_volt")}`, 1);
}

function fmt_bytes(value: number | null) {
  if (value === null || value === undefined) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = value;
  let index = 0;
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }
  return `${size.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

function fmt_time(ts: number | null) {
  if (!ts) return "—";
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  return new Intl.DateTimeFormat(lang, {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(new Date(ts * 1000));
}

function state_label(state: string) {
  const key = `power_health.state_${state}`;
  const text = t(key);
  return text === key ? t("power_health.state_unknown") : text;
}

/* 读数条取不到值时的口径词：不可用写「未接入」，其余写「—」，一律不写 0。 */
function ups_state_text() {
  if (!ups.value.available) return t("power_health.offline");
  return state_label(ups.value.state);
}

function disk_state_text() {
  if (!disk.value.available) return t("power_health.offline");
  return state_label(disk.value.state);
}

function charge_text() {
  if (!ups.value.available) return t("power_health.offline");
  if (ups.value.charge_pct === null) return "—";
  return fmt_pct(ups.value.charge_pct);
}

function level_label(level: string) {
  const key = `power_health.level_${level}`;
  const text = t(key);
  return text === key ? level : text;
}

function level_type(level: string) {
  if (level === "critical") return "error";
  if (level === "warning") return "warning";
  if (level === "recovered") return "success";
  return "default";
}

function target_label(target: string) {
  if (target === "ups") return t("power_health.target_ups");
  if (target === "disk") return t("power_health.target_disk");
  return target;
}
</script>

<template>
  <div class="pg-page ph-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("power_health.title") }}</h1>
        <div class="pg-lede">{{ t("power_health.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading || checking" @click="load()">
          {{ t("power_health.refresh") }}
        </n-button>
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">{{
            changed_count
              ? t("power_health.dirty_n", { n: changed_count })
              : t("power_health.saved_none")
          }}</span>
          <n-button
            quaternary
            :disabled="saving || changed_count === 0"
            @click="discard"
          >
            {{ t("power_health.discard") }}
          </n-button>
          <n-button
            type="primary"
            :loading="saving"
            :disabled="changed_count === 0"
            @click="save"
          >
            {{ saving ? t("power_health.saving") : t("power_health.save") }}
          </n-button>
        </div>
      </div>
    </div>

    <n-alert v-if="loadError" type="error" class="ph-alert">
      {{ loadError }}
    </n-alert>
    <n-alert v-if="toolsMissing" type="warning" class="ph-alert">
      <span v-if="!snapshot.upsc_present">{{
        t("power_health.missing_upsc")
      }}</span>
      <span v-if="!snapshot.upsc_present && !snapshot.smartctl_present"
        >；</span
      >
      <span v-if="!snapshot.smartctl_present">{{
        t("power_health.missing_smartctl")
      }}</span>
    </n-alert>

    <!-- A 现场读数：四项，取不到写口径词不写 0 -->
    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3 7h14v10H3z" />
              <path d="M20 10v4" />
              <path d="M6 10h6v4H6z" />
            </svg>
          </span>
          <span class="k">{{ t("power_health.ups_card") }}</span>
        </div>
        <div class="v ph-ell">{{ ups_state_text() }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="6" y="4" width="12" height="16" rx="2" />
              <path d="M10 8h4v4h-4z" />
            </svg>
          </span>
          <span class="k">{{ t("power_health.charge") }}</span>
        </div>
        <div class="v ph-ell">{{ charge_text() }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M7 12h10" />
              <circle cx="12" cy="12" r="2" />
            </svg>
          </span>
          <span class="k">{{ t("power_health.disk_card") }}</span>
        </div>
        <div class="v ph-ell">{{ disk_state_text() }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("power_health.updated") }}</span>
        </div>
        <div class="v ph-ell">
          {{
            snapshot.updated_at
              ? fmt_time(snapshot.updated_at)
              : t("power_health.never")
          }}
        </div>
      </div>
    </div>

    <!-- A2 现场明细：两对象各一行，点一行把它的最近记录带到下面（不设第二个选择入口） -->
    <section class="pg-sec pg-sec--panel ph-now">
      <div class="pg-sec__head">
        {{ t("power_health.section_now") }}
        <span class="pg-note">{{ t("power_health.now_note") }}</span>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="now_cols"
          :rows="nowRows"
          density="line"
          :selected="picked"
          :loading="loading"
          :row-key="(row: any) => row.key"
          @select="pick_target"
        >
          <template #cell-name="{ row }">
            <span class="ph-name">{{ row.name }}</span>
          </template>
          <template #cell-state="{ row }">
            <span class="list-st" :class="row.tone">{{ row.state }}</span>
          </template>
          <template #cell-main="{ row }">
            <span class="ph-mono">{{ row.main }}</span>
          </template>
          <template #cell-extra="{ row }">
            <span class="ph-dim">{{ row.extra }}</span>
          </template>
          <template #cell-warn="{ row }">
            <span class="ph-dim ph-ell">{{ row.warn }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- B 配置：一组参数改完才生效，唯一主色在页头保存线 -->
    <section class="pg-sec pg-sec--panel ph-cfg">
      <div class="pg-sec__head">
        {{ t("power_health.section_cfg") }}
        <span class="pg-note">{{ t("power_health.cfg_note") }}</span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("power_health.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-group">{{ t("power_health.group_sample") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("power_health.enable") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.enabled" />
            </div>
            <span class="form-hint">{{ t("power_health.enable_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("power_health.interval") }}</span>
            <div class="form-ctl">
              <n-input
                :value="String(draft.interval_secs ?? '')"
                :suffix="t('power_health.unit_s')"
                @update:value="(v: string) => (draft.interval_secs = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("power_health.interval_hint") }}</span>
          </div>
        </div>

        <div class="form-group">{{ t("power_health.group_ups") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("power_health.ups_enabled") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.ups_enabled" />
            </div>
            <span class="form-hint">{{
              t("power_health.ups_enabled_hint")
            }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("power_health.ups_name") }}</span>
            <div class="form-ctl">
              <n-input
                v-model:value="draft.ups_name"
                :placeholder="t('power_health.ups_name_hint')"
                maxlength="64"
              />
            </div>
            <span class="form-hint">{{ t("power_health.ups_name_note") }}</span>
          </div>
        </div>

        <div class="form-group">{{ t("power_health.group_disk") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("power_health.disk_enabled") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.disk_enabled" />
            </div>
            <span class="form-hint">{{
              t("power_health.disk_enabled_hint")
            }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("power_health.disk_device") }}</span>
            <div class="form-ctl">
              <n-select
                v-model:value="draft.disk_device"
                :options="deviceOptions"
              />
            </div>
            <span class="form-hint">{{ t("power_health.disk_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("power_health.temp_max") }}</span>
            <div class="form-ctl">
              <n-input
                :value="String(draft.smart_temp_max_c ?? '')"
                :suffix="t('power_health.unit_deg')"
                @update:value="
                  (v: string) => (draft.smart_temp_max_c = num_of(v))
                "
              />
            </div>
            <span class="form-hint">{{
              t("power_health.threshold_hint")
            }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{
              t("power_health.reallocated_max")
            }}</span>
            <div class="form-ctl">
              <n-input
                :value="String(draft.smart_reallocated_max ?? '')"
                @update:value="
                  (v: string) => (draft.smart_reallocated_max = num_of(v))
                "
              />
            </div>
            <span class="form-hint">{{ t("power_health.realloc_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("power_health.pending_max") }}</span>
            <div class="form-ctl">
              <n-input
                :value="String(draft.smart_pending_max ?? '')"
                @update:value="
                  (v: string) => (draft.smart_pending_max = num_of(v))
                "
              />
            </div>
            <span class="form-hint">{{ t("power_health.pending_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{
              t("power_health.uncorrectable_max")
            }}</span>
            <div class="form-ctl">
              <n-input
                :value="String(draft.smart_uncorrectable_max ?? '')"
                @update:value="
                  (v: string) => (draft.smart_uncorrectable_max = num_of(v))
                "
              />
            </div>
            <span class="form-hint">{{
              t("power_health.uncorrect_hint")
            }}</span>
          </div>
        </div>
        <div v-if="formError" class="ph-msg">{{ formError }}</div>
      </div>
    </section>

    <!-- C 动作区：一处出口 + 写明代价 -->
    <section class="pg-sec pg-sec--panel ph-actsec">
      <div class="pg-sec__head">
        {{ t("power_health.section_probe") }}
        <div class="pg-sec__act">
          <button
            type="button"
            class="list-act"
            :disabled="!can_check || checking"
            @click="check_now"
          >
            {{
              checking
                ? t("power_health.checking")
                : t("power_health.check_now")
            }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="ph-act">
          <span class="ph-act__t">
            {{
              can_check
                ? t("power_health.probe_note", { n: targets_count })
                : t("power_health.probe_none")
            }}
          </span>
          <span class="ph-dim ph-act__r">{{
            t("power_health.tools_note")
          }}</span>
        </div>
      </div>
    </section>

    <!-- D 最近记录：≤5 条、时间在左 -->
    <section class="pg-sec pg-sec--panel ph-hist">
      <div class="pg-sec__head">
        {{ t("power_health.section_events") }}
        <span class="pg-note">{{ t("power_health.events_note") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ eventRows.length }}</span>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="event_cols"
          :rows="eventRows"
          density="compact"
          :row-key="(row: any) => String(row.seq)"
          :empty-title="eventsEmptyTitle"
          :empty-hint="eventsEmptyHint"
        >
          <template #cell-time="{ row }">
            <span class="ph-mono">{{ fmt_time(row.ts) }}</span>
          </template>
          <template #cell-target="{ row }">{{
            target_label(row.target)
          }}</template>
          <template #cell-kind="{ row }">
            <span class="ph-mono">{{ row.kind }}</span>
          </template>
          <template #cell-level="{ row }">
            <n-tag
              size="small"
              :bordered="false"
              :type="level_type(row.level) as any"
            >
              {{ level_label(row.level) }}
            </n-tag>
          </template>
          <template #cell-detail="{ row }">
            <span class="ph-dim ph-ell" :title="row.detail">{{
              row.detail
            }}</span>
          </template>
        </ListTable>
      </div>
    </section>
  </div>
</template>

<style scoped>
.ph-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}

.ph-page > * {
  flex: 0 0 auto;
}

.ph-alert {
  margin: 0;
}

/* 说明长的行不压缩控件：T5 字段行控件固定 300（§3-22 b）。
 * 不锁定时 `.form-ctl` 的 `flex:0 1 300` 会按说明长度收——磁盘设备那行实测收到 281，
 * 同一段里出现 300 与 281 两种控件宽。 */
.ph-cfg .form-row .form-ctl {
  flex: 0 0 300px;
}

/* 段体 flush：段体内的行表不再自带边框圆角（砖套砖），框由段体自己给。 */
.ph-page :deep(.list-table) {
  border: 0;
  border-radius: 0;
  background: transparent;
}

.ph-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
}

.ph-mono {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
}

.ph-dim {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
}

.ph-ell {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ph-act {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 28px;
}

.ph-act__t {
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--v0-mut, #6a7480);
}

.ph-act__r {
  margin-left: auto;
}

.ph-msg {
  margin-top: 8px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--v0-bad, #b91c1c);
}

@media (max-width: 760px) {
  .ph-act {
    flex-wrap: wrap;
    align-items: flex-start;
    row-gap: 4px;
  }

  .ph-act__r {
    flex: 1 1 100%;
    margin-left: 0;
    overflow: visible;
    text-overflow: clip;
    white-space: normal;
  }
}
</style>
