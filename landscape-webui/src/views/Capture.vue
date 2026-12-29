<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  delete_capture,
  download_capture,
  get_capture,
  start_capture,
  stop_capture,
  type CaptureItem,
  type CaptureSnapshot,
} from "@/api/systemCapture";
import { computed, onBeforeUnmount, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NInput,
  NInputNumber,
  NPopconfirm,
  NSelect,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();

const snapshot = ref<CaptureSnapshot>({
  supported: true,
  dir: "",
  ifaces: [],
  captures: [],
});
const loading = ref(true);
const loadError = ref("");
const starting = ref(false);
const busyId = ref("");
const form = reactive({
  iface: "",
  filter: "",
  note: "",
  seconds: 120,
});

let pollTimer: number | undefined;

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: `${item.name} · ${item.state || "unknown"}`,
    value: item.name,
  })),
);

const canStart = computed(
  () =>
    snapshot.value.supported &&
    form.iface.length > 0 &&
    form.seconds >= 10 &&
    form.seconds <= 3600,
);

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function formatTime(secs: number): string {
  if (!secs) return "—";
  return new Date(secs * 1000).toLocaleString("zh-CN", { hour12: false });
}

function formatSize(bytes: number): string {
  if (bytes <= 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function formatDuration(secs: number): string {
  if (secs <= 0) return "0 秒";
  if (secs < 60) return `${secs} 秒`;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return s ? `${m} 分 ${s} 秒` : `${m} 分`;
}

async function refresh(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    snapshot.value = await get_capture();
    if (
      form.iface &&
      !snapshot.value.ifaces.some((item) => item.name === form.iface)
    ) {
      form.iface = snapshot.value.ifaces[0]?.name ?? "";
    }
    if (!form.iface && snapshot.value.ifaces.length > 0) {
      form.iface = snapshot.value.ifaces[0].name;
    }
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(async () => {
  await refresh();
  pollTimer = window.setInterval(() => {
    if (document.hidden || loading.value) return;
    if (snapshot.value.captures.some((item) => item.running)) {
      void refresh(true);
    }
  }, 5000);
});

onBeforeUnmount(() => {
  if (pollTimer) window.clearInterval(pollTimer);
});

async function start() {
  if (!canStart.value) {
    message.warning(t("capture.form_incomplete"));
    return;
  }
  starting.value = true;
  try {
    await start_capture({
      iface: form.iface,
      filter: form.filter.trim(),
      note: form.note.trim(),
      seconds: Number(form.seconds),
    });
    message.success(t("capture.started"));
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    starting.value = false;
  }
}

async function stop(item: CaptureItem) {
  busyId.value = item.id;
  try {
    await stop_capture(item.id);
    message.success(t("capture.stopped_ok"));
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busyId.value = "";
  }
}

async function remove(item: CaptureItem) {
  busyId.value = item.id;
  try {
    await delete_capture(item.id);
    message.success(t("capture.deleted"));
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busyId.value = "";
  }
}

async function download(item: CaptureItem) {
  busyId.value = item.id;
  try {
    const blob = await download_capture(item.id);
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${item.id}.pcap`;
    a.click();
    URL.revokeObjectURL(url);
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busyId.value = "";
  }
}
</script>

<template>
  <div class="pg">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("capture.title") }}</h1>
        <div class="pg-lede">{{ t("capture.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh()" />
    </div>

    <div v-if="loadError" class="cap-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="cap-alert">
      {{ t("capture.unsupported") }}
    </div>

    <section class="pg-card cap-form-card">
      <div class="cap-card-head">
        <div>
          <strong>{{ t("capture.start_title") }}</strong>
          <span class="cap-sub">{{ t("capture.start_desc") }}</span>
        </div>
        <span v-if="snapshot.dir" class="cap-dir" :title="snapshot.dir">{{
          snapshot.dir
        }}</span>
      </div>
      <div class="cap-form">
        <label class="cap-field">
          <span>{{ t("capture.field_iface") }}</span>
          <n-select
            v-model:value="form.iface"
            :options="ifaceOptions"
            :disabled="ifaceOptions.length === 0"
            :placeholder="t('capture.iface_ph')"
          />
        </label>
        <label class="cap-field cap-field-wide">
          <span>{{ t("capture.field_filter") }}</span>
          <n-input
            v-model:value="form.filter"
            :maxlength="200"
            :placeholder="t('capture.filter_ph')"
          />
        </label>
        <label class="cap-field">
          <span>{{ t("capture.field_seconds") }}</span>
          <n-input-number
            v-model:value="form.seconds"
            :min="10"
            :max="3600"
            :step="10"
            :show-button="false"
          />
        </label>
        <label class="cap-field">
          <span>{{ t("capture.field_note") }}</span>
          <n-input
            v-model:value="form.note"
            :maxlength="80"
            :placeholder="t('capture.note_ph')"
          />
        </label>
        <div class="cap-form-action">
          <n-button
            type="primary"
            size="small"
            :loading="starting"
            :disabled="!canStart"
            @click="start"
            >{{ t("capture.start") }}</n-button
          >
        </div>
      </div>
      <div class="cap-hint">{{ t("capture.hint") }}</div>
    </section>

    <section class="pg-card cap-list-card">
      <div class="cap-card-head">
        <div>
          <strong>{{ t("capture.list_title") }}</strong>
          <span class="cap-sub">{{ t("capture.list_desc") }}</span>
        </div>
        <span class="cap-count">{{
          t("capture.count", { n: snapshot.captures.length })
        }}</span>
      </div>

      <div class="cap-table-wrap">
        <table class="cap-table">
          <thead>
            <tr>
              <th>{{ t("capture.col_time") }}</th>
              <th>{{ t("capture.col_iface") }}</th>
              <th>{{ t("capture.col_filter") }}</th>
              <th class="num">{{ t("capture.col_duration") }}</th>
              <th class="num">{{ t("capture.col_size") }}</th>
              <th>{{ t("capture.col_status") }}</th>
              <th class="act">{{ t("capture.col_actions") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in snapshot.captures" :key="item.id">
              <td class="time">{{ formatTime(item.created_at) }}</td>
              <td class="mono">{{ item.iface }}</td>
              <td class="filter" :title="item.filter || item.note">
                <span class="filter-text">{{ item.filter || "—" }}</span>
                <span v-if="item.note" class="note">{{ item.note }}</span>
              </td>
              <td class="num">{{ formatDuration(item.duration) }}</td>
              <td class="num">{{ formatSize(item.size) }}</td>
              <td>
                <span class="cap-status" :class="`is-${item.status}`">
                  <i></i>{{ t(`capture.status_${item.status}`) }}
                </span>
                <span
                  v-if="item.last_error"
                  class="cap-error"
                  :title="item.last_error"
                  >{{ item.last_error }}</span
                >
              </td>
              <td class="act">
                <div class="cap-actions">
                  <button
                    v-if="item.running"
                    type="button"
                    class="list-act is-muted"
                    :disabled="busyId === item.id"
                    @click="stop(item)"
                  >
                    {{ t("capture.stop") }}
                  </button>
                  <button
                    v-if="!item.running"
                    type="button"
                    class="list-act is-muted"
                    :disabled="busyId === item.id"
                    @click="download(item)"
                  >
                    {{ t("capture.download") }}
                  </button>
                  <n-popconfirm @positive-click="remove(item)">
                    <template #trigger>
                      <button
                        type="button"
                        class="list-act is-danger"
                        :disabled="busyId === item.id"
                      >
                        {{ t("common.delete") }}
                      </button>
                    </template>
                    {{ t("capture.delete_confirm") }}
                  </n-popconfirm>
                </div>
              </td>
            </tr>
            <tr v-if="loading">
              <td colspan="7">
                <div class="cap-empty">{{ t("common.loading") }}</div>
              </td>
            </tr>
            <tr v-else-if="snapshot.captures.length === 0">
              <td colspan="7">
                <div class="cap-empty">{{ t("capture.empty") }}</div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </div>
</template>

<style scoped>
.cap-alert {
  margin: 0 0 12px;
  padding: 10px 12px;
  border: 1px solid
    color-mix(in srgb, var(--hig-warn) 40%, var(--hig-separator));
  border-radius: var(--hig-r-ctl);
  background: color-mix(in srgb, var(--hig-warn) 8%, var(--hig-card));
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.cap-form-card,
.cap-list-card {
  margin-bottom: 20px;
  min-width: 0;
}

.cap-card-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--hig-separator);
}

.cap-card-head strong {
  display: block;
  font-size: 15px;
  line-height: 22px;
  color: var(--hig-text);
}

.cap-sub {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.cap-dir,
.cap-count {
  margin-left: auto;
  flex: none;
  max-width: 45%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: var(--hig-text3);
}

.cap-form {
  display: grid;
  grid-template-columns: 220px minmax(0, 1fr) 160px 220px auto;
  gap: 16px;
  align-items: end;
  padding: 16px 0 4px;
}

.cap-field {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.cap-field > span {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.cap-field-wide {
  min-width: 0;
}

.cap-form-action {
  display: flex;
  justify-content: flex-end;
}

.cap-hint {
  padding-top: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.cap-table-wrap {
  overflow-x: auto;
}

.cap-table {
  width: 100%;
  min-width: 720px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.cap-table th {
  height: 36px;
  padding: 0 12px;
  background: var(--hig-field);
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
}

.cap-table th:first-child,
.cap-table td:first-child {
  padding-left: 20px;
}

.cap-table th:last-child,
.cap-table td:last-child {
  padding-right: 20px;
}

.cap-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.cap-table tbody tr:last-child td {
  border-bottom: none;
}

.cap-table th:nth-child(1) {
  width: 17%;
}

.cap-table th:nth-child(2) {
  width: 12%;
}

.cap-table th:nth-child(3) {
  width: 22%;
}

.cap-table th:nth-child(4) {
  width: 12%;
}

.cap-table th:nth-child(5) {
  width: 11%;
}

.cap-table th:nth-child(6) {
  width: 12%;
}

.cap-table th:nth-child(7) {
  width: 14%;
}

.cap-table .num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.cap-table .act {
  text-align: right;
}

.cap-table .mono,
.cap-table .time {
  font-family: var(--hig-font-mono);
  font-size: 12px;
}

.cap-table .filter {
  min-width: 0;
}

.filter-text {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  color: var(--hig-text);
}

.note {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.cap-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}

.cap-status i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--hig-text3);
}

.cap-status.is-running i {
  background: var(--hig-ok);
}

.cap-status.is-stopped i {
  background: var(--hig-info, var(--hig-accent));
}

.cap-status.is-failed i {
  background: var(--hig-danger);
}

.cap-error {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--hig-danger);
}

.cap-actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}

.cap-empty {
  padding: 28px 0;
  text-align: center;
  color: var(--hig-text3);
  font-size: 13px;
}

@media (max-width: 1100px) {
  .cap-form {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: end;
  }

  .cap-field-wide {
    grid-column: 1 / -1;
  }

  .cap-form-action {
    grid-column: 1 / -1;
  }
}

@media (max-width: 760px) {
  .cap-form {
    grid-template-columns: minmax(0, 1fr);
  }

  .cap-dir {
    display: none;
  }
}
</style>
