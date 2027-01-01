<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  add_wireguard_peer,
  delete_wireguard_peer,
  down_wireguard,
  get_wireguard,
  get_wireguard_peer_config,
  install_wireguard,
  save_wireguard_config,
  up_wireguard,
  type WireGuardClientConfig,
  type WireGuardPeerView,
  type WireGuardStatus,
} from "@/api/systemWireguard";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NInput,
  NInputNumber,
  NModal,
  NSelect,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import { errorText, notifyError } from "@/lib/http/error";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const emptyStatus = (): WireGuardStatus => ({
  supported: true,
  installed: false,
  up: false,
  public_key: "",
  server_address: "",
  listen_port: 51820,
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

/* T2 清单（N18b）：peer 表 5 列 —— 公钥 44 字符不进列（悬停才有全量），
 * 在线状态与名字同一行给色点，行高按单行档 56，10 个 peer 也不需要滚。 */
const peer_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("wireguard.col_name"), w: "minmax(0,1.6fr)" },
  { key: "ip", label: t("wireguard.col_ip"), w: "minmax(0,1fr)" },
  { key: "handshake", label: t("wireguard.col_handshake"), w: "132px" },
  {
    key: "traffic",
    label: t("wireguard.col_traffic"),
    w: "190px",
    align: "right",
  },
  { key: "ops", label: t("wireguard.col_actions"), w: "136px", align: "right" },
]);
const loading = ref(true);
const loadError = ref("");
const busy = ref("");
const configForm = reactive({
  address: "10.66.0.1/24",
  listen_port: 51820,
  endpoint: "",
  access_lan: true,
  lan_iface: "br-lan",
  wan_iface: "ens18",
});
const peerForm = reactive({ name: "" });
const addOpen = ref(false);
const clientConfig = ref<WireGuardClientConfig | null>(null);
const clientOpen = ref(false);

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

const canSave = computed(
  () =>
    snapshot.value.installed &&
    configForm.address.trim().length > 0 &&
    Number(configForm.listen_port) >= 1024 &&
    Number(configForm.listen_port) <= 65535,
);

const canAddPeer = computed(
  () =>
    snapshot.value.installed &&
    snapshot.value.up &&
    configForm.endpoint.trim().length > 0 &&
    peerForm.name.trim().length > 0,
);

function applySnapshot(next: WireGuardStatus) {
  snapshot.value = next;
  configForm.address = next.config.address || "10.66.0.1/24";
  configForm.listen_port = next.config.listen_port || 51820;
  configForm.endpoint = next.config.endpoint || "";
  configForm.access_lan = next.config.access_lan;
  configForm.lan_iface = next.config.lan_iface || "br-lan";
  configForm.wan_iface = next.config.wan_iface || "ens18";
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_wireguard());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(name: string, action: () => Promise<WireGuardStatus>) {
  if (busy.value) return;
  busy.value = name;
  try {
    applySnapshot(await action());
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function install() {
  await run("install", install_wireguard);
  if (snapshot.value.installed) message.success(t("wireguard.install_ok"));
}

async function saveConfig() {
  if (!canSave.value) {
    message.warning(t("wireguard.config_incomplete"));
    return;
  }
  await run("save", () =>
    save_wireguard_config({
      address: configForm.address.trim(),
      listen_port: Number(configForm.listen_port),
      endpoint: configForm.endpoint.trim(),
      access_lan: configForm.access_lan,
      lan_iface: configForm.access_lan ? configForm.lan_iface : "",
      wan_iface: configForm.access_lan ? configForm.wan_iface : "",
    }),
  );
  message.success(t("wireguard.config_saved"));
}

async function toggleInterface() {
  if (snapshot.value.up) {
    await run("down", down_wireguard);
    message.success(t("wireguard.stop_ok"));
  } else {
    await run("up", up_wireguard);
    message.success(t("wireguard.start_ok"));
  }
}

function openAddPeer() {
  if (!snapshot.value.up) {
    message.warning(t("wireguard.need_up_before_peer"));
    return;
  }
  if (!snapshot.value.config.endpoint.trim()) {
    message.warning(t("wireguard.need_endpoint"));
    return;
  }
  peerForm.name = "";
  addOpen.value = true;
}

async function createPeer() {
  if (!canAddPeer.value) {
    message.warning(t("wireguard.peer_incomplete"));
    return;
  }
  if (busy.value) return;
  addOpen.value = false;
  busy.value = "peer";
  try {
    const beforeIds = new Set(snapshot.value.peers.map((peer) => peer.id));
    const next = await add_wireguard_peer(peerForm.name.trim());
    applySnapshot(next);
    message.success(t("wireguard.peer_added"));
    const created = next.peers.find((peer) => !beforeIds.has(peer.id));
    if (created) {
      clientConfig.value = await get_wireguard_peer_config(created.id);
      const inView = snapshot.value.peers.find(
        (peer) => peer.id === created.id,
      );
      if (inView) inView.exportable = false;
      clientOpen.value = true;
    }
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function removePeer(peer: WireGuardPeerView) {
  dialog.warning({
    title: t("wireguard.delete_title"),
    content: t("wireguard.delete_confirm", { name: peer.name }),
    positiveText: t("wireguard.delete"),
    negativeText: t("wireguard.cancel"),
    onPositiveClick: async () => {
      await run("delete", () => delete_wireguard_peer(peer.id));
      message.success(t("wireguard.peer_deleted"));
    },
  });
}

async function showPeerConfig(peer: WireGuardPeerView) {
  if (!peer.exportable) {
    message.warning(t("wireguard.peer_not_exportable"));
    return;
  }
  try {
    clientConfig.value = await get_wireguard_peer_config(peer.id);
    clientOpen.value = true;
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

function formatHandshake(seconds: number): string {
  if (!seconds) return t("wireguard.never");
  const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - seconds);
  if (elapsed < 60) return t("wireguard.seconds_ago", { n: elapsed });
  if (elapsed < 3600)
    return t("wireguard.minutes_ago", { n: Math.floor(elapsed / 60) });
  return t("wireguard.hours_ago", { n: Math.floor(elapsed / 3600) });
}

function formatBytes(bytes: number): string {
  if (!bytes) return "—";
  if (bytes >= 1_000_000_000) return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  if (bytes >= 1_000) return `${(bytes / 1_000).toFixed(1)} KB`;
  return `${bytes} B`;
}

/* U3-F5 概念锚点：四段解释 + 路径条，生效值只报真读数，未装/读不到各给一句。 */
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

onMounted(refresh);
</script>

<template>
  <div class="pg-page wg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wireguard.title") }}</h1>
        <div class="pg-lede">{{ t("wireguard.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <ConceptAnchor
      :what="t('wireguard.anchor_what')"
      :layer="t('wireguard.anchor_layer')"
      :impact="t('wireguard.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="loadError" class="wg-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="wg-alert">
      {{ t("wireguard.unsupported") }}
    </div>

    <div class="wg-grid">
      <section class="pg-card wg-status">
        <div class="wg-status-main">
          <span class="wg-dot" :class="{ on: snapshot.up }"></span>
          <div>
            <strong>{{ statusText }}</strong>
            <div class="wg-sub">
              <template v-if="snapshot.installed">
                {{ snapshot.config.address || t("wireguard.address_empty") }} ·
                {{ t("wireguard.port_short", { port: snapshot.listen_port }) }}
              </template>
              <template v-else>{{ t("wireguard.install_hint") }}</template>
            </div>
          </div>
        </div>

        <div v-if="snapshot.installed" class="wg-status-meta">
          <div class="wg-meta">
            <span>{{ t("wireguard.public_key") }}</span>
            <code :title="snapshot.public_key">{{
              snapshot.public_key || "—"
            }}</code>
          </div>
          <div class="wg-meta">
            <span>{{ t("wireguard.endpoint") }}</span>
            <strong>{{
              snapshot.config.endpoint || t("wireguard.endpoint_empty")
            }}</strong>
          </div>
        </div>

        <div class="wg-status-actions">
          <NButton
            v-if="!snapshot.installed"
            type="primary"
            :loading="busy === 'install'"
            @click="install"
          >
            {{ t("wireguard.install") }}
          </NButton>
          <template v-else>
            <NButton
              :type="snapshot.up ? 'default' : 'primary'"
              :loading="busy === 'up' || busy === 'down'"
              @click="toggleInterface"
            >
              {{ snapshot.up ? t("wireguard.stop") : t("wireguard.start") }}
            </NButton>
          </template>
        </div>
      </section>

      <section class="pg-card wg-server">
        <div class="wg-card-head">
          <div>
            <strong>{{ t("wireguard.server_title") }}</strong>
            <span class="wg-sub">{{ t("wireguard.server_desc") }}</span>
          </div>
        </div>

        <div class="wg-form">
          <div class="wg-form-row">
            <label class="wg-field">
              <span>{{ t("wireguard.field_address") }}</span>
              <NInput
                v-model:value="configForm.address"
                placeholder="10.66.0.1/24"
                :disabled="!snapshot.installed"
              />
            </label>
            <label class="wg-field">
              <span>{{ t("wireguard.field_port") }}</span>
              <NInputNumber
                v-model:value="configForm.listen_port"
                :min="1024"
                :max="65535"
                :show-button="false"
                :disabled="!snapshot.installed"
              />
            </label>
          </div>

          <label class="wg-field wg-field-wide">
            <span>{{ t("wireguard.field_endpoint") }}</span>
            <NInput
              v-model:value="configForm.endpoint"
              :placeholder="t('wireguard.endpoint_ph')"
              :disabled="!snapshot.installed"
            />
          </label>

          <div class="wg-lan-row">
            <div class="wg-switch-field">
              <span>{{ t("wireguard.field_access_lan") }}</span>
              <NSwitch
                v-model:value="configForm.access_lan"
                :disabled="!snapshot.installed"
              />
              <em>{{ t("wireguard.access_lan_hint") }}</em>
            </div>
            <label class="wg-field">
              <span>{{ t("wireguard.field_lan") }}</span>
              <NSelect
                v-model:value="configForm.lan_iface"
                :options="lanOptions"
                :placeholder="t('wireguard.iface_ph')"
                :disabled="!snapshot.installed || !configForm.access_lan"
              />
            </label>
            <label class="wg-field">
              <span>{{ t("wireguard.field_wan") }}</span>
              <NSelect
                v-model:value="configForm.wan_iface"
                :options="wanOptions"
                :placeholder="t('wireguard.iface_ph')"
                :disabled="!snapshot.installed || !configForm.access_lan"
              />
            </label>
          </div>
        </div>

        <div class="wg-card-foot">
          <span class="wg-foot-hint">{{ t("wireguard.conf_hint") }}</span>
          <NButton
            type="primary"
            :disabled="!canSave"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("wireguard.save") }}
          </NButton>
        </div>
      </section>

      <div class="pg-sec pg-sec--list">
        <div class="pg-sec__head">
          {{ t("wireguard.peers_title") }}
          <span class="pg-note">{{
            t("wireguard.peers_desc", { n: snapshot.peers.length })
          }}</span>
          <button
            class="list-act wg-sec-act"
            :disabled="!snapshot.up || !snapshot.installed || busy === 'peer'"
            @click="openAddPeer"
          >
            {{ t("wireguard.add_peer") }}
          </button>
        </div>

        <ListTable
          class="list-grow"
          :loading="loading"
          :cols="peer_cols"
          :rows="snapshot.peers"
          density="line"
          :row-key="(peer: { id: string }) => peer.id"
          :empty-title="
            snapshot.up ? t('wireguard.empty') : t('wireguard.empty_down')
          "
        >
          <template #cell-name="{ row }">
            <div class="wg-peer-cell">
              <span class="wg-peer-name">{{ row.name }}</span>
              <span class="list-st" :class="{ 'is-off': !row.online }">{{
                row.online ? t("wireguard.online") : t("wireguard.offline")
              }}</span>
            </div>
          </template>
          <template #cell-ip="{ row }">
            <span class="wg-mono">{{ row.tunnel_ip }}</span>
          </template>
          <template #cell-handshake="{ row }">
            {{ formatHandshake(row.handshake_secs) }}
          </template>
          <template #cell-traffic="{ row }">
            <span class="wg-mono"
              >↓{{ formatBytes(row.rx_bytes) }} / ↑{{
                formatBytes(row.tx_bytes)
              }}</span
            >
          </template>
          <template #cell-ops="{ row }">
            <div class="wg-row-acts">
              <button
                v-if="row.exportable"
                class="list-act"
                @click.stop="showPeerConfig(row)"
              >
                {{ t("wireguard.config") }}
              </button>
              <button class="list-act is-muted" @click.stop="removePeer(row)">
                {{ t("wireguard.delete") }}
              </button>
            </div>
          </template>
        </ListTable>
      </div>
    </div>

    <NModal
      v-model:show="addOpen"
      preset="card"
      :title="t('wireguard.add_peer')"
      style="width: 480px"
    >
      <label class="wg-field wg-field-wide">
        <span>{{ t("wireguard.peer_name") }}</span>
        <NInput
          v-model:value="peerForm.name"
          :placeholder="t('wireguard.peer_name_ph')"
          maxlength="32"
          @keyup.enter="createPeer"
        />
      </label>
      <div class="wg-modal-foot">
        <span class="wg-foot-hint">{{ t("wireguard.peer_hint") }}</span>
        <NButton type="primary" :disabled="!canAddPeer" @click="createPeer">
          {{ t("wireguard.create") }}
        </NButton>
      </div>
    </NModal>

    <NModal
      v-model:show="clientOpen"
      preset="card"
      :title="clientConfig?.filename || t('wireguard.client_config')"
      style="width: 720px"
    >
      <pre class="wg-client-pre">{{ clientConfig?.content }}</pre>
      <div class="wg-modal-foot">
        <span class="wg-foot-hint">{{ t("wireguard.client_hint") }}</span>
        <NButton type="primary" @click="copyClientConfig">
          {{ t("wireguard.copy") }}
        </NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.wg-alert {
  padding: 10px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

/* 三段原本都占满 12 列（纵向堆叠），改成 flex 列：状态卡与服务端卡按内容高，
 * peer 清单吃掉剩余页高，行表才有底边（grid 里 flex:1 不生效）。 */
/* 高度链：hig.css 有 `.pg-page > * { flex: 0 0 auto }`，只写 .wg-grid 的 flex 会被压回，
 * 清单段就只能按内容收（2560 实测剩 500 空白）。否定值必须同前缀同特异性。 */
html[data-skin="hig"] .pg-page > .wg-grid {
  flex: 1 1 auto;
  min-height: 0;
}

.wg-grid {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1 1 auto;
  min-height: 0;
}

.wg-status,
.wg-server {
  flex: 0 0 auto;
}

.wg-sec-act {
  margin-left: auto;
}

.wg-peer-cell {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.wg-peer-cell .wg-peer-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wg-mono {
  font-family: ui-monospace, "Fira Code", "SFMono-Regular", monospace;
  font-size: 12.5px;
}

.wg-row-acts {
  display: flex;
  justify-content: flex-end;
  gap: 16px;
}

.wg-status {
  display: flex;
  align-items: center;
  gap: 24px;
  padding: 18px 20px;
}

.wg-status-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.wg-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--hig-text3);
}

.wg-dot.on {
  background: var(--hig-ok);
}

.wg-status-main strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.wg-status-meta {
  display: flex;
  align-items: center;
  gap: 24px;
  min-width: 0;
  flex: 1;
}

.wg-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.wg-meta span {
  flex: 0 0 auto;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.wg-meta code,
.wg-meta strong {
  min-width: 0;
  overflow: hidden;
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wg-meta code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.wg-status-actions {
  flex: 0 0 auto;
}

.wg-sub {
  display: block;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-weight: 400;
}

.wg-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}

.wg-card-head strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.wg-peers-head {
  align-items: center;
}

.wg-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.wg-form-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 24px;
}

.wg-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 0;
  min-width: 0;
}

.wg-field > span {
  padding-right: 12px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.wg-field-wide {
  width: 100%;
}

.wg-lan-row {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr) minmax(0, 1fr);
  gap: 24px;
  align-items: center;
}

.wg-switch-field {
  display: grid;
  grid-template-columns: 160px auto;
  align-items: center;
}

.wg-switch-field > span {
  padding-right: 12px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.wg-switch-field em {
  grid-column: 1 / -1;
  margin-top: 4px;
  color: var(--hig-text3);
  font-size: 12px;
  font-style: normal;
  line-height: 18px;
}

.wg-card-foot,
.wg-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
}

.wg-foot-hint {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.wg-table-wrap {
  overflow-x: auto;
}

.wg-table {
  width: 100%;
  min-width: 760px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.wg-table th {
  height: 36px;
  padding: 0 12px;
  background: var(--hig-field);
  border-top: 1px solid var(--hig-separator);
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
}

.wg-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.wg-table tbody tr:last-child td {
  border-bottom: none;
}

.wg-table th:nth-child(1) {
  width: 20%;
}

.wg-table th:nth-child(2) {
  width: 14%;
}

.wg-table th:nth-child(3) {
  width: 24%;
}

.wg-table th:nth-child(4) {
  width: 13%;
}

.wg-table th:nth-child(5) {
  width: 17%;
}

.wg-col-actions {
  width: 12%;
  text-align: right;
  white-space: nowrap;
}

.wg-table .num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.wg-table .time {
  color: var(--hig-text3);
  font-size: 12px;
  white-space: nowrap;
}

.wg-table .mono {
  overflow: hidden;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wg-peer-name {
  margin-right: 8px;
  color: var(--hig-text1);
}

.wg-peer-state {
  color: var(--hig-text3);
  font-size: 11px;
}

.wg-peer-state.on {
  color: var(--hig-ok);
}

.wg-empty {
  padding: 18px 12px !important;
  color: var(--hig-text3) !important;
  text-align: center;
}

.wg-client-pre {
  max-height: 420px;
  margin: 0;
  padding: 14px;
  overflow: auto;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 19px;
  white-space: pre-wrap;
  word-break: break-all;
}

@media (max-width: 1100px) {
  .wg-form-row,
  .wg-lan-row {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .wg-status {
    align-items: flex-start;
    flex-wrap: wrap;
  }

  .wg-status-meta {
    width: 100%;
    flex-wrap: wrap;
  }
}

@media (max-width: 900px) {
  .wg-field,
  .wg-switch-field {
    grid-template-columns: 160px minmax(0, 1fr);
  }

  .wg-table {
    min-width: 720px;
  }
}
</style>
