<script lang="ts" setup>
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { computed, onMounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NCard,
  NEmpty,
  NForm,
  NFormItem,
  NInput,
  NInputNumber,
  NModal,
  NSpin,
  NStep,
  NSteps,
  NTag,
  useDialog,
  useMessage,
} from "naive-ui";

import {
  create_guest_network,
  delete_guest_network,
  get_guest_networks,
  type GuestNetwork,
  type GuestNetworkInput,
  type GuestNetworkSnapshot,
} from "@/api/systemGuestNetwork";

const { t, locale } = useI18n();
const message = useMessage();
const dialog = useDialog();

const snapshot = ref<GuestNetworkSnapshot>({
  networks: [],
  firewall_available: false,
  lan_bridge: "br-lan",
});
const loading = ref(false);
const loadError = ref("");
const wizardOpen = ref(false);
const step = ref(1);
const stepError = ref("");
const creating = ref(false);
const deletingId = ref("");

const form = reactive({
  name: "",
  parent: "ens19",
  vlan_id: 100,
  server_ip: "192.168.60.1",
  prefix_len: 24,
  range_start: "",
  range_end: "",
  lease_time: 7200 as number | null,
});

const networks = computed(() => snapshot.value.networks);
const loaded = ref(false);
const anchor_effective = computed(() => {
  if (!loaded.value) return t("guest_network.anchor_effective_loading");
  if (loadError.value) return t("guest_network.anchor_effective_unknown");
  return t("guest_network.anchor_effective", {
    n: networks.value.length,
    bridge: snapshot.value.lan_bridge,
    firewall: snapshot.value.firewall_available
      ? t("guest_network.firewall_on")
      : t("guest_network.firewall_off"),
  });
});
const anchor_steps = computed(() => [
  { label: t("guest_network.anchor_step_lan") },
  { label: t("guest_network.anchor_step_vlan"), active: true },
  { label: t("guest_network.anchor_step_nft") },
]);
const ifacePreview = computed(() => `guest${form.vlan_id || 0}`);
const gatewayPreview = computed(() =>
  form.server_ip ? `${form.server_ip}/${form.prefix_len}` : "",
);
const poolPreview = computed(() => {
  const start = form.range_start.trim();
  const end = form.range_end.trim();
  if (start && end) return `${start} – ${end}`;
  if (!is_ipv4(form.server_ip.trim())) return t("guest_network.range_ph");
  const generated = default_pool();
  return `${start || generated.start} – ${end || generated.end}`;
});

function ip_to_int(value: string): number {
  return value
    .split(".")
    .reduce((acc, part) => ((acc << 8) | Number(part)) >>> 0, 0);
}

function int_to_ip(value: number): string {
  return [24, 16, 8, 0].map((shift) => (value >>> shift) & 255).join(".");
}

function default_pool(): { start: string; end: string } {
  const ip = ip_to_int(form.server_ip.trim());
  const host_bits = 32 - form.prefix_len;
  const mask = host_bits >= 32 ? 0 : (0xffffffff << host_bits) >>> 0;
  const network = (ip & mask) >>> 0;
  const broadcast = (network | (~mask >>> 0)) >>> 0;
  const start = ip === network ? network + 1 : ip + 1;
  return {
    start: int_to_ip(start >>> 0),
    end: int_to_ip((broadcast - 1) >>> 0),
  };
}

onMounted(load);

async function load() {
  loading.value = true;
  loadError.value = "";
  try {
    snapshot.value = await get_guest_networks();
  } catch (err: any) {
    loadError.value = error_text(err) || t("guest_network.load_failed");
  } finally {
    loading.value = false;
    loaded.value = true;
  }
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function open_wizard() {
  form.name = "";
  form.parent = "ens19";
  form.vlan_id = 100;
  form.server_ip = `192.168.${60 + networks.value.length}.1`;
  form.prefix_len = 24;
  form.range_start = "";
  form.range_end = "";
  form.lease_time = 7200;
  step.value = 1;
  stepError.value = "";
  wizardOpen.value = true;
}

function is_ipv4(value: string): boolean {
  if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(value)) return false;
  return value
    .split(".")
    .every((part) => Number(part) >= 0 && Number(part) <= 255);
}

function validate_step(): boolean {
  stepError.value = "";
  if (step.value === 1) {
    const name = form.name.trim();
    if (!name) {
      stepError.value = `${t("guest_network.name")}：${t("guest_network.required")}`;
      return false;
    }
    if (name.length > 32) {
      stepError.value = t("guest_network.name") + " ≤ 32";
      return false;
    }
    if (!/^[A-Za-z0-9_.-]+$/.test(form.parent.trim())) {
      stepError.value = `${t("guest_network.parent")}：${t("guest_network.required")}`;
      return false;
    }
    if (
      !Number.isInteger(form.vlan_id) ||
      form.vlan_id < 1 ||
      form.vlan_id > 4094
    ) {
      stepError.value = t("guest_network.invalid_vlan");
      return false;
    }
  }
  if (step.value === 2) {
    if (!is_ipv4(form.server_ip.trim())) {
      stepError.value = t("guest_network.invalid_ip");
      return false;
    }
    if (
      !Number.isInteger(form.prefix_len) ||
      form.prefix_len < 1 ||
      form.prefix_len > 30
    ) {
      stepError.value = t("guest_network.invalid_prefix");
      return false;
    }
    const start = form.range_start.trim();
    const end = form.range_end.trim();
    if ((start && !is_ipv4(start)) || (end && !is_ipv4(end))) {
      stepError.value = t("guest_network.invalid_range");
      return false;
    }
    if (form.lease_time !== null && form.lease_time <= 0) {
      stepError.value = t("guest_network.invalid_lease");
      return false;
    }
  }
  return true;
}

function next_step() {
  if (!validate_step()) return;
  step.value = Math.min(3, step.value + 1);
  stepError.value = "";
}

function prev_step() {
  step.value = Math.max(1, step.value - 1);
  stepError.value = "";
}

async function submit() {
  if (!validate_step()) return;
  const range_start = form.range_start.trim();
  const range_end = form.range_end.trim();
  const payload: GuestNetworkInput = {
    name: form.name.trim(),
    parent: form.parent.trim(),
    vlan_id: form.vlan_id,
    server_ip: form.server_ip.trim(),
    prefix_len: form.prefix_len,
    range_start: range_start || null,
    range_end: range_end || null,
    lease_time: form.lease_time || null,
  };
  creating.value = true;
  stepError.value = "";
  try {
    await create_guest_network(payload);
    await load();
    message.success(t("guest_network.created_ok"));
    wizardOpen.value = false;
  } catch (err: any) {
    stepError.value = error_text(err) || t("guest_network.create_failed");
  } finally {
    creating.value = false;
  }
}

function confirm_delete(item: GuestNetwork) {
  dialog.warning({
    title: t("guest_network.delete_title"),
    content: t("guest_network.delete_confirm", { name: item.name }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => remove(item),
  });
}

async function remove(item: GuestNetwork) {
  deletingId.value = item.id;
  try {
    const remaining = await delete_guest_network(item.id);
    snapshot.value = { ...snapshot.value, networks: remaining };
    message.success(t("guest_network.deleted_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("guest_network.delete_failed"));
  } finally {
    deletingId.value = "";
  }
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

function format_lease(sec: number): string {
  if (sec >= 3600 && sec % 3600 === 0) {
    return `${sec / 3600} ${t("guest_network.hours")}`;
  }
  return `${sec} ${t("guest_network.seconds")}`;
}
</script>

<template>
  <div class="pg-page gnet-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("guest_network.title") }}</h1>
        <div class="pg-lede">{{ t("guest_network.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading" @click="load">
          {{ t("guest_network.refresh") }}
        </n-button>
        <n-button type="primary" @click="open_wizard">
          {{ t("guest_network.create") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('guest_network.anchor_what')"
      :layer="t('guest_network.anchor_layer')"
      :impact="t('guest_network.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="loadError" type="error" class="gnet-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="load()">
        {{ t("common.retry") }}
      </button>
    </n-alert>

    <div class="gnet-status">
      <div class="gnet-stat">
        <span class="gnet-label">{{ t("guest_network.count") }}</span>
        <strong>{{ networks.length }}</strong>
      </div>
      <div class="gnet-stat">
        <span class="gnet-label">{{ t("guest_network.lan_bridge") }}</span>
        <strong>{{ snapshot.lan_bridge }}</strong>
      </div>
      <div class="gnet-stat">
        <span class="gnet-label">nft</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="snapshot.firewall_available ? 'success' : 'error'"
        >
          {{
            snapshot.firewall_available
              ? t("guest_network.firewall_on")
              : t("guest_network.firewall_off")
          }}
        </n-tag>
      </div>
    </div>

    <n-spin :show="loading" :description="t('common.loading')">
      <div v-if="networks.length" class="gnet-grid">
        <n-card
          v-for="item in networks"
          :key="item.id"
          class="gnet-card"
          :bordered="false"
        >
          <div class="gnet-card-head">
            <strong class="gnet-name">{{ item.name }}</strong>
            <n-tag size="small" :bordered="false" type="info">
              VLAN {{ item.vlan_id }}
            </n-tag>
          </div>
          <div class="gnet-meta">
            <div>
              <span class="gnet-label">{{ t("guest_network.iface") }}</span>
              <span class="gnet-value"
                >{{ item.iface_name }}@{{ item.parent }}</span
              >
            </div>
            <div>
              <span class="gnet-label">{{ t("guest_network.gateway") }}</span>
              <span class="gnet-value"
                >{{ item.server_ip }}/{{ item.prefix_len }}</span
              >
            </div>
            <div class="gnet-pool">
              <span class="gnet-label">{{ t("guest_network.pool") }}</span>
              <span class="gnet-value"
                >{{ item.range_start }} – {{ item.range_end }}</span
              >
            </div>
            <div>
              <span class="gnet-label">{{ t("guest_network.lease") }}</span>
              <span class="gnet-value">{{
                format_lease(item.lease_time)
              }}</span>
            </div>
          </div>
          <div class="gnet-card-foot">
            <span class="gnet-created">
              {{ t("guest_network.created") }} ·
              {{ format_time(item.created_at) }}
            </span>
            <n-button
              size="small"
              quaternary
              type="error"
              :loading="deletingId === item.id"
              @click="confirm_delete(item)"
            >
              {{ t("guest_network.delete") }}
            </n-button>
          </div>
        </n-card>
      </div>
      <div v-else-if="!loading" class="gnet-empty">
        <n-empty>
          <div class="gnet-empty-title">
            {{ t("guest_network.empty_title") }}
          </div>
          <div class="gnet-empty-hint">{{ t("guest_network.empty_hint") }}</div>
          <template #extra>
            <n-button type="primary" @click="open_wizard">
              {{ t("guest_network.create") }}
            </n-button>
          </template>
        </n-empty>
      </div>
    </n-spin>

    <n-modal
      v-model:show="wizardOpen"
      preset="card"
      class="gnet-wizard"
      :title="t('guest_network.create')"
      :mask-closable="!creating"
      :closable="!creating"
      style="width: min(680px, 94vw)"
    >
      <n-steps :current="step" size="small" class="gnet-steps">
        <n-step :title="t('guest_network.step_identity')" />
        <n-step :title="t('guest_network.step_pool')" />
        <n-step :title="t('guest_network.step_confirm')" />
      </n-steps>

      <n-alert v-if="stepError" type="error" class="gnet-alert">
        {{ stepError }}
      </n-alert>

      <n-form label-placement="top" :show-feedback="false" class="gnet-form">
        <div v-if="step === 1" class="gnet-fields">
          <n-form-item :label="t('guest_network.name')">
            <n-input
              v-model:value="form.name"
              :placeholder="t('guest_network.name_ph')"
              maxlength="32"
              show-count
            />
          </n-form-item>
          <div class="gnet-two">
            <n-form-item :label="t('guest_network.parent')">
              <n-input
                v-model:value="form.parent"
                :placeholder="t('guest_network.parent_ph')"
              />
            </n-form-item>
            <n-form-item :label="t('guest_network.vlan_id')">
              <n-input-number
                v-model:value="form.vlan_id"
                :min="1"
                :max="4094"
                :show-button="false"
                style="width: 100%"
              />
            </n-form-item>
          </div>
          <div class="gnet-hint">
            {{ t("guest_network.identity_hint") }} ·
            <code>{{ ifacePreview }}</code>
          </div>
        </div>

        <div v-else-if="step === 2" class="gnet-fields">
          <div class="gnet-two">
            <n-form-item :label="t('guest_network.server_ip')">
              <n-input
                v-model:value="form.server_ip"
                placeholder="192.168.60.1"
              />
            </n-form-item>
            <n-form-item :label="t('guest_network.prefix_len')">
              <n-input-number
                v-model:value="form.prefix_len"
                :min="1"
                :max="30"
                :show-button="false"
                style="width: 100%"
              />
            </n-form-item>
          </div>
          <div class="gnet-two">
            <n-form-item :label="t('guest_network.range_start')">
              <n-input
                v-model:value="form.range_start"
                :placeholder="t('guest_network.range_ph')"
              />
            </n-form-item>
            <n-form-item :label="t('guest_network.range_end')">
              <n-input
                v-model:value="form.range_end"
                :placeholder="t('guest_network.range_ph')"
              />
            </n-form-item>
          </div>
          <n-form-item :label="t('guest_network.lease_time')">
            <n-input-number
              v-model:value="form.lease_time"
              :min="1"
              :show-button="false"
              :placeholder="t('guest_network.lease_hint')"
              style="width: 100%"
            />
          </n-form-item>
          <div class="gnet-hint">{{ t("guest_network.pool_hint") }}</div>
        </div>

        <div v-else class="gnet-fields">
          <div class="gnet-summary">
            <div>
              <span class="gnet-label">{{
                t("guest_network.summary_name")
              }}</span>
              <span class="gnet-value">{{ form.name.trim() }}</span>
            </div>
            <div>
              <span class="gnet-label">{{
                t("guest_network.summary_iface")
              }}</span>
              <span class="gnet-value"
                >{{ ifacePreview }}@{{ form.parent.trim() }}</span
              >
            </div>
            <div>
              <span class="gnet-label">{{
                t("guest_network.summary_gateway")
              }}</span>
              <span class="gnet-value">{{ gatewayPreview }}</span>
            </div>
            <div class="gnet-pool">
              <span class="gnet-label">{{
                t("guest_network.summary_pool")
              }}</span>
              <span class="gnet-value">{{ poolPreview }}</span>
            </div>
            <div>
              <span class="gnet-label">{{
                t("guest_network.summary_lease")
              }}</span>
              <span class="gnet-value">
                {{ format_lease(form.lease_time || 7200) }}
              </span>
            </div>
          </div>
          <n-alert type="warning" :bordered="false" class="gnet-note">
            {{ t("guest_network.confirm_hint") }}
          </n-alert>
          <div class="gnet-hint">{{ t("guest_network.rollback_note") }}</div>
        </div>
      </n-form>

      <template #footer>
        <div class="gnet-wizard-foot">
          <n-button :disabled="creating" @click="wizardOpen = false">
            {{ t("guest_network.cancel") }}
          </n-button>
          <div class="gnet-wizard-nav">
            <n-button v-if="step > 1" :disabled="creating" @click="prev_step">
              {{ t("guest_network.back") }}
            </n-button>
            <n-button v-if="step < 3" type="primary" @click="next_step">
              {{ t("guest_network.next") }}
            </n-button>
            <n-button v-else type="primary" :loading="creating" @click="submit">
              {{
                creating
                  ? t("guest_network.creating")
                  : t("guest_network.submit")
              }}
            </n-button>
          </div>
        </div>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.gnet-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.gnet-alert {
  margin: 0;
}

.gnet-status {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 24px;
  padding: 12px 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 8px;
}

.gnet-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.gnet-label {
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.gnet-value {
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  word-break: break-all;
}

.gnet-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr));
  gap: 12px;
}

.gnet-card {
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
  max-width: 620px;
}

.gnet-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 12px;
}

.gnet-name {
  font-size: 15px;
  word-break: break-all;
}

.gnet-meta {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
  gap: 12px;
}

.gnet-meta > div,
.gnet-summary > div {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.gnet-pool {
  grid-column: 1 / -1;
}

.gnet-pool .gnet-value {
  white-space: nowrap;
}

.gnet-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
}

.gnet-created {
  font-size: 12px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.gnet-empty {
  padding: 40px 0;
}

.gnet-empty-title {
  margin-bottom: 8px;
  font-size: 15px;
  font-weight: 600;
}

.gnet-empty-hint {
  max-width: 460px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.gnet-steps {
  margin-bottom: 20px;
}

.gnet-fields {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.gnet-two {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: 12px;
}

.gnet-hint {
  font-size: 12px;
  line-height: 1.6;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.gnet-hint code {
  padding: 0 4px;
  border-radius: 4px;
  background: rgba(128, 128, 128, 0.12);
}

.gnet-summary {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 12px;
  padding: 12px 0;
}

.gnet-note {
  margin: 0;
}

.gnet-wizard-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.gnet-wizard-nav {
  display: flex;
  gap: 8px;
}

@media (max-width: 640px) {
  .gnet-status {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .gnet-stat {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .gnet-grid {
    grid-template-columns: 1fr;
  }

  .gnet-card-foot {
    align-items: flex-start;
    flex-direction: column;
  }

  .gnet-wizard-nav {
    justify-content: flex-end;
  }
}
</style>
