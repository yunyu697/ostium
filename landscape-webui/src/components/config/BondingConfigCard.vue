<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import LabelHint from "./LabelHint.vue";
import { useBondingStore } from "@/stores/bonding";
import type { BondMode, BondSlaveView } from "@/api/systemBonding";
import { bond_reading_text, bond_speed_text } from "@/lib/network/bonding";

const { t } = useI18n();
const message = useMessage();
const store = useBondingStore();

const NAME_OPTIONS = ["bond0", "bond1", "bond2", "bond3"];

const bond = computed(() => store.bond);
const supported = computed(() => store.view?.supported ?? false);
const unsupported_reason = computed(
  () => store.view?.unsupported_reason ?? null,
);

const name = ref("bond0");
const mode = ref<BondMode>("802.3ad");
const slaves = ref<string[]>([]);
const miimon = ref(100);
const show_confirm = ref(false);

let timer: ReturnType<typeof setInterval> | null = null;

onMounted(async () => {
  if (!store.available) await store.load();
  if (store.view) miimon.value = store.view.default_miimon_ms;
  timer = setInterval(() => store.refresh(), 10000);
});

const name_options = computed(() =>
  NAME_OPTIONS.filter((option) => option !== bond.value?.name).map(
    (option) => ({
      label: option,
      value: option,
    }),
  ),
);

const slave_options = computed(() =>
  (store.view?.candidates ?? []).map((candidate) => ({
    label: `${candidate.name} · ${bond_reading_text(candidate.operstate)}`,
    value: candidate.name,
  })),
);

/** 不可选的口：名称 + 原因，一行读完；数量多时只截断显示，不加折叠。 */
const blocked_text = computed(() => {
  const blocked = store.view?.blocked ?? [];
  if (!blocked.length) return "";
  const parts = blocked.map(
    (item) => `${item.name}（${blocked_label(item.reason)}）`,
  );
  return `${t("config.bond_blocked")}：${parts.join("、")}`;
});

function blocked_label(reason: string): string {
  switch (reason) {
    case "has_address":
      return t("config.bond_blocked_has_address");
    case "in_bridge":
      return t("config.bond_blocked_in_bridge");
    case "has_upper":
      return t("config.bond_blocked_has_upper");
    case "not_ethernet":
      return t("config.bond_blocked_not_ethernet");
    default:
      return t("config.bond_blocked_not_ethernet");
  }
}

const slaves_feedback = computed(() => {
  const min = store.view?.min_slaves ?? 2;
  const max = store.view?.max_slaves ?? 8;
  const count = slaves.value.length;
  if (!count) return t("config.bond_slaves_empty");
  return t("config.bond_slaves_feedback", { n: count, min, max });
});

const mode_hint = computed(() =>
  mode.value === "802.3ad"
    ? t("config.bond_mode_hint_lacp")
    : t("config.bond_mode_hint_backup"),
);

/** 创建前把要执行的命令逐条摊开——这是「预演」，不是装饰。 */
const preview_steps = computed(() => {
  if (!slaves.value.length) return [t("config.bond_step_none")];
  const steps = [
    t("config.bond_step_create", {
      name: name.value,
      mode: mode.value,
      miimon: miimon.value,
    }),
  ];
  for (const slave of slaves.value) {
    steps.push(t("config.bond_step_down", { slave }));
    steps.push(t("config.bond_step_join", { slave, name: name.value }));
  }
  steps.push(t("config.bond_step_up", { name: name.value }));
  return steps;
});

function open_confirm() {
  if (slaves.value.length < (store.view?.min_slaves ?? 2)) {
    message.warning(t("config.bond_slaves_empty"));
    return;
  }
  show_confirm.value = true;
}

async function handle_create() {
  show_confirm.value = false;
  try {
    await store.create({
      name: name.value,
      mode: mode.value,
      slaves: [...slaves.value],
      miimon_ms: miimon.value,
    });
    message.success(t("config.bond_created"));
    slaves.value = [];
  } catch (error: any) {
    message.error(
      `${t("config.bond_create_failed")}: ${error?.message ?? error}`,
    );
  }
}

async function handle_remove() {
  try {
    await store.remove();
    message.success(t("config.bond_removed"));
  } catch (error: any) {
    message.error(
      `${t("config.bond_remove_failed")}: ${error?.message ?? error}`,
    );
  }
}

const members = computed<BondSlaveView[]>(() => bond.value?.slaves ?? []);

const state_label = computed(() => {
  if (!bond.value) return t("config.bond_state_off");
  if (!bond.value.present) return t("config.bond_state_absent");
  return bond.value.operstate === "up"
    ? t("config.bond_state_up")
    : t("config.bond_state_down");
});

const state_tone = computed<"default" | "success" | "warning">(() => {
  if (!bond.value) return "default";
  if (!bond.value.present) return "warning";
  return bond.value.operstate === "up" ? "success" : "warning";
});

const mode_display = computed(() =>
  bond.value?.mode === "802.3ad" ? "802.3ad（LACP）" : "active-backup",
);

/** 速率读数：缺失是 null，界面统一显示长横线，不当 0 用。 */
function speed_text(member: BondSlaveView): string {
  return bond_speed_text(member.speed_mbps);
}

function member_state(member: BondSlaveView): { text: string; ok: boolean } {
  if (member.operstate === "up")
    return { text: t("config.bond_member_up"), ok: true };
  if (member.operstate === "down")
    return { text: t("config.bond_member_down"), ok: false };
  return { text: bond_reading_text(member.operstate), ok: false };
}

onUnmounted(() => {
  if (timer !== null) clearInterval(timer);
  timer = null;
});
</script>

<template>
  <n-card :title="t('config.bond_title')">
    <template #header-extra>
      <div class="bond-actions">
        <n-tag :type="state_tone" size="small" :bordered="false">{{
          state_label
        }}</n-tag>
        <n-popconfirm
          v-if="bond"
          :positive-text="t('config.bond_remove')"
          :negative-text="t('config.bond_cancel')"
          @positive-click="handle_remove"
        >
          <template #trigger>
            <n-button
              tertiary
              type="error"
              size="small"
              :loading="store.saving"
              >{{ t("config.bond_remove") }}</n-button
            >
          </template>
          {{ t("config.bond_remove_confirm") }}
        </n-popconfirm>
        <n-button
          v-else
          type="primary"
          :disabled="!supported || !slaves.length"
          @click="open_confirm"
          >{{ t("config.bond_create") }}</n-button
        >
      </div>
    </template>

    <div class="bond-hint">{{ t("config.bond_desc") }}</div>

    <n-alert
      v-if="store.error"
      type="error"
      :show-icon="false"
      class="bond-alert"
    >
      {{ store.error }}
    </n-alert>

    <n-alert
      v-else-if="!supported && unsupported_reason"
      type="warning"
      :show-icon="false"
      class="bond-alert"
    >
      {{ unsupported_reason }}
    </n-alert>

    <!-- 已组建：只报现场，不给改。换成员或换模式要先拆。 -->
    <div v-if="bond" class="bond-live">
      <div class="bond-live-head">
        <span class="bond-live-name">{{ bond.name }}</span>
        <span class="bond-live-mode">{{ mode_display }}</span>
        <span class="bond-live-miimon">{{
          t("config.bond_miimon_value", { n: bond.miimon_ms })
        }}</span>
      </div>
      <div class="bond-member-title">
        {{ t("config.bond_members_title") }}
        <span class="bond-member-meta"
          >{{ members.length }} / {{ store.view?.max_slaves ?? 8 }}</span
        >
      </div>
      <div v-if="members.length" class="bond-members">
        <div
          v-for="member in members"
          :key="member.name"
          class="bond-member-row"
        >
          <span class="bond-member-name">{{ member.name }}</span>
          <span
            class="bond-member-state"
            :class="member_state(member).ok ? 'is-ok' : 'is-bad'"
            >{{ member_state(member).text }}</span
          >
          <span class="bond-member-speed">{{ speed_text(member) }}</span>
          <span class="bond-member-duplex">{{
            bond_reading_text(member.duplex)
          }}</span>
          <n-tag
            v-if="bond.active_slave === member.name"
            size="small"
            :bordered="false"
            class="bond-member-active"
            >{{ t("config.bond_active_slave") }}</n-tag
          >
        </div>
      </div>
      <div v-else class="bond-member-empty">
        {{ t("config.bond_members_empty") }}
      </div>
      <div class="bond-feedback">{{ t("config.bond_time_hint") }}</div>
    </div>

    <!-- 未组建：表单 + 预演。 -->
    <n-form v-else label-placement="left" label-width="160">
      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.bond_name')" />
        </template>
        <n-select v-model:value="name" :options="name_options" />
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.bond_mode')" />
        </template>
        <n-radio-group v-model:value="mode" size="small">
          <n-radio-button value="802.3ad">802.3ad（LACP）</n-radio-button>
          <n-radio-button value="active-backup">active-backup</n-radio-button>
        </n-radio-group>
        <template #feedback>{{ mode_hint }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.bond_slaves')" />
        </template>
        <n-select
          v-model:value="slaves"
          multiple
          :max-tag-count="3"
          :options="slave_options"
          :placeholder="t('config.bond_slaves_placeholder')"
        />
        <template #feedback>
          <div class="bond-feedback">{{ slaves_feedback }}</div>
          <div
            v-if="blocked_text"
            class="bond-feedback bond-blocked"
            :title="blocked_text"
          >
            {{ blocked_text }}
          </div>
        </template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.bond_miimon')" />
        </template>
        <n-input-number
          v-model:value="miimon"
          :min="10"
          :max="1000"
          :step="10"
        />
        <template #feedback>{{ t("config.bond_miimon_feedback") }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.bond_preview')" />
        </template>
        <div class="bond-preview">
          <code
            v-for="(step, index) in preview_steps"
            :key="index"
            class="bond-preview-line"
            >{{ step }}</code
          >
        </div>
        <template #feedback>{{ t("config.bond_preview_note") }}</template>
      </n-form-item>
    </n-form>

    <n-modal
      v-model:show="show_confirm"
      preset="card"
      style="max-width: 560px"
      :title="t('config.bond_confirm_title')"
    >
      <div class="bond-feedback">{{ t("config.bond_confirm_body") }}</div>
      <div class="bond-preview">
        <code
          v-for="(step, index) in preview_steps"
          :key="index"
          class="bond-preview-line"
          >{{ step }}</code
        >
      </div>
      <template #footer>
        <div class="bond-actions">
          <n-button tertiary @click="show_confirm = false">{{
            t("config.bond_cancel")
          }}</n-button>
          <n-button
            type="primary"
            :loading="store.saving"
            @click="handle_create"
            >{{ t("config.bond_confirm_ok") }}</n-button
          >
        </div>
      </template>
    </n-modal>
  </n-card>
</template>

<style scoped>
.bond-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.bond-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.bond-alert {
  margin-top: 12px;
}

.bond-live {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}

.bond-live-head {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.bond-live-name {
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.bond-live-mode {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
}

.bond-live-miimon {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.bond-member-title {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
}

.bond-member-meta {
  font-size: 11px;
  line-height: 16px;
  font-weight: 400;
  color: var(--hig-text3);
}

.bond-members {
  margin-top: 4px;
}

.bond-member-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 18px;
}

.bond-member-row:last-child {
  border-bottom: 0;
}

.bond-member-name {
  flex: none;
  width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

/* 通/断只靠字色，不加底色块——同一行已经有一个 tag 了。 */
.bond-member-state {
  flex: none;
  width: 32px;
  color: var(--hig-text3);
}

.bond-member-state.is-ok {
  color: var(--hig-ok);
}

.bond-member-state.is-bad {
  color: var(--hig-warning);
}

.bond-member-speed {
  flex: none;
  width: 88px;
  color: var(--hig-text2);
  font-variant-numeric: tabular-nums;
}

.bond-member-duplex {
  flex: none;
  width: 56px;
  color: var(--hig-text3);
}

.bond-member-active {
  flex: none;
}

.bond-member-empty {
  display: flex;
  align-items: center;
  height: 32px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.bond-feedback {
  margin-top: 2px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.bond-blocked {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 预演清单：等宽、可换行，长命令不横向撑破卡片 */
.bond-preview {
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

.bond-preview-line {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text2);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  white-space: pre-wrap;
  word-break: break-all;
}

/* 窄窗口：成员行改两行，速率与模式不再挤在同一行被截断 */
@media (max-width: 640px) {
  .bond-member-row {
    display: grid;
    grid-template-columns: auto auto 1fr;
    grid-template-areas:
      "name state active"
      "speed speed duplex";
    row-gap: 2px;
    height: auto;
    padding: 8px 0;
  }
  .bond-member-name {
    grid-area: name;
    width: auto;
  }
  .bond-member-state {
    grid-area: state;
    width: auto;
  }
  .bond-member-active {
    grid-area: active;
    justify-self: end;
  }
  .bond-member-speed {
    grid-area: speed;
    width: auto;
  }
  .bond-member-duplex {
    grid-area: duplex;
    width: auto;
  }
}
</style>
