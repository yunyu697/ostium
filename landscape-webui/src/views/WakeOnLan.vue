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
import { computed, onMounted, reactive, ref } from "vue";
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

const snapshot = ref<WolSnapshot>({
  devices: [],
  ifaces: [],
  supported: true,
});
const loading = ref(true);
const loadError = ref("");
const saving = ref(false);
const wakingIds = ref<Set<string>>(new Set());
const editingId = ref<string | null>(null);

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

const canSave = computed(
  () =>
    snapshot.value.supported &&
    form.name.trim().length > 0 &&
    form.mac.trim().length > 0 &&
    form.iface.length > 0 &&
    form.port > 0,
);

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    snapshot.value = await get_wol();
    if (!form.iface && snapshot.value.ifaces.length > 0) {
      form.iface = snapshot.value.ifaces[0].name;
    }
    if (
      form.iface &&
      !snapshot.value.ifaces.some((i) => i.name === form.iface)
    ) {
      form.iface = snapshot.value.ifaces[0]?.name ?? "";
    }
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);

function resetForm() {
  editingId.value = null;
  form.name = "";
  form.mac = "";
  form.port = 9;
  form.iface = snapshot.value.ifaces[0]?.name ?? "";
}

function editDevice(device: WolDevice) {
  editingId.value = device.id;
  form.name = device.name;
  form.mac = device.mac;
  form.iface = device.iface;
  form.port = device.port;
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
    resetForm();
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    saving.value = false;
  }
}

async function remove(device: WolDevice) {
  try {
    await delete_wol_device(device.id);
    if (editingId.value === device.id) resetForm();
    message.success(t("wol.deleted"));
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  }
}

async function wake(device: WolDevice) {
  wakingIds.value = new Set(wakingIds.value).add(device.id);
  try {
    const result = await wake_wol_device(device.id);
    message.success(
      t("wol.wake_sent", { target: result.target, mac: result.mac }),
    );
    await refresh();
  } catch (error) {
    message.error(errorText(error));
  } finally {
    const next = new Set(wakingIds.value);
    next.delete(device.id);
    wakingIds.value = next;
  }
}

function formatTime(seconds: number): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wol.title") }}</h1>
        <div class="pg-lede">{{ t("wol.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <div v-if="loadError" class="wol-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="wol-alert">
      {{ t("wol.unsupported") }}
    </div>

    <div class="wol-grid">
      <section class="pg-card wol-main">
        <div class="wol-card-head">
          <div>
            <strong>{{ t("wol.list_title") }}</strong>
            <span class="wol-sub">{{ t("wol.list_desc") }}</span>
          </div>
          <span class="wol-count">{{
            t("wol.count", { n: snapshot.devices.length })
          }}</span>
        </div>

        <div class="wol-table-wrap">
          <table class="wol-table">
            <thead>
              <tr>
                <th>{{ t("wol.col_name") }}</th>
                <th>{{ t("wol.col_mac") }}</th>
                <th>{{ t("wol.col_iface") }}</th>
                <th class="num">{{ t("wol.col_port") }}</th>
                <th>{{ t("wol.col_last") }}</th>
                <th class="act">{{ t("wol.col_actions") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="device in snapshot.devices" :key="device.id">
                <td class="name" :title="device.name">{{ device.name }}</td>
                <td class="mono">{{ device.mac }}</td>
                <td class="mono">{{ device.iface }}</td>
                <td class="num">{{ device.port }}</td>
                <td class="time">{{ formatTime(device.last_woken_at) }}</td>
                <td class="act">
                  <div class="wol-actions">
                    <button
                      type="button"
                      class="list-act is-muted"
                      :disabled="wakingIds.has(device.id)"
                      @click="wake(device)"
                    >
                      {{ t("wol.wake") }}
                    </button>
                    <button
                      type="button"
                      class="list-act is-muted"
                      @click="editDevice(device)"
                    >
                      {{ t("wol.edit") }}
                    </button>
                    <n-popconfirm @positive-click="remove(device)">
                      <template #trigger>
                        <button type="button" class="list-act is-danger">
                          {{ t("common.delete") }}
                        </button>
                      </template>
                      {{ t("wol.delete_confirm", { name: device.name }) }}
                    </n-popconfirm>
                  </div>
                </td>
              </tr>
              <tr v-if="!loading && snapshot.devices.length === 0">
                <td colspan="6">
                  <div class="wol-empty">{{ t("wol.empty") }}</div>
                </td>
              </tr>
              <tr v-if="loading">
                <td colspan="6">
                  <div class="wol-empty">{{ t("common.loading") }}</div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <section class="pg-card wol-form-card">
        <div class="wol-card-head">
          <div>
            <strong>{{
              editingId ? t("wol.edit_title") : t("wol.add_title")
            }}</strong>
            <span class="wol-sub">{{ t("wol.form_desc") }}</span>
          </div>
        </div>

        <div class="wol-form">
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

          <div v-if="ifaceOptions.length === 0" class="wol-form-hint">
            {{ t("wol.no_iface") }}
          </div>

          <div class="wol-form-actions">
            <n-button v-if="editingId" size="small" @click="resetForm">{{
              t("common.cancel")
            }}</n-button>
            <n-button
              size="small"
              type="primary"
              :loading="saving"
              :disabled="!canSave"
              @click="save"
              >{{
                editingId ? t("common.save") : t("wol.add_action")
              }}</n-button
            >
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.wol-alert {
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

.wol-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 360px;
  gap: 16px;
  align-items: start;
}

.wol-main,
.wol-form-card {
  min-width: 0;
}

.wol-card-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--hig-separator);
}

.wol-card-head strong {
  display: block;
  font-size: 15px;
  line-height: 22px;
  color: var(--hig-text);
}

.wol-sub {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.wol-count {
  margin-left: auto;
  flex: none;
  font-size: 12px;
  color: var(--hig-text3);
  white-space: nowrap;
}

.wol-table-wrap {
  margin: 0;
  overflow-x: auto;
}

.wol-table {
  width: 100%;
  min-width: 640px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.wol-table th {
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

.wol-table th:first-child,
.wol-table td:first-child {
  padding-left: 20px;
}

.wol-table th:last-child,
.wol-table td:last-child {
  padding-right: 20px;
}

.wol-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.wol-table tbody tr:last-child td {
  border-bottom: none;
}

.wol-table th:nth-child(1) {
  width: 20%;
}

.wol-table th:nth-child(2) {
  width: 20%;
}

.wol-table th:nth-child(3) {
  width: 12%;
}

.wol-table th:nth-child(4) {
  width: 8%;
}

.wol-table th:nth-child(5) {
  width: 20%;
}

.wol-table th:nth-child(6) {
  width: 20%;
}

.wol-table .num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.wol-table .act {
  text-align: right;
}

.wol-table .mono {
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
  white-space: nowrap;
}

.wol-table .name {
  color: var(--hig-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wol-table .time {
  color: var(--hig-text3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.wol-actions {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  height: 20px;
  white-space: nowrap;
}

.wol-empty {
  padding: 22px 0;
  text-align: center;
  color: var(--hig-text3);
  font-size: 13px;
}

.wol-form {
  padding-top: 12px;
}

.wol-field {
  display: grid;
  grid-template-columns: 72px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
  font-size: 13px;
  color: var(--hig-text2);
}

.wol-field > span {
  text-align: left;
}

.wol-form-hint {
  margin: -2px 0 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.wol-form-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 4px;
}

@media (max-width: 1100px) {
  .wol-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
