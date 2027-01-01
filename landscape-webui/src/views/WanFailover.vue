<script lang="ts" setup>
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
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
const loaded = ref(false);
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
// 改动 n 项：与线上生效值逐字段比，只有真的不同才算一项（dirty 布尔只表示"动过"，
// 改回原值后按钮仍亮会让"改动 1 项"变成假读数）。
const changed_keys = computed<string[]>(() => {
  const s = snapshot.value;
  const keys: string[] = [];
  if (draft.enabled !== s.enabled) keys.push("enabled");
  if ((draft.primary_link_id ?? null) !== (s.primary_link_id ?? null))
    keys.push("primary");
  const a = [...(draft.standby_link_ids ?? [])].sort().join(",");
  const b = [...(s.standby_link_ids ?? [])].sort().join(",");
  if (a !== b) keys.push("standby");
  if (draft.check_interval_secs !== s.check_interval_secs)
    keys.push("interval");
  if (draft.failure_rounds !== s.failure_rounds) keys.push("failure");
  if (draft.recovery_rounds !== s.recovery_rounds) keys.push("recovery");
  if (draft.failback_hold_secs !== s.failback_hold_secs) keys.push("failback");
  if (draft.sticky_idle_secs !== s.sticky_idle_secs) keys.push("sticky");
  if (draft.max_loss_pct !== s.max_loss_pct) keys.push("loss");
  if (draft.max_rtt_ms !== s.max_rtt_ms) keys.push("rtt");
  if ((draft.probe_host ?? "").trim() !== (s.probe_host ?? "").trim())
    keys.push("host");
  return keys;
});
const changed_count = computed(() => changed_keys.value.length);
const state_tone = computed(() => {
  switch (snapshot.value.state) {
    case "normal":
      return "ok";
    case "failover":
    case "waiting_primary":
    case "waiting_idle":
      return "warn";
    case "degraded":
    case "both_down":
    case "error":
      return "err";
    case "disabled":
      return "idle";
    default:
      return "prim";
  }
});
const state_ico_tone = computed(() => {
  const tone = state_tone.value;
  return tone === "ok" || tone === "warn" || tone === "err" ? tone : "prim";
});
const current_export = computed(() => {
  if (!active_link.value) return "—";
  return (
    active_link.value.name ||
    active_link.value.iface ||
    active_link.value.link_id
  );
});

const anchor_effective = computed(() => {
  if (!loaded.value) return t("wan_failover.anchor_effective_loading");
  if (loadError.value) return t("wan_failover.anchor_effective_unknown");
  return t("wan_failover.anchor_effective", {
    state: state_text.value,
    export: current_export.value,
    n: active_count.value,
  });
});
const anchor_steps = computed(() => [
  { label: t("wan_failover.anchor_step_probe") },
  { label: t("wan_failover.anchor_step_judge"), active: true },
  { label: t("wan_failover.anchor_step_egress") },
]);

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
    loaded.value = true;
  }
}

// 放弃改动 = 回到线上生效值。快照无 revision / 上次保存时间字段，
// 所以"回滚点"只能是当前生效值本身，不能写版本号或时间。
function discard() {
  if (!changed_count.value) return;
  apply_draft(snapshot.value);
  formError.value = "";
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
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">{{
            changed_count
              ? t("wan_failover.dirty_n", { n: changed_count })
              : t("wan_failover.saved_none")
          }}</span>
          <n-button
            quaternary
            :disabled="saving || changed_count === 0"
            @click="discard"
          >
            {{ t("wan_failover.discard") }}
          </n-button>
          <n-button
            type="primary"
            :loading="saving"
            :disabled="changed_count === 0"
            @click="save"
          >
            {{
              saving ? t("wan_failover.saving") : t("wan_failover.save_apply")
            }}
          </n-button>
        </div>
      </div>
    </div>

    <ConceptAnchor
      :what="t('wan_failover.anchor_what')"
      :layer="t('wan_failover.anchor_layer')"
      :impact="t('wan_failover.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="loadError" type="error" class="wf-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="load()">
        {{ t("common.retry") }}
      </button>
    </n-alert>
    <n-alert v-if="!snapshot.probe_available" type="warning" class="wf-alert">
      {{ t("wan_failover.ping_off") }}
    </n-alert>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 12h11" />
              <path d="M11 6l6 6-6 6" />
              <path d="M20 5v14" />
            </svg>
          </span>
          <span class="k">{{ t("wan_failover.current_export") }}</span>
        </div>
        <div class="v wf-ell">{{ current_export }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" :data-tone="state_ico_tone">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4l8 14H4z" />
              <path d="M12 11v4M12 17v.5" />
            </svg>
          </span>
          <span class="k">{{ t("wan_failover.state") }}</span>
        </div>
        <div class="v wf-tone" :data-tone="state_tone">{{ state_text }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 7h10v10H4z" />
              <path d="M14 10h6v4h-6z" />
            </svg>
          </span>
          <span class="k">{{ t("wan_failover.active_sessions") }}</span>
        </div>
        <div class="v">
          {{
            snapshot.active_sessions === null
              ? t("wan_failover.unknown")
              : snapshot.active_sessions
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("wan_failover.last_switch") }}</span>
        </div>
        <div class="v">{{ format_time(snapshot.last_switch_ts) }}</div>
      </div>
    </div>

    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("wan_failover.policy") }}
        <span class="pg-note">{{ t("wan_failover.policy_note") }}</span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("wan_failover.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-grid">
          <div class="form-row is-span-2">
            <span class="form-label">{{ t("wan_failover.enabled") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.enabled" />
            </div>
            <span class="form-hint">{{ t("wan_failover.enabled_hint") }}</span>
          </div>

          <div v-if="!link_options.length" class="form-row is-span-2">
            <span class="form-label">{{ t("wan_failover.no_links") }}</span>
            <div class="form-ctl is-auto">
              <span class="form-hint">{{
                t("wan_failover.no_links_hint")
              }}</span>
            </div>
          </div>

          <template v-else>
            <div class="form-row">
              <span class="form-label">{{ t("wan_failover.primary") }}</span>
              <div class="form-ctl">
                <n-select
                  v-model:value="draft.primary_link_id"
                  :options="primary_options"
                  :placeholder="t('wan_failover.primary_ph')"
                  clearable
                />
              </div>
              <span class="form-hint">{{
                t("wan_failover.primary_hint")
              }}</span>
            </div>
            <div class="form-row">
              <span class="form-label">{{ t("wan_failover.max_loss") }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.max_loss_pct"
                  :min="0"
                  :max="100"
                  :show-button="false"
                >
                  <template #suffix>%</template>
                </n-input-number>
              </div>
              <span class="form-hint">{{
                t("wan_failover.max_loss_hint")
              }}</span>
            </div>

            <div class="form-row is-span-2 is-multi">
              <span class="form-label">{{ t("wan_failover.standby") }}</span>
              <div class="form-ctl">
                <n-select
                  v-model:value="draft.standby_link_ids"
                  :options="standby_options"
                  :placeholder="t('wan_failover.standby_ph')"
                  multiple
                />
              </div>
              <span class="form-hint">{{
                t("wan_failover.standby_hint")
              }}</span>
            </div>

            <div class="form-row">
              <span class="form-label">{{ t("wan_failover.interval") }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.check_interval_secs"
                  :min="5"
                  :max="60"
                  :show-button="false"
                >
                  <template #suffix>{{
                    t("wan_failover.interval_unit")
                  }}</template>
                </n-input-number>
              </div>
              <span class="form-hint">{{
                t("wan_failover.interval_hint")
              }}</span>
            </div>
            <div class="form-row">
              <span class="form-label">{{ t("wan_failover.max_rtt") }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.max_rtt_ms"
                  :min="0"
                  :max="5000"
                  :show-button="false"
                >
                  <template #suffix>{{ t("wan_failover.ms") }}</template>
                </n-input-number>
              </div>
              <span class="form-hint">{{
                t("wan_failover.max_rtt_hint")
              }}</span>
            </div>

            <div class="form-row">
              <span class="form-label">{{
                t("wan_failover.failure_rounds")
              }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.failure_rounds"
                  :min="1"
                  :max="10"
                  :show-button="false"
                />
              </div>
              <span class="form-hint">{{
                t("wan_failover.failure_rounds_hint")
              }}</span>
            </div>
            <div class="form-row">
              <span class="form-label">{{
                t("wan_failover.recovery_rounds")
              }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.recovery_rounds"
                  :min="1"
                  :max="10"
                  :show-button="false"
                />
              </div>
              <span class="form-hint">{{
                t("wan_failover.recovery_rounds_hint")
              }}</span>
            </div>

            <div class="form-row">
              <span class="form-label">{{
                t("wan_failover.failback_hold")
              }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.failback_hold_secs"
                  :min="30"
                  :max="3600"
                  :show-button="false"
                >
                  <template #suffix>{{
                    t("wan_failover.interval_unit")
                  }}</template>
                </n-input-number>
              </div>
              <span class="form-hint">{{
                t("wan_failover.failback_hold_hint")
              }}</span>
            </div>
            <div class="form-row">
              <span class="form-label">{{ t("wan_failover.sticky") }}</span>
              <div class="form-ctl">
                <n-input-number
                  v-model:value="draft.sticky_idle_secs"
                  :min="0"
                  :max="600"
                  :show-button="false"
                >
                  <template #suffix>{{
                    t("wan_failover.interval_unit")
                  }}</template>
                </n-input-number>
              </div>
              <span class="form-hint">{{ t("wan_failover.sticky_hint") }}</span>
            </div>

            <div class="form-row is-span-2">
              <span class="form-label">{{ t("wan_failover.probe_host") }}</span>
              <div class="form-ctl">
                <n-input v-model:value="draft.probe_host" maxlength="253" />
              </div>
              <span class="form-hint">{{
                t("wan_failover.probe_host_hint")
              }}</span>
            </div>
          </template>
        </div>

        <n-alert v-if="formError" type="error" class="wf-form-error">
          {{ formError }}
        </n-alert>
      </div>
    </section>

    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("wan_failover.links") }}
        <span v-if="snapshot.state_reason" class="pg-note">{{
          snapshot.state_reason
        }}</span>
        <span v-else class="pg-note">{{
          t("wan_failover.links_note", { n: active_count })
        }}</span>
        <div class="pg-sec__act">
          <button
            class="list-act"
            :disabled="!can_probe || probing"
            @click="probe"
          >
            {{ probing ? t("wan_failover.probing") : t("wan_failover.probe") }}
          </button>
          <button
            v-if="can_force_failback"
            class="list-act is-warn"
            :disabled="forcing"
            @click="force_failback"
          >
            {{ t("wan_failover.force_failback") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <n-spin :show="loading" :description="t('common.loading')">
          <div v-if="snapshot.links.length" class="wf-grid">
            <div
              v-for="item in snapshot.links"
              :key="item.link_id"
              class="wf-link-card"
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
                  <n-tag
                    size="small"
                    :bordered="false"
                    :type="health_type(item)"
                  >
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

              <div v-if="item.last_error" class="wf-link-error">
                {{ t("wan_failover.link_error") }} · {{ item.last_error }}
              </div>
            </div>
          </div>
          <div v-else-if="!loading" class="wf-empty">
            <div class="wf-row-title">{{ t("wan_failover.no_links") }}</div>
            <div class="wf-hint">{{ t("wan_failover.no_links_hint") }}</div>
            <router-link class="list-act" :to="{ name: 'routes.net-settings' }">
              {{ t("wan_failover.no_links_action") }}
            </router-link>
          </div>
        </n-spin>
      </div>
    </section>

    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("wan_failover.events") }}
        <span class="pg-note">{{
          t("wan_failover.events_note", { n: snapshot.events.length })
        }}</span>
      </div>
      <div class="pg-sec__body">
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
                <td class="wf-cell-detail">
                  {{ event.detail || event.reason }}
                </td>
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
        <div v-if="!snapshot.events.length" class="wf-events-empty wf-hint">
          {{ t("wan_failover.events_empty") }}
          <router-link
            class="list-act"
            :to="{ name: 'routes.failover-events' }"
          >
            {{ t("wan_failover.events_empty_action") }}
          </router-link>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.wf-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

/* 页头动作按钮高度归 §7.11 硬句（统一 32 高点击区），不再按稿写 38；
 * 字号与左右内距沿用稿顶条档，五字按钮"保存并生效"不被挤成一串。 */
.pg-head .pg-actions .n-button {
  padding: 0 16px;
  border-radius: 9px;
  font-size: 13.5px;
  letter-spacing: 0.5px;
}

.wf-page > * {
  flex: 0 0 auto;
}

.wf-alert {
  margin: 0;
}

/* 读数条内的长值（出口名可能带运营商与速率）按容器省略，不把条撑破。 */
.wf-ell {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 状态值用色承担状态（C9）：只用 v0 状态三色，其余落中性。 */
.wf-tone[data-tone="ok"] {
  color: var(--v0-ok, #15803d);
}
.wf-tone[data-tone="warn"] {
  color: var(--v0-warn, #b45309);
}
.wf-tone[data-tone="err"] {
  color: var(--v0-bad, #b91c1c);
}
.wf-tone[data-tone="idle"] {
  color: var(--v0-faint, #98a1ad);
}

/* 段头「已改动 n 项」：琥珀承载"未保存"这一状态（稿 f-t4 段头 chip 就是 #b45309）。 */
.list-chip[data-tone="dirty"] {
  background: #fdf3e6;
  color: var(--v0-warn, #b45309);
}

.wf-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-mut, #6a7480);
}

.wf-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-faint, #98a1ad);
}

.wf-row-title {
  font-size: 13px;
  line-height: 20px;
  font-weight: 500;
}

.wf-form-error {
  margin: 12px 0 0;
}

/* 链路卡：段体已是白面板，卡不再叠白底（避免砖套砖），用浅底 + 细线合成块。 */
.wf-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  align-items: stretch;
}

.wf-link-card {
  display: flex;
  flex-direction: column;
  min-width: 0;
  padding: 12px 14px;
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 12px;
  background: var(--v0-line2, #f1f4f8);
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
  font-size: 14px;
  line-height: 20px;
  word-break: break-all;
}

.wf-iface {
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-faint, #98a1ad);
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
  margin-top: 12px;
}

.wf-kpi {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.wf-kpi strong {
  font-size: 18px;
  line-height: 24px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  color: var(--v0-txt, #161b23);
}

.wf-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 10px;
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-faint, #98a1ad);
}

.wf-link-error {
  margin: 10px 0 0;
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-bad, #b91c1c);
}

.wf-empty {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 32px 0;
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
  color: var(--v0-mut, #6a7480);
  border-bottom: 1px solid var(--v0-line, #e2e7ee);
  white-space: nowrap;
}

.wf-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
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
  border-top: 1px solid var(--v0-line2, #f1f4f8);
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

@media (max-width: 1160px) {
  .wf-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 900px) {
  .wf-table-wrap {
    display: none;
  }

  .wf-event-list {
    display: block;
  }

  .wf-grid {
    grid-template-columns: 1fr;
  }

  .wf-kpis {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
}
</style>
