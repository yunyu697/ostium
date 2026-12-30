<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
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
import { errorText, notifyError } from "@/lib/http/error";
import {
  NAlert,
  NButton,
  NInput,
  NInputNumber,
  NModal,
  NPopconfirm,
  NSelect,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

/**
 * 抓包页（N67）：按 T2 清单骨架（帧 f-t2）重排。
 *
 * 旧页是两张 `pg-card`：启动表单卡在上、记录卡在下，表单常年占掉首屏 200 高，
 * 而这一页真正要读的是「哪些抓包在跑、什么时候停的、pcap 多大」。帧 f-t2 的形态是
 * 页头（动作在页头）→ 一块砖（58 高 chip 条 + 右缘读数）→ 行表（line 档 56），
 * 所以启动参数收进 560 弹窗（页头唯一主色键），砖里只留归类 chip 与清单。
 *
 * 三档归类按状态切（全部 / 抓包中 / 已完成 / 失败），与帧的 chip 分段同构；
 * 行上动作只有 停止 / 下载 / 删除 三条文字链，不挂第二份读数。
 */

type StateFilter = "all" | "running" | "done" | "failed";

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
const stateFilter = ref<StateFilter>("all");
const startOpen = ref(false);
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

// 默认口选第一个真在跑的：后端已把 up 排最前，这里再兜一层，别把 down 的口当默认。
const defaultIface = (): string =>
  (
    snapshot.value.ifaces.find((item) => item.state === "up") ??
    snapshot.value.ifaces[0]
  )?.name ?? "";

const canStart = computed(
  () =>
    snapshot.value.supported &&
    form.iface.length > 0 &&
    form.seconds >= 10 &&
    form.seconds <= 3600,
);

const isRunning = (item: CaptureItem) =>
  item.running || item.status === "running" || item.status === "starting";

const counts = computed(() => {
  const items = snapshot.value.captures;
  return {
    all: items.length,
    running: items.filter(isRunning).length,
    done: items.filter((item) => item.status === "stopped").length,
    failed: items.filter((item) => item.status === "failed").length,
  };
});

const chips = computed(() => [
  {
    key: "all" as StateFilter,
    label: t("capture.chip_all", { n: counts.value.all }),
  },
  {
    key: "running" as StateFilter,
    label: t("capture.chip_running", { n: counts.value.running }),
  },
  {
    key: "done" as StateFilter,
    label: t("capture.chip_done", { n: counts.value.done }),
  },
  {
    key: "failed" as StateFilter,
    label: t("capture.chip_failed", { n: counts.value.failed }),
  },
]);

const rows = computed<CaptureItem[]>(() => {
  const items = snapshot.value.captures;
  switch (stateFilter.value) {
    case "running":
      return items.filter(isRunning);
    case "done":
      return items.filter((item) => item.status === "stopped");
    case "failed":
      return items.filter((item) => item.status === "failed");
    default:
      return items;
  }
});

const cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("capture.col_time"), w: "180px" },
  { key: "iface", label: t("capture.col_iface"), w: "120px" },
  { key: "filter", label: t("capture.col_filter") },
  {
    key: "duration",
    label: t("capture.col_duration"),
    w: "100px",
    align: "right",
  },
  { key: "size", label: t("capture.col_size"), w: "100px", align: "right" },
  { key: "status", label: t("capture.col_status"), w: "120px" },
  { key: "act", label: t("capture.col_actions"), w: "200px", align: "right" },
]);

const meta = computed(() =>
  t("capture.meta", {
    shown: rows.value.length,
    total: snapshot.value.captures.length,
  }),
);

const lede = computed(() =>
  snapshot.value.dir
    ? t("capture.lede_dir", { dir: snapshot.value.dir })
    : t("capture.lede"),
);

const emptyTitle = computed(() =>
  loadError.value
    ? t("capture.err_title")
    : stateFilter.value === "all"
      ? t("capture.empty_title")
      : t("capture.empty_filter_title"),
);

const emptyHint = computed(() =>
  loadError.value
    ? t("capture.err_hint", { err: loadError.value })
    : stateFilter.value === "all"
      ? t("capture.empty_hint")
      : t("capture.empty_filter_hint"),
);

const empty_action_label = computed(() => {
  if (loadError.value) return t("common.retry");
  if (stateFilter.value !== "all") return t("common.clear_filters");
  return t("capture.start");
});

function empty_action() {
  if (loadError.value) {
    void refresh();
    return;
  }
  if (stateFilter.value !== "all") {
    stateFilter.value = "all";
    return;
  }
  openStart();
}

function formatTime(secs: number): string {
  if (!secs) return "—";
  const date = new Date(secs * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

function formatSize(bytes: number): string {
  if (bytes <= 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function formatDuration(secs: number): string {
  if (secs <= 0) return "—";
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
      form.iface = defaultIface();
    }
    if (!form.iface) {
      form.iface = defaultIface();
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
    if (snapshot.value.captures.some(isRunning)) {
      void refresh(true);
    }
  }, 5000);
});

onBeforeUnmount(() => {
  if (pollTimer) window.clearInterval(pollTimer);
});

function openStart() {
  startOpen.value = true;
}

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
    stateFilter.value = "all";
    startOpen.value = false;
    await refresh();
  } catch (error) {
    notifyError(message, error);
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
    notifyError(message, error);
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
    notifyError(message, error);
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
    notifyError(message, error);
  } finally {
    busyId.value = "";
  }
}
</script>

<template>
  <div class="pg-page pg-wide cap-page">
    <div class="pg-head">
      <div class="cap-head__text">
        <h1 class="pg-title">{{ t("capture.title") }}</h1>
        <div class="pg-lede">{{ lede }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <NButton
        type="primary"
        size="small"
        :disabled="!snapshot.supported"
        @click="openStart"
      >
        {{ t("capture.start") }}
      </NButton>
    </div>

    <NAlert v-if="loadError" type="error" :bordered="false" class="cap-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refresh()">
        {{ t("common.retry") }}
      </button>
    </NAlert>
    <NAlert
      v-else-if="!snapshot.supported"
      type="warning"
      :bordered="false"
      class="cap-alert"
    >
      {{ t("capture.unsupported") }}
    </NAlert>

    <n-card class="pg-card cap-card" size="small">
      <div class="pg-tools pg-tools--bar">
        <button
          v-for="chip in chips"
          :key="chip.key"
          type="button"
          class="pg-chip"
          :class="{ 'is-on': stateFilter === chip.key }"
          @click="stateFilter = chip.key"
        >
          {{ chip.label }}
        </button>
        <span class="pg-tools__gap"></span>
        <span class="pg-tools__meta">{{ meta }}</span>
      </div>

      <ListTable
        :cols="cols"
        :rows="rows"
        density="line"
        :loading="loading"
        :empty-title="emptyTitle"
        :empty-hint="emptyHint"
        :empty-label="empty_action_label"
        empty-clickable
        @empty-action="empty_action"
      >
        <template #cell-time="{ row }">
          <span class="cap-mono cap-dim">{{ formatTime(row.created_at) }}</span>
        </template>
        <template #cell-iface="{ row }">
          <span class="cap-mono">{{ row.iface }}</span>
        </template>
        <template #cell-filter="{ row }">
          <span class="cap-filter" :title="row.filter || row.note">
            <span class="cap-filter__v">{{ row.filter || "—" }}</span>
            <span v-if="row.note" class="cap-filter__n">{{ row.note }}</span>
          </span>
        </template>
        <template #cell-duration="{ row }">
          <span class="cap-num">{{ formatDuration(row.duration) }}</span>
        </template>
        <template #cell-size="{ row }">
          <span class="cap-num">{{ formatSize(row.size) }}</span>
        </template>
        <template #cell-status="{ row }">
          <span class="cap-st" :class="`is-${row.status}`">
            <i></i>{{ t(`capture.status_${row.status}`) }}
          </span>
        </template>
        <template #cell-act="{ row }">
          <div class="cap-acts">
            <button
              v-if="isRunning(row)"
              type="button"
              class="list-act is-muted"
              :disabled="busyId === row.id"
              @click="stop(row)"
            >
              {{ t("capture.stop") }}
            </button>
            <button
              v-else
              type="button"
              class="list-act is-muted"
              :disabled="busyId === row.id || row.status === 'failed'"
              @click="download(row)"
            >
              {{ t("capture.download") }}
            </button>
            <NPopconfirm @positive-click="remove(row)">
              <template #trigger>
                <button
                  type="button"
                  class="list-act is-danger"
                  :disabled="busyId === row.id"
                >
                  {{ t("common.delete") }}
                </button>
              </template>
              {{ t("capture.delete_confirm") }}
            </NPopconfirm>
          </div>
        </template>
      </ListTable>

      <p
        v-if="snapshot.captures.some((item) => item.last_error)"
        class="cap-note"
      >
        <span
          v-for="item in snapshot.captures.filter((it) => it.last_error)"
          :key="item.id"
          class="cap-note__line"
          >{{ item.iface }} · {{ item.last_error }}</span
        >
      </p>
    </n-card>

    <NModal
      v-model:show="startOpen"
      preset="card"
      :title="t('capture.start')"
      style="width: 560px"
      :mask-closable="false"
    >
      <div class="form-grid is-single cap-form">
        <div class="form-row">
          <span class="form-label">{{ t("capture.field_iface") }}</span>
          <div class="form-ctl">
            <NSelect
              v-model:value="form.iface"
              :options="ifaceOptions"
              :disabled="ifaceOptions.length === 0"
              :placeholder="t('capture.iface_ph')"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("capture.field_filter") }}</span>
          <div class="form-ctl is-auto">
            <NInput
              v-model:value="form.filter"
              :maxlength="200"
              :placeholder="t('capture.filter_ph')"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("capture.field_seconds") }}</span>
          <div class="form-ctl">
            <NInputNumber
              v-model:value="form.seconds"
              :min="10"
              :max="3600"
              :step="10"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("capture.field_note") }}</span>
          <div class="form-ctl">
            <NInput
              v-model:value="form.note"
              :maxlength="80"
              :placeholder="t('capture.note_ph')"
            />
          </div>
        </div>
      </div>
      <p class="cap-hint">{{ t("capture.hint") }}</p>
      <div class="cap-modal-foot">
        <span class="cap-note__t">{{ t("capture.modal_foot") }}</span>
        <div class="cap-modal-acts">
          <NButton :disabled="starting" @click="startOpen = false">
            {{ t("capture.cancel") }}
          </NButton>
          <NButton
            type="primary"
            :loading="starting"
            :disabled="!canStart"
            @click="start"
          >
            {{ t("capture.start") }}
          </NButton>
        </div>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.cap-head__text {
  flex: 1;
  min-width: 0;
}
.cap-alert {
  margin-bottom: 12px;
}
.cap-card {
  min-width: 0;
}
/* 行：时间/接口走等宽小字，过滤表达式主行 + 备注副行（都在 line 档 56 内两行） */
.cap-mono {
  font-family: var(--font-mono);
  font-size: var(--v0-fs-cap);
  color: var(--v0-txt);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-dim {
  color: var(--v0-mut);
}
.cap-num {
  font-size: var(--v0-fs-cap);
  color: var(--v0-mut);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.cap-filter {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.cap-filter__v {
  font-family: var(--font-mono);
  font-size: var(--v0-fs-cap);
  line-height: 18px;
  color: var(--v0-txt);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-filter__n {
  font-size: 11px;
  line-height: 15px;
  color: var(--v0-faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-st {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--v0-fs-cap);
  color: var(--v0-txt);
  white-space: nowrap;
}
.cap-st i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--v0-faint);
}
.cap-st.is-running i,
.cap-st.is-starting i {
  background: var(--v0-ok);
}
.cap-st.is-failed i {
  background: var(--v0-bad);
}
.cap-st.is-failed {
  color: var(--v0-bad);
}
.cap-acts {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 12px;
}
.cap-note {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: var(--v0-cell-pad) 0 0;
  font-size: var(--v0-fs-cap);
  color: var(--v0-bad);
}
.cap-note__line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-hint {
  margin: 12px 0 0;
  font-size: var(--v0-fs-cap);
  line-height: 18px;
  color: var(--v0-faint);
}
.cap-modal-foot {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 16px;
}
.cap-note__t {
  flex: 1;
  min-width: 0;
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
.cap-modal-acts {
  display: flex;
  gap: 8px;
  flex: none;
}
</style>
