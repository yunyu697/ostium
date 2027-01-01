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
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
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
import ListTable from "@/components/common/ListTable.vue";
import DetailDrawer from "@/components/common/DetailDrawer.vue";
import type { ListColumn } from "@/components/common/listTable";
import { errorText, notifyError } from "@/lib/http/error";
import { useQueryState } from "@/composables/useQueryState";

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
  upstream_bind: "loopback" as "loopback" | "lan",
  base_path: "/",
  enabled: true,
});

const modeOptions = computed(() => [
  { label: t("portal.mode_proxy"), value: "proxy" },
  {
    label: t("portal.mode_direct"),
    value: "direct",
    disabled: form.upstream_bind === "loopback",
  },
]);

const bindOptions = computed(() => [
  { label: t("portal.bind_loopback"), value: "loopback" },
  { label: t("portal.bind_lan"), value: "lan" },
]);

function on_bind_change(value: "loopback" | "lan") {
  if (value === "loopback" && form.mode === "direct") form.mode = "proxy";
}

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
    form.base_path.trim().startsWith("/") &&
    (form.mode === "proxy" || form.upstream_bind === "lan")
  );
});

function resetForm() {
  editingId.value = "";
  form.id = "";
  form.name = "";
  form.summary = "";
  form.port = 3000;
  form.mode = "proxy";
  form.upstream_bind = "loopback";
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
  form.upstream_bind = app.upstream_bind ?? "lan";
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

onMounted(() => {
  on_resize();
  window.addEventListener("resize", on_resize);
  refresh();
});
onUnmounted(() => window.removeEventListener("resize", on_resize));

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
    upstream_bind: form.upstream_bind,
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
    notifyError(message, error);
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
    notifyError(message, error);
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
    notifyError(message, error);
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

/* N20：T2 清单形态（段头状态 chip + 选中即出 420 抽屉）。
 * 原先这页是手写 <table>（行高 40、字号 13、12px 内边距），与同族清单页不是一套行；
 * 换 ListTable row100：名称（+ID 副行）/ 说明 / 端口 / 模式 / 状态 / 操作。 */
type StatusKey = "all" | "proxy" | "direct" | "down";
const status_filter = useQueryState<StatusKey>("status", "all", [
  "all",
  "proxy",
  "direct",
  "down",
]);

const status_chips = computed<{ key: StatusKey; label: string; n: number }[]>(
  () => {
    const count = (key: string) => {
      if (key === "proxy")
        return apps.value.filter((a) => a.mode === "proxy").length;
      if (key === "direct")
        return apps.value.filter((a) => a.mode === "direct").length;
      return apps.value.filter((a) => !canOpen(a)).length;
    };
    return [
      { key: "all", label: t("common.all"), n: apps.value.length },
      { key: "proxy", label: t("portal.mode_proxy"), n: count("proxy") },
      { key: "direct", label: t("portal.mode_direct"), n: count("direct") },
      { key: "down", label: t("portal.state_down"), n: count("down") },
    ];
  },
);

const filtered_apps = computed(() => {
  const f = status_filter.value;
  if (f === "all") return apps.value;
  if (f === "proxy") return apps.value.filter((a) => a.mode === "proxy");
  if (f === "direct") return apps.value.filter((a) => a.mode === "direct");
  return apps.value.filter((a) => !canOpen(a));
});

/* 窄档（<1520 即 1440 屏）六列装不下：按 T2「窄档收列」口径先收掉可进抽屉的列。 */
const narrow = ref(window.innerWidth < 1520);
function on_resize() {
  narrow.value = window.innerWidth < 1520;
}

const list_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("portal.col_name"), w: "minmax(0,1.1fr)" },
  { key: "summary", label: t("portal.col_summary"), w: "minmax(0,1.6fr)" },
  {
    key: "port",
    label: t("portal.col_port"),
    w: "88px",
    align: "right" as const,
  },
  ...(selected_id.value || narrow.value
    ? []
    : [{ key: "mode", label: t("portal.col_mode"), w: "104px" }]),
  { key: "state", label: t("portal.col_state"), w: "110px" },
  {
    key: "ops",
    label: t("portal.col_actions"),
    w: "190px",
    align: "right" as const,
  },
]);

const selected_id = ref<string | null>(null);
const selected_row = computed(
  () => apps.value.find((a) => a.id === selected_id.value) ?? null,
);

function toggle_select(key: string) {
  selected_id.value = selected_id.value === key ? null : key;
}

/** 状态点的色档：停用灰、上游不通橙、可用默认（蓝）。 */
function stateTone(app: PortalApp): string {
  if (!app.enabled) return "is-off";
  return app.upstream_open ? "" : "is-warn";
}

function tone_of(app: PortalApp): "ok" | "warn" | "bad" | "off" {
  if (!app.enabled) return "off";
  return app.upstream_open ? "ok" : "warn";
}

/** 门户入口地址：/portal/<id><base_path>。抽屉给的是「点进去落在哪个路径」，
 * 不是 app.port 原文 —— 端口只在代理模式下才等于入口。 */
function portal_path(app: PortalApp): string {
  const base = app.base_path || "/";
  return `/portal/${app.id}${base}`;
}
</script>

<template>
  <div class="pg-page pg-portal">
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
          <span>{{ t("portal.field_upstream_bind") }}</span>
          <n-select
            v-model:value="form.upstream_bind"
            class="portal-mode-select"
            :options="bindOptions"
            @update:value="on_bind_change"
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
        <div class="portal-field portal-field-wide form-switch-row">
          <span class="form-switch-title">{{ t("portal.field_enabled") }}</span>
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

    <section class="pg-sec pg-sec--list portal-list">
      <div class="pg-sec__head">
        {{ t("portal.list_title") }}
        <span class="pg-note">{{
          t("portal.count", { n: filtered_apps.length })
        }}</span>
        <div class="list-chips" role="tablist">
          <button
            v-for="c in status_chips"
            :key="c.key"
            class="list-chip"
            :class="{ 'is-on': status_filter === c.key }"
            role="tab"
            :aria-selected="status_filter === c.key"
            @click="status_filter = c.key"
          >
            {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
          </button>
        </div>
      </div>

      <div class="pg-list-body">
        <ListTable
          class="list-grow"
          :cols="list_cols"
          :rows="filtered_apps"
          density="row100"
          :selected="selected_id"
          :row-key="(row: PortalApp) => row.id"
          :loading="loading"
          :empty-title="t('portal.empty')"
          :empty-hint="t('portal.list_desc')"
          @select="toggle_select"
        >
          <template #cell-name="{ row }">
            <div class="portal-name">
              <strong :title="row.name">{{ row.name }}</strong>
              <span class="id">{{ row.id }}</span>
            </div>
          </template>

          <template #cell-summary="{ row }">
            <span class="portal-sum" :title="row.summary">{{
              row.summary || "—"
            }}</span>
          </template>

          <template #cell-port="{ row }">
            <span class="portal-num">{{ row.port }}</span>
          </template>

          <template #cell-mode="{ row }">
            <span class="portal-mode" :class="`is-${row.mode}`">{{
              row.mode === "proxy"
                ? t("portal.mode_proxy")
                : t("portal.mode_direct")
            }}</span>
          </template>

          <template #cell-state="{ row }">
            <span class="list-st" :class="stateTone(row)">{{
              stateText(row)
            }}</span>
          </template>

          <template #cell-ops="{ row }">
            <div class="portal-row-acts">
              <button
                class="list-act"
                :disabled="!canOpen(row) || openingId === row.id"
                @click.stop="openApp(row)"
              >
                {{ t("portal.open") }}
              </button>
              <button class="list-act is-muted" @click.stop="editApp(row)">
                {{ t("portal.edit") }}
              </button>
              <n-popconfirm @positive-click="remove(row)">
                <template #trigger>
                  <button class="list-act is-danger" @click.stop>
                    {{ t("common.delete") }}
                  </button>
                </template>
                {{ t("portal.delete_confirm", { name: row.name }) }}
              </n-popconfirm>
            </div>
          </template>
        </ListTable>

        <!-- N20：选中行的上下文抽屉（C23）。栏头 56 / 中段自滚 / 底栏 60。 -->
        <DetailDrawer
          v-if="selected_row"
          open
          :title="selected_row.name"
          :sub="selected_row.id"
          :tone="tone_of(selected_row)"
          :state="stateText(selected_row)"
          @close="selected_id = null"
        >
          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_ident") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("portal.field_summary")
              }}</span>
              <span class="list-drawer__v">{{
                selected_row.summary || t("common.not_configured")
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("portal.field_base_path")
              }}</span>
              <span class="list-drawer__v portal-mono">{{
                selected_row.base_path || "/"
              }}</span>
            </div>
          </div>

          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_runtime") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("portal.field_port") }}</span>
              <span class="list-drawer__v portal-mono">{{
                selected_row.port
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("portal.col_mode") }}</span>
              <span class="list-drawer__v">{{
                selected_row.mode === "proxy"
                  ? t("portal.mode_proxy")
                  : t("portal.mode_direct")
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("portal.field_enabled")
              }}</span>
              <span class="list-drawer__v">{{
                selected_row.enabled
                  ? t("portal.enabled_on")
                  : t("portal.enabled_off")
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("portal.path_label") }}</span>
              <span class="list-drawer__v portal-mono">{{
                portal_path(selected_row)
              }}</span>
            </div>
          </div>

          <template #footer>
            <button
              class="list-act"
              :disabled="
                !canOpen(selected_row) || openingId === selected_row.id
              "
              @click="openApp(selected_row)"
            >
              {{ t("portal.open") }}
            </button>
            <button class="list-act is-muted" @click="editApp(selected_row)">
              {{ t("portal.edit") }}
            </button>
          </template>
        </DetailDrawer>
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

.portal-form-card {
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

.portal-list {
  min-height: 0;
}

/* 列间呼吸：ListTable 的列轨道没有 gap，右对齐数字会与下一列文字贴死 */
:deep(.list-head),
:deep(.list-row) {
  column-gap: 12px;
}

.portal-name {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding-right: 12px;
}

.portal-name strong {
  overflow: visible;
  overflow-wrap: anywhere;
  text-overflow: clip;
  white-space: normal;
  font-weight: 500;
  color: var(--v0-txt);
}

.portal-name .id {
  overflow: visible;
  overflow-wrap: anywhere;
  text-overflow: clip;
  white-space: normal;
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 11px;
  color: var(--v0-faint);
}

.portal-sum {
  display: block;
  overflow: visible;
  overflow-wrap: anywhere;
  padding-right: 12px;
  text-overflow: clip;
  white-space: normal;
  color: var(--v0-mut);
}

.portal-num {
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 12px;
  color: var(--v0-txt);
}

.portal-mono {
  font-family: var(--hig-font-mono, ui-monospace, monospace);
}

.portal-mode {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 8px;
  border: 1px solid var(--v0-line);
  border-radius: 8px;
  color: var(--v0-mut);
  font-size: 11.5px;
  line-height: 16px;
}

.portal-mode.is-proxy {
  border-color: color-mix(in srgb, var(--v0-acc) 35%, var(--v0-line));
  color: var(--v0-acc);
}

.portal-row-acts {
  display: flex;
  justify-content: flex-end;
  gap: 16px;
  min-width: 0;
  white-space: nowrap;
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
