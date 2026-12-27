<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useDialog, useMessage } from "naive-ui";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import type { TailscalePeer, TailscaleStatus } from "@/api/apps";

const props = withDefaults(
  defineProps<{
    ts: TailscaleStatus | null;
    pane: "overview" | "nodes";
    /** 登录动作进行中：按钮只挂 loading，不另造一套骨架。 */
    busy?: boolean;
    /** 节点表刷新中。 */
    loading?: boolean;
  }>(),
  { busy: false, loading: false },
);

const emit = defineEmits<{
  (e: "login"): void;
  (e: "refresh"): void;
  (e: "switch", id: string): void;
}>();

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const state = computed(() => props.ts?.backend_state ?? "");
const stateLabel = computed(() => {
  switch (state.value) {
    case "Running":
      return t("apps.ts.state_running");
    case "NeedsLogin":
      return t("apps.ts.state_needs_login");
    case "Starting":
      return t("apps.ts.state_starting");
    case "Stopped":
      return t("apps.ts.state_stopped");
    case "NoState":
      return t("apps.ts.state_no_state");
    case "Unreachable":
      return t("apps.ts.state_unreachable");
    case "NotInstalled":
      return t("apps.ts.state_not_installed");
    default:
      return state.value || t("apps.ts.state_unknown");
  }
});
const stateDesc = computed(() => {
  switch (state.value) {
    case "Running":
      return t("apps.ts.desc_running");
    case "NeedsLogin":
      return t("apps.ts.desc_needs_login");
    case "Starting":
      return t("apps.ts.desc_starting");
    case "Stopped":
      return t("apps.ts.desc_stopped");
    case "Unreachable":
      return t("apps.ts.desc_unreachable");
    case "NotInstalled":
      return t("apps.ts.desc_not_installed");
    default:
      return "";
  }
});
const stateTone = computed(() => {
  if (state.value === "Running") return "mint";
  if (state.value === "NeedsLogin" || state.value === "Starting")
    return "amber";
  if (state.value === "Unreachable") return "coral";
  return "";
});
const needsLogin = computed(
  () => state.value === "NeedsLogin" || !!props.ts?.auth_url,
);
const authUrl = computed(() => props.ts?.auth_url ?? "");
const account = computed(() => {
  const a = props.ts?.account;
  return a?.display_name || a?.login_name || t("apps.ts.unbound");
});
const tailnets = computed(() => props.ts?.tailnets ?? []);
const activeTailnet = computed(
  () =>
    tailnets.value.find((n) => n.selected) ??
    tailnets.value.find((n) => n.id === props.ts?.active_tailnet) ??
    null,
);
const tailnetLabel = computed(
  () =>
    activeTailnet.value?.tailnet ||
    activeTailnet.value?.nickname ||
    t("apps.ts.tailnet_none"),
);
const tailnetOptions = computed(() =>
  tailnets.value.map((n) => ({
    label: n.tailnet || n.nickname || n.id,
    value: n.id,
    disabled: n.selected,
  })),
);
const deviceName = computed(
  () => props.ts?.device.hostname || props.ts?.device.dns_name || "—",
);
const deviceIps = computed(() => props.ts?.device.ips ?? []);
const deviceIpText = computed(() => deviceIps.value.join(" · ") || "—");
const exitNode = computed(() => props.ts?.exit_node || "");
const advertised = computed(() => props.ts?.prefs.advertise_routes ?? []);

const capabilities = computed(() => {
  const p = props.ts?.prefs;
  if (!p) return [];
  return [
    {
      key: "accept_routes",
      label: t("apps.ts.cap_accept_routes"),
      on: p.accept_routes,
    },
    {
      key: "advertise_exit_node",
      label: t("apps.ts.cap_advertise_exit"),
      on: p.advertise_exit_node,
    },
    { key: "accept_dns", label: t("apps.ts.cap_accept_dns"), on: p.accept_dns },
    { key: "ssh", label: t("apps.ts.cap_ssh"), on: p.ssh },
  ];
});

const peerCountLabel = computed(() =>
  t("apps.ts.peer_count", {
    total: props.ts?.peer_count ?? 0,
    online: props.ts?.online_peers ?? 0,
  }),
);
const emptyText = computed(() =>
  needsLogin.value ? t("apps.ts.peers_after_login") : t("apps.ts.peers_empty"),
);

function openAuth() {
  if (!authUrl.value) return;
  window.open(authUrl.value, "_blank", "noopener,noreferrer");
}

function askSwitch(id: string) {
  if (!id || id === props.ts?.active_tailnet) return;
  dialog.warning({
    title: t("apps.ts.tailnet_switch_title"),
    content: t("apps.ts.tailnet_switch_warn"),
    positiveText: t("apps.ts.tailnet_switch_confirm"),
    negativeText: t("apps.cancel"),
    onPositiveClick: () => emit("switch", id),
  });
}

async function copyAuth() {
  if (!authUrl.value) return;
  try {
    await navigator.clipboard.writeText(authUrl.value);
    message.success(t("apps.ts.auth_copied"));
  } catch {
    message.warning(t("apps.ts.auth_copy_failed"));
  }
}

function ipText(ips?: string[]) {
  return ips?.length ? ips.join(" · ") : "—";
}

/** 节点表只放一个 IP：IPv4 在前，IPv6 太长会把两行文字挤进一行高的行里。 */
function primaryIp(ips?: string[]) {
  return ips?.find((ip) => !ip.includes(":")) || ips?.[0] || "—";
}

const peerCols = computed<ListColumn[]>(() => [
  { key: "hostname", label: t("apps.ts.col_device"), w: "minmax(0,1.6fr)" },
  { key: "online", label: t("apps.ts.col_online"), w: "92px" },
  { key: "ip", label: t("apps.ts.col_ip"), w: "minmax(0,1.3fr)" },
  { key: "os", label: t("apps.ts.col_os"), w: "96px" },
  { key: "path", label: t("apps.ts.col_path"), w: "minmax(0,1.5fr)" },
  { key: "exit", label: t("apps.ts.col_exit"), w: "116px" },
]);</script>

<template>
  <div v-if="!ts" class="ts-empty">
    <p>{{ t("apps.ts.loading") }}</p>
  </div>

  <div v-else-if="pane === 'overview'" class="ov-grid ts-grid">
    <section class="ov-card">
      <header class="ov-card-h">
        <span class="t">{{ t("apps.ts.conn_title") }}</span>
      </header>
      <div class="ov-card-b">
        <div class="ts-state">
          <span class="ts-dot" :data-tone="stateTone" />
          <div class="ts-state-text">
            <strong>{{ stateLabel }}</strong>
            <span v-if="stateDesc">{{ stateDesc }}</span>
          </div>
          <n-button
            v-if="needsLogin"
            size="small"
            type="primary"
            :loading="busy"
            @click="emit('login')"
          >
            {{ t("apps.ts.login") }}
          </n-button>
        </div>

        <div v-if="authUrl" class="ts-auth">
          <div class="ts-auth-line">
            <span class="ts-auth-k">{{ t("apps.ts.auth_waiting") }}</span>
            <span class="ts-auth-url mono" :title="authUrl">{{ authUrl }}</span>
          </div>
          <div class="ts-auth-actions">
            <n-button size="small" type="primary" @click="openAuth">
              {{ t("apps.ts.auth_open") }}
            </n-button>
            <n-button size="small" quaternary @click="copyAuth">
              {{ t("apps.ts.auth_copy") }}
            </n-button>
          </div>
        </div>

        <dl class="ts-meta">
          <div>
            <dt>{{ t("apps.ts.account") }}</dt>
            <dd>{{ account }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.ts.device") }}</dt>
            <dd class="mono">{{ deviceName }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.ts.device_ip") }}</dt>
            <dd class="mono">{{ deviceIpText }}</dd>
          </div>
          <div>
            <dt>{{ t("apps.ts.dns_name") }}</dt>
            <dd class="mono">{{ ts.device.dns_name || "—" }}</dd>
          </div>
        </dl>

        <div class="ts-tailnet">
          <div class="ts-tailnet-head">
            <span class="ts-tailnet-k">{{ t("apps.ts.tailnet") }}</span>
            <span class="ov-chip" :data-tone="activeTailnet ? 'mint' : ''">
              {{ tailnetLabel }}
            </span>
          </div>
          <n-select
            v-if="tailnets.length > 1"
            size="small"
            :value="ts.active_tailnet"
            :options="tailnetOptions"
            :disabled="busy"
            :placeholder="t('apps.ts.tailnet_switch_placeholder')"
            @update:value="askSwitch"
          />
          <div class="ts-tailnet-help">
            {{
              tailnets.length > 1
                ? t("apps.ts.tailnet_switch_help")
                : t("apps.ts.tailnet_single_help")
            }}
          </div>
        </div>
      </div>
    </section>

    <section class="ov-card">
      <header class="ov-card-h">
        <span class="t">{{ t("apps.ts.net_title") }}</span>
        <span class="sp" />
        <span v-if="exitNode" class="ov-chip" data-tone="amber">
          {{ t("apps.ts.exit_to", { name: exitNode }) }}
        </span>
      </header>
      <div class="ov-card-b">
        <div class="ts-caps">
          <div v-for="c in capabilities" :key="c.key" class="ts-cap">
            <span>{{ c.label }}</span>
            <span class="ov-chip" :data-tone="c.on ? 'mint' : ''">
              {{ c.on ? t("apps.ts.on") : t("apps.ts.off") }}
            </span>
          </div>
        </div>
        <div class="ts-routes">
          <span class="ts-routes-k">{{ t("apps.ts.advertise_routes") }}</span>
          <span v-if="advertised.length" class="ts-routes-v mono">
            {{ advertised.join(" · ") }}
          </span>
          <span v-else class="ts-routes-v is-dim">
            {{ t("apps.ts.routes_none") }}
          </span>
        </div>
      </div>
    </section>
  </div>

  <section v-else class="pg-sec pg-sec--list ts-nodes">
    <div class="pg-sec__head">
      {{ t("apps.ts.nodes_title") }}
      <span class="pg-note">{{ peerCountLabel }}</span>
      <n-button
        class="pg-sec__act"
        size="small"
        :loading="loading"
        @click="emit('refresh')"
      >
        {{ t("apps.ts.refresh") }}
      </n-button>
    </div>
    <div class="pg-list-body">
      <ListTable
        :cols="peerCols"
        :rows="ts.peers"
        density="row100"
        :row-key="(row: TailscalePeer) => String(row.id)"
        :loading="loading"
        :empty-title="emptyText"
      >
        <template #cell-hostname="{ row }">
          <div class="ts-name">
            <strong :title="row.hostname">{{ row.hostname || "—" }}</strong>
            <span v-if="row.dns_name" class="sub mono">{{
              row.dns_name
            }}</span>
          </div>
        </template>

        <template #cell-online="{ row }">
          <span class="ov-chip" :data-tone="row.online ? 'mint' : ''">
            {{ row.online ? t("apps.ts.online") : t("apps.ts.offline") }}
          </span>
        </template>

        <template #cell-ip="{ row }">
          <span class="mono">{{ primaryIp(row.ips) }}</span>
        </template>

        <template #cell-os="{ row }">{{ row.os || "—" }}</template>

        <template #cell-path="{ row }">
          {{
            row.cur_addr ||
            (row.relay ? t("apps.ts.via_relay", { relay: row.relay }) : "—")
          }}
        </template>

        <template #cell-exit="{ row }">
          <span v-if="row.exit_node" class="ov-chip" data-tone="amber">{{
            t("apps.ts.exit_now")
          }}</span>
          <span v-else-if="row.exit_node_option" class="ov-chip">{{
            t("apps.ts.exit_option")
          }}</span>
          <span v-else>—</span>
        </template>
      </ListTable>
    </div>
  </section>
</template>

<style scoped>
.ts-grid {
  grid-template-columns: repeat(2, minmax(0, 1fr));
  align-items: start;
}
.ts-grid > section {
  align-self: start;
}
.ts-empty {
  padding: 48px 0;
  text-align: center;
  font-size: 13px;
  color: var(--hig-text3);
}

.ts-state {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-bottom: 14px;
  border-bottom: 1px solid var(--hig-separator);
}
.ts-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: none;
  background: var(--hig-text3);
}
.ts-dot[data-tone="mint"] {
  background: var(--hig-ok);
}
.ts-dot[data-tone="amber"] {
  background: var(--hig-warn);
}
.ts-dot[data-tone="coral"] {
  background: var(--hig-err);
}
.ts-state-text {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.ts-state-text strong {
  font-size: 14px;
  line-height: 18px;
  font-weight: 600;
  color: var(--hig-text);
}
.ts-state-text span {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ts-state :deep(.n-button) {
  margin-left: auto;
}

.ts-auth {
  padding: 12px 0 14px;
  border-bottom: 1px solid var(--hig-separator);
}
.ts-auth-line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}
.ts-auth-k {
  flex: none;
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text2);
}
.ts-auth-url {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ts-auth-actions {
  display: flex;
  gap: 8px;
  margin-top: 8px;
}

.ts-meta {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
  margin: 14px 0 0;
}
.ts-meta > div {
  display: grid;
  grid-template-columns: 84px minmax(0, 1fr);
  align-items: baseline;
  gap: 12px;
}
.ts-meta dt {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ts-meta dd {
  margin: 0;
  font-size: 13px;
  line-height: 18px;
  color: var(--hig-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ts-tailnet {
  display: grid;
  gap: 8px;
  margin-top: 14px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
}
.ts-tailnet-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
}
.ts-tailnet-k {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ts-tailnet-head .ov-chip {
  max-width: 72%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ts-tailnet-help {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}

.ts-caps {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
}
.ts-cap {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: 13px;
  line-height: 18px;
  color: var(--hig-text);
}
.ts-routes {
  display: grid;
  gap: 6px;
  margin-top: 14px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
}
.ts-routes-k {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ts-routes-v {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text);
  overflow-wrap: anywhere;
}
.ts-routes-v.is-dim {
  color: var(--hig-text3);
}

/* 节点行：主机名在上、DNS 名在下；副行只占一行高，不把行抬成两段。 */
.ts-name {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding-right: 12px;
}
.ts-name strong {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--hig-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ts-name .sub {
  font-size: 11.5px;
  color: var(--hig-text3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 760px) {
  .ts-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .ts-meta > div {
    grid-template-columns: 72px minmax(0, 1fr);
  }
}
</style>
