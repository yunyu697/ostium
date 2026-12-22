<script lang="ts" setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NCard,
  NInput,
  NInputNumber,
  NSelect,
  NSpin,
  NSwitch,
  NTag,
  useMessage,
} from "naive-ui";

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
const dirty = ref(false);
const applying = ref(false);
let timer: number | undefined;

const ups = computed(() => snapshot.value.ups);
const disk = computed(() => snapshot.value.disk);
const events = computed(() => snapshot.value.events);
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

watch(
  draft,
  () => {
    if (!applying.value) dirty.value = true;
  },
  { deep: true },
);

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
  applying.value = true;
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
  applying.value = false;
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_power_health();
    snapshot.value = data;
    if (!silent || !dirty.value) apply_draft(data.config);
    if (!silent) dirty.value = false;
  } catch (error: any) {
    loadError.value =
      error?.response?.data?.message ?? t("power_health.load_failed");
  } finally {
    loading.value = false;
  }
}

async function check_now() {
  checking.value = true;
  try {
    const data = await refresh_power_health();
    snapshot.value = data;
    apply_draft(data.config);
    dirty.value = false;
  } catch (error: any) {
    message.error(
      error?.response?.data?.message ?? t("power_health.load_failed"),
    );
  } finally {
    checking.value = false;
  }
}

async function save() {
  saving.value = true;
  try {
    const data = await save_power_health({ ...draft });
    snapshot.value = data;
    apply_draft(data.config);
    dirty.value = false;
    message.success(t("power_health.saved"));
  } catch (error: any) {
    message.error(
      error?.response?.data?.message ?? t("power_health.save_failed"),
    );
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

function fmt_time(ts: number) {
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

function state_type(state: string) {
  if (state === "online" || state === "healthy") return "success";
  if (state === "on_battery" || state === "warn") return "warning";
  if (state === "low_battery") return "error";
  return "default";
}

function state_label(state: string) {
  const key = `power_health.state_${state}`;
  const text = t(key);
  return text === key ? t("power_health.state_unknown") : text;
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
        <n-button type="primary" :loading="checking" @click="check_now">
          {{
            checking ? t("power_health.checking") : t("power_health.check_now")
          }}
        </n-button>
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

    <div class="ph-summary">
      <div class="ph-stat">
        <span class="ph-label">{{ t("power_health.ups_card") }}</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="state_type(ups.state) as any"
        >
          {{ state_label(ups.state) }}
        </n-tag>
      </div>
      <div class="ph-stat">
        <span class="ph-label">{{ t("power_health.charge") }}</span>
        <strong>{{ fmt_pct(ups.charge_pct) }}</strong>
      </div>
      <div class="ph-stat">
        <span class="ph-label">{{ t("power_health.disk_card") }}</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="state_type(disk.state) as any"
        >
          {{ state_label(disk.state) }}
        </n-tag>
      </div>
      <div class="ph-stat">
        <span class="ph-label">{{ t("power_health.updated") }}</span>
        <strong>{{
          snapshot.updated_at
            ? fmt_time(snapshot.updated_at)
            : t("power_health.never")
        }}</strong>
      </div>
      <div class="ph-stat">
        <span class="ph-label">{{ t("power_health.tools") }}</span>
        <strong class="ph-tools">
          {{ t("power_health.upsc") }}:
          {{
            snapshot.upsc_present
              ? t("power_health.present")
              : t("power_health.absent")
          }}
          · {{ t("power_health.smartctl") }}:
          {{
            snapshot.smartctl_present
              ? t("power_health.present")
              : t("power_health.absent")
          }}
        </strong>
      </div>
    </div>

    <n-spin :show="loading && !snapshot.updated_at">
      <div class="ph-grid">
        <n-card class="ph-card ph-card-ups" :bordered="false">
          <div class="ph-card-head">
            <span class="ph-card-title">{{ t("power_health.ups_card") }}</span>
            <n-tag
              size="small"
              :bordered="false"
              :type="state_type(ups.state) as any"
            >
              {{ state_label(ups.state) }}
            </n-tag>
          </div>

          <div v-if="!ups.available" class="ph-empty">
            <p class="ph-empty-text">
              {{ ups.reason ?? t("power_health.unavailable") }}
            </p>
            <p class="ph-hint">{{ t("power_health.nas_hint") }}</p>
          </div>

          <div v-else class="ph-rows">
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.name") }}</span>
              <span class="ph-value">{{ ups.name || "—" }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.model") }}</span>
              <span class="ph-value">
                {{
                  [ups.manufacturer, ups.model].filter(Boolean).join(" ") || "—"
                }}
              </span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.charge") }}</span>
              <span class="ph-value">{{ fmt_pct(ups.charge_pct) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.runtime") }}</span>
              <span class="ph-value">{{ fmt_runtime(ups.runtime_secs) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.load") }}</span>
              <span class="ph-value">{{ fmt_pct(ups.load_pct) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{
                t("power_health.input_voltage")
              }}</span>
              <span class="ph-value">{{ fmt_volt(ups.input_voltage) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{
                t("power_health.battery_voltage")
              }}</span>
              <span class="ph-value">{{ fmt_volt(ups.battery_voltage) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.flags") }}</span>
              <span class="ph-value ph-mono">{{ ups.status_text || "—" }}</span>
            </div>
          </div>
        </n-card>

        <n-card class="ph-card ph-card-disk" :bordered="false">
          <div class="ph-card-head">
            <span class="ph-card-title">{{ t("power_health.disk_card") }}</span>
            <n-tag
              size="small"
              :bordered="false"
              :type="state_type(disk.state) as any"
            >
              {{ state_label(disk.state) }}
            </n-tag>
          </div>

          <div v-if="!disk.available" class="ph-empty">
            <p class="ph-empty-text">
              {{ disk.reason ?? t("power_health.unavailable") }}
            </p>
            <p class="ph-hint">{{ t("power_health.disk_hint") }}</p>
          </div>

          <div v-else class="ph-rows">
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.device") }}</span>
              <span class="ph-value ph-mono">{{ disk.device || "—" }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.model") }}</span>
              <span class="ph-value">{{ disk.model || "—" }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.serial") }}</span>
              <span class="ph-value ph-mono">{{ disk.serial || "—" }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.size") }}</span>
              <span class="ph-value">{{ fmt_bytes(disk.size_bytes) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.health") }}</span>
              <span class="ph-value">
                {{
                  disk.health_passed === null
                    ? t("power_health.health_unknown")
                    : disk.health_passed
                      ? t("power_health.health_pass")
                      : t("power_health.health_fail")
                }}
              </span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.temperature") }}</span>
              <span class="ph-value">{{
                fmt_num(disk.temperature_c, " ℃")
              }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{
                t("power_health.power_on_hours")
              }}</span>
              <span class="ph-value">{{
                disk.power_on_hours === null
                  ? "—"
                  : `${disk.power_on_hours} ${t("power_health.unit_hours")}`
              }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.reallocated") }}</span>
              <span class="ph-value">{{
                fmt_num(disk.reallocated_sectors)
              }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{ t("power_health.pending") }}</span>
              <span class="ph-value">{{ fmt_num(disk.pending_sectors) }}</span>
            </div>
            <div class="ph-row">
              <span class="ph-label">{{
                t("power_health.uncorrectable")
              }}</span>
              <span class="ph-value">{{
                fmt_num(disk.uncorrectable_sectors)
              }}</span>
            </div>
            <div class="ph-row ph-row-warn">
              <span class="ph-label">{{ t("power_health.warns") }}</span>
              <span class="ph-value">
                <template v-if="disk.warn_reasons.length">
                  <span
                    v-for="reason in disk.warn_reasons"
                    :key="reason"
                    class="ph-warn"
                  >
                    {{ reason }}
                  </span>
                </template>
                <template v-else>{{ t("power_health.no_warns") }}</template>
              </span>
            </div>
          </div>
        </n-card>
      </div>
    </n-spin>

    <n-card class="ph-card ph-card-settings" :bordered="false">
      <div class="ph-card-head">
        <span class="ph-card-title">{{ t("power_health.settings_card") }}</span>
        <n-button
          type="primary"
          :loading="saving"
          :disabled="!dirty"
          @click="save"
        >
          {{ saving ? t("power_health.saving") : t("power_health.save") }}
        </n-button>
      </div>

      <div class="ph-form">
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.enable") }}</span>
          <div class="ph-field-body">
            <n-switch v-model:value="draft.enabled" />
            <span class="ph-hint">{{ t("power_health.enable_hint") }}</span>
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.interval") }}</span>
          <div class="ph-field-body">
            <n-input-number
              v-model:value="draft.interval_secs"
              :min="30"
              :max="3600"
              :step="30"
              style="width: 160px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.ups_enabled") }}</span>
          <div class="ph-field-body">
            <n-switch v-model:value="draft.ups_enabled" />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.ups_name") }}</span>
          <div class="ph-field-body">
            <n-input
              v-model:value="draft.ups_name"
              :placeholder="t('power_health.ups_name_hint')"
              style="max-width: 320px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.disk_enabled") }}</span>
          <div class="ph-field-body">
            <n-switch v-model:value="draft.disk_enabled" />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.disk_device") }}</span>
          <div class="ph-field-body">
            <n-select
              v-model:value="draft.disk_device"
              :options="deviceOptions"
              style="width: 320px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.temp_max") }}</span>
          <div class="ph-field-body">
            <n-input-number
              v-model:value="draft.smart_temp_max_c"
              :min="30"
              :max="90"
              style="width: 160px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.reallocated_max") }}</span>
          <div class="ph-field-body">
            <n-input-number
              v-model:value="draft.smart_reallocated_max"
              :min="0"
              :max="1000"
              style="width: 160px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{ t("power_health.pending_max") }}</span>
          <div class="ph-field-body">
            <n-input-number
              v-model:value="draft.smart_pending_max"
              :min="0"
              :max="1000"
              style="width: 160px"
            />
          </div>
        </div>
        <div class="ph-field">
          <span class="ph-label">{{
            t("power_health.uncorrectable_max")
          }}</span>
          <div class="ph-field-body">
            <n-input-number
              v-model:value="draft.smart_uncorrectable_max"
              :min="0"
              :max="1000"
              style="width: 160px"
            />
          </div>
        </div>
      </div>
    </n-card>

    <n-card class="ph-card" :bordered="false">
      <div class="ph-card-head">
        <span class="ph-card-title">{{ t("power_health.events_card") }}</span>
        <span class="ph-hint">{{ events.length }}</span>
      </div>

      <p v-if="!events.length" class="ph-hint ph-empty-text">
        {{ t("power_health.empty_events") }}
      </p>

      <table v-else class="ph-table">
        <thead>
          <tr>
            <th class="ph-col-time">{{ t("power_health.col_time") }}</th>
            <th class="ph-col-target">{{ t("power_health.col_target") }}</th>
            <th class="ph-col-kind">{{ t("power_health.col_kind") }}</th>
            <th class="ph-col-level">{{ t("power_health.col_level") }}</th>
            <th>{{ t("power_health.col_detail") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(event, index) in events" :key="index">
            <td class="ph-col-time">{{ fmt_time(event.ts) }}</td>
            <td class="ph-col-target">{{ target_label(event.target) }}</td>
            <td class="ph-col-kind ph-mono">{{ event.kind }}</td>
            <td class="ph-col-level">
              <n-tag
                size="small"
                :bordered="false"
                :type="level_type(event.level) as any"
              >
                {{ level_label(event.level) }}
              </n-tag>
            </td>
            <td class="ph-cell-detail">{{ event.detail }}</td>
          </tr>
        </tbody>
      </table>

      <div v-if="events.length" class="ph-list">
        <div v-for="(event, index) in events" :key="index" class="ph-list-row">
          <div class="ph-list-head">
            <span class="ph-list-kind ph-mono">{{ event.kind }}</span>
            <n-tag
              size="small"
              :bordered="false"
              :type="level_type(event.level) as any"
            >
              {{ level_label(event.level) }}
            </n-tag>
          </div>
          <div class="ph-list-detail">{{ event.detail }}</div>
          <div class="ph-list-meta">
            {{ fmt_time(event.ts) }} · {{ target_label(event.target) }}
          </div>
        </div>
      </div>
    </n-card>
  </div>
</template>

<style scoped>
.ph-page {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.ph-page > * {
  flex: 0 0 auto;
}

.ph-alert {
  margin: 0;
}

.ph-summary {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 24px;
  padding: 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
}

.ph-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.ph-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.ph-stat strong {
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.ph-tools {
  font-variant-numeric: normal;
}

.ph-grid {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  gap: 20px;
}

.ph-card-ups {
  grid-column: span 7;
}

.ph-card-disk {
  grid-column: span 5;
}

.ph-card {
  height: auto;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 14px;
}

.ph-card-settings {
  max-width: 760px;
}

.ph-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 16px;
}

.ph-card-title {
  font-size: 15px;
  font-weight: 600;
}

.ph-rows {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ph-row {
  display: flex;
  align-items: baseline;
  gap: 16px;
}

.ph-row .ph-label {
  flex: 0 0 96px;
}

.ph-value {
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
  word-break: break-all;
}

.ph-mono {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
  font-size: 12px;
}

.ph-warn {
  display: block;
  color: var(--hig-danger, #d03050);
}

.ph-empty {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 4px 0 8px;
}

.ph-empty-text {
  margin: 0;
  font-size: 13px;
  line-height: 20px;
}

.ph-hint {
  margin: 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.ph-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ph-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
}

.ph-field-body {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.ph-table {
  width: 100%;
  border-collapse: collapse;
}

.ph-table th {
  height: 36px;
  padding: 0 12px;
  text-align: left;
  font-size: 12px;
  line-height: 18px;
  font-weight: 600;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
}

.ph-table td {
  height: 40px;
  padding: 0 12px;
  font-size: 13px;
  line-height: 20px;
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
}

.ph-table th:first-child,
.ph-table td:first-child {
  padding-left: 0;
}

.ph-table th:last-child,
.ph-table td:last-child {
  padding-right: 0;
}

.ph-col-time {
  width: 180px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.ph-col-target {
  width: 80px;
}

.ph-col-kind {
  width: 200px;
}

.ph-col-level {
  width: 96px;
}

.ph-cell-detail {
  word-break: break-word;
}

.ph-list {
  display: none;
}

@media (max-width: 1000px) {
  .ph-card-ups,
  .ph-card-disk {
    grid-column: span 12;
  }
}

@media (max-width: 900px) {
  .ph-grid {
    gap: 16px;
  }

  .ph-table {
    display: none;
  }

  .ph-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .ph-list-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
  }

  .ph-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .ph-list-kind {
    font-size: 12px;
    line-height: 18px;
  }

  .ph-list-detail {
    font-size: 13px;
    line-height: 20px;
  }

  .ph-list-meta {
    font-size: 12px;
    line-height: 18px;
    color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  }
}

@media (max-width: 640px) {
  .ph-field {
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
  }

  .ph-row {
    flex-direction: column;
    gap: 4px;
  }

  .ph-row .ph-label {
    flex: none;
  }
}
</style>
