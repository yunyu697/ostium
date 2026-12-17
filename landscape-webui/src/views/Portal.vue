<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  create_portal_app,
  delete_portal_app,
  get_portal_apps,
  get_portal_ticket,
  update_portal_app,
  type PortalApp,
  type PortalAppInput,
} from "@/api/portal";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NInput,
  NInputNumber,
  NPopconfirm,
  NSelect,
  NSwitch,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();

const apps = ref<PortalApp[]>([]);
const loading = ref(true);
const loadError = ref("");
const saving = ref(false);
const openingId = ref("");
const editingId = ref("");

const form = reactive({
  id: "",
  name: "",
  summary: "",
  port: 3000 as number | null,
  mode: "proxy" as "proxy" | "direct",
  base_path: "/",
  enabled: true,
});

const modeOptions = computed(() => [
  { label: t("portal.mode_proxy"), value: "proxy" },
  { label: t("portal.mode_direct"), value: "direct" },
]);

const isEditing = computed(() => editingId.value.length > 0);
const canSave = computed(() => {
  const id = form.id.trim();
  const port = Number(form.port);
  return (
    id.length >= 2 &&
    id.length <= 32 &&
    /^[a-z0-9][a-z0-9-]*$/.test(id) &&
    !id.endsWith("-") &&
    form.name.trim().length > 0 &&
    port >= 1 &&
    port <= 65535 &&
    form.base_path.trim().startsWith("/")
  );
});

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  const anyError = error as { message?: string };
  return anyError?.message ? String(anyError.message) : String(error);
}

function resetForm() {
  editingId.value = "";
  form.id = "";
  form.name = "";
  form.summary = "";
  form.port = 3000;
  form.mode = "proxy";
  form.base_path = "/";
  form.enabled = true;
}

function editApp(app: PortalApp) {
  editingId.value = app.id;
  form.id = app.id;
  form.name = app.name;
  form.summary = app.summary;
  form.port = app.port;
  form.mode = app.mode;
  form.base_path = app.base_path;
  form.enabled = app.enabled;
}

async function refresh(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    apps.value = await get_portal_apps();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(() => refresh());

async function save() {
  if (!canSave.value) {
    message.warning(t("portal.form_incomplete"));
    return;
  }
  saving.value = true;
  const payload: PortalAppInput = {
    id: form.id.trim().toLowerCase(),
    name: form.name.trim(),
    summary: form.summary.trim(),
    port: Number(form.port),
    mode: form.mode,
    base_path: form.base_path.trim() || "/",
    health_path: "/",
    enabled: form.enabled,
  };
  try {
    if (isEditing.value) {
      await update_portal_app(editingId.value, payload);
      message.success(t("portal.saved"));
    } else {
      await create_portal_app(payload);
      message.success(t("portal.created"));
    }
    resetForm();
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    saving.value = false;
  }
}

async function remove(app: PortalApp) {
  try {
    await delete_portal_app(app.id);
    message.success(t("portal.deleted"));
    if (editingId.value === app.id) resetForm();
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  }
}

function directUrl(app: PortalApp): string {
  const base = app.base_path.startsWith("/")
    ? app.base_path
    : `/${app.base_path}`;
  return `http://${window.location.hostname}:${app.port}${base}`;
}

async function openApp(app: PortalApp) {
  if (app.mode === "direct") {
    window.open(directUrl(app), "_blank", "noopener");
    return;
  }
  // Open the window before awaiting the ticket so popup blockers do not eat it.
  const win = window.open("about:blank", "_blank");
  openingId.value = app.id;
  try {
    const ticket = await get_portal_ticket(app.id);
    const url = `${ticket.open_path}?ticket=${encodeURIComponent(ticket.ticket)}`;
    if (win) {
      win.location.replace(url);
    } else {
      window.open(url, "_blank", "noopener");
    }
  } catch (error) {
    win?.close();
    message.error(errorText(error));
  } finally {
    openingId.value = "";
  }
}

function stateText(app: PortalApp): string {
  if (!app.enabled) return t("portal.state_disabled");
  return app.upstream_open ? t("portal.state_up") : t("portal.state_down");
}

function stateClass(app: PortalApp): string {
  if (!app.enabled) return "is-off";
  return app.upstream_open ? "is-on" : "is-down";
}

function canOpen(app: PortalApp): boolean {
  return app.enabled && app.upstream_open;
}
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("portal.title") }}</h1>
        <div class="pg-lede">{{ t("portal.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <div v-if="loadError" class="portal-alert">{{ loadError }}</div>

    <section class="pg-card portal-form-card">
      <div class="portal-card-head">
        <div>
          <strong>{{
            isEditing ? t("portal.edit_title") : t("portal.add_title")
          }}</strong>
          <span class="portal-sub">{{
            isEditing ? t("portal.edit_desc") : t("portal.add_desc")
          }}</span>
        </div>
        <n-button v-if="isEditing" quaternary size="small" @click="resetForm">
          {{ t("portal.cancel_edit") }}
        </n-button>
      </div>

      <div class="portal-form">
        <label class="portal-field">
          <span>{{ t("portal.field_name") }}</span>
          <n-input
            v-model:value="form.name"
            :maxlength="64"
            :placeholder="t('portal.name_ph')"
          />
        </label>
        <label class="portal-field">
          <span>{{ t("portal.field_id") }}</span>
          <div class="portal-control">
            <n-input
              v-model:value="form.id"
              :maxlength="32"
              :disabled="isEditing"
              :placeholder="t('portal.id_ph')"
            />
            <em class="portal-help">{{ t("portal.id_help") }}</em>
          </div>
        </label>
        <label class="portal-field">
          <span>{{ t("portal.field_port") }}</span>
          <n-input-number
            v-model:value="form.port"
            class="portal-port"
            :min="1"
            :max="65535"
            :show-button="false"
          />
        </label>
        <label class="portal-field">
          <span>{{ t("portal.field_mode") }}</span>
          <n-select
            v-model:value="form.mode"
            class="portal-mode-select"
            :options="modeOptions"
          />
        </label>
        <label class="portal-field">
          <span>{{ t("portal.field_base_path") }}</span>
          <n-input
            v-model:value="form.base_path"
            class="portal-path"
            :maxlength="64"
            placeholder="/"
          />
        </label>
        <div class="portal-field">
          <span>{{ t("portal.field_enabled") }}</span>
          <div class="portal-switch-line">
            <n-switch v-model:value="form.enabled" />
            <span>{{
              form.enabled ? t("portal.enabled_on") : t("portal.enabled_off")
            }}</span>
          </div>
        </div>
        <label class="portal-field portal-field-wide">
          <span>{{ t("portal.field_summary") }}</span>
          <n-input
            v-model:value="form.summary"
            class="portal-summary"
            :maxlength="160"
            :placeholder="t('portal.summary_ph')"
          />
        </label>
        <div class="portal-form-actions">
          <n-button
            type="primary"
            size="medium"
            :loading="saving"
            :disabled="!canSave"
            @click="save"
            >{{ isEditing ? t("portal.save") : t("portal.add") }}</n-button
          >
        </div>
      </div>
      <div class="portal-hint">{{ t("portal.form_hint") }}</div>
    </section>

    <section class="pg-card portal-list-card">
      <div class="portal-card-head">
        <div>
          <strong>{{ t("portal.list_title") }}</strong>
          <span class="portal-sub">{{ t("portal.list_desc") }}</span>
        </div>
        <span class="portal-count">{{
          t("portal.count", { n: apps.length })
        }}</span>
      </div>

      <div class="portal-table-wrap">
        <table class="portal-table">
          <thead>
            <tr>
              <th>{{ t("portal.col_name") }}</th>
              <th>{{ t("portal.col_summary") }}</th>
              <th class="num">{{ t("portal.col_port") }}</th>
              <th>{{ t("portal.col_mode") }}</th>
              <th>{{ t("portal.col_state") }}</th>
              <th class="act">{{ t("portal.col_actions") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="app in apps" :key="app.id">
              <td class="name">
                <div class="name-line">
                  <strong>{{ app.name }}</strong>
                  <span class="id">{{ app.id }}</span>
                </div>
              </td>
              <td class="summary" :title="app.summary">
                {{ app.summary || "—" }}
              </td>
              <td class="num mono">{{ app.port }}</td>
              <td>
                <span class="portal-mode" :class="`is-${app.mode}`">{{
                  app.mode === "proxy"
                    ? t("portal.mode_proxy")
                    : t("portal.mode_direct")
                }}</span>
              </td>
              <td>
                <span class="portal-state" :class="stateClass(app)">
                  <i></i>{{ stateText(app) }}
                </span>
              </td>
              <td class="act">
                <div class="portal-actions">
                  <n-button
                    text
                    size="tiny"
                    type="primary"
                    :loading="openingId === app.id"
                    :disabled="!canOpen(app)"
                    @click="openApp(app)"
                    >{{ t("portal.open") }}</n-button
                  >
                  <n-button text size="tiny" @click="editApp(app)">{{
                    t("portal.edit")
                  }}</n-button>
                  <n-popconfirm @positive-click="remove(app)">
                    <template #trigger>
                      <n-button text size="tiny" type="error">{{
                        t("common.delete")
                      }}</n-button>
                    </template>
                    {{ t("portal.delete_confirm", { name: app.name }) }}
                  </n-popconfirm>
                </div>
              </td>
            </tr>
            <tr v-if="loading">
              <td colspan="6">
                <div class="portal-empty">{{ t("common.loading") }}</div>
              </td>
            </tr>
            <tr v-else-if="apps.length === 0">
              <td colspan="6">
                <div class="portal-empty">{{ t("portal.empty") }}</div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </div>
</template>

<style scoped>
.portal-alert {
  margin: 0 0 12px;
  padding: 12px 14px;
  border: 1px solid
    color-mix(in srgb, var(--hig-warn) 40%, var(--hig-separator));
  border-radius: var(--hig-r-ctl);
  background: color-mix(in srgb, var(--hig-warn) 8%, var(--hig-card));
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.portal-form-card,
.portal-list-card {
  margin-bottom: 20px;
  min-width: 0;
}

.portal-card-head {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 48px;
  border-bottom: 1px solid var(--hig-separator);
}

.portal-card-head strong {
  display: block;
  font-size: 15px;
  line-height: 22px;
  color: var(--hig-text);
}

.portal-sub {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.portal-count {
  margin-left: auto;
  flex: none;
  font-size: 12px;
  color: var(--hig-text3);
}

.portal-form {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 24px;
  align-items: start;
  padding-top: 16px;
}

.portal-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.portal-field > span {
  padding-right: 0;
  text-align: right;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.portal-control {
  display: grid;
  gap: 4px;
  min-width: 0;
}

.portal-field-wide {
  grid-column: 1 / -1;
}

.portal-port {
  width: 160px;
}

.portal-mode-select {
  max-width: 360px;
}

.portal-path {
  max-width: 360px;
}

.portal-switch-line {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text2);
}

.portal-help {
  font-style: normal;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.portal-form-actions {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  min-height: 32px;
  padding-top: 12px;
}

.portal-hint {
  padding-top: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.portal-table-wrap {
  overflow-x: auto;
}

.portal-table {
  width: 100%;
  min-width: 760px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.portal-table th {
  height: 36px;
  padding: 0 12px;
  box-sizing: border-box;
  background: var(--hig-field);
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
}

.portal-table th:first-child,
.portal-table td:first-child {
  padding-left: 0;
}

.portal-table th:last-child,
.portal-table td:last-child {
  padding-right: 0;
}

.portal-table td {
  height: 40px;
  padding: 0 12px;
  box-sizing: border-box;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.portal-table tbody tr:last-child td {
  border-bottom: none;
}

.portal-table th:nth-child(1) {
  width: 22%;
}
.portal-table th:nth-child(2) {
  width: 26%;
}
.portal-table th:nth-child(3) {
  width: 10%;
}
.portal-table th:nth-child(4) {
  width: 10%;
}
.portal-table th:nth-child(5) {
  width: 13%;
}
.portal-table th:nth-child(6) {
  width: 19%;
}

.portal-table .num {
  text-align: right;
}

.portal-table .act {
  text-align: right;
}

.portal-table .name-line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.portal-table .name-line strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
  color: var(--hig-text);
}

.portal-table .name-line .id {
  flex: none;
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 11px;
  color: var(--hig-text3);
}

.portal-table .summary {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text3);
}

.portal-table .mono {
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 12px;
}

.portal-mode {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border: 1px solid var(--hig-separator);
  border-radius: 8px;
  color: var(--hig-text2);
  font-size: 11px;
  line-height: 16px;
}

.portal-mode.is-proxy {
  border-color: color-mix(in srgb, var(--hig-tint) 35%, var(--hig-separator));
  color: var(--hig-tint);
}

.portal-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
  font-size: 12px;
}

.portal-state i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--hig-text3);
}

.portal-state.is-on {
  color: var(--hig-success);
}
.portal-state.is-on i {
  background: var(--hig-success);
}
.portal-state.is-down {
  color: var(--hig-warn);
}
.portal-state.is-down i {
  background: var(--hig-warn);
}
.portal-state.is-off {
  color: var(--hig-text3);
}

.portal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
}

.portal-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 72px;
  color: var(--hig-text3);
  font-size: 12px;
}

@media (max-width: 900px) {
  .portal-form {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 640px) {
  .portal-field {
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
  }
  .portal-field > span {
    text-align: left;
  }
  .portal-port,
  .portal-mode-select,
  .portal-path {
    width: 100%;
    max-width: none;
  }
  .portal-form-actions {
    justify-content: flex-start;
  }
}
</style>
