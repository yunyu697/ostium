<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import LabelHint from "./LabelHint.vue";
import { useHaStore } from "@/stores/ha";
import type { HaPeer, HaRole, HaScriptState } from "@/api/systemHa";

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
const health_enabled = ref(true);
const health_interval = ref(5);
const health_fall = ref(3);
const health_rise = ref(2);
const peers = ref<string[]>([]);
const show_confirm = ref(false);
/** 窄窗口标签改顶置：和稿侧 640 断点一致，不然 160 标签会把控件压成一条缝。 */
const narrow = ref(false);
function on_resize() {
  narrow.value = window.innerWidth <= 640;
}

let timer: ReturnType<typeof setInterval> | null = null;

onMounted(async () => {
  on_resize();
  window.addEventListener("resize", on_resize);
  if (!store.available) await store.load();
  if (store.view) {
    advert.value = store.view.default_advert_secs;
    health_interval.value = store.view.default_health_interval_secs;
    health_fall.value = store.view.default_health_fall;
    health_rise.value = store.view.default_health_rise;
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
  window.removeEventListener("resize", on_resize);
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

function script_text(state: HaScriptState): string {
  switch (state) {
    case "ok":
      return t("config.ha_script_ok");
    case "fail":
      return t("config.ha_script_fail");
    case "disabled":
      return t("config.ha_script_disabled");
    default:
      return t("config.ha_script_unknown");
  }
}

function script_tone(state: HaScriptState): string {
  if (state === "ok") return "is-ok";
  if (state === "fail") return "is-warn";
  return "";
}

const transport_text = computed(() => {
  const peers_now = cluster.value?.unicast_peers ?? [];
  if (!peers_now.length) return t("config.ha_transport_multicast");
  return `${t("config.ha_transport_unicast")} → ${peers_now.join(", ")}`;
});

const health_text = computed(() => {
  const live = cluster.value;
  if (!live) return "—";
  if (!live.health_enabled) return t("config.ha_health_off");
  return `${live.health_interval_secs} s / ${live.health_fall} / ${live.health_rise}`;
});
const held_text = computed(() =>
  cluster.value?.vip_held
    ? t("config.ha_vip_held_yes")
    : t("config.ha_vip_held_no"),
);

/** 预演清单：写哪个文件、怎么校验、unit 叫什么，逐条摊开。 */
const preview_steps = computed(() => {
  const fragment = store.view?.fragment_path ?? "/etc/keepalived/ostium.conf";
  const unit = store.view?.unit_name ?? "ostium-keepalived.service";
  const script =
    store.view?.health_script_path ?? "/etc/keepalived/ostium-health.sh";
  const steps = [t("config.ha_step_render", { fragment })];
  if (health_enabled.value) {
    steps.push(t("config.ha_step_script", { script }));
    steps.push(
      t("config.ha_step_health", {
        interval: health_interval.value,
        fall: health_fall.value,
        rise: health_rise.value,
      }),
    );
  }
  steps.push(
    t("config.ha_step_peers", {
      peers: peers.value.length
        ? peers.value.join(", ")
        : t("config.ha_transport_multicast"),
    }),
  );
  steps.push(t("config.ha_step_test", { fragment }));
  steps.push(t("config.ha_step_unit", { unit }));
  steps.push(
    t("config.ha_step_vip", {
      vip: vip.value || "—",
      iface: iface.value ?? "—",
      priority: priority.value,
    }),
  );
  return steps;
});

const peer_pattern = /^(\d{1,3}\.){3}\d{1,3}$/;

/** 受控更新：非法或超额的输入不落到 peers，输入框随之清空。 */
function on_peers_change(next: string[]) {
  if (next.length > (store.view?.max_unicast_peers ?? 3)) {
    message.warning(t("config.ha_unicast_max"));
    return;
  }
  const bad = next.find((item) => !peer_pattern.test(item.trim()));
  if (bad) {
    message.warning(t("config.ha_unicast_bad"));
    return;
  }
  peers.value = next.map((item) => item.trim());
}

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
      health_enabled: health_enabled.value,
      health_interval_secs: health_interval.value,
      health_fall: health_fall.value,
      health_rise: health_rise.value,
      unicast_peers: peers.value,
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
          <span class="ha-live-key">{{ t("config.ha_live_transport") }}</span>
          <span class="ha-live-value ha-mono">{{ transport_text }}</span>
        </div>
        <div class="ha-live-row">
          <span class="ha-live-key">{{ t("config.ha_live_health") }}</span>
          <span class="ha-live-value">
            <span class="ha-health-live">{{
              cluster.health_enabled ? health_text : t("config.ha_health_off")
            }}</span>
            <span
              class="ha-health-live"
              :class="script_tone(cluster.script_state)"
              >{{ script_text(cluster.script_state) }}</span
            >
          </span>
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
      <div class="ha-feedback">{{ t("config.ha_script_note") }}</div>
    </div>

    <!-- 未配置：表单 + 预演。 -->
    <n-form
      v-else
      class="ha-form"
      :label-placement="narrow ? 'top' : 'left'"
      label-width="160"
    >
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

      <!-- 健康行与单播对端会随内容/宽度换行变高，不能放 n-form-item（行高按标签定死，折行会被压出去）。
           与「将执行」同用一层自排行：label 160 + 内容可折行、行高由内容决定。 -->
      <div class="ha-preview-row">
        <div class="ha-preview-key">
          <LabelHint :label="t('config.ha_health')" />
        </div>
        <div class="ha-preview-val">
          <div class="ha-health">
            <n-switch v-model:value="health_enabled" size="small" />
            <span class="ha-health-state">{{
              health_enabled
                ? t("config.ha_health_on")
                : t("config.ha_health_off")
            }}</span>
            <div class="ha-health-fields">
              <span class="ha-health-field">
                <span class="ha-health-unit">{{
                  t("config.ha_health_interval")
                }}</span>
                <n-input-number
                  v-model:value="health_interval"
                  size="small"
                  :min="store.view?.min_health_interval_secs ?? 2"
                  :max="store.view?.max_health_interval_secs ?? 30"
                  :disabled="!health_enabled"
                  :step="1"
                />
              </span>
              <span class="ha-health-field">
                <span class="ha-health-unit">{{
                  t("config.ha_health_fall")
                }}</span>
                <n-input-number
                  v-model:value="health_fall"
                  size="small"
                  :min="store.view?.min_health_fall ?? 2"
                  :max="store.view?.max_health_fall ?? 10"
                  :disabled="!health_enabled"
                  :step="1"
                />
              </span>
              <span class="ha-health-field">
                <span class="ha-health-unit">{{
                  t("config.ha_health_rise")
                }}</span>
                <n-input-number
                  v-model:value="health_rise"
                  size="small"
                  :min="store.view?.min_health_rise ?? 1"
                  :max="store.view?.max_health_rise ?? 10"
                  :disabled="!health_enabled"
                  :step="1"
                />
              </span>
            </div>
          </div>
          <div class="ha-feedback">
            {{
              health_enabled
                ? t("config.ha_health_feedback")
                : t("config.ha_health_off_note")
            }}
          </div>
        </div>
      </div>

      <div class="ha-preview-row">
        <div class="ha-preview-key">
          <LabelHint :label="t('config.ha_unicast')" />
        </div>
        <div class="ha-preview-val">
          <n-dynamic-tags
            :value="peers"
            :max="store.view?.max_unicast_peers ?? 3"
            :input-props="{ placeholder: t('config.ha_unicast_placeholder') }"
            @update:value="on_peers_change"
          />
          <div class="ha-feedback">{{ t("config.ha_unicast_feedback") }}</div>
        </div>
      </div>

      <div class="ha-preview-row">
        <div class="ha-preview-key">
          <LabelHint :label="t('config.ha_preview')" />
        </div>
        <div class="ha-preview-val">
          <div class="ha-preview">
            <code
              v-for="(step, index) in preview_steps"
              :key="index"
              class="ha-preview-line"
              >{{ step }}</code
            >
          </div>
          <div class="ha-feedback">{{ t("config.ha_preview_note") }}</div>
        </div>
      </div>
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

/* 控件宽度不在这里设：设置页 `Config.vue` 已按类型统一（数值 160 / 选择 360 / 文本 520 / 文本域 640，
   且带 !important）。卡片里再写一条上限会被它压掉，等于假判据。 */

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

/* 健康检查：开关 + 三个紧凑数值，窄窗口自动折行 */
.ha-health {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  min-height: 28px;
}

.ha-health-state {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.ha-health-fields {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.ha-health-field {
  display: flex;
  align-items: center;
  gap: 4px;
}

.ha-health-unit {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

/* 数值宽度同样不在这里设：全局 `Config.vue` 已给 n-input-number 160（带 !important） */
.ha-health-live {
  margin-right: 8px;
  color: var(--hig-text2);
}

.ha-health-live.is-ok {
  color: var(--hig-ok);
}

.ha-health-live.is-warn {
  color: var(--hig-warning);
}

/* 预演清单：等宽、可换行，长命令不横向撑破卡片 */
/* 「将执行」这一块不放进 n-form-item：form-item 的行高按 label 高度定，
   预演清单超过一行就会溢出卡片底部（1440 档被裁 88px、三行看不到）。
   这里按同一 160 标签栏自排，高度随内容长。 */
.ha-preview-row {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: start;
  /* 行箱与 naive form-item 实测 54 对齐（控件 32 + 反馈行 22）；内容更高时随内容长 */
  min-height: 54px;
  /* 与 n-form 里相邻 form-item 的 12px 间距对齐 */
  margin-top: 12px;
}

.ha-preview-key {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  min-height: 26px;
  padding: 0 12px 0 0;
  font-size: 14px;
  color: var(--hig-text);
}

.ha-preview-val {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  min-width: 0;
}

/* 预演说明行与稿页 `.form-feedback` 同值（margin 2）；现场卡的脚注仍是 6，别混用 */
.ha-preview-val .ha-feedback {
  margin-top: 2px;
}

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
  overflow-wrap: anywhere;
}

/* 窄窗口：现场读数改单列，接口与 VIP 不再挤一行 */
@media (max-width: 640px) {
  .ha-live-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .ha-live-key {
    width: 96px;
  }
  .ha-preview-row {
    grid-template-columns: minmax(0, 1fr);
  }
  .ha-preview-key {
    justify-content: flex-start;
    min-height: 22px;
    padding: 0;
  }
}
</style>
