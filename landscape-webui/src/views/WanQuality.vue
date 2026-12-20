<script lang="ts" setup>
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  reactive,
  ref,
  watch,
} from "vue";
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
  get_wan_quality,
  probe_wan_quality,
  save_wan_quality,
  type WanQualitySample,
  type WanQualitySnapshot,
  type WanQualityTargetInput,
  type WanQualityTargetView,
} from "@/api/systemWanQuality";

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
const probing = ref(false);
const saving = ref(false);
const loadError = ref("");
const formError = ref("");
const dirty = ref(false);
const applying = ref(false);
const historyId = ref("");
let timer: number | undefined;

const targets = computed(() => snapshot.value.targets);
const enabledTargets = computed(() =>
  targets.value.filter((item) => item.enabled),
);
const historyTarget = computed(
  () =>
    targets.value.find((item) => item.id === historyId.value) ??
    targets.value[0] ??
    null,
);
const historyOptions = computed(() =>
  targets.value.map((item) => ({ label: item.label, value: item.id })),
);
const historyRows = computed(() =>
  (historyTarget.value?.samples ?? []).slice(-20).reverse(),
);
const canProbe = computed(
  () => snapshot.value.probe_available && enabledTargets.value.length > 0,
);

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

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_wan_quality();
    snapshot.value = data;
    if (!silent || !dirty.value) apply_draft(data);
    if (!silent) dirty.value = false;
    if (
      !historyId.value ||
      !data.targets.some((item) => item.id === historyId.value)
    ) {
      historyId.value = data.targets[0]?.id ?? "";
    }
  } catch (err: any) {
    if (!silent)
      loadError.value = error_text(err) || t("wan_quality.load_failed");
  } finally {
    if (!silent) loading.value = false;
  }
}

function apply_draft(data: WanQualitySnapshot) {
  applying.value = true;
  draft.enabled = data.enabled;
  draft.interval_secs = data.interval_secs;
  draft.targets = data.targets.map((item) => ({
    id: item.id,
    label: item.label,
    host: item.host,
    iface: item.iface,
    enabled: item.enabled,
  }));
  nextTick(() => {
    applying.value = false;
    dirty.value = false;
  });
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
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
    if (!dirty.value) apply_draft(data);
    message.success(t("wan_quality.probe_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wan_quality.probe_failed"));
  } finally {
    probing.value = false;
  }
}

function status_type(
  target: WanQualityTargetView,
): "success" | "warning" | "error" | "default" {
  if (!snapshot.value.enabled || !target.enabled) return "default";
  if (target.latest?.loss_pct != null) {
    if (target.latest.loss_pct >= 100) return "error";
    if (target.latest.loss_pct > 0) return "warning";
    return "success";
  }
  return target.last_error ? "error" : "default";
}

function status_label(target: WanQualityTargetView): string {
  if (!snapshot.value.enabled || !target.enabled)
    return t("wan_quality.disabled");
  if (target.latest?.loss_pct != null) {
    if (target.latest.loss_pct >= 100) return t("wan_quality.unreachable");
    if (target.latest.loss_pct > 0) return t("wan_quality.degraded");
    return t("wan_quality.healthy");
  }
  return target.last_error
    ? t("wan_quality.unreachable")
    : t("wan_quality.wait_probe");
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

function bars(target: WanQualityTargetView) {
  const samples = target.samples.slice(-40);
  const values = samples
    .map((item) => item.rtt_avg_ms)
    .filter((item): item is number => item !== null);
  const max = Math.max(...values, 1);
  return samples.map((item: WanQualitySample) => {
    const rtt = item.rtt_avg_ms;
    const height = rtt === null ? 26 : 6 + Math.round((rtt / max) * 18);
    const tone =
      item.loss_pct >= 100
        ? "is-error"
        : item.loss_pct > 0
          ? "is-warn"
          : "is-ok";
    return {
      key: item.ts,
      height,
      tone,
      title: `${format_time(item.ts)} · ${format_loss(item.loss_pct)} · ${format_ms(rtt)}`,
    };
  });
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
        <n-button
          type="primary"
          :loading="probing"
          :disabled="!canProbe"
          @click="probe"
        >
          {{ probing ? t("wan_quality.probing") : t("wan_quality.probe") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="loadError" type="error" class="wq-alert">
      {{ loadError }}
    </n-alert>
    <n-alert v-if="!snapshot.probe_available" type="warning" class="wq-alert">
      {{ t("wan_quality.ping_off") }}
    </n-alert>

    <div class="wq-summary">
      <div class="wq-stat">
        <span class="wq-label">{{ t("wan_quality.enabled") }}</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="snapshot.enabled ? 'success' : 'default'"
        >
          {{ snapshot.enabled ? t("wan_quality.on") : t("wan_quality.off") }}
        </n-tag>
      </div>
      <div class="wq-stat">
        <span class="wq-label">{{ t("wan_quality.interval") }}</span>
        <strong>{{ snapshot.interval_secs }}</strong>
      </div>
      <div class="wq-stat">
        <span class="wq-label">{{ t("wan_quality.targets") }}</span>
        <strong>{{ enabledTargets.length }} / {{ targets.length }}</strong>
      </div>
      <div class="wq-stat">
        <span class="wq-label">{{ t("wan_quality.updated") }}</span>
        <strong>{{
          snapshot.updated_at
            ? format_time(snapshot.updated_at)
            : t("wan_quality.never")
        }}</strong>
      </div>
    </div>

    <n-card class="wq-card" :bordered="false">
      <div class="wq-card-head">
        <span class="wq-card-title">{{ t("wan_quality.targets") }}</span>
        <div class="wq-head-actions">
          <n-button :disabled="draft.targets.length >= 8" @click="add_target">
            {{ t("wan_quality.add_target") }}
          </n-button>
          <n-button type="primary" :loading="saving" @click="save">
            {{ saving ? t("wan_quality.saving") : t("wan_quality.save") }}
          </n-button>
        </div>
      </div>

      <div class="wq-switch-row">
        <div>
          <div class="wq-row-title">{{ t("wan_quality.enabled") }}</div>
          <div class="wq-hint">{{ t("wan_quality.enabled_hint") }}</div>
        </div>
        <n-switch v-model:value="draft.enabled" />
      </div>

      <div class="wq-switch-row">
        <div>
          <div class="wq-row-title">{{ t("wan_quality.interval") }}</div>
          <div class="wq-hint">{{ t("wan_quality.interval_hint") }}</div>
        </div>
        <n-input-number
          v-model:value="draft.interval_secs"
          :min="5"
          :max="300"
          :show-button="false"
          class="wq-interval"
        />
      </div>

      <n-alert v-if="formError" type="error" class="wq-form-error">
        {{ formError }}
      </n-alert>

      <div v-if="draft.targets.length" class="wq-target-list">
        <div
          class="wq-target-edit"
          v-for="(item, index) in draft.targets"
          :key="index"
        >
          <div class="wq-field">
            <span>{{ t("wan_quality.target_name") }}</span>
            <n-input
              v-model:value="item.label"
              :placeholder="t('wan_quality.target_name')"
              maxlength="32"
            />
          </div>
          <div class="wq-field">
            <span>{{ t("wan_quality.target_host") }}</span>
            <n-input
              v-model:value="item.host"
              :placeholder="t('wan_quality.target_host')"
              maxlength="253"
            />
          </div>
          <div class="wq-field">
            <span>{{ t("wan_quality.target_iface") }}</span>
            <n-input
              v-model:value="item.iface"
              :placeholder="t('wan_quality.target_iface_ph')"
            />
          </div>
          <div class="wq-field">
            <span>{{ t("wan_quality.target_actions") }}</span>
            <div class="wq-target-tools">
              <n-switch v-model:value="item.enabled" />
              <n-button quaternary type="error" @click="remove_target(index)">
                {{ t("wan_quality.remove") }}
              </n-button>
            </div>
          </div>
        </div>
      </div>
      <div v-else class="wq-inline-empty">
        <div class="wq-row-title">{{ t("wan_quality.no_targets") }}</div>
        <div class="wq-hint">{{ t("wan_quality.no_targets_hint") }}</div>
        <n-button type="primary" @click="add_target">
          {{ t("wan_quality.add_target") }}
        </n-button>
      </div>
      <div class="wq-hint wq-list-hint">
        {{ t("wan_quality.targets_hint") }}
      </div>
    </n-card>

    <n-spin :show="loading">
      <div v-if="targets.length" class="wq-grid">
        <n-card
          v-for="item in targets"
          :key="item.id"
          class="wq-card wq-result-card"
          :bordered="false"
        >
          <div class="wq-result-head">
            <div class="wq-result-title">
              <strong>{{ item.label }}</strong>
              <span class="wq-host">{{ item.host }}</span>
            </div>
            <n-tag size="small" :bordered="false" :type="status_type(item)">
              {{ status_label(item) }}
            </n-tag>
          </div>
          <div class="wq-meta">
            <span
              >{{ t("wan_quality.target_iface") }} ·
              {{ iface_text(item) }}</span
            >
            <span
              >{{ t("wan_quality.count") }} · {{ item.samples.length }}</span
            >
          </div>

          <div class="wq-kpis">
            <div class="wq-kpi">
              <span class="wq-label">{{ t("wan_quality.latency") }}</span>
              <strong>{{ format_ms(item.latest?.rtt_avg_ms) }}</strong>
            </div>
            <div class="wq-kpi">
              <span class="wq-label">{{ t("wan_quality.loss") }}</span>
              <strong>{{ format_loss(item.latest?.loss_pct) }}</strong>
            </div>
            <div class="wq-kpi">
              <span class="wq-label">{{ t("wan_quality.jitter") }}</span>
              <strong>{{ format_ms(item.latest?.jitter_ms) }}</strong>
            </div>
          </div>

          <div class="wq-trend-head">
            <span class="wq-label">{{ t("wan_quality.trend") }}</span>
            <span class="wq-label"
              >{{ t("wan_quality.latest") }} ·
              {{ format_time(item.latest?.ts) }}</span
            >
          </div>
          <div class="wq-bars" :aria-label="t('wan_quality.trend_hint')">
            <span
              v-for="bar in bars(item)"
              :key="bar.key"
              class="wq-bar"
              :class="bar.tone"
              :style="{ height: `${bar.height}px` }"
              :title="bar.title"
            />
            <span v-if="!item.samples.length" class="wq-bars-empty">—</span>
          </div>
          <div class="wq-hint">{{ t("wan_quality.trend_hint") }}</div>

          <n-alert v-if="item.last_error" type="error" class="wq-target-error">
            {{ t("wan_quality.error") }} · {{ item.last_error }}
          </n-alert>
        </n-card>
      </div>
      <div v-else-if="!loading" class="wq-empty">
        <div class="wq-row-title">{{ t("wan_quality.no_targets") }}</div>
        <div class="wq-hint">{{ t("wan_quality.no_targets_hint") }}</div>
      </div>
    </n-spin>

    <n-card class="wq-card" :bordered="false">
      <div class="wq-card-head">
        <span class="wq-card-title">{{ t("wan_quality.history") }}</span>
        <n-select
          v-if="historyOptions.length"
          v-model:value="historyId"
          :options="historyOptions"
          class="wq-history-select"
        />
      </div>
      <div v-if="historyRows.length" class="wq-table-wrap">
        <table class="wq-table">
          <thead>
            <tr>
              <th>{{ t("wan_quality.time") }}</th>
              <th class="wq-num">{{ t("wan_quality.sent") }}</th>
              <th class="wq-num">{{ t("wan_quality.received") }}</th>
              <th class="wq-num">{{ t("wan_quality.loss") }}</th>
              <th class="wq-num">{{ t("wan_quality.avg") }}</th>
              <th class="wq-num">{{ t("wan_quality.min") }}</th>
              <th class="wq-num">{{ t("wan_quality.max") }}</th>
              <th class="wq-num">{{ t("wan_quality.jitter") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in historyRows" :key="row.ts">
              <td>{{ format_time(row.ts) }}</td>
              <td class="wq-num">{{ row.sent }}</td>
              <td class="wq-num">{{ row.received }}</td>
              <td class="wq-num">{{ format_loss(row.loss_pct) }}</td>
              <td class="wq-num">{{ format_ms(row.rtt_avg_ms) }}</td>
              <td class="wq-num">{{ format_ms(row.rtt_min_ms) }}</td>
              <td class="wq-num">{{ format_ms(row.rtt_max_ms) }}</td>
              <td class="wq-num">{{ format_ms(row.jitter_ms) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="historyRows.length" class="wq-history-list">
        <div v-for="row in historyRows" :key="row.ts" class="wq-hist-item">
          <div class="wq-hist-time">{{ format_time(row.ts) }}</div>
          <div class="wq-hist-grid">
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.sent") }}</span><strong>{{
                row.sent
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.received") }}</span><strong>{{
                row.received
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.loss") }}</span><strong>{{
                format_loss(row.loss_pct)
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.jitter") }}</span><strong>{{
                format_ms(row.jitter_ms)
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.avg") }}</span><strong>{{
                format_ms(row.rtt_avg_ms)
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.min") }}</span><strong>{{
                format_ms(row.rtt_min_ms)
              }}</strong>
            </div>
            <div class="wq-hist-cell">
              <span>{{ t("wan_quality.max") }}</span><strong>{{
                format_ms(row.rtt_max_ms)
              }}</strong>
            </div>
          </div>
        </div>
      </div>
      <div v-else class="wq-hint">{{ t("wan_quality.history_empty") }}</div>
    </n-card>
  </div>
</template>

<style scoped>
.wq-page {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.wq-page > * {
  flex: 0 0 auto;
}

.wq-alert {
  margin: 0;
}

.wq-summary {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 24px;
  padding: 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
}

.wq-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.wq-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-stat strong {
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.wq-card {
  height: auto;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 14px;
}

.wq-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 16px;
}

.wq-card-title {
  font-size: 15px;
  font-weight: 600;
}

.wq-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wq-switch-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.12));
}

.wq-row-title {
  font-size: 13px;
  line-height: 20px;
  font-weight: 500;
}

.wq-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-interval {
  width: 160px;
  flex: 0 0 auto;
}

.wq-form-error {
  margin: 12px 0 0;
}

.wq-target-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin-top: 12px;
}

.wq-target-edit {
  display: grid;
  grid-template-columns: 1.1fr 1.3fr 0.9fr auto;
  align-items: end;
  gap: 12px;
}

.wq-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.wq-field > span {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-target-tools {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 32px;
}

.wq-inline-empty {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
  padding: 16px 0 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.12));
}

.wq-list-hint {
  margin-top: 12px;
}

.wq-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr));
  gap: 16px;
  align-items: start;
}

.wq-result-card {
  max-width: 620px;
}

.wq-result-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.wq-result-title {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wq-result-title strong {
  font-size: 15px;
  line-height: 22px;
  word-break: break-all;
}

.wq-host {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  font-variant-numeric: tabular-nums;
  word-break: break-all;
}

.wq-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-kpis {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  margin-top: 16px;
}

.wq-kpi {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wq-kpi strong {
  font-size: 20px;
  line-height: 26px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wq-trend-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 16px;
}

.wq-bars {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 28px;
  margin-top: 6px;
}

.wq-bars-empty {
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-bar {
  flex: 1 1 0;
  min-width: 2px;
  border-radius: 2px;
}

.wq-bar.is-ok {
  background: var(--n-success-color, #18a058);
}

.wq-bar.is-warn {
  background: var(--n-warning-color, #f0a020);
}

.wq-bar.is-error {
  background: var(--n-error-color, #d03050);
}

.wq-target-error {
  margin: 12px 0 0;
}

.wq-empty {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 40px 0;
}

.wq-history-select {
  width: 220px;
}

.wq-table-wrap {
  overflow-x: auto;
}

.wq-history-list {
  display: none;
}

.wq-hist-item {
  padding: 10px 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
}

.wq-hist-item:first-child {
  border-top: 0;
}

.wq-hist-time {
  margin-bottom: 8px;
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.wq-hist-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
}

.wq-hist-cell {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wq-hist-cell span {
  font-size: 11px;
  line-height: 16px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wq-hist-cell strong {
  font-size: 13px;
  line-height: 20px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wq-table {
  width: 100%;
  min-width: 620px;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.wq-table th {
  height: 36px;
  padding: 0 12px;
  font-size: 12px;
  line-height: 18px;
  font-weight: 500;
  text-align: left;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  white-space: nowrap;
}

.wq-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
  white-space: nowrap;
}

.wq-table th:first-child,
.wq-table td:first-child {
  padding-left: 0;
}

.wq-table th:last-child,
.wq-table td:last-child {
  padding-right: 0;
}

.wq-num {
  text-align: right;
}

@media (max-width: 900px) {
  .wq-target-edit {
    grid-template-columns: 1fr 1fr;
  }

  .wq-target-tools {
    grid-column: 1 / -1;
  }
}

@media (max-width: 640px) {
  .wq-table-wrap {
    display: none;
  }

  .wq-history-list {
    display: block;
  }

  .wq-summary {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .wq-stat {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .wq-card-head {
    align-items: flex-start;
    flex-direction: column;
  }

  .wq-head-actions {
    width: 100%;
    justify-content: flex-end;
  }

  .wq-switch-row {
    align-items: stretch;
    flex-direction: column;
    gap: 8px;
  }

  .wq-switch-row > .n-switch {
    align-self: flex-start;
    flex: 0 0 auto;
    width: 40px;
    min-width: 40px;
  }

  .wq-interval {
    width: 100%;
  }

  .wq-target-edit {
    grid-template-columns: 1fr;
  }

  .wq-grid {
    grid-template-columns: 1fr;
  }

  .wq-kpis {
    grid-template-columns: 1fr;
    gap: 8px;
  }

  .wq-kpi {
    flex-direction: row;
    align-items: baseline;
    justify-content: space-between;
  }

  .wq-history-select {
    width: 100%;
  }
}
</style>
