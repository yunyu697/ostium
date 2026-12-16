<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  create_backup,
  download_backup,
  list_backups,
  restore_backup,
  type BackupFile,
  type BackupTarget,
} from "@/api/platform";

const { t } = useI18n();
const targets = ref<BackupTarget[]>([]);
const loading = ref(false);
const error = ref("");
const busy = ref<string | null>(null);
const listOpen = ref(false);
const current = ref<BackupTarget | null>(null);

function messageOf(e: any) {
  const m =
    e?.response?.data?.message ?? e?.response?.data ?? e?.message ?? String(e);
  return typeof m === "string" ? m : JSON.stringify(m);
}

function sizeText(bytes: number) {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let n = bytes;
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i += 1;
  }
  return `${n < 10 ? n.toFixed(1) : Math.round(n)} ${units[i]}`;
}

function timeText(sec?: number) {
  return sec ? new Date(sec * 1000).toLocaleString() : "—";
}

async function load() {
  loading.value = true;
  error.value = "";
  try {
    targets.value = await list_backups();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    loading.value = false;
  }
}

async function backup(item: BackupTarget) {
  busy.value = `${item.id}:backup`;
  error.value = "";
  try {
    await create_backup(item.id);
    window.$message?.success(t("platform.backup.backup_done"));
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

async function restore(item: BackupTarget, file: BackupFile) {
  busy.value = `${item.id}:restore:${file.file}`;
  error.value = "";
  try {
    await restore_backup(item.id, file.file);
    window.$message?.success(t("platform.backup.restore_done"));
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

async function download(item: BackupTarget, file: BackupFile) {
  busy.value = `${item.id}:download:${file.file}`;
  try {
    const blob = await download_backup(item.id, file.file);
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = file.file;
    a.click();
    URL.revokeObjectURL(url);
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

function openList(item: BackupTarget) {
  current.value = item;
  listOpen.value = true;
}

onMounted(load);
</script>

<template>
  <section class="ov-card backup-card">
    <div class="ov-card-h">
      <span class="t">{{ t("platform.backup.title") }}</span>
      <span class="n">{{ t("platform.backup.subtitle") }}</span>
      <span class="sp" />
      <n-button size="small" :loading="loading" @click="load">
        {{ t("common.refresh") }}
      </n-button>
    </div>
    <div class="ov-card-b">
      <p v-if="error" class="bk-error">{{ error }}</p>
      <div v-else class="bk-list">
        <div v-for="item in targets" :key="item.id" class="bk-row">
          <div class="bk-main">
            <span class="bk-name">{{ item.name }}</span>
            <span class="bk-meta">
              {{
                t("platform.backup.data_size", {
                  size: sizeText(item.data_bytes),
                })
              }}
              · {{ t("platform.backup.files", { n: item.backups.length }) }}
            </span>
            <span class="bk-latest">
              {{
                item.latest
                  ? t("platform.backup.latest", {
                      time: timeText(item.latest.created_at),
                    })
                  : t("platform.backup.never")
              }}
            </span>
          </div>
          <div class="bk-act">
            <n-button
              size="small"
              :loading="busy === `${item.id}:backup`"
              @click="backup(item)"
            >
              {{ t("platform.backup.backup") }}
            </n-button>
            <n-button
              size="small"
              quaternary
              :disabled="!item.backups.length"
              @click="openList(item)"
            >
              {{ t("platform.backup.restore") }}
            </n-button>
          </div>
        </div>
        <p v-if="!targets.length && !loading" class="bk-empty">
          {{ t("platform.backup.empty") }}
        </p>
      </div>
    </div>

    <n-modal
      v-model:show="listOpen"
      preset="card"
      class="bk-modal"
      :title="current?.name ?? t('platform.backup.title')"
    >
      <div v-if="current" class="bk-files">
        <div v-for="file in current.backups" :key="file.file" class="bk-file">
          <div class="bk-file-main">
            <span class="bk-file-name">{{ file.file }}</span>
            <span class="bk-file-meta">
              {{ sizeText(file.bytes) }} · {{ timeText(file.created_at) }}
            </span>
          </div>
          <div class="bk-file-act">
            <n-button
              size="small"
              quaternary
              :loading="busy === `${current.id}:download:${file.file}`"
              @click="download(current, file)"
            >
              {{ t("platform.backup.download") }}
            </n-button>
            <n-popconfirm
              :positive-text="t('platform.backup.restore')"
              :negative-text="t('common.cancel')"
              @positive-click="restore(current, file)"
            >
              <template #trigger>
                <n-button
                  size="small"
                  :loading="busy === `${current.id}:restore:${file.file}`"
                >
                  {{ t("platform.backup.restore") }}
                </n-button>
              </template>
              {{ t("platform.backup.restore_confirm") }}
            </n-popconfirm>
          </div>
        </div>
      </div>
    </n-modal>
  </section>
</template>

<style scoped>
.backup-card {
  min-width: 0;
}
.bk-list {
  display: flex;
  flex-direction: column;
}
.bk-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 56px;
  padding: 8px 0;
  border-bottom: 1px solid var(--hig-sep);
}
.bk-row:last-child {
  border-bottom: 0;
}
.bk-main {
  display: flex;
  flex-direction: column;
  min-width: 0;
  flex: 1;
}
.bk-name {
  font-weight: 600;
  line-height: 20px;
}
.bk-meta,
.bk-latest {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bk-act {
  display: flex;
  gap: 4px;
  flex-shrink: 0;
}
.bk-error,
.bk-empty {
  margin: 0;
  color: var(--hig-text3);
  font-size: 13px;
  line-height: 20px;
}
.bk-error {
  color: var(--hig-err);
}
.bk-empty {
  padding: 8px 0;
}
.bk-modal {
  width: min(760px, 92vw);
}
.bk-files {
  display: flex;
  flex-direction: column;
}
.bk-file {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 48px;
  padding: 8px 0;
  border-bottom: 1px solid var(--hig-sep);
}
.bk-file:last-child {
  border-bottom: 0;
}
.bk-file-main {
  display: flex;
  flex-direction: column;
  min-width: 0;
  flex: 1;
}
.bk-file-name {
  font-size: 13px;
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bk-file-meta {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.bk-file-act {
  display: flex;
  gap: 4px;
  flex-shrink: 0;
}
@media (max-width: 640px) {
  .bk-row,
  .bk-file {
    align-items: flex-start;
    flex-direction: column;
  }
  .bk-act,
  .bk-file-act {
    align-self: flex-end;
  }
}
</style>
