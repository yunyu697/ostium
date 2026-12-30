<script lang="ts" setup>
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  NAlert,
  NButton,
  NInput,
  NModal,
  NSelect,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";

import {
  apply_wifi_guest_ap,
  delete_wifi_guest_ap,
  get_wifi_guest_ap,
  preview_wifi_guest_ap,
  type WifiGuestApInput,
  type WifiGuestApPreview,
  type WifiGuestApSnapshot,
} from "@/api/systemWifiGuestAp";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import PageFresh from "@/components/layout/PageFresh.vue";

const { t } = useI18n();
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
const loaded = ref(false);
const loadError = ref("");
const cfgError = ref("");
const busy = ref<"apply" | "delete" | "preview" | null>(null);
const preview = ref<WifiGuestApPreview | null>(null);
const previewOpen = ref(false);

const form = reactive({
  iface: "",
  ssid: "",
  passphrase: "",
  band: "2g" as "2g" | "5g",
  channel: "auto" as number | "auto",
  isolation: true,
  server_ip: "192.168.70.1",
  prefix_len: 24 as number | null,
  range_start: "",
  range_end: "",
  lease_time: 7200 as number | null,
});

/** 回填时的基线：页头「已改动 n 项」与放弃改动都以它为准。 */
const formBase = ref<Record<string, string>>({});
let baseCreated = -1;
let timer: number | null = null;

const dash = "—";

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function num_of(value: string): number | null {
  const raw = value.trim();
  if (!raw) return null;
  const n = Number(raw);
  return Number.isFinite(n) ? n : null;
}

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: item.phy ? `${item.name} · ${item.phy.phy}` : item.name,
    value: item.name,
  })),
);

const channels = computed<number[]>(() => {
  const iface = snapshot.value.ifaces.find((item) => item.name === form.iface);
  const phy = iface?.phy;
  const reported = form.band === "5g" ? phy?.channels_5g : phy?.channels_2g;
  if (reported && reported.length) return reported;
  return form.band === "5g" ? [36, 40, 44, 48] : [1, 6, 11];
});

const channelOptions = computed(() => [
  { label: t("wifi_guest_ap.channel_auto"), value: "auto" },
  ...channels.value.map((ch) => ({ label: String(ch), value: ch })),
]);

const bandOptions = computed(() => [
  { label: t("wifi_guest_ap.band_2g"), value: "2g" },
  { label: t("wifi_guest_ap.band_5g"), value: "5g" },
]);

const configured = computed(() => Boolean(snapshot.value.ap));
const running = computed(() => snapshot.value.status?.state === "running");
const stateText = computed(() => {
  const state = snapshot.value.status?.state;
  if (state === "running") return t("wifi_guest_ap.state_running");
  if (state === "starting") return t("wifi_guest_ap.state_starting");
  if (snapshot.value.ap) return t("wifi_guest_ap.state_stopped");
  return t("wifi_guest_ap.state_none");
});
const liveSsid = computed(
  () => snapshot.value.status?.ssid || snapshot.value.ap?.ssid || dash,
);
const liveChannel = computed(() => {
  const ch = snapshot.value.status?.channel || snapshot.value.ap?.channel;
  return ch ? String(ch) : dash;
});
const lede_text = computed(() => {
  if (!configured.value) return t("wifi_guest_ap.lede_now_none");
  return t("wifi_guest_ap.lede_now", {
    state: stateText.value,
    ssid: liveSsid.value,
    n: snapshot.value.status?.stations ?? 0,
  });
});

const anchor_effective = computed(() => {
  if (!loaded.value) return t("wifi_guest_ap.anchor_effective_loading");
  if (loadError.value) return t("wifi_guest_ap.anchor_effective_unknown");
  if (!configured.value) return t("wifi_guest_ap.anchor_effective_none");
  const stations = snapshot.value.status?.stations;
  return t("wifi_guest_ap.anchor_effective", {
    state: stateText.value,
    ssid: liveSsid.value,
    n: stations === null || stations === undefined ? "—" : String(stations),
  });
});
const anchor_steps = computed(() => [
  { label: t("wifi_guest_ap.anchor_step_radio") },
  { label: t("wifi_guest_ap.anchor_step_ap"), active: true },
  { label: t("wifi_guest_ap.anchor_step_lan") },
]);

const now_items = computed(() => [
  { k: t("wifi_guest_ap.stat_service"), v: stateText.value },
  {
    k: t("wifi_guest_ap.stat_ssid"),
    v: configured.value ? liveSsid.value : dash,
  },
  {
    k: t("wifi_guest_ap.stat_channel"),
    v: configured.value ? liveChannel.value : dash,
  },
  {
    k: t("wifi_guest_ap.stat_stations"),
    v: String(snapshot.value.status?.stations ?? 0),
  },
]);

const client_cols = computed<ListColumn[]>(() => [
  { key: "mac", label: t("wifi_guest_ap.col_mac"), w: "minmax(0,0.9fr)" },
  {
    key: "signal",
    label: t("wifi_guest_ap.col_signal"),
    w: "minmax(0,0.8fr)",
    align: "right",
  },
  {
    key: "rx",
    label: t("wifi_guest_ap.col_rx"),
    w: "minmax(0,1fr)",
    align: "right",
  },
  {
    key: "tx",
    label: t("wifi_guest_ap.col_tx"),
    w: "minmax(0,0.9fr)",
    align: "right",
  },
]);

const client_rows = computed(() =>
  (snapshot.value.status?.clients ?? []).map((c) => ({
    key: c.mac,
    mac: c.mac,
    signal: c.signal_dbm == null ? dash : `${c.signal_dbm} dBm`,
    rx: format_bytes(c.rx_bytes),
    tx: format_bytes(c.tx_bytes),
  })),
);

function format_bytes(value: number | null | undefined): string {
  if (value === null || value === undefined) return dash;
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function form_values(): Record<string, string> {
  return {
    iface: form.iface,
    ssid: form.ssid.trim(),
    band: form.band,
    channel: form.channel === "auto" ? "auto" : String(form.channel),
    isolation: String(form.isolation),
    server_ip: form.server_ip.trim(),
    prefix_len: form.prefix_len == null ? "" : String(form.prefix_len),
    range_start: form.range_start.trim(),
    range_end: form.range_end.trim(),
    lease_time: form.lease_time == null ? "" : String(form.lease_time),
  };
}

const changed_count = computed(() => {
  const cur = form_values();
  const base = formBase.value;
  let n = 0;
  for (const key of Object.keys(cur)) {
    if (cur[key] !== (base[key] ?? "")) n += 1;
  }
  // 口令服务端只回 ****：留空表示沿用原口令，填了才算一项改动。
  if (form.passphrase.trim()) n += 1;
  return n;
});

function apply_defaults() {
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
  formBase.value = form_values();
  cfgError.value = "";
}

async function load(keepForm = false) {
  loading.value = true;
  loadError.value = "";
  try {
    snapshot.value = await get_wifi_guest_ap();
    const created = snapshot.value.ap?.created_at ?? 0;
    // 静默刷新只换现场读数；对象被重建（created_at 变了）时才重填字段行，
    // 否则 30 秒一轮会把正在改的字段冲回原值。
    if (!keepForm || created !== baseCreated) {
      apply_defaults();
      baseCreated = created;
    }
  } catch (err: any) {
    loadError.value = error_text(err) || t("wifi_guest_ap.load_failed");
  } finally {
    loading.value = false;
    loaded.value = true;
  }
}

function is_ipv4(value: string): boolean {
  if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(value)) return false;
  return value
    .split(".")
    .every((part) => Number(part) >= 0 && Number(part) <= 255);
}

function validate(): string {
  if (!form.iface) return t("wifi_guest_ap.no_iface");
  const ssid = form.ssid.trim();
  if (!ssid)
    return `${t("wifi_guest_ap.ssid")}：${t("wifi_guest_ap.required")}`;
  if (new TextEncoder().encode(ssid).length > 32) {
    return t("wifi_guest_ap.ssid_too_long");
  }
  // 首配必须给口令；重配留空表示沿用原口令。
  if (!configured.value || form.passphrase.trim()) {
    const pass = form.passphrase.trim();
    if (pass.length < 8 || pass.length > 63) {
      return t("wifi_guest_ap.pass_hint");
    }
  }
  if (!is_ipv4(form.server_ip.trim())) return t("wifi_guest_ap.invalid_ip");
  if (form.prefix_len == null || form.prefix_len < 1 || form.prefix_len > 30) {
    return t("wifi_guest_ap.invalid_prefix");
  }
  const start = form.range_start.trim();
  const end = form.range_end.trim();
  if (start && !is_ipv4(start)) return t("wifi_guest_ap.invalid_pool");
  if (end && !is_ipv4(end)) return t("wifi_guest_ap.invalid_pool");
  if (start && end && ip_to_int(start) > ip_to_int(end)) {
    return t("wifi_guest_ap.pool_reversed");
  }
  if (form.lease_time != null && form.lease_time <= 0) {
    return t("wifi_guest_ap.invalid_lease");
  }
  return "";
}

function ip_to_int(value: string): number {
  return value.split(".").reduce((acc, part) => acc * 256 + Number(part), 0);
}

function payload(): WifiGuestApInput {
  return {
    iface: form.iface,
    ssid: form.ssid.trim(),
    passphrase: form.passphrase.trim(),
    band: form.band,
    channel: form.channel === "auto" ? null : Number(form.channel),
    isolation: form.isolation,
    server_ip: form.server_ip.trim(),
    prefix_len: Number(form.prefix_len ?? 0),
    range_start: form.range_start.trim() || null,
    range_end: form.range_end.trim() || null,
    lease_time: form.lease_time || null,
  };
}

function discard() {
  apply_defaults();
}

async function apply() {
  const err = validate();
  if (err) {
    cfgError.value = err;
    return;
  }
  busy.value = "apply";
  cfgError.value = "";
  try {
    const status = await apply_wifi_guest_ap(payload());
    await load();
    message.success(
      status.state === "running"
        ? t("wifi_guest_ap.applied_ok")
        : t("wifi_guest_ap.applied_starting"),
    );
  } catch (e: any) {
    cfgError.value = error_text(e) || t("wifi_guest_ap.apply_failed");
  } finally {
    busy.value = null;
  }
}

async function open_preview() {
  const err = validate();
  if (err) {
    cfgError.value = err;
    return;
  }
  busy.value = "preview";
  cfgError.value = "";
  preview.value = null;
  try {
    preview.value = await preview_wifi_guest_ap(payload());
    previewOpen.value = true;
  } catch (e: any) {
    cfgError.value = error_text(e) || t("wifi_guest_ap.preview_failed");
  } finally {
    busy.value = null;
  }
}

function confirm_delete() {
  dialog.warning({
    title: t("wifi_guest_ap.delete_title"),
    content: t("wifi_guest_ap.delete_confirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    // 拆除是不可逆动作：确认键用 error 色，与「取消」在视觉上先分开。
    positiveButtonProps: { type: "error" },
    onPositiveClick: () => remove(),
  });
}

async function remove() {
  busy.value = "delete";
  try {
    await delete_wifi_guest_ap();
    await load();
    message.success(t("wifi_guest_ap.deleted_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wifi_guest_ap.delete_failed"));
  } finally {
    busy.value = null;
  }
}

onMounted(async () => {
  await load();
  // 在线访客与状态是现场读数：30 秒一轮静默刷新，不重填字段行。
  timer = window.setInterval(() => void load(true), 30_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
});
</script>

<template>
  <div class="pg-page wgap-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wifi_guest_ap.title") }}</h1>
        <div class="pg-lede">{{ lede_text }}</div>
      </div>
      <div class="wgap-head">
        <PageFresh @refresh="load()" />
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">
            {{
              changed_count
                ? t("wifi_guest_ap.dirty_n", { n: changed_count })
                : t("wifi_guest_ap.saved_none")
            }}
          </span>
          <NButton
            size="small"
            quaternary
            :disabled="changed_count === 0 || Boolean(busy)"
            @click="discard"
          >
            {{ t("wifi_guest_ap.discard") }}
          </NButton>
          <NButton
            size="small"
            type="primary"
            :disabled="changed_count === 0"
            :loading="busy === 'apply'"
            @click="apply"
          >
            {{ t("wifi_guest_ap.apply") }}
          </NButton>
        </div>
      </div>
    </div>

    <ConceptAnchor
      :what="t('wifi_guest_ap.anchor_what')"
      :layer="t('wifi_guest_ap.anchor_layer')"
      :impact="t('wifi_guest_ap.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <NAlert v-if="loadError" type="error" :bordered="false" class="wgap-alert">
      <div class="wgap-alert__row">
        <span>{{ loadError }}</span>
        <button class="list-act" @click="load()">
          {{ t("wifi_guest_ap.retry") }}
        </button>
      </div>
    </NAlert>
    <NAlert
      v-else-if="!snapshot.hostapd_available"
      type="warning"
      :bordered="false"
      class="wgap-alert"
    >
      {{ t("wifi_guest_ap.warn_hostapd") }}
    </NAlert>
    <NAlert
      v-else-if="form.isolation && !snapshot.firewall_available"
      type="warning"
      :bordered="false"
      class="wgap-alert"
    >
      {{ t("wifi_guest_ap.warn_nft") }}
    </NAlert>
    <NAlert
      v-else-if="!configured"
      type="info"
      :bordered="false"
      class="wgap-alert"
    >
      {{ t("wifi_guest_ap.info_unconfigured") }}
    </NAlert>

    <!-- A 现场读数：键 + 值一行 -->
    <div class="pg-stats">
      <div v-for="item in now_items" :key="item.k" class="pg-stat">
        <div class="tp">
          <span class="k">{{ item.k }}</span>
        </div>
        <span class="v">{{ item.v }}</span>
      </div>
    </div>

    <!-- A2 在线访客：hostapd 的关联表，本页唯一的对象表 -->
    <section v-if="configured" class="pg-sec pg-sec--panel wgap-clients">
      <div class="pg-sec__head">
        {{ t("wifi_guest_ap.section_clients") }}
        <span class="pg-note">{{ t("wifi_guest_ap.note_clients") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ client_rows.length }}</span>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="client_cols"
          :rows="client_rows"
          density="line"
          :row-key="(row: any) => String(row.key)"
          :empty-title="t('wifi_guest_ap.clients_none_title')"
          :empty-hint="t('wifi_guest_ap.clients_none_hint')"
          :empty-label="t('common.refresh')"
          empty-clickable
          @empty-action="load"
        >
          <template #cell-mac="{ row }">
            <span class="wgap-mono">{{ row.mac }}</span>
          </template>
          <!-- ListTable 只是薄壳：单元格全交给 slot，没给的列会是空槽。 -->
          <template #cell-signal="{ row }">{{ row.signal }}</template>
          <template #cell-rx="{ row }">{{ row.rx }}</template>
          <template #cell-tx="{ row }">{{ row.tx }}</template>
        </ListTable>
      </div>
    </section>

    <!-- B 配置：字段行 + 页头保存线；预演是段头入口类动作 -->
    <section class="pg-sec pg-sec--panel wgap-cfg">
      <div class="pg-sec__head">
        {{ t("wifi_guest_ap.section_config") }}
        <span class="pg-note">
          {{
            configured
              ? t("wifi_guest_ap.note_config")
              : t("wifi_guest_ap.note_config_new")
          }}
        </span>
        <div class="pg-sec__act">
          <button
            class="list-act"
            :disabled="Boolean(busy)"
            @click="open_preview"
          >
            {{ t("wifi_guest_ap.preview_action") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div v-if="cfgError" class="wgap-err">{{ cfgError }}</div>

        <div class="form-group">{{ t("wifi_guest_ap.group_wireless") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.iface") }}</span>
            <div class="form-ctl">
              <NSelect
                v-model:value="form.iface"
                :options="ifaceOptions"
                :placeholder="t('wifi_guest_ap.iface_ph')"
                :disabled="!snapshot.ifaces.length"
              />
            </div>
            <span class="form-hint">
              {{
                snapshot.ifaces.length
                  ? t("wifi_guest_ap.iface_hint")
                  : t("wifi_guest_ap.no_iface")
              }}
            </span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.ssid") }}</span>
            <div class="form-ctl">
              <NInput
                v-model:value="form.ssid"
                :placeholder="t('wifi_guest_ap.ssid_ph')"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.ssid_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.passphrase") }}</span>
            <div class="form-ctl">
              <NInput
                v-model:value="form.passphrase"
                type="password"
                show-password-on="click"
                :placeholder="
                  configured
                    ? t('wifi_guest_ap.pass_keep_ph')
                    : t('wifi_guest_ap.pass_ph')
                "
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.pass_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.band") }}</span>
            <div class="form-ctl">
              <NSelect
                v-model:value="form.band"
                :options="bandOptions"
                @update:value="form.channel = 'auto'"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.band_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.channel") }}</span>
            <div class="form-ctl">
              <NSelect v-model:value="form.channel" :options="channelOptions" />
            </div>
            <span class="form-hint">
              {{
                t("wifi_guest_ap.channel_hint", {
                  band: form.band === "5g" ? "5G" : "2.4G",
                })
              }}
            </span>
          </div>
        </div>

        <div class="form-group">{{ t("wifi_guest_ap.group_address") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.gateway") }}</span>
            <div class="form-ctl">
              <NInput
                v-model:value="form.server_ip"
                placeholder="192.168.70.1"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.gateway_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.prefix_len") }}</span>
            <div class="form-ctl">
              <NInput
                :value="form.prefix_len == null ? '' : String(form.prefix_len)"
                :placeholder="t('wifi_guest_ap.prefix_ph')"
                @update:value="(v: string) => (form.prefix_len = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.prefix_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.range_start") }}</span>
            <div class="form-ctl">
              <NInput
                v-model:value="form.range_start"
                :placeholder="t('wifi_guest_ap.pool_ph')"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.pool_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.range_end") }}</span>
            <div class="form-ctl">
              <NInput
                v-model:value="form.range_end"
                :placeholder="t('wifi_guest_ap.pool_ph')"
              />
            </div>
            <span class="form-hint">{{
              t("wifi_guest_ap.pool_end_hint")
            }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wifi_guest_ap.lease_time") }}</span>
            <div class="form-ctl">
              <NInput
                :value="form.lease_time == null ? '' : String(form.lease_time)"
                :placeholder="t('wifi_guest_ap.lease_ph')"
                @update:value="(v: string) => (form.lease_time = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("wifi_guest_ap.lease_hint") }}</span>
          </div>
        </div>

        <div class="form-group">{{ t("wifi_guest_ap.group_isolation") }}</div>
        <div class="form-grid">
          <div class="form-row is-span-2">
            <span class="form-label">{{ t("wifi_guest_ap.isolation") }}</span>
            <div class="form-ctl">
              <NSwitch v-model:value="form.isolation" />
            </div>
            <span class="form-hint">{{
              t("wifi_guest_ap.isolation_hint")
            }}</span>
          </div>
        </div>
      </div>
    </section>

    <!-- C 拆除：本条是危险区，未配置时不出现 -->
    <section v-if="configured" class="pg-sec pg-sec--panel wgap-dispose">
      <div class="pg-sec__head">
        {{ t("wifi_guest_ap.section_dispose") }}
        <span class="pg-note">{{ t("wifi_guest_ap.dispose_note") }}</span>
      </div>
      <div class="pg-sec__body">
        <div class="wgap-dispose-row">
          <span class="wgap-dispose-t">
            {{ t("wifi_guest_ap.dispose_cost") }}
          </span>
          <NButton
            size="small"
            quaternary
            type="error"
            :loading="busy === 'delete'"
            @click="confirm_delete"
          >
            {{ t("wifi_guest_ap.delete") }}
          </NButton>
        </div>
      </div>
    </section>

    <NModal
      v-model:show="previewOpen"
      preset="card"
      :title="t('wifi_guest_ap.preview_title')"
      :style="{ width: 'min(760px, calc(100vw - 32px))' }"
    >
      <NAlert
        v-for="warning in preview?.warnings || []"
        :key="warning"
        type="warning"
        :bordered="false"
        class="wgap-alert"
      >
        {{ warning }}
      </NAlert>
      <div class="wgap-preview-meta">
        <span
          >{{ t("wifi_guest_ap.preview_channel") }}
          {{ preview?.channel ?? dash }}</span
        >
        <span
          >{{ t("wifi_guest_ap.preview_pool") }} {{ preview?.range_start }} –
          {{ preview?.range_end }}</span
        >
      </div>
      <pre class="wgap-code">{{ preview?.hostapd_config }}</pre>
    </NModal>
  </div>
</template>

<style scoped>
.wgap-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}

.wgap-alert {
  margin: 0;
}

.wgap-alert__row {
  display: flex;
  align-items: center;
  gap: 12px;
}

.wgap-alert__row > span {
  flex: 1 1 auto;
  min-width: 0;
}

.wgap-err {
  display: flex;
  align-items: center;
  min-height: 32px;
  margin: 8px 0 0;
  font-size: 12.5px;
  line-height: 18px;
  color: var(--v0-danger, #b42318);
}

.wgap-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.wgap-dispose-row {
  display: flex;
  align-items: center;
  gap: 16px;
  min-height: 56px;
}

.wgap-dispose-t {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-mut, #6a7480);
}

.wgap-preview-meta {
  display: flex;
  gap: 24px;
  margin-bottom: 12px;
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
}

.wgap-code {
  margin: 0;
  padding: 12px 14px;
  max-height: 460px;
  overflow: auto;
  border-radius: 8px;
  background: var(--v0-line2, #f1f4f8);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
