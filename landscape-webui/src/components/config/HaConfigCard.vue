<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import LabelHint from "./LabelHint.vue";
import { useHaStore } from "@/stores/ha";
import type { HaPeer, HaRole } from "@/api/systemHa";

const { t } = useI18n();
const message = useMessage();
const store = useHaStore();

const cluster = computed(() => store.cluster);
const supported = computed(() => store.view?.supported ?? false);
const unsupported_reason = computed(
  () => store.view?.unsupported_reason ?? null,
);

const iface = ref<string | null>(null);
const vip = ref("");
const vrid = ref(51);
const priority = ref(150);
const auth_pass = ref("");
const advert = ref(1);
const show_confirm = ref(false);

let timer: ReturnType<typeof setInterval> | null = null;

onMounted(async () => {
  if (!store.available) await store.load();
  if (store.view) {
    advert.value = store.view.default_advert_secs;
    // 单机默认选第一个候选口；用户可改。
    if (!iface.value && store.view.iface_candidates.length) {
      iface.value = store.view.iface_candidates[0];
    }
  }
  timer = setInterval(() => store.refresh(), 10000);
});

onUnmounted(() => {
  if (timer !== null) clearInterval(timer);
  timer = null;
});

const iface_options = computed(() =>
  (store.view?.iface_candidates ?? []).map((name) => ({
    label: name,
    value: name,
  })),
);

const state_label = computed(() => {
  if (!cluster.value) return t("config.ha_state_off");
  if (cluster.value.service_state !== "active")
    return t("config.ha_state_down");
  return t("config.ha_state_on");
});

const state_tone = computed<"default" | "success" | "warning">(() => {
  if (!cluster.value) return "default";
  return cluster.value.service_state === "active" ? "success" : "warning";
});

function role_text(role: HaRole): string {
  switch (role) {
    case "master":
      return t("config.ha_role_master");
    case "backup":
      return t("config.ha_role_backup");
    case "fault":
      return t("config.ha_role_fault");
    default:
      return t("config.ha_role_unknown");
  }
}

function service_text(state: string): string {
  switch (state) {
    case "active":
      return t("config.ha_service_active");
    case "inactive":
      return t("config.ha_service_inactive");
    case "failed":
      return t("config.ha_service_failed");
    default:
      return t("config.ha_service_unknown");
  }
}

function peer_text(peer: HaPeer): string {
  switch (peer) {
    case "observed":
      return t("config.ha_peer_observed");
    case "unobserved":
      return t("config.ha_peer_unobserved");
    default:
      return t("config.ha_peer_unknown");
  }
}

const role_ok = computed(() => cluster.value?.role === "master");
const held_text = computed(() =>
  cluster.value?.vip_held
    ? t("config.ha_vip_held_yes")
    : t("config.ha_vip_held_no"),
);

/** 预演清单：写哪个文件、怎么校验、unit 叫什么，逐条摊开。 */
const preview_steps = computed(() => {
  const fragment = store.view?.fragment_path ?? "/etc/keepalived/ostium.conf";
  const unit = store.view?.unit_name ?? "ostium-keepalived.service";
  return [
    t("config.ha_step_render", { fragment }),
    t("config.ha_step_test", { fragment }),
    t("config.ha_step_unit", { unit }),
    t("config.ha_step_vip", {
      vip: vip.value || "—",
      iface: iface.value ?? "—",
      priority: priority.value,
    }),
  ];
});

function open_confirm() {
  if (!iface.value) {
    message.warning(t("config.ha_iface_empty"));
    return;
  }
  if (!vip.value.trim() || !auth_pass.value.trim()) {
    message.warning(t("config.ha_vip_feedback"));
    return;
  }
  show_confirm.value = true;
}

async function handle_create() {
  show_confirm.value = false;
  try {
    await store.create({
      interface: iface.value ?? "",
      vip: vip.value.trim(),
      vrid: vrid.value,
      priority: priority.value,
      auth_pass: auth_pass.value.trim(),
      advert_int_secs: advert.value,
    });
    message.success(t("config.ha_created"));
  } catch (error: any) {
    message.error(
      `${t("config.ha_create_failed")}: ${error?.message ?? error}`,
    );
  }
}

async function handle_remove() {
  try {
    await store.remove();
    message.success(t("config.ha_removed"));
  } finally {
    // 关闭后表单回到空态，避免旧口令留在输入框里。
    auth_pass.value = "";
    vip.value = "";
  }
}

function event_time(at: number): string {
  if (!at) return "—";
  const date = new Date(at * 1000);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(
    date.getDate(),
  ).padStart(2, "0")} ${String(date.getHours()).padStart(2, "0")}:${String(
    date.getMinutes(),
  ).padStart(2, "0")}`;
}
</script>

<template>
  <n-card :title="t('config.ha_title')">
    <template #header-extra>
      <div class="ha-actions">
        <n-tag :type="state_tone" size="small" :bordered="false">{{
          state_label
        }}</n-tag>
        <n-popconfirm
          v-if="cluster"
          :positive-text="t('config.ha_remove')"
          :negative-text="t('config.ha_cancel')"
          @positive-click="handle_remove"
        >
          <template #trigger>
            <n-button
              tertiary
              type="error"
              size="small"
              :loading="store.saving"
              >{{ t("config.ha_remove") }}</n-button
            >
          </template>
          {{ t("config.ha_remove_confirm") }}
        </n-popconfirm>
        <n-button
          v-else
          type="primary"
          :disabled="!supported || !iface"
          @click="open_confirm"
          >{{ t("config.ha_create") }}</n-button
        >
      </div>
    </template>

    <div class="ha-hint">{{ t("config.ha_desc") }}</div>

    <n-alert
      v-if="store.error"
      type="error"
      :show-icon="false"
      class="ha-alert"
    >
      {{ store.error }}
    </n-alert>

    <n-alert
      v-else-if="!supported && unsupported_reason"
      type="warning"
      :show-icon="false"
      class="ha-alert"
    >
      {{ unsupported_reason }}
    </n-alert>

    <!-- 已配置：只报现场，不给改。换接口或 VIP 要先关掉。 -->
    <div v-if="cluster" class="ha-live">
      <div class="ha-live-title">{{ t("config.ha_live_title") }}</div>
      <div class="ha-live-grid">
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_role") }}</span>
          <span class="ha-live-value" :class="role_ok ? 'is-ok' : 'is-warn'">{{
            role_text(cluster.role)
          }}</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_service") }}</span>
          <span class="ha-live-value">{{
            service_text(cluster.service_state)
          }}</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_vip_held") }}</span>
          <span
            class="ha-live-value"
            :class="cluster.vip_held ? 'is-ok' : 'is-warn'"
            >{{ held_text }}</span
          >
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_peer") }}</span>
          <span class="ha-live-value">{{ peer_text(cluster.peer) }}</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_vrid") }}</span>
          <span class="ha-live-value ha-mono"
            >{{ cluster.vrid }} / {{ cluster.priority }}</span
          >
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_interval") }}</span>
          <span class="ha-live-value">{{ cluster.advert_int_secs }} s</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_auth") }}</span>
          <span class="ha-live-value ha-mono">{{
            cluster.auth_pass_masked
          }}</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_version") }}</span>
          <span class="ha-live-value ha-mono">{{
            store.view?.keepalived_version ?? "—"
          }}</span>
        </div>
      </div>

      <div class="ha-live-addr">
        <span class="ha-mono">{{ cluster.vip }}</span>
        <span class="ha-live-iface">{{ cluster.interface }}</span>
      </div>

      <div class="ha-live-events-title">{{ t("config.ha_live_events") }}</div>
      <div v-if="store.view?.events?.length" class="ha-events">
        <div
          v-for="event in store.view.events"
          :key="event.seq"
          class="ha-event-row"
        >
          <span class="ha-event-time">{{ event_time(event.at) }}</span>
          <span class="ha-event-kind">{{ event.kind }}</span>
          <span class="ha-event-detail" :title="event.detail">{{
            event.detail
          }}</span>
        </div>
      </div>
      <div v-else class="ha-events-empty">
        {{ t("config.ha_live_events_empty") }}
      </div>

      <div class="ha-feedback">{{ t("config.ha_peer_note") }}</div>
      <div class="ha-feedback">{{ t("config.ha_single_note") }}</div>
    </div>

    <!-- 未配置：表单 + 预演。 -->
    <n-form v-else label-placement="left" label-width="160">
      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_iface')" />
        </template>
        <n-select
          v-model:value="iface"
          :options="iface_options"
          :placeholder="t('config.ha_iface_placeholder')"
        />
        <template #feedback>{{ t("config.ha_iface_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_vip')" />
        </template>
        <n-input
          v-model:value="vip"
          :placeholder="t('config.ha_vip_placeholder')"
        />
        <template #feedback>{{ t("config.ha_vip_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_vrid')" />
        </template>
        <n-input-number
          v-model:value="vrid"
          :min="store.view?.min_vrid ?? 1"
          :max="store.view?.max_vrid ?? 255"
          :step="1"
        />
        <template #feedback>{{ t("config.ha_vrid_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_priority')" />
        </template>
        <n-input-number
          v-model:value="priority"
          :min="store.view?.min_priority ?? 1"
          :max="store.view?.max_priority ?? 254"
          :step="10"
        />
        <template #feedback>{{ t("config.ha_priority_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_auth')" />
        </template>
        <n-input
          v-model:value="auth_pass"
          :maxlength="store.view?.max_auth_len ?? 8"
          show-password-on="click"
          :placeholder="t('config.ha_auth_placeholder')"
        />
        <template #feedback>{{ t("config.ha_auth_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_advert')" />
        </template>
        <n-input-number
          v-model:value="advert"
          :min="store.view?.min_advert_secs ?? 1"
          :max="store.view?.max_advert_secs ?? 10"
          :step="1"
        />
        <template #feedback>{{ t("config.ha_advert_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.ha_preview')" />
        </template>
        <div class="ha-preview">
          <code
            v-for="(step, index) in preview_steps"
            :key="index"
            class="ha-preview-line"
            >{{ step }}</code
          >
        </div>
        <template #feedback>{{ t("config.ha_preview_note") }}</template>
      </n-form-item>
    </n-form>

    <n-modal
      v-model:show="show_confirm"
      preset="card"
      style="max-width: 560px"
      :title="t('config.ha_confirm_title')"
    >
      <div class="ha-feedback">{{ t("config.ha_confirm_body") }}</div>
      <div class="ha-preview">
        <code
          v-for="(step, index) in preview_steps"
          :key="index"
          class="ha-preview-line"
          >{{ step }}</code
        >
      </div>
      <template #footer>
        <div class="ha-actions">
          <n-button tertiary @click="show_confirm = false">{{
            t("config.ha_cancel")
          }}</n-button>
          <n-button
            type="primary"
            :loading="store.saving"
            @click="handle_create"
            >{{ t("config.ha_confirm_ok") }}</n-button
          >
        </div>
      </template>
    </n-modal>
  </n-card>
</template>

<style scoped>
.ha-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ha-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.ha-alert {
  margin-top: 12px;
}

.ha-live {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}

.ha-live-title,
.ha-live-events-title {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
}

.ha-live-events-title {
  margin-top: 12px;
}

.ha-live-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  column-gap: 24px;
  margin-top: 4px;
}

.ha-live-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 18px;
}

.ha-live-key {
  flex: none;
  width: 104px;
  color: var(--hig-text3);
}

.ha-live-value {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text2);
}

.ha-live-value.is-ok {
  color: var(--hig-ok);
}

.ha-live-value.is-warn {
  color: var(--hig-warning);
}

.ha-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.ha-live-addr {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 12px;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text);
}

.ha-live-iface {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.ha-events {
  margin-top: 4px;
}

.ha-event-row {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 28px;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text2);
}

.ha-event-row:last-child {
  border-bottom: 0;
}

.ha-event-time {
  flex: none;
  width: 120px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}

.ha-event-kind {
  flex: none;
  width: 56px;
  color: var(--hig-text);
}

.ha-event-detail {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ha-events-empty {
  display: flex;
  align-items: center;
  height: 28px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.ha-feedback {
  margin-top: 6px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

/* 预演清单：等宽、可换行，长命令不横向撑破卡片 */
.ha-preview {
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: 100%;
  min-width: 0;
  padding: 8px 12px;
  border: 1px solid var(--hig-separator);
  border-radius: 8px;
  background: var(--hig-subtle);
}

.ha-preview-line {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text2);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  white-space: pre-wrap;
  word-break: break-all;
}

/* 窄窗口：现场读数改单列，接口与 VIP 不再挤一行 */
@media (max-width: 640px) {
  .ha-live-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .ha-live-key {
    width: 96px;
  }
}
</style>
