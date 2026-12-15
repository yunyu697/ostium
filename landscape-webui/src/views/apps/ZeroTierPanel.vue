<script setup lang="ts">
import { computed, h } from "vue";
import { useI18n } from "vue-i18n";
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import type { ZerotierNetwork, ZerotierPeer, ZerotierStatus } from "@/api/apps";

const props = withDefaults(
  defineProps<{
    zt: ZerotierStatus | null;
    pane: "overview" | "networks" | "peers";
    /** 表格刷新中。 */
    loading?: boolean;
  }>(),
  { loading: false },
);

const emit = defineEmits<{ (e: "refresh"): void }>();

const { t } = useI18n();

const state = computed(() => props.zt?.backend_state ?? "");
const stateLabel = computed(() => {
  switch (state.value) {
    case "Online":
      return t("apps.zt.state_online");
    case "Offline":
      return t("apps.zt.state_offline");
    case "Unreachable":
      return t("apps.zt.state_unreachable");
    case "NotInstalled":
      return t("apps.zt.state_not_installed");
    default:
      return state.value || t("apps.zt.state_unknown");
  }
});
const stateDesc = computed(() => {
  switch (state.value) {
    case "Online":
      return t("apps.zt.desc_online");
    case "Offline":
      return t("apps.zt.desc_offline");
    case "Unreachable":
      return t("apps.zt.desc_unreachable");
    case "NotInstalled":
      return t("apps.zt.desc_not_installed");
    default:
      return "";
  }
});
const stateTone = computed(() => {
  if (state.value === "Online") return "mint";
  if (state.value === "Offline") return "amber";
  if (state.value === "Unreachable") return "coral";
  return "";
});

const nodeId = computed(() => props.zt?.node_id || "—");
const version = computed(() => props.zt?.version || "—");
const port = computed(() =>
  props.zt?.primary_port == null ? "—" : String(props.zt.primary_port),
);
const onlineText = computed(() =>
  props.zt?.online ? t("apps.zt.yes") : t("apps.zt.no"),
);
const fallbackText = computed(() =>
  props.zt?.tcp_fallback ? t("apps.zt.yes") : t("apps.zt.no"),
);
const networks = computed(() => props.zt?.networks ?? []);
const peers = computed(() => props.zt?.peers ?? []);
const networkCountLabel = computed(() =>
  t("apps.zt.network_count", { n: props.zt?.network_count ?? 0 }),
);
const authorizedLabel = computed(() =>
  t("apps.zt.network_authorized", {
    ok: props.zt?.authorized_count ?? 0,
    total: props.zt?.network_count ?? 0,
  }),
);
const peerCountLabel = computed(() =>
  t("apps.zt.peer_count", {
    n: props.zt?.peer_count ?? 0,
    direct: props.zt?.direct_peers ?? 0,
  }),
);
const needsAuth = computed(
  () =>
    (props.zt?.network_count ?? 0) > 0 &&
    (props.zt?.authorized_count ?? 0) < (props.zt?.network_count ?? 0),
);

function statusText(s: string) {
  switch (s) {
    case "OK":
      return t("apps.zt.status_ok");
    case "REQUESTING_CONFIGURATION":
      return t("apps.zt.status_requesting");
    case "ACCESS_DENIED":
      return t("apps.zt.status_denied");
    case "NOT_FOUND":
      return t("apps.zt.status_not_found");
    default:
      return s || "—";
  }
}
function statusTone(s: string) {
  if (s === "OK") return "mint";
  if (s === "REQUESTING_CONFIGURATION") return "amber";
  if (s === "ACCESS_DENIED" || s === "NOT_FOUND") return "coral";
  return "";
}
function nameOf(n: ZerotierNetwork) {
  return n.name && n.name !== n.nwid ? n.name : n.nwid;
}
function assignedText(n: ZerotierNetwork) {
  return n.assigned?.length ? n.assigned.join(" · ") : "—";
}
function roleText(role: string) {
  return role || "—";
}
function latencyText(p: ZerotierPeer) {
  return p.latency == null ? "—" : `${p.latency} ms`;
}
function pathText(p: ZerotierPeer) {
  if (p.direct) return t("apps.zt.direct");
  if (p.path) return p.path;
  return p.tunneled ? t("apps.zt.tunneled") : "—";
}

const networkColumns = computed(() => [
  {
    title: t("apps.zt.col_network"),
    key: "nwid",
    minWidth: 190,
    ellipsis: { tooltip: true },
    render: (row: ZerotierNetwork) =>
      h("div", { class: "zt-net" }, [
        h("span", { class: "zt-net__name" }, nameOf(row)),
        row.name && row.name !== row.nwid
          ? h("span", { class: "zt-net__id mono" }, row.nwid)
          : null,
      ]),
  },
  {
    title: t("apps.zt.col_status"),
    key: "status",
    width: 132,
    render: (row: ZerotierNetwork) =>
      h(
        "span",
        { class: "ov-chip", "data-tone": statusTone(row.status) },
        statusText(row.status),
      ),
  },
  {
    title: t("apps.zt.col_assigned"),
    key: "assigned",
    minWidth: 170,
    ellipsis: { tooltip: true },
    render: (row: ZerotierNetwork) => assignedText(row),
  },
  {
    title: t("apps.zt.col_device"),
    key: "device",
    minWidth: 96,
    render: (row: ZerotierNetwork) => row.device || "—",
  },
  {
    title: "MTU",
    key: "mtu",
    width: 78,
    render: (row: ZerotierNetwork) => (row.mtu == null ? "—" : String(row.mtu)),
  },
  {
    title: t("apps.zt.col_dhcp"),
    key: "dhcp",
    width: 88,
    render: (row: ZerotierNetwork) =>
      row.dhcp ? t("apps.zt.yes") : t("apps.zt.no"),
  },
]);

const peerColumns = computed(() => [
  {
    title: t("apps.zt.col_peer"),
    key: "address",
    minWidth: 170,
    render: (row: ZerotierPeer) =>
      h("span", { class: "mono" }, row.address || "—"),
  },
  {
    title: t("apps.zt.col_role"),
    key: "role",
    width: 92,
    render: (row: ZerotierPeer) => roleText(row.role),
  },
  {
    title: t("apps.zt.version"),
    key: "version",
    width: 92,
    render: (row: ZerotierPeer) => row.version || "—",
  },
  {
    title: t("apps.zt.col_latency"),
    key: "latency",
    width: 96,
    render: (row: ZerotierPeer) => latencyText(row),
  },
  {
    title: t("apps.zt.col_path"),
    key: "path",
    minWidth: 160,
    ellipsis: { tooltip: true },
    render: (row: ZerotierPeer) => pathText(row),
  },
  {
    title: t("apps.zt.col_direct"),
    key: "direct",
    width: 88,
    render: (row: ZerotierPeer) =>
      h(
        "span",
        { class: "ov-chip", "data-tone": row.direct ? "mint" : "" },
        row.direct ? t("apps.zt.yes") : t("apps.zt.no"),
      ),
  },
]);
</script>

<template>
  <div v-if="!zt" class="zt-empty">
    <p>{{ t("apps.zt.loading") }}</p>
  </div>

  <div v-else-if="pane === 'overview'" class="ov-grid zt-grid">
    <section class="ov-card">
      <header class="ov-card-h">
        <span class="t">{{ t("apps.zt.conn_title") }}</span>
      </header>
      <div class="ov-card-b">
        <div class="zt-state">
          <span class="zt-dot" :data-tone="stateTone" />
          <div class="zt-state-text">
            <strong>{{ stateLabel }}</strong>
            <span v-if="stateDesc">{{ stateDesc }}</span>
          </div>
        </div>

        <dl class="zt-meta">
          <div>
            <dt>{{ t("apps.zt.node_id") }}</dt>
            <dd class="mono">{{ nodeId }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.zt.online") }}</dt>
            <dd>{{ onlineText }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.zt.version") }}</dt>
            <dd>{{ version }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.zt.port") }}</dt>
            <dd class="mono">{{ port }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.zt.tcp_fallback") }}</dt>
            <dd>{{ fallbackText }}</dd>
          </div>
        </dl>

        <p v-if="zt.error" class="zt-error">{{ zt.error }}</p>
      </div>
    </section>

    <section class="ov-card">
      <header class="ov-card-h">
        <span class="t">{{ t("apps.zt.nets_title") }}</span>
        <span class="sp" />
        <span class="ov-chip">{{ networkCountLabel }}</span>
      </header>
      <div class="ov-card-b">
        <div class="zt-nets">
          <div v-if="!networks.length" class="zt-dim">
            {{ t("apps.zt.networks_empty") }}
          </div>
          <div
            v-for="n in networks.slice(0, 4)"
            :key="n.nwid"
            class="zt-net-row"
          >
            <span class="zt-net-row__name">{{ nameOf(n) }}</span>
            <span class="ov-chip" :data-tone="statusTone(n.status)">
              {{ statusText(n.status) }}
            </span>
          </div>
        </div>
        <div class="zt-auth">
          <span>{{ authorizedLabel }}</span>
          <p v-if="needsAuth" class="zt-auth-hint">
            {{ t("apps.zt.auth_hint", { id: nodeId }) }}
          </p>
        </div>
      </div>
    </section>
  </div>

  <n-card
    v-else-if="pane === 'networks'"
    class="pg-card app-card"
    :bordered="false"
  >
    <template #header>
      <div class="zt-table-head">
        <span class="zt-table-title">{{ t("apps.zt.networks_title") }}</span>
        <span class="zt-table-sub">{{ authorizedLabel }}</span>
      </div>
    </template>
    <template #header-extra>
      <n-button size="small" :loading="loading" @click="emit('refresh')">
        {{ t("apps.zt.refresh") }}
      </n-button>
    </template>
    <div class="table-scroll">
      <ResponsiveDataTable
        :columns="networkColumns"
        :data="networks"
        row-key="nwid"
        :loading="loading"
        :count-label="networkCountLabel"
        :empty-description="t('apps.zt.networks_empty')"
      />
    </div>
  </n-card>

  <n-card v-else class="pg-card app-card" :bordered="false">
    <template #header>
      <div class="zt-table-head">
        <span class="zt-table-title">{{ t("apps.zt.peer_table_title") }}</span>
        <span class="zt-table-sub">{{ peerCountLabel }}</span>
      </div>
    </template>
    <template #header-extra>
      <n-button size="small" :loading="loading" @click="emit('refresh')">
        {{ t("apps.zt.refresh") }}
      </n-button>
    </template>
    <div class="table-scroll">
      <ResponsiveDataTable
        :columns="peerColumns"
        :data="peers"
        row-key="address"
        :loading="loading"
        :count-label="peerCountLabel"
        :empty-description="t('apps.zt.peers_empty')"
      />
    </div>
  </n-card>
</template>

<style scoped>
.zt-grid {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.zt-empty {
  padding: 48px 0;
  text-align: center;
  font-size: 13px;
  color: var(--hig-text3);
}

.zt-state {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-bottom: 14px;
  border-bottom: 1px solid var(--hig-separator);
}
.zt-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: none;
  background: var(--hig-text3);
}
.zt-dot[data-tone="mint"] {
  background: var(--hig-ok);
}
.zt-dot[data-tone="amber"] {
  background: var(--hig-warn);
}
.zt-dot[data-tone="coral"] {
  background: var(--hig-err);
}
.zt-state-text {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.zt-state-text strong {
  font-size: 14px;
  line-height: 18px;
  font-weight: 600;
  color: var(--hig-text);
}
.zt-state-text span {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}

.zt-meta {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
  margin: 14px 0 0;
}
.zt-meta > div {
  display: grid;
  grid-template-columns: 96px minmax(0, 1fr);
  align-items: baseline;
  gap: 12px;
}
.zt-meta dt {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.zt-meta dd {
  margin: 0;
  font-size: 13px;
  line-height: 18px;
  color: var(--hig-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.zt-error {
  margin: 12px 0 0;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 1.6;
  color: var(--hig-err);
  overflow-wrap: anywhere;
}

.zt-nets {
  display: grid;
  gap: 8px;
}
.zt-net-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: 13px;
  line-height: 18px;
  color: var(--hig-text);
}
.zt-net-row__name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.zt-dim {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.zt-auth {
  display: grid;
  gap: 6px;
  margin-top: 14px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text2);
}
.zt-auth-hint {
  margin: 0;
  color: var(--hig-warn);
}

.zt-net {
  display: grid;
  gap: 2px;
  min-width: 0;
}
.zt-net__name {
  overflow: hidden;
  text-overflow: ellipsis;
}
.zt-net__id {
  font-size: 11px;
  color: var(--hig-text3);
}
.zt-table-head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}
.zt-table-title {
  font-size: 16px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
}
.zt-table-sub {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.table-scroll {
  border-top: 1px solid var(--hig-separator);
}

@media (max-width: 760px) {
  .zt-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .zt-meta > div {
    grid-template-columns: 88px minmax(0, 1fr);
  }
}
</style>
