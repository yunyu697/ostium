<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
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
  NAlert,
  NButton,
  NInput,
  NModal,
  NPopconfirm,
  NSelect,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import { errorText, notifyError } from "@/lib/http/error";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const NOTIFY_KEY = "ostium.mosquitto.update.notify";
const CHECKED_KEY = "ostium.mosquitto.update.checkedAt";
/* 更新缓存必须落 localStorage：放 sessionStorage 时刷新或换标签即丢，
 * autoCheck 在 6h 窗口内查不到缓存直接 return，「有新版本」只在首访出现一次。 */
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
/* D 段的原料：systemd 日志尾部原文。首屏与刷新都要拉，
 * 只在弹窗里拉会让「最近认证事件」永远是空的。 */
const logsRaw = ref("");

const bindOptions = computed(() => [
  { label: "0.0.0.0", value: "0.0.0.0" },
  { label: "127.0.0.1", value: "127.0.0.1" },
]);

/* ---------- 读数 ---------- */

const service_text = computed(() => {
  if (!snapshot.value.installed) return t("mosquitto.val_missing");
  return snapshot.value.running
    ? t("mosquitto.val_running")
    : t("mosquitto.val_stopped");
});

const service_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  if (!snapshot.value.running) return "is-warn";
  return snapshot.value.health ? "" : "is-warn";
});

const listen_text = computed(() =>
  snapshot.value.installed
    ? `${snapshot.value.bind_address}:${snapshot.value.port}`
    : t("mosquitto.val_dash"),
);

const access_text = computed(() => {
  if (!snapshot.value.installed) return t("mosquitto.val_dash");
  const n = snapshot.value.users.length;
  if (snapshot.value.allow_anonymous) {
    return n
      ? `${t("mosquitto.val_anon")} · ${t("mosquitto.val_users_n", { n })}`
      : t("mosquitto.val_anon");
  }
  return t("mosquitto.val_users_n", { n });
});

const access_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  /* 匿名开放 + 零账号 = 谁都能收发，是这一页唯一常见的风险态。 */
  if (snapshot.value.allow_anonymous && !snapshot.value.users.length) {
    return "is-warn";
  }
  return "";
});

const persist_text = computed(() => {
  if (!snapshot.value.installed) return t("mosquitto.val_dash");
  return snapshot.value.persistence
    ? t("mosquitto.val_on")
    : t("mosquitto.val_off");
});

const persist_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  return snapshot.value.persistence ? "" : "is-warn";
});

const now_items = computed(() => [
  {
    k: t("mosquitto.stat_service"),
    v: service_text.value,
    tone: service_tone.value,
  },
  {
    k: t("mosquitto.stat_listen"),
    v: listen_text.value,
    tone: snapshot.value.installed ? "" : "is-off",
  },
  {
    k: t("mosquitto.stat_access"),
    v: access_text.value,
    tone: access_tone.value,
  },
  {
    k: t("mosquitto.stat_persist"),
    v: persist_text.value,
    tone: persist_tone.value,
  },
]);

/* ---------- 配置（脏计数逐字段比，不用 dirty 布尔） ---------- */

const changed_count = computed(() => {
  let n = 0;
  if (configForm.port !== snapshot.value.port) n += 1;
  if (configForm.bind_address !== snapshot.value.bind_address) n += 1;
  if (configForm.allow_anonymous !== snapshot.value.allow_anonymous) n += 1;
  if (configForm.persistence !== snapshot.value.persistence) n += 1;
  return n;
});

const canSave = computed(
  () =>
    snapshot.value.installed &&
    !busy.value &&
    configForm.port > 0 &&
    changed_count.value > 0,
);

/* ---------- 账号 ---------- */

const user_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("mosquitto.col_user"), w: "minmax(0, 1fr)" },
  { key: "act", label: t("mosquitto.col_actions"), w: "160px", align: "right" },
]);

const user_rows = computed(() =>
  snapshot.value.users.map((name) => ({ name })),
);

const users_empty_title = computed(() =>
  snapshot.value.installed
    ? t("mosquitto.users_empty_title")
    : t("mosquitto.users_off_title"),
);

const users_empty_hint = computed(() =>
  snapshot.value.installed
    ? t("mosquitto.users_empty_hint")
    : t("mosquitto.users_off_hint"),
);

/* ---------- 最近认证事件 ---------- */

type LogRow = {
  id: string;
  time: string;
  client: string;
  kind: string;
  tone: string;
  detail: string;
};

/* mosquitto 自己的行首是 `epoch秒: 正文`（journalctl -o cat 不带 systemd 前缀）；
 * 认不出前缀的行整行进「说明」，不造假时间。 */
function clock_of(sec: number): string {
  const at = new Date(sec * 1000);
  if (Number.isNaN(at.getTime())) return t("mosquitto.val_dash");
  return at.toLocaleTimeString("zh-CN", { hour12: false });
}

function classify(line: string, id: string): LogRow {
  const head = line.match(/^(\d{9,11}):\s*(.*)$/);
  const time = head ? clock_of(Number(head[1])) : t("mosquitto.val_dash");
  const body = head ? head[2] : line;
  const row = (
    kind: string,
    client: string,
    tone: string,
    detail: string,
  ): LogRow => ({
    id,
    time,
    client,
    kind,
    tone,
    detail,
  });

  let hit: RegExpMatchArray | null = null;
  /* 日志里 `Client NAME, disconnecting.` 这类行会把逗号带进 \$1，先剥尾标点 */
  const clean = (s: string) => s.replace(/[,.;:]+$/, "");
  if ((hit = body.match(/^New connection from (\S+) on port (\d+)/))) {
    return row(
      t("mosquitto.evt_attempt"),
      t("mosquitto.val_dash"),
      "is-off",
      `${hit[1]} · ${hit[2]}`,
    );
  }
  if ((hit = body.match(/^New client connected from (\S+) as (\S+)/))) {
    const user = body.match(/u'([^']*)'/)?.[1];
    return row(
      t("mosquitto.evt_connected"),
      clean(hit[2]),
      "",
      user ? `${hit[1]} · ${user}` : hit[1],
    );
  }
  if (
    /Bad username or password|not authori[sz]ed|Connection refused|认证失败/i.test(
      body,
    )
  ) {
    /* 认证失败的真实行是 `Client 10.0.0.99:51234 disconnected, not authorised.`，
     * 必须先于「已断开」判，否则会被读成正常断开。 */
    const client = body.match(/^Client (\S+)/)?.[1] ?? t("mosquitto.val_dash");
    return row(t("mosquitto.evt_auth_failed"), clean(client), "is-bad", body);
  }
  if ((hit = body.match(/^Client (\S+) disconnected/))) {
    return row(t("mosquitto.evt_disconnected"), clean(hit[1]), "is-off", body);
  }
  if ((hit = body.match(/^Client (\S+) closed its connection/))) {
    return row(t("mosquitto.evt_closed"), clean(hit[1]), "is-warn", body);
  }
  if ((hit = body.match(/^Socket error on client (\S+)/))) {
    return row(t("mosquitto.evt_socket"), clean(hit[1]), "is-bad", body);
  }
  if ((hit = body.match(/^Client (\S+) already connected/))) {
    return row(t("mosquitto.evt_duplicate"), clean(hit[1]), "is-warn", body);
  }
  if (
    /Starting|mosquitto version|Stopping|Shutting down|Loaded|Saving in-memory|listening on port/i.test(
      body,
    )
  ) {
    return row(
      t("mosquitto.evt_service"),
      t("mosquitto.val_dash"),
      "is-off",
      body,
    );
  }
  return row(t("mosquitto.evt_other"), t("mosquitto.val_dash"), "is-off", body);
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
  { key: "time", label: t("mosquitto.col_time"), w: "96px" },
  { key: "client", label: t("mosquitto.col_client"), w: "160px" },
  { key: "kind", label: t("mosquitto.col_kind"), w: "120px" },
  { key: "detail", label: t("mosquitto.col_detail"), w: "minmax(0, 1fr)" },
]);

const log_empty_title = computed(() =>
  snapshot.value.installed && snapshot.value.running
    ? t("mosquitto.log_empty_title")
    : t("mosquitto.log_empty_off_title"),
);

const log_empty_hint = computed(() =>
  snapshot.value.installed && snapshot.value.running
    ? t("mosquitto.log_empty_hint")
    : t("mosquitto.log_empty_off_hint"),
);

/* ---------- 更新 ---------- */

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

/* ---------- 基础动作 ---------- */

function num_of(v: string): number {
  const n = Number(String(v).replace(/[^\d.-]/g, ""));
  return Number.isFinite(n) ? n : 0;
}

/* 表单回填先判脏：有未保存改动时刷新不能把用户刚敲的值抹掉。
 * 保存 / 安装 / 卸载这类「快照就是准的」调用传 sync_form=true。 */
function applySnapshot(next: MosquittoStatus, sync_form = false) {
  const keep_form = !sync_form && changed_count.value > 0;
  snapshot.value = next;
  if (keep_form) return;
  configForm.port = next.port;
  configForm.bind_address = next.bind_address;
  configForm.allow_anonymous = next.allow_anonymous;
  configForm.persistence = next.persistence;
}

function discard() {
  configForm.port = snapshot.value.port;
  configForm.bind_address = snapshot.value.bind_address;
  configForm.allow_anonymous = snapshot.value.allow_anonymous;
  configForm.persistence = snapshot.value.persistence;
}

async function load_logs() {
  if (!snapshot.value.installed) {
    logsRaw.value = "";
    return;
  }
  try {
    const body = await get_mosquitto_logs(120);
    logsRaw.value = body.logs ?? "";
  } catch {
    logsRaw.value = "";
  }
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_mosquitto());
    await load_logs();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
  }
}

async function run(
  name: string,
  action: () => Promise<MosquittoStatus>,
  sync_form = false,
) {
  if (busy.value) return;
  busy.value = name;
  try {
    applySnapshot(await action(), sync_form);
    await load_logs();
  } catch (error) {
    notifyError(message, error);
  } finally {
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
    applySnapshot(next, true);
    message.success(t("mosquitto.config_ok"));
    await load_logs();
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function addUser() {
  if (busy.value || !newUser.value.trim()) return;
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
    notifyError(message, error);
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
    notifyError(message, error);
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
      await run(
        "uninstall",
        async () => {
          const next = await uninstall_mosquitto();
          message.success(t("mosquitto.uninstall_ok"));
          return next;
        },
        /* 卸载后配置表单没有意义了：留着会印「已改动 1 项」等一个不会发生的保存 */
        true,
      );
    },
  });
}

/* ---------- 更新与日志弹窗 ---------- */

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
    localStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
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
    const cached = localStorage.getItem(CACHE_KEY);
    if (cached) {
      try {
        releaseInfo.value = JSON.parse(cached);
      } catch {
        /* 缓存坏了就当没查过，下一条会重查 */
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
  const latest = (releaseInfo.value?.latest ?? "").trim().replace(/^v/, "");
  const target = raw.trim().replace(/^v/, "") || latest;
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
    applySnapshot(result, true);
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
  <div class="pg-page mq-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("mosquitto.title") }}</h1>
        <div class="pg-lede">{{ t("mosquitto.lede") }}</div>
      </div>
      <div class="mq-head">
        <PageFresh @refresh="refresh" />
        <!-- 页头顺序：刷新 → 检查更新 → 启动/停止；配置保存独立成组 -->
        <NButton
          v-if="snapshot.installed"
          size="small"
          :loading="updateBusy"
          :disabled="updateBusy"
          @click="openUpdatePanel(false)"
        >
          {{ checkUpdateText }}
        </NButton>
        <NButton
          v-if="snapshot.installed"
          size="small"
          :disabled="Boolean(busy)"
          :loading="busy === 'start' || busy === 'stop'"
          @click="toggleRunning"
        >
          {{ snapshot.running ? t("mosquitto.stop") : t("mosquitto.start") }}
        </NButton>
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">
            {{
              changed_count
                ? t("mosquitto.dirty_n", { n: changed_count })
                : t("mosquitto.saved_none")
            }}
          </span>
          <NButton
            size="small"
            quaternary
            :disabled="changed_count === 0"
            @click="discard"
          >
            {{ t("mosquitto.discard") }}
          </NButton>
          <NButton
            v-if="snapshot.installed"
            size="small"
            type="primary"
            :disabled="!canSave"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("mosquitto.save") }}
          </NButton>
          <NButton
            v-else
            size="small"
            type="primary"
            :loading="busy === 'install' || updateBusy"
            @click="openUpdatePanel(false)"
          >
            {{ t("mosquitto.install") }}
          </NButton>
        </div>
      </div>
    </div>

    <NAlert v-if="loadError" type="error" :bordered="false" class="mq-alert">
      {{ loadError }}
    </NAlert>
    <NAlert
      v-else-if="!snapshot.supported"
      type="warning"
      :bordered="false"
      class="mq-alert"
    >
      {{ t("mosquitto.unsupported") }}
    </NAlert>
    <NAlert
      v-else-if="snapshot.installed && !snapshot.running"
      type="warning"
      :bordered="false"
      class="mq-alert"
    >
      {{ t("mosquitto.alert_off") }}
    </NAlert>
    <NAlert
      v-else-if="snapshot.running && !snapshot.health"
      type="warning"
      :bordered="false"
      class="mq-alert"
    >
      {{ t("mosquitto.alert_health") }}
    </NAlert>
    <NAlert
      v-else-if="!snapshot.installed"
      type="info"
      :bordered="false"
      class="mq-alert"
    >
      {{ t("mosquitto.alert_missing") }}
    </NAlert>

    <!-- A 现场读数 -->
    <div class="pg-stats mq-stats">
      <div v-for="item in now_items" :key="item.k" class="pg-stat">
        <div class="tp">
          <span class="k">{{ item.k }}</span>
        </div>
        <span class="v" :class="item.tone">{{ item.v }}</span>
      </div>
    </div>

    <!-- B 客户端接入 -->
    <section class="pg-sec pg-sec--panel mq-cfg">
      <div class="pg-sec__head">
        {{ t("mosquitto.section_access") }}
        <span class="pg-note">
          {{
            snapshot.installed
              ? t("mosquitto.access_note")
              : t("mosquitto.access_off_note")
          }}
        </span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("mosquitto.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-group">{{ t("mosquitto.group_listen") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("mosquitto.field_port") }}</span>
            <div class="form-ctl">
              <NInput
                :value="String(configForm.port ?? '')"
                :placeholder="t('mosquitto.field_port_ph')"
                :disabled="!snapshot.installed"
                @update:value="(v: string) => (configForm.port = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("mosquitto.field_port_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("mosquitto.field_bind") }}</span>
            <div class="form-ctl">
              <NSelect
                v-model:value="configForm.bind_address"
                :options="bindOptions"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("mosquitto.field_bind_hint") }}</span>
          </div>
        </div>

        <div class="form-group">{{ t("mosquitto.group_behave") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("mosquitto.field_anonymous") }}</span>
            <div class="form-ctl">
              <NSwitch
                v-model:value="configForm.allow_anonymous"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("mosquitto.anonymous_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{
              t("mosquitto.field_persistence")
            }}</span>
            <div class="form-ctl">
              <NSwitch
                v-model:value="configForm.persistence"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("mosquitto.persistence_hint") }}</span>
          </div>
        </div>
      </div>
    </section>

    <!-- C 客户端账号 -->
    <section class="pg-sec pg-sec--panel mq-users">
      <div class="pg-sec__head">
        {{ t("mosquitto.section_users") }}
        <span class="pg-note">{{ t("mosquitto.users_note") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ user_rows.length }}</span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="mq-addrow">
          <div class="mq-addfield">
            <span class="mq-addlabel">{{ t("mosquitto.field_user") }}</span>
            <NInput
              v-model:value="newUser"
              :placeholder="t('mosquitto.user_ph')"
              :disabled="!snapshot.installed"
            />
          </div>
          <div class="mq-addfield">
            <span class="mq-addlabel">{{ t("mosquitto.field_password") }}</span>
            <NInput
              v-model:value="newPassword"
              type="password"
              show-password-on="click"
              :placeholder="t('mosquitto.password_ph')"
              :disabled="!snapshot.installed"
            />
          </div>
          <NButton
            :disabled="!snapshot.installed || !newUser.trim() || Boolean(busy)"
            :loading="busy === 'user'"
            @click="addUser"
          >
            {{ t("mosquitto.add_user") }}
          </NButton>
        </div>
        <p class="mq-note">{{ t("mosquitto.act_note") }}</p>

        <div class="mq-table">
          <ListTable
            :cols="user_cols"
            :rows="user_rows"
            density="line"
            :row-key="(row: any) => String(row.name)"
            :empty-title="users_empty_title"
            :empty-hint="users_empty_hint"
          >
            <template #cell-name="{ row }">
              <span class="mq-mono">{{ row.name }}</span>
            </template>
            <template #cell-act="{ row }">
              <NPopconfirm @positive-click="dropUser(row.name)">
                <template #trigger>
                  <button class="list-act" :disabled="Boolean(busy)">
                    {{ t("mosquitto.remove") }}
                  </button>
                </template>
                {{ t("mosquitto.remove_confirm", { name: row.name }) }}
              </NPopconfirm>
            </template>
          </ListTable>
        </div>

        <div v-if="snapshot.installed" class="mq-danger">
          <span class="mq-danger__t">{{ t("mosquitto.uninstall_note") }}</span>
          <button
            class="list-act is-danger"
            :disabled="Boolean(busy)"
            @click="confirmUninstall"
          >
            {{ t("mosquitto.uninstall") }}
          </button>
        </div>
      </div>
    </section>

    <!-- D 最近认证事件 -->
    <section class="pg-sec pg-sec--panel mq-log">
      <div class="pg-sec__head">
        {{ t("mosquitto.section_log") }}
        <span class="pg-note">{{ t("mosquitto.log_note") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ logRows.length }}</span>
          <button class="list-act" @click="openLogs">
            {{ t("mosquitto.logs_open") }}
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
            <span class="mq-mono">{{ row.time }}</span>
          </template>
          <template #cell-client="{ row }">
            <span class="mq-mono">{{ row.client }}</span>
          </template>
          <template #cell-kind="{ row }">
            <span class="list-st" :class="row.tone">{{ row.kind }}</span>
          </template>
          <template #cell-detail="{ row }">
            <span class="mq-dim mq-ell" :title="row.detail">{{
              row.detail
            }}</span>
          </template>
        </ListTable>
      </div>
    </section>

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
            :placeholder="t('mosquitto.panel_target_ph')"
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
        <p class="mq-note">{{ t("mosquitto.panel_note") }}</p>
        <div v-if="installing" class="mq-msg">
          {{ t("mosquitto.install_wait") }}
        </div>
        <div v-if="updateError" class="mq-msg is-bad">{{ updateError }}</div>
      </div>
      <div class="mq-modal-foot">
        <span class="mq-note">{{ t("mosquitto.panel_hint") }}</span>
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
            :disabled="!targetVersion.trim() && !releaseInfo?.latest"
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
        logsLoading ? t("mosquitto.logs_loading") : logsBody
      }}</pre>
      <div class="mq-modal-foot">
        <span class="mq-note">{{ t("mosquitto.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("mosquitto.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.mq-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.mq-page > * {
  flex: 0 0 auto;
}

.mq-head {
  display: flex;
  align-items: center;
  gap: 12px;
}

/* 读数条：颜色只承担状态。未安装的「—」与配置里的应然值都不能读成现状。 */
.mq-stats .v.is-off {
  color: var(--v0-mut);
}

.mq-stats .v.is-warn {
  color: var(--v0-warn);
}

.mq-stats .v.is-bad {
  color: var(--v0-bad);
}

/* T5 字段行：控件宽锁 300，不与说明抢宽度（同族页口径，N29 §3-23-b）。 */
.mq-cfg .form-row .form-ctl {
  flex: 0 0 300px;
}

.mq-addrow {
  display: flex;
  align-items: flex-end;
  gap: 12px;
}

.mq-addfield {
  display: flex;
  flex: 0 0 220px;
  flex-direction: column;
  gap: 6px;
}

.mq-addlabel {
  color: var(--v0-mut);
  font-size: 12px;
}

/* 窄窗：用户 + 密码两格 + 添加按钮在 390 档挤不进一行（220+220+按钮），折行并把两格放宽到各占一半 */
@media (max-width: 760px) {
  .mq-addrow {
    flex-wrap: wrap;
  }
  .mq-addfield {
    flex: 1 1 140px;
  }
}

.mq-note {
  margin: 0;
  color: var(--v0-mut);
  font-size: 12px;
  line-height: 1.6;
}

.mq-table {
  margin-top: 12px;
}

.mq-table :deep(.list-table) {
  border: 0;
  border-radius: 0;
  background: transparent;
}

/* 空态留白压到 28：默认 56 会把两句顶到段底。 */
.mq-users :deep(.list-empty),
.mq-log :deep(.list-empty) {
  padding: 28px 20px;
}

.mq-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
}

.mq-dim {
  color: var(--v0-mut);
  font-size: 12.5px;
}

.mq-ell {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 危险区：一屏只这一处红（移除账号能撤回，用普通文字链）。 */
.mq-danger {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 40px;
  margin-top: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--v0-line, #e4e8ed);
}

.mq-danger__t {
  min-width: 0;
  color: var(--v0-mut, #6a7480);
  font-size: 12.5px;
  line-height: 1.5;
}

.mq-danger .list-act {
  flex: 0 0 auto;
  margin-left: auto;
}

.mq-panel {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.mq-panel-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 32px;
  font-size: 13px;
}

.mq-panel-row > span {
  color: var(--v0-mut);
}

.mq-panel-row > strong {
  margin-left: auto;
  color: var(--v0-txt);
}

.mq-panel-stack {
  align-items: flex-start;
  flex-direction: column;
  gap: 6px;
}

.mq-panel-stack > strong,
.mq-panel-stack :deep(.n-input) {
  width: 100%;
  margin-left: 0;
}

.mq-source {
  word-break: break-all;
  font-size: 12.5px;
}

.mq-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.mq-msg {
  padding: 10px 12px;
  border: 1px solid var(--v0-line2, #dfe4ea);
  border-radius: 10px;
  color: var(--v0-mut);
  font-size: 12.5px;
  line-height: 1.6;
}

.mq-msg.is-bad {
  border-color: var(--v0-bad);
  color: var(--v0-bad);
}

.mq-modal-foot {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--v0-line, #e4e8ed);
}

.mq-modal-actions {
  display: flex;
  flex: 0 0 auto;
  gap: 8px;
  margin-left: auto;
}

.mq-logs {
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
