<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  add_mosquitto_user,
  get_mosquitto,
  get_mosquitto_logs,
  get_mosquitto_releases,
  install_mosquitto,
  remove_mosquitto_user,
  save_mosquitto_config,
  start_mosquitto,
  stop_mosquitto,
  uninstall_mosquitto,
  type MosquittoConfig,
  type MosquittoReleases,
  type MosquittoStatus,
} from "@/api/platformMosquitto";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NInput,
  NInputNumber,
  NModal,
  NPopconfirm,
  NSelect,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const NOTIFY_KEY = "ostium.mosquitto.update.notify";
const CHECKED_KEY = "ostium.mosquitto.update.checkedAt";
const CACHE_KEY = "ostium.mosquitto.release.cache";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

const emptyStatus = (): MosquittoStatus => ({
  supported: true,
  installed: false,
  running: false,
  enabled: false,
  health: false,
  current_version: "",
  config_path: "",
  passwd_path: "",
  unit: "mosquitto.service",
  port: 1883,
  bind_address: "0.0.0.0",
  allow_anonymous: true,
  persistence: true,
  users: [],
});

const snapshot = ref<MosquittoStatus>(emptyStatus());
const configForm = reactive<MosquittoConfig>({
  port: 1883,
  bind_address: "0.0.0.0",
  allow_anonymous: true,
  persistence: true,
});
const loading = ref(false);
const loadError = ref("");
const busy = ref("");

const notify = ref(localStorage.getItem(NOTIFY_KEY) !== "0");
const releaseInfo = ref<MosquittoReleases | null>(null);
const updateBusy = ref(false);
const installing = ref(false);
const updateOpen = ref(false);
const updateError = ref("");
const targetVersion = ref("");

const newUser = ref("");
const newPassword = ref("");

const logsOpen = ref(false);
const logsLoading = ref(false);
const logsBody = ref("");

const bindOptions = computed(() => [
  { label: "0.0.0.0", value: "0.0.0.0" },
  { label: "127.0.0.1", value: "127.0.0.1" },
]);

const statusText = computed(() => {
  if (!snapshot.value.installed) return t("mosquitto.status_missing");
  return snapshot.value.running
    ? t("mosquitto.status_running")
    : t("mosquitto.status_stopped");
});

const hasUpdate = computed(() => {
  const latest = releaseInfo.value?.latest;
  const current = snapshot.value.current_version;
  return Boolean(latest && current && latest !== current);
});

const checkUpdateText = computed(() =>
  hasUpdate.value && notify.value && releaseInfo.value?.latest
    ? t("mosquitto.has_update", { v: releaseInfo.value.latest })
    : t("mosquitto.check_updates"),
);

const versionChips = computed(() =>
  (releaseInfo.value?.versions ?? []).slice(0, 8).map((v) => ({
    label: v,
    value: v,
  })),
);

const canSave = computed(() => {
  if (!snapshot.value.installed || busy.value) return false;
  if (!configForm.port) return false;
  return (
    configForm.port !== snapshot.value.port ||
    configForm.bind_address !== snapshot.value.bind_address ||
    configForm.allow_anonymous !== snapshot.value.allow_anonymous ||
    configForm.persistence !== snapshot.value.persistence
  );
});

function errorText(error: unknown): string {
  const anyError = error as any;
  if (anyError?.response?.data?.message) return anyError.response.data.message;
  if (anyError?.response?.data) return String(anyError.response.data);
  if (error instanceof Error) return error.message;
  return String(error);
}

function applySnapshot(next: MosquittoStatus) {
  snapshot.value = next;
  configForm.port = next.port;
  configForm.bind_address = next.bind_address;
  configForm.allow_anonymous = next.allow_anonymous;
  configForm.persistence = next.persistence;
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_mosquitto());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(name: string, action: () => Promise<MosquittoStatus>) {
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
  if (on && !hasUpdate.value) void checkReleases(true, false);
}

async function checkReleases(silent = false, announce = false) {
  if (updateBusy.value) return;
  updateBusy.value = true;
  updateError.value = "";
  try {
    releaseInfo.value = await get_mosquitto_releases();
    localStorage.setItem(CHECKED_KEY, String(Date.now()));
    sessionStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
    if (announce) {
      if (hasUpdate.value && releaseInfo.value.latest) {
        message.info(
          t("mosquitto.update_result", {
            v: releaseInfo.value.latest,
            current:
              snapshot.value.current_version || t("mosquitto.version_unknown"),
          }),
        );
      } else if (releaseInfo.value.latest) {
        message.info(
          t("mosquitto.latest_result", { v: releaseInfo.value.latest }),
        );
      }
    }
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
  await checkReleases(true, false);
}

async function openUpdatePanel(announce = false) {
  targetVersion.value = "";
  updateError.value = "";
  updateOpen.value = true;
  await checkReleases(false, announce);
}

async function installVersion(version?: string) {
  const raw = version ?? targetVersion.value;
  const target = raw.trim().replace(/^v/, "");
  if (!target) {
    message.warning(t("mosquitto.version_required"));
    return;
  }
  updateBusy.value = true;
  installing.value = true;
  updateError.value = "";
  busy.value = "install";
  try {
    const result = await install_mosquitto(target);
    applySnapshot(result);
    updateOpen.value = false;
    message.success(
      t("mosquitto.install_ok", { v: result.current_version || target }),
    );
    await refresh();
    await checkReleases(true, false);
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
    snapshot.value.running ? stop_mosquitto() : start_mosquitto(),
  );
}

async function saveConfig() {
  if (!configForm.port) {
    message.warning(t("mosquitto.port_required"));
    return;
  }
  busy.value = "save";
  try {
    const next = await save_mosquitto_config({
      port: configForm.port,
      bind_address: configForm.bind_address,
      allow_anonymous: configForm.allow_anonymous,
      persistence: configForm.persistence,
    });
    applySnapshot(next);
    message.success(t("mosquitto.config_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busy.value = "";
  }
}

async function addUser() {
  if (busy.value) return;
  busy.value = "user";
  try {
    const next = await add_mosquitto_user(
      newUser.value.trim(),
      newPassword.value,
    );
    applySnapshot(next);
    newUser.value = "";
    newPassword.value = "";
    message.success(t("mosquitto.user_added"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busy.value = "";
  }
}

async function dropUser(name: string) {
  if (busy.value) return;
  busy.value = "user";
  try {
    applySnapshot(await remove_mosquitto_user(name));
    message.success(t("mosquitto.user_removed", { name }));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busy.value = "";
  }
}

function confirmUninstall() {
  dialog.warning({
    title: t("mosquitto.uninstall_title"),
    content: t("mosquitto.uninstall_confirm"),
    positiveText: t("mosquitto.uninstall"),
    negativeText: t("mosquitto.cancel"),
    onPositiveClick: async () => {
      await run("uninstall", async () => {
        const next = await uninstall_mosquitto();
        message.success(t("mosquitto.uninstall_ok"));
        return next;
      });
    },
  });
}

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  logsBody.value = "";
  try {
    const body = await get_mosquitto_logs();
    logsBody.value = body.logs.trim() || t("mosquitto.logs_empty");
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
        <h1 class="pg-title">{{ t("mosquitto.title") }}</h1>
        <div class="pg-lede">{{ t("mosquitto.lede") }}</div>
      </div>
      <div class="mq-head-actions">
        <PageFresh @refresh="refresh" />
        <NButton
          :type="hasUpdate && notify ? 'primary' : 'default'"
          :loading="updateBusy"
          @click="openUpdatePanel(true)"
        >
          {{ checkUpdateText }}
        </NButton>
        <NButton
          v-if="snapshot.installed"
          :loading="busy === 'start' || busy === 'stop'"
          @click="toggleRunning"
        >
          {{ snapshot.running ? t("mosquitto.stop") : t("mosquitto.start") }}
        </NButton>
      </div>
    </div>

    <div v-if="loadError" class="mq-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="mq-alert">
      {{ t("mosquitto.unsupported") }}
    </div>

    <section class="pg-card mq-status">
      <div class="mq-status-main">
        <span class="mq-dot" :class="{ on: snapshot.health }"></span>
        <div class="mq-status-copy">
          <strong>{{ statusText }}</strong>
          <div class="mq-sub">
            <template v-if="snapshot.installed">
              {{ snapshot.current_version || t("mosquitto.version_unknown") }} ·
              {{ snapshot.unit }}
              <span v-if="!snapshot.enabled">
                · {{ t("mosquitto.not_enabled") }}</span
              >
            </template>
            <template v-else>{{ t("mosquitto.install_hint") }}</template>
          </div>
        </div>
      </div>

      <div class="mq-status-actions">
        <NButton
          v-if="!snapshot.installed"
          type="primary"
          :loading="busy === 'install' || updateBusy"
          @click="openUpdatePanel(false)"
        >
          {{ t("mosquitto.install") }}
        </NButton>
        <template v-else>
          <NButton quaternary @click="openLogs">{{
            t("mosquitto.logs")
          }}</NButton>
          <NButton text type="error" @click="confirmUninstall">
            {{ t("mosquitto.uninstall") }}
          </NButton>
        </template>
      </div>
    </section>

    <div class="mq-grid">
      <section class="pg-card mq-config">
        <div class="mq-card-head">
          <div>
            <strong>{{ t("mosquitto.config_title") }}</strong>
            <span class="mq-sub">{{ t("mosquitto.config_desc") }}</span>
          </div>
        </div>

        <div class="mq-form">
          <div class="mq-row">
            <label for="mq-port">{{ t("mosquitto.field_port") }}</label>
            <div class="mq-control">
              <NInputNumber
                id="mq-port"
                v-model:value="configForm.port"
                class="mq-num"
                :min="1024"
                :max="65535"
                :show-button="false"
                :disabled="!snapshot.installed"
              />
            </div>
          </div>

          <div class="mq-row">
            <label for="mq-bind">{{ t("mosquitto.field_bind") }}</label>
            <div class="mq-control">
              <NSelect
                id="mq-bind"
                v-model:value="configForm.bind_address"
                :options="bindOptions"
                :disabled="!snapshot.installed"
              />
            </div>
          </div>

          <div class="mq-row">
            <label>{{ t("mosquitto.field_anonymous") }}</label>
            <div class="mq-control mq-switch">
              <NSwitch
                v-model:value="configForm.allow_anonymous"
                :disabled="!snapshot.installed"
              />
              <span class="mq-hint">{{ t("mosquitto.anonymous_hint") }}</span>
            </div>
          </div>

          <div class="mq-row">
            <label>{{ t("mosquitto.field_persistence") }}</label>
            <div class="mq-control mq-switch">
              <NSwitch
                v-model:value="configForm.persistence"
                :disabled="!snapshot.installed"
              />
              <span class="mq-hint">{{ t("mosquitto.persistence_hint") }}</span>
            </div>
          </div>
        </div>

        <div class="mq-card-foot">
          <span class="mq-hint">{{ t("mosquitto.config_hint") }}</span>
          <NButton
            type="primary"
            :disabled="!canSave"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("mosquitto.save") }}
          </NButton>
        </div>
      </section>

      <section class="pg-card mq-users">
        <div class="mq-card-head">
          <div>
            <strong>{{ t("mosquitto.users_title") }}</strong>
            <span class="mq-sub">
              {{ t("mosquitto.users_desc", { n: snapshot.users.length }) }}
            </span>
          </div>
        </div>

        <div class="mq-form mq-user-form">
          <div class="mq-row">
            <label for="mq-user">{{ t("mosquitto.field_user") }}</label>
            <div class="mq-control">
              <NInput
                id="mq-user"
                v-model:value="newUser"
                :placeholder="t('mosquitto.user_ph')"
                :disabled="!snapshot.installed"
              />
            </div>
          </div>
          <div class="mq-row">
            <label for="mq-password">{{ t("mosquitto.field_password") }}</label>
            <div class="mq-control">
              <NInput
                id="mq-password"
                v-model:value="newPassword"
                type="password"
                show-password-on="click"
                :placeholder="t('mosquitto.password_ph')"
                :disabled="!snapshot.installed"
              />
            </div>
          </div>
        </div>

        <div class="mq-user-actions">
          <span class="mq-hint">{{ t("mosquitto.user_hint") }}</span>
          <NButton
            size="small"
            type="primary"
            :disabled="!snapshot.installed || !newUser.trim()"
            :loading="busy === 'user'"
            @click="addUser"
          >
            {{ t("mosquitto.add_user") }}
          </NButton>
        </div>

        <div class="mq-table-wrap">
          <table class="mq-table">
            <thead>
              <tr>
                <th>{{ t("mosquitto.col_user") }}</th>
                <th class="mq-col-actions">{{ t("mosquitto.col_actions") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="name in snapshot.users" :key="name">
                <td class="mq-user-name">{{ name }}</td>
                <td class="mq-col-actions">
                  <NPopconfirm @positive-click="dropUser(name)">
                    <template #trigger>
                      <NButton text type="error" :disabled="busy === 'user'">
                        {{ t("mosquitto.remove") }}
                      </NButton>
                    </template>
                    {{ t("mosquitto.remove_confirm", { name }) }}
                  </NPopconfirm>
                </td>
              </tr>
              <tr v-if="snapshot.users.length === 0">
                <td colspan="2" class="mq-empty">
                  {{ t("mosquitto.users_empty") }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </div>

    <NModal
      v-model:show="updateOpen"
      preset="card"
      :title="t('mosquitto.update_title')"
      style="width: 560px"
    >
      <div class="mq-panel">
        <div class="mq-panel-row">
          <span>{{ t("mosquitto.panel_current") }}</span>
          <strong>{{
            snapshot.current_version || t("mosquitto.version_unknown")
          }}</strong>
        </div>
        <div class="mq-panel-row">
          <span>{{ t("mosquitto.panel_latest") }}</span>
          <strong>{{ releaseInfo?.latest || "—" }}</strong>
        </div>
        <div class="mq-panel-row mq-panel-stack">
          <span>{{ t("mosquitto.panel_source") }}</span>
          <strong class="mq-source">{{ releaseInfo?.source || "—" }}</strong>
        </div>
        <div class="mq-panel-row mq-panel-stack">
          <span>{{ t("mosquitto.panel_target") }}</span>
          <NInput
            v-model:value="targetVersion"
            :placeholder="releaseInfo?.latest || t('mosquitto.panel_target_ph')"
          />
        </div>
        <div class="mq-version-chips">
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
        <div class="mq-panel-row">
          <span>{{ t("mosquitto.panel_notify") }}</span>
          <NSwitch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="mq-hint">{{ t("mosquitto.panel_note") }}</p>
        <div v-if="installing" class="mq-alert">
          {{ t("mosquitto.install_wait") }}
        </div>
        <div v-if="updateError" class="mq-alert">{{ updateError }}</div>
      </div>
      <div class="mq-modal-foot">
        <span class="mq-hint">{{ t("mosquitto.panel_hint") }}</span>
        <div class="mq-modal-actions">
          <NButton :disabled="updateBusy" @click="updateOpen = false">
            {{ t("mosquitto.cancel") }}
          </NButton>
          <NButton
            v-if="releaseInfo?.latest"
            :loading="updateBusy"
            @click="installVersion(releaseInfo.latest)"
          >
            {{ t("mosquitto.install_latest", { v: releaseInfo.latest }) }}
          </NButton>
          <NButton
            type="primary"
            :loading="updateBusy"
            :disabled="!targetVersion.trim()"
            @click="installVersion()"
          >
            {{ t("mosquitto.install_target") }}
          </NButton>
        </div>
      </div>
    </NModal>

    <NModal
      v-model:show="logsOpen"
      preset="card"
      :title="t('mosquitto.logs_title')"
      style="width: 760px"
    >
      <pre class="mq-logs">{{
        logsLoading ? t("mosquitto.check_updating") : logsBody
      }}</pre>
      <div class="mq-modal-foot">
        <span class="mq-hint">{{ t("mosquitto.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("mosquitto.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.mq-alert {
  padding: 12px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.mq-head-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.mq-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 18px 20px;
  margin-top: 20px;
}

.mq-status-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.mq-status-copy {
  min-width: 0;
}

.mq-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--hig-text3);
}

.mq-dot.on {
  background: var(--hig-ok);
}

.mq-status-copy strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.mq-sub {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.mq-status-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.mq-grid {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  align-items: start;
  gap: 20px;
  margin-top: 20px;
}

.mq-config {
  grid-column: span 7;
  padding: 18px 20px 20px;
}

.mq-users {
  grid-column: span 5;
  padding: 18px 20px 20px;
}

.mq-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}

.mq-card-head strong {
  display: block;
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.mq-form {
  display: grid;
  gap: 12px;
}

.mq-row {
  display: grid;
  grid-template-columns: 160px minmax(0, 360px);
  align-items: center;
  min-height: 32px;
}

.mq-row label {
  padding-right: 12px;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
  text-align: right;
}

.mq-control {
  min-width: 0;
  width: 100%;
}

.mq-num {
  width: 160px;
}

.mq-switch {
  display: flex;
  align-items: center;
  gap: 8px;
}

.mq-switch :deep(.n-switch) {
  flex: 0 0 auto;
}

.mq-hint {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.mq-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

.mq-user-form {
  padding-bottom: 16px;
  border-bottom: 1px solid var(--hig-separator);
}

.mq-user-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 0;
}

.mq-table-wrap {
  overflow-x: auto;
}

.mq-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}

.mq-table th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 600;
  line-height: 18px;
  text-align: left;
}

.mq-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text1);
  font-size: 13px;
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mq-table th:first-child,
.mq-table td:first-child {
  padding-left: 0;
}

.mq-table th:last-child,
.mq-table td:last-child {
  padding-right: 0;
}

.mq-col-actions {
  width: 88px;
  text-align: right !important;
}

.mq-user-name {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
}

.mq-empty {
  color: var(--hig-text3) !important;
  text-align: center;
}

.mq-panel {
  display: grid;
  gap: 12px;
}

.mq-panel-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.mq-panel-row strong {
  color: var(--hig-text1);
  text-align: right;
}

.mq-panel-stack {
  align-items: stretch;
  flex-direction: column;
  gap: 6px;
}

.mq-source {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
  font-size: 12px;
  line-height: 18px;
  overflow-wrap: anywhere;
}

.mq-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.mq-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

.mq-modal-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.mq-logs {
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

@media (max-width: 1199px) {
  .mq-config,
  .mq-users {
    grid-column: span 12;
  }
}

@media (max-width: 900px) {
  .mq-status,
  .mq-card-foot,
  .mq-modal-foot {
    align-items: flex-start;
    flex-direction: column;
  }

  .mq-status-actions {
    justify-content: flex-start;
  }

  .mq-grid {
    gap: 16px;
  }
}

@media (max-width: 640px) {
  .mq-config,
  .mq-users {
    padding: 16px;
  }

  .mq-row {
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    align-items: start;
  }

  .mq-row label {
    padding-right: 0;
    text-align: left;
  }

  .mq-num,
  .mq-control {
    width: 100%;
  }
}
</style>
