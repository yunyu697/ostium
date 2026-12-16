<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  delete_workload,
  list_workloads,
  save_workload,
  workload_action,
  workload_logs,
  type ComposeProject,
} from "@/api/platform";

const { t } = useI18n();
const projects = ref<ComposeProject[]>([]);
const available = ref(false);
const hint = ref<string | null>(null);
const loading = ref(false);
const error = ref("");
const busy = ref<string | null>(null);

const editorOpen = ref(false);
const editingName = ref<string | null>(null);
const name = ref("");
const yaml = ref("");
const saving = ref(false);

const logOpen = ref(false);
const logTitle = ref("");
const logText = ref("");
const logLoading = ref(false);

function messageOf(e: any) {
  const m =
    e?.response?.data?.message ?? e?.response?.data ?? e?.message ?? String(e);
  return typeof m === "string" ? m : JSON.stringify(m);
}

async function load() {
  loading.value = true;
  error.value = "";
  try {
    const data = await list_workloads();
    available.value = data.available;
    hint.value = data.install_hint;
    projects.value = data.projects;
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    loading.value = false;
  }
}

function openCreate() {
  editingName.value = null;
  name.value = "";
  yaml.value =
    "services:\n  app:\n    image: alpine:3.20\n    command: sleep infinity\n";
  editorOpen.value = true;
}

function openEdit(item: ComposeProject) {
  editingName.value = item.name;
  name.value = item.name;
  yaml.value = item.content ?? "";
  editorOpen.value = true;
}

async function save() {
  saving.value = true;
  error.value = "";
  try {
    await save_workload(name.value.trim(), yaml.value);
    editorOpen.value = false;
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    saving.value = false;
  }
}

async function act(item: ComposeProject, action: "up" | "down" | "restart") {
  busy.value = `${item.name}:${action}`;
  error.value = "";
  try {
    await workload_action(item.name, action);
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

async function remove(item: ComposeProject) {
  busy.value = `${item.name}:delete`;
  error.value = "";
  try {
    await delete_workload(item.name);
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

async function openLogs(item: ComposeProject) {
  logOpen.value = true;
  logTitle.value = t("platform.compose.log_title", { name: item.name });
  logText.value = "";
  logLoading.value = true;
  try {
    logText.value = (await workload_logs(item.name)).trim();
  } catch (e: any) {
    logText.value = messageOf(e);
  } finally {
    logLoading.value = false;
  }
}

onMounted(load);
</script>

<template>
  <section class="ov-card compose-card">
    <div class="ov-card-h">
      <span class="t">{{ t("platform.compose.title") }}</span>
      <span class="n">{{ t("platform.compose.subtitle") }}</span>
      <span class="sp" />
      <n-button size="small" :loading="loading" @click="load">
        {{ t("common.refresh") }}
      </n-button>
      <n-button
        size="small"
        type="primary"
        :disabled="!available"
        @click="openCreate"
      >
        {{ t("platform.compose.create") }}
      </n-button>
    </div>
    <div class="ov-card-b">
      <n-alert
        v-if="!available"
        type="warning"
        :bordered="false"
        class="compose-alert"
      >
        {{ t("platform.compose.unavailable") }}
        <span v-if="hint" class="compose-hint">{{ hint }}</span>
      </n-alert>
      <p v-if="error" class="compose-error">{{ error }}</p>
      <table v-else-if="projects.length" class="ov-tbl compose-tbl">
        <thead>
          <tr>
            <th>{{ t("platform.compose.name") }}</th>
            <th class="c-state">{{ t("platform.compose.services_label") }}</th>
            <th class="c-act">{{ t("common.actions") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in projects" :key="item.name">
            <td>
              <div class="compose-name">{{ item.name }}</div>
              <div class="compose-path" :title="item.path">{{ item.path }}</div>
            </td>
            <td class="c-state">
              <span class="chip" :class="`is-${item.state}`">
                {{
                  item.state === "running"
                    ? t("platform.services.running")
                    : t("platform.services.stopped")
                }}
              </span>
              <span class="compose-count">
                {{ t("platform.compose.running", { n: item.running }) }}
                /
                {{
                  t("platform.compose.services", { n: item.services.length })
                }}
              </span>
            </td>
            <td class="c-act">
              <div class="compose-act">
                <n-button
                  size="small"
                  :loading="busy === `${item.name}:up`"
                  :disabled="item.state === 'running'"
                  @click="act(item, 'up')"
                >
                  {{ t("platform.compose.up") }}
                </n-button>
                <n-button
                  size="small"
                  :loading="busy === `${item.name}:down`"
                  :disabled="item.state !== 'running'"
                  @click="act(item, 'down')"
                >
                  {{ t("platform.compose.down") }}
                </n-button>
                <n-button
                  size="small"
                  :loading="busy === `${item.name}:restart`"
                  :disabled="item.state !== 'running'"
                  @click="act(item, 'restart')"
                >
                  {{ t("platform.compose.restart") }}
                </n-button>
                <n-button size="small" quaternary @click="openLogs(item)">
                  {{ t("platform.compose.logs") }}
                </n-button>
                <n-button size="small" quaternary @click="openEdit(item)">
                  {{ t("platform.compose.edit") }}
                </n-button>
                <n-popconfirm @positive-click="() => remove(item)">
                  <template #trigger>
                    <n-button size="small" quaternary type="error">
                      {{ t("platform.compose.delete") }}
                    </n-button>
                  </template>
                  {{ t("platform.compose.delete_confirm") }}
                </n-popconfirm>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-else-if="!loading" class="compose-empty">
        {{ t("platform.compose.empty") }}
      </p>
    </div>

    <n-modal
      v-model:show="editorOpen"
      preset="card"
      class="compose-modal"
      :title="
        editingName
          ? t('platform.compose.edit_title', { name: editingName })
          : t('platform.compose.create_title')
      "
    >
      <n-flex vertical :size="12">
        <n-input
          v-model:value="name"
          :placeholder="t('platform.compose.name_placeholder')"
          :disabled="!!editingName"
        >
          <template #prefix>{{ t("platform.compose.name") }}</template>
        </n-input>
        <n-input
          v-model:value="yaml"
          type="textarea"
          :autosize="{ minRows: 10, maxRows: 18 }"
          :placeholder="t('platform.compose.yaml_placeholder')"
        />
        <p v-if="error" class="compose-error">{{ error }}</p>
        <n-flex justify="end" :size="8">
          <n-button @click="editorOpen = false">{{
            t("common.cancel")
          }}</n-button>
          <n-button type="primary" :loading="saving" @click="save">
            {{ t("platform.compose.create") }}
          </n-button>
        </n-flex>
      </n-flex>
    </n-modal>

    <n-modal
      v-model:show="logOpen"
      preset="card"
      class="compose-modal"
      :title="logTitle"
    >
      <n-spin v-if="logLoading" size="small" />
      <pre v-else class="compose-log">{{
        logText || t("platform.services.log_empty")
      }}</pre>
    </n-modal>
  </section>
</template>

<style scoped>
.compose-card {
  min-width: 0;
}
.compose-tbl {
  table-layout: fixed;
}
.compose-name {
  font-weight: 600;
  line-height: 20px;
}
.compose-path {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.c-state {
  width: 190px;
}
.c-act {
  width: 300px;
}
.compose-count {
  display: block;
  margin-top: 2px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.chip {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 8px;
  background: var(--hig-subtle);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}
.chip.is-running {
  background: color-mix(in srgb, var(--hig-ok) 18%, transparent);
  color: var(--hig-ok);
}
.compose-act {
  display: flex;
  justify-content: flex-end;
  gap: 4px;
  flex-wrap: wrap;
}
.compose-alert {
  margin-bottom: 4px;
}
.compose-hint {
  margin-left: 6px;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}
.compose-error,
.compose-empty {
  margin: 0;
  color: var(--hig-text3);
  font-size: 13px;
  line-height: 20px;
}
.compose-error {
  color: var(--hig-err);
}
.compose-empty {
  text-align: center;
}
.compose-modal {
  width: min(860px, 92vw);
}
.compose-log {
  margin: 0;
  max-height: 60vh;
  overflow: auto;
  padding: 12px;
  border-radius: 10px;
  background: var(--hig-subtle);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
}
@media (max-width: 760px) {
  .compose-tbl {
    table-layout: auto;
  }
  .c-state,
  .c-act {
    width: auto;
  }
  .compose-act {
    justify-content: flex-start;
  }
}
</style>
