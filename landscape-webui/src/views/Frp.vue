<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  get_frp,
  get_frp_logs,
  get_frp_panel_hint,
  get_frp_releases,
  install_frp,
  save_frp_config,
  start_frp,
  stop_frp,
  type FrpProxyView,
  type FrpReleaseInfo,
  type FrpStatus,
} from "@/api/systemFrp";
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
const configForm = reactive({
  server_addr: "",
  server_port: 7000,
  token: "",
  clear_token: false,
  tls_enable: true,
  transport: "tcp",
  login_fail_exit: false,
});
const proxies = ref<FrpProxyView[]>([]);

/* T2 清单（N18b）：代理 5 列单行档 —— 名称/类型/本地/远端/操作。
 * 远端后面还有面板地址那种长串，列里省略、悬停给全量，不横向撑表。 */
const proxy_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("frp.col_name"), w: "minmax(0,1.3fr)" },
  { key: "type", label: t("frp.col_type"), w: "120px" },
  { key: "local", label: t("frp.col_local"), w: "minmax(0,1.4fr)" },
  { key: "remote", label: t("frp.col_remote"), w: "minmax(0,1.4fr)" },
  { key: "ops", label: t("frp.col_actions"), w: "132px", align: "right" },
]);
const panelHint = ref("");

const notify = ref(localStorage.getItem(NOTIFY_KEY) !== "0");
const updateOpen = ref(false);
const updateBusy = ref(false);
const updateError = ref("");
const releaseInfo = ref<FrpReleaseInfo | null>(null);
const targetVersion = ref("");

const proxyOpen = ref(false);
const proxyIndex = ref(-1);
const proxyForm = reactive({
  name: "",
  type: "tcp",
  local_ip: "127.0.0.1",
  local_port: 8080,
  remote_port: 6000 as number | null,
  custom_domains: "",
  subdomain: "",
});

const logsOpen = ref(false);
const logsBody = ref("");
const logsLoading = ref(false);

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

function versionValue(raw: string): number {
  const parts = raw.trim().replace(/^v/, "").split(".");
  const [a = 0, b = 0, c = 0] = parts.map((p) => Number(p) || 0);
  return a * 1_000_000 + b * 1_000 + c;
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
  proxies.value = next.config.proxies.map((p) => ({ ...p }));
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_frp());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(name: string, action: () => Promise<FrpStatus>) {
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
    await refresh();
    await checkReleases(true);
  } catch (error) {
    updateError.value = errorText(error);
  } finally {
    updateBusy.value = false;
    busy.value = "";
  }
}

async function saveConfig() {
  if (!canSave.value) {
    message.warning(t("frp.config_incomplete"));
    return;
  }
  await run("save", () =>
    save_frp_config({
      server_addr: configForm.server_addr.trim(),
      server_port: Number(configForm.server_port),
      token: configForm.token.trim() || undefined,
      clear_token: configForm.clear_token,
      tls_enable: configForm.tls_enable,
      transport: configForm.transport,
      login_fail_exit: configForm.login_fail_exit,
      check_updates: notify.value,
      proxies: proxies.value.map((p) => ({ ...p })),
    }),
  );
  message.success(t("frp.config_saved"));
}

async function toggleRunning() {
  if (snapshot.value.running) {
    await run("stop", stop_frp);
    message.success(t("frp.stop_ok"));
  } else {
    await run("start", start_frp);
    message.success(t("frp.start_ok"));
  }
}

function openProxy(index = -1) {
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
  proxyOpen.value = true;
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

function saveProxy() {
  const error = proxyError();
  if (error) {
    message.warning(error);
    return;
  }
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
  };
  if (proxyIndex.value >= 0) {
    proxies.value.splice(proxyIndex.value, 1, next);
  } else {
    proxies.value.push(next);
  }
  proxyOpen.value = false;
}

function removeProxy(index: number) {
  const proxy = proxies.value[index];
  dialog.warning({
    title: t("frp.delete_proxy_title"),
    content: t("frp.delete_proxy_confirm", { name: proxy.name }),
    positiveText: t("frp.delete"),
    negativeText: t("frp.cancel"),
    onPositiveClick: () => {
      proxies.value.splice(index, 1);
    },
  });
}

function proxyTarget(proxy: FrpProxyView): string {
  return `${proxy.local_ip}:${proxy.local_port}`;
}

function proxyRemote(proxy: FrpProxyView): string {
  if (proxy.type === "tcp" || proxy.type === "udp")
    return proxy.remote_port ? String(proxy.remote_port) : "—";
  if (proxy.custom_domains) return proxy.custom_domains;
  return proxy.subdomain || "—";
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

async function loadPanelHint() {
  try {
    const hint = await get_frp_panel_hint();
    panelHint.value = hint.exposed ? hint.hint : "";
  } catch {
    panelHint.value = "";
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
  await refresh();
  if (snapshot.value.installed) {
    await autoCheck();
    await loadPanelHint();
  }
});
</script>

<template>
  <div class="pg-page frp-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("frp.title") }}</h1>
        <div class="pg-lede">{{ t("frp.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <ConceptAnchor
      :what="t('frp.anchor_what')"
      :layer="t('frp.anchor_layer')"
      :impact="t('frp.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="loadError" class="frp-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="frp-alert">
      {{ t("frp.unsupported") }}
    </div>

    <div class="frp-grid">
      <section class="pg-card frp-status">
        <div class="frp-status-main">
          <span class="frp-dot" :class="{ on: snapshot.running }"></span>
          <div>
            <strong>{{ statusText }}</strong>
            <div class="frp-sub">
              <template v-if="snapshot.installed">
                v{{ currentLabel }} ·
                {{ t("frp.unit_short", { unit: snapshot.unit }) }}
                <span v-if="!snapshot.enabled">
                  · {{ t("frp.not_enabled") }}</span
                >
              </template>
              <template v-else>{{ t("frp.install_hint") }}</template>
            </div>
          </div>
        </div>

        <div class="frp-status-actions">
          <NButton
            v-if="!snapshot.installed"
            type="primary"
            :loading="busy === 'install'"
            @click="openUpdatePanel"
          >
            {{ t("frp.install") }}
          </NButton>
          <template v-else>
            <NButton
              :type="snapshot.running ? 'default' : 'primary'"
              :loading="busy === 'start' || busy === 'stop'"
              @click="toggleRunning"
            >
              {{ snapshot.running ? t("frp.stop") : t("frp.start") }}
            </NButton>
            <!-- 更新是"顺手看一眼"的动作，有新版只在文字上体现（检验更新 v0.63.0），
                 不升成主色：页里主按钮只留服务启停与配置保存各一个（C3）。 -->
            <NButton
              :loading="updateBusy"
              :disabled="updateBusy"
              @click="openUpdatePanel"
            >
              {{ checkUpdateText }}
            </NButton>
            <NButton quaternary @click="openLogs">
              {{ t("frp.logs") }}
            </NButton>
          </template>
        </div>
      </section>

      <section class="pg-card frp-server">
        <div class="frp-card-head">
          <div>
            <strong>{{ t("frp.server_title") }}</strong>
            <span class="frp-sub">{{ t("frp.server_desc") }}</span>
          </div>
        </div>

        <div class="frp-form">
          <div class="frp-form-row">
            <label class="frp-field">
              <span>{{ t("frp.field_server_addr") }}</span>
              <NInput
                v-model:value="configForm.server_addr"
                placeholder="frps.example.com"
                :disabled="!snapshot.installed"
              />
            </label>
            <label class="frp-field">
              <span>{{ t("frp.field_server_port") }}</span>
              <NInputNumber
                v-model:value="configForm.server_port"
                :min="1"
                :max="65535"
                :show-button="false"
                :disabled="!snapshot.installed"
              />
            </label>
          </div>

          <div class="frp-form-row">
            <label class="frp-field">
              <span>{{ t("frp.field_token") }}</span>
              <NInput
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
              <NSelect
                v-model:value="configForm.transport"
                :options="transportOptions"
                :disabled="!snapshot.installed"
              />
            </label>
          </div>

          <div class="frp-switch-row">
            <div class="frp-switch-field">
              <span>{{ t("frp.field_tls") }}</span>
              <NSwitch
                v-model:value="configForm.tls_enable"
                :disabled="!snapshot.installed"
              />
            </div>
            <div class="frp-switch-field">
              <span>{{ t("frp.field_clear_token") }}</span>
              <NSwitch
                v-model:value="configForm.clear_token"
                :disabled="!snapshot.installed || !snapshot.config.has_token"
              />
            </div>
            <div class="frp-switch-field">
              <span>{{ t("frp.field_login_fail_exit") }}</span>
              <NSwitch
                v-model:value="configForm.login_fail_exit"
                :disabled="!snapshot.installed"
              />
            </div>
          </div>
        </div>

        <div class="frp-card-foot">
          <span class="frp-foot-hint">{{ t("frp.conf_hint") }}</span>
          <NButton
            type="primary"
            :disabled="!canSave"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("frp.save") }}
          </NButton>
        </div>
      </section>

      <div class="pg-sec pg-sec--list">
        <div class="pg-sec__head">
          {{ t("frp.proxies_title") }}
          <span class="pg-note">{{
            t("frp.proxies_desc", { n: proxies.length })
          }}</span>
          <button
            class="list-act frp-sec-act"
            :disabled="!snapshot.installed"
            @click="openProxy()"
          >
            {{ t("frp.add_proxy") }}
          </button>
        </div>

        <ListTable
          class="list-grow"
          :loading="loading"
          :cols="proxy_cols"
          :rows="proxies"
          density="line"
          :row-key="(proxy: FrpProxyView) => proxy.name"
          :empty-title="
            snapshot.installed
              ? t('frp.proxy_empty')
              : t('frp.proxy_empty_uninstalled')
          "
        >
          <template #cell-name="{ row }">
            <span class="frp-proxy-name">{{ row.name }}</span>
          </template>
          <template #cell-type="{ row }">
            <span class="frp-type">{{ row.type }}</span>
          </template>
          <template #cell-local="{ row }">
            <span class="frp-mono">{{ proxyTarget(row) }}</span>
          </template>
          <template #cell-remote="{ row }">
            <span class="frp-mono frp-ellipsis" :title="proxyRemote(row)">{{
              proxyRemote(row)
            }}</span>
          </template>
          <template #cell-ops="{ row, index }">
            <div class="frp-row-acts">
              <button class="list-act" @click.stop="openProxy(index)">
                {{ t("frp.edit") }}
              </button>
              <button
                class="list-act is-muted"
                @click.stop="removeProxy(index)"
              >
                {{ t("frp.delete") }}
              </button>
            </div>
          </template>
        </ListTable>
      </div>
      <div v-if="panelHint" class="frp-hint-bar">{{ panelHint }}</div>
    </div>

    <NModal
      v-model:show="updateOpen"
      preset="card"
      :title="t('frp.update_title')"
      style="width: 560px"
    >
      <div class="frp-panel">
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
          <NInput
            v-model:value="targetVersion"
            :placeholder="releaseInfo?.latest || '0.72.1'"
          />
        </div>
        <div class="frp-version-chips">
          <NButton
            v-for="chip in versionChips"
            :key="chip.value"
            size="tiny"
            quaternary
            @click="targetVersion = chip.value"
          >
            {{ chip.label }}
          </NButton>
        </div>
        <div class="frp-panel-row">
          <span>{{ t("frp.panel_notify") }}</span>
          <NSwitch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="frp-panel-note">{{ t("frp.panel_note") }}</p>
        <div v-if="updateError" class="frp-alert">{{ updateError }}</div>
      </div>
      <div class="frp-modal-foot">
        <span class="frp-foot-hint">{{ t("frp.panel_hint") }}</span>
        <div class="frp-modal-actions">
          <NButton @click="updateOpen = false">{{ t("frp.cancel") }}</NButton>
          <NButton
            v-if="releaseInfo?.latest"
            :loading="updateBusy"
            @click="installVersion(releaseInfo.latest)"
          >
            {{ t("frp.install_latest", { v: releaseInfo.latest }) }}
          </NButton>
          <NButton
            type="primary"
            :loading="updateBusy"
            :disabled="!targetVersion.trim()"
            @click="installVersion()"
          >
            {{ t("frp.install_target") }}
          </NButton>
        </div>
      </div>
    </NModal>

    <NModal
      v-model:show="proxyOpen"
      preset="card"
      :title="proxyIndex >= 0 ? t('frp.edit_proxy') : t('frp.add_proxy')"
      style="width: 560px"
    >
      <div class="frp-proxy-form">
        <div class="frp-form-row">
          <label class="frp-field">
            <span>{{ t("frp.proxy_name") }}</span>
            <NInput
              v-model:value="proxyForm.name"
              :placeholder="t('frp.proxy_name_ph')"
              maxlength="64"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.proxy_type") }}</span>
            <NSelect
              v-model:value="proxyForm.type"
              :options="proxyTypeOptions"
            />
          </label>
        </div>
        <div class="frp-form-row">
          <label class="frp-field">
            <span>{{ t("frp.proxy_local_ip") }}</span>
            <NInput
              v-model:value="proxyForm.local_ip"
              placeholder="127.0.0.1"
            />
          </label>
          <label class="frp-field">
            <span>{{ t("frp.proxy_local_port") }}</span>
            <NInputNumber
              v-model:value="proxyForm.local_port"
              :min="1"
              :max="65535"
              :show-button="false"
            />
          </label>
        </div>
        <label v-if="proxyIsPortType" class="frp-field frp-field-wide">
          <span>{{ t("frp.proxy_remote_port") }}</span>
          <NInputNumber
            v-model:value="proxyForm.remote_port"
            :min="1"
            :max="65535"
            :show-button="false"
          />
        </label>
        <template v-else>
          <label class="frp-field frp-field-wide">
            <span>{{ t("frp.proxy_domains") }}</span>
            <NInput
              v-model:value="proxyForm.custom_domains"
              placeholder="a.example.com, b.example.com"
            />
          </label>
          <label class="frp-field frp-field-wide">
            <span>{{ t("frp.proxy_subdomain") }}</span>
            <NInput v-model:value="proxyForm.subdomain" placeholder="demo" />
          </label>
        </template>
      </div>
      <div class="frp-modal-foot">
        <span class="frp-foot-hint">
          {{
            proxyIsPortType
              ? t("frp.proxy_port_hint")
              : t("frp.proxy_http_hint")
          }}
        </span>
        <div class="frp-modal-actions">
          <NButton @click="proxyOpen = false">{{ t("frp.cancel") }}</NButton>
          <NButton type="primary" @click="saveProxy">
            {{ t("frp.save_proxy") }}
          </NButton>
        </div>
      </div>
    </NModal>

    <NModal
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
        <NButton @click="logsOpen = false">{{ t("frp.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.frp-alert {
  padding: 10px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

/* 三段原都占满 12 列（纵向堆叠），改 flex 列：配置卡按内容高、代理清单吃满剩余页高。 */
/* 高度链：hig.css 有 `.pg-page > * { flex: 0 0 auto }`，只写 .frp-grid 的 flex 会被压回，
 * 清单段就只能按内容收（2560 实测剩 500 空白）。否定值必须同前缀同特异性。 */
html[data-skin="hig"] .pg-page > .frp-grid {
  flex: 1 1 auto;
  min-height: 0;
}

.frp-grid {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1 1 auto;
  min-height: 0;
}

/* 状态卡与配置卡按内容高，不随 .frp-grid 的剩余高被压扁（hig 皮肤 .pg-card 有 overflow:hidden，
 * 压扁就直接把「安装 frpc / 保存配置」裁掉）；只有代理清单段吃剩余高度并在表内滚动。 */
.frp-grid > .frp-status,
.frp-grid > .frp-server {
  flex: 0 0 auto;
}

.frp-sec-act {
  margin-left: auto;
}

.frp-mono {
  font-family: ui-monospace, "Fira Code", "SFMono-Regular", monospace;
  font-size: 12.5px;
}

.frp-ellipsis {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.frp-row-acts {
  display: flex;
  justify-content: flex-end;
  gap: 16px;
}

.frp-status,
.frp-server,
.frp-proxies {
  grid-column: span 12;
}

.frp-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 18px 20px;
}

.frp-status-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.frp-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--hig-text3);
}

.frp-dot.on {
  background: var(--hig-ok);
}

.frp-status-main strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.frp-status-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}

.frp-sub {
  display: block;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-weight: 400;
}

.frp-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}

.frp-card-head strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.frp-proxies-head {
  align-items: center;
}

.frp-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.frp-form-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 24px;
}

.frp-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  min-width: 0;
}

.frp-field > span {
  padding-right: 12px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-field-wide {
  width: 100%;
}

.frp-switch-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 24px;
}

.frp-switch-field {
  display: grid;
  grid-template-columns: 160px max-content;
  align-items: center;
  justify-content: start;
}

.frp-switch-field > span {
  padding-right: 12px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-card-foot,
.frp-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
}

.frp-foot-hint {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-modal-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}

.frp-table-wrap {
  overflow-x: auto;
}

.frp-table {
  width: 100%;
  min-width: 660px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}

.frp-table th {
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

.frp-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  vertical-align: middle;
}

.frp-table tbody tr:last-child td {
  border-bottom: none;
}

.frp-table th:nth-child(1) {
  width: 26%;
}

.frp-table th:nth-child(2) {
  width: 12%;
}

.frp-table th:nth-child(3) {
  width: 24%;
}

.frp-table th:nth-child(4) {
  width: 24%;
}

.frp-col-actions {
  width: 14%;
  text-align: right;
  white-space: nowrap;
}

.frp-table .mono {
  overflow: hidden;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.frp-proxy-name {
  color: var(--hig-text1);
}

.frp-type {
  color: var(--hig-text3);
  font-size: 12px;
  text-transform: uppercase;
}

.frp-empty {
  padding: 18px 12px !important;
  color: var(--hig-text3) !important;
  text-align: center;
}

.frp-hint-bar {
  margin-top: 12px;
  padding: 8px 12px;
  border-radius: 8px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-panel {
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
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-panel-row strong {
  color: var(--hig-text1);
  font-size: 13px;
  font-weight: 500;
}

.frp-panel-stack {
  grid-template-columns: 160px minmax(0, 1fr);
}

.frp-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  padding-left: 172px;
}

.frp-panel-note {
  margin: 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.frp-proxy-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.frp-logs {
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
  .frp-form-row,
  .frp-switch-row {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .frp-status {
    align-items: flex-start;
    flex-wrap: wrap;
  }

  .frp-status-actions {
    flex-wrap: wrap;
  }
}

@media (max-width: 900px) {
  .frp-table {
    min-width: 620px;
  }

  .frp-version-chips {
    padding-left: 0;
  }
}
</style>
