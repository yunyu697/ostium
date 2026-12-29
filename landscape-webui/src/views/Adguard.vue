<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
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
  NAlert,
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
/* 更新缓存落 localStorage：放 sessionStorage 时刷新即丢，6h 窗口内再进页读不到缓存。 */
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
const logsRaw = ref("");

const service_text = computed(() => {
  if (!snapshot.value.installed) return t("adguard.val_missing");
  return snapshot.value.running
    ? t("adguard.val_running")
    : t("adguard.val_stopped");
});

const service_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  return snapshot.value.running ? "" : "is-warn";
});

const dns_text = computed(() =>
  snapshot.value.installed
    ? `127.0.0.1:${snapshot.value.dns_port}`
    : t("adguard.val_dash"),
);

const web_text = computed(() =>
  snapshot.value.installed
    ? `127.0.0.1:${snapshot.value.web_port}`
    : t("adguard.val_dash"),
);

/* 上游指回回环或 :53 会把 Ostium 的内置 DNS 绕成自己的上游，属于配置错误。 */
const upstream_warn = computed(() => {
  const value = snapshot.value.upstream;
  return (
    value.includes("127.0.0.1") ||
    value.includes("localhost") ||
    value.endsWith(":53")
  );
});

const upstream_text = computed(() => {
  if (!snapshot.value.installed) return t("adguard.val_dash");
  return snapshot.value.upstream || t("adguard.val_upstream_none");
});

const upstream_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  return upstream_warn.value ? "is-warn" : "";
});

const now_items = computed(() => [
  {
    k: t("adguard.stat_service"),
    v: service_text.value,
    tone: service_tone.value,
  },
  {
    k: t("adguard.stat_dns"),
    v: dns_text.value,
    tone: snapshot.value.installed ? "" : "is-off",
  },
  {
    k: t("adguard.stat_web"),
    v: web_text.value,
    tone: snapshot.value.installed ? "" : "is-off",
  },
  {
    k: t("adguard.stat_upstream"),
    v: upstream_text.value,
    tone: upstream_tone.value,
  },
]);

const run_note_text = computed(() =>
  snapshot.value.installed ? t("adguard.run_note") : t("adguard.run_off_note"),
);

const panel_url = computed(() =>
  snapshot.value.installed
    ? `http://127.0.0.1:${snapshot.value.web_port}`
    : t("adguard.val_dash"),
);

function read_value(raw: string): string {
  if (!snapshot.value.installed) return t("adguard.val_dash");
  return raw || t("adguard.val_dash");
}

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
    if (snapshot.value.installed) await loadLogs();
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
  if (snapshot.value.installed) await loadLogs();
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

/* ---------- D 段：journald 行解析 ---------- */

interface LogRow {
  id: string;
  time: string;
  level: string;
  source: string;
  detail: string;
  tone: string;
}

const LEVELS: Record<string, string> = {
  info: "adguard.lvl_info",
  warn: "adguard.lvl_warn",
  warning: "adguard.lvl_warn",
  error: "adguard.lvl_error",
  fatal: "adguard.lvl_error",
  debug: "adguard.lvl_debug",
};

function level_tone(level: string): string {
  if (level === "error" || level === "fatal") return "is-bad";
  if (level === "warn" || level === "warning") return "is-warn";
  if (level === "debug") return "is-off";
  return "";
}

/* AdGuard Home 的 journald 行形如 `2026/12/28 10:00:01.123 [info] dnsproxy: ...`。
 * 时间只取时刻（日期进不了 96 宽的列），级别认不出来就写「—」、整行原文进「说明」——
 * 不给假时间，也不把 `[info]` 之外的行硬归成某一级。 */
function classify(line: string, id: string): LogRow {
  const head = line.match(
    /^(\d{4}\/\d{2}\/\d{2})\s+(\d{2}:\d{2}:\d{2})(?:\.\d+)?\s+\[([A-Za-z]+)\]\s*(.*)$/,
  );
  if (!head) {
    return {
      id,
      time: t("adguard.val_dash"),
      level: t("adguard.val_dash"),
      source: t("adguard.val_dash"),
      detail: line,
      tone: "is-off",
    };
  }
  const level = head[3].toLowerCase();
  const body = head[4].trim();
  const src = body.match(/^([A-Za-z][\w.-]*):\s*(.*)$/);
  return {
    id,
    time: head[2],
    level: LEVELS[level] ? t(LEVELS[level]) : head[3],
    source: src ? src[1] : t("adguard.val_dash"),
    detail: src ? src[2] : body,
    tone: level_tone(level),
  };
}

const logRows = computed<LogRow[]>(() => {
  const lines = logsRaw.value
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const tail = lines.slice(-5);
  return tail
    .map((line, i) => classify(line, `log-${tail.length - i}`))
    .reverse();
});

const log_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("adguard.col_time"), w: "96px" },
  { key: "level", label: t("adguard.col_level"), w: "96px" },
  { key: "source", label: t("adguard.col_source"), w: "160px" },
  { key: "detail", label: t("adguard.col_detail"), w: "minmax(0, 1fr)" },
]);

const log_empty_title = computed(() => {
  if (!snapshot.value.installed) return t("adguard.log_empty_missing_title");
  if (!snapshot.value.running) return t("adguard.log_empty_off_title");
  return t("adguard.log_empty_title");
});

const log_empty_hint = computed(() => {
  if (!snapshot.value.installed) return t("adguard.log_empty_missing_hint");
  if (!snapshot.value.running) return t("adguard.log_empty_off_hint");
  return t("adguard.log_empty_hint");
});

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
  await refresh();
  if (snapshot.value.installed) await autoCheck();
});
</script>

<template>
  <div class="pg-page ad-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("adguard.title") }}</h1>
        <div class="pg-lede">{{ t("adguard.lede") }}</div>
      </div>
      <div class="ad-head">
        <PageFresh @refresh="refresh" />
        <!-- 主色只给唯一入口：本页没有保存线，所有配置都在 AdGuard 自己的面板里改 -->
        <NButton
          v-if="!snapshot.installed"
          size="small"
          type="primary"
          :loading="busy === 'install' || updateBusy"
          @click="openUpdatePanel"
        >
          {{ t("adguard.install") }}
        </NButton>
        <NButton
          v-else
          size="small"
          type="primary"
          :disabled="!snapshot.running"
          @click="openPortal"
        >
          {{ t("adguard.open") }}
        </NButton>
        <!-- 服务启停是对象级动作，与入口并列，不进任何段头 -->
        <NButton
          v-if="snapshot.installed"
          size="small"
          :disabled="Boolean(busy)"
          :loading="busy === 'start' || busy === 'stop'"
          @click="toggleRunning"
        >
          {{ snapshot.running ? t("adguard.stop") : t("adguard.start") }}
        </NButton>
        <NButton
          v-if="snapshot.installed"
          size="small"
          :loading="updateBusy"
          @click="openUpdatePanel"
        >
          {{ checkUpdateText }}
        </NButton>
      </div>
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
    <NAlert
      v-else-if="snapshot.installed && !snapshot.running"
      type="warning"
      :bordered="false"
      class="ad-alert"
    >
      {{ t("adguard.alert_off") }}
    </NAlert>
    <NAlert
      v-else-if="snapshot.running && !snapshot.enabled"
      type="warning"
      :bordered="false"
      class="ad-alert"
    >
      {{ t("adguard.alert_not_enabled") }}
    </NAlert>
    <NAlert
      v-else-if="!snapshot.installed"
      type="info"
      :bordered="false"
      class="ad-alert"
    >
      {{ t("adguard.alert_missing") }}
    </NAlert>

    <!-- A 现场读数 -->
    <div class="pg-stats ad-stats">
      <div v-for="item in now_items" :key="item.k" class="pg-stat">
        <div class="tp">
          <span class="k">{{ item.k }}</span>
        </div>
        <span class="v" :class="item.tone">{{ item.v }}</span>
      </div>
    </div>

    <!-- B 运行参数（只读：后端没有配置写接口） -->
    <section class="pg-sec pg-sec--panel ad-run">
      <div class="pg-sec__head">
        {{ t("adguard.section_run") }}
        <span class="pg-note">{{ run_note_text }}</span>
      </div>
      <div class="pg-sec__body">
        <div class="form-group">{{ t("adguard.group_listen") }}</div>
        <div class="form-grid is-single">
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_dns") }}</span>
            <div class="form-val is-mono">{{ dns_text }}</div>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_web") }}</span>
            <div class="form-val is-mono">{{ web_text }}</div>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_upstream") }}</span>
            <div class="form-val is-mono">
              {{ read_value(snapshot.upstream) }}
            </div>
          </div>
        </div>

        <div class="form-group">{{ t("adguard.group_files") }}</div>
        <div class="form-grid is-single">
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_config") }}</span>
            <div class="form-val is-mono">
              {{ read_value(snapshot.config_path) }}
            </div>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_binary") }}</span>
            <div class="form-val is-mono">
              {{ read_value(snapshot.binary_path) }}
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- C 管理员入口 -->
    <section class="pg-sec pg-sec--panel ad-admin">
      <div class="pg-sec__head">
        {{ t("adguard.section_admin") }}
        <span class="pg-note">{{ t("adguard.admin_note") }}</span>
      </div>
      <div class="pg-sec__body">
        <div class="form-grid is-single">
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_panel") }}</span>
            <div class="form-val is-mono">{{ panel_url }}</div>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("adguard.field_user") }}</span>
            <div class="form-val is-mono">{{ read_value("admin") }}</div>
          </div>
        </div>
        <p class="ad-note">{{ t("adguard.pass_src") }}</p>

        <div v-if="snapshot.installed" class="ad-danger">
          <span class="ad-danger__t">{{ t("adguard.uninstall_note") }}</span>
          <button
            class="list-act is-danger"
            :disabled="Boolean(busy)"
            @click="confirmUninstall"
          >
            {{ t("adguard.uninstall") }}
          </button>
        </div>
      </div>
    </section>

    <!-- D 最近事件 -->
    <section class="pg-sec pg-sec--panel ad-log">
      <div class="pg-sec__head">
        {{ t("adguard.section_log") }}
        <span class="pg-note">{{ t("adguard.log_note") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ logRows.length }}</span>
          <button class="list-act" @click="openLogs">
            {{ t("adguard.logs_open") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="log_cols"
          :rows="logRows"
          density="compact"
          :row-key="(row: any) => String(row.id)"
          :empty-title="log_empty_title"
          :empty-hint="log_empty_hint"
        >
          <template #cell-time="{ row }">
            <span class="ad-mono">{{ row.time }}</span>
          </template>
          <template #cell-level="{ row }">
            <span class="list-st" :class="row.tone">{{ row.level }}</span>
          </template>
          <template #cell-source="{ row }">
            <span class="ad-mono">{{ row.source }}</span>
          </template>
          <template #cell-detail="{ row }">
            <span class="ad-dim ad-ell" :title="row.detail">{{
              row.detail
            }}</span>
          </template>
        </ListTable>
      </div>
    </section>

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
}

.ad-page > * {
  flex: 0 0 auto;
}

.ad-head {
  display: flex;
  align-items: center;
  gap: 12px;
}

/* 读数条：颜色只承担状态。未安装的「—」不能读成读数。 */
.ad-stats .v.is-off {
  color: var(--v0-mut);
}

.ad-stats .v.is-warn {
  color: var(--v0-warn);
}

.ad-stats .v.is-bad {
  color: var(--v0-bad);
}

.ad-note {
  margin: 0;
  color: var(--v0-mut);
  font-size: 12px;
  line-height: 1.6;
}

.ad-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
}

.ad-dim {
  color: var(--v0-mut);
  font-size: 12.5px;
}

.ad-ell {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 危险区：一屏只这一处红。 */
.ad-danger {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 40px;
  margin-top: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--v0-line, #e4e8ed);
}

.ad-danger__t {
  min-width: 0;
  color: var(--v0-mut, #6a7480);
  font-size: 12.5px;
  line-height: 1.5;
}

.ad-danger .list-act {
  flex: 0 0 auto;
  margin-left: auto;
}

/* 空态留白压到 28：默认 56 会把两句顶到段底。 */
.ad-log :deep(.list-empty) {
  padding: 28px 20px;
}

.ad-panel {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.ad-panel-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 32px;
  font-size: 13px;
}

.ad-panel-row > span {
  color: var(--v0-mut);
}

.ad-panel-row > strong {
  margin-left: auto;
  color: var(--v0-txt);
}

.ad-panel-stack {
  align-items: flex-start;
  flex-direction: column;
  gap: 6px;
}

.ad-panel-stack > strong,
.ad-panel-stack :deep(.n-input) {
  width: 100%;
  margin-left: 0;
}

.ad-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.ad-msg {
  padding: 10px 12px;
  border: 1px solid var(--v0-line2, #dfe4ea);
  border-radius: 10px;
  color: var(--v0-mut);
  font-size: 12.5px;
  line-height: 1.6;
}

.ad-msg.is-bad {
  border-color: var(--v0-bad);
  color: var(--v0-bad);
}

.ad-modal-foot {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--v0-line, #e4e8ed);
}

.ad-modal-actions {
  display: flex;
  flex: 0 0 auto;
  gap: 8px;
  margin-left: auto;
}

.ad-password-row {
  display: flex;
  gap: 8px;
  width: 100%;
}

.ad-password-row :deep(.n-input) {
  flex: 1 1 auto;
}

.ad-logs {
  max-height: 420px;
  margin: 0;
  padding: 12px;
  overflow: auto;
  border-radius: 10px;
  background: var(--v0-soft, #f6f8fa);
  color: var(--v0-txt);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.65;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
