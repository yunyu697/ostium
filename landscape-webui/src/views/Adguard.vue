<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_adguard,
  get_adguard_logs,
  get_adguard_releases,
  install_adguard,
  start_adguard,
  stop_adguard,
  uninstall_adguard,
  type AdguardReleases,
  type AdguardStatus,
} from "@/api/platformAdguard";
import { get_portal_ticket } from "@/api/portal";
import { computed, onMounted, ref } from "vue";
import {
  NButton,
  NInput,
  NModal,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const NOTIFY_KEY = "ostium.adguard.update.notify";
const CHECKED_KEY = "ostium.adguard.update.checkedAt";
const CACHE_KEY = "ostium.adguard.release.cache";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

const emptyStatus = (): AdguardStatus => ({
  supported: true,
  installed: false,
  running: false,
  enabled: false,
  current_version: "",
  binary_path: "",
  config_path: "",
  unit: "adguardhome.service",
  dns_port: 5353,
  web_port: 3000,
  upstream: "",
});

const snapshot = ref<AdguardStatus>(emptyStatus());
const loading = ref(false);
const loadError = ref("");
const busy = ref("");

const notify = ref(localStorage.getItem(NOTIFY_KEY) !== "0");
const releaseInfo = ref<AdguardReleases | null>(null);
const updateBusy = ref(false);
const installing = ref(false);
const updateOpen = ref(false);
const updateError = ref("");
const targetVersion = ref("");

const adminOpen = ref(false);
const adminPassword = ref("");
const adminCopied = ref(false);

const logsOpen = ref(false);
const logsLoading = ref(false);
const logsBody = ref("");

const statusText = computed(() => {
  if (!snapshot.value.installed) return t("adguard.status_missing");
  return snapshot.value.running
    ? t("adguard.status_running")
    : t("adguard.status_stopped");
});

const hasUpdate = computed(() => {
  const latest = releaseInfo.value?.latest;
  const current = snapshot.value.current_version;
  return Boolean(latest && current && latest !== current);
});

const checkUpdateText = computed(() =>
  hasUpdate.value && notify.value && releaseInfo.value?.latest
    ? t("adguard.has_update", { v: releaseInfo.value.latest })
    : t("adguard.check_updates"),
);

const versionChips = computed(() =>
  (releaseInfo.value?.versions ?? [])
    .slice(0, 6)
    .map((v) => ({ label: `v${v}`, value: v })),
);

const upstreamWarn = computed(
  () =>
    snapshot.value.upstream.includes("127.0.0.1") ||
    snapshot.value.upstream.includes("localhost") ||
    snapshot.value.upstream.endsWith(":53"),
);

function errorText(error: unknown): string {
  const anyError = error as any;
  if (anyError?.response?.data?.message) return anyError.response.data.message;
  if (anyError?.response?.data) return String(anyError.response.data);
  if (error instanceof Error) return error.message;
  return String(error);
}

function applySnapshot(next: AdguardStatus) {
  snapshot.value = next;
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_adguard());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(name: string, action: () => Promise<AdguardStatus>) {
  if (busy.value) return;
  busy.value = name;
  try {
    applySnapshot(await action());
  } catch (error) {
    message.error(errorText(error));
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
    releaseInfo.value = await get_adguard_releases();
    localStorage.setItem(CHECKED_KEY, String(Date.now()));
    sessionStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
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
    const cached = sessionStorage.getItem(CACHE_KEY);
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
    message.warning(t("adguard.version_required"));
    return;
  }
  updateBusy.value = true;
  installing.value = true;
  updateError.value = "";
  busy.value = "install";
  try {
    const result = await install_adguard(target, snapshot.value.upstream);
    applySnapshot(result);
    updateOpen.value = false;
    message.success(t("adguard.install_ok", { v: result.version }));
    if (result.admin_password) {
      adminPassword.value = result.admin_password;
      adminCopied.value = false;
      adminOpen.value = true;
    }
    await refresh();
    await checkReleases(true);
  } catch (error) {
    updateError.value = errorText(error);
  } finally {
    updateBusy.value = false;
    installing.value = false;
    busy.value = "";
  }
}

async function toggleRunning() {
  await run(snapshot.value.running ? "stop" : "start", () =>
    snapshot.value.running ? stop_adguard() : start_adguard(),
  );
}

function confirmUninstall() {
  dialog.warning({
    title: t("adguard.uninstall_title"),
    content: t("adguard.uninstall_confirm"),
    positiveText: t("adguard.uninstall"),
    negativeText: t("adguard.cancel"),
    onPositiveClick: async () => {
      await run("uninstall", async () => {
        const next = await uninstall_adguard();
        message.success(t("adguard.uninstall_ok"));
        return next;
      });
    },
  });
}

async function openPortal() {
  if (!snapshot.value.running) {
    message.warning(t("adguard.status_stopped"));
    return;
  }
  const win = window.open("", "_blank");
  try {
    const ticket = await get_portal_ticket("adguard");
    const url = `${ticket.open_path}?ticket=${encodeURIComponent(ticket.ticket)}`;
    if (win) win.location.replace(url);
  } catch (error) {
    win?.close();
    message.error(errorText(error));
  }
}

async function copyPassword() {
  try {
    await navigator.clipboard.writeText(adminPassword.value);
    adminCopied.value = true;
    message.success(t("adguard.copied"));
  } catch {
    message.error(t("adguard.copy"));
  }
}

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  logsBody.value = "";
  try {
    const body = await get_adguard_logs();
    logsBody.value = body.logs.trim() || t("adguard.logs_empty");
  } catch (error) {
    logsBody.value = errorText(error);
  } finally {
    logsLoading.value = false;
  }
}

onMounted(async () => {
  await refresh();
  if (snapshot.value.installed) await autoCheck();
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("adguard.title") }}</h1>
        <div class="pg-lede">{{ t("adguard.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <div v-if="loadError" class="adg-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="adg-alert">
      {{ t("adguard.unsupported") }}
    </div>

    <section class="pg-card adg-status">
      <div class="adg-status-main">
        <span class="adg-dot" :class="{ on: snapshot.running }"></span>
        <div class="adg-status-copy">
          <strong>{{ statusText }}</strong>
          <div class="adg-sub">
            <template v-if="snapshot.installed">
              v{{ snapshot.current_version || t("adguard.version_unknown") }} ·
              {{ snapshot.unit }}
              <span v-if="!snapshot.enabled">
                · {{ t("adguard.not_enabled") }}</span
              >
            </template>
            <template v-else>{{ t("adguard.install_hint") }}</template>
          </div>
        </div>
      </div>

      <div class="adg-status-actions">
        <NButton
          v-if="!snapshot.installed"
          type="primary"
          :loading="busy === 'install' || updateBusy"
          @click="openUpdatePanel"
        >
          {{ t("adguard.install") }}
        </NButton>
        <template v-else>
          <NButton
            type="primary"
            :disabled="!snapshot.running"
            @click="openPortal"
          >
            {{ t("adguard.open") }}
          </NButton>
          <NButton
            :loading="busy === 'start' || busy === 'stop'"
            @click="toggleRunning"
          >
            {{ snapshot.running ? t("adguard.stop") : t("adguard.start") }}
          </NButton>
          <NButton
            :type="hasUpdate && notify ? 'primary' : 'default'"
            :loading="updateBusy"
            @click="openUpdatePanel"
          >
            {{ checkUpdateText }}
          </NButton>
          <NButton quaternary @click="openLogs">{{
            t("adguard.logs")
          }}</NButton>
          <NButton quaternary type="error" @click="confirmUninstall">
            {{ t("adguard.uninstall") }}
          </NButton>
        </template>
      </div>
    </section>

    <section class="pg-card adg-info">
      <div class="adg-info-grid">
        <div class="adg-field">
          <span>{{ t("adguard.dns_port") }}</span>
          <strong>127.0.0.1:{{ snapshot.dns_port }}</strong>
        </div>
        <div class="adg-field">
          <span>{{ t("adguard.web_port") }}</span>
          <strong>127.0.0.1:{{ snapshot.web_port }}</strong>
        </div>
        <div class="adg-field">
          <span>{{ t("adguard.upstream") }}</span>
          <strong :class="{ danger: upstreamWarn }">{{
            snapshot.upstream || "—"
          }}</strong>
        </div>
      </div>
      <div class="adg-notes">
        <p>{{ t("adguard.upstream_hint") }}</p>
        <p>{{ t("adguard.portal_hint") }}</p>
      </div>
    </section>

    <NModal
      v-model:show="updateOpen"
      preset="card"
      :title="t('adguard.update_title')"
      style="width: 560px"
    >
      <div class="adg-panel">
        <div class="adg-panel-row">
          <span>{{ t("adguard.panel_current") }}</span>
          <strong>{{
            snapshot.current_version
              ? `v${snapshot.current_version}`
              : t("adguard.version_unknown")
          }}</strong>
        </div>
        <div class="adg-panel-row">
          <span>{{ t("adguard.panel_latest") }}</span>
          <strong>{{
            releaseInfo?.latest ? `v${releaseInfo.latest}` : "—"
          }}</strong>
        </div>
        <div class="adg-panel-row adg-panel-stack">
          <span>{{ t("adguard.panel_target") }}</span>
          <NInput
            v-model:value="targetVersion"
            :placeholder="releaseInfo?.latest || t('adguard.panel_target_ph')"
          />
        </div>
        <div class="adg-version-chips">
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
        <div class="adg-panel-row">
          <span>{{ t("adguard.panel_notify") }}</span>
          <NSwitch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="adg-panel-note">{{ t("adguard.panel_note") }}</p>
        <div v-if="installing" class="adg-alert">
          {{ t("adguard.install_wait") }}
        </div>
        <div v-if="updateError" class="adg-alert">{{ updateError }}</div>
      </div>
      <div class="adg-modal-foot">
        <span class="adg-foot-hint">{{ t("adguard.panel_hint") }}</span>
        <div class="adg-modal-actions">
          <NButton :disabled="updateBusy" @click="updateOpen = false">
            {{ t("adguard.cancel") }}
          </NButton>
          <NButton
            v-if="releaseInfo?.latest"
            :loading="updateBusy"
            @click="installVersion(releaseInfo.latest)"
          >
            {{ t("adguard.install_latest", { v: releaseInfo.latest }) }}
          </NButton>
          <NButton
            type="primary"
            :loading="updateBusy"
            :disabled="!targetVersion.trim()"
            @click="installVersion()"
          >
            {{ t("adguard.install_target") }}
          </NButton>
        </div>
      </div>
    </NModal>

    <NModal
      v-model:show="adminOpen"
      preset="card"
      :title="t('adguard.admin_title')"
      style="width: 520px"
      :mask-closable="false"
    >
      <div class="adg-panel">
        <div class="adg-panel-row">
          <span>{{ t("adguard.admin_user") }}</span>
          <strong>admin</strong>
        </div>
        <div class="adg-panel-row adg-panel-stack">
          <span>{{ t("adguard.admin_password") }}</span>
          <div class="adg-password-row">
            <NInput :value="adminPassword" readonly />
            <NButton secondary @click="copyPassword">
              {{ adminCopied ? t("adguard.copied") : t("adguard.copy") }}
            </NButton>
          </div>
        </div>
        <p class="adg-panel-note">{{ t("adguard.admin_hint") }}</p>
      </div>
      <div class="adg-modal-foot">
        <span></span>
        <NButton type="primary" @click="adminOpen = false">
          {{ t("adguard.close") }}
        </NButton>
      </div>
    </NModal>

    <NModal
      v-model:show="logsOpen"
      preset="card"
      :title="t('adguard.logs_title')"
      style="width: 760px"
    >
      <pre class="adg-logs">{{
        logsLoading ? t("adguard.check_updating") : logsBody
      }}</pre>
      <div class="adg-modal-foot">
        <span class="adg-foot-hint">{{ t("adguard.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("adguard.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.adg-alert {
  padding: 10px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.adg-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 18px 20px;
  margin-top: 20px;
}

.adg-status-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.adg-status-copy {
  min-width: 0;
}

.adg-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--hig-text3);
}

.adg-dot.on {
  background: var(--hig-ok);
}

.adg-status-copy strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.adg-sub {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.adg-status-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.adg-info {
  margin-top: 20px;
  padding: 18px 20px;
}

.adg-info-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
}

.adg-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.adg-field span {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.adg-field strong {
  color: var(--hig-text1);
  font-size: 13px;
  line-height: 20px;
  overflow-wrap: anywhere;
}

.adg-field strong.danger {
  color: var(--hig-danger, #c0392b);
}

.adg-notes {
  display: grid;
  gap: 4px;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
}

.adg-notes p {
  margin: 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.adg-panel {
  display: grid;
  gap: 12px;
}

.adg-panel-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.adg-panel-row strong {
  color: var(--hig-text1);
}

.adg-panel-stack {
  align-items: stretch;
  flex-direction: column;
  gap: 6px;
}

.adg-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.adg-panel-note {
  margin: 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.adg-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
}

.adg-modal-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.adg-foot-hint {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.adg-password-row {
  display: flex;
  gap: 8px;
}

.adg-logs {
  margin: 0;
  max-height: 420px;
  overflow: auto;
  padding: 12px;
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}

@media (max-width: 900px) {
  .adg-status {
    align-items: flex-start;
    flex-direction: column;
  }

  .adg-status-actions {
    justify-content: flex-start;
  }

  .adg-info-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .adg-modal-foot {
    align-items: flex-start;
    flex-direction: column;
  }
}
</style>
