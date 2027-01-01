<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import LabelHint from "./LabelHint.vue";
import { useMdnsReflectStore } from "@/stores/mdns_reflect";
import type {
  MdnsReflectEvent,
  MdnsSourceAclMode,
} from "@/api/systemMdnsReflect";

const { t } = useI18n();
const message = useMessage();
const store = useMdnsReflectStore();

const WL_MAX = 32;
const IFACE_MAX = 8;
const SRC_MAX = 32;

const view = computed(() => store.view);
const draft = computed(() => store.draft);

const enabled = computed<boolean>({
  get: () => draft.value?.enabled ?? false,
  set: (value: boolean) => {
    if (draft.value) draft.value.enabled = value;
  },
});

/** 状态只看「要不要跑」和「有没有真的在跑」两件事。 */
const state = computed<{
  key: "off" | "running" | "stopped";
  type: "default" | "success" | "warning";
}>(() => {
  if (!enabled.value) return { key: "off", type: "default" };
  if (view.value?.running) return { key: "running", type: "success" };
  return { key: "stopped", type: "warning" };
});

const state_label = computed(() => t(`config.mdns_state_${state.value.key}`));

const iface_options = computed(() =>
  (view.value?.candidates ?? []).map((c) => ({
    label: t("config.mdns_iface_option", {
      name: c.name,
      state: c.ipv4 ?? t("config.mdns_iface_no_ipv4"),
    }),
    value: c.name,
  })),
);

/** 选中接口的可用性提醒：只提示，不拦保存——链路可能是刚拔插还没起来。 */
const iface_feedback = computed(() => {
  const picked = draft.value?.ifaces ?? [];
  const parts = [t("config.mdns_ifaces_feedback", { n: picked.length })];
  const candidates = view.value?.candidates ?? [];
  const sep = t("config.mdns_addr_sep");
  for (const name of picked) {
    const candidate = candidates.find((c) => c.name === name);
    if (!candidate) continue;
    // 两族各判各的：缺哪族就哪族只能收，另一族照样能发；一个接口合成一句，不按族拆句。
    const missing: string[] = [];
    if (!candidate.ipv4) missing.push(t("config.mdns_addr_v4"));
    if (!candidate.ipv6) missing.push(t("config.mdns_addr_v6"));
    if (missing.length) {
      parts.push(
        t("config.mdns_iface_no_addr", { name, list: missing.join(sep) }),
      );
    } else if (candidate.state !== "up") {
      parts.push(t("config.mdns_ifaces_down", { name }));
    }
  }
  return parts.join("；");
});

const whitelist_input = ref("");

const whitelist_feedback = computed(() => {
  const count = draft.value?.whitelist.length ?? 0;
  return `${t("config.mdns_whitelist_count", { n: count })}；${t(
    "config.mdns_whitelist_rule",
  )}`;
});

const ttl_feedback = computed(() => {
  const n = draft.value?.cache_ttl_secs ?? 0;
  if (n <= 0) return t("config.mdns_ttl_feedback_off");
  return t("config.mdns_ttl_feedback", { n });
});

const acl = computed(() => draft.value?.source_acl ?? null);

/** 「全部设备 / 只允许列表内设备」两态；切到允许列表时列表为空也得让人先加，保存才拦。 */
const source_mode = computed<MdnsSourceAclMode>({
  get: () => acl.value?.mode ?? "open",
  set: (value: MdnsSourceAclMode) => {
    if (acl.value) acl.value.mode = value;
  },
});

const source_input = ref("");

/** MAC 归一化：冒号、短横、点分、裸十六进制都收，与后端同一套规则。 */
function normalize_mac(raw: string): string | null {
  const hex = raw
    .trim()
    .toLowerCase()
    .replace(/[:\-.\s]/g, "");
  if (!/^[0-9a-f]{12}$/.test(hex)) return null;
  if (/^0{12}$/.test(hex) || /^f{12}$/.test(hex)) return null;
  return hex.match(/.{2}/g)!.join(":");
}

const source_feedback = computed(() => {
  const count = acl.value?.entries.length ?? 0;
  return `${t("config.mdns_source_count", { n: count })}；${t(
    "config.mdns_source_rule",
  )}`;
});

function add_source() {
  if (!acl.value) return;
  const mac = normalize_mac(source_input.value);
  if (!mac) {
    message.warning(t("config.mdns_source_invalid"));
    return;
  }
  if (acl.value.entries.includes(mac)) {
    message.warning(t("config.mdns_source_dup"));
    return;
  }
  if (acl.value.entries.length >= SRC_MAX) {
    message.warning(t("config.mdns_source_full"));
    return;
  }
  acl.value.entries.push(mac);
  source_input.value = "";
}

function remove_source(mac: string) {
  if (!acl.value) return;
  acl.value.entries = acl.value.entries.filter((m) => m !== mac);
}

function add_service() {
  if (!draft.value) return;
  const value = whitelist_input.value.trim().toLowerCase();
  if (!value) return;
  if (!/^_[a-z0-9-]+\._(tcp|udp)$/.test(value)) {
    message.warning(t("config.mdns_whitelist_invalid"));
    return;
  }
  if (draft.value.whitelist.includes(value)) {
    message.warning(t("config.mdns_whitelist_dup"));
    return;
  }
  if (draft.value.whitelist.length >= WL_MAX) {
    message.warning(t("config.mdns_whitelist_full"));
    return;
  }
  draft.value.whitelist.push(value);
  whitelist_input.value = "";
}

function remove_service(name: string) {
  if (!draft.value) return;
  draft.value.whitelist = draft.value.whitelist.filter((s) => s !== name);
}

const stats = computed(() => view.value?.stats ?? null);

const stats_text = computed(() => {
  const s = stats.value;
  if (!s) return "";
  return t("config.mdns_stats", {
    seen: s.seen,
    seen6: s.seen_ipv6,
    reflected: s.reflected,
    reflected6: s.reflected_ipv6,
    no_service: s.dropped_no_service,
    not_allowed: s.dropped_not_allowed,
    source: s.dropped_source,
    cache: s.dropped_cache,
    parse: s.dropped_parse,
    send: s.dropped_send,
  });
});

const last_reflected = computed(() => {
  const at = stats.value?.last_reflected_at ?? null;
  return at === null
    ? t("config.mdns_never")
    : t("config.mdns_last_reflected", { time: clock(at) });
});

function clock(seconds: number): string {
  const d = new Date(seconds * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

const events = computed<MdnsReflectEvent[]>(() => view.value?.events ?? []);

const kind_label = (kind: string) => {
  switch (kind) {
    case "reflected":
      return t("config.mdns_kind_reflected");
    case "not_allowed":
      return t("config.mdns_kind_not_allowed");
    case "denied_source":
      return t("config.mdns_kind_denied_source");
    case "parse_error":
      return t("config.mdns_kind_parse_error");
    case "send_error":
      return t("config.mdns_kind_send_error");
    case "iface_error":
      return t("config.mdns_kind_iface_error");
    default:
      return kind;
  }
};

const kind_type = (kind: string) => {
  if (kind === "reflected") return "success";
  if (kind === "not_allowed" || kind === "denied_source") return "warning";
  return "error";
};

/** 入口 -> 出口；单接口事件（白名单外、解析失败）只有一个接口名。 */
function path_text(event: MdnsReflectEvent): string {
  return event.targets.length > 0
    ? `${event.iface} → ${event.targets.join(", ")}`
    : event.iface;
}

async function handleSave() {
  try {
    await store.save();
    message.success(t("config.save_success"));
  } catch (error: any) {
    message.error(`${t("config.save_failed")}: ${error?.message ?? error}`);
  }
}

async function handleClear() {
  try {
    await store.clearEvents();
    message.success(t("config.mdns_events_clear"));
  } catch (error: any) {
    message.error(`${t("config.save_failed")}: ${error?.message ?? error}`);
  }
}

let timer: ReturnType<typeof setInterval> | null = null;

onMounted(async () => {
  // 设置页整体加载时已经拉过一次，这里只在单独挂载时补一次，避免重复请求。
  if (!store.available) await store.load();
  // 运行时读数与日志每 10 秒自己刷；草稿脏时只刷读数，不动用户正在改的配置。
  timer = setInterval(() => store.refresh(), 10000);
});

onUnmounted(() => {
  if (timer !== null) clearInterval(timer);
  timer = null;
});
</script>

<template>
  <n-card :title="t('config.mdns_title')">
    <template #header-extra>
      <div class="mdns-actions">
        <n-tag :type="state.type" size="small" :bordered="false">{{
          state_label
        }}</n-tag>
        <n-button
          type="primary"
          :loading="store.saving"
          :disabled="store.loading || !draft"
          @click="handleSave"
          >{{ t("config.mdns_save") }}</n-button
        >
      </div>
    </template>

    <div class="mdns-hint">{{ t("config.mdns_desc") }}</div>

    <n-alert
      v-if="store.error"
      type="error"
      :show-icon="false"
      class="mdns-alert"
    >
      {{ store.error }}
    </n-alert>

    <ul v-if="view && view.notes.length" class="mdns-notes">
      <li v-for="note in view.notes" :key="note">{{ note }}</li>
    </ul>

    <div class="mdns-switch-row">
      <div class="mdns-switch-text" @click="enabled = !enabled">
        <div class="mdns-switch-title">{{ t("config.mdns_enabled") }}</div>
        <div class="mdns-switch-hint">
          {{ t("config.mdns_enabled_hint") }}
        </div>
      </div>
      <n-switch v-model:value="enabled" :disabled="!draft" />
    </div>

    <n-form v-if="draft" label-placement="left" label-width="160">
      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.mdns_ifaces')" />
        </template>
        <n-select
          v-model:value="draft.ifaces"
          multiple
          :max-tag-count="2"
          :options="iface_options"
          :placeholder="t('config.mdns_ifaces_placeholder')"
        />
        <template #feedback>{{ iface_feedback }}</template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.mdns_whitelist')" />
        </template>
        <div class="mdns-wl">
          <div class="mdns-wl-row">
            <n-input
              v-model:value="whitelist_input"
              :placeholder="t('config.mdns_whitelist_placeholder')"
              @keyup.enter="add_service"
            />
            <n-button
              secondary
              :disabled="draft.whitelist.length >= WL_MAX"
              @click="add_service"
              >{{ t("config.mdns_whitelist_add") }}</n-button
            >
          </div>
        </div>
        <template #feedback>
          <div v-if="draft.whitelist.length" class="mdns-wl-tags">
            <n-tag
              v-for="service in draft.whitelist"
              :key="service"
              size="small"
              :bordered="false"
              closable
              @close="remove_service(service)"
              >{{ service }}</n-tag
            >
          </div>
          <div class="mdns-feedback">{{ whitelist_feedback }}</div>
        </template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.mdns_source')" />
        </template>
        <n-radio-group v-model:value="source_mode" size="small">
          <n-radio-button value="open">{{
            t("config.mdns_source_mode_open")
          }}</n-radio-button>
          <n-radio-button value="allowlist">{{
            t("config.mdns_source_mode_allowlist")
          }}</n-radio-button>
        </n-radio-group>
        <template #feedback>{{ t("config.mdns_source_hint") }}</template>
      </n-form-item>

      <n-form-item v-if="source_mode === 'allowlist'">
        <template #label>
          <LabelHint :label="t('config.mdns_source_list')" />
        </template>
        <div class="mdns-wl">
          <div class="mdns-wl-row">
            <n-input
              v-model:value="source_input"
              :placeholder="t('config.mdns_source_placeholder')"
              @keyup.enter="add_source"
            />
            <n-button
              secondary
              :disabled="(acl?.entries.length ?? 0) >= SRC_MAX"
              @click="add_source"
              >{{ t("config.mdns_source_add") }}</n-button
            >
          </div>
        </div>
        <template #feedback>
          <div v-if="acl?.entries.length" class="mdns-wl-tags">
            <n-tag
              v-for="mac in acl.entries"
              :key="mac"
              size="small"
              :bordered="false"
              closable
              @close="remove_source(mac)"
              >{{ mac }}</n-tag
            >
          </div>
          <div v-else class="mdns-feedback mdns-warn">
            {{ t("config.mdns_source_none") }}
          </div>
          <div class="mdns-feedback">{{ source_feedback }}</div>
        </template>
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint :label="t('config.mdns_ttl')" />
        </template>
        <n-input-number
          v-model:value="draft.cache_ttl_secs"
          :min="0"
          :max="60"
        />
        <template #feedback>{{ ttl_feedback }}</template>
      </n-form-item>
    </n-form>

    <div v-if="stats" class="mdns-stats">
      {{ stats_text }}
      <span class="mdns-stats-sep">·</span>
      {{ last_reflected }}
      <span class="mdns-stats-sep">·</span>
      {{ t("config.mdns_family_line") }}
    </div>

    <div class="mdns-log-head">
      <div>
        <span class="mdns-log-title">{{ t("config.mdns_events_title") }}</span>
        <span class="mdns-log-meta">{{ t("config.mdns_events_keep") }}</span>
      </div>
      <n-button
        text
        type="primary"
        :loading="store.clearing"
        :disabled="!events.length"
        @click="handleClear"
        >{{ t("config.mdns_events_clear") }}</n-button
      >
    </div>

    <div v-if="events.length" class="mdns-log">
      <div
        v-for="(event, index) in events"
        :key="`${event.at}-${index}`"
        class="mdns-log-row"
      >
        <span class="mdns-log-time">{{ clock(event.at) }}</span>
        <span
          v-if="event.family !== '-'"
          class="mdns-log-family"
          :class="`is-${event.family}`"
          :title="event.family === 'v6' ? 'IPv6' : 'IPv4'"
          >{{
            event.family === "v6"
              ? t("config.mdns_family_v6")
              : t("config.mdns_family_v4")
          }}</span
        >
        <n-tag
          class="mdns-log-kind"
          size="small"
          :type="kind_type(event.kind) as any"
          :bordered="false"
          >{{ kind_label(event.kind) }}</n-tag
        >
        <span class="mdns-log-path" :title="path_text(event)">{{
          path_text(event)
        }}</span>
        <span class="mdns-log-detail" :title="event.detail">{{
          event.detail
        }}</span>
      </div>
    </div>
    <div v-else class="mdns-log-empty">{{ t("config.mdns_events_empty") }}</div>
  </n-card>
</template>

<style scoped>
.mdns-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.mdns-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.mdns-alert {
  margin-top: 12px;
}

.mdns-notes {
  margin: 12px 0 0;
  padding: 0 0 0 16px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
  list-style: disc;
}

/* 整行可点的开关行：标题 + 说明在左，开关在右。 */
.mdns-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 0;
  padding: 18px 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}

.mdns-switch-row > :deep(.n-switch) {
  flex: 0 0 auto;
}

.mdns-switch-text {
  flex: 1 1 auto;
  min-width: 0;
  cursor: pointer;
}

.mdns-switch-title {
  font-size: 13px;
  line-height: 20px;
  font-weight: 500;
  color: var(--hig-text);
}

.mdns-switch-hint {
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.mdns-wl {
  width: 100%;
  min-width: 0;
}

.mdns-wl-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.mdns-wl-row :deep(.n-input) {
  flex: 1 1 auto;
  min-width: 0;
}

/* 白名单条目写在反馈行里：表单行第一行固定 32px，塞两行会压到下一行去。 */
.mdns-wl-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 4px;
}

.mdns-feedback {
  margin-top: 2px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

/* 允许列表为空：保存会被后端拒绝，这里先给出可读的原因。 */
.mdns-warn {
  color: var(--hig-warning);
}

.mdns-stats {
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.mdns-stats-sep {
  margin: 0 4px;
}

.mdns-log-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}

.mdns-log-title {
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
}

.mdns-log-meta {
  margin-left: 8px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.mdns-log {
  margin-top: 4px;
}

.mdns-log-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 18px;
}

.mdns-log-row:last-child {
  border-bottom: 0;
}

.mdns-log-time {
  flex: none;
  width: 60px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.mdns-log-kind {
  flex: none;
}

/* 地址族标记：定宽小写字，配色只靠语气区分，不加底色块。 */
.mdns-log-family {
  flex: none;
  width: 16px;
  font-size: 11px;
  line-height: 16px;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  text-align: center;
  color: var(--hig-text3);
}

.mdns-log-family.is-v6 {
  color: var(--hig-text2);
}

.mdns-log-path {
  flex: none;
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text2);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.mdns-log-detail {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text3);
}

.mdns-log-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 40px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

/* 窄窗口：接口 → 接在时间与类型下面一行，避免三者挤在一行被截断。 */
@media (max-width: 640px) {
  .mdns-log-row {
    display: grid;
    grid-template-columns: auto auto auto 1fr;
    grid-template-areas:
      "time family kind ."
      "path path path detail";
    row-gap: 2px;
    height: auto;
    padding: 8px 0;
    align-items: center;
  }
  .mdns-log-time {
    grid-area: time;
    width: auto;
  }
  .mdns-log-family {
    grid-area: family;
    width: auto;
  }
  .mdns-log-kind {
    grid-area: kind;
  }
  .mdns-log-path {
    grid-area: path;
    max-width: none;
  }
  .mdns-log-detail {
    grid-area: detail;
    text-align: right;
  }
}
</style>
