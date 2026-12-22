<script lang="ts" setup>
import { computed, onMounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NCard,
  NCollapse,
  NCollapseItem,
  NEmpty,
  NForm,
  NFormItem,
  NInput,
  NInputNumber,
  NModal,
  NRadioButton,
  NRadioGroup,
  NSpin,
  NStep,
  NSteps,
  NSwitch,
  NTag,
  useDialog,
  useMessage,
} from "naive-ui";

import {
  apply_wifi_guest_ap,
  delete_wifi_guest_ap,
  get_wifi_guest_ap,
  preview_wifi_guest_ap,
  type WifiGuestApInput,
  type WifiGuestApPreview,
  type WifiGuestApSnapshot,
} from "@/api/systemWifiGuestAp";

const { t, locale } = useI18n();
const message = useMessage();
const dialog = useDialog();

const snapshot = ref<WifiGuestApSnapshot>({
  ap: null,
  status: null,
  ifaces: [],
  hostapd_available: false,
  firewall_available: false,
  lan_bridge: "br-lan",
});
const loading = ref(false);
const loadError = ref("");
const wizardOpen = ref(false);
const step = ref(1);
const stepError = ref("");
const applying = ref(false);
const deleting = ref(false);
const preview = ref<WifiGuestApPreview | null>(null);
const previewing = ref(false);

const form = reactive({
  iface: "",
  ssid: "",
  passphrase: "",
  band: "2g" as "2g" | "5g",
  channel: "auto" as number | "auto",
  isolation: true,
  server_ip: "192.168.70.1",
  prefix_len: 24,
  range_start: "",
  range_end: "",
  lease_time: 7200 as number | null,
});

const channels = computed<number[]>(() => {
  const iface = snapshot.value.ifaces.find((item) => item.name === form.iface);
  const phy = iface?.phy;
  const reported = form.band === "5g" ? phy?.channels_5g : phy?.channels_2g;
  if (reported && reported.length) return reported;
  return form.band === "5g" ? [36, 40, 44, 48] : [1, 6, 11];
});

const channelLabel = computed(() =>
  form.channel === "auto"
    ? t("wifi_guest_ap.channel_auto")
    : String(form.channel),
);

const gatewayPreview = computed(() =>
  form.server_ip ? `${form.server_ip}/${form.prefix_len}` : "",
);

const running = computed(() => snapshot.value.status?.state === "running");
const stateText = computed(() => {
  const state = snapshot.value.status?.state;
  if (state === "running") return t("wifi_guest_ap.state_running");
  if (state === "starting") return t("wifi_guest_ap.state_starting");
  return t("wifi_guest_ap.state_stopped");
});

onMounted(load);

async function load() {
  loading.value = true;
  loadError.value = "";
  try {
    snapshot.value = await get_wifi_guest_ap();
  } catch (err: any) {
    loadError.value = error_text(err) || t("wifi_guest_ap.load_failed");
  } finally {
    loading.value = false;
  }
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function open_wizard() {
  const ap = snapshot.value.ap;
  if (ap) {
    form.iface = ap.iface;
    form.ssid = ap.ssid;
    form.passphrase = "";
    form.band = ap.band === "5g" ? "5g" : "2g";
    form.channel = ap.channel ?? "auto";
    form.isolation = ap.isolation;
    form.server_ip = ap.server_ip;
    form.prefix_len = ap.prefix_len;
    form.range_start = ap.range_start;
    form.range_end = ap.range_end;
    form.lease_time = ap.lease_time;
  } else {
    form.iface = snapshot.value.ifaces[0]?.name || "";
    form.ssid = "ostium-guest";
    form.passphrase = "";
    form.band = "2g";
    form.channel = "auto";
    form.isolation = true;
    form.server_ip = "192.168.70.1";
    form.prefix_len = 24;
    form.range_start = "";
    form.range_end = "";
    form.lease_time = 7200;
  }
  preview.value = null;
  stepError.value = "";
  step.value = 1;
  wizardOpen.value = true;
}

const editing = computed(() => Boolean(snapshot.value.ap));

function validate_step(): boolean {
  stepError.value = "";
  if (step.value === 1) {
    if (!form.iface) {
      stepError.value = t("wifi_guest_ap.no_iface");
      return false;
    }
    const ssid = form.ssid.trim();
    if (!ssid) {
      stepError.value = `${t("wifi_guest_ap.ssid")}：${t("guest_network.required")}`;
      return false;
    }
    if (new TextEncoder().encode(ssid).length > 32) {
      stepError.value = t("wifi_guest_ap.ssid_too_long");
      return false;
    }
    // 重新配置时可以留空表示沿用原口令，首次配置必须填。
    if (!editing.value || form.passphrase.trim()) {
      const pass = form.passphrase.trim();
      if (pass.length < 8 || pass.length > 63) {
        stepError.value = t("wifi_guest_ap.pass_hint");
        return false;
      }
    }
  }
  if (step.value === 3) {
    if (!is_ipv4(form.server_ip.trim())) {
      stepError.value = t("guest_network.invalid_ip");
      return false;
    }
    if (form.prefix_len < 1 || form.prefix_len > 30) {
      stepError.value = t("guest_network.invalid_prefix");
      return false;
    }
  }
  return true;
}

async function next_step() {
  if (!validate_step()) return;
  if (step.value === 2) {
    step.value = 3;
    await run_preview();
    return;
  }
  step.value = Math.min(3, step.value + 1);
  stepError.value = "";
}

function prev_step() {
  step.value = Math.max(1, step.value - 1);
  stepError.value = "";
}

function is_ipv4(value: string): boolean {
  if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(value)) return false;
  return value
    .split(".")
    .every((part) => Number(part) >= 0 && Number(part) <= 255);
}

function payload(): WifiGuestApInput {
  return {
    iface: form.iface,
    ssid: form.ssid.trim(),
    passphrase: form.passphrase.trim(),
    band: form.band,
    channel: form.channel === "auto" ? null : form.channel,
    isolation: form.isolation,
    server_ip: form.server_ip.trim(),
    prefix_len: form.prefix_len,
    range_start: form.range_start.trim() || null,
    range_end: form.range_end.trim() || null,
    lease_time: form.lease_time || null,
  };
}

async function run_preview() {
  previewing.value = true;
  preview.value = null;
  try {
    preview.value = await preview_wifi_guest_ap(payload());
  } catch (err: any) {
    stepError.value = error_text(err) || t("wifi_guest_ap.preview_failed");
  } finally {
    previewing.value = false;
  }
}

async function submit() {
  if (!validate_step()) return;
  applying.value = true;
  stepError.value = "";
  try {
    const status = await apply_wifi_guest_ap(payload());
    await load();
    message.success(
      status.state === "running"
        ? t("wifi_guest_ap.applied_ok")
        : t("wifi_guest_ap.applied_starting"),
    );
    wizardOpen.value = false;
  } catch (err: any) {
    stepError.value = error_text(err) || t("wifi_guest_ap.apply_failed");
  } finally {
    applying.value = false;
  }
}

function confirm_delete() {
  dialog.warning({
    title: t("wifi_guest_ap.delete_title"),
    content: t("wifi_guest_ap.delete_confirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => remove(),
  });
}

async function remove() {
  deleting.value = true;
  try {
    await delete_wifi_guest_ap();
    await load();
    message.success(t("wifi_guest_ap.deleted_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wifi_guest_ap.delete_failed"));
  } finally {
    deleting.value = false;
  }
}

function format_bytes(value: number | null): string {
  if (value === null || value === undefined) return "—";
  const units = ["B", "KB", "MB", "GB"];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function format_time(sec: number): string {
  if (!sec) return "—";
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  return new Intl.DateTimeFormat(lang, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(sec * 1000));
}
</script>

<template>
  <div class="pg-page wgap-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wifi_guest_ap.title") }}</h1>
        <div class="pg-lede">{{ t("wifi_guest_ap.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading" @click="load">
          {{ t("wifi_guest_ap.refresh") }}
        </n-button>
        <n-button type="primary" @click="open_wizard">
          {{
            editing ? t("wifi_guest_ap.reconfigure") : t("wifi_guest_ap.create")
          }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="loadError" type="error" class="wgap-alert">
      {{ loadError }}
    </n-alert>

    <div class="wgap-status">
      <div class="wgap-stat">
        <span class="wgap-label">{{ t("wifi_guest_ap.radio") }}</span>
        <strong>{{ snapshot.ifaces.length }}</strong>
      </div>
      <div class="wgap-stat">
        <span class="wgap-label">hostapd</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="snapshot.hostapd_available ? 'success' : 'error'"
        >
          {{
            snapshot.hostapd_available
              ? t("wifi_guest_ap.available")
              : t("wifi_guest_ap.missing")
          }}
        </n-tag>
      </div>
      <div class="wgap-stat">
        <span class="wgap-label">nft</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="snapshot.firewall_available ? 'success' : 'error'"
        >
          {{
            snapshot.firewall_available
              ? t("wifi_guest_ap.available")
              : t("wifi_guest_ap.missing")
          }}
        </n-tag>
      </div>
      <div class="wgap-stat">
        <span class="wgap-label">{{ t("wifi_guest_ap.lan_bridge") }}</span>
        <strong>{{ snapshot.lan_bridge }}</strong>
      </div>
    </div>

    <n-spin :show="loading">
      <n-card v-if="snapshot.ap" class="wgap-card" :bordered="true">
        <div class="wgap-card-head">
          <div>
            <div class="wgap-ssid">{{ snapshot.ap.ssid }}</div>
            <div class="wgap-sub">{{ snapshot.ap.iface }}</div>
          </div>
          <n-tag
            size="small"
            :bordered="false"
            :type="running ? 'success' : 'warning'"
          >
            {{ stateText }}
          </n-tag>
        </div>

        <div class="wgap-meta">
          <div>
            <span class="wgap-label">{{ t("wifi_guest_ap.band") }}</span>
            <span class="wgap-value">{{ snapshot.ap.band }}</span>
          </div>
          <div>
            <span class="wgap-label">{{ t("wifi_guest_ap.channel") }}</span>
            <span class="wgap-value">{{ snapshot.ap.channel }}</span>
          </div>
          <div>
            <span class="wgap-label">{{ t("wifi_guest_ap.isolation") }}</span>
            <span class="wgap-value">
              {{
                snapshot.ap.isolation
                  ? t("wifi_guest_ap.isolation_on")
                  : t("wifi_guest_ap.isolation_off")
              }}
            </span>
          </div>
          <div>
            <span class="wgap-label">{{ t("wifi_guest_ap.gateway") }}</span>
            <span class="wgap-value"
              >{{ snapshot.ap.server_ip }}/{{ snapshot.ap.prefix_len }}</span
            >
          </div>
          <div class="wgap-pool">
            <span class="wgap-label">{{ t("wifi_guest_ap.pool") }}</span>
            <span class="wgap-value">
              {{ snapshot.ap.range_start }} – {{ snapshot.ap.range_end }}
            </span>
          </div>
          <div>
            <span class="wgap-label">{{ t("wifi_guest_ap.stations") }}</span>
            <span class="wgap-value">{{ snapshot.status?.stations ?? 0 }}</span>
          </div>
        </div>

        <div v-if="snapshot.status?.clients.length" class="wgap-clients">
          <div
            v-for="client in snapshot.status.clients"
            :key="client.mac"
            class="wgap-client"
          >
            <span class="wgap-mac">{{ client.mac }}</span>
            <span class="wgap-client-meta">
              {{ client.signal_dbm ?? "—" }} dBm · ↓{{
                format_bytes(client.rx_bytes)
              }}
              ↑{{ format_bytes(client.tx_bytes) }}
            </span>
          </div>
        </div>
        <div v-else class="wgap-hint">
          {{ t("wifi_guest_ap.no_client") }}
        </div>

        <div class="wgap-card-foot">
          <span class="wgap-hint">
            {{ t("wifi_guest_ap.created_at") }}
            {{ format_time(snapshot.ap.created_at) }}
          </span>
          <n-button
            quaternary
            type="error"
            :loading="deleting"
            @click="confirm_delete"
          >
            {{ t("wifi_guest_ap.delete") }}
          </n-button>
        </div>
      </n-card>

      <n-empty
        v-else
        class="wgap-empty"
        :description="t('wifi_guest_ap.empty_title')"
      >
        <template #extra>
          <div class="wgap-empty-hint">{{ t("wifi_guest_ap.empty_hint") }}</div>
        </template>
      </n-empty>
    </n-spin>

    <n-modal
      v-model:show="wizardOpen"
      preset="card"
      :title="t('wifi_guest_ap.wizard_title')"
      :style="{ width: 'min(640px, calc(100vw - 32px))' }"
    >
      <n-steps :current="step" size="small" class="wgap-steps">
        <n-step
          :title="t('wifi_guest_ap.step_radio')"
          :description="t('wifi_guest_ap.step_radio_desc')"
        />
        <n-step
          :title="t('wifi_guest_ap.step_radio_band')"
          :description="t('wifi_guest_ap.step_radio_band_desc')"
        />
        <n-step
          :title="t('wifi_guest_ap.step_network')"
          :description="t('wifi_guest_ap.step_network_desc')"
        />
      </n-steps>

      <n-alert v-if="stepError" type="error" class="wgap-alert">
        {{ stepError }}
      </n-alert>

      <n-form :model="form">
        <div v-if="step === 1" class="wgap-fields">
          <n-form-item :label="t('wifi_guest_ap.iface')">
            <n-radio-group v-model:value="form.iface" class="wgap-radios">
              <n-radio-button
                v-for="iface in snapshot.ifaces"
                :key="iface.name"
                :value="iface.name"
              >
                {{ iface.name }}
              </n-radio-button>
            </n-radio-group>
          </n-form-item>
          <div v-if="!snapshot.ifaces.length" class="wgap-hint">
            {{ t("wifi_guest_ap.no_iface") }}
          </div>
          <n-form-item :label="t('wifi_guest_ap.ssid')">
            <n-input
              v-model:value="form.ssid"
              :placeholder="t('wifi_guest_ap.ssid_ph')"
            />
          </n-form-item>
          <n-form-item :label="t('wifi_guest_ap.passphrase')">
            <n-input
              v-model:value="form.passphrase"
              type="password"
              show-password-on="click"
              :placeholder="
                editing
                  ? t('wifi_guest_ap.pass_keep_ph')
                  : t('wifi_guest_ap.pass_ph')
              "
            />
          </n-form-item>
          <div class="wgap-hint">{{ t("wifi_guest_ap.pass_hint") }}</div>
        </div>

        <div v-else-if="step === 2" class="wgap-fields">
          <n-form-item :label="t('wifi_guest_ap.band')">
            <n-radio-group
              v-model:value="form.band"
              @update:value="form.channel = 'auto'"
            >
              <n-radio-button value="2g">2.4G</n-radio-button>
              <n-radio-button value="5g">5G</n-radio-button>
            </n-radio-group>
          </n-form-item>
          <n-form-item :label="t('wifi_guest_ap.channel')">
            <n-radio-group v-model:value="form.channel">
              <n-radio-button value="auto">
                {{ t("wifi_guest_ap.channel_auto") }}
              </n-radio-button>
              <n-radio-button v-for="ch in channels" :key="ch" :value="ch">
                {{ ch }}
              </n-radio-button>
            </n-radio-group>
          </n-form-item>
          <div class="wgap-hint">
            {{ t("wifi_guest_ap.channel_now") }} {{ channelLabel }}
          </div>
          <n-form-item :label="t('wifi_guest_ap.isolation')">
            <n-switch v-model:value="form.isolation" />
          </n-form-item>
          <div class="wgap-hint">{{ t("wifi_guest_ap.isolation_hint") }}</div>
        </div>

        <div v-else class="wgap-fields">
          <div class="wgap-two">
            <n-form-item :label="t('wifi_guest_ap.gateway')">
              <n-input
                v-model:value="form.server_ip"
                placeholder="192.168.70.1"
              />
            </n-form-item>
            <n-form-item :label="t('wifi_guest_ap.prefix_len')">
              <n-input-number
                v-model:value="form.prefix_len"
                :min="1"
                :max="30"
                :show-button="false"
                style="width: 100%"
              />
            </n-form-item>
          </div>
          <div class="wgap-two">
            <n-form-item :label="t('wifi_guest_ap.range_start')">
              <n-input
                v-model:value="form.range_start"
                :placeholder="t('guest_network.range_ph')"
              />
            </n-form-item>
            <n-form-item :label="t('wifi_guest_ap.range_end')">
              <n-input
                v-model:value="form.range_end"
                :placeholder="t('guest_network.range_ph')"
              />
            </n-form-item>
          </div>
          <n-form-item :label="t('wifi_guest_ap.lease_time')">
            <n-input-number
              v-model:value="form.lease_time"
              :min="1"
              :show-button="false"
              style="width: 100%"
            />
          </n-form-item>

          <div class="wgap-summary">
            <div>
              <span class="wgap-label">{{ t("wifi_guest_ap.ssid") }}</span>
              <span class="wgap-value">{{ form.ssid }}</span>
            </div>
            <div>
              <span class="wgap-label">{{ t("wifi_guest_ap.iface") }}</span>
              <span class="wgap-value">{{ form.iface }}</span>
            </div>
            <div>
              <span class="wgap-label">{{ t("wifi_guest_ap.gateway") }}</span>
              <span class="wgap-value">{{ gatewayPreview }}</span>
            </div>
            <div>
              <span class="wgap-label">{{ t("wifi_guest_ap.channel") }}</span>
              <span class="wgap-value">{{ channelLabel }}</span>
            </div>
          </div>

          <n-spin :show="previewing">
            <n-alert
              v-for="warning in preview?.warnings || []"
              :key="warning"
              type="warning"
              :bordered="false"
              class="wgap-alert"
            >
              {{ warning }}
            </n-alert>
            <n-collapse v-if="preview" class="wgap-preview">
              <n-collapse-item
                :title="t('wifi_guest_ap.hostapd_preview')"
                name="conf"
              >
                <pre class="wgap-code">{{ preview.hostapd_config }}</pre>
              </n-collapse-item>
            </n-collapse>
          </n-spin>
        </div>
      </n-form>

      <template #footer>
        <div class="wgap-wizard-foot">
          <n-button :disabled="applying" @click="wizardOpen = false">
            {{ t("guest_network.cancel") }}
          </n-button>
          <div class="wgap-wizard-nav">
            <n-button v-if="step > 1" :disabled="applying" @click="prev_step">
              {{ t("guest_network.back") }}
            </n-button>
            <n-button v-if="step < 3" type="primary" @click="next_step">
              {{ t("guest_network.next") }}
            </n-button>
            <n-button v-else type="primary" :loading="applying" @click="submit">
              {{
                applying
                  ? t("wifi_guest_ap.applying")
                  : t("wifi_guest_ap.apply")
              }}
            </n-button>
          </div>
        </div>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.wgap-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.wgap-alert {
  margin: 0;
}

.wgap-status {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 24px;
  padding: 12px 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 8px;
}

.wgap-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.wgap-label {
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wgap-value {
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  word-break: break-all;
}

.wgap-card {
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
  max-width: 720px;
}

.wgap-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 16px;
}

.wgap-ssid {
  font-size: 16px;
  font-weight: 600;
  word-break: break-all;
}

.wgap-sub {
  margin-top: 2px;
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wgap-meta {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
  gap: 12px;
}

.wgap-meta > div,
.wgap-summary > div {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.wgap-pool {
  grid-column: 1 / -1;
}

.wgap-clients {
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.wgap-client {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.wgap-mac {
  font-size: 13px;
  font-variant-numeric: tabular-nums;
}

.wgap-client-meta {
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wgap-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
}

.wgap-hint {
  font-size: 12px;
  line-height: 1.6;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wgap-empty {
  padding: 40px 0;
}

.wgap-empty-hint {
  max-width: 460px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.wgap-steps {
  margin-bottom: 20px;
}

.wgap-fields {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.wgap-two {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: 12px;
}

.wgap-radios {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.wgap-summary {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 12px;
  padding: 12px 0;
}

.wgap-preview {
  margin-top: 8px;
}

.wgap-code {
  margin: 0;
  padding: 12px;
  border-radius: 8px;
  background: rgba(128, 128, 128, 0.1);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
}

.wgap-wizard-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.wgap-wizard-nav {
  display: flex;
  gap: 8px;
}

@media (max-width: 640px) {
  .wgap-status {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .wgap-stat {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .wgap-card-foot {
    align-items: flex-start;
    flex-direction: column;
  }

  .wgap-wizard-nav {
    justify-content: flex-end;
  }
}
</style>
