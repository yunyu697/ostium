<script lang="ts" setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NCard,
  NInput,
  NInputNumber,
  NPopconfirm,
  NSelect,
  NSpin,
  NSwitch,
  NTag,
  useMessage,
} from "naive-ui";

import {
  clear_dmz,
  delete_upnp_mapping,
  get_dmz,
  get_upnp_audit,
  get_upnp_status,
  save_dmz,
  save_upnp_config,
  type DmzView,
  type UpnpAuditView,
  type UpnpMappingView,
  type UpnpStatusView,
} from "@/api/upnp";
import { link_label, wan_link_options } from "@/lib/wan/wan_link";
import { useWanLinkStore } from "@/stores/wan_link";
import ListTable from "@/components/common/ListTable.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import type { ListColumn } from "@/components/common/listTable";

const { t } = useI18n();
const message = useMessage();
const wanLinkStore = useWanLinkStore();

const empty_status = (): UpnpStatusView => ({
  enabled: false,
  allow_natpmp: false,
  wan_link_id: null,
  default_lease_secs: 3600,
  max_lease_secs: 604800,
  reserved_ports: [22, 80, 443],
  lan_cidrs: [],
  mappings: [],
});

const empty_dmz = (): DmzView => ({
  enabled: false,
  target_ip: null,
  rule_id: null,
  excluded_below: 1024,
  excluded_by_rules: 0,
});

const status = ref<UpnpStatusView>(empty_status());
const dmz = ref<DmzView>(empty_dmz());
const audit = ref<UpnpAuditView[]>([]);
const loading = ref(true);
const load_error = ref("");
const saving = ref(false);
const dmz_saving = ref(false);
const dmz_target = ref("");
let timer: number | undefined;

// 表单用「分钟」呈现租约：秒数在界面上读不出来（604800 秒是多少没人算）。
const form = reactive({
  enabled: false,
  allow_natpmp: false,
  wan_link_id: null as string | null,
  default_lease_min: 60,
  max_lease_min: 10080,
  reserved_ports_text: "22, 80, 443",
});
let applying = false;
const dirty = ref(false);

const wan_options = computed(() => wan_link_options(wanLinkStore.links));
const mappings = computed(() => status.value.mappings);
const anchor_steps = computed(() => [
  { label: t("upnp.anchor_step_lan") },
  { label: t("upnp.anchor_step_open"), active: true },
  { label: t("upnp.anchor_step_wan") },
]);

const anchor_effective = computed(() => {
  if (loading.value) return t("upnp.anchor_effective_loading");
  if (load_error.value) return t("upnp.anchor_effective_unknown");
  return t("upnp.anchor_effective", {
    upnp: status.value.enabled ? t("upnp.enabled_on") : t("upnp.enabled_off"),
    mappings: mappings.value.length,
    dmz: dmz.value.enabled
      ? (dmz.value.target_ip ?? t("upnp.anchor_effective_unknown"))
      : t("upnp.dmz_off"),
  });
});
const wan_label = computed(() => {
  const id = status.value.wan_link_id;
  if (!id) return t("upnp.field_wan_link_auto");
  return link_label(wanLinkStore.links, id) || t("upnp.field_wan_link_auto");
});

watch(
  form,
  () => {
    if (!applying) dirty.value = true;
  },
  { deep: true },
);

function apply_status(data: UpnpStatusView) {
  applying = true;
  form.enabled = data.enabled;
  form.allow_natpmp = data.allow_natpmp;
  form.wan_link_id = data.wan_link_id;
  form.default_lease_min = Math.max(
    1,
    Math.round(data.default_lease_secs / 60),
  );
  form.max_lease_min = Math.max(1, Math.round(data.max_lease_secs / 60));
  form.reserved_ports_text = data.reserved_ports.join(", ");
  applying = false;
}

function apply_dmz(data: DmzView) {
  dmz.value = data;
  dmz_target.value = data.target_ip ?? "";
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  load_error.value = "";
  try {
    const [status_data, dmz_data, audit_data] = await Promise.all([
      get_upnp_status(),
      get_dmz(),
      get_upnp_audit(200),
    ]);
    status.value = status_data;
    if (!silent || !dirty.value) apply_status(status_data);
    apply_dmz(dmz_data);
    audit.value = audit_data;
    if (!silent) dirty.value = false;
  } catch (error: any) {
    load_error.value = error?.response?.data?.message ?? t("upnp.load_failed");
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  load();
  wanLinkStore.UPDATE_INFO();
  timer = window.setInterval(() => {
    if (!document.hidden) load(true);
  }, 20000);
});

onUnmounted(() => {
  if (timer !== undefined) window.clearInterval(timer);
});

function parse_ports(raw: string): number[] | null {
  const parts = raw
    .split(/[,，\s]+/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
  const ports: number[] = [];
  for (const part of parts) {
    const value = Number(part);
    if (!Number.isInteger(value) || value < 1 || value > 65535) return null;
    if (!ports.includes(value)) ports.push(value);
  }
  return ports;
}

async function save_gateway() {
  const ports = parse_ports(form.reserved_ports_text);
  if (ports === null) {
    message.error(t("upnp.reserved_ports_invalid"));
    return;
  }
  saving.value = true;
  try {
    const data = await save_upnp_config({
      enabled: form.enabled,
      allow_natpmp: form.allow_natpmp,
      wan_link_id: form.wan_link_id,
      default_lease_secs: Math.round(form.default_lease_min * 60),
      max_lease_secs: Math.round(form.max_lease_min * 60),
      reserved_ports: ports,
    });
    status.value = data;
    apply_status(data);
    dirty.value = false;
    message.success(t("upnp.saved"));
  } catch (error: any) {
    message.error(error?.response?.data?.message ?? t("upnp.save_failed"));
  } finally {
    saving.value = false;
  }
}

async function enable_dmz() {
  const target = dmz_target.value.trim();
  if (!target) {
    message.error(t("upnp.dmz_target_invalid"));
    return;
  }
  dmz_saving.value = true;
  try {
    apply_dmz(await save_dmz(true, target));
    message.success(t("upnp.saved"));
  } catch (error: any) {
    message.error(error?.response?.data?.message ?? t("upnp.dmz_failed"));
  } finally {
    dmz_saving.value = false;
  }
}

async function disable_dmz() {
  dmz_saving.value = true;
  try {
    apply_dmz(await clear_dmz());
    message.success(t("upnp.saved"));
  } catch (error: any) {
    message.error(error?.response?.data?.message ?? t("upnp.dmz_failed"));
  } finally {
    dmz_saving.value = false;
  }
}

async function remove_mapping(rule_id: string) {
  try {
    await delete_upnp_mapping(rule_id);
    message.success(t("upnp.deleted"));
    await load(true);
  } catch (error: any) {
    message.error(error?.response?.data?.message ?? t("upnp.delete_failed"));
  }
}

function lease_text(mapping: UpnpMappingView): string {
  if (mapping.remaining_secs === null) return t("upnp.lease_permanent");
  if (mapping.remaining_secs <= 0) return t("upnp.lease_expired");
  const total = mapping.remaining_secs;
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}

function fmt_time(ts: number): string {
  if (!ts) return "—";
  return new Date(ts * 1000).toLocaleTimeString(undefined, { hour12: false });
}

function outcome_label(outcome: string): string {
  const key = `upnp.outcome_${outcome}`;
  const text = t(key);
  return text === key ? outcome : text;
}

function outcome_type(outcome: string) {
  if (outcome === "accepted") return "success";
  if (outcome === "rejected") return "warning";
  return "default";
}

// as you type：目标只允许 IPv4 数字与点，避免把域名写进去等后端报 422。
function on_target_input(value: string) {
  dmz_target.value = value.replace(/[^0-9.]/g, "");
}

/* 两张表都换 T2 共用行表壳（ListTable）：原先每张表都带一套桌面 <table> 与一套
 * 窄档 up-list 行，两套 DOM + 两套 CSS 只为响应式；ListTable 三档同一张表。 */
const mapping_cols = computed<ListColumn[]>(() => [
  { key: "protocol", label: t("upnp.col_protocol"), w: "96px" },
  { key: "port", label: t("upnp.col_external"), w: "180px" },
  { key: "client", label: t("upnp.col_client"), w: "minmax(0,1.2fr)" },
  { key: "lease", label: t("upnp.col_lease"), w: "minmax(0,1fr)" },
  { key: "desc", label: t("upnp.col_desc"), w: "minmax(0,1.4fr)" },
  { key: "actions", label: t("upnp.col_actions"), w: "96px", align: "right" },
]);

const audit_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("upnp.col_time"), w: "132px" },
  { key: "outcome", label: t("upnp.col_outcome"), w: "104px" },
  { key: "client", label: t("upnp.col_client"), w: "minmax(0,1.2fr)" },
  { key: "port", label: t("upnp.col_external"), w: "120px" },
  { key: "detail", label: t("upnp.col_detail"), w: "minmax(0,2fr)" },
]);
</script>

<template>
  <div class="pg-page up-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("upnp.title") }}</h1>
        <div class="pg-lede">{{ t("upnp.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading" @click="load()">
          {{ t("upnp.refresh") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('upnp.anchor_what')"
      :layer="t('upnp.anchor_layer')"
      :impact="t('upnp.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="load_error" type="error" class="up-alert">
      {{ load_error }}
    </n-alert>

    <div class="up-summary">
      <div class="up-stat">
        <span class="up-label">{{ t("upnp.enabled") }}</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="status.enabled ? 'success' : 'default'"
        >
          {{ status.enabled ? t("upnp.enabled_on") : t("upnp.enabled_off") }}
        </n-tag>
      </div>
      <div class="up-stat">
        <span class="up-label">{{ t("upnp.natpmp") }}</span>
        <strong>{{
          status.allow_natpmp && status.enabled
            ? t("upnp.enabled_on")
            : t("upnp.enabled_off")
        }}</strong>
      </div>
      <div class="up-stat">
        <span class="up-label">{{ t("upnp.mappings_count") }}</span>
        <strong>{{ mappings.length }}</strong>
      </div>
      <div class="up-stat">
        <span class="up-label">{{ t("upnp.dmz_state") }}</span>
        <n-tag
          size="small"
          :bordered="false"
          :type="dmz.enabled ? 'error' : 'default'"
        >
          {{ dmz.enabled ? dmz.target_ip : t("upnp.dmz_off") }}
        </n-tag>
      </div>
    </div>

    <n-spin :show="loading" :description="t('common.loading')">
      <div class="up-grid">
        <n-card class="up-card up-card-gateway" :bordered="true">
          <div class="up-card-head">
            <span class="up-card-title">{{ t("upnp.gateway_title") }}</span>
            <n-button
              type="primary"
              size="small"
              :loading="saving"
              @click="save_gateway"
            >
              {{ t("common.save") }}
            </n-button>
          </div>
          <p class="up-hint">{{ t("upnp.gateway_hint") }}</p>

          <div class="up-form">
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_enabled") }}</span>
              <div class="up-field-body">
                <n-switch v-model:value="form.enabled" />
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_natpmp") }}</span>
              <div class="up-field-body">
                <n-switch v-model:value="form.allow_natpmp" />
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_wan_link") }}</span>
              <div class="up-field-body">
                <n-select
                  v-model:value="form.wan_link_id"
                  :options="wan_options"
                  :placeholder="t('upnp.field_wan_link_auto')"
                  clearable
                />
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_default_lease") }}</span>
              <div class="up-field-body">
                <n-input-number
                  v-model:value="form.default_lease_min"
                  :min="1"
                  :max="1440"
                  style="width: 160px"
                >
                  <template #suffix>{{ t("upnp.unit_min") }}</template>
                </n-input-number>
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_max_lease") }}</span>
              <div class="up-field-body">
                <n-input-number
                  v-model:value="form.max_lease_min"
                  :min="1"
                  :max="43200"
                  style="width: 160px"
                >
                  <template #suffix>{{ t("upnp.unit_min") }}</template>
                </n-input-number>
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.field_reserved_ports") }}</span>
              <div class="up-field-body up-field-stack">
                <n-input
                  v-model:value="form.reserved_ports_text"
                  placeholder="22, 80, 443"
                />
                <span class="up-hint">{{ t("upnp.reserved_ports_hint") }}</span>
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.lan_cidrs") }}</span>
              <div class="up-field-body">
                <span v-if="status.lan_cidrs.length" class="up-value">
                  {{ status.lan_cidrs.join(" · ") }}
                </span>
                <span v-else class="up-warn up-value">
                  {{ t("upnp.lan_cidrs_empty") }}
                </span>
              </div>
            </div>
          </div>
        </n-card>

        <n-card class="up-card up-card-dmz" :bordered="true">
          <div class="up-card-head">
            <span class="up-card-title">{{ t("upnp.dmz_title") }}</span>
            <n-tag
              size="small"
              :bordered="false"
              :type="dmz.enabled ? 'error' : 'default'"
            >
              {{ dmz.enabled ? t("upnp.enabled_on") : t("upnp.enabled_off") }}
            </n-tag>
          </div>
          <p class="up-hint">{{ t("upnp.dmz_hint") }}</p>

          <div class="up-form">
            <div class="up-field">
              <span class="up-label">{{ t("upnp.dmz_target") }}</span>
              <div class="up-field-body">
                <n-input
                  :value="dmz_target"
                  :placeholder="t('upnp.dmz_target_placeholder')"
                  :disabled="dmz_saving"
                  @update:value="on_target_input"
                />
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.dmz_active") }}</span>
              <div class="up-field-body">
                <span v-if="dmz.enabled" class="up-value up-mono">
                  {{ dmz.target_ip }}
                </span>
                <span v-else class="up-value">{{ t("upnp.dmz_off") }}</span>
              </div>
            </div>
            <div class="up-field">
              <span class="up-label">{{ t("upnp.dmz_excluded") }}</span>
              <div class="up-field-body">
                <span class="up-value">
                  {{
                    t("upnp.dmz_excluded_value", {
                      count: dmz.excluded_by_rules,
                    })
                  }}
                </span>
              </div>
            </div>
          </div>

          <div class="up-dmz-actions">
            <!-- 二次确认：整机暴露是安全动作，一次点击不能生效 -->
            <n-popconfirm
              :positive-text="t('upnp.dmz_confirm_ok')"
              @positive-click="enable_dmz"
            >
              <template #trigger>
                <n-button type="error" :loading="dmz_saving">
                  {{ t("upnp.dmz_enable") }}
                </n-button>
              </template>
              <div class="up-confirm">{{ t("upnp.dmz_confirm") }}</div>
            </n-popconfirm>
            <n-button
              v-if="dmz.enabled"
              quaternary
              :loading="dmz_saving"
              @click="disable_dmz"
            >
              {{ t("upnp.dmz_disable") }}
            </n-button>
          </div>
        </n-card>
      </div>

      <div class="pg-sec pg-sec--list">
        <div class="pg-sec__head">
          {{ t("upnp.mappings_title") }}
          <span class="pg-note">{{ mappings.length }}</span>
        </div>
        <p v-if="mappings.length === 0" class="up-hint">
          {{ t("upnp.mappings_empty") }}
        </p>
        <template v-else>
          <ListTable
            class="list-grow"
            :cols="mapping_cols"
            :rows="mappings"
            density="line"
            :row-key="(m: UpnpMappingView) => m.rule_id"
          >
            <template #cell-protocol="{ row }">
              <span class="up-mono">{{ row.protocol.toUpperCase() }}</span>
            </template>
            <template #cell-port="{ row }">
              <span class="up-mono">
                {{ row.external_port }}
                <span class="up-dim">→ {{ row.internal_port }}</span>
              </span>
            </template>
            <template #cell-client="{ row }">
              <span class="up-mono">{{ row.client_ip }}</span>
            </template>
            <template #cell-lease="{ row }">{{ lease_text(row) }}</template>
            <template #cell-desc="{ row }">{{
              row.description || "—"
            }}</template>
            <template #cell-actions="{ row }">
              <button
                class="list-act is-muted"
                @click.stop="remove_mapping(row.rule_id)"
              >
                {{ t("upnp.action_delete") }}
              </button>
            </template>
          </ListTable>
        </template>
      </div>

      <div class="pg-sec pg-sec--list is-fixed">
        <div class="pg-sec__head">
          {{ t("upnp.audit_title") }}
          <span class="pg-note">{{ t("upnp.audit_hint") }}</span>
        </div>
        <p v-if="audit.length === 0" class="up-hint">
          {{ t("upnp.audit_empty") }}
        </p>
        <template v-else>
          <ListTable :cols="audit_cols" :rows="audit" density="compact">
            <template #cell-time="{ row }">
              <span class="up-mono">{{ fmt_time(row.ts) }}</span>
            </template>
            <template #cell-outcome="{ row }">
              <span
                class="list-st"
                :class="{
                  'is-warn': row.outcome === 'rejected',
                  'is-off':
                    row.outcome !== 'accepted' && row.outcome !== 'rejected',
                }"
                >{{ outcome_label(row.outcome) }}</span
              >
            </template>
            <template #cell-client="{ row }">
              <span class="up-mono">{{ row.client_ip || "—" }}</span>
            </template>
            <template #cell-port="{ row }">
              <span class="up-mono">{{ row.external_port ?? "—" }}</span>
            </template>
            <template #cell-detail="{ row }">{{ row.detail }}</template>
          </ListTable>
        </template>
      </div>
    </n-spin>
  </div>
</template>

<style scoped>
.up-page {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.up-alert {
  margin: 0;
}

.up-summary {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 24px;
  padding: 16px;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 10px;
}

.up-stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.up-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.up-stat strong {
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
}

.up-grid {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  align-items: start;
  gap: 20px;
  margin-bottom: 20px;
}

.up-card-gateway {
  grid-column: span 7;
}

.up-card-dmz {
  grid-column: span 5;
}

.up-card {
  height: auto;
  border: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
  border-radius: 14px;
  margin-bottom: 20px;
}

.up-grid .up-card {
  margin-bottom: 0;
}

.up-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 12px;
}

.up-card-title {
  font-size: 15px;
  font-weight: 600;
}

.up-hint {
  margin: 0 0 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.up-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.up-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
}

.up-field-body {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.up-field-stack {
  flex-direction: column;
  align-items: stretch;
  gap: 4px;
}

.up-field-stack .up-hint {
  margin: 0;
}

.up-value {
  font-size: 13px;
  line-height: 20px;
  word-break: break-all;
}

.up-warn {
  color: var(--hig-danger, #d03050);
}

.up-mono {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
  font-size: 12px;
}

.up-dim {
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
}

.up-dmz-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 16px;
}

.up-confirm {
  max-width: 320px;
  font-size: 13px;
  line-height: 20px;
}

.up-table {
  width: 100%;
  border-collapse: collapse;
}

.up-table th {
  height: 36px;
  padding: 0 12px;
  text-align: left;
  font-size: 12px;
  line-height: 18px;
  font-weight: 600;
  color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.16));
}

.up-table td {
  height: 40px;
  padding: 0 12px;
  font-size: 13px;
  line-height: 20px;
  border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
}

.up-table th:first-child,
.up-table td:first-child {
  padding-left: 0;
}

.up-table th:last-child,
.up-table td:last-child {
  padding-right: 0;
}

.up-col-proto {
  width: 84px;
}

.up-col-port {
  width: 140px;
}

.up-col-lease {
  width: 120px;
}

.up-col-actions {
  width: 88px;
}

.up-col-time {
  width: 110px;
}

.up-col-outcome {
  width: 96px;
}

.up-col-client {
  width: 140px;
}

.up-cell-desc {
  word-break: break-word;
}

.up-list {
  display: none;
}

@media (max-width: 1000px) {
  .up-card-gateway,
  .up-card-dmz {
    grid-column: span 12;
  }
}

@media (max-width: 900px) {
  .up-grid {
    gap: 16px;
  }

  .up-table {
    display: none;
  }

  .up-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .up-list-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--n-border-color, rgba(128, 128, 128, 0.08));
  }

  .up-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .up-list-detail {
    font-size: 13px;
    line-height: 20px;
  }

  .up-list-meta {
    font-size: 12px;
    line-height: 18px;
    color: var(--n-text-color-3, rgba(128, 128, 128, 0.9));
  }
}

@media (max-width: 640px) {
  .up-field {
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
  }

  .up-summary {
    gap: 16px;
  }
}
</style>
