<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_fail2ban,
  get_fail2ban_logs,
  get_fail2ban_releases,
  install_fail2ban,
  save_fail2ban_config,
  start_fail2ban,
  stop_fail2ban,
  unban_fail2ban_ip,
  uninstall_fail2ban,
  type GuardConfig,
  type GuardJailStatus,
  type GuardReleases,
  type GuardStatus,
} from "@/api/platformFail2ban";
import { computed, onMounted, reactive, ref } from "vue";
import {
  NButton,
  NInput,
  NInputNumber,
  NModal,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const NOTIFY_KEY = "ostium.guard.update.notify";
const CHECKED_KEY = "ostium.guard.update.checkedAt";
const CACHE_KEY = "ostium.guard.release.cache";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

const defaultConfig = (): GuardConfig => ({
  bantime: 3600,
  findtime: 600,
  maxretry: 5,
  ignoreip: [
    "127.0.0.1/8",
    "::1",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
  ],
  sshd: true,
  ostium: true,
  mosquitto: true,
});

const emptyStatus = (): GuardStatus => ({
  supported: true,
  installed: false,
  running: false,
  enabled: false,
  health: false,
  current_version: "",
  unit: "fail2ban.service",
  config_path: "",
  audit_path: "",
  banned_total: 0,
  jails: [],
  config: defaultConfig(),
});

const snapshot = ref<GuardStatus>(emptyStatus());
const form = reactive<GuardConfig>(defaultConfig());
const ignoreText = ref(form.ignoreip.join(" "));
const loading = ref(false);
const loadError = ref("");
const busy = ref("");

const notify = ref(localStorage.getItem(NOTIFY_KEY) !== "0");
const releaseInfo = ref<GuardReleases | null>(null);
const updateBusy = ref(false);
const installing = ref(false);
const updateOpen = ref(false);
const updateError = ref("");
const targetVersion = ref("");

const logsOpen = ref(false);
const logsLoading = ref(false);
const unitLogs = ref("");
const auditLogs = ref("");

const statusText = computed(() => {
  if (!snapshot.value.installed) return t("guard.status_missing");
  return snapshot.value.running
    ? t("guard.status_running")
    : t("guard.status_stopped");
});

const hasUpdate = computed(() => {
  const latest = releaseInfo.value?.latest;
  const current = snapshot.value.current_version;
  return Boolean(latest && current && latest !== current);
});

const checkUpdateText = computed(() =>
  hasUpdate.value && notify.value && releaseInfo.value?.latest
    ? t("guard.has_update", { v: releaseInfo.value.latest })
    : t("guard.check_updates"),
);

const versionChips = computed(() =>
  (releaseInfo.value?.versions ?? []).slice(0, 8).map((v) => ({
    label: v,
    value: v,
  })),
);

function splitIgnore(): string[] {
  return ignoreText.value
    .split(/\s+/)
    .map((item) => item.trim())
    .filter(Boolean);
}

function formPayload(): GuardConfig {
  return {
    bantime: form.bantime,
    findtime: form.findtime,
    maxretry: form.maxretry,
    ignoreip: splitIgnore(),
    sshd: form.sshd,
    ostium: form.ostium,
    mosquitto: form.mosquitto,
  };
}

const configDirty = computed(
  () => JSON.stringify(formPayload()) !== JSON.stringify(snapshot.value.config),
);

const configValid = computed(
  () =>
    form.bantime >= 60 &&
    form.bantime <= 2592000 &&
    form.findtime >= 60 &&
    form.findtime <= 86400 &&
    form.maxretry >= 2 &&
    form.maxretry <= 20 &&
    splitIgnore().every(
      (item) => !/^(0\.0\.0\.0\/0|::\/0|0\.0\.0\.0|::)$/.test(item),
    ),
);

const canSave = computed(
  () =>
    snapshot.value.installed &&
    !busy.value &&
    configDirty.value &&
    configValid.value,
);

function errorText(error: unknown): string {
  const anyError = error as any;
  if (anyError?.response?.data?.message) return anyError.response.data.message;
  if (anyError?.response?.data) return String(anyError.response.data);
  if (error instanceof Error) return error.message;
  return String(error);
}

function applySnapshot(next: GuardStatus) {
  snapshot.value = next;
  const config = next.config ?? defaultConfig();
  form.bantime = config.bantime;
  form.findtime = config.findtime;
  form.maxretry = config.maxretry;
  form.ignoreip = [...config.ignoreip];
  form.sshd = config.sshd;
  form.ostium = config.ostium;
  form.mosquitto = config.mosquitto;
  ignoreText.value = config.ignoreip.join(" ");
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_fail2ban());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(name: string, action: () => Promise<GuardStatus>) {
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

function jailName(id: string): string {
  if (id === "sshd") return t("guard.jail_sshd");
  if (id === "ostium-auth") return t("guard.jail_ostium");
  if (id === "mosquitto-auth") return t("guard.jail_mosquitto");
  return id;
}

function jailHint(id: string): string {
  if (id === "sshd") return t("guard.jail_sshd_hint");
  if (id === "ostium-auth") return t("guard.jail_ostium_hint");
  if (id === "mosquitto-auth") return t("guard.jail_mosquitto_hint");
  return "";
}

function jailState(jail: GuardJailStatus): string {
  if (!snapshot.value.running) return t("guard.state_service_off");
  if (!jail.enabled) return t("guard.state_off");
  return jail.active ? t("guard.state_on") : t("guard.state_inactive");
}

function jailStateClass(jail: GuardJailStatus): string {
  if (!snapshot.value.running || !jail.enabled || !jail.active) return "off";
  return "on";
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
    releaseInfo.value = await get_fail2ban_releases();
    localStorage.setItem(CHECKED_KEY, String(Date.now()));
    sessionStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
    if (announce) {
      if (hasUpdate.value && releaseInfo.value.latest) {
        message.info(
          t("guard.update_result", {
            v: releaseInfo.value.latest,
            current:
              snapshot.value.current_version || t("guard.version_unknown"),
          }),
        );
      } else if (releaseInfo.value.latest) {
        message.info(t("guard.latest_result", { v: releaseInfo.value.latest }));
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
    message.warning(t("guard.version_required"));
    return;
  }
  updateBusy.value = true;
  installing.value = true;
  updateError.value = "";
  busy.value = "install";
  try {
    const result = await install_fail2ban(target);
    applySnapshot(result);
    updateOpen.value = false;
    message.success(
      t("guard.install_ok", { v: result.current_version || target }),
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
    snapshot.value.running ? stop_fail2ban() : start_fail2ban(),
  );
}

async function saveConfig() {
  if (!configValid.value) {
    message.warning(t("guard.config_invalid"));
    return;
  }
  busy.value = "save";
  try {
    const next = await save_fail2ban_config(formPayload());
    applySnapshot(next);
    message.success(t("guard.save_ok"));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busy.value = "";
  }
}

async function unban(jail: GuardJailStatus, ip: string) {
  if (busy.value) return;
  busy.value = `unban:${jail.id}:${ip}`;
  try {
    applySnapshot(await unban_fail2ban_ip(jail.id, ip));
    message.success(t("guard.unban_ok", { ip, jail: jailName(jail.id) }));
  } catch (error) {
    message.error(errorText(error));
  } finally {
    busy.value = "";
  }
}

function confirmUninstall() {
  dialog.warning({
    title: t("guard.uninstall_title"),
    content: t("guard.uninstall_confirm"),
    positiveText: t("guard.uninstall"),
    negativeText: t("guard.cancel"),
    onPositiveClick: async () => {
      await run("uninstall", async () => {
        const next = await uninstall_fail2ban();
        message.success(t("guard.uninstall_ok"));
        return next;
      });
    },
  });
}

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  unitLogs.value = "";
  auditLogs.value = "";
  try {
    const body = await get_fail2ban_logs();
    unitLogs.value = body.logs.trim() || t("guard.logs_empty");
    auditLogs.value = body.audit.trim() || t("guard.logs_empty");
  } catch (error) {
    unitLogs.value = errorText(error);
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
        <h1 class="pg-title">{{ t("guard.title") }}</h1>
        <div class="pg-lede">{{ t("guard.lede") }}</div>
      </div>
      <div class="gd-head-actions">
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
          {{ snapshot.running ? t("guard.stop") : t("guard.start") }}
        </NButton>
      </div>
    </div>

    <div v-if="loadError" class="gd-alert">{{ loadError }}</div>
    <div v-if="!snapshot.supported" class="gd-alert">
      {{ t("guard.unsupported") }}
    </div>
    <div v-if="snapshot.running && !snapshot.health" class="gd-alert">
      {{ t("guard.health_warn") }}
    </div>

    <section class="pg-card gd-status">
      <div class="gd-status-main">
        <span class="gd-dot" :class="{ on: snapshot.health }"></span>
        <div class="gd-status-copy">
          <strong>{{ statusText }}</strong>
          <div class="gd-sub">
            <template v-if="snapshot.installed">
              {{ snapshot.current_version || t("guard.version_unknown") }} ·
              {{ snapshot.unit }}
              <span v-if="!snapshot.enabled">
                · {{ t("guard.not_enabled") }}</span
              >
              · {{ t("guard.bans_short", { n: snapshot.banned_total }) }}
            </template>
            <template v-else>{{ t("guard.install_hint") }}</template>
          </div>
        </div>
      </div>

      <div class="gd-status-actions">
        <NButton
          v-if="!snapshot.installed"
          type="primary"
          :loading="busy === 'install' || updateBusy"
          @click="openUpdatePanel(false)"
        >
          {{ t("guard.install") }}
        </NButton>
        <template v-else>
          <NButton quaternary @click="openLogs">{{ t("guard.logs") }}</NButton>
          <NButton quaternary type="error" @click="confirmUninstall">
            {{ t("guard.uninstall") }}
          </NButton>
        </template>
      </div>
    </section>

    <div class="gd-grid">
      <section class="pg-card gd-policy">
        <div class="gd-card-head">
          <div>
            <strong>{{ t("guard.policy_title") }}</strong>
            <span class="gd-sub">{{ t("guard.policy_desc") }}</span>
          </div>
        </div>

        <div class="gd-jails">
          <div class="gd-jail-row">
            <div>
              <strong>{{ t("guard.jail_sshd") }}</strong>
              <span class="gd-sub">{{ t("guard.jail_sshd_hint") }}</span>
            </div>
            <NSwitch
              v-model:value="form.sshd"
              :disabled="!snapshot.installed"
            />
          </div>
          <div class="gd-jail-row">
            <div>
              <strong>{{ t("guard.jail_ostium") }}</strong>
              <span class="gd-sub">{{ t("guard.jail_ostium_hint") }}</span>
            </div>
            <NSwitch
              v-model:value="form.ostium"
              :disabled="!snapshot.installed"
            />
          </div>
          <div class="gd-jail-row">
            <div>
              <strong>{{ t("guard.jail_mosquitto") }}</strong>
              <span class="gd-sub">{{ t("guard.jail_mosquitto_hint") }}</span>
            </div>
            <NSwitch
              v-model:value="form.mosquitto"
              :disabled="!snapshot.installed"
            />
          </div>
        </div>

        <div class="gd-form-grid">
          <label class="gd-field" for="gd-bantime">
            <span>{{ t("guard.field_bantime") }}</span>
            <div class="gd-unit">
              <NInputNumber
                id="gd-bantime"
                v-model:value="form.bantime"
                :min="60"
                :max="2592000"
                :show-button="false"
                :disabled="!snapshot.installed"
              />
              <em>{{ t("guard.unit_seconds") }}</em>
            </div>
          </label>
          <label class="gd-field" for="gd-findtime">
            <span>{{ t("guard.field_findtime") }}</span>
            <div class="gd-unit">
              <NInputNumber
                id="gd-findtime"
                v-model:value="form.findtime"
                :min="60"
                :max="86400"
                :show-button="false"
                :disabled="!snapshot.installed"
              />
              <em>{{ t("guard.unit_seconds") }}</em>
            </div>
          </label>
          <label class="gd-field" for="gd-maxretry">
            <span>{{ t("guard.field_maxretry") }}</span>
            <NInputNumber
              id="gd-maxretry"
              v-model:value="form.maxretry"
              :min="2"
              :max="20"
              :show-button="false"
              :disabled="!snapshot.installed"
            />
          </label>
        </div>

        <div class="gd-ignore">
          <label for="gd-ignoreip">{{ t("guard.field_ignoreip") }}</label>
          <NInput
            id="gd-ignoreip"
            v-model:value="ignoreText"
            type="textarea"
            :autosize="{ minRows: 2, maxRows: 4 }"
            :disabled="!snapshot.installed"
          />
          <span class="gd-hint">{{ t("guard.ignore_hint") }}</span>
        </div>

        <div class="gd-card-foot">
          <span class="gd-hint">{{ t("guard.config_hint") }}</span>
          <NButton
            type="primary"
            :disabled="!canSave"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("guard.save") }}
          </NButton>
        </div>
      </section>

      <section class="pg-card gd-bans">
        <div class="gd-card-head">
          <div>
            <strong>{{ t("guard.bans_title") }}</strong>
            <span class="gd-sub">
              {{ t("guard.bans_desc", { n: snapshot.banned_total }) }}
            </span>
          </div>
        </div>

        <div class="gd-table-wrap">
          <table class="gd-table">
            <thead>
              <tr>
                <th>{{ t("guard.col_jail") }}</th>
                <th>{{ t("guard.col_port") }}</th>
                <th>{{ t("guard.col_state") }}</th>
                <th>{{ t("guard.col_failed") }}</th>
                <th>{{ t("guard.col_banned") }}</th>
                <th>{{ t("guard.col_ips") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="jail in snapshot.jails" :key="jail.id">
                <td>
                  <strong class="gd-jail-name">{{ jailName(jail.id) }}</strong>
                  <span class="gd-cell-hint">{{ jailHint(jail.id) }}</span>
                </td>
                <td class="gd-mono">{{ jail.port }}</td>
                <td>
                  <span class="gd-state" :class="jailStateClass(jail)">
                    {{ jailState(jail) }}
                  </span>
                </td>
                <td class="gd-mono">
                  {{ jail.currently_failed }} / {{ jail.total_failed }}
                </td>
                <td class="gd-mono">
                  {{ jail.currently_banned }} / {{ jail.total_banned }}
                </td>
                <td>
                  <div v-if="jail.banned_ips.length" class="gd-ip-list">
                    <span
                      v-for="ip in jail.banned_ips"
                      :key="`${jail.id}-${ip}`"
                      class="gd-ip"
                    >
                      <span class="gd-ip-text">{{ ip }}</span>
                      <NButton
                        text
                        size="tiny"
                        type="primary"
                        :disabled="Boolean(busy)"
                        @click="unban(jail, ip)"
                      >
                        {{ t("guard.unban") }}
                      </NButton>
                    </span>
                  </div>
                  <span v-else class="gd-muted">{{ t("guard.no_bans") }}</span>
                </td>
              </tr>
              <tr v-if="snapshot.jails.length === 0">
                <td colspan="6" class="gd-empty">
                  {{
                    snapshot.installed
                      ? t("guard.no_bans")
                      : t("guard.install_hint")
                  }}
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
      :title="t('guard.update_title')"
      style="width: 560px"
    >
      <div class="gd-panel">
        <div class="gd-panel-row">
          <span>{{ t("guard.panel_current") }}</span>
          <strong>{{
            snapshot.current_version || t("guard.version_unknown")
          }}</strong>
        </div>
        <div class="gd-panel-row">
          <span>{{ t("guard.panel_latest") }}</span>
          <strong>{{ releaseInfo?.latest || "—" }}</strong>
        </div>
        <div class="gd-panel-row gd-panel-stack">
          <span>{{ t("guard.panel_source") }}</span>
          <strong class="gd-source">{{ releaseInfo?.source || "—" }}</strong>
        </div>
        <div class="gd-panel-row gd-panel-stack">
          <span>{{ t("guard.panel_target") }}</span>
          <NInput
            v-model:value="targetVersion"
            :placeholder="releaseInfo?.latest || t('guard.panel_target_ph')"
          />
        </div>
        <div class="gd-version-chips">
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
        <div class="gd-panel-row">
          <span>{{ t("guard.panel_notify") }}</span>
          <NSwitch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="gd-hint">{{ t("guard.panel_note") }}</p>
        <div v-if="installing" class="gd-alert">
          {{ t("guard.install_wait") }}
        </div>
        <div v-if="updateError" class="gd-alert">{{ updateError }}</div>
      </div>
      <div class="gd-modal-foot">
        <span class="gd-hint">{{ t("guard.panel_hint") }}</span>
        <div class="gd-modal-actions">
          <NButton :disabled="updateBusy" @click="updateOpen = false">
            {{ t("guard.cancel") }}
          </NButton>
          <NButton
            v-if="releaseInfo?.latest"
            :loading="updateBusy"
            @click="installVersion(releaseInfo.latest)"
          >
            {{ t("guard.install_latest", { v: releaseInfo.latest }) }}
          </NButton>
          <NButton
            type="primary"
            :loading="updateBusy"
            :disabled="!targetVersion.trim()"
            @click="installVersion()"
          >
            {{ t("guard.install_target") }}
          </NButton>
        </div>
      </div>
    </NModal>

    <NModal
      v-model:show="logsOpen"
      preset="card"
      :title="t('guard.logs_title')"
      style="width: 760px"
    >
      <div class="gd-logs-block">
        <strong>{{ t("guard.logs_unit") }}</strong>
        <pre class="gd-logs">{{
          logsLoading ? t("guard.check_updating") : unitLogs
        }}</pre>
      </div>
      <div class="gd-logs-block">
        <strong>{{ t("guard.logs_audit") }}</strong>
        <pre class="gd-logs">{{
          logsLoading ? t("guard.check_updating") : auditLogs
        }}</pre>
      </div>
      <div class="gd-modal-foot">
        <span class="gd-hint">{{ t("guard.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("guard.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.gd-alert {
  padding: 12px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.gd-head-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.gd-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 18px 20px;
  margin-top: 20px;
}

.gd-status-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.gd-status-copy {
  min-width: 0;
}

.gd-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--hig-text3);
}

.gd-dot.on {
  background: var(--hig-ok);
}

.gd-status-copy strong {
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.gd-sub {
  display: block;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.gd-status-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.gd-grid {
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  align-items: start;
  gap: 20px;
  margin-top: 20px;
}

.gd-policy {
  grid-column: span 5;
  padding: 18px 20px 20px;
}

.gd-bans {
  grid-column: span 7;
  padding: 18px 20px 20px;
}

.gd-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}

.gd-card-head strong {
  display: block;
  color: var(--hig-text1);
  font-size: 15px;
  line-height: 22px;
}

.gd-jails {
  border-top: 1px solid var(--hig-separator);
}

.gd-jail-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 52px;
  padding: 8px 0;
  border-bottom: 1px solid var(--hig-separator);
}

.gd-jail-row strong {
  display: block;
  color: var(--hig-text1);
  font-size: 13px;
  line-height: 20px;
}

.gd-form-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  margin-top: 16px;
}

.gd-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.gd-unit {
  display: flex;
  align-items: center;
  gap: 6px;
}

.gd-unit em {
  color: var(--hig-text3);
  font-size: 12px;
  font-style: normal;
  white-space: nowrap;
}

.gd-ignore {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 14px;
}

.gd-ignore label {
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.gd-hint {
  margin: 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.gd-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

.gd-table-wrap {
  overflow-x: auto;
}

.gd-table {
  width: 100%;
  min-width: 560px;
  border-collapse: collapse;
  table-layout: fixed;
}

.gd-table th {
  height: 36px;
  padding: 0 10px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 600;
  line-height: 18px;
  text-align: left;
}

.gd-table td {
  padding: 8px 10px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text1);
  font-size: 13px;
  line-height: 20px;
  vertical-align: middle;
}

.gd-table th:first-child,
.gd-table td:first-child {
  padding-left: 0;
}

.gd-table th:last-child,
.gd-table td:last-child {
  padding-right: 0;
}

.gd-table th:nth-child(1) {
  width: 116px;
}

.gd-table th:nth-child(2) {
  width: 64px;
}

.gd-table th:nth-child(3) {
  width: 76px;
}

.gd-table th:nth-child(4),
.gd-table th:nth-child(5) {
  width: 96px;
}

.gd-jail-name {
  display: block;
  font-size: 13px;
  line-height: 20px;
}

.gd-cell-hint {
  display: block;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}

.gd-mono {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
}

.gd-state {
  display: inline-flex;
  align-items: center;
  min-height: 20px;
  padding: 0 8px;
  border-radius: 999px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 20px;
}

.gd-state.on {
  color: var(--hig-ok);
}

.gd-ip-list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.gd-ip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 4px 2px 8px;
  border: 1px solid var(--hig-separator);
  border-radius: 6px;
  background: var(--hig-field);
}

.gd-ip-text {
  color: var(--hig-text1);
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
  font-size: 12px;
  line-height: 18px;
}

.gd-muted {
  color: var(--hig-text3);
  font-size: 12px;
}

.gd-empty {
  height: 56px;
  color: var(--hig-text3) !important;
  text-align: center;
}

.gd-panel {
  display: grid;
  gap: 12px;
}

.gd-panel-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.gd-panel-row strong {
  color: var(--hig-text1);
  text-align: right;
}

.gd-panel-stack {
  align-items: stretch;
  flex-direction: column;
  gap: 6px;
}

.gd-source {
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

.gd-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.gd-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

.gd-modal-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.gd-logs-block {
  display: grid;
  gap: 6px;
  margin-bottom: 12px;
}

.gd-logs-block strong {
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.gd-logs {
  margin: 0;
  max-height: 260px;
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
  .gd-policy,
  .gd-bans {
    grid-column: span 12;
  }
}

@media (max-width: 900px) {
  .gd-status,
  .gd-card-foot,
  .gd-modal-foot {
    align-items: flex-start;
    flex-direction: column;
  }

  .gd-status-actions {
    justify-content: flex-start;
  }

  .gd-grid {
    gap: 16px;
  }

  .gd-form-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 640px) {
  .gd-policy,
  .gd-bans {
    padding: 16px;
  }

  .gd-form-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .gd-modal-actions {
    width: 100%;
    justify-content: flex-end;
  }
}
</style>
