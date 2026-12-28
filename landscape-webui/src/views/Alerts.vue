<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  ack_all_alerts,
  ack_alert,
  get_alert_settings,
  get_alert_status,
  get_alert_webhook,
  list_alerts,
  save_alert_settings,
  save_alert_webhook,
  silence_alert,
  test_alert_webhook,
  type AlertEvent,
  type AlertList,
  type AlertSeverity,
  type AlertStatus,
  type WebhookView,
} from "@/api/systemAlerts";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NDatePicker,
  NDropdown,
  NInput,
  NInputNumber,
  NPopconfirm,
  NSwitch,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t, locale } = useI18n();
const message = useMessage();

const status = ref<AlertStatus | null>(null);
const list = ref<AlertList>({
  events: [],
  total: 0,
  unacked: 0,
  critical_unacked: 0,
});
const loading = ref(true);
const loadError = ref("");
const busyId = ref("");
const ackingAll = ref(false);
const savingSettings = ref(false);
const savingWebhook = ref(false);
const testingWebhook = ref(false);
const webhook = ref<WebhookView | null>(null);
const hasSecret = ref(false);

const filter = reactive<{
  severity: AlertSeverity | null;
  unacked: boolean;
}>({ severity: null, unacked: false });

const settingsForm = reactive({
  enabled: true,
  disk_threshold_percent: 90,
  cert_warn_days: 30,
});

const windowForm = reactive<{
  enabled: boolean;
  start: number | null;
  end: number | null;
  note: string;
}>({ enabled: false, start: null, end: null, note: "" });

const webhookForm = reactive({
  enabled: false,
  url: "",
  secret: "",
  clear_secret: false,
  timeout_ms: 5000,
  max_retries: 2,
});

const severityOptions = computed(() => [
  { label: t("alerts.filter_all"), value: null },
  { label: t("alerts.severity_info"), value: "info" },
  { label: t("alerts.severity_warning"), value: "warning" },
  { label: t("alerts.severity_critical"), value: "critical" },
]);

const silenceOptions = computed(() => [
  { label: t("alerts.silence_1h"), key: 3600 },
  { label: t("alerts.silence_24h"), key: 86400 },
  { label: t("alerts.silence_7d"), key: 604800 },
]);

const maintenanceState = computed(() => {
  const start = windowForm.start;
  const end = windowForm.end;
  if (!windowForm.enabled || start === null || end === null) return "none";
  const now = Date.now();
  if (now < start) return "upcoming";
  if (now >= end) return "expired";
  return "active";
});

const maintenanceText = computed(() => {
  const start = windowForm.start;
  const end = windowForm.end;
  if (maintenanceState.value === "none") return t("alerts.maintenance_none");
  if (maintenanceState.value === "upcoming")
    return t("alerts.maintenance_upcoming", { time: formatDateTime(start) });
  if (maintenanceState.value === "expired")
    return t("alerts.maintenance_expired", { time: formatDateTime(start) });
  return t("alerts.maintenance_active_short", { time: formatDateTime(end) });
});

const canSaveWindow = computed(() => {
  if (!windowForm.enabled) return true;
  if (windowForm.start === null || windowForm.end === null) return false;
  return (
    windowForm.end > windowForm.start &&
    windowForm.end - windowForm.start <= 7 * 86400 * 1000
  );
});

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function formatDateTime(secs: number | null): string {
  if (!secs) return "—";
  return new Date(secs * 1000).toLocaleString(
    locale.value === "zh" ? "zh-CN" : "en-US",
    { hour12: false },
  );
}

function deliveryLabel(event: AlertEvent): string {
  const value = event.delivery?.status ?? "pending";
  if (value === "sent") return t("alerts.delivery_sent");
  if (value === "skipped") return t("alerts.delivery_skipped");
  if (value === "failed") return t("alerts.delivery_failed");
  if (value === "test") return t("alerts.delivery_test");
  return t("alerts.delivery_pending");
}

function deliveryClass(event: AlertEvent): string {
  return `is-${event.delivery?.status ?? "pending"}`;
}

function isSilenced(event: AlertEvent): boolean {
  return Boolean(
    event.silenced_until && event.silenced_until > Date.now() / 1000,
  );
}

function statusLabel(event: AlertEvent): string {
  /* 恢复是系统自动确认的结果，和「人看过」不是一件事：只说已读会把
   * 「问题好了」读成「有人点过」。恢复优先于静音与已读。 */
  if (event.resolved) return t("alerts.status_resolved");
  if (isSilenced(event))
    return t("alerts.status_silenced_until", {
      time: formatDateTime(event.silenced_until),
    });
  return event.acknowledged
    ? t("alerts.status_read")
    : t("alerts.status_unread");
}

function statusClass(event: AlertEvent): string {
  if (event.resolved) return "is-resolved";
  if (isSilenced(event)) return "is-silenced";
  return event.acknowledged ? "is-read" : "is-unread";
}

function severityClass(event: AlertEvent): string {
  return `is-${event.severity}`;
}

function applySettings(data: {
  enabled: boolean;
  disk_threshold_percent: number;
  cert_warn_days: number;
  maintenance: {
    enabled: boolean;
    start_at: number | null;
    end_at: number | null;
    note: string;
  };
}) {
  settingsForm.enabled = data.enabled;
  settingsForm.disk_threshold_percent = data.disk_threshold_percent;
  settingsForm.cert_warn_days = data.cert_warn_days;
  windowForm.enabled = data.maintenance?.enabled ?? false;
  windowForm.start = data.maintenance?.start_at
    ? data.maintenance.start_at * 1000
    : null;
  windowForm.end = data.maintenance?.end_at
    ? data.maintenance.end_at * 1000
    : null;
  windowForm.note = data.maintenance?.note ?? "";
}

function applyWebhook(data: WebhookView) {
  webhook.value = data;
  hasSecret.value = data.has_secret;
  webhookForm.enabled = data.enabled;
  webhookForm.url = data.url;
  webhookForm.secret = "";
  webhookForm.clear_secret = false;
  webhookForm.timeout_ms = data.timeout_ms || 5000;
  webhookForm.max_retries = data.max_retries ?? 2;
}

async function refreshEvents(silent = false) {
  if (!silent) loading.value = true;
  try {
    const data = await list_alerts({
      limit: 200,
      severity: filter.severity,
      unacked: filter.unacked || null,
    });
    list.value = data;
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function refresh(silent = false) {
  loadError.value = "";
  if (!silent) loading.value = true;
  try {
    const [statusData, listData, settingsData, webhookData] = await Promise.all(
      [
        get_alert_status(),
        list_alerts({
          limit: 200,
          severity: filter.severity,
          unacked: filter.unacked || null,
        }),
        get_alert_settings(),
        get_alert_webhook(),
      ],
    );
    status.value = statusData;
    list.value = listData;
    applySettings(settingsData);
    applyWebhook(webhookData);
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function applyFilter() {
  await refreshEvents();
}

async function acknowledge(event: AlertEvent) {
  busyId.value = event.id;
  try {
    await ack_alert(event.id);
    await refresh(true);
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busyId.value = "";
  }
}

async function acknowledgeAll() {
  ackingAll.value = true;
  try {
    const result = await ack_all_alerts();
    message.success(t("alerts.acked_all", { n: result.acknowledged }));
    await refresh(true);
  } catch (error) {
    message.error(errorText(error));
  } finally {
    ackingAll.value = false;
  }
}

async function silence(event: AlertEvent, seconds: number) {
  busyId.value = event.id;
  try {
    await silence_alert(event.id, seconds);
    await refresh(true);
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busyId.value = "";
  }
}

async function unsilence(event: AlertEvent) {
  await silence(event, 0);
}

async function saveScanSettings() {
  if (!canSaveWindow.value) {
    message.warning(t("alerts.maintenance_order"));
    return;
  }
  if (
    windowForm.enabled &&
    (windowForm.start === null || windowForm.end === null)
  ) {
    message.warning(t("alerts.maintenance_required"));
    return;
  }
  savingSettings.value = true;
  try {
    const data = await save_alert_settings({
      enabled: settingsForm.enabled,
      disk_threshold_percent: settingsForm.disk_threshold_percent,
      cert_warn_days: settingsForm.cert_warn_days,
      maintenance: {
        enabled: windowForm.enabled,
        start_at: windowForm.start ? Math.floor(windowForm.start / 1000) : null,
        end_at: windowForm.end ? Math.floor(windowForm.end / 1000) : null,
        note: windowForm.note,
      },
    });
    applySettings(data);
    status.value = await get_alert_status();
    message.success(t("alerts.saved"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    savingSettings.value = false;
  }
}

async function saveChannel(testAfter = false) {
  if (webhookForm.enabled && !webhookForm.url.trim()) {
    message.warning(t("alerts.webhook_url_ph"));
    return false;
  }
  savingWebhook.value = true;
  try {
    const data = await save_alert_webhook({
      enabled: webhookForm.enabled,
      url: webhookForm.url.trim(),
      secret: webhookForm.secret || undefined,
      timeout_ms: webhookForm.timeout_ms,
      max_retries: webhookForm.max_retries,
      clear_secret: webhookForm.clear_secret,
    });
    applyWebhook(data);
    status.value = await get_alert_status();
    message.success(t("alerts.saved"));
    if (testAfter) await runWebhookTest();
    return true;
  } catch (error) {
    message.error(errorText(error));
    return false;
  } finally {
    savingWebhook.value = false;
  }
}

async function runWebhookTest() {
  testingWebhook.value = true;
  try {
    const result = await test_alert_webhook();
    if (result.ok)
      message.success(t("alerts.webhook_test_ok", { n: result.attempts }));
    else message.error(t("alerts.webhook_test_fail", { error: result.error }));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    testingWebhook.value = false;
  }
}

onMounted(() => refresh());
</script>

<template>
  <div class="pg">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("alerts.title") }}</h1>
        <div class="pg-lede">{{ t("alerts.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh()" />
    </div>

    <div v-if="loadError" class="al-alert">{{ loadError }}</div>

    <div v-if="status?.maintenance_active" class="al-maint-banner">
      <strong>{{ t("alerts.maintenance_active") }}</strong>
      <span>{{
        t("alerts.maintenance_until", {
          time: formatDateTime(status.maintenance_until),
        })
      }}</span>
      <span class="al-muted">{{ t("alerts.maintenance_note") }}</span>
    </div>

    <div class="al-summary">
      <div class="pg-card al-sum-card">
        <span>{{ t("alerts.summary_total") }}</span>
        <strong>{{ status?.total ?? list.total }}</strong>
      </div>
      <div class="pg-card al-sum-card is-warn">
        <span>{{ t("alerts.summary_unacked") }}</span>
        <strong>{{ status?.unacked ?? list.unacked }}</strong>
      </div>
      <div class="pg-card al-sum-card is-danger">
        <span>{{ t("alerts.summary_critical") }}</span>
        <strong>{{ status?.critical_unacked ?? list.critical_unacked }}</strong>
      </div>
    </div>

    <section class="pg-card al-events">
      <div class="al-card-head">
        <div>
          <strong>{{ t("alerts.list_title") }}</strong>
          <span class="al-sub">{{ t("alerts.list_desc") }}</span>
        </div>
        <span class="al-count">{{ t("alerts.count", { n: list.total }) }}</span>
      </div>

      <div class="al-filters">
        <div class="al-segments">
          <n-button
            v-for="option in severityOptions"
            :key="String(option.value)"
            size="tiny"
            :type="filter.severity === option.value ? 'primary' : 'default'"
            :tertiary="filter.severity !== option.value"
            @click="
              filter.severity = option.value as AlertSeverity | null;
              applyFilter();
            "
            >{{ option.label }}</n-button
          >
        </div>
        <label class="al-toggle">
          <n-switch
            v-model:value="filter.unacked"
            size="small"
            @update:value="applyFilter()"
          />
          <span>{{ t("alerts.filter_unacked") }}</span>
        </label>
        <n-popconfirm @positive-click="acknowledgeAll">
          <template #trigger>
            <n-button
              size="tiny"
              :loading="ackingAll"
              :disabled="!list.unacked"
              >{{ t("alerts.ack_all") }}</n-button
            >
          </template>
          {{ t("alerts.ack_all_confirm") }}
        </n-popconfirm>
      </div>

      <div v-if="loading" class="al-empty">{{ t("alerts.loading") }}</div>
      <div v-else-if="list.events.length === 0" class="al-empty">
        {{ t("alerts.empty") }}
      </div>

      <div v-else class="al-table">
        <div class="al-row al-head">
          <span>{{ t("alerts.col_time") }}</span>
          <span>{{ t("alerts.col_event") }}</span>
          <span>{{ t("alerts.col_source") }}</span>
          <span class="num">{{ t("alerts.col_count") }}</span>
          <span>{{ t("alerts.col_status") }}</span>
          <span class="act">{{ t("alerts.col_actions") }}</span>
        </div>
        <div
          v-for="event in list.events"
          :key="event.id"
          class="al-row"
          :class="{ 'is-unread-row': !event.acknowledged }"
        >
          <div class="al-time">
            <span>{{ formatDateTime(event.last_at) }}</span>
            <span class="al-delivery" :class="deliveryClass(event)">{{
              deliveryLabel(event)
            }}</span>
          </div>
          <div class="al-main">
            <span class="al-sev" :class="severityClass(event)">{{
              t(`alerts.severity_${event.severity}`)
            }}</span>
            <strong>{{ event.title }}</strong>
            <span v-if="event.detail" class="al-detail" :title="event.detail">{{
              event.detail
            }}</span>
            <span class="al-kind">{{ event.kind }}</span>
          </div>
          <div class="al-source" :title="event.source">{{ event.source }}</div>
          <div class="al-count-cell num">{{ event.count }}</div>
          <div class="al-status" :class="statusClass(event)">
            {{ statusLabel(event) }}
          </div>
          <div class="al-actions">
            <n-button
              v-if="!event.acknowledged"
              size="tiny"
              tertiary
              :loading="busyId === event.id"
              @click="acknowledge(event)"
              >{{ t("alerts.ack") }}</n-button
            >
            <n-button
              v-if="isSilenced(event)"
              size="tiny"
              tertiary
              :loading="busyId === event.id"
              @click="unsilence(event)"
              >{{ t("alerts.unsilence") }}</n-button
            >
            <n-dropdown
              v-else
              trigger="click"
              :options="silenceOptions"
              @select="(key) => silence(event, Number(key))"
            >
              <n-button size="tiny" tertiary>{{
                t("alerts.silence")
              }}</n-button>
            </n-dropdown>
          </div>
          <div v-if="event.delivery?.last_error" class="al-error">
            {{ event.delivery.last_error }}
          </div>
        </div>
      </div>
    </section>

    <section class="pg-card al-settings">
      <div class="al-card-head">
        <div>
          <strong>{{ t("alerts.channel_title") }}</strong>
          <span class="al-sub">{{ t("alerts.channel_desc") }}</span>
        </div>
      </div>
      <div class="al-form">
        <div class="al-field al-switch">
          <span>{{ t("alerts.webhook_enabled") }}</span>
          <n-switch v-model:value="webhookForm.enabled" size="small" />
        </div>
        <label class="al-field al-field-wide">
          <span>{{ t("alerts.webhook_url") }}</span>
          <n-input
            v-model:value="webhookForm.url"
            :maxlength="512"
            :placeholder="t('alerts.webhook_url_ph')"
          />
        </label>
        <label class="al-field">
          <span>{{ t("alerts.webhook_secret") }}</span>
          <n-input
            v-model:value="webhookForm.secret"
            type="password"
            show-password-on="click"
            :maxlength="128"
            :placeholder="
              hasSecret
                ? t('alerts.webhook_secret_ph')
                : t('alerts.webhook_secret')
            "
          />
        </label>
        <label class="al-field">
          <span>{{ t("alerts.webhook_timeout") }}</span>
          <n-input-number
            v-model:value="webhookForm.timeout_ms"
            :min="1000"
            :max="15000"
            :step="500"
            :show-button="false"
          />
        </label>
        <label class="al-field">
          <span>{{ t("alerts.webhook_retries") }}</span>
          <n-input-number
            v-model:value="webhookForm.max_retries"
            :min="0"
            :max="3"
            :show-button="false"
          />
        </label>
        <div v-if="hasSecret" class="al-field al-check">
          <span>{{ t("alerts.webhook_secret_set") }}</span>
          <label class="al-inline">
            <n-switch v-model:value="webhookForm.clear_secret" size="small" />
            <span>{{ t("alerts.webhook_clear_secret") }}</span>
          </label>
        </div>
        <div class="al-form-actions">
          <n-button
            size="small"
            :loading="savingWebhook"
            @click="saveChannel(false)"
            >{{ t("alerts.webhook_save") }}</n-button
          >
          <n-button
            size="small"
            type="primary"
            :loading="testingWebhook"
            :disabled="!webhookForm.url"
            @click="saveChannel(true)"
            >{{
              testingWebhook
                ? t("alerts.webhook_testing")
                : t("alerts.webhook_test")
            }}</n-button
          >
        </div>
      </div>
      <div class="al-hint">{{ t("alerts.channel_off_note") }}</div>
    </section>

    <section class="pg-card al-settings">
      <div class="al-card-head">
        <div>
          <strong>{{ t("alerts.scan_title") }}</strong>
          <span class="al-sub">{{ t("alerts.scan_desc") }}</span>
        </div>
      </div>
      <div class="al-form">
        <div class="al-field al-switch">
          <span>{{ t("alerts.scan_enabled") }}</span>
          <n-switch v-model:value="settingsForm.enabled" size="small" />
        </div>
        <label class="al-field">
          <span>{{ t("alerts.disk_threshold") }}</span>
          <n-input-number
            v-model:value="settingsForm.disk_threshold_percent"
            :min="50"
            :max="99"
            :show-button="false"
          />
        </label>
        <label class="al-field">
          <span>{{ t("alerts.cert_warn_days") }}</span>
          <n-input-number
            v-model:value="settingsForm.cert_warn_days"
            :min="1"
            :max="3650"
            :show-button="false"
          />
        </label>
      </div>
    </section>

    <section class="pg-card al-settings">
      <div class="al-card-head">
        <div>
          <strong>{{ t("alerts.maintenance_title") }}</strong>
          <span class="al-sub">{{ t("alerts.maintenance_desc") }}</span>
        </div>
        <span class="al-maint-state">{{ maintenanceText }}</span>
      </div>
      <div class="al-form">
        <div class="al-field al-switch">
          <span>{{ t("alerts.maintenance_enabled") }}</span>
          <n-switch v-model:value="windowForm.enabled" size="small" />
        </div>
        <label class="al-field">
          <span>{{ t("alerts.maintenance_start") }}</span>
          <n-date-picker
            v-model:value="windowForm.start"
            type="datetime"
            clearable
            :disabled="!windowForm.enabled"
          />
        </label>
        <label class="al-field">
          <span>{{ t("alerts.maintenance_end") }}</span>
          <n-date-picker
            v-model:value="windowForm.end"
            type="datetime"
            clearable
            :disabled="!windowForm.enabled"
          />
        </label>
        <label class="al-field al-field-wide">
          <span>{{ t("alerts.maintenance_note_label") }}</span>
          <n-input
            v-model:value="windowForm.note"
            :maxlength="120"
            :placeholder="t('alerts.maintenance_note_ph')"
          />
        </label>
        <div class="al-form-actions">
          <n-button
            size="small"
            type="primary"
            :loading="savingSettings"
            :disabled="!canSaveWindow"
            @click="saveScanSettings()"
            >{{ t("alerts.maintenance_save") }}</n-button
          >
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.al-alert {
  padding: 10px 14px;
  border: 1px solid
    color-mix(in srgb, var(--hig-danger) 40%, var(--hig-separator));
  border-radius: 8px;
  background: color-mix(in srgb, var(--hig-danger) 8%, var(--hig-card));
  color: var(--hig-danger);
  font-size: 12px;
  line-height: 18px;
}

.al-maint-banner {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 12px;
  padding: 10px 14px;
  border: 1px solid
    color-mix(in srgb, var(--hig-warn) 40%, var(--hig-separator));
  border-radius: 8px;
  background: color-mix(in srgb, var(--hig-warn) 8%, var(--hig-card));
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
}

.al-maint-banner strong {
  color: var(--hig-warn);
  font-weight: 600;
}

.al-muted {
  color: var(--hig-text3);
}

.al-summary {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}

.al-sum-card {
  display: grid;
  gap: 4px;
  padding: 12px 16px;
}

.al-sum-card span {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.al-sum-card strong {
  font-size: 22px;
  line-height: 28px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  color: var(--hig-text);
}

.al-sum-card.is-warn strong {
  color: var(--hig-warn);
}

.al-sum-card.is-danger strong {
  color: var(--hig-danger);
}

.al-events,
.al-settings {
  padding: 16px 20px;
}

.al-card-head {
  display: flex;
  align-items: baseline;
  gap: 12px;
  min-width: 0;
}

.al-card-head strong {
  font-size: 14px;
  line-height: 20px;
  color: var(--hig-text);
}

.al-sub {
  margin-left: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.al-count,
.al-maint-state {
  margin-left: auto;
  flex: none;
  max-width: 46%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: var(--hig-text3);
}

.al-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 16px;
  padding: 12px 0 8px;
}

.al-segments {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.al-toggle {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--hig-text2);
}

.al-empty {
  padding: 28px 0;
  text-align: center;
  color: var(--hig-text3);
  font-size: 13px;
}

.al-table {
  display: grid;
  border-top: 1px solid var(--hig-separator);
}

.al-row {
  display: grid;
  grid-template-columns:
    minmax(0, 150px) minmax(0, 1fr) minmax(0, 110px) 56px minmax(0, 120px)
    minmax(0, 208px);
  column-gap: 12px;
  align-items: start;
  padding: 10px 0;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 13px;
  line-height: 20px;
}

.al-row:last-child {
  border-bottom: none;
}

.al-head {
  padding: 8px 0;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 500;
}

.al-head > span {
  padding-left: 4px;
}

.al-time {
  display: grid;
  gap: 2px;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  color: var(--hig-text2);
}

.al-delivery {
  font-family: var(--hig-font-sans);
  font-size: 11px;
  color: var(--hig-text3);
}

.al-delivery.is-sent {
  color: var(--hig-ok);
}

.al-delivery.is-failed {
  color: var(--hig-danger);
}

.al-delivery.is-skipped {
  color: var(--hig-text3);
}

.al-main {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 8px;
  min-width: 0;
}

.al-main strong {
  font-size: 13px;
  font-weight: 500;
  color: var(--hig-text);
}

.al-sev {
  padding: 0 6px;
  border-radius: 4px;
  font-size: 11px;
  line-height: 18px;
  background: color-mix(in srgb, var(--hig-text3) 12%, transparent);
  color: var(--hig-text3);
}

.al-sev.is-warning {
  background: color-mix(in srgb, var(--hig-warn) 16%, transparent);
  color: var(--hig-warn);
}

.al-sev.is-critical {
  background: color-mix(in srgb, var(--hig-danger) 16%, transparent);
  color: var(--hig-danger);
}

.al-sev.is-info {
  background: color-mix(in srgb, var(--hig-accent) 14%, transparent);
  color: var(--hig-accent);
}

.al-detail {
  flex-basis: 100%;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.al-kind {
  font-family: var(--hig-font-mono);
  font-size: 11px;
  color: var(--hig-text3);
}

.al-source {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  color: var(--hig-text2);
}

.al-count-cell {
  font-variant-numeric: tabular-nums;
  color: var(--hig-text2);
}

.al-status {
  font-size: 12px;
  color: var(--hig-text3);
}

.al-status.is-unread {
  color: var(--hig-accent);
}

.al-status.is-silenced {
  color: var(--hig-warn);
}

/* 恢复是系统自动确认的结论，颜色要与「已读」分开：灰说「看过了」，绿说「问题没了」。 */
.al-status.is-resolved {
  color: var(--hig-ok);
}

.al-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
}

.al-error {
  grid-column: 2 / -1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--hig-danger);
}

.al-form {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 14px 16px;
  align-items: end;
  padding: 14px 0 4px;
}

.al-field {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.al-field > span {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.al-field-wide {
  grid-column: span 2;
}

.al-switch {
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
}

.al-check {
  align-content: start;
}

.al-inline {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--hig-text2);
}

.al-form-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
  grid-column: 1 / -1;
}

.al-hint {
  padding-top: 10px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

@media (max-width: 1180px) {
  .al-row {
    grid-template-columns:
      minmax(0, 130px) minmax(0, 1fr) minmax(0, 96px) 48px minmax(0, 112px)
      minmax(0, 184px);
  }
}

@media (max-width: 900px) {
  .al-row {
    grid-template-columns: minmax(0, 120px) minmax(0, 1fr) 48px minmax(
        0,
        112px
      );
  }

  .al-head > span:nth-child(3),
  .al-head > span:nth-child(6),
  .al-source,
  .al-actions {
    display: none;
  }

  .al-row {
    grid-template-areas:
      "time main count status"
      ". actions actions actions";
  }

  .al-time {
    grid-area: time;
  }

  .al-main {
    grid-area: main;
  }

  .al-count-cell {
    grid-area: count;
  }

  .al-status {
    grid-area: status;
  }

  .al-actions {
    display: flex;
    grid-area: actions;
    justify-content: flex-start;
    padding-top: 4px;
  }

  .al-error {
    grid-area: auto;
    grid-column: 1 / -1;
  }

  .al-form {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .al-field-wide {
    grid-column: 1 / -1;
  }
}

@media (max-width: 760px) {
  .al-events,
  .al-settings {
    padding: 14px 16px;
  }

  .al-summary {
    gap: 8px;
  }

  .al-sum-card {
    padding: 10px 12px;
  }

  .al-sum-card strong {
    font-size: 20px;
  }

  .al-sub,
  .al-count {
    display: none;
  }

  .al-maint-state {
    max-width: 50%;
    font-size: 11px;
  }

  .al-table {
    border-top: none;
    gap: 10px;
    padding-top: 10px;
  }

  .al-table .al-head {
    display: none;
  }

  .al-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "main main"
      "time count"
      "status status"
      "actions actions";
    row-gap: 6px;
    padding: 12px;
    border: 1px solid var(--hig-separator);
    border-radius: 8px;
    background: var(--hig-card);
  }

  .al-main strong {
    font-size: 14px;
  }

  .al-time {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .al-count-cell {
    justify-self: end;
    font-size: 12px;
    color: var(--hig-text3);
  }

  .al-count-cell::before {
    content: "×";
    padding-right: 2px;
  }

  .al-status {
    padding-top: 2px;
  }

  .al-actions {
    justify-content: flex-start;
  }

  .al-form {
    grid-template-columns: minmax(0, 1fr);
  }

  .al-field-wide {
    grid-column: 1;
  }

  .al-form-actions {
    justify-content: flex-start;
  }
}

@media (max-width: 420px) {
  .al-summary {
    grid-template-columns: minmax(0, 1fr);
  }

  .al-sum-card {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }

  .al-filters {
    align-items: stretch;
    flex-direction: column;
  }

  .al-toggle {
    min-height: 32px;
  }

  .al-maint-banner {
    display: grid;
    gap: 2px;
  }
}
</style>
