<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  export_frp_config,
  get_frp,
  get_frp_logs,
  get_frp_releases,
  install_frp,
  reconnect_frp,
  save_frp_config,
  start_frp,
  stop_frp,
  type FrpConfigInput,
  type FrpProxyView,
  type FrpReleaseInfo,
  type FrpStatus,
} from "@/api/systemFrp";
import { computed, onBeforeUnmount, onMounted, reactive, ref } from "vue";
import {
  NAlert,
  NButton,
  NDrawer,
  NDrawerContent,
  NInput,
  NInputNumber,
  NModal,
  NSelect,
  NSpin,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { errorText, notifyError } from "@/lib/http/error";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";

type FrpFilter = "all" | "online" | "offline";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();
const router = useRouter();

const NOTIFY_KEY = "ostium.frp.update.notify";
const CHECKED_KEY = "ostium.frp.update.checkedAt";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

const emptyStatus = (): FrpStatus => ({
  supported: true,
  installed: false,
  running: false,
  enabled: false,
  current_version: "",
  binary_path: "",
  config_path: "",
  unit: "ostium-frpc.service",
  config: {
    server_addr: "",
    server_port: 7000,
    has_token: false,
    tls_enable: true,
    transport: "tcp",
    login_fail_exit: false,
    check_updates: true,
    proxies: [],
    updated_at: 0,
  },
  last_error: "",
});

const snapshot = ref<FrpStatus>(emptyStatus());
const loading = ref(true);
const loadError = ref("");
const busy = ref("");
const filter = ref<FrpFilter>("all");
const lastRefreshAt = ref("");

const configForm = reactive({
  server_addr: "",
  server_port: 7000 as number | null,
  token: "",
  clear_token: false,
  tls_enable: true,
  transport: "tcp",
  login_fail_exit: false,
});
const proxies = ref<FrpProxyView[]>([]);

const showServer = ref(false);
const showProxy = ref(false);
const proxyIndex = ref(-1);
const proxyForm = reactive({
  name: "",
  type: "tcp",
  local_ip: "127.0.0.1",
  local_port: 8080 as number | null,
  remote_port: 6000 as number | null,
  custom_domains: "",
  subdomain: "",
});

const logsOpen = ref(false);
const logsBody = ref("");
const logsLoading = ref(false);

const notify = ref(localStorage.getItem(NOTIFY_KEY) !== "0");
const updateOpen = ref(false);
const updateBusy = ref(false);
const updateError = ref("");
const releaseInfo = ref<FrpReleaseInfo | null>(null);
const targetVersion = ref("");

let pollTimer: ReturnType<typeof setInterval> | null = null;

const transportOptions = computed(() => [
  { label: "TCP", value: "tcp" },
  { label: "KCP", value: "kcp" },
  { label: "QUIC", value: "quic" },
  { label: "WebSocket", value: "websocket" },
]);

const proxyTypeOptions = computed(() => [
  { label: t("frp.type_tcp"), value: "tcp" },
  { label: t("frp.type_udp"), value: "udp" },
  { label: t("frp.type_http"), value: "http" },
  { label: t("frp.type_https"), value: "https" },
]);

const statusText = computed(() => {
  if (!snapshot.value.supported) return t("frp.unsupported");
  if (!snapshot.value.installed) return t("frp.not_installed");
  return snapshot.value.running ? t("frp.running") : t("frp.stopped");
});

const currentLabel = computed(
  () => snapshot.value.current_version || t("frp.version_unknown"),
);

const hasUpdate = computed(() => {
  const info = releaseInfo.value;
  if (!info?.latest || !snapshot.value.current_version) return false;
  return (
    versionValue(info.latest) > versionValue(snapshot.value.current_version)
  );
});

const checkUpdateText = computed(() =>
  hasUpdate.value && notify.value && releaseInfo.value?.latest
    ? t("frp.check_update_new", { v: releaseInfo.value.latest })
    : t("frp.check_update"),
);

const canSave = computed(
  () =>
    snapshot.value.installed &&
    configForm.server_addr.trim().length > 0 &&
    Number(configForm.server_port) >= 1 &&
    Number(configForm.server_port) <= 65535,
);

const versionChips = computed(() =>
  (releaseInfo.value?.versions ?? []).slice(0, 6).map((v) => ({
    label: `v${v}`,
    value: v,
  })),
);

const proxyIsPortType = computed(
  () => proxyForm.type === "tcp" || proxyForm.type === "udp",
);

const onlineCount = computed(
  () => proxies.value.filter((p) => p.enabled && p.online).length,
);
const offlineCount = computed(
  () => proxies.value.filter((p) => !p.enabled || !p.online).length,
);

const filterTabs = computed(() => [
  {
    key: "all" as FrpFilter,
    label: t("frp.filter_all"),
    n: proxies.value.length,
  },
  {
    key: "online" as FrpFilter,
    label: t("frp.filter_online"),
    n: onlineCount.value,
  },
  {
    key: "offline" as FrpFilter,
    label: t("frp.filter_offline"),
    n: offlineCount.value,
  },
]);

const filteredProxies = computed(() => {
  if (filter.value === "online") {
    return proxies.value.filter((p) => p.enabled && p.online);
  }
  if (filter.value === "offline") {
    return proxies.value.filter((p) => !p.enabled || !p.online);
  }
  return proxies.value;
});

const displayedRows = computed(() => filteredProxies.value.length);
const totalRows = computed(() => proxies.value.length);

const serverMeta = computed(() => {
  const addr = snapshot.value.config.server_addr.trim();
  if (!addr) return t("frp.server_unset");
  const port = snapshot.value.config.server_port || 7000;
  return t("frp.server_meta", { server: `${addr}:${port}` });
});

const toolbarMeta = computed(
  () =>
    `${t("frp.show_count", { shown: displayedRows.value, total: totalRows.value })} · ${serverMeta.value}`,
);

function versionValue(raw: string): number {
  const parts = raw.trim().replace(/^v/, "").split(".");
  const [a = 0, b = 0, c = 0] = parts.map((p) => Number(p) || 0);
  return a * 1_000_000 + b * 1_000 + c;
}

function stampNow() {
  const now = new Date();
  lastRefreshAt.value = `${String(now.getHours()).padStart(2, "0")}:${String(
    now.getMinutes(),
  ).padStart(2, "0")}`;
}

function applySnapshot(next: FrpStatus) {
  snapshot.value = next;
  configForm.server_addr = next.config.server_addr || "";
  configForm.server_port = next.config.server_port || 7000;
  configForm.token = "";
  configForm.clear_token = false;
  configForm.tls_enable = next.config.tls_enable;
  configForm.transport = next.config.transport || "tcp";
  configForm.login_fail_exit = next.config.login_fail_exit;
  proxies.value = (next.config.proxies || []).map((p) => ({
    ...p,
    enabled: p.enabled !== false,
    online: Boolean(p.online),
  }));
}

async function load(showLoading = false) {
  if (showLoading) loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_frp());
    stampNow();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

function syncTopbar() {
  set_page_object(t("frp.crumb_parent"), "FRP 内网穿透");
  set_page_topbar({
    meta: [t("frp.topbar_note")],
    actions: [
      {
        key: "manage_apps",
        label: t("frp.manage_apps"),
        onClick: () => void router.push("/apps/manage"),
      },
    ],
  });
}

function buildConfigInput(nextProxies: FrpProxyView[]): FrpConfigInput {
  return {
    server_addr: configForm.server_addr.trim(),
    server_port: Number(configForm.server_port),
    clear_token: false,
    tls_enable: configForm.tls_enable,
    transport: configForm.transport,
    login_fail_exit: configForm.login_fail_exit,
    check_updates: snapshot.value.config.check_updates,
    proxies: nextProxies.map((p) => ({ ...p })),
  };
}

async function persistProxies(
  nextProxies: FrpProxyView[],
  okText: string,
): Promise<boolean> {
  busy.value = "proxy";
  try {
    applySnapshot(await save_frp_config(buildConfigInput(nextProxies)));
    stampNow();
    message.success(okText);
    return true;
  } catch (error) {
    notifyError(message, error);
    return false;
  } finally {
    busy.value = "";
  }
}

function openServer() {
  if (busy.value) return;
  if (!snapshot.value.supported) {
    message.warning(t("frp.unsupported"));
    return;
  }
  showServer.value = true;
}

async function saveConfig() {
  if (!canSave.value) {
    message.warning(t("frp.config_incomplete"));
    return;
  }
  if (busy.value) return;
  busy.value = "save";
  try {
    applySnapshot(
      await save_frp_config({
        ...buildConfigInput(proxies.value),
        token: configForm.token.trim() || undefined,
        clear_token: configForm.clear_token,
      }),
    );
    stampNow();
    message.success(t("frp.config_saved"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function toggleRunning() {
  if (busy.value) return;
  if (snapshot.value.running) {
    busy.value = "stop";
    try {
      applySnapshot(await stop_frp());
      stampNow();
      message.success(t("frp.stop_ok"));
    } catch (error) {
      notifyError(message, error);
    } finally {
      busy.value = "";
    }
  } else {
    busy.value = "start";
    try {
      applySnapshot(await start_frp());
      stampNow();
      message.success(t("frp.start_ok"));
    } catch (error) {
      notifyError(message, error);
    } finally {
      busy.value = "";
    }
  }
}

async function reconnect() {
  if (busy.value) return;
  if (!snapshot.value.installed) {
    message.warning(t("frp.install_hint"));
    return;
  }
  busy.value = "reconnect";
  try {
    applySnapshot(await reconnect_frp());
    stampNow();
    message.success(t("frp.reconnect_ok"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function copyClientConfig() {
  if (!snapshot.value.installed) {
    message.warning(t("frp.copy_empty"));
    return;
  }
  try {
    const config = await export_frp_config();
    await navigator.clipboard.writeText(config.content);
    message.success(t("frp.export_copied"));
  } catch {
    message.warning(t("frp.copy_failed"));
  }
}

function saveUpdateNotify(on: boolean) {
  notify.value = on;
  localStorage.setItem(NOTIFY_KEY, on ? "1" : "0");
  if (on && !hasUpdate.value) void checkReleases(true);
}

async function checkReleases(silent = false) {
  if (updateBusy.value) return;
  updateBusy.value = true;
  updateError.value = "";
  try {
    releaseInfo.value = await get_frp_releases();
    localStorage.setItem(CHECKED_KEY, String(Date.now()));
  } catch (error) {
    if (!silent) updateError.value = errorText(error);
  } finally {
    updateBusy.value = false;
  }
}

async function autoCheck() {
  if (!notify.value || !snapshot.value.installed) return;
  const last = Number(localStorage.getItem(CHECKED_KEY) || 0);
  if (Date.now() - last < CHECK_INTERVAL) {
    const cached = sessionStorage.getItem("ostium.frp.release.cache");
    if (cached) {
      try {
        releaseInfo.value = JSON.parse(cached);
      } catch {
        /* ignore */
      }
    }
    return;
  }
  await checkReleases(true);
  if (releaseInfo.value) {
    sessionStorage.setItem(
      "ostium.frp.release.cache",
      JSON.stringify(releaseInfo.value),
    );
  }
}

async function openUpdatePanel() {
  targetVersion.value = "";
  updateError.value = "";
  updateOpen.value = true;
  await checkReleases(false);
}

async function installVersion(version?: string) {
  const target = (version ?? targetVersion.value).trim().replace(/^v/, "");
  if (!target) {
    message.warning(t("frp.version_required"));
    return;
  }
  updateBusy.value = true;
  updateError.value = "";
  busy.value = "install";
  try {
    applySnapshot(await install_frp(target));
    message.success(t("frp.install_ok", { v: target }));
    updateOpen.value = false;
    await load(false);
    await checkReleases(true);
  } catch (error) {
    updateError.value = errorText(error);
  } finally {
    updateBusy.value = false;
    busy.value = "";
  }
}

function openProxy(index = -1) {
  if (busy.value) return;
  if (!snapshot.value.installed) {
    message.warning(t("frp.install_hint"));
    return;
  }
  proxyIndex.value = index;
  if (index >= 0) {
    Object.assign(proxyForm, proxies.value[index]);
  } else {
    Object.assign(proxyForm, {
      name: "",
      type: "tcp",
      local_ip: "127.0.0.1",
      local_port: 8080,
      remote_port: 6000,
      custom_domains: "",
      subdomain: "",
    });
  }
  showProxy.value = true;
}

function proxyError(): string {
  const name = proxyForm.name.trim();
  if (!name) return t("frp.proxy_name_required");
  if (
    proxies.value.some(
      (p, idx) => idx !== proxyIndex.value && p.name.trim() === name,
    )
  ) {
    return t("frp.proxy_name_duplicate");
  }
  if (!proxyForm.local_ip.trim()) return t("frp.proxy_local_required");
  if (
    Number(proxyForm.local_port) < 1 ||
    Number(proxyForm.local_port) > 65535
  ) {
    return t("frp.proxy_local_port_invalid");
  }
  if (
    proxyIsPortType.value &&
    (!proxyForm.remote_port ||
      proxyForm.remote_port < 1 ||
      proxyForm.remote_port > 65535)
  ) {
    return t("frp.proxy_remote_required");
  }
  if (
    proxyIsPortType.value &&
    proxies.value.some(
      (p, idx) =>
        idx !== proxyIndex.value &&
        (p.type === "tcp" || p.type === "udp") &&
        p.remote_port === proxyForm.remote_port,
    )
  ) {
    return t("frp.proxy_remote_duplicate");
  }
  if (
    !proxyIsPortType.value &&
    !proxyForm.custom_domains.trim() &&
    !proxyForm.subdomain.trim()
  ) {
    return t("frp.proxy_domain_required");
  }
  return "";
}

async function saveProxy() {
  const error = proxyError();
  if (error) {
    message.warning(error);
    return;
  }
  const current =
    proxyIndex.value >= 0 ? proxies.value[proxyIndex.value] : null;
  const next: FrpProxyView = {
    name: proxyForm.name.trim(),
    type: proxyForm.type,
    local_ip: proxyForm.local_ip.trim(),
    local_port: Number(proxyForm.local_port),
    remote_port: proxyIsPortType.value ? Number(proxyForm.remote_port) : null,
    custom_domains: proxyIsPortType.value
      ? ""
      : proxyForm.custom_domains.trim(),
    subdomain: proxyIsPortType.value ? "" : proxyForm.subdomain.trim(),
    enabled: current ? current.enabled !== false : true,
    online: current ? Boolean(current.online) : false,
  };
  const nextList = proxies.value.map((p) => ({ ...p }));
  if (proxyIndex.value >= 0) {
    nextList.splice(proxyIndex.value, 1, next);
  } else {
    nextList.push(next);
  }
  const ok = await persistProxies(
    nextList,
    proxyIndex.value >= 0 ? t("frp.config_saved") : t("frp.config_saved"),
  );
  if (ok) showProxy.value = false;
}

function openProxyAt(proxy: FrpProxyView) {
  const idx = proxies.value.findIndex((p) => p.name === proxy.name);
  if (idx >= 0) openProxy(idx);
}

async function enableProxy(proxy: FrpProxyView) {
  if (busy.value) return;
  const nextList = proxies.value.map((p) =>
    p.name === proxy.name ? { ...p, enabled: true } : { ...p },
  );
  await persistProxies(nextList, t("frp.enable_ok"));
}

async function toggleProxyEnabled() {
  const current = proxies.value[proxyIndex.value];
  if (!current) return;
  const target = !(current.enabled !== false);
  const nextList = proxies.value.map((p) =>
    p.name === current.name ? { ...p, enabled: target } : { ...p },
  );
  const ok = await persistProxies(
    nextList,
    target ? t("frp.enable_ok") : t("frp.disable_ok"),
  );
  if (ok) showProxy.value = false;
}

function removeProxy() {
  const current = proxies.value[proxyIndex.value];
  if (!current) return;
  dialog.warning({
    title: t("frp.delete_proxy_title"),
    content: t("frp.delete_proxy_confirm", { name: current.name }),
    positiveText: t("frp.delete"),
    negativeText: t("frp.cancel"),
    onPositiveClick: async () => {
      const nextList = proxies.value
        .filter((p) => p.name !== current.name)
        .map((p) => ({ ...p }));
      const ok = await persistProxies(nextList, t("frp.proxy_deleted"));
      if (ok) showProxy.value = false;
    },
  });
}

function proxyTarget(proxy: FrpProxyView): string {
  return `${proxy.local_ip}:${proxy.local_port}`;
}

function proxyRemote(proxy: FrpProxyView): string {
  if (proxy.type === "tcp" || proxy.type === "udp") {
    const addr = snapshot.value.config.server_addr.trim();
    const port = proxy.remote_port ?? "—";
    return addr ? `${addr}:${port}` : `—:${port}`;
  }
  const domains = proxy.custom_domains
    .split(",")
    .map((d) => d.trim())
    .filter(Boolean);
  const host = domains[0] || proxy.subdomain.trim() || "—";
  if (host === "—") return "—";
  return host.startsWith("http://") || host.startsWith("https://")
    ? host
    : `https://${host}`;
}

function proxyStatus(proxy: FrpProxyView): "online" | "disabled" | "offline" {
  if (proxy.enabled === false) return "disabled";
  if (proxy.online) return "online";
  return "offline";
}

function proxyStatusLabel(proxy: FrpProxyView): string {
  const status = proxyStatus(proxy);
  if (status === "online") return t("frp.status_online");
  if (status === "disabled") return t("frp.status_disabled");
  return t("frp.status_offline");
}

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  logsBody.value = "";
  try {
    const body = await get_frp_logs(160);
    logsBody.value = body.lines.trim() || t("frp.logs_empty");
  } catch (error) {
    logsBody.value = errorText(error);
  } finally {
    logsLoading.value = false;
  }
}

/* U3-F5 概念锚点：四段解释 + 路径条，生效值只报真读数。 */
const anchor_effective = computed(() => {
  if (!snapshot.value.supported) {
    return t("frp.anchor_effective_unsupported");
  }
  if (loading.value && !snapshot.value.installed) {
    return t("frp.anchor_effective_loading");
  }
  if (loadError.value && !snapshot.value.installed) {
    return t("frp.anchor_effective_unknown");
  }
  if (!snapshot.value.installed) {
    return t("frp.anchor_effective_not_installed");
  }
  const key = snapshot.value.running
    ? "frp.anchor_effective_running"
    : "frp.anchor_effective_stopped";
  return t(key, {
    proxies: proxies.value.length,
    server: snapshot.value.config.server_addr || "—",
    port: snapshot.value.config.server_port,
  });
});

const anchor_steps = computed(() => [
  { label: t("frp.anchor_step_service") },
  { label: t("frp.anchor_step_client"), active: true },
  { label: t("frp.anchor_step_server") },
  { label: t("frp.anchor_step_public") },
]);

onMounted(async () => {
  syncTopbar();
  await load(false);
  if (snapshot.value.installed) await autoCheck();
  pollTimer = window.setInterval(() => {
    if (!busy.value) void load(false);
  }, 15000);
});

onBeforeUnmount(() => {
  if (pollTimer !== null) window.clearInterval(pollTimer);
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page frp-page">
    <div class="pg-head frp-pg-head">
      <div>
        <h2 class="pg-title">{{ t("frp.title") }}</h2>
        <div class="pg-lede">{{ t("frp.lede") }}</div>
      </div>
      <PageFresh @refresh="load(true)" />
    </div>

    <n-alert v-if="loadError" type="error" class="frp-alert">
      <span>{{ t("frp.load_error", { err: loadError }) }}</span>
      <button type="button" class="frp-act" @click="load(true)">
        {{ t("frp.retry") }}
      </button>
    </n-alert>
    <n-alert v-if="!snapshot.supported" type="warning" class="frp-alert">
      {{ t("frp.unsupported") }}
    </n-alert>

    <div class="frp-panel">
      <div class="frp-panel__bar">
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
        <span class="frp-panel__sp"></span>
        <span class="frp-panel__meta">{{ toolbarMeta }}</span>
      </div>

      <div class="frp-thead">
        <span class="frp-c-name">{{ t("frp.col_name") }}</span>
        <span class="frp-c-type">{{ t("frp.col_type") }}</span>
        <span class="frp-c-local">{{ t("frp.col_local") }}</span>
        <span class="frp-c-remote">{{ t("frp.col_remote") }}</span>
        <span class="frp-c-status">{{ t("frp.col_status") }}</span>
        <span class="frp-c-act">{{ t("frp.col_actions") }}</span>
      </div>

      <div v-if="loading" class="frp-empty-state">
        <n-spin size="small" :description="t('common.loading')" />
      </div>
      <template v-else>
        <div
          v-for="proxy in filteredProxies"
          :key="proxy.name"
          class="frp-row"
          @click="openProxyAt(proxy)"
        >
          <span class="frp-c-name" :data-label="t('frp.col_name')">{{
            proxy.name
          }}</span>
          <span class="frp-c-type" :data-label="t('frp.col_type')">{{
            proxy.type.toUpperCase()
          }}</span>
          <span class="frp-c-local" :data-label="t('frp.col_local')">{{
            proxyTarget(proxy)
          }}</span>
          <span class="frp-c-remote" :data-label="t('frp.col_remote')">{{
            proxyRemote(proxy)
          }}</span>
          <span class="frp-c-status" :data-label="t('frp.col_status')">
            <i
              class="frp-dot"
              :class="{
                'is-ok': proxy.enabled && proxy.online,
                'is-warn': proxy.enabled && !proxy.online,
              }"
            ></i>
            {{ proxyStatusLabel(proxy) }}
          </span>
          <span class="frp-c-act" :data-label="t('frp.col_actions')">
            <button
              v-if="!proxy.enabled"
              type="button"
              class="frp-act"
              :disabled="busy === 'proxy'"
              @click.stop="enableProxy(proxy)"
            >
              {{ t("frp.enable") }}
            </button>
            <button
              v-else-if="!proxy.online"
              type="button"
              class="frp-act"
              :disabled="busy === 'reconnect'"
              @click.stop="reconnect"
            >
              {{ t("frp.reconnect") }}
            </button>
            <button
              v-else
              type="button"
              class="frp-act"
              @click.stop="openProxyAt(proxy)"
            >
              {{ t("frp.edit") }}
            </button>
          </span>
        </div>

        <div
          v-if="!snapshot.installed || filteredProxies.length === 0"
          class="frp-empty-state"
        >
          <template v-if="!snapshot.installed">
            <p>{{ t("frp.empty_uninstalled") }}</p>
            <button type="button" class="frp-act" @click="openUpdatePanel">
              {{ t("frp.install") }}
            </button>
          </template>
          <template v-else-if="proxies.length === 0">
            <p>{{ t("frp.empty") }}</p>
            <button type="button" class="frp-act" @click="openProxy()">
              {{ t("frp.add_proxy") }}
            </button>
          </template>
          <template v-else>
            <p>{{ t("frp.empty_filter") }}</p>
          </template>
        </div>
      </template>

      <div class="frp-panel__foot">
        <span>{{
          t("frp.show_count", { shown: displayedRows, total: totalRows })
        }}</span>
        <span>{{
          t("frp.recent_update", { time: lastRefreshAt || "—" })
        }}</span>
        <span class="frp-panel__sp"></span>
        <button
          v-if="!snapshot.installed"
          type="button"
          class="frp-act"
          @click="openUpdatePanel"
        >
          {{ t("frp.install") }}
        </button>
        <template v-else>
          <button type="button" class="frp-act" @click="openServer">
            {{ t("frp.settings") }}
          </button>
          <button type="button" class="frp-act" @click="openProxy()">
            {{ t("frp.add_proxy") }}
          </button>
          <button type="button" class="frp-act" @click="copyClientConfig">
            {{ t("frp.copy_client") }}
          </button>
          <button
            type="button"
            class="frp-act"
            :disabled="busy === 'reconnect'"
            @click="reconnect"
          >
            {{ t("frp.reconnect") }}
          </button>
        </template>
        <span>{{ t("frp.action_right") }}</span>
      </div>
    </div>

    <div class="frp-notes">
      <div class="frp-notes__head">
        <span class="t">{{ t("frp.edge_title") }}</span>
        <span class="s">{{ t("frp.edge_sub") }}</span>
      </div>
      <div class="frp-notes__grid">
        <div class="frp-note">
          <b>{{ t("frp.edge_entry_t") }}</b>
          <p>{{ t("frp.edge_entry_b") }}</p>
        </div>
        <div class="frp-note">
          <b>{{ t("frp.edge_act_t") }}</b>
          <p>{{ t("frp.edge_act_b") }}</p>
        </div>
        <div class="frp-note">
          <b>{{ t("frp.edge_edge_t") }}</b>
          <p>{{ t("frp.edge_edge_b") }}</p>
        </div>
      </div>
    </div>

    <n-drawer
      v-model:show="showServer"
      placement="right"
      width="min(440px, 100vw)"
    >
      <n-drawer-content :title="t('frp.client_title')" closable>
        <div class="frp-form">
          <ConceptAnchor
            :what="t('frp.anchor_what')"
            :layer="t('frp.anchor_layer')"
            :impact="t('frp.anchor_impact')"
            :effective="anchor_effective"
            :steps="anchor_steps"
          />
          <div class="frp-status-line">
            <i
              class="frp-dot"
              :class="{
                'is-ok': snapshot.running,
                'is-warn': snapshot.installed && !snapshot.running,
              }"
            ></i>
            <span>{{ statusText }}</span>
            <span v-if="snapshot.installed" class="frp-sub">
              · v{{ currentLabel }}
            </span>
          </div>
          <label class="frp-field">
            <span>{{ t("frp.field_server_addr") }}</span>
            <n-input
              v-model:value="configForm.server_addr"
              placeholder="frps.example.com"
              :disabled="!snapshot.installed"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.field_server_port") }}</span>
            <n-input-number
              v-model:value="configForm.server_port"
              :min="1"
              :max="65535"
              :show-button="false"
              :disabled="!snapshot.installed"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.field_token") }}</span>
            <n-input
              v-model:value="configForm.token"
              type="password"
              show-password-on="click"
              :placeholder="
                snapshot.config.has_token
                  ? t('frp.token_saved')
                  : t('frp.token_ph')
              "
              :disabled="!snapshot.installed"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.field_transport") }}</span>
            <n-select
              v-model:value="configForm.transport"
              :options="transportOptions"
              :disabled="!snapshot.installed"
            />
          </label>
          <div class="form-switch-row">
            <span class="form-switch-title">{{ t("frp.field_tls") }}</span>
            <n-switch
              v-model:value="configForm.tls_enable"
              :disabled="!snapshot.installed"
            />
          </div>
          <div class="form-switch-row">
            <span class="form-switch-title">{{
              t("frp.field_clear_token")
            }}</span>
            <n-switch
              v-model:value="configForm.clear_token"
              :disabled="!snapshot.installed || !snapshot.config.has_token"
            />
          </div>
          <div class="form-switch-row">
            <span class="form-switch-title">{{
              t("frp.field_login_fail_exit")
            }}</span>
            <n-switch
              v-model:value="configForm.login_fail_exit"
              :disabled="!snapshot.installed"
            />
          </div>
          <div class="frp-form-note">{{ t("frp.conf_hint") }}</div>
          <div class="frp-form-acts">
            <button
              type="button"
              class="frp-act"
              :disabled="updateBusy"
              @click="openUpdatePanel"
            >
              {{ checkUpdateText }}
            </button>
            <button type="button" class="frp-act" @click="openLogs">
              {{ t("frp.logs_open") }}
            </button>
          </div>
        </div>
        <template #footer>
          <div class="frp-drawer-actions">
            <n-button
              v-if="snapshot.installed"
              size="small"
              :type="snapshot.running ? 'default' : 'primary'"
              :loading="busy === 'start' || busy === 'stop'"
              @click="toggleRunning"
            >
              {{ snapshot.running ? t("frp.stop") : t("frp.start") }}
            </n-button>
            <span class="frp-panel__sp"></span>
            <n-button size="small" @click="showServer = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :disabled="!canSave"
              :loading="busy === 'save'"
              @click="saveConfig"
            >
              {{ t("common.save") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-drawer
      v-model:show="showProxy"
      placement="right"
      width="min(480px, 100vw)"
    >
      <n-drawer-content
        :title="proxyIndex >= 0 ? t('frp.edit_proxy') : t('frp.add_proxy')"
        closable
      >
        <div class="frp-form">
          <label class="frp-field">
            <span>{{ t("frp.proxy_name") }}</span>
            <n-input
              v-model:value="proxyForm.name"
              :placeholder="t('frp.proxy_name_ph')"
              maxlength="64"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.proxy_type") }}</span>
            <n-select
              v-model:value="proxyForm.type"
              :options="proxyTypeOptions"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.proxy_local_ip") }}</span>
            <n-input
              v-model:value="proxyForm.local_ip"
              placeholder="127.0.0.1"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.proxy_local_port") }}</span>
            <n-input-number
              v-model:value="proxyForm.local_port"
              :min="1"
              :max="65535"
              :show-button="false"
            />
          </label>
          <label v-if="proxyIsPortType" class="frp-field">
            <span>{{ t("frp.proxy_remote_port") }}</span>
            <n-input-number
              v-model:value="proxyForm.remote_port"
              :min="1"
              :max="65535"
              :show-button="false"
            />
          </label>
          <template v-else>
            <label class="frp-field">
              <span>{{ t("frp.proxy_domains") }}</span>
              <n-input
                v-model:value="proxyForm.custom_domains"
                placeholder="a.example.com, b.example.com"
              />
            </label>
            <label class="frp-field">
              <span>{{ t("frp.proxy_subdomain") }}</span>
              <n-input v-model:value="proxyForm.subdomain" placeholder="demo" />
            </label>
          </template>
          <div class="frp-form-note">
            {{
              proxyIsPortType
                ? t("frp.proxy_port_hint")
                : t("frp.proxy_http_hint")
            }}
          </div>
        </div>
        <template #footer>
          <div class="frp-drawer-actions">
            <template v-if="proxyIndex >= 0">
              <n-button
                size="small"
                :loading="busy === 'proxy'"
                @click="toggleProxyEnabled"
              >
                {{
                  proxies[proxyIndex]?.enabled
                    ? t("frp.disable")
                    : t("frp.enable")
                }}
              </n-button>
              <n-button size="small" type="error" @click="removeProxy">
                {{ t("frp.delete") }}
              </n-button>
            </template>
            <span class="frp-panel__sp"></span>
            <n-button size="small" @click="showProxy = false">
              {{ t("common.cancel") }}
            </n-button>
            <n-button
              size="small"
              type="primary"
              :loading="busy === 'proxy'"
              @click="saveProxy"
            >
              {{ t("frp.save_proxy") }}
            </n-button>
          </div>
        </template>
      </n-drawer-content>
    </n-drawer>

    <n-modal
      v-model:show="updateOpen"
      preset="card"
      :title="t('frp.update_title')"
      style="width: 560px"
    >
      <div class="frp-panel-view">
        <div class="frp-panel-row">
          <span>{{ t("frp.panel_current") }}</span>
          <strong>{{
            snapshot.current_version
              ? `v${snapshot.current_version}`
              : t("frp.version_unknown")
          }}</strong>
        </div>
        <div class="frp-panel-row">
          <span>{{ t("frp.panel_latest") }}</span>
          <strong>{{
            releaseInfo?.latest ? `v${releaseInfo.latest}` : "—"
          }}</strong>
        </div>
        <div class="frp-panel-row">
          <span>{{ t("frp.panel_source") }}</span>
          <strong>{{ releaseInfo?.source || "—" }}</strong>
        </div>
        <div class="frp-panel-row frp-panel-stack">
          <span>{{ t("frp.panel_target") }}</span>
          <n-input
            v-model:value="targetVersion"
            :placeholder="releaseInfo?.latest || '0.72.1'"
          />
        </div>
        <div class="frp-version-chips">
          <n-button
            v-for="chip in versionChips"
            :key="chip.value"
            size="tiny"
            quaternary
            @click="targetVersion = chip.value"
          >
            {{ chip.label }}
          </n-button>
        </div>
        <div class="frp-panel-row">
          <span>{{ t("frp.panel_notify") }}</span>
          <n-switch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="frp-panel-note">{{ t("frp.panel_note") }}</p>
        <div v-if="updateError" class="frp-alert">{{ updateError }}</div>
      </div>
      <div class="frp-modal-foot">
        <span class="frp-foot-hint">{{ t("frp.panel_hint") }}</span>
        <div class="frp-modal-actions">
          <n-button @click="updateOpen = false">{{ t("frp.cancel") }}</n-button>
          <n-button
            v-if="releaseInfo?.latest"
            :loading="updateBusy"
            :disabled="updateBusy"
            @click="installVersion(releaseInfo.latest)"
          >
            {{ t("frp.install_latest", { v: releaseInfo.latest }) }}
          </n-button>
          <n-button
            type="primary"
            :loading="updateBusy"
            :disabled="updateBusy || !targetVersion.trim()"
            @click="installVersion()"
          >
            {{ t("frp.install_target") }}
          </n-button>
        </div>
      </div>
    </n-modal>

    <n-modal
      v-model:show="logsOpen"
      preset="card"
      :title="t('frp.logs_title')"
      style="width: 760px"
    >
      <pre class="frp-logs">{{
        logsLoading ? t("frp.logs_loading") : logsBody
      }}</pre>
      <div class="frp-modal-foot">
        <span class="frp-foot-hint">{{ t("frp.logs_hint") }}</span>
        <n-button @click="logsOpen = false">{{ t("frp.close") }}</n-button>
      </div>
    </n-modal>
  </div>
</template>

<style scoped>
.frp-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}
.frp-alert {
  display: flex;
  align-items: center;
  gap: 12px;
}
.frp-panel {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
}
.frp-panel__bar {
  flex: 0 0 58px;
  height: 58px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.frp-panel__sp {
  flex: 1;
}
.frp-panel__meta {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.frp-thead,
.frp-row {
  display: grid;
  grid-template-columns: 220px 130px 260px 260px 150px minmax(0, 1fr);
  align-items: center;
  padding: 0 20px;
  min-width: 0;
}
.frp-thead {
  flex: 0 0 36px;
  height: 36px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.frp-row {
  min-height: 100px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  cursor: pointer;
}
.frp-row:hover {
  background: var(--v0-hover, #f7f9fc);
}
.frp-thead > span,
.frp-row > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding-right: 12px;
}
.frp-c-type {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
}
.frp-c-local,
.frp-c-remote {
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
}
.frp-c-status {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
}
.frp-c-act {
  text-align: left;
}
.frp-act {
  border: 0;
  background: none;
  padding: 0;
  font: inherit;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  text-decoration: none;
  white-space: nowrap;
}
.frp-act:hover:not(:disabled) {
  text-decoration: underline;
}
.frp-act:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
}
.frp-panel__foot {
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
.frp-empty-state {
  padding: 32px 20px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
  display: flex;
  align-items: center;
  gap: 12px;
}
.frp-empty-state p {
  margin: 0;
}
.frp-notes {
  flex: 0 0 auto;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
  padding: 12px 20px 16px;
}
.frp-notes__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 12px;
}
.frp-notes__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}
.frp-notes__head .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.frp-notes__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.frp-note {
  min-height: 132px;
  padding: 12px 16px;
  border: 1px solid #f1e1cf;
  border-radius: 10px;
  background: #fbf3e9;
  color: #7c4a24;
  font-size: 12px;
  line-height: 1.7;
}
.frp-note b {
  display: block;
  font-size: 13px;
  font-weight: 650;
  color: #8a4b22;
  margin-bottom: 4px;
}
.frp-note p {
  margin: 0;
}
.frp-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 8px;
  background: var(--v0-faint, #98a1ad);
}
.frp-dot.is-ok {
  background: #16a34a;
}
.frp-dot.is-warn {
  background: #d97706;
}
.frp-status-line {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--v0-txt, #161b23);
  font-size: 13px;
}
.frp-sub {
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.frp-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.frp-field {
  display: grid;
  grid-template-columns: 96px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
}
.frp-field > span {
  color: var(--v0-mut, #6a7480);
  font-size: 12px;
}
.frp-form-note {
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
  line-height: 18px;
}
.frp-form-acts {
  display: flex;
  align-items: center;
  gap: 16px;
}
.frp-drawer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}
.frp-panel-view {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.frp-panel-row {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
}
.frp-panel-row > span {
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.frp-panel-row strong {
  color: var(--v0-txt, #161b23);
  font-size: 13px;
  font-weight: 500;
}
.frp-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  padding-left: 172px;
}
.frp-panel-note {
  margin: 0;
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
  line-height: 18px;
}
.frp-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
}
.frp-foot-hint {
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
  line-height: 18px;
}
.frp-modal-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}
.frp-logs {
  max-height: 420px;
  margin: 0;
  padding: 12px;
  overflow: auto;
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 10px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-txt, #161b23);
  font-family: var(--hig-font-mono, "Fira Code", monospace);
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}
@media (min-width: 1920px) {
  .frp-page > .frp-pg-head {
    display: none !important;
  }
  .frp-page > .frp-panel {
    flex: 1 1 0 !important;
    min-height: 0 !important;
  }
  .pg-page.frp-page {
    flex: 1 1 auto;
    height: 100%;
    overflow: hidden;
  }
}
@media (max-width: 1519px) {
  .pg-page.frp-page {
    flex: 0 0 auto;
    height: auto;
  }
  .frp-panel {
    overflow-x: auto;
  }
  .frp-thead,
  .frp-row {
    min-width: 1080px;
  }
}
@media (max-width: 1100px) {
  .frp-thead {
    display: none;
  }
  .frp-panel {
    overflow: visible;
  }
  .frp-row {
    min-width: 0;
    min-height: 0;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "name act"
      "type type"
      "local local"
      "remote remote"
      "status status";
    gap: 4px 12px;
    padding: 12px 16px;
  }
  .frp-row > span {
    overflow: visible;
    text-overflow: clip;
    white-space: normal;
    word-break: break-all;
    padding-right: 0;
  }
  .frp-row > span::before {
    content: attr(data-label) " ";
    color: var(--v0-faint, #98a1ad);
    font-family: inherit;
    font-size: 12px;
  }
  .frp-c-name {
    grid-area: name;
  }
  .frp-c-name::before {
    content: none !important;
  }
  .frp-c-type {
    grid-area: type;
  }
  .frp-c-local {
    grid-area: local;
  }
  .frp-c-remote {
    grid-area: remote;
  }
  .frp-c-status {
    grid-area: status;
  }
  .frp-c-act {
    grid-area: act;
    justify-self: end;
  }
  .frp-c-act::before {
    content: none !important;
  }
  .frp-notes__grid {
    grid-template-columns: 1fr;
  }
  .frp-panel__bar {
    flex: 0 0 auto;
    height: auto;
    min-height: 58px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
  .frp-panel__foot {
    flex: 0 0 auto;
    height: auto;
    min-height: 42px;
    flex-wrap: wrap;
    padding: 8px 16px;
  }
  .frp-version-chips {
    padding-left: 0;
  }
}
</style>
