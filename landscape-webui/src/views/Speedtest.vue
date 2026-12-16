<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_speedtest,
  install_iperf3,
  run_iperf3_client,
  run_wan_speed,
  save_speedtest_config,
  start_iperf3_server,
  stop_iperf3_server,
  type Iperf3Result,
  type SpeedtestConfig,
  type SpeedtestSnapshot,
} from "@/api/systemSpeedtest";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NCollapse,
  NCollapseItem,
  NCheckbox,
  NInput,
  NInputNumber,
  NSelect,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();

function config_defaults(): SpeedtestConfig {
  return {
    iperf3_port: 5201,
    iperf3_iface: "",
    iperf3_autostart: false,
    wan_download_url: "https://speed.cloudflare.com/__down?bytes={bytes}",
    wan_upload_url: "https://speed.cloudflare.com/__up",
    wan_latency_url: "https://speed.cloudflare.com/__down?bytes=0",
    wan_download_bytes: 25_000_000,
    wan_upload_bytes: 10_000_000,
    updated_at: 0,
  };
}

const snapshot = ref<SpeedtestSnapshot>({
  supported: true,
  installed: false,
  config: config_defaults(),
  ifaces: [],
  server: {
    installed: false,
    running: false,
    unit: "ostium-iperf3-server",
    port: 5201,
    iface: "",
    bind_ip: "",
    pid: null,
    autostart: false,
    last_error: "",
  },
  last_iperf3: null,
  wan: null,
  wan_history: [],
  iperf3_running: false,
  wan_running: false,
  now: 0,
});

const loading = ref(true);
const loadError = ref("");
const installing = ref(false);
const serverBusy = ref(false);
const clientBusy = ref(false);
const wanBusy = ref(false);
const wanLoaded = ref(false);
const clientLoaded = ref(false);

const serverForm = reactive({
  iface: "",
  port: 5201,
  autostart: false,
});

const clientForm = reactive({
  host: "",
  port: 5201,
  duration_secs: 10,
  streams: 1,
  direction: "upload" as "upload" | "download",
  bind_iface: "",
});

const wanForm = reactive({
  wan_download_url: "",
  wan_upload_url: "",
  wan_latency_url: "",
  wan_download_bytes: 25_000_000,
  wan_upload_bytes: 10_000_000,
});

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: `${item.name} · ${item.ipv4}`,
    value: item.name,
  })),
);

const bindOptions = computed(() => [
  { label: t("speedtest.bind_none"), value: "" },
  ...ifaceOptions.value,
]);

const directionOptions = computed(() => [
  { label: t("speedtest.direction_upload"), value: "upload" },
  { label: t("speedtest.direction_download"), value: "download" },
]);

const serverCanStart = computed(
  () =>
    snapshot.value.supported &&
    snapshot.value.installed &&
    serverForm.iface.length > 0 &&
    Number(serverForm.port) >= 1024,
);

const clientCanRun = computed(
  () =>
    clientForm.host.trim().length > 0 &&
    Number(clientForm.port) > 0 &&
    Number(clientForm.duration_secs) > 0 &&
    Number(clientForm.streams) > 0,
);

const serverState = computed(() => {
  if (!snapshot.value.installed) return t("speedtest.server_not_installed");
  return snapshot.value.server.running
    ? t("speedtest.server_running")
    : t("speedtest.server_stopped");
});

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function applySnapshot(next: SpeedtestSnapshot) {
  snapshot.value = next;
  serverForm.iface = next.server.iface || next.ifaces[0]?.name || "";
  serverForm.port = next.server.port;
  serverForm.autostart = next.server.autostart;

  if (!clientLoaded.value) {
    clientForm.host = next.server.bind_ip || next.ifaces[0]?.ipv4 || "";
    clientForm.port = next.server.port;
    clientLoaded.value = true;
  }
  if (!wanLoaded.value) {
    wanForm.wan_download_url = next.config.wan_download_url;
    wanForm.wan_upload_url = next.config.wan_upload_url;
    wanForm.wan_latency_url = next.config.wan_latency_url;
    wanForm.wan_download_bytes = next.config.wan_download_bytes;
    wanForm.wan_upload_bytes = next.config.wan_upload_bytes;
    wanLoaded.value = true;
  }
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_speedtest());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);

async function install() {
  installing.value = true;
  try {
    applySnapshot(await install_iperf3());
    message.success(t("speedtest.install_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    installing.value = false;
  }
}

async function startServer() {
  if (!serverCanStart.value) {
    message.warning(t("speedtest.server_form_incomplete"));
    return;
  }
  serverBusy.value = true;
  try {
    applySnapshot(
      await start_iperf3_server({
        port: Number(serverForm.port),
        iface: serverForm.iface,
        autostart: serverForm.autostart,
      }),
    );
    message.success(t("speedtest.server_started"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    serverBusy.value = false;
  }
}

async function stopServer() {
  serverBusy.value = true;
  try {
    applySnapshot(await stop_iperf3_server());
    message.success(t("speedtest.server_stopped_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    serverBusy.value = false;
  }
}

async function runClient() {
  if (!clientCanRun.value) {
    message.warning(t("speedtest.client_form_incomplete"));
    return;
  }
  clientBusy.value = true;
  try {
    const result: Iperf3Result = await run_iperf3_client({
      host: clientForm.host.trim(),
      port: Number(clientForm.port),
      duration_secs: Number(clientForm.duration_secs),
      streams: Number(clientForm.streams),
      direction: clientForm.direction,
      bind_iface: clientForm.bind_iface,
    });
    snapshot.value.last_iperf3 = result;
    message.success(t("speedtest.client_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    clientBusy.value = false;
  }
}

async function saveWanConfig() {
  try {
    applySnapshot(
      await save_speedtest_config({
        ...snapshot.value.config,
        ...wanForm,
      }),
    );
    message.success(t("speedtest.config_saved"));
  } catch (error) {
    message.error(errorText(error));
  }
}

async function runWan() {
  wanBusy.value = true;
  try {
    await run_wan_speed();
    await refresh();
    message.success(t("speedtest.wan_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    wanBusy.value = false;
  }
}

function formatTime(seconds: number): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function formatMbps(value: number): string {
  return value > 0 ? value.toFixed(1) : "—";
}

function formatBytes(bytes: number): string {
  if (!bytes) return "—";
  if (bytes >= 1_000_000_000) return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  if (bytes >= 1_000) return `${(bytes / 1_000).toFixed(1)} KB`;
  return `${bytes} B`;
}
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("speedtest.title") }}</h1>
        <div class="pg-lede">{{ t("speedtest.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <div v-if="loadError" class="spt-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="spt-alert">
      {{ t("speedtest.unsupported") }}
    </div>

    <div class="spt-grid">
      <section class="pg-card spt-iperf3">
        <div class="spt-card-head">
          <div>
            <strong>{{ t("speedtest.iperf3_title") }}</strong>
            <span class="spt-sub">{{ t("speedtest.iperf3_desc") }}</span>
          </div>
          <span class="spt-unit">{{ snapshot.server.unit }}</span>
        </div>

        <div class="spt-iperf3-body">
          <div class="spt-section spt-server">
            <div class="spt-section-head">
              <strong>{{ t("speedtest.server_title") }}</strong>
              <span class="spt-sub">{{ t("speedtest.server_desc") }}</span>
            </div>

            <div class="spt-status-line">
              <span
                class="spt-dot"
                :class="{ on: snapshot.server.running }"
              ></span>
              <strong>{{ serverState }}</strong>
              <span v-if="snapshot.server.bind_ip" class="spt-meta">
                {{ snapshot.server.iface }} · {{ snapshot.server.bind_ip }}
              </span>
              <span v-if="snapshot.server.pid" class="spt-meta">
                PID {{ snapshot.server.pid }}
              </span>
            </div>

            <div class="spt-form spt-form-2">
              <label class="spt-field">
                <span>{{ t("speedtest.field_iface") }}</span>
                <n-select
                  v-model:value="serverForm.iface"
                  :options="ifaceOptions"
                  :placeholder="t('speedtest.iface_ph')"
                  :disabled="
                    snapshot.server.running || ifaceOptions.length === 0
                  "
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_port") }}</span>
                <n-input-number
                  v-model:value="serverForm.port"
                  :min="1024"
                  :max="65535"
                  :show-button="false"
                  :disabled="snapshot.server.running"
                />
              </label>
            </div>

            <label class="spt-check">
              <n-checkbox
                v-model:checked="serverForm.autostart"
                :disabled="snapshot.server.running"
              >
                {{ t("speedtest.autostart") }}
              </n-checkbox>
              <span>{{ t("speedtest.autostart_hint") }}</span>
            </label>

            <div v-if="snapshot.server.last_error" class="spt-error">
              {{ snapshot.server.last_error }}
            </div>

            <div class="spt-actions">
              <n-button
                v-if="!snapshot.installed"
                size="small"
                type="primary"
                :loading="installing"
                :disabled="!snapshot.supported"
                @click="install"
                >{{ t("speedtest.install") }}</n-button
              >
              <n-button
                v-if="snapshot.installed && !snapshot.server.running"
                size="small"
                type="primary"
                :loading="serverBusy"
                :disabled="!serverCanStart"
                @click="startServer"
                >{{ t("speedtest.start_server") }}</n-button
              >
              <n-button
                v-if="snapshot.server.running"
                size="small"
                :loading="serverBusy"
                @click="stopServer"
                >{{ t("speedtest.stop_server") }}</n-button
              >
              <span v-if="ifaceOptions.length === 0" class="spt-hint">
                {{ t("speedtest.no_iface") }}
              </span>
            </div>
          </div>

          <div class="spt-section spt-client">
            <div class="spt-section-head">
              <strong>{{ t("speedtest.client_title") }}</strong>
              <span class="spt-sub">{{ t("speedtest.client_desc") }}</span>
            </div>

            <div class="spt-form spt-form-2">
              <label class="spt-field">
                <span>{{ t("speedtest.field_host") }}</span>
                <n-input
                  v-model:value="clientForm.host"
                  :placeholder="t('speedtest.host_ph')"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_port") }}</span>
                <n-input-number
                  v-model:value="clientForm.port"
                  :min="1"
                  :max="65535"
                  :show-button="false"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_duration") }}</span>
                <n-input-number
                  v-model:value="clientForm.duration_secs"
                  :min="1"
                  :max="60"
                  :show-button="false"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_streams") }}</span>
                <n-input-number
                  v-model:value="clientForm.streams"
                  :min="1"
                  :max="16"
                  :show-button="false"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_direction") }}</span>
                <n-select
                  v-model:value="clientForm.direction"
                  :options="directionOptions"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_bind") }}</span>
                <n-select
                  v-model:value="clientForm.bind_iface"
                  :options="bindOptions"
                />
              </label>
            </div>

            <div class="spt-actions">
              <n-button
                size="small"
                type="primary"
                :loading="clientBusy"
                :disabled="!clientCanRun || !snapshot.installed"
                @click="runClient"
                >{{ t("speedtest.run_client") }}</n-button
              >
            </div>

            <div v-if="snapshot.last_iperf3" class="spt-result">
              <div class="spt-stat">
                <em>{{ formatMbps(snapshot.last_iperf3.mbps) }}</em>
                <span>Mbps</span>
              </div>
              <div class="spt-stat">
                <em>{{ snapshot.last_iperf3.retransmits }}</em>
                <span>{{ t("speedtest.retransmits") }}</span>
              </div>
              <div class="spt-stat">
                <em>{{ formatBytes(snapshot.last_iperf3.bytes) }}</em>
                <span>{{ t("speedtest.bytes") }}</span>
              </div>
              <div class="spt-result-foot">
                {{
                  t("speedtest.last_result", {
                    host: snapshot.last_iperf3.host,
                    direction:
                      snapshot.last_iperf3.direction === "download"
                        ? t("speedtest.direction_download")
                        : t("speedtest.direction_upload"),
                    time: formatTime(snapshot.last_iperf3.tested_at),
                  })
                }}
              </div>
            </div>
            <div v-else class="spt-inline-empty">
              {{ t("speedtest.client_empty") }}
            </div>
          </div>
        </div>
      </section>

      <section class="pg-card spt-wan">
        <div class="spt-card-head">
          <div>
            <strong>{{ t("speedtest.wan_title") }}</strong>
            <span class="spt-sub">{{ t("speedtest.wan_desc") }}</span>
          </div>
          <n-button
            size="small"
            type="primary"
            :loading="wanBusy"
            :disabled="!snapshot.supported"
            @click="runWan"
            >{{ t("speedtest.run_wan") }}</n-button
          >
        </div>

        <div class="spt-wan-body">
          <div class="spt-wan-result">
            <div v-if="snapshot.wan" class="spt-wan-stats">
              <div class="spt-stat">
                <em>{{ formatMbps(snapshot.wan.download_mbps) }}</em>
                <span>Mbps {{ t("speedtest.download") }}</span>
              </div>
              <div class="spt-stat">
                <em>{{ formatMbps(snapshot.wan.upload_mbps) }}</em>
                <span>Mbps {{ t("speedtest.upload") }}</span>
              </div>
              <div class="spt-stat">
                <em>{{ snapshot.wan.latency_ms.toFixed(0) }}</em>
                <span>{{ t("speedtest.latency") }}</span>
              </div>
              <div class="spt-stat">
                <em>{{ formatTime(snapshot.wan.tested_at) }}</em>
                <span>{{ t("speedtest.last_run") }}</span>
              </div>
            </div>
            <div v-else class="spt-inline-empty">
              {{ t("speedtest.wan_empty") }}
            </div>
          </div>

          <div class="spt-wan-config">
            <div class="spt-form spt-form-1">
              <label class="spt-field">
                <span>{{ t("speedtest.field_download_bytes") }}</span>
                <n-input-number
                  v-model:value="wanForm.wan_download_bytes"
                  :min="1000000"
                  :max="100000000"
                  :step="1000000"
                  :show-button="false"
                />
              </label>
              <label class="spt-field">
                <span>{{ t("speedtest.field_upload_bytes") }}</span>
                <n-input-number
                  v-model:value="wanForm.wan_upload_bytes"
                  :min="1000000"
                  :max="100000000"
                  :step="1000000"
                  :show-button="false"
                />
              </label>
            </div>
            <n-collapse class="spt-advanced">
              <n-collapse-item :title="t('speedtest.advanced')" name="advanced">
                <div class="spt-form spt-form-1">
                  <label class="spt-field">
                    <span>{{ t("speedtest.field_download_url") }}</span>
                    <n-input v-model:value="wanForm.wan_download_url" />
                  </label>
                  <label class="spt-field">
                    <span>{{ t("speedtest.field_upload_url") }}</span>
                    <n-input v-model:value="wanForm.wan_upload_url" />
                  </label>
                  <label class="spt-field">
                    <span>{{ t("speedtest.field_latency_url") }}</span>
                    <n-input v-model:value="wanForm.wan_latency_url" />
                  </label>
                </div>
              </n-collapse-item>
            </n-collapse>
            <div class="spt-actions">
              <n-button size="small" @click="saveWanConfig">{{
                t("speedtest.save_config")
              }}</n-button>
            </div>
          </div>
        </div>

        <div class="spt-table-wrap">
          <table class="spt-table">
            <thead>
              <tr>
                <th>{{ t("speedtest.col_time") }}</th>
                <th class="num">{{ t("speedtest.col_download") }}</th>
                <th class="num">{{ t("speedtest.col_upload") }}</th>
                <th class="num">{{ t("speedtest.col_latency") }}</th>
                <th class="num">{{ t("speedtest.col_down_size") }}</th>
                <th class="num">{{ t("speedtest.col_up_size") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="(item, index) in snapshot.wan_history"
                :key="`${item.tested_at}-${index}`"
              >
                <td class="time">{{ formatTime(item.tested_at) }}</td>
                <td class="num">{{ formatMbps(item.download_mbps) }}</td>
                <td class="num">{{ formatMbps(item.upload_mbps) }}</td>
                <td class="num">{{ item.latency_ms.toFixed(0) }}</td>
                <td class="num">{{ formatBytes(item.download_bytes) }}</td>
                <td class="num">{{ formatBytes(item.upload_bytes) }}</td>
              </tr>
              <tr v-if="snapshot.wan_history.length === 0">
                <td colspan="6">
                  <div class="spt-table-empty">
                    {{ t("speedtest.no_history") }}
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.spt-alert {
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

.spt-grid {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  gap: 20px;
  align-items: start;
}

.spt-iperf3 {
  grid-column: span 12;
  min-width: 0;
}

.spt-iperf3-body {
  padding-top: 12px;
}

.spt-section {
  min-width: 0;
}

.spt-section-head strong {
  display: block;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text2);
}

.spt-section-head .spt-sub {
  margin-top: 0;
}

.spt-server {
  padding-bottom: 16px;
  margin-bottom: 16px;
  border-bottom: 1px solid var(--hig-separator);
}

.spt-wan {
  grid-column: span 12;
  min-width: 0;
}

.spt-card-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--hig-separator);
}

.spt-card-head strong {
  display: block;
  font-size: 15px;
  line-height: 22px;
  color: var(--hig-text);
}

.spt-sub {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.spt-unit {
  margin-left: auto;
  flex: none;
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 11px;
  color: var(--hig-text3);
  white-space: nowrap;
}

.spt-status-line {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 32px;
  padding: 12px 0 0;
  color: var(--hig-text2);
  font-size: 13px;
}

.spt-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--hig-text3);
  flex: none;
}

.spt-dot.on {
  background: var(--hig-success, #2f9e44);
}

.spt-meta {
  margin-left: 8px;
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
  color: var(--hig-text3);
}

.spt-error {
  margin: 8px 0 0;
  padding: 8px 10px;
  border-left: 2px solid var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 7%, var(--hig-card));
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  word-break: break-all;
}

.spt-form {
  display: grid;
  gap: 12px;
  padding-top: 12px;
}

.spt-form-1 {
  grid-template-columns: minmax(0, 1fr);
}

.spt-form-2 {
  grid-template-columns: repeat(2, minmax(0, 1fr));
  column-gap: 24px;
}

.spt-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  min-width: 0;
  font-size: 13px;
  color: var(--hig-text2);
}

.spt-field > span {
  text-align: right;
}

.spt-check {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.spt-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 12px;
  flex-wrap: wrap;
}

.spt-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.spt-result {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}

.spt-stat {
  min-width: 0;
}

.spt-stat em {
  display: block;
  font-style: normal;
  font-size: 20px;
  line-height: 26px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  color: var(--hig-text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.spt-stat span {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.spt-result-foot {
  grid-column: span 3;
  margin-top: 2px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.spt-inline-empty {
  padding: 10px 0 2px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.spt-wan-body {
  display: grid;
  grid-template-columns: minmax(0, 7fr) minmax(300px, 5fr);
  gap: 24px;
  align-items: start;
  padding-top: 12px;
}

.spt-wan-stats {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 16px;
}

.spt-wan-config {
  min-width: 0;
  padding-left: 20px;
  border-left: 1px solid var(--hig-separator);
}

.spt-advanced {
  margin-top: 8px;
}

.spt-table-wrap {
  margin-top: 16px;
  overflow-x: auto;
}

.spt-table {
  width: 100%;
  min-width: 720px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.spt-table th {
  height: 36px;
  padding: 0 12px;
  background: var(--hig-field);
  border-bottom: 1px solid var(--hig-separator);
  border-top: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
}

.spt-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.spt-table tbody tr:last-child td {
  border-bottom: none;
}

.spt-table th:nth-child(1) {
  width: 20%;
}

.spt-table th:nth-child(2),
.spt-table th:nth-child(3) {
  width: 14%;
}

.spt-table th:nth-child(4) {
  width: 12%;
}

.spt-table th:nth-child(5),
.spt-table th:nth-child(6) {
  width: 15%;
}

.spt-table .num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.spt-table .time {
  color: var(--hig-text3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.spt-table-empty {
  padding: 10px 0;
  text-align: center;
  color: var(--hig-text3);
  font-size: 13px;
}

@media (max-width: 1100px) {
  .spt-form-2 {
    grid-template-columns: minmax(0, 1fr);
  }

  .spt-wan-body {
    grid-template-columns: minmax(0, 1fr);
  }

  .spt-wan-config {
    padding-left: 0;
    padding-top: 12px;
    border-left: none;
    border-top: 1px solid var(--hig-separator);
  }
}
</style>
