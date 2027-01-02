<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  create_wol_device,
  delete_wol_device,
  get_wol,
  update_wol_device,
  wake_wol_device,
  type WolDevice,
  type WolDeviceInput,
  type WolSnapshot,
} from "@/api/systemWol";
import { computed, onBeforeUnmount, onMounted, reactive, ref } from "vue";
import {
  NAlert,
  NButton,
  NDrawer,
  NDrawerContent,
  NInput,
  NInputNumber,
  NPopconfirm,
  NSelect,
  NSpin,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import { errorText, notifyError } from "@/lib/http/error";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import { get_runtime_ip_addresses } from "@/api/services/ip_config";
import { lan_label, pick_ipv4 } from "@/lib/rail/link_rows";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import { useIfaceNodeStore } from "@/stores/iface_node";

type WolFilter = "all" | "online" | "offline";

const { t } = useI18n();
const message = useMessage();
const store = useIfaceNodeStore();

const snapshot = ref<WolSnapshot>({
  devices: [],
  ifaces: [],
  supported: true,
  online_macs: [],
});
const loading = ref(true);
const loadError = ref("");
const saving = ref(false);
const wakingIds = ref<Set<string>>(new Set());
const showEditor = ref(false);
const editingId = ref<string | null>(null);
const filter = ref<WolFilter>("all");
const lastRefreshAt = ref("");
const lanIp = ref<string | null>(null);
const cooldownUntil = reactive<Record<string, number>>({});
const clock = ref(Date.now());
let clockTimer: ReturnType<typeof setInterval> | null = null;
let pollTimer: ReturnType<typeof setInterval> | null = null;

const form = reactive<WolDeviceInput>({
  name: "",
  mac: "",
  iface: "",
  port: 9,
});

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: `${item.name} · ${item.ipv4}`,
    value: item.name,
  })),
);

const onlineSet = computed(
  () =>
    new Set((snapshot.value.online_macs ?? []).map((mac) => mac.toUpperCase())),
);

function isOnline(device: WolDevice): boolean {
  return onlineSet.value.has(device.mac.toUpperCase());
}

const onlineCount = computed(
  () => snapshot.value.devices.filter((d) => isOnline(d)).length,
);
const offlineCount = computed(
  () => snapshot.value.devices.length - onlineCount.value,
);
const filteredDevices = computed(() => {
  if (filter.value === "online") {
    return snapshot.value.devices.filter((d) => isOnline(d));
  }
  if (filter.value === "offline") {
    return snapshot.value.devices.filter((d) => !isOnline(d));
  }
  return snapshot.value.devices;
});

const lanCrumb = computed(() => lan_label(lanIp.value));

const filterTabs = computed(() => [
  {
    key: "all" as WolFilter,
    label: t("wol.filter_all"),
    n: snapshot.value.devices.length,
  },
  {
    key: "online" as WolFilter,
    label: t("wol.filter_online"),
    n: onlineCount.value,
  },
  {
    key: "offline" as WolFilter,
    label: t("wol.filter_offline"),
    n: offlineCount.value,
  },
]);

const canSave = computed(
  () =>
    snapshot.value.supported &&
    form.name.trim().length > 0 &&
    form.mac.trim().length > 0 &&
    form.iface.length > 0 &&
    form.port > 0,
);

function syncTopbar() {
  set_page_object(t("wol.crumb_parent"), lanCrumb.value);
  set_page_topbar({ meta: [t("wol.topbar_note")] });
}

async function loadLanIp() {
  await store.UPDATE_INFO().catch(() => undefined);
  const bridge = store.visible_net_devs.find(
    (d) => d.dev_kind === "bridge" && d.zone_type === IfaceZoneType.lan,
  );
  if (!bridge) {
    lanIp.value = null;
    return;
  }
  const addrs = await get_runtime_ip_addresses(bridge.name).catch(() => null);
  lanIp.value = pick_ipv4(addrs);
}

function stampNow() {
  const d = new Date();
  lastRefreshAt.value = `${String(d.getHours()).padStart(2, "0")}:${String(
    d.getMinutes(),
  ).padStart(2, "0")}`;
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const next = await get_wol();
    snapshot.value = { ...next, online_macs: next.online_macs ?? [] };
    if (!form.iface && snapshot.value.ifaces.length > 0) {
      form.iface = snapshot.value.ifaces[0].name;
    }
    if (
      form.iface &&
      !snapshot.value.ifaces.some((i) => i.name === form.iface)
    ) {
      form.iface = snapshot.value.ifaces[0]?.name ?? "";
    }
    stampNow();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    await loadLanIp();
    syncTopbar();
    if (!silent) loading.value = false;
  }
}

function ensureClock() {
  if (clockTimer !== null) return;
  clockTimer = window.setInterval(() => {
    clock.value = Date.now();
    const active = Object.values(cooldownUntil).some(
      (until) => until > clock.value,
    );
    if (!active && clockTimer !== null) {
      window.clearInterval(clockTimer);
      clockTimer = null;
    }
  }, 1000);
}

onMounted(() => {
  syncTopbar();
  void load(false);
  pollTimer = window.setInterval(() => {
    void load(true);
  }, 15000);
});

onBeforeUnmount(() => {
  if (clockTimer !== null) window.clearInterval(clockTimer);
  if (pollTimer !== null) window.clearInterval(pollTimer);
  clear_page_object();
  clear_page_topbar();
});

function resetForm() {
  editingId.value = null;
  form.name = "";
  form.mac = "";
  form.port = 9;
  form.iface = snapshot.value.ifaces[0]?.name ?? "";
}

function openCreate() {
  resetForm();
  showEditor.value = true;
}

function openEdit(device: WolDevice) {
  editingId.value = device.id;
  form.name = device.name;
  form.mac = device.mac;
  form.iface = device.iface;
  form.port = device.port;
  showEditor.value = true;
}

function normalizeMac(value: string): string {
  const hex = value.replace(/[:\-.\s]/g, "").toUpperCase();
  if (!/^[0-9A-F]{12}$/.test(hex)) return value.trim().toUpperCase();
  return hex.match(/.{2}/g)!.join(":");
}

async function save() {
  if (!canSave.value) {
    message.warning(t("wol.form_incomplete"));
    return;
  }
  saving.value = true;
  try {
    const payload: WolDeviceInput = {
      name: form.name.trim(),
      mac: normalizeMac(form.mac),
      iface: form.iface,
      port: Number(form.port),
    };
    if (editingId.value) {
      await update_wol_device(editingId.value, payload);
      message.success(t("wol.saved_edit"));
    } else {
      await create_wol_device(payload);
      message.success(t("wol.saved_create"));
    }
    showEditor.value = false;
    resetForm();
    await load(true);
  } catch (error) {
    notifyError(message, error);
  } finally {
    saving.value = false;
  }
}

async function remove() {
  const id = editingId.value;
  if (!id) return;
  try {
    await delete_wol_device(id);
    message.success(t("wol.deleted"));
    showEditor.value = false;
    resetForm();
    await load(true);
  } catch (error) {
    notifyError(message, error);
  }
}

function canWake(device: WolDevice): boolean {
  return (
    !wakingIds.value.has(device.id) &&
    !((cooldownUntil[device.id] ?? 0) > clock.value)
  );
}

async function wake(device: WolDevice) {
  if (!canWake(device)) return;
  wakingIds.value = new Set(wakingIds.value).add(device.id);
  try {
    const result = await wake_wol_device(device.id);
    message.success(
      t("wol.wake_sent", { target: result.target, mac: result.mac }),
    );
    cooldownUntil[device.id] = Date.now() + 30000;
    clock.value = Date.now();
    ensureClock();
    await load(true);
  } catch (error) {
    notifyError(message, error);
  } finally {
    const next = new Set(wakingIds.value);
    next.delete(device.id);
    wakingIds.value = next;
  }
}

function formatLastWoken(seconds: number): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

function broadcastOf(device: WolDevice): string {
  const iface = snapshot.value.ifaces.find((i) => i.name === device.iface);
  if (!iface || !iface.broadcast) return "—";
  return `${iface.broadcast}:${device.port}`;
}

function statusOf(device: WolDevice): { label: string; tone: "ok" | "off" } {
  if (isOnline(device)) {
    return { label: t("wol.status_online"), tone: "ok" };
  }
  if (device.last_woken_at > 0) {
    return { label: t("wol.status_woken"), tone: "ok" };
  }
  return { label: t("wol.status_offline"), tone: "off" };
}
</script>

<template>
  <div class="pg-page wol-page">
    <div class="pg-head wol-pg-head">
      <div>
        <h2 class="pg-title">{{ t("wol.title") }}</h2>
        <div class="pg-lede">{{ t("wol.lede") }}</div>
      </div>
      <PageFresh @refresh="load(false)" />
    </div>

    <n-alert v-if="loadError" type="error" class="wol-alert">
      <span>{{ t("wol.load_error", { err: loadError }) }}</span>
      <button type="button" class="wol-act" @click="load(false)">
        {{ t("common.retry") }}
      </button>
    </n-alert>
    <n-alert v-if="!snapshot.supported" type="warning" class="wol-alert">
      {{ t("wol.unsupported") }}
    </n-alert>

    <div class="wol-panel">
      <div class="wol-panel__bar">
        <button
          v-for="tab in filterTabs"
          :key="tab.key"
          type="button"
          class="list-chip"
          :class="{ 'is-on': filter === tab.key }"
          @click="filter = tab.key"
        >
          {{ tab.label }} {{ tab.n }}
        </button>
        <span class="wol-panel__sp"></span>
        <span class="wol-panel__meta">
          {{
            t("wol.show_count", {
              shown: filteredDevices.length,
              total: snapshot.devices.length,
            })
          }}
          · {{ t("wol.meta_wait") }}
        </span>
      </div>

      <div class="wol-thead">
        <span class="wol-c-device">{{ t("wol.col_device") }}</span>
        <span class="wol-c-mac">{{ t("wol.col_mac") }}</span>
        <span class="wol-c-bcast">{{ t("wol.col_broadcast") }}</span>
        <span class="wol-c-last">{{ t("wol.col_last_wake") }}</span>
        <span class="wol-c-status">{{ t("wol.col_status") }}</span>
        <span class="wol-c-act">{{ t("wol.col_actions") }}</span>
      </div>

      <div v-if="loading" class="wol-empty-state">
        <n-spin size="small" :description="t('common.loading')" />
      </div>
      <div v-else-if="filteredDevices.length === 0" class="wol-empty-state">
        <p>
          {{
            snapshot.devices.length === 0
              ? t("wol.empty")
              : t("wol.empty_filter")
          }}
        </p>
        <button type="button" class="wol-act" @click="openCreate">
          {{ t("wol.add_device") }}
        </button>
      </div>
      <div
        v-for="device in filteredDevices"
        :key="device.id"
        class="wol-row"
        :class="{ 'is-on': editingId === device.id && showEditor }"
        @click="openEdit(device)"
      >
        <span class="wol-c-device" :data-label="t('wol.col_device')">{{
          device.name
        }}</span>
        <span class="wol-c-mac" :data-label="t('wol.col_mac')">{{
          device.mac
        }}</span>
        <span class="wol-c-bcast" :data-label="t('wol.col_broadcast')">{{
          broadcastOf(device)
        }}</span>
        <span class="wol-c-last" :data-label="t('wol.col_last_wake')">{{
          formatLastWoken(device.last_woken_at)
        }}</span>
        <span class="wol-c-status" :data-label="t('wol.col_status')">
          <i class="wol-dot" :class="`is-${statusOf(device).tone}`"></i
          >{{ statusOf(device).label }}
        </span>
        <span class="wol-c-act" :data-label="t('wol.col_actions')">
          <button
            type="button"
            class="wol-act"
            :disabled="!canWake(device)"
            @click.stop="wake(device)"
          >
            {{ t("wol.wake") }}
          </button>
        </span>
      </div>

      <div class="wol-panel__foot">
        <span>
          {{
            t("wol.show_count", {
              shown: filteredDevices.length,
              total: snapshot.devices.length,
            })
          }}
        </span>
        <span>{{
          t("wol.recent_update", { time: lastRefreshAt || "—" })
        }}</span>
        <span class="wol-panel__sp"></span>
        <button type="button" class="wol-act" @click="openCreate">
          {{ t("wol.add_device") }}
        </button>
        <span>{{ t("wol.action_right") }}</span>
      </div>
    </div>

    <div class="wol-notes">
      <div class="wol-notes__head">
        <span class="t">{{ t("wol.notes_title") }}</span>
        <span class="s">{{ t("wol.notes_sub") }}</span>
      </div>
      <div class="wol-notes__grid">
        <div class="wol-note">
          <b>{{ t("wol.note_entry_t") }}</b>
          <p>{{ t("wol.note_entry_b") }}</p>
        </div>
        <div class="wol-note">
          <b>{{ t("wol.note_act_t") }}</b>
          <p>{{ t("wol.note_act_b") }}</p>
        </div>
        <div class="wol-note">
          <b>{{ t("wol.note_edge_t") }}</b>
          <p>{{ t("wol.note_edge_b") }}</p>
        </div>
      </div>
    </div>

    <n-drawer
      v-model:show="showEditor"
      placement="right"
      width="min(420px, 100vw)"
    >
      <n-drawer-content
        :title="editingId ? t('wol.edit_title') : t('wol.add_title')"
        closable
      >
        <div class="wol-form">
          <div class="wol-form-note">{{ t("wol.form_desc") }}</div>
          <label class="wol-field">
            <span>{{ t("wol.field_name") }}</span>
            <n-input
              v-model:value="form.name"
              :maxlength="64"
              :placeholder="t('wol.name_ph')"
            />
          </label>
          <label class="wol-field">
            <span>MAC</span>
            <n-input
              v-model:value="form.mac"
              :placeholder="t('wol.mac_ph')"
              @blur="form.mac = normalizeMac(form.mac)"
            />
          </label>
          <label class="wol-field">
            <span>{{ t("wol.field_iface") }}</span>
            <n-select
              v-model:value="form.iface"
              :options="ifaceOptions"
              :placeholder="t('wol.iface_ph')"
              :disabled="ifaceOptions.length === 0"
            />
          </label>
          <label class="wol-field">
            <span>{{ t("wol.field_port") }}</span>
            <n-input-number
              v-model:value="form.port"
              :min="1"
              :max="65535"
              :show-button="false"
            />
          </label>
          <div v-if="ifaceOptions.length === 0" class="wol-form-note">
            {{ t("wol.no_iface") }}
          </div>
        </div>
        <template #footer>
          <div class="wol-drawer-actions">
            <n-popconfirm v-if="editingId" @positive-click="remove">
              <template #trigger>
                <n-button size="small" type="error" ghost>
                  {{ t("common.delete") }}
                </n-button>
              </template>
              {{
                t("wol.delete_confirm", {
                  name: form.name || t("wol.field_name"),
                })
              }}
            </n-popconfirm>
            <span class="wol-panel__sp"></span>
            <n-button size="small" @click="showEditor = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :loading="saving"
              :disabled="!canSave"
              @click="save"
            >
              {{ editingId ? t("common.save") : t("wol.add_action") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>
  </div>
</template>

<style scoped>
.wol-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}
.wol-alert {
  display: flex;
  align-items: center;
  gap: 12px;
}
.wol-panel {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
}
.wol-panel__bar {
  flex: 0 0 58px;
  height: 58px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.wol-panel__sp {
  flex: 1;
}
.wol-panel__meta {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.wol-thead,
.wol-row {
  display: grid;
  grid-template-columns: 240px 200px 220px 180px 140px minmax(0, 1fr);
  align-items: center;
  padding: 0 20px;
  min-width: 0;
}
.wol-thead {
  flex: 0 0 36px;
  height: 36px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.wol-row {
  min-height: 100px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  cursor: pointer;
}
.wol-row:hover,
.wol-row.is-on {
  background: var(--v0-hover, #f7f9fc);
}
.wol-thead > span,
.wol-row > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding-right: 12px;
}
.wol-c-mac,
.wol-c-bcast {
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
}
.wol-c-last {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.wol-c-status {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.wol-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 8px;
  background: var(--v0-faint, #98a1ad);
}
.wol-dot.is-ok {
  background: #16a34a;
}
.wol-dot.is-off {
  background: var(--v0-faint, #98a1ad);
}
.wol-c-act {
  text-align: left;
}
.wol-act {
  border: 0;
  background: none;
  padding: 0;
  font: inherit;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  text-decoration: none;
  white-space: nowrap;
}
.wol-act:hover:not(:disabled) {
  text-decoration: underline;
}
.wol-act:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
}
.wol-panel__foot {
  flex: 0 0 42px;
  height: 42px;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 0 20px;
  border-top: 1px solid var(--v0-line2, #eef0f3);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.wol-empty-state {
  padding: 32px 20px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
  display: flex;
  align-items: center;
  gap: 12px;
}
.wol-empty-state p {
  margin: 0;
}
.wol-notes {
  flex: 0 0 auto;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
  padding: 12px 20px 16px;
}
.wol-notes__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 12px;
}
.wol-notes__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}
.wol-notes__head .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.wol-notes__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.wol-note {
  min-height: 132px;
  padding: 12px 16px;
  border: 1px solid #f1e1cf;
  border-radius: 10px;
  background: #fbf3e9;
  color: #7c4a24;
  font-size: 12px;
  line-height: 1.7;
}
.wol-note b {
  display: block;
  font-size: 13px;
  font-weight: 650;
  color: #8a4b22;
  margin-bottom: 4px;
}
.wol-note p {
  margin: 0;
}
.wol-form-note {
  margin-bottom: 12px;
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
  line-height: 18px;
}
.wol-field {
  display: grid;
  grid-template-columns: 72px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
  font-size: 13px;
  color: var(--v0-txt, #161b23);
}
.wol-drawer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}
@media (min-width: 1920px) {
  .wol-page > .wol-pg-head {
    display: none !important;
  }
  .wol-page > .wol-panel {
    flex: 1 1 0 !important;
    min-height: 0 !important;
  }
  .pg-page.wol-page {
    flex: 1 1 auto;
    height: 100%;
    overflow: hidden;
  }
}
@media (max-width: 1519px) {
  .pg-page.wol-page {
    flex: 0 0 auto;
    height: auto;
  }
  .wol-panel {
    overflow-x: auto;
  }
  .wol-thead,
  .wol-row {
    min-width: 980px;
  }
}
@media (max-width: 1100px) {
  .wol-thead {
    display: none;
  }
  .wol-panel {
    overflow-x: visible;
  }
  .wol-row {
    min-width: 0;
    min-height: 0;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "device status"
      "mac mac"
      "bcast bcast"
      "last act";
    gap: 4px 12px;
    padding: 12px 16px;
  }
  .wol-row > span {
    overflow: visible;
    text-overflow: clip;
    white-space: normal;
    word-break: break-all;
    padding-right: 0;
  }
  .wol-row > span::before {
    content: attr(data-label) " ";
    color: var(--v0-faint, #98a1ad);
    font-family: inherit;
    font-size: 12px;
  }
  .wol-c-device {
    grid-area: device;
  }
  .wol-c-device::before {
    content: none !important;
  }
  .wol-c-mac {
    grid-area: mac;
  }
  .wol-c-bcast {
    grid-area: bcast;
  }
  .wol-c-last {
    grid-area: last;
  }
  .wol-c-status {
    grid-area: status;
  }
  .wol-c-status::before {
    content: none !important;
  }
  .wol-c-act {
    grid-area: act;
    justify-self: end;
  }
  .wol-c-act::before {
    content: none !important;
  }
  .wol-notes__grid {
    grid-template-columns: 1fr;
  }
  .wol-panel__bar {
    height: auto;
    min-height: 58px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
  .wol-panel__meta {
    white-space: normal;
  }
  .wol-panel__foot {
    height: auto;
    min-height: 42px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
}
</style>
