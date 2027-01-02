<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  add_wireguard_peer,
  delete_wireguard_peer,
  down_wireguard,
  export_wireguard_config,
  get_wireguard,
  get_wireguard_peer_config,
  import_wireguard_config,
  install_wireguard,
  save_wireguard_config,
  set_wireguard_peer_enabled,
  up_wireguard,
  type WireGuardClientConfig,
  type WireGuardPeerView,
  type WireGuardStatus,
} from "@/api/systemWireguard";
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
  NSwitch,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { errorText, notifyError } from "@/lib/http/error";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";

type WgFilter = "all" | "online" | "disabled";

const { t } = useI18n();
const message = useMessage();
const router = useRouter();

const emptyStatus = (): WireGuardStatus => ({
  supported: true,
  installed: false,
  up: false,
  public_key: "",
  server_address: "",
  listen_port: 51820,
  iface_rx_bytes: 0,
  iface_tx_bytes: 0,
  config: {
    address: "",
    listen_port: 51820,
    endpoint: "",
    access_lan: true,
    lan_iface: "br-lan",
    wan_iface: "ens18",
    updated_at: 0,
  },
  peers: [],
  ifaces: [],
  last_error: "",
});

const snapshot = ref<WireGuardStatus>(emptyStatus());
const loading = ref(true);
const loadError = ref("");
const busy = ref("");
const filter = ref<WgFilter>("all");
const lastRefreshAt = ref("");

const showServer = ref(false);
const showAddPeer = ref(false);
const showPeerDetail = ref(false);
const showImport = ref(false);
const selectedPeer = ref<WireGuardPeerView | null>(null);

const clientConfig = ref<WireGuardClientConfig | null>(null);
const showClient = ref(false);
const peerName = ref("");
const importText = ref("");

const configForm = reactive({
  address: "10.66.0.1/24",
  listen_port: 51820 as number | null,
  endpoint: "",
  access_lan: true,
  lan_iface: "br-lan",
  wan_iface: "ens18",
});

let pollTimer: ReturnType<typeof setInterval> | null = null;

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: `${item.name} · ${item.ipv4}`,
    value: item.name,
  })),
);

const lanOptions = computed(() =>
  ifaceOptions.value.filter((item) => item.value !== configForm.wan_iface),
);

const wanOptions = computed(() =>
  ifaceOptions.value.filter((item) => item.value !== configForm.lan_iface),
);

const statusText = computed(() => {
  if (!snapshot.value.supported) return t("wireguard.unsupported");
  if (!snapshot.value.installed) return t("wireguard.not_installed");
  return snapshot.value.up ? t("wireguard.running") : t("wireguard.stopped");
});

const onlineCount = computed(
  () =>
    snapshot.value.peers.filter((peer) => peer.enabled && peer.online).length,
);
const disabledCount = computed(
  () => snapshot.value.peers.filter((peer) => !peer.enabled).length,
);

const filterTabs = computed(() => [
  {
    key: "all" as WgFilter,
    label: t("wireguard.filter_all"),
    n: snapshot.value.peers.length,
  },
  {
    key: "online" as WgFilter,
    label: t("wireguard.filter_online"),
    n: onlineCount.value,
  },
  {
    key: "disabled" as WgFilter,
    label: t("wireguard.filter_disabled"),
    n: disabledCount.value,
  },
]);

const filteredPeers = computed(() => {
  if (filter.value === "online") {
    return snapshot.value.peers.filter((peer) => peer.enabled && peer.online);
  }
  if (filter.value === "disabled") {
    return snapshot.value.peers.filter((peer) => !peer.enabled);
  }
  return snapshot.value.peers;
});

const displayedRows = computed(
  () => (snapshot.value.installed ? 1 : 0) + filteredPeers.value.length,
);
const totalRows = computed(
  () => (snapshot.value.installed ? 1 : 0) + snapshot.value.peers.length,
);
const portText = computed(() => snapshot.value.listen_port || 51820);

const ifaceAllowed = computed(() => networkCidr(configForm.address));

function networkCidr(address: string): string {
  const [ipRaw, prefixRaw] = address.trim().split("/");
  const prefix = Number(prefixRaw);
  const parts = ipRaw?.split(".").map(Number) ?? [];
  if (
    parts.length !== 4 ||
    parts.some((part) => !Number.isInteger(part) || part < 0 || part > 255) ||
    !Number.isInteger(prefix) ||
    prefix < 0 ||
    prefix > 32
  ) {
    return "—";
  }
  const value =
    ((parts[0] << 24) | (parts[1] << 16) | (parts[2] << 8) | parts[3]) >>> 0;
  const mask = prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
  const net = value & mask;
  return `${(net >>> 24) & 255}.${(net >>> 16) & 255}.${
    (net >>> 8) & 255
  }.${net & 255}/${prefix}`;
}

const canSaveServer = computed(
  () =>
    snapshot.value.supported &&
    snapshot.value.installed &&
    configForm.address.trim().length > 0 &&
    Number(configForm.listen_port) >= 1024 &&
    Number(configForm.listen_port) <= 65535,
);

const canAddPeer = computed(
  () => snapshot.value.installed && peerName.value.trim().length > 0,
);

const canImport = computed(
  () => snapshot.value.installed && importText.value.trim().length > 0,
);

const anchor_effective = computed(() => {
  if (!snapshot.value.supported) {
    return t("wireguard.anchor_effective_unsupported");
  }
  if (loading.value && !snapshot.value.installed) {
    return t("wireguard.anchor_effective_loading");
  }
  if (loadError.value && !snapshot.value.installed) {
    return t("wireguard.anchor_effective_unknown");
  }
  if (!snapshot.value.installed) {
    return t("wireguard.anchor_effective_not_installed");
  }
  const key = snapshot.value.up
    ? "wireguard.anchor_effective_running"
    : "wireguard.anchor_effective_stopped";
  return t(key, {
    peers: snapshot.value.peers.length,
    port: snapshot.value.listen_port,
  });
});

const anchor_steps = computed(() => [
  { label: t("wireguard.anchor_step_tunnel"), active: true },
  { label: t("wireguard.anchor_step_peer") },
  { label: t("wireguard.anchor_step_lan") },
  { label: t("wireguard.anchor_step_egress") },
]);

function syncTopbar() {
  set_page_object(t("wireguard.crumb_parent"), "WireGuard");
  set_page_topbar({
    meta: [t("wireguard.topbar_note")],
    actions: [
      {
        key: "manage_apps",
        label: t("wireguard.manage_apps"),
        onClick: () => void router.push("/apps/manage"),
      },
    ],
  });
}

function stampNow() {
  const d = new Date();
  lastRefreshAt.value = `${String(d.getHours()).padStart(2, "0")}:${String(
    d.getMinutes(),
  ).padStart(2, "0")}`;
}

function applySnapshot(next: WireGuardStatus) {
  snapshot.value = {
    ...next,
    iface_rx_bytes: next.iface_rx_bytes ?? 0,
    iface_tx_bytes: next.iface_tx_bytes ?? 0,
    peers: (next.peers ?? []).map((peer) => ({
      ...peer,
      enabled: peer.enabled !== false,
    })),
  };
  configForm.address = next.config.address || "10.66.0.1/24";
  configForm.listen_port = next.config.listen_port || 51820;
  configForm.endpoint = next.config.endpoint || "";
  configForm.access_lan = next.config.access_lan;
  configForm.lan_iface = next.config.lan_iface || "br-lan";
  configForm.wan_iface = next.config.wan_iface || "ens18";
  if (selectedPeer.value) {
    selectedPeer.value =
      snapshot.value.peers.find((peer) => peer.id === selectedPeer.value?.id) ??
      null;
  }
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_wireguard());
    stampNow();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    syncTopbar();
    if (!silent) loading.value = false;
  }
}

async function run(name: string, action: () => Promise<WireGuardStatus>) {
  if (busy.value) return false;
  busy.value = name;
  try {
    applySnapshot(await action());
    stampNow();
    return true;
  } catch (error) {
    notifyError(message, error);
    return false;
  } finally {
    busy.value = "";
  }
}

onMounted(() => {
  syncTopbar();
  void load(false);
  pollTimer = window.setInterval(() => {
    void load(true);
  }, 15000);
});

onBeforeUnmount(() => {
  if (pollTimer !== null) window.clearInterval(pollTimer);
  clear_page_object();
  clear_page_topbar();
});

function openServer() {
  if (!snapshot.value.installed) return;
  showServer.value = true;
}

async function install() {
  const ok = await run("install", install_wireguard);
  if (ok && snapshot.value.installed) {
    message.success(t("wireguard.install_ok"));
  }
}

async function saveServer() {
  if (!canSaveServer.value) {
    message.warning(t("wireguard.config_incomplete"));
    return;
  }
  busy.value = "save";
  try {
    applySnapshot(
      await save_wireguard_config({
        address: configForm.address.trim(),
        listen_port: Number(configForm.listen_port),
        endpoint: configForm.endpoint.trim(),
        access_lan: configForm.access_lan,
        lan_iface: configForm.access_lan ? configForm.lan_iface : "",
        wan_iface: configForm.access_lan ? configForm.wan_iface : "",
      }),
    );
    stampNow();
    message.success(t("wireguard.server_saved"));
    showServer.value = false;
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function toggleInterface() {
  if (busy.value) return;
  if (snapshot.value.up) {
    const ok = await run("down", down_wireguard);
    if (ok) message.success(t("wireguard.stop_ok"));
  } else {
    const ok = await run("up", up_wireguard);
    if (ok) message.success(t("wireguard.start_ok"));
  }
}

function openAddPeer() {
  if (!snapshot.value.installed) {
    message.warning(t("wireguard.install_hint"));
    return;
  }
  if (!snapshot.value.config.endpoint.trim()) {
    message.warning(t("wireguard.need_endpoint"));
    showServer.value = true;
    return;
  }
  peerName.value = "";
  showAddPeer.value = true;
}

async function createPeer() {
  if (!canAddPeer.value) {
    message.warning(t("wireguard.peer_incomplete"));
    return;
  }
  if (busy.value) return;
  busy.value = "peer";
  try {
    const beforeIds = new Set(snapshot.value.peers.map((peer) => peer.id));
    const next = await add_wireguard_peer(peerName.value.trim());
    applySnapshot(next);
    stampNow();
    message.success(t("wireguard.peer_added"));
    showAddPeer.value = false;
    const created = next.peers.find((peer) => !beforeIds.has(peer.id));
    if (created) {
      clientConfig.value = await get_wireguard_peer_config(created.id);
      const inView = snapshot.value.peers.find(
        (peer) => peer.id === created.id,
      );
      if (inView) inView.exportable = false;
      showClient.value = true;
    }
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

function openPeerDetail(peer: WireGuardPeerView) {
  selectedPeer.value = peer;
  showPeerDetail.value = true;
}

function closePeerDetail() {
  showPeerDetail.value = false;
  selectedPeer.value = null;
}

function onPeerDrawerShow(value: boolean) {
  showPeerDetail.value = value;
  if (!value) selectedPeer.value = null;
}

async function enablePeer(peer: WireGuardPeerView) {
  if (busy.value) return;
  busy.value = `enable-${peer.id}`;
  try {
    applySnapshot(await set_wireguard_peer_enabled(peer.id, true));
    stampNow();
    message.success(t("wireguard.enable_ok"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function exportSelectedPeer() {
  const peer = selectedPeer.value;
  if (!peer) return;
  if (!peer.exportable) {
    message.warning(t("wireguard.peer_not_exportable"));
    return;
  }
  try {
    clientConfig.value = await get_wireguard_peer_config(peer.id);
    peer.exportable = false;
    showPeerDetail.value = false;
    showClient.value = true;
  } catch (error) {
    notifyError(message, error);
  }
}

async function copyClientConfig() {
  if (!clientConfig.value) return;
  try {
    await navigator.clipboard.writeText(clientConfig.value.content);
    message.success(t("wireguard.copied"));
  } catch {
    message.warning(t("wireguard.copy_failed"));
  }
}

async function removeSelectedPeer() {
  const peer = selectedPeer.value;
  if (!peer) return;
  const ok = await run("delete", () => delete_wireguard_peer(peer.id));
  if (ok) {
    message.success(t("wireguard.peer_deleted"));
    closePeerDetail();
  }
}

function openImport() {
  if (!snapshot.value.installed) {
    message.warning(t("wireguard.install_hint"));
    return;
  }
  importText.value = "";
  showImport.value = true;
}

async function importConfig() {
  if (!canImport.value) {
    message.warning(t("wireguard.import_empty"));
    return;
  }
  const ok = await run("import", () =>
    import_wireguard_config(importText.value),
  );
  if (ok) {
    message.success(t("wireguard.import_done"));
    showImport.value = false;
  }
}

async function copyServerConfig() {
  if (!snapshot.value.installed) {
    message.warning(t("wireguard.install_hint"));
    return;
  }
  try {
    const config = await export_wireguard_config();
    await navigator.clipboard.writeText(config.content);
    message.success(t("wireguard.export_copied"));
  } catch (error) {
    notifyError(message, error);
  }
}

function shortKey(key: string): string {
  if (!key) return "—";
  if (key.length <= 10) return key;
  return `${key.slice(0, 4)}…${key.slice(-4)}`;
}

function formatHandshake(seconds: number): string {
  if (!seconds) return "—";
  const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - seconds);
  if (elapsed < 60) return t("wireguard.seconds_ago", { n: elapsed });
  if (elapsed < 3600) {
    return t("wireguard.minutes_ago", { n: Math.floor(elapsed / 60) });
  }
  return t("wireguard.hours_ago", { n: Math.floor(elapsed / 3600) });
}

function formatBytes(bytes: number): string {
  if (!bytes) return "0B";
  if (bytes >= 1_000_000_000) {
    return `${(bytes / 1_000_000_000).toFixed(1)}G`;
  }
  if (bytes >= 1_000_000) {
    const mb = bytes / 1_000_000;
    return mb >= 10 ? `${Math.round(mb)}M` : `${mb.toFixed(1)}M`;
  }
  if (bytes >= 1_000) return `${(bytes / 1_000).toFixed(1)}K`;
  return `${bytes}B`;
}

function trafficText(rx: number, tx: number): string {
  return `↓ ${formatBytes(rx)} / ↑ ${formatBytes(tx)}`;
}

function peerStatusText(peer: WireGuardPeerView): string {
  if (!peer.enabled) return t("wireguard.detail_disabled");
  if (peer.online) return t("wireguard.detail_online");
  return t("wireguard.detail_offline");
}
</script>

<template>
  <div class="pg-page wg-page">
    <div class="pg-head wg-pg-head">
      <div>
        <h2 class="pg-title">{{ t("wireguard.title") }}</h2>
        <div class="pg-lede">{{ t("wireguard.lede") }}</div>
      </div>
      <PageFresh @refresh="load(false)" />
    </div>

    <n-alert v-if="loadError" type="error" class="wg-alert">
      <span>{{ t("wireguard.load_error", { err: loadError }) }}</span>
      <button type="button" class="wg-act" @click="load(false)">
        {{ t("common.retry") }}
      </button>
    </n-alert>
    <n-alert v-if="!snapshot.supported" type="warning" class="wg-alert">
      {{ t("wireguard.unsupported") }}
    </n-alert>

    <div class="wg-panel">
      <div class="wg-panel__bar">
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
        <span class="wg-panel__sp"></span>
        <span class="wg-panel__meta">
          {{
            t("wireguard.show_count", {
              shown: displayedRows,
              total: totalRows,
            })
          }}
          · {{ t("wireguard.meta_port", { port: portText }) }}
        </span>
      </div>

      <div class="wg-thead">
        <span class="wg-c-peer">{{ t("wireguard.col_peer") }}</span>
        <span class="wg-c-key">{{ t("wireguard.col_public_key") }}</span>
        <span class="wg-c-allowed">{{ t("wireguard.col_allowed") }}</span>
        <span class="wg-c-hs">{{ t("wireguard.col_handshake") }}</span>
        <span class="wg-c-traffic">{{ t("wireguard.col_traffic") }}</span>
        <span class="wg-c-act">{{ t("wireguard.col_actions") }}</span>
      </div>

      <div v-if="loading" class="wg-empty-state">
        <n-spin size="small" :description="t('common.loading')" />
      </div>
      <template v-else>
        <div
          v-if="snapshot.installed"
          class="wg-row wg-row--iface"
          @click="openServer"
        >
          <span class="wg-c-peer" :data-label="t('wireguard.col_peer')">{{
            t("wireguard.iface_row")
          }}</span>
          <span class="wg-c-key" :data-label="t('wireguard.col_public_key')">{{
            shortKey(snapshot.public_key)
          }}</span>
          <span class="wg-c-allowed" :data-label="t('wireguard.col_allowed')">{{
            ifaceAllowed
          }}</span>
          <span class="wg-c-hs" :data-label="t('wireguard.col_handshake')"
            >—</span
          >
          <span class="wg-c-traffic" :data-label="t('wireguard.col_traffic')">{{
            trafficText(snapshot.iface_rx_bytes, snapshot.iface_tx_bytes)
          }}</span>
          <span class="wg-c-act" :data-label="t('wireguard.col_actions')">
            <button type="button" class="wg-act" @click.stop="openServer">
              {{ t("wireguard.edit") }}
            </button>
          </span>
        </div>

        <div
          v-for="peer in filteredPeers"
          :key="peer.id"
          class="wg-row"
          @click="openPeerDetail(peer)"
        >
          <span class="wg-c-peer" :data-label="t('wireguard.col_peer')">{{
            peer.name
          }}</span>
          <span class="wg-c-key" :data-label="t('wireguard.col_public_key')">{{
            shortKey(peer.public_key)
          }}</span>
          <span class="wg-c-allowed" :data-label="t('wireguard.col_allowed')"
            >{{ peer.tunnel_ip }}/32</span
          >
          <span class="wg-c-hs" :data-label="t('wireguard.col_handshake')">{{
            peer.enabled ? formatHandshake(peer.handshake_secs) : "—"
          }}</span>
          <span class="wg-c-traffic" :data-label="t('wireguard.col_traffic')">
            <template v-if="!peer.enabled">
              <i class="wg-dash"></i>{{ t("wireguard.disabled_label") }}
            </template>
            <template v-else>{{
              trafficText(peer.rx_bytes, peer.tx_bytes)
            }}</template>
          </span>
          <span class="wg-c-act" :data-label="t('wireguard.col_actions')">
            <button
              v-if="!peer.enabled"
              type="button"
              class="wg-act"
              :disabled="busy === `enable-${peer.id}`"
              @click.stop="enablePeer(peer)"
            >
              {{ t("wireguard.enable") }}
            </button>
            <button
              v-else
              type="button"
              class="wg-act"
              @click.stop="openPeerDetail(peer)"
            >
              {{ t("wireguard.view") }}
            </button>
          </span>
        </div>

        <div
          v-if="!snapshot.installed || filteredPeers.length === 0"
          class="wg-empty-state"
        >
          <template v-if="!snapshot.installed">
            <p>{{ t("wireguard.install_hint") }}</p>
            <button type="button" class="wg-act" @click="install">
              {{ t("wireguard.install") }}
            </button>
          </template>
          <template v-else-if="snapshot.peers.length === 0">
            <p>{{ t("wireguard.empty") }}</p>
            <button type="button" class="wg-act" @click="openAddPeer">
              {{ t("wireguard.add_peer") }}
            </button>
          </template>
          <template v-else>
            <p>{{ t("wireguard.empty_filter") }}</p>
          </template>
        </div>
      </template>

      <div class="wg-panel__foot">
        <span>{{
          t("wireguard.show_count", { shown: displayedRows, total: totalRows })
        }}</span>
        <span>{{
          t("wireguard.recent_update", { time: lastRefreshAt || "—" })
        }}</span>
        <span class="wg-panel__sp"></span>
        <button
          v-if="!snapshot.installed"
          type="button"
          class="wg-act"
          @click="install"
        >
          {{ t("wireguard.install") }}
        </button>
        <template v-else>
          <button type="button" class="wg-act" @click="openImport">
            {{ t("wireguard.import_title") }}
          </button>
          <button type="button" class="wg-act" @click="copyServerConfig">
            {{ t("wireguard.copy") }}
          </button>
          <button type="button" class="wg-act" @click="openAddPeer">
            {{ t("wireguard.add_peer") }}
          </button>
        </template>
        <span>{{ t("wireguard.action_right") }}</span>
      </div>
    </div>

    <div class="wg-notes">
      <div class="wg-notes__head">
        <span class="t">{{ t("wireguard.notes_title") }}</span>
        <span class="s">{{ t("wireguard.notes_sub") }}</span>
      </div>
      <div class="wg-notes__grid">
        <div class="wg-note">
          <b>{{ t("wireguard.note_entry_t") }}</b>
          <p>{{ t("wireguard.note_entry_b") }}</p>
        </div>
        <div class="wg-note">
          <b>{{ t("wireguard.note_act_t") }}</b>
          <p>{{ t("wireguard.note_act_b") }}</p>
        </div>
        <div class="wg-note">
          <b>{{ t("wireguard.note_edge_t") }}</b>
          <p>{{ t("wireguard.note_edge_b") }}</p>
        </div>
      </div>
    </div>

    <n-drawer
      v-model:show="showServer"
      placement="right"
      width="min(440px, 100vw)"
    >
      <n-drawer-content :title="t('wireguard.edit_server_title')" closable>
        <div class="wg-form">
          <ConceptAnchor
            :what="t('wireguard.anchor_what')"
            :layer="t('wireguard.anchor_layer')"
            :impact="t('wireguard.anchor_impact')"
            :effective="anchor_effective"
            :steps="anchor_steps"
          />
          <div class="wg-form-note wg-status-line">
            <i class="wg-dot" :class="{ 'is-ok': snapshot.up }"></i>
            <span>{{ statusText }}</span>
          </div>
          <label class="wg-field">
            <span>{{ t("wireguard.field_address") }}</span>
            <n-input
              v-model:value="configForm.address"
              placeholder="10.66.0.1/24"
            />
          </label>
          <label class="wg-field">
            <span>{{ t("wireguard.field_port") }}</span>
            <n-input-number
              v-model:value="configForm.listen_port"
              :min="1024"
              :max="65535"
              :show-button="false"
            />
          </label>
          <label class="wg-field">
            <span>{{ t("wireguard.field_endpoint") }}</span>
            <n-input
              v-model:value="configForm.endpoint"
              :placeholder="t('wireguard.endpoint_ph')"
            />
          </label>
          <div class="form-switch-row">
            <div class="form-switch-text">
              <div class="form-switch-title">
                {{ t("wireguard.field_access_lan") }}
              </div>
              <div class="form-switch-hint">
                {{ t("wireguard.access_lan_hint") }}
              </div>
            </div>
            <n-switch v-model:value="configForm.access_lan" />
          </div>
          <label class="wg-field">
            <span>{{ t("wireguard.field_lan") }}</span>
            <n-select
              v-model:value="configForm.lan_iface"
              :options="lanOptions"
              :placeholder="t('wireguard.iface_ph')"
              :disabled="!configForm.access_lan"
            />
          </label>
          <label class="wg-field">
            <span>{{ t("wireguard.field_wan") }}</span>
            <n-select
              v-model:value="configForm.wan_iface"
              :options="wanOptions"
              :placeholder="t('wireguard.iface_ph')"
              :disabled="!configForm.access_lan"
            />
          </label>
          <div class="wg-form-note">{{ t("wireguard.conf_hint") }}</div>
        </div>
        <template #footer>
          <div class="wg-drawer-actions">
            <n-button
              size="small"
              :type="snapshot.up ? 'default' : 'primary'"
              :loading="busy === 'up' || busy === 'down'"
              @click="toggleInterface"
            >
              {{ snapshot.up ? t("wireguard.stop") : t("wireguard.start") }}
            </n-button>
            <span class="wg-panel__sp"></span>
            <n-button size="small" @click="showServer = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :disabled="!canSaveServer"
              :loading="busy === 'save'"
              @click="saveServer"
            >
              {{ t("common.save") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-drawer
      :show="showPeerDetail"
      placement="right"
      width="min(440px, 100vw)"
      @update:show="onPeerDrawerShow"
    >
      <n-drawer-content
        :title="selectedPeer?.name || t('wireguard.peer_detail_title')"
        closable
      >
        <div v-if="selectedPeer" class="wg-detail">
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_status") }}</span>
            <div class="wg-status-line">
              <i
                class="wg-dot"
                :class="{
                  'is-ok': selectedPeer.enabled && selectedPeer.online,
                }"
              ></i>
              <strong>{{ peerStatusText(selectedPeer) }}</strong>
            </div>
          </div>
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_key") }}</span>
            <code class="wg-code">{{ selectedPeer.public_key || "—" }}</code>
          </div>
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_tunnel") }}</span>
            <b>{{ selectedPeer.tunnel_ip }}</b>
          </div>
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_allowed") }}</span>
            <b>{{ selectedPeer.tunnel_ip }}/32</b>
          </div>
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_handshake") }}</span>
            <b>{{
              selectedPeer.enabled
                ? formatHandshake(selectedPeer.handshake_secs)
                : "—"
            }}</b>
          </div>
          <div class="wg-detail-row">
            <span>{{ t("wireguard.peer_detail_traffic") }}</span>
            <b>{{
              trafficText(selectedPeer.rx_bytes, selectedPeer.tx_bytes)
            }}</b>
          </div>
        </div>
        <template #footer>
          <div class="wg-drawer-actions">
            <n-popconfirm
              v-if="selectedPeer"
              @positive-click="removeSelectedPeer"
            >
              <template #trigger>
                <n-button size="small" type="error" ghost>
                  {{ t("common.delete") }}
                </n-button>
              </template>
              {{
                t("wireguard.delete_confirm", {
                  name: selectedPeer.name || t("wireguard.peer_detail_title"),
                })
              }}
            </n-popconfirm>
            <span class="wg-panel__sp"></span>
            <n-button size="small" @click="closePeerDetail">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :loading="busy === 'delete'"
              @click="exportSelectedPeer"
            >
              {{ t("wireguard.copy") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-drawer
      v-model:show="showAddPeer"
      placement="right"
      width="min(420px, 100vw)"
    >
      <n-drawer-content :title="t('wireguard.add_peer')" closable>
        <div class="wg-form">
          <div class="wg-form-note">{{ t("wireguard.peer_hint") }}</div>
          <label class="wg-field">
            <span>{{ t("wireguard.peer_name") }}</span>
            <n-input
              v-model:value="peerName"
              :placeholder="t('wireguard.peer_name_ph')"
              :maxlength="32"
              @keyup.enter="createPeer"
            />
          </label>
        </div>
        <template #footer>
          <div class="wg-drawer-actions">
            <span class="wg-panel__sp"></span>
            <n-button size="small" @click="showAddPeer = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :disabled="!canAddPeer"
              :loading="busy === 'peer'"
              @click="createPeer"
            >
              {{ t("wireguard.create") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-drawer
      v-model:show="showImport"
      placement="right"
      width="min(480px, 100vw)"
    >
      <n-drawer-content :title="t('wireguard.import_title')" closable>
        <div class="wg-form">
          <div class="wg-form-note">{{ t("wireguard.import_desc") }}</div>
          <n-input
            v-model:value="importText"
            type="textarea"
            :rows="16"
            :placeholder="t('wireguard.import_ph')"
          />
        </div>
        <template #footer>
          <div class="wg-drawer-actions">
            <span class="wg-panel__sp"></span>
            <n-button size="small" @click="showImport = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :disabled="!canImport"
              :loading="busy === 'import'"
              @click="importConfig"
            >
              {{ t("wireguard.import_action") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-drawer
      v-model:show="showClient"
      placement="right"
      width="min(520px, 100vw)"
    >
      <n-drawer-content
        :title="clientConfig?.filename || t('wireguard.client_config')"
        closable
      >
        <div class="wg-form">
          <div class="wg-form-note">{{ t("wireguard.client_hint") }}</div>
          <pre class="wg-client-pre">{{ clientConfig?.content }}</pre>
        </div>
        <template #footer>
          <div class="wg-drawer-actions">
            <span class="wg-panel__sp"></span>
            <n-button size="small" @click="showClient = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button size="small" type="primary" @click="copyClientConfig">
              {{ t("wireguard.copy") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>
  </div>
</template>

<style scoped>
.wg-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}
.wg-alert {
  display: flex;
  align-items: center;
  gap: 12px;
}
.wg-panel {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
}
.wg-panel__bar {
  flex: 0 0 58px;
  height: 58px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.wg-panel__sp {
  flex: 1;
}
.wg-panel__meta {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.wg-thead,
.wg-row {
  display: grid;
  grid-template-columns: 220px 220px 240px 160px 180px minmax(0, 1fr);
  align-items: center;
  padding: 0 20px;
  min-width: 0;
}
.wg-thead {
  flex: 0 0 36px;
  height: 36px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.wg-row {
  min-height: 100px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  cursor: pointer;
}
.wg-row:hover {
  background: var(--v0-hover, #f7f9fc);
}
.wg-thead > span,
.wg-row > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding-right: 12px;
}
.wg-c-key,
.wg-c-allowed,
.wg-c-traffic {
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
}
.wg-c-hs {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.wg-c-traffic {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--v0-txt, #161b23);
}
.wg-dash {
  display: inline-block;
  width: 12px;
  height: 2px;
  flex: 0 0 12px;
  background: var(--v0-faint, #98a1ad);
}
.wg-c-act {
  text-align: left;
}
.wg-act {
  border: 0;
  background: none;
  padding: 0;
  font: inherit;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  text-decoration: none;
  white-space: nowrap;
}
.wg-act:hover:not(:disabled) {
  text-decoration: underline;
}
.wg-act:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
}
.wg-panel__foot {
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
.wg-empty-state {
  padding: 32px 20px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
  display: flex;
  align-items: center;
  gap: 12px;
}
.wg-empty-state p {
  margin: 0;
}
.wg-notes {
  flex: 0 0 auto;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
  padding: 12px 20px 16px;
}
.wg-notes__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 12px;
}
.wg-notes__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}
.wg-notes__head .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.wg-notes__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.wg-note {
  min-height: 132px;
  padding: 12px 16px;
  border: 1px solid #f1e1cf;
  border-radius: 10px;
  background: #fbf3e9;
  color: #7c4a24;
  font-size: 12px;
  line-height: 1.7;
}
.wg-note b {
  display: block;
  font-size: 13px;
  font-weight: 650;
  color: #8a4b22;
  margin-bottom: 4px;
}
.wg-note p {
  margin: 0;
}
.wg-form-note {
  margin-bottom: 12px;
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
  line-height: 18px;
}
.wg-status-line {
  display: flex;
  align-items: center;
  gap: 8px;
}
.wg-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 8px;
  background: var(--v0-faint, #98a1ad);
}
.wg-dot.is-ok {
  background: #16a34a;
}
.wg-field {
  display: grid;
  grid-template-columns: 96px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
  font-size: 13px;
  color: var(--v0-txt, #161b23);
}
.wg-field > span {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
  line-height: 18px;
}
.wg-detail-row {
  display: grid;
  grid-template-columns: 88px minmax(0, 1fr);
  gap: 12px;
  align-items: start;
  padding: 8px 0;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
}
.wg-detail-row > span {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
  line-height: 20px;
}
.wg-detail-row b {
  font-weight: 600;
  word-break: break-all;
}
.wg-code {
  display: block;
  padding: 8px 12px;
  border-radius: 8px;
  background: var(--v0-line2, #f4f6f8);
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
  line-height: 18px;
  word-break: break-all;
}
.wg-client-pre {
  margin: 0;
  padding: 12px;
  max-height: 60vh;
  overflow: auto;
  border-radius: 10px;
  background: var(--v0-line2, #f4f6f8);
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}
.wg-drawer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}
@media (min-width: 1920px) {
  .wg-page > .wg-pg-head {
    display: none !important;
  }
  .wg-page > .wg-panel {
    flex: 1 1 0 !important;
    min-height: 0 !important;
  }
  .pg-page.wg-page {
    flex: 1 1 auto;
    height: 100%;
    overflow: hidden;
  }
}
@media (max-width: 1519px) {
  .pg-page.wg-page {
    flex: 0 0 auto;
    height: auto;
  }
  .wg-panel {
    overflow-x: auto;
  }
  .wg-thead,
  .wg-row {
    min-width: 1020px;
  }
}
@media (max-width: 1100px) {
  .wg-thead {
    display: none;
  }
  .wg-panel {
    overflow: visible;
  }
  .wg-row {
    min-width: 0;
    min-height: 0;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "peer act"
      "key key"
      "allowed allowed"
      "hs hs"
      "traffic traffic";
    gap: 4px 12px;
    padding: 12px 16px;
  }
  .wg-row > span {
    overflow: visible;
    text-overflow: clip;
    white-space: normal;
    word-break: break-all;
    padding-right: 0;
  }
  .wg-row > span::before {
    content: attr(data-label) " ";
    color: var(--v0-faint, #98a1ad);
    font-family: inherit;
    font-size: 12px;
  }
  .wg-c-peer {
    grid-area: peer;
  }
  .wg-c-peer::before {
    content: none !important;
  }
  .wg-c-key {
    grid-area: key;
  }
  .wg-c-allowed {
    grid-area: allowed;
  }
  .wg-c-hs {
    grid-area: hs;
  }
  .wg-c-traffic {
    grid-area: traffic;
  }
  .wg-c-act {
    grid-area: act;
    justify-self: end;
  }
  .wg-c-act::before {
    content: none !important;
  }
  .wg-notes__grid {
    grid-template-columns: 1fr;
  }
  .wg-panel__bar {
    flex: 0 0 auto;
    height: auto;
    min-height: 58px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
  .wg-panel__meta {
    white-space: normal;
  }
  .wg-panel__foot {
    flex: 0 0 auto;
    height: auto;
    min-height: 42px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
}
</style>
