<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_adguard,
  get_adguard_logs,
  get_adguard_recent,
  get_adguard_releases,
  get_adguard_stats,
  install_adguard,
  start_adguard,
  stop_adguard,
  uninstall_adguard,
  type AdguardRecent,
  type AdguardRecentRow,
  type AdguardReleases,
  type AdguardStats,
  type AdguardStatus,
} from "@/api/platformAdguard";
import { get_dns_upstreams } from "@/api/dns_rule/upstream";
import { get_portal_ticket } from "@/api/portal";
import { errorText, notifyError } from "@/lib/http/error";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import {
  NAlert,
  NButton,
  NInput,
  NModal,
  NSpin,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();
const router = useRouter();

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

const emptyStats = (): AdguardStats => ({
  available: false,
  queries: 0,
  blocked: 0,
  blocked_percent: null,
  today_queries: null,
  uptime_days: null,
  note: "",
});

const snapshot = ref<AdguardStatus>(emptyStatus());
const stats = ref<AdguardStats>(emptyStats());
const recent = ref<AdguardRecent>({ available: false, rows: [], note: "" });
const dnsUpstreamIps = ref<string[] | null>(null);
const loading = ref(false);
const loaded = ref(false);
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
const logsRaw = ref("");

function formatCompact(n: number): string {
  if (n >= 1_000_000) {
    return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}m`;
  }
  if (n >= 1000) {
    return `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  }
  return String(n);
}

function flattenUpstreamIps(
  rules: Array<{ ips?: string[] | null; mode?: any }>,
): string[] {
  const out: string[] = [];
  for (const rule of rules) {
    const ips = (rule.ips ?? []).filter(Boolean);
    if (ips.length) {
      out.push(...ips);
    } else if (rule.mode?.domain) {
      out.push(rule.mode.domain);
    }
  }
  return out;
}

const readings = computed(() => {
  const s = stats.value;
  const available = s.available;
  const today =
    available && s.today_queries != null
      ? formatCompact(s.today_queries)
      : t("adguard.unavailable");
  const blocked =
    available && s.blocked_percent != null
      ? String(s.blocked_percent)
      : available
        ? t("adguard.val_dash")
        : t("adguard.unavailable");
  const upstream =
    dnsUpstreamIps.value === null
      ? t("adguard.unavailable")
      : String(dnsUpstreamIps.value.length);
  const uptime =
    available && s.uptime_days != null
      ? String(s.uptime_days)
      : t("adguard.unavailable");
  const version =
    snapshot.value.installed && snapshot.value.current_version
      ? snapshot.value.current_version
      : t("adguard.unavailable");
  return [
    {
      key: "today",
      label: t("adguard.read_today"),
      value: today,
      unit: available && s.today_queries != null ? t("adguard.unit_times") : "",
      big: false,
    },
    {
      key: "blocked",
      label: t("adguard.read_blocked"),
      value: blocked,
      unit:
        available && s.blocked_percent != null ? t("adguard.unit_percent") : "",
      big: true,
    },
    {
      key: "upstream",
      label: t("adguard.read_upstream"),
      value: upstream,
      unit: dnsUpstreamIps.value !== null ? t("adguard.unit_upstream") : "",
      big: false,
    },
    {
      key: "uptime",
      label: t("adguard.read_uptime"),
      value: uptime,
      unit: available && s.uptime_days != null ? t("adguard.unit_days") : "",
      big: false,
    },
    {
      key: "version",
      label: t("adguard.read_version"),
      value: version,
      unit: "",
      big: false,
    },
  ];
});

const listenText = computed(() =>
  snapshot.value.installed
    ? `${snapshot.value.web_port} / ${t("adguard.listen_local")}`
    : t("adguard.unavailable"),
);

const upstreamText = computed(() => {
  if (dnsUpstreamIps.value === null) return t("adguard.unavailable");
  if (!dnsUpstreamIps.value.length) return t("adguard.val_upstream_none");
  return dnsUpstreamIps.value.join(" / ");
});

const runStateText = computed(() => {
  if (!snapshot.value.installed) return t("adguard.state_missing");
  return snapshot.value.running
    ? t("adguard.state_active")
    : t("adguard.state_inactive");
});

const runDotClass = computed(() => {
  if (!snapshot.value.installed) return "is-idle";
  return snapshot.value.running ? "is-ok" : "is-warn";
});

const recentRows = computed(() =>
  recent.value.rows.map((row: AdguardRecentRow, index: number) => {
    const objectLabel =
      row.kind === "dns"
        ? t("adguard.obj_dns")
        : row.kind === "upstream"
          ? t("adguard.obj_upstream")
          : t("adguard.obj_service");
    const resultText =
      row.kind === "dns"
        ? row.blocked
          ? t("adguard.recent_blocked", { target: row.text })
          : t("adguard.recent_allowed", { target: row.text })
        : row.text;
    return {
      key: `${index}-${row.time}-${row.kind}`,
      time: row.time,
      objectLabel,
      resultText,
      elapsedText: row.elapsed_ms != null ? `${row.elapsed_ms} ms` : "—",
    };
  }),
);

const recentEmptyText = computed(() => {
  if (loading.value) return t("adguard.recent_loading");
  return recent.value.note || t("adguard.recent_empty");
});

const hasUpdate = computed(() => {
  const latest = releaseInfo.value?.latest;
  const current = snapshot.value.current_version;
  return Boolean(latest && current && latest !== current);
});

const versionChips = computed(() =>
  (releaseInfo.value?.versions ?? [])
    .slice(0, 6)
    .map((v) => ({ label: `v${v}`, value: v })),
);

function applySnapshot(next: AdguardStatus) {
  snapshot.value = next;
}

function syncTopbar() {
  set_page_object(t("adguard.crumb_parent"), "AdGuard Home");
  set_page_topbar({
    meta: [t("adguard.topbar_note")],
    actions: [
      {
        key: "manage_apps",
        label: t("adguard.manage_apps"),
        onClick: () => void router.push("/apps/manage"),
      },
    ],
  });
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_adguard());
    const [statsResult, recentResult, upstreamResult] =
      await Promise.allSettled([
        get_adguard_stats(),
        get_adguard_recent(),
        get_dns_upstreams(),
      ]);
    stats.value =
      statsResult.status === "fulfilled" ? statsResult.value : emptyStats();
    recent.value =
      recentResult.status === "fulfilled"
        ? recentResult.value
        : { available: false, rows: [], note: "" };
    dnsUpstreamIps.value =
      upstreamResult.status === "fulfilled"
        ? flattenUpstreamIps(upstreamResult.value)
        : null;
    if (snapshot.value.installed) void loadLogs();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
    loaded.value = true;
  }
}

async function run(name: string, action: () => Promise<AdguardStatus>) {
  if (busy.value) return;
  busy.value = name;
  try {
    applySnapshot(await action());
    await refresh();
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
    releaseInfo.value = await get_adguard_releases();
    localStorage.setItem(CHECKED_KEY, String(Date.now()));
    localStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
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
    const cached = localStorage.getItem(CACHE_KEY);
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
        logsRaw.value = "";
        return next;
      });
    },
  });
}

async function openPortal() {
  if (!snapshot.value.running) {
    message.warning(t("adguard.alert_off"));
    return;
  }
  const win = window.open("", "_blank");
  try {
    const ticket = await get_portal_ticket("adguard");
    const url = `${ticket.open_path}?ticket=${encodeURIComponent(ticket.ticket)}`;
    if (win) win.location.replace(url);
    message.success(t("adguard.open_opened"));
  } catch (error) {
    win?.close();
    notifyError(message, error);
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

async function loadLogs() {
  try {
    const body = await get_adguard_logs();
    logsRaw.value = body.logs ?? "";
  } catch {
    logsRaw.value = "";
  }
}

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  await loadLogs();
  logsLoading.value = false;
}

onMounted(async () => {
  syncTopbar();
  await refresh();
  if (snapshot.value.installed) await autoCheck();
});

onUnmounted(() => {
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page ad-page">
    <div class="pg-head ad-pg-head">
      <div>
        <h2 class="pg-title">{{ t("adguard.title") }}</h2>
        <div class="pg-lede">{{ t("adguard.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <NAlert v-if="loadError" type="error" :bordered="false" class="ad-alert">
      {{ loadError }}
    </NAlert>
    <NAlert
      v-else-if="!snapshot.supported"
      type="warning"
      :bordered="false"
      class="ad-alert"
    >
      {{ t("adguard.unsupported") }}
    </NAlert>

    <div v-if="loading && !loaded" class="ad-loading">
      <n-spin :description="t('common.loading')" />
    </div>
    <div v-else class="ad-body">
      <section class="ad-brick ad-readings">
        <div class="ad-bh">
          <span class="ad-bh-t">{{ t("adguard.readings_title") }}</span>
          <span class="ad-bh-s">{{ t("adguard.readings_note") }}</span>
        </div>
        <div class="ad-kvs">
          <div v-for="item in readings" :key="item.key" class="ad-kv">
            <span class="ad-kv-k">{{ item.label }}</span>
            <span class="ad-kv-v" :class="{ 'is-big': item.big }">
              {{ item.value
              }}<span v-if="item.unit" class="ad-kv-unit">{{ item.unit }}</span>
            </span>
          </div>
        </div>
      </section>

      <div class="ad-mid">
        <section class="ad-brick ad-config">
          <div class="ad-bh">
            <span class="ad-bh-t">{{ t("adguard.cfg_title") }}</span>
            <span class="ad-bh-s">{{ t("adguard.cfg_note") }}</span>
          </div>
          <div class="ad-cfg-rows">
            <div class="ad-cfg-row">
              <span class="ad-cfg-label">{{ t("adguard.cfg_listen") }}</span>
              <span class="ad-cfg-val">{{ listenText }}</span>
              <span class="ad-cfg-hint">{{
                t("adguard.cfg_listen_hint")
              }}</span>
            </div>
            <div class="ad-cfg-row">
              <span class="ad-cfg-label">{{ t("adguard.cfg_upstream") }}</span>
              <span class="ad-cfg-val ad-ell" :title="upstreamText">{{
                upstreamText
              }}</span>
              <span class="ad-cfg-hint">{{
                t("adguard.cfg_upstream_hint")
              }}</span>
            </div>
            <div class="ad-cfg-row">
              <span class="ad-cfg-label">{{ t("adguard.cfg_run") }}</span>
              <span class="ad-cfg-val"
                ><i class="ad-dot" :class="runDotClass"></i
                >{{ runStateText }}</span
              >
              <span class="ad-cfg-hint">{{ t("adguard.cfg_only_read") }}</span>
            </div>
          </div>
        </section>

        <section class="ad-brick ad-action">
          <div class="ad-bh">
            <span class="ad-bh-t">{{ t("adguard.action_title") }}</span>
            <span class="ad-bh-s">{{ t("adguard.action_note") }}</span>
          </div>
          <div class="ad-action-body">{{ t("adguard.action_body") }}</div>
          <div class="ad-action-foot">
            <NButton
              v-if="!snapshot.installed"
              type="primary"
              :loading="busy === 'install' || updateBusy"
              @click="openUpdatePanel"
            >
              {{ t("adguard.install") }}
            </NButton>
            <NButton
              v-else
              type="primary"
              :disabled="!snapshot.running"
              @click="openPortal"
            >
              {{ t("adguard.open") }}
            </NButton>
            <button
              v-if="snapshot.installed"
              type="button"
              class="ad-act"
              :disabled="Boolean(busy)"
              @click="toggleRunning"
            >
              {{ snapshot.running ? t("adguard.stop") : t("adguard.start") }}
            </button>
            <button
              type="button"
              class="ad-act"
              :disabled="updateBusy"
              @click="openUpdatePanel"
            >
              {{ t("adguard.action_update") }}
            </button>
            <button
              v-if="snapshot.installed"
              type="button"
              class="ad-act is-danger"
              :disabled="Boolean(busy)"
              @click="confirmUninstall"
            >
              {{ t("adguard.action_uninstall") }}
            </button>
          </div>
        </section>
      </div>

      <section class="ad-brick flat ad-recent">
        <div class="ad-recent-head">
          <span class="ad-bh-t">{{ t("adguard.recent_title") }}</span>
          <span class="ad-bh-s">{{ t("adguard.recent_note") }}</span>
          <span class="ad-recent-sp"></span>
          <button type="button" class="ad-act" @click="openLogs">
            {{ t("adguard.recent_full_logs") }}
          </button>
        </div>
        <div class="ad-tblh">
          <span class="ad-c-time">{{ t("adguard.col_time") }}</span>
          <span class="ad-c-object">{{ t("adguard.col_object") }}</span>
          <span class="ad-c-result">{{ t("adguard.col_result") }}</span>
          <span class="ad-c-elapsed">{{ t("adguard.col_elapsed") }}</span>
        </div>
        <div v-if="loading" class="ad-empty">
          {{ t("adguard.recent_loading") }}
        </div>
        <div v-else-if="!recentRows.length" class="ad-empty">
          {{ recentEmptyText }}
        </div>
        <div v-for="row in recentRows" :key="row.key" class="ad-trow">
          <span class="ad-c-time">{{ row.time }}</span>
          <span class="ad-c-object">{{ row.objectLabel }}</span>
          <span class="ad-c-result" :title="row.resultText">{{
            row.resultText
          }}</span>
          <span class="ad-c-elapsed">{{ row.elapsedText }}</span>
        </div>
      </section>
    </div>

    <NModal
      v-model:show="updateOpen"
      preset="card"
      :title="t('adguard.update_title')"
      style="width: 560px"
    >
      <div class="ad-panel">
        <div class="ad-panel-row">
          <span>{{ t("adguard.panel_current") }}</span>
          <strong>{{
            snapshot.current_version
              ? `v${snapshot.current_version}`
              : t("adguard.version_unknown")
          }}</strong>
        </div>
        <div class="ad-panel-row">
          <span>{{ t("adguard.panel_latest") }}</span>
          <strong>{{
            releaseInfo?.latest ? `v${releaseInfo.latest}` : "—"
          }}</strong>
        </div>
        <div class="ad-panel-row">
          <span>{{ t("adguard.panel_source") }}</span>
          <strong>{{ releaseInfo?.source || "—" }}</strong>
        </div>
        <div class="ad-panel-row ad-panel-stack">
          <span>{{ t("adguard.panel_target") }}</span>
          <NInput
            v-model:value="targetVersion"
            :placeholder="t('adguard.panel_target_ph')"
          />
        </div>
        <div class="ad-version-chips">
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
        <div class="ad-panel-row">
          <span>{{ t("adguard.panel_notify") }}</span>
          <NSwitch :value="notify" @update:value="saveUpdateNotify" />
        </div>
        <p class="ad-note">{{ t("adguard.panel_note") }}</p>
        <div v-if="installing" class="ad-msg">
          {{ t("adguard.install_wait") }}
        </div>
        <div v-if="updateError" class="ad-msg is-bad">{{ updateError }}</div>
      </div>
      <div class="ad-modal-foot">
        <span class="ad-note">{{ t("adguard.panel_hint") }}</span>
        <div class="ad-modal-actions">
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
      <div class="ad-panel">
        <div class="ad-panel-row">
          <span>{{ t("adguard.admin_user") }}</span>
          <strong>admin</strong>
        </div>
        <div class="ad-panel-row ad-panel-stack">
          <span>{{ t("adguard.admin_password") }}</span>
          <div class="ad-password-row">
            <NInput :value="adminPassword" readonly />
            <NButton secondary @click="copyPassword">
              {{ adminCopied ? t("adguard.copied") : t("adguard.copy") }}
            </NButton>
          </div>
        </div>
        <p class="ad-note">{{ t("adguard.admin_hint") }}</p>
      </div>
      <div class="ad-modal-foot">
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
      <pre class="ad-logs">{{
        logsLoading
          ? t("adguard.logs_loading")
          : logsRaw.trim() || t("adguard.logs_empty")
      }}</pre>
      <div class="ad-modal-foot">
        <span class="ad-note">{{ t("adguard.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("adguard.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.ad-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}
.ad-alert {
  flex: 0 0 auto;
}
.ad-loading {
  flex: 1 1 auto;
  min-height: 240px;
  display: flex;
  align-items: center;
  justify-content: center;
}
.ad-body {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.ad-brick {
  background: var(--v0-panel, #ffffff);
  border-radius: 14px;
  padding: 16px 20px;
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow: hidden;
}
.ad-brick.flat {
  padding: 0;
}
.ad-bh {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 8px;
  flex: 0 0 auto;
}
.ad-bh-t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}
.ad-bh-s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.ad-readings {
  height: 150px;
  flex: 0 0 150px;
}
.ad-kvs {
  display: flex;
  align-items: flex-end;
  gap: 32px;
  flex: 1;
  min-height: 0;
}
.ad-kv {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.ad-kv-k {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.ad-kv-v {
  font-size: 24px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1;
  color: var(--v0-txt, #161b23);
  white-space: nowrap;
}
.ad-kv-v.is-big {
  font-size: 30px;
  font-weight: 700;
}
.ad-kv-unit {
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
  margin-left: 4px;
  font-weight: 500;
}
.ad-mid {
  display: flex;
  gap: 12px;
  flex: 0 0 250px;
  min-height: 0;
}
.ad-config {
  flex: 1 1 0;
  min-width: 0;
}
.ad-action {
  flex: 0 0 620px;
}
.ad-cfg-rows {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.ad-cfg-row {
  flex: 1;
  min-height: 56px;
  display: flex;
  align-items: center;
  gap: 12px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.ad-cfg-row:last-child {
  border-bottom: 0;
}
.ad-cfg-label {
  width: 120px;
  flex: 0 0 120px;
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
}
.ad-cfg-val {
  flex: 0 0 300px;
  min-width: 0;
  height: 40px;
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 8px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ad-cfg-hint {
  flex: 1;
  min-width: 0;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ad-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 50%;
  display: inline-block;
}
.ad-dot.is-ok {
  background: var(--v0-ok, #15803d);
}
.ad-dot.is-warn {
  background: var(--v0-warn, #b45309);
}
.ad-dot.is-idle {
  background: #b9c2ce;
}
.ad-action-body {
  flex: 1;
  min-height: 0;
  font-size: 13px;
  color: var(--v0-mut, #6a7480);
  line-height: 1.7;
}
.ad-action-foot {
  display: flex;
  align-items: center;
  gap: 16px;
  flex: 0 0 auto;
  flex-wrap: wrap;
}
.ad-act {
  border: 0;
  background: none;
  padding: 0;
  font: inherit;
  font-size: 12px;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  white-space: nowrap;
}
.ad-act:hover:not(:disabled) {
  text-decoration: underline;
}
.ad-act:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
}
.ad-act.is-danger {
  color: var(--v0-bad, #b91c1c);
}
.ad-recent {
  flex: 1 1 0 !important;
  min-height: 0 !important;
}
.ad-recent-head {
  height: 52px;
  flex: 0 0 52px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.ad-recent-sp {
  flex: 1;
}
.ad-tblh,
.ad-trow {
  display: flex;
  align-items: center;
  min-width: 0;
  flex: 0 0 auto;
}
.ad-tblh {
  height: 36px;
  background: var(--v0-line2, #f1f4f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 11px;
}
.ad-trow {
  min-height: 56px;
  border-top: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
}
.ad-tblh > span,
.ad-trow > span {
  padding: 0 12px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  flex: 0 0 auto;
}
.ad-c-time {
  width: 120px;
}
.ad-c-object {
  width: 200px;
}
.ad-c-result {
  flex: 1 1 0 !important;
  min-width: 0;
}
.ad-c-elapsed {
  width: 100px;
}
.ad-empty {
  flex: 1;
  min-height: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
  padding: 24px;
}
.ad-ell {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ad-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.ad-panel-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: 13px;
}
.ad-panel-row strong {
  font-weight: 600;
  word-break: break-all;
}
.ad-panel-stack {
  flex-direction: column;
  align-items: stretch;
  gap: 8px;
}
.ad-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.ad-password-row,
.ad-modal-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.ad-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 16px;
  flex-wrap: wrap;
}
.ad-note {
  margin: 0;
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
  line-height: 1.6;
}
.ad-msg {
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
}
.ad-msg.is-bad {
  color: var(--v0-bad, #b91c1c);
}
.ad-logs {
  margin: 0;
  max-height: 360px;
  overflow: auto;
  padding: 12px;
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
  .ad-page > .ad-pg-head {
    display: none !important;
  }
  .ad-page > .ad-body {
    flex: 1 1 0 !important;
    min-height: 0 !important;
  }
  .pg-page.ad-page {
    flex: 1 1 auto;
    height: 100%;
    overflow: hidden;
  }
}
@media (max-width: 1519px) {
  .pg-page.ad-page {
    flex: 0 0 auto;
    height: auto;
  }
  .ad-readings {
    height: auto;
    flex: 0 0 auto;
  }
  .ad-kvs {
    flex-wrap: wrap;
    gap: 16px;
  }
  .ad-mid {
    flex: 0 0 auto;
    flex-direction: column;
  }
  .ad-action {
    flex: 0 0 auto;
  }
  .ad-brick {
    overflow: visible;
  }
  .ad-recent {
    flex: 0 0 auto !important;
    min-height: 320px !important;
  }
}
@media (max-width: 1100px) {
  .ad-tblh {
    display: none;
  }
  .ad-trow {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 12px;
    padding: 12px 16px;
  }
  .ad-trow > span {
    padding: 0;
    overflow: visible;
    white-space: normal;
    word-break: break-all;
  }
  .ad-trow .ad-c-result {
    grid-column: 1 / -1;
  }
  .ad-trow .ad-c-elapsed {
    width: auto;
    text-align: right;
  }
  .ad-cfg-row {
    flex-wrap: wrap;
    padding: 8px 0;
  }
  .ad-cfg-val {
    flex: 1 1 0;
  }
  .ad-cfg-hint {
    flex: 1 1 100%;
  }
}
</style>
