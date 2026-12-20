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
  useDialog,
  useMessage,
} from "naive-ui";

import {
  force_failback_wan_failover,
  get_wan_failover,
  probe_wan_failover,
  save_wan_failover,
  type WanFailoverConfigInput,
  type WanFailoverLinkView,
  type WanFailoverSnapshot,
  type WanFailoverState,
} from "@/api/systemWanFailover";
import { get_all_wan_links } from "@/api/services/wan_link";

interface Draft {
  enabled: boolean;
  primary_link_id: string | null;
  standby_link_ids: string[];
  check_interval_secs: number | null;
  failure_rounds: number | null;
  recovery_rounds: number | null;
  failback_hold_secs: number | null;
  sticky_idle_secs: number | null;
  max_loss_pct: number | null;
  max_rtt_ms: number | null;
  probe_host: string;
}

interface LinkOption {
  label: string;
  value: string;
}

const { t, locale } = useI18n();
const message = useMessage();
const dialog = useDialog();

const empty_snapshot = (): WanFailoverSnapshot => ({
  enabled: false,
  primary_link_id: null,
  standby_link_ids: [],
  check_interval_secs: 10,
  failure_rounds: 3,
  recovery_rounds: 3,
  failback_hold_secs: 300,
  sticky_idle_secs: 60,
  max_loss_pct: 20,
  max_rtt_ms: 0,
  probe_host: "1.1.1.1",
  active_link_id: null,
  state: "disabled",
  state_label: "",
  state_reason: "",
  state_since: null,
  last_switch_ts: null,
  last_switch_reason: null,
  active_sessions: null,
  sticky_state: "unknown",
  probe_available: false,
  links: [],
  events: [],
});

const snapshot = ref<WanFailoverSnapshot>(empty_snapshot());
const draft = reactive<Draft>({
  enabled: false,
  primary_link_id: null,
  standby_link_ids: [],
  check_interval_secs: 10,
  failure_rounds: 3,
  recovery_rounds: 3,
  failback_hold_secs: 300,
  sticky_idle_secs: 60,
  max_loss_pct: 20,
  max_rtt_ms: 0,
  probe_host: "1.1.1.1",
});
const link_options = ref<LinkOption[]>([]);
const loading = ref(false);
const probing = ref(false);
const saving = ref(false);
const forcing = ref(false);
const loadError = ref("");
const formError = ref("");
const dirty = ref(false);
const applying = ref(false);
let timer: number | undefined;

const primary_options = computed(() => link_options.value);
const standby_options = computed(() =>
  link_options.value.filter((item) => item.value !== draft.primary_link_id),
);
const can_probe = computed(
  () => snapshot.value.probe_available && snapshot.value.enabled,
);
const active_link = computed(
  () =>
    snapshot.value.links.find(
      (item) => item.link_id === snapshot.value.active_link_id,
    ) ?? null,
);
const can_force_failback = computed(
  () =>
    snapshot.value.enabled &&
    snapshot.value.sticky_state === "busy" &&
    snapshot.value.state === "waiting_idle",
);
const state_type = computed<
  "default" | "success" | "warning" | "error" | "info"
>(() => {
  switch (snapshot.value.state) {
    case "normal":
      return "success";
    case "failover":
    case "waiting_primary":
    case "waiting_idle":
      return "warning";
    case "degraded":
    case "both_down":
    case "error":
      return "error";
    case "disabled":
      return "default";
    default:
      return "info";
  }
});
const state_text = computed(() => state_label(snapshot.value.state));
const active_count = computed(() => snapshot.value.links.length);
const current_export = computed(() => {
  if (!active_link.value) return "—";
  return (
    active_link.value.name ||
    active_link.value.iface ||
    active_link.value.link_id
  );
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
  load_links();
  timer = window.setInterval(() => {
    if (!document.hidden) load(true);
  }, 20000);
});

onUnmounted(() => {
  if (timer !== undefined) window.clearInterval(timer);
});

async function load_links() {
  try {
    const links = await get_all_wan_links();
    link_options.value = links.map((item) => ({
      value: item.id,
      label: item.name || item.attach_iface_name || item.id,
    }));
  } catch {
    link_options.value = [];
  }
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_wan_failover();
    snapshot.value = data;
    if (!silent || !dirty.value) apply_draft(data);
  } catch (err: any) {
    if (!silent)
      loadError.value = error_text(err) || t("wan_failover.load_failed");
  } finally {
    if (!silent) loading.value = false;
  }
}

function apply_draft(data: WanFailoverSnapshot) {
  applying.value = true;
  draft.enabled = data.enabled;
  draft.primary_link_id = data.primary_link_id;
  draft.standby_link_ids = [...data.standby_link_ids];
  draft.check_interval_secs = data.check_interval_secs;
  draft.failure_rounds = data.failure_rounds;
  draft.recovery_rounds = data.recovery_rounds;
  draft.failback_hold_secs = data.failback_hold_secs;
  draft.sticky_idle_secs = data.sticky_idle_secs;
  draft.max_loss_pct = data.max_loss_pct;
  draft.max_rtt_ms = data.max_rtt_ms;
  draft.probe_host = data.probe_host;
  nextTick(() => {
    applying.value = false;
    dirty.value = false;
  });
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function number_in(value: number | null, min: number, max: number): boolean {
  return (
    value !== null &&
    Number.isFinite(value) &&
    Number.isInteger(value) &&
    value >= min &&
    value <= max
  );
}

function validate(): boolean {
  formError.value = "";
  if (!number_in(draft.check_interval_secs, 5, 60)) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (!number_in(draft.failure_rounds, 1, 10)) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (!number_in(draft.recovery_rounds, 1, 10)) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (!number_in(draft.failback_hold_secs, 30, 3600)) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (!number_in(draft.sticky_idle_secs, 0, 600)) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (
    draft.max_loss_pct === null ||
    !Number.isFinite(draft.max_loss_pct) ||
    draft.max_loss_pct < 0 ||
    draft.max_loss_pct > 100
  ) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (
    draft.max_rtt_ms === null ||
    !Number.isFinite(draft.max_rtt_ms) ||
    draft.max_rtt_ms < 0 ||
    draft.max_rtt_ms > 5000
  ) {
    formError.value = t("wan_failover.invalid_number");
    return false;
  }
  if (!/^[A-Za-z0-9._:-]{1,253}$/.test(draft.probe_host.trim())) {
    formError.value = t("wan_failover.invalid_host");
    return false;
  }
  if (draft.enabled && !draft.primary_link_id) {
    formError.value = t("wan_failover.invalid_primary");
    return false;
  }
  if (draft.standby_link_ids.length > 4) {
    formError.value = t("wan_failover.invalid_standby");
    return false;
  }
  if (
    draft.primary_link_id &&
    draft.standby_link_ids.includes(draft.primary_link_id)
  ) {
    formError.value = t("wan_failover.invalid_standby");
    return false;
  }
  return true;
}

async function save() {
  if (!validate()) return;
  saving.value = true;
  try {
    const payload: WanFailoverConfigInput = {
      enabled: draft.enabled,
      primary_link_id: draft.primary_link_id || null,
      standby_link_ids: draft.standby_link_ids,
      check_interval_secs: draft.check_interval_secs as number,
      failure_rounds: draft.failure_rounds as number,
      recovery_rounds: draft.recovery_rounds as number,
      failback_hold_secs: draft.failback_hold_secs as number,
      sticky_idle_secs: draft.sticky_idle_secs as number,
      max_loss_pct: draft.max_loss_pct as number,
      max_rtt_ms: draft.max_rtt_ms as number,
      probe_host: draft.probe_host.trim(),
    };
    const data = await save_wan_failover(payload);
    snapshot.value = data;
    apply_draft(data);
    message.success(t("wan_failover.save_ok"));
  } catch (err: any) {
    formError.value = error_text(err) || t("wan_failover.save_failed");
  } finally {
    saving.value = false;
  }
}

async function probe() {
  if (!can_probe.value) return;
  probing.value = true;
  try {
    const data = await probe_wan_failover();
    snapshot.value = data;
    if (!dirty.value) apply_draft(data);
    message.success(t("wan_failover.probe_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wan_failover.probe_failed"));
  } finally {
    probing.value = false;
  }
}

function force_failback() {
  if (!can_force_failback.value) return;
  dialog.warning({
    title: t("wan_failover.force_failback"),
    content: t("wan_failover.force_failback_confirm"),
    positiveText: t("wan_failover.force_failback"),
    negativeText: t("wan_failover.cancel"),
    onPositiveClick: async () => {
      forcing.value = true;
      try {
        const data = await force_failback_wan_failover();
        snapshot.value = data;
        apply_draft(data);
        message.success(t("wan_failover.force_failback_ok"));
      } catch (err: any) {
        message.error(
          error_text(err) || t("wan_failover.force_failback_failed"),
        );
      } finally {
        forcing.value = false;
      }
    },
  });
}

function state_label(state: WanFailoverState): string {
  return t(`wan_failover.state_${state}`);
}

function health_type(
  link: WanFailoverLinkView,
): "success" | "error" | "default" {
  if (link.healthy === true) return "success";
  if (link.healthy === false) return "error";
  return "default";
}

function health_label(link: WanFailoverLinkView): string {
  if (link.healthy === true) return t("wan_failover.healthy");
  if (link.healthy === false) return t("wan_failover.unhealthy");
  return t("wan_failover.waiting_probe");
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
  return `${value.toFixed(1)} ${t("wan_failover.ms")}`;
}

function format_loss(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(1)}%`;
}

function link_name(item: WanFailoverLinkView): string {
  return item.name || item.iface || item.link_id;
}

function event_flow(event: {
  from_link: string | null;
  to_link: string | null;
}) {
  const from = event.from_link
    ? event.from_link.slice(0, 8)
    : t("wan_failover.never");
  const to = event.to_link ? event.to_link.slice(0, 8) : "—";
  return `${from} → ${to}`;
}
</script>

<template>
  <div class="pg-page wf-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wan_failover.title") }}</h1>
        <div class="pg-lede">{{ t("wan_failover.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading || probing" @click="load()">
          {{ t("wan_failover.refresh") }}
        </n-button>
        <n-button
          type="primary"
          :loading="probing"
          :disabled="!can_probe"
          @click="probe"
        >
          {{ probing ? t("wan_failover.probing") : t("wan_failover.probe") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="loadError" type="error" class="wf-alert">
      {{ loadError }}
    </n-alert>
    <n-alert v-if="!snapshot.probe_available" type="warning" class="wf-alert">
      {{ t("wan_failover.ping_off") }}
    </n-alert>

    <div class="wf-summary">
      <div class="wf-stat">
        <span class="wf-label">{{ t("wan_failover.current_export") }}</span>
        <strong>{{ current_export }}</strong>
      </div>
      <div class="wf-stat">
        <span class="wf-label">{{ t("wan_failover.state") }}</span>
        <div class="wf-state">
          <n-tag size="small" :bordered="false" :type="state_type">
            {{ state_text }}
          </n-tag>
          <span v-if="snapshot.state_reason" class="wf-reason">
            {{ snapshot.state_reason }}
          </span>
        </div>
      </div>
      <div class="wf-stat">
        <span class="wf-label">{{ t("wan_failover.active_sessions") }}</span>
        <strong>
          {{
            snapshot.active_sessions === null
              ? t("wan_failover.unknown")
              : snapshot.active_sessions
          }}
        </strong>
      </div>
      <div class="wf-stat">
        <span class="wf-label">{{ t("wan_failover.last_switch") }}</span>
        <strong>{{ format_time(snapshot.last_switch_ts) }}</strong>
      </div>
    </div>

    <n-card class="wf-card" :bordered="false">
      <div class="wf-card-head">
        <span class="wf-card-title">{{ t("wan_failover.policy") }}</span>
        <div class="wf-head-actions">
          <n-button
            v-if="can_force_failback"
            quaternary
            type="warning"
            :loading="forcing"
            @click="force_failback"
          >
            {{ t("wan_failover.force_failback") }}
          </n-button>
          <n-button type="primary" :loading="saving" @click="save">
            {{ saving ? t("wan_failover.saving") : t("wan_failover.save") }}
          </n-button>
        </div>
      </div>

      <div class="wf-switch-row">
        <div>
          <div class="wf-row-title">{{ t("wan_failover.enabled") }}</div>
          <div class="wf-hint">{{ t("wan_failover.enabled_hint") }}</div>
        </div>
        <n-switch v-model:value="draft.enabled" />
      </div>

      <div v-if="!link_options.length" class="wf-inline-empty">
        <div class="wf-row-title">{{ t("wan_failover.no_links") }}</div>
        <div class="wf-hint">{{ t("wan_failover.no_links_hint") }}</div>
      </div>

      <div v-else class="wf-form-grid">
        <div class="wf-field">
          <span>{{ t("wan_failover.primary") }}</span>
          <n-select
            v-model:value="draft.primary_link_id"
            :options="primary_options"
            :placeholder="t('wan_failover.primary_ph')"
            clearable
          />
        </div>
        <div class="wf-field wf-span-2">
          <span>{{ t("wan_failover.standby") }}</span>
          <n-select
            v-model:value="draft.standby_link_ids"
            :options="standby_options"
            :placeholder="t('wan_failover.standby_ph')"
            multiple
          />
        </div>

        <div class="wf-field">
          <span>{{ t("wan_failover.interval") }}</span>
          <n-input-number
            v-model:value="draft.check_interval_secs"
            :min="5"
            :max="60"
            :show-button="false"
          >
            <template #suffix>{{ t("wan_failover.interval_unit") }}</template>
          </n-input-number>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.failure_rounds") }}</span>
          <n-input-number
            v-model:value="draft.failure_rounds"
            :min="1"
            :max="10"
            :show-button="false"
          />
          <div class="wf-hint">{{ t("wan_failover.failure_rounds_hint") }}</div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.recovery_rounds") }}</span>
          <n-input-number
            v-model:value="draft.recovery_rounds"
            :min="1"
            :max="10"
            :show-button="false"
          />
          <div class="wf-hint">
            {{ t("wan_failover.recovery_rounds_hint") }}
          </div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.failback_hold") }}</span>
          <n-input-number
            v-model:value="draft.failback_hold_secs"
            :min="30"
            :max="3600"
            :show-button="false"
          >
            <template #suffix>{{ t("wan_failover.interval_unit") }}</template>
          </n-input-number>
          <div class="wf-hint">{{ t("wan_failover.failback_hold_hint") }}</div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.sticky") }}</span>
          <n-input-number
            v-model:value="draft.sticky_idle_secs"
            :min="0"
            :max="600"
            :show-button="false"
          >
            <template #suffix>{{ t("wan_failover.interval_unit") }}</template>
          </n-input-number>
          <div class="wf-hint">{{ t("wan_failover.sticky_hint") }}</div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.max_loss") }}</span>
          <n-input-number
            v-model:value="draft.max_loss_pct"
            :min="0"
            :max="100"
            :show-button="false"
          >
            <template #suffix>%</template>
          </n-input-number>
          <div class="wf-hint">{{ t("wan_failover.max_loss_hint") }}</div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.max_rtt") }}</span>
          <n-input-number
            v-model:value="draft.max_rtt_ms"
            :min="0"
            :max="5000"
            :show-button="false"
          >
            <template #suffix>{{ t("wan_failover.ms") }}</template>
          </n-input-number>
          <div class="wf-hint">{{ t("wan_failover.max_rtt_hint") }}</div>
        </div>
        <div class="wf-field">
          <span>{{ t("wan_failover.probe_host") }}</span>
          <n-input v-model:value="draft.probe_host" maxlength="253" />
          <div class="wf-hint">{{ t("wan_failover.probe_host_hint") }}</div>
        </div>
      </div>

      <n-alert v-if="formError" type="error" class="wf-form-error">
        {{ formError }}
      </n-alert>
    </n-card>

    <n-spin :show="loading">
      <div v-if="snapshot.links.length" class="wf-grid">
        <n-card
          v-for="item in snapshot.links"
          :key="item.link_id"
          class="wf-card wf-link-card"
          :bordered="false"
        >
          <div class="wf-link-head">
            <div class="wf-link-title">
              <strong>{{ link_name(item) }}</strong>
              <span class="wf-iface">{{ item.iface }}</span>
            </div>
            <div class="wf-tags">
              <n-tag size="small" :bordered="false">
                {{
                  item.role === "primary"
                    ? t("wan_failover.primary")
                    : t("wan_failover.standby")
                }}
              </n-tag>
              <n-tag
                v-if="item.link_id === snapshot.active_link_id"
                size="small"
                :bordered="false"
                type="info"
              >
                {{ t("wan_failover.active") }}
              </n-tag>
              <n-tag size="small" :bordered="false" :type="health_type(item)">
                {{ health_label(item) }}
              </n-tag>
            </div>
          </div>

          <div class="wf-kpis">
            <div class="wf-kpi">
              <span class="wf-label">{{ t("wan_failover.loss") }}</span>
              <strong>{{ format_loss(item.loss_pct) }}</strong>
            </div>
            <div class="wf-kpi">
              <span class="wf-label">{{ t("wan_failover.latency") }}</span>
              <strong>{{ format_ms(item.rtt_avg_ms) }}</strong>
            </div>
            <div class="wf-kpi">
              <span class="wf-label">{{ t("wan_failover.jitter") }}</span>
              <strong>{{ format_ms(item.jitter_ms) }}</strong>
            </div>
          </div>

          <div class="wf-meta">
            <span
              >{{ t("wan_failover.consecutive") }} ·
              {{ item.consecutive_failures }} /
              {{ item.consecutive_successes }}</span
            >
            <span
              >{{ t("wan_failover.last_probe") }} ·
              {{ format_time(item.last_probe_ts) }}</span
            >
          </div>

          <n-alert v-if="item.last_error" type="error" class="wf-link-error">
            {{ t("wan_failover.link_error") }} · {{ item.last_error }}
          </n-alert>
        </n-card>
      </div>
      <div v-else-if="!loading" class="wf-empty">
        <div class="wf-row-title">{{ t("wan_failover.no_links") }}</div>
        <div class="wf-hint">{{ t("wan_failover.no_links_hint") }}</div>
      </div>
    </n-spin>

    <n-card class="wf-card" :bordered="false">
      <div class="wf-card-head">
        <span class="wf-card-title">{{ t("wan_failover.events") }}</span>
        <span class="wf-label">{{ snapshot.events.length }}</span>
      </div>
      <div v-if="snapshot.events.length" class="wf-table-wrap">
        <table class="wf-table">
          <thead>
            <tr>
              <th>{{ t("wan_failover.time") }}</th>
              <th>{{ t("wan_failover.type") }}</th>
              <th>{{ t("wan_failover.from_to") }}</th>
              <th>{{ t("wan_failover.reason") }}</th>
              <th>{{ t("wan_failover.result") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="event in snapshot.events"
              :key="`${event.ts}-${event.event_type}`"
            >
              <td>{{ format_time(event.ts) }}</td>
              <td>{{ event.event_type }}</td>
              <td>{{ event_flow(event) }}</td>
              <td class="wf-cell-detail">{{ event.detail || event.reason }}</td>
              <td>{{ event.result }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="snapshot.events.length" class="wf-event-list">
        <div
          v-for="event in snapshot.events"
          :key="`${event.ts}-${event.event_type}-m`"
          class="wf-event-item"
        >
          <div class="wf-event-head">
            <strong>{{ event.event_type }}</strong>
            <span class="wf-label">{{ format_time(event.ts) }}</span>
          </div>
          <div class="wf-meta">
            <span>{{ event_flow(event) }}</span>
            <span>{{ event.result }}</span>
          </div>
          <div class="wf-hint">{{ event.detail || event.reason }}</div>
        </div>
      </div>
      <div v-if="!snapshot.events.length" class="wf-hint">
        {{ t("wan_failover.events_empty") }}
      </div>
    </n-card>
  </div>
</template>

<style scoped>
.wf-page {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.wf-page > * {
  flex: 0 0 auto;
}

.wf-alert {
  margin: 0;
}

.wf-summary {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: 24px;
  padding: 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
}

.wf-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.wf-stat strong {
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.wf-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wf-state {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-height: 24px;
}

.wf-reason {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  max-width: 420px;
}

.wf-card {
  height: auto;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 14px;
}

.wf-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 16px;
}

.wf-card-title {
  font-size: 15px;
  font-weight: 600;
}

.wf-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-switch-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.12));
}

.wf-row-title {
  font-size: 13px;
  line-height: 20px;
  font-weight: 500;
}

.wf-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wf-inline-empty {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 16px 0 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.12));
}

.wf-form-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.12));
}

.wf-span-2 {
  grid-column: span 2;
}

.wf-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.wf-field > span {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wf-form-error {
  margin: 12px 0 0;
}

.wf-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 360px), 1fr));
  gap: 16px;
  align-items: start;
}

.wf-link-card {
  max-width: 620px;
}

.wf-link-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.wf-link-title {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wf-link-title strong {
  font-size: 15px;
  line-height: 22px;
  word-break: break-all;
}

.wf-iface {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  font-variant-numeric: tabular-nums;
}

.wf-tags {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
}

.wf-kpis {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  margin-top: 16px;
}

.wf-kpi {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wf-kpi strong {
  font-size: 20px;
  line-height: 26px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wf-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wf-link-error {
  margin: 12px 0 0;
}

.wf-empty {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 40px 0;
}

.wf-table-wrap {
  overflow-x: auto;
}

.wf-table {
  width: 100%;
  min-width: 720px;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.wf-table th {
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

.wf-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
  white-space: nowrap;
}

.wf-table th:first-child,
.wf-table td:first-child {
  padding-left: 0;
}

.wf-table th:last-child,
.wf-table td:last-child {
  padding-right: 0;
}

.wf-cell-detail {
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.wf-event-list {
  display: none;
}

.wf-event-item {
  padding: 10px 0;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
}

.wf-event-item:first-child {
  border-top: 0;
}

.wf-event-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 4px;
}

@media (max-width: 1100px) {
  .wf-form-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .wf-span-2 {
    grid-column: 1 / -1;
  }
}

@media (max-width: 900px) {
  .wf-table-wrap {
    display: none;
  }

  .wf-event-list {
    display: block;
  }

  .wf-summary {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .wf-stat {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .wf-card-head {
    align-items: flex-start;
    flex-direction: column;
  }

  .wf-head-actions {
    width: 100%;
    justify-content: flex-end;
    flex-wrap: wrap;
  }

  .wf-switch-row {
    align-items: stretch;
    flex-direction: column;
    gap: 8px;
  }

  .wf-switch-row > .n-switch {
    align-self: flex-start;
    flex: 0 0 auto;
    width: 40px;
    min-width: 40px;
  }

  .wf-form-grid {
    grid-template-columns: 1fr;
  }

  .wf-span-2 {
    grid-column: auto;
  }

  .wf-grid {
    grid-template-columns: 1fr;
  }

  .wf-kpis {
    grid-template-columns: 1fr;
    gap: 8px;
  }

  .wf-kpi {
    flex-direction: row;
    align-items: baseline;
    justify-content: space-between;
  }
}
</style>
