<script setup lang="ts">
import {
  NAlert,
  NButton,
  NCard,
  NInput,
  NModal,
  NSpin,
  NTag,
  useDialog,
  useMessage,
} from "naive-ui";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import {
  create_config_revision,
  diff_config_revision,
  download_config_revision,
  get_config_revision,
  list_config_revisions,
  restore_config_revision,
  type ConfigRevisionDiff,
  type ConfigRevisionMeta,
} from "@/api/systemConfigRevision";
import { applySafeModeRevision } from "@/api/safeMode";

const { t, locale } = useI18n();
const message = useMessage();
const dialog = useDialog();

const revisions = ref<ConfigRevisionMeta[]>([]);
const current_id = ref<string | null>(null);
const max_revisions = ref(200);
const loading = ref(false);
const load_error = ref("");
const reason = ref("");
const create_busy = ref(false);

const view_open = ref(false);
const view_busy = ref(false);
const view_meta = ref<ConfigRevisionMeta | null>(null);
const view_content = ref("");

const diff_open = ref(false);
const diff_busy = ref(false);
const diff_meta = ref<ConfigRevisionMeta | null>(null);
const diff_data = ref<ConfigRevisionDiff | null>(null);

const restore_busy = ref<string | null>(null);
const safe_busy = ref<string | null>(null);

const date_fmt = computed(
  () =>
    new Intl.DateTimeFormat(
      locale.value?.startsWith("en") ? "en-US" : "zh-CN",
      { dateStyle: "medium", timeStyle: "short" },
    ),
);

function format_time(ts: number): string {
  if (!ts) return "—";
  // 后端可能给秒级 epoch，秒级先补成毫秒，避免整列显示成 1970 年。
  const ms = ts < 1e12 ? ts * 1000 : ts;
  return date_fmt.value.format(new Date(ms));
}

function format_bytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MiB`;
}

function short_hash(hash: string): string {
  return hash ? hash.slice(0, 12) : "—";
}

function error_text(error: unknown): string {
  const anyError = error as any;
  return anyError?.message ? String(anyError.message) : String(error);
}

async function refresh() {
  loading.value = true;
  load_error.value = "";
  try {
    const result = await list_config_revisions();
    revisions.value = result.revisions ?? [];
    current_id.value = result.current_id;
    max_revisions.value = result.max_revisions ?? 200;
  } catch (error) {
    load_error.value = error_text(error);
    revisions.value = [];
    current_id.value = null;
  } finally {
    loading.value = false;
  }
}

async function create_snapshot() {
  if (create_busy.value) return;
  create_busy.value = true;
  try {
    await create_config_revision(reason.value.trim());
    reason.value = "";
    message.success(t("config.history_create_success"));
    await refresh();
  } catch {
    // The shared axios interceptor already shows the API error.
  } finally {
    create_busy.value = false;
  }
}

async function open_view(meta: ConfigRevisionMeta) {
  view_meta.value = meta;
  view_content.value = "";
  view_open.value = true;
  view_busy.value = true;
  try {
    const detail = await get_config_revision(meta.id);
    view_meta.value = detail.meta;
    view_content.value = detail.content;
  } catch {
    view_open.value = false;
  } finally {
    view_busy.value = false;
  }
}

async function open_diff(meta: ConfigRevisionMeta) {
  diff_meta.value = meta;
  diff_data.value = null;
  diff_open.value = true;
  diff_busy.value = true;
  try {
    diff_data.value = await diff_config_revision(meta.id);
  } catch {
    diff_open.value = false;
  } finally {
    diff_busy.value = false;
  }
}

async function download(meta: ConfigRevisionMeta) {
  try {
    await download_config_revision(meta);
  } catch {
    // The shared axios interceptor already shows the API error.
  }
}

function confirm_restore(meta: ConfigRevisionMeta) {
  dialog.warning({
    title: t("config.history_restore_title"),
    content: t("config.history_restore_confirm"),
    positiveText: t("config.history_restore_confirm_btn"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      restore_busy.value = meta.id;
      try {
        const result = await restore_config_revision(meta.id);
        message.success(
          t("config.history_restore_staged", { backup: result.backup_id }),
        );
      } catch {
        // The shared axios interceptor already shows the API error.
      } finally {
        restore_busy.value = null;
      }
    },
  });
}

function confirm_safe_apply(meta: ConfigRevisionMeta) {
  dialog.warning({
    title: t("config.history_safe_title"),
    content: t("config.history_safe_confirm"),
    positiveText: t("config.history_safe_confirm_btn"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      safe_busy.value = meta.id;
      try {
        const result = await applySafeModeRevision(meta.id);
        message.success(
          t("config.history_safe_applied", {
            backup: result.backup_revision ?? "—",
          }),
          { duration: 8000 },
        );
      } catch {
        // The shared axios interceptor already shows the API error.
      } finally {
        safe_busy.value = null;
      }
    },
  });
}

onMounted(refresh);

defineExpose({ refresh });
</script>

<template>
  <n-card :title="t('config.history_title')" id="config-history">
    <div class="cfh-head">
      <p class="cfh-desc">
        {{ t("config.history_desc") }}
        <span class="cfh-limit"
          >{{ revisions.length }}/{{ max_revisions }}</span
        >
      </p>
      <div class="cfh-create">
        <NInput
          v-model:value="reason"
          clearable
          :placeholder="t('config.history_reason_ph')"
          :disabled="create_busy"
          @keyup.enter="create_snapshot"
        />
        <NButton
          type="primary"
          ghost
          :loading="create_busy"
          @click="create_snapshot"
        >
          {{ t("config.history_create") }}
        </NButton>
      </div>
    </div>

    <NAlert v-if="load_error" type="error" :show-icon="false" class="cfh-alert">
      {{ t("config.history_load_failed") }} · {{ load_error }}
    </NAlert>

    <NSpin :show="loading">
      <div class="cfh-table-wrap">
        <table class="cfh-table">
          <thead>
            <tr>
              <th>{{ t("config.history_col_time") }}</th>
              <th>{{ t("config.history_col_reason") }}</th>
              <th>{{ t("config.history_col_version") }}</th>
              <th>{{ t("config.history_col_size") }}</th>
              <th>{{ t("config.history_col_hash") }}</th>
              <th class="cfh-col-actions">
                {{ t("config.history_col_actions") }}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="meta in revisions" :key="meta.id">
              <td class="cfh-nowrap">
                <span class="cfh-time">{{ format_time(meta.created_at) }}</span>
                <NTag
                  v-if="meta.id === current_id"
                  size="tiny"
                  type="success"
                  :bordered="false"
                >
                  {{ t("config.history_current") }}
                </NTag>
              </td>
              <td class="cfh-reason">{{ meta.reason || "—" }}</td>
              <td class="cfh-nowrap">{{ meta.version }}</td>
              <td class="cfh-nowrap">{{ format_bytes(meta.bytes) }}</td>
              <td class="cfh-nowrap cfh-mono">{{ short_hash(meta.sha256) }}</td>
              <td class="cfh-col-actions">
                <div class="cfh-actions">
                  <button
                    type="button"
                    class="list-act is-muted"
                    @click="open_view(meta)"
                  >
                    {{ t("config.history_action_view") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-muted"
                    @click="open_diff(meta)"
                  >
                    {{ t("config.history_action_diff") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-muted"
                    @click="download(meta)"
                  >
                    {{ t("config.history_action_download") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-warn"
                    :disabled="safe_busy === meta.id"
                    @click="confirm_safe_apply(meta)"
                  >
                    {{ t("config.history_action_safe_apply") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-danger"
                    :disabled="restore_busy === meta.id"
                    @click="confirm_restore(meta)"
                  >
                    {{ t("config.history_action_restore") }}
                  </button>
                </div>
              </td>
            </tr>
            <tr v-if="!revisions.length && !loading">
              <td colspan="6" class="cfh-empty">
                {{ t("config.history_empty") }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </NSpin>

    <p class="cfh-note">{{ t("config.history_auto_note") }}</p>

    <NModal
      v-model:show="view_open"
      preset="card"
      :title="t('config.history_view_title', { id: view_meta?.id ?? '' })"
      class="cfh-modal"
      style="width: min(860px, 96vw)"
    >
      <div class="cfh-meta">
        <span>{{ format_time(view_meta?.created_at ?? 0) }}</span>
        <span>{{ view_meta?.version }}</span>
        <span>{{ format_bytes(view_meta?.bytes ?? 0) }}</span>
        <span class="cfh-mono">{{ short_hash(view_meta?.sha256 ?? "") }}</span>
      </div>
      <NSpin :show="view_busy">
        <pre class="cfh-code">{{ view_content || (view_busy ? "" : "—") }}</pre>
      </NSpin>
    </NModal>

    <NModal
      v-model:show="diff_open"
      preset="card"
      :title="t('config.history_diff_title')"
      class="cfh-modal"
      style="width: min(980px, 96vw)"
    >
      <NSpin :show="diff_busy">
        <div v-if="diff_data" class="cfh-diff-head">
          <span>
            {{
              t("config.history_diff_summary", {
                added: diff_data.added,
                removed: diff_data.removed,
              })
            }}
          </span>
          <span class="cfh-mono">
            {{ short_hash(diff_data.left_id) }} →
            {{ short_hash(diff_data.right_id) }}
          </span>
        </div>
        <NAlert
          v-if="diff_data?.truncated"
          type="warning"
          :show-icon="false"
          class="cfh-alert"
        >
          {{ t("config.history_diff_truncated") }}
        </NAlert>
        <div v-if="diff_data" class="cfh-diff">
          <div
            v-for="(line, index) in diff_data.lines"
            :key="`${index}-${line.kind}`"
            class="cfh-diff-line"
            :class="`is-${line.kind}`"
          >
            <span class="cfh-diff-mark">{{
              line.kind === "add" ? "+" : line.kind === "remove" ? "-" : " "
            }}</span>
            <span class="cfh-diff-text">{{ line.text || " " }}</span>
          </div>
          <div
            v-if="!diff_data.lines.length && !diff_data.truncated"
            class="cfh-empty"
          >
            {{ t("config.history_diff_empty") }}
          </div>
        </div>
      </NSpin>
    </NModal>
  </n-card>
</template>

<style scoped>
.cfh-head {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.cfh-desc {
  margin: 0;
  color: var(--n-text-color-3);
  line-height: 1.6;
}

.cfh-limit {
  float: right;
  font-variant-numeric: tabular-nums;
  color: var(--n-text-color-3);
}

.cfh-create {
  display: flex;
  gap: 8px;
  align-items: center;
}

.cfh-create :deep(.n-input) {
  flex: 1 1 auto;
  min-width: 0;
}

.cfh-alert {
  margin: 12px 0;
}

.cfh-table-wrap {
  overflow-x: auto;
  margin-top: 12px;
}

.cfh-table {
  width: 100%;
  min-width: 860px;
  border-collapse: collapse;
}

.cfh-table th,
.cfh-table td {
  padding: 0 12px;
  text-align: left;
  border-bottom: 1px solid var(--n-border-color);
  vertical-align: middle;
}

.cfh-table th {
  height: 36px;
  font-size: 12px;
  font-weight: 600;
  color: var(--n-text-color-3);
  white-space: nowrap;
}

.cfh-table td {
  height: 40px;
}

.cfh-nowrap {
  white-space: nowrap;
}

.cfh-time {
  display: inline-block;
  margin-right: 6px;
  font-variant-numeric: tabular-nums;
}

.cfh-reason {
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cfh-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.cfh-actions {
  display: flex;
  flex-wrap: nowrap;
  gap: 10px;
}

.cfh-col-actions {
  width: 1%;
  min-width: 300px;
  white-space: nowrap;
}

.cfh-empty {
  height: auto !important;
  padding: 20px 12px;
  text-align: center;
  color: var(--n-text-color-3);
}

.cfh-note {
  margin: 10px 0 0;
  font-size: 12px;
  color: var(--n-text-color-3);
}

.cfh-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  margin-bottom: 10px;
  font-size: 12px;
  color: var(--n-text-color-3);
}

.cfh-code {
  max-height: 62vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border-radius: 8px;
  border: 1px solid var(--n-border-color);
  background: var(--n-code-color, rgba(127, 127, 127, 0.08));
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.55;
}

.cfh-diff-head {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 10px;
  font-size: 12px;
}

.cfh-diff {
  max-height: 62vh;
  overflow: auto;
  border: 1px solid var(--n-border-color);
  border-radius: 8px;
}

.cfh-diff-line {
  display: flex;
  gap: 8px;
  padding: 1px 10px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.cfh-diff-line.is-add {
  background: rgba(24, 160, 88, 0.14);
}

.cfh-diff-line.is-remove {
  background: rgba(208, 48, 80, 0.14);
}

.cfh-diff-mark {
  flex: 0 0 1ch;
  opacity: 0.7;
}

.cfh-diff-text {
  flex: 1 1 auto;
  min-width: 0;
}

@media (max-width: 760px) {
  .cfh-create {
    flex-direction: column;
    align-items: stretch;
  }

  .cfh-create :deep(.n-button) {
    width: 100%;
  }

  .cfh-table {
    min-width: 860px;
  }
}
</style>
