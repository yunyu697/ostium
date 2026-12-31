<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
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
  NAlert,
  NButton,
  NInput,
  NModal,
  NSwitch,
  useDialog,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import { errorText, notifyError } from "@/lib/http/error";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();

const NOTIFY_KEY = "ostium.guard.update.notify";
const CHECKED_KEY = "ostium.guard.update.checkedAt";
const CACHE_KEY = "ostium.guard.release.cache";
const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

const JAILS = ["sshd", "ostium-auth", "mosquitto-auth"] as const;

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
const loaded = ref(false);
const loadError = ref("");
const busy = ref("");
/* 被点中的防护面：C 段列它的封禁 IP，解封就地做（T5「选中即出该对象的动作」）。 */
const picked = ref<string>("sshd");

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
const auditRaw = ref("");

/* ---------- 读数 ---------- */

const service_text = computed(() => {
  if (!snapshot.value.installed) return t("guard.status_missing");
  return snapshot.value.running
    ? t("guard.status_running")
    : t("guard.status_stopped");
});

const service_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  return snapshot.value.running ? "" : "is-warn";
});

const health_text = computed(() => {
  if (!snapshot.value.installed) return t("guard.val_none");
  if (!snapshot.value.running) return t("guard.val_none");
  return snapshot.value.health
    ? t("guard.val_healthy")
    : t("guard.val_unhealthy");
});

const health_tone = computed(() => {
  if (!snapshot.value.installed || !snapshot.value.running) return "is-off";
  return snapshot.value.health ? "" : "is-bad";
});

/* 未安装时没有「在用」的防护面：配置对象里三条开关仍为 true，直接读会印成 3/3。 */
const jails_on = computed(() => {
  if (!snapshot.value.installed) return 0;
  const c = snapshot.value.config;
  if (!c) return 0;
  return (
    Number(Boolean(c.sshd)) +
    Number(Boolean(c.ostium)) +
    Number(Boolean(c.mosquitto))
  );
});

const jails_tone = computed(() => {
  if (!snapshot.value.installed) return "is-off";
  return jails_on.value === JAILS.length ? "" : "is-warn";
});

const anchor_steps = computed(() => [
  { label: t("guard.anchor_step_source") },
  { label: t("guard.anchor_step_count"), active: true },
  { label: t("guard.anchor_step_ban") },
]);

const anchor_effective = computed(() => {
  if (!loaded.value) return t("guard.anchor_effective_loading");
  if (loadError.value || !snapshot.value.supported) {
    return t("guard.anchor_effective_unknown");
  }
  if (!snapshot.value.installed) return t("guard.anchor_effective_missing");
  return t("guard.anchor_effective", {
    service: service_text.value,
    jails: jails_on.value,
    total: JAILS.length,
    bans: snapshot.value.banned_total,
  });
});

const now_items = computed(() => [
  {
    k: t("guard.stat_service"),
    v: service_text.value,
    tone: service_tone.value,
  },
  { k: t("guard.stat_health"), v: health_text.value, tone: health_tone.value },
  {
    k: t("guard.stat_jails"),
    v: `${jails_on.value}/${JAILS.length}`,
    tone: jails_tone.value,
  },
  {
    k: t("guard.stat_bans"),
    v: snapshot.value.installed
      ? String(snapshot.value.banned_total)
      : t("guard.val_none"),
    tone: snapshot.value.installed ? "" : "is-off",
  },
]);

/* ---------- 对象表 ---------- */

/* 三条防护面的字段都短，若给末列 minmax(0,1fr) 会吃掉近千像素、其余列挤在左侧
 * （N30 实测 132/96/112/110/110/946）。这里按内容长度分配比例，两档都铺得匀。 */
const object_cols = computed<ListColumn[]>(() => [
  { key: "target", label: t("guard.col_target"), w: "minmax(0, 1.5fr)" },
  { key: "port", label: t("guard.col_port"), w: "minmax(0, 0.9fr)" },
  { key: "state", label: t("guard.col_state"), w: "minmax(0, 1.1fr)" },
  { key: "failed", label: t("guard.col_failed"), w: "minmax(0, 1.3fr)" },
  { key: "total", label: t("guard.col_banned_total"), w: "minmax(0, 1fr)" },
  { key: "now", label: t("guard.col_banned_now"), w: "minmax(0, 1fr)" },
]);

function jailName(id: string): string {
  if (id === "sshd") return t("guard.jail_sshd");
  if (id === "ostium-auth") return t("guard.jail_ostium");
  if (id === "mosquitto-auth") return t("guard.jail_mosquitto");
  return id;
}

function jail_of(id: string): GuardJailStatus | null {
  return snapshot.value.jails.find((j) => j.id === id) ?? null;
}

function jail_state_text(jail: GuardJailStatus | null): string {
  if (!snapshot.value.installed) return t("guard.status_missing");
  if (!jail) return t("guard.val_none");
  if (!snapshot.value.running) return t("guard.state_service_off");
  if (!jail.enabled) return t("guard.state_off");
  return jail.active ? t("guard.state_on") : t("guard.state_inactive");
}

/* `.list-st` 的点色只承担状态：绿=生效、琥珀=关着、灰=没有。 */
function jail_state_tone(jail: GuardJailStatus | null): string {
  if (!snapshot.value.installed || !jail) return "is-off";
  if (!snapshot.value.running || !jail.enabled) return "is-off";
  return jail.active ? "" : "is-warn";
}

const objectRows = computed(() =>
  JAILS.map((id) => {
    const jail = jail_of(id);
    return {
      id,
      target: jailName(id),
      port:
        jail?.port ||
        (id === "sshd" ? "22" : id === "mosquitto-auth" ? "1883" : "80,443"),
      state: jail_state_text(jail),
      tone: jail_state_tone(jail),
      failed: jail
        ? `${jail.currently_failed} / ${jail.total_failed}`
        : t("guard.val_none"),
      total: jail ? String(jail.total_banned) : t("guard.val_none"),
      now: jail ? String(jail.currently_banned) : t("guard.val_none"),
    };
  }),
);

const pickedJail = computed(() => jail_of(picked.value));

const picked_bans = computed(() => pickedJail.value?.banned_ips ?? []);

/* ListTable 的 @select 抛的是行 key（不是行对象），按 key 落对象。 */
function pick_row(key: string) {
  picked.value = String(key);
}

/* ---------- 配置 ---------- */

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

/* 数值字段一律 n-input + 后缀（`n-input-number` 只在 blur 提交，改完直接点保存会吞值）。 */
function num_of(v: string | number): number {
  const n = Number(String(v).replace(/[^\d.-]/g, ""));
  return Number.isFinite(n) ? n : 0;
}

const changed_count = computed(() => {
  const base = snapshot.value.config ?? defaultConfig();
  let n = 0;
  if ((form.bantime ?? 0) !== base.bantime) n += 1;
  if ((form.findtime ?? 0) !== base.findtime) n += 1;
  if ((form.maxretry ?? 0) !== base.maxretry) n += 1;
  if (form.sshd !== base.sshd) n += 1;
  if (form.ostium !== base.ostium) n += 1;
  if (form.mosquitto !== base.mosquitto) n += 1;
  if (JSON.stringify(splitIgnore()) !== JSON.stringify(base.ignoreip ?? []))
    n += 1;
  return n;
});

const config_valid = computed(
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

const can_save = computed(
  () =>
    snapshot.value.installed &&
    !busy.value &&
    changed_count.value > 0 &&
    config_valid.value,
);

const version_note = computed(() =>
  snapshot.value.installed
    ? t("guard.version_note", {
        v: snapshot.value.current_version || t("guard.version_unknown"),
        unit: snapshot.value.unit,
      })
    : "",
);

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

/* ---------- 审计 ---------- */

/* audit 是 `/var/log/ostium/auth.log` 的尾部文本，行内形如
 * `2026-12-28 08:00:00 ostium_auth_failed ip=1.2.3.4 user=admin path=/...`。
 * 只按可识别的片段切，认不出的行整行放「说明」——格式变化时列不会互相错位。 */
const auditRows = computed(() => {
  const lines = auditRaw.value
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const tail = lines.slice(-5);
  return tail.map((line, index) => {
    const time =
      line.match(/^(\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2})/)?.[1] ?? "";
    const ip = line.match(/\bip=([^\s]+)/)?.[1] ?? "";
    let detail = line;
    if (time) detail = detail.slice(detail.indexOf(time) + time.length).trim();
    if (ip)
      detail = detail
        .replace(`ip=${ip}`, "")
        .replace("ostium_auth_failed", "")
        .trim();
    return {
      seq: String(index),
      time: time || t("guard.val_none"),
      ip: ip || t("guard.val_none"),
      kind: t("guard.evt_auth_failed"),
      detail: detail || line,
    };
  });
});

const audit_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("guard.col_time"), w: "160px" },
  { key: "ip", label: t("guard.col_ip"), w: "140px" },
  { key: "kind", label: t("guard.col_kind"), w: "120px" },
  { key: "detail", label: t("guard.col_detail") },
]);

const audit_empty_title = computed(() =>
  snapshot.value.installed
    ? t("guard.empty_audit_title")
    : t("guard.empty_audit_off_title"),
);

const audit_empty_hint = computed(() =>
  snapshot.value.installed
    ? t("guard.empty_audit_hint")
    : t("guard.empty_audit_off_hint"),
);

const object_empty_title = computed(() =>
  snapshot.value.installed
    ? t("guard.empty_objects_title")
    : t("guard.empty_objects_off_title"),
);

const guard_empty_action_label = computed(() =>
  snapshot.value.installed ? t("guard.logs_open") : t("guard.install"),
);

function guard_empty_action() {
  if (snapshot.value.installed) {
    void openLogs();
  } else {
    openUpdatePanel(false);
  }
}

/* ---------- 动作 ---------- */

/* 先判旧值是否脏，再换快照：先赋 snapshot 会让 changed_count 拿新 config 做基准，
 * 脏态被抹平后把旧 form 写回界面（改了半天的输入被刷新吞掉）。 */
function applySnapshot(next: GuardStatus, force = false) {
  const was_dirty = changed_count.value > 0;
  snapshot.value = next;
  if (force || !was_dirty) apply_form(next.config ?? defaultConfig());
}

function apply_form(config: GuardConfig) {
  form.bantime = config.bantime;
  form.findtime = config.findtime;
  form.maxretry = config.maxretry;
  form.ignoreip = [...config.ignoreip];
  form.sshd = config.sshd;
  form.ostium = config.ostium;
  form.mosquitto = config.mosquitto;
  ignoreText.value = config.ignoreip.join(" ");
}

function discard() {
  apply_form(snapshot.value.config ?? defaultConfig());
}

async function load_audit() {
  if (!snapshot.value.installed) {
    auditRaw.value = "";
    return;
  }
  try {
    const body = await get_fail2ban_logs(120);
    auditRaw.value = body.audit ?? "";
  } catch {
    auditRaw.value = "";
  }
}

async function refresh() {
  loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_fail2ban());
    await load_audit();
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    loading.value = false;
    loaded.value = true;
  }
}

async function run(
  name: string,
  action: () => Promise<GuardStatus>,
  force = false,
) {
  if (busy.value) return;
  busy.value = name;
  try {
    applySnapshot(await action(), force);
    await load_audit();
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

function toggleRunning() {
  const stop = snapshot.value.running;
  void run(stop ? "stop" : "start", () =>
    stop ? stop_fail2ban() : start_fail2ban(),
  );
}

async function saveConfig() {
  if (!config_valid.value) {
    message.warning(t("guard.config_invalid"));
    return;
  }
  busy.value = "save";
  try {
    applySnapshot(await save_fail2ban_config(formPayload()), true);
    message.success(t("guard.save_ok"));
    await load_audit();
  } catch (error) {
    notifyError(message, error);
  } finally {
    busy.value = "";
  }
}

async function unban(ip: string) {
  if (busy.value) return;
  const jail = picked.value;
  busy.value = `unban:${jail}:${ip}`;
  try {
    applySnapshot(await unban_fail2ban_ip(jail, ip), true);
    message.success(t("guard.unban_ok", { ip, jail: jailName(jail) }));
  } catch (error) {
    notifyError(message, error);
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
      await run(
        "uninstall",
        async () => {
          const next = await uninstall_fail2ban();
          message.success(t("guard.uninstall_ok"));
          return next;
        },
        true,
      );
    },
  });
}

/* ---------- 更新 ---------- */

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
    localStorage.setItem(CACHE_KEY, JSON.stringify(releaseInfo.value));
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
    applySnapshot(result, true);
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

async function openLogs() {
  logsOpen.value = true;
  logsLoading.value = true;
  unitLogs.value = "";
  try {
    const body = await get_fail2ban_logs();
    unitLogs.value = body.logs.trim() || t("guard.logs_empty");
    auditRaw.value = body.audit ?? "";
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
  <div class="pg-page gd-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("guard.title") }}</h1>
        <div class="pg-lede">{{ t("guard.lede") }}</div>
      </div>
      <div class="gd-head">
        <PageFresh @refresh="refresh" />
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">
            {{
              changed_count
                ? t("guard.dirty_n", { n: changed_count })
                : t("guard.saved_none")
            }}
          </span>
          <NButton
            size="small"
            quaternary
            :disabled="changed_count === 0"
            @click="discard"
          >
            {{ t("guard.discard") }}
          </NButton>
          <NButton
            v-if="snapshot.installed"
            size="small"
            type="primary"
            :disabled="!can_save"
            :loading="busy === 'save'"
            @click="saveConfig"
          >
            {{ t("guard.save") }}
          </NButton>
          <NButton
            v-else
            size="small"
            type="primary"
            :loading="busy === 'install' || updateBusy"
            @click="openUpdatePanel(false)"
          >
            {{ t("guard.install") }}
          </NButton>
        </div>
      </div>
    </div>

    <ConceptAnchor
      :what="t('guard.anchor_what')"
      :layer="t('guard.anchor_layer')"
      :impact="t('guard.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <NAlert v-if="loadError" type="error" :bordered="false" class="gd-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refresh()">
        {{ t("common.retry") }}
      </button>
    </NAlert>
    <NAlert
      v-else-if="!snapshot.supported"
      type="warning"
      :bordered="false"
      class="gd-alert"
    >
      {{ t("guard.unsupported") }}
    </NAlert>
    <NAlert
      v-else-if="snapshot.installed && !snapshot.running"
      type="warning"
      :bordered="false"
      class="gd-alert"
    >
      {{ t("guard.stopped_warn") }}
    </NAlert>
    <NAlert
      v-else-if="snapshot.running && !snapshot.health"
      type="warning"
      :bordered="false"
      class="gd-alert"
    >
      {{ t("guard.health_warn") }}
    </NAlert>
    <NAlert
      v-else-if="!snapshot.installed"
      type="info"
      :bordered="false"
      class="gd-alert"
    >
      {{ t("guard.install_hint") }}
    </NAlert>

    <!-- A 现场读数 -->
    <div class="pg-stats gd-stats">
      <div v-for="item in now_items" :key="item.k" class="pg-stat">
        <div class="tp">
          <span class="k">{{ item.k }}</span>
        </div>
        <span class="v" :class="item.tone">{{ item.v }}</span>
      </div>
    </div>

    <!-- A2 对象明细 -->
    <section class="pg-sec pg-sec--panel gd-objects">
      <div class="pg-sec__head">
        {{ t("guard.section_objects") }}
        <span class="pg-note">{{
          version_note || t("guard.objects_note")
        }}</span>
        <div v-if="snapshot.installed" class="pg-sec__act">
          <NButton
            size="small"
            :loading="updateBusy"
            :disabled="updateBusy"
            @click="openUpdatePanel(true)"
          >
            {{ checkUpdateText }}
          </NButton>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="object_cols"
          :rows="objectRows"
          density="line"
          :row-key="(row: any) => String(row.id)"
          :selected="picked"
          :empty-title="object_empty_title"
          :empty-hint="t('guard.empty_objects_hint')"
          :empty-label="guard_empty_action_label"
          empty-clickable
          @empty-action="guard_empty_action"
          @select="pick_row"
        >
          <template #cell-target="{ row }">
            <span class="gd-name">{{ row.target }}</span>
          </template>
          <template #cell-port="{ row }">
            <span class="gd-mono">{{ row.port }}</span>
          </template>
          <template #cell-state="{ row }">
            <span class="list-st" :class="row.tone">{{ row.state }}</span>
          </template>
          <template #cell-failed="{ row }">
            <span class="gd-mono">{{ row.failed }}</span>
          </template>
          <template #cell-total="{ row }">
            <span class="gd-mono">{{ row.total }}</span>
          </template>
          <template #cell-now="{ row }">
            <span class="gd-mono">{{ row.now }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- B 防护策略 -->
    <section class="pg-sec pg-sec--panel gd-cfg">
      <div class="pg-sec__head">
        {{ t("guard.section_cfg") }}
        <span class="pg-note">{{
          snapshot.installed ? t("guard.cfg_note") : t("guard.cfg_off_note")
        }}</span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("guard.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-group">{{ t("guard.group_window") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("guard.field_bantime") }}</span>
            <div class="form-ctl">
              <NInput
                :value="String(form.bantime ?? '')"
                :suffix="t('guard.unit_seconds')"
                :disabled="!snapshot.installed"
                @update:value="(v: string) => (form.bantime = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("guard.bantime_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("guard.field_findtime") }}</span>
            <div class="form-ctl">
              <NInput
                :value="String(form.findtime ?? '')"
                :suffix="t('guard.unit_seconds')"
                :disabled="!snapshot.installed"
                @update:value="(v: string) => (form.findtime = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("guard.findtime_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("guard.field_maxretry") }}</span>
            <div class="form-ctl">
              <NInput
                :value="String(form.maxretry ?? '')"
                :suffix="t('guard.unit_times')"
                :disabled="!snapshot.installed"
                @update:value="(v: string) => (form.maxretry = num_of(v))"
              />
            </div>
            <span class="form-hint">{{ t("guard.maxretry_hint") }}</span>
          </div>
        </div>

        <div class="form-group">{{ t("guard.group_surface") }}</div>
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("guard.jail_sshd") }}</span>
            <div class="form-ctl">
              <NSwitch
                v-model:value="form.sshd"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("guard.jail_sshd_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("guard.jail_ostium") }}</span>
            <div class="form-ctl">
              <NSwitch
                v-model:value="form.ostium"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("guard.jail_ostium_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("guard.jail_mosquitto") }}</span>
            <div class="form-ctl">
              <NSwitch
                v-model:value="form.mosquitto"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("guard.jail_mosquitto_hint") }}</span>
          </div>
        </div>

        <div class="form-grid">
          <div class="form-row is-span-2">
            <span class="form-label">{{ t("guard.field_ignoreip") }}</span>
            <div class="form-ctl is-wide">
              <NInput
                v-model:value="ignoreText"
                type="textarea"
                :autosize="{ minRows: 2, maxRows: 4 }"
                :disabled="!snapshot.installed"
              />
            </div>
            <span class="form-hint">{{ t("guard.ignore_hint") }}</span>
          </div>
        </div>
      </div>
    </section>

    <!-- C 封禁与启停 -->
    <section class="pg-sec pg-sec--panel gd-actsec">
      <div class="pg-sec__head">
        {{ t("guard.section_act") }}
        <span class="pg-note">{{ t("guard.act_note") }}</span>
        <div class="pg-sec__act">
          <button
            v-if="snapshot.installed"
            class="list-act"
            :disabled="Boolean(busy)"
            @click="toggleRunning"
          >
            {{ snapshot.running ? t("guard.stop") : t("guard.start") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div v-if="snapshot.installed" class="gd-act">
          <span class="gd-act__t">
            {{
              picked
                ? t("guard.act_picked", { jail: jailName(picked) })
                : t("guard.act_pick_first")
            }}
          </span>
        </div>
        <div v-if="picked_bans.length" class="gd-chips">
          <span v-for="ip in picked_bans" :key="ip" class="gd-chip">
            <span class="gd-chip__ip">{{ ip }}</span>
            <button
              class="list-act"
              :disabled="Boolean(busy)"
              @click="unban(ip)"
            >
              {{ t("guard.unban") }}
            </button>
          </span>
        </div>
        <p v-else class="gd-act__none">
          {{ snapshot.installed ? t("guard.act_no_ip") : t("guard.act_off") }}
        </p>
        <div v-if="snapshot.installed" class="gd-danger">
          <span class="gd-danger__t">{{ t("guard.uninstall_note") }}</span>
          <button
            class="list-act is-danger"
            :disabled="Boolean(busy)"
            @click="confirmUninstall"
          >
            {{ t("guard.uninstall") }}
          </button>
        </div>
      </div>
    </section>

    <!-- D 最近记录 -->
    <section class="pg-sec pg-sec--panel gd-audit">
      <div class="pg-sec__head">
        {{ t("guard.section_audit") }}
        <span class="pg-note">{{ t("guard.audit_note") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ auditRows.length }}</span>
          <button class="list-act" @click="openLogs">
            {{ t("guard.logs_open") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="audit_cols"
          :rows="auditRows"
          density="compact"
          :row-key="(row: any) => String(row.seq)"
          :empty-title="audit_empty_title"
          :empty-hint="audit_empty_hint"
          :empty-label="guard_empty_action_label"
          empty-clickable
          @empty-action="guard_empty_action"
        >
          <template #cell-time="{ row }">
            <span class="gd-mono">{{ row.time }}</span>
          </template>
          <template #cell-ip="{ row }">
            <span class="gd-mono">{{ row.ip }}</span>
          </template>
          <template #cell-kind="{ row }">{{ row.kind }}</template>
          <template #cell-detail="{ row }">
            <span class="gd-dim gd-ell" :title="row.detail">{{
              row.detail
            }}</span>
          </template>
        </ListTable>
      </div>
    </section>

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
        <div v-if="installing" class="gd-msg">
          {{ t("guard.install_wait") }}
        </div>
        <div v-if="updateError" class="gd-msg is-bad">{{ updateError }}</div>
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
        <pre
          class="gd-logs-empty gd-logs"
        ><template v-if="auditRaw">{{ auditRaw }}</template><template v-else>{{ t("guard.logs_empty") }} <button type="button" class="list-act" @click="openLogs">{{ t("guard.logs_reload") }}</button></template></pre>
      </div>
      <div class="gd-modal-foot">
        <span class="gd-hint">{{ t("guard.logs_hint") }}</span>
        <NButton @click="logsOpen = false">{{ t("guard.close") }}</NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
.gd-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}

.gd-page > * {
  flex: 0 0 auto;
}

.gd-head {
  display: flex;
  align-items: center;
  gap: 12px;
}

.gd-alert {
  margin: 0;
}

.gd-stats :deep(.pg-stat) {
  min-width: 0;
}

/* 说明长的行不压缩控件（§3-23 b）。 */
.gd-cfg .form-row .form-ctl {
  flex: 0 0 300px;
}

.gd-cfg .form-row .form-ctl.is-wide {
  flex: 1 1 0;
  max-width: none;
}

.gd-objects :deep(.list-table),
.gd-audit :deep(.list-table) {
  border: none;
  border-radius: 0;
}

/* 记录段随条数长高会把整页推过一屏；表体自己滚，段高封顶 5 行。 */
.gd-audit .pg-sec__body {
  max-height: 256px;
}

/* 空态默认 56 的上下留白顶到段底，本页压到 28 让两句居中。 */
.gd-audit .list-empty {
  padding: 28px 20px;
}

.gd-name {
  color: var(--v0-txt);
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gd-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
  color: var(--v0-txt);
  font-variant-numeric: tabular-nums;
}

.gd-dim {
  color: var(--v0-mut);
  font-size: 12.5px;
}

.gd-ell {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gd-act {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--v0-line);
}

.gd-act__t {
  color: var(--v0-txt);
  font-size: 12.5px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gd-act__none {
  margin: 10px 0 0;
  color: var(--v0-mut);
  font-size: 12.5px;
}

/* 危险区：原页有的「卸载」动作不能因为四段重排而消失（C 段末一行，代价写在左）。
 * 同屏只这一处红——「解封」是恢复性动作，不用 danger 色。 */
.gd-danger {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 40px;
  margin-top: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--v0-line, #e4e8ed);
}

.gd-danger__t {
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--v0-mut, #6a7480);
}

.gd-danger .list-act {
  margin-left: auto;
  flex: 0 0 auto;
}

.gd-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  padding-top: 10px;
}

.gd-chip {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--v0-line);
  border-radius: 999px;
  background: var(--v0-line2);
}

.gd-chip__ip {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  color: var(--v0-txt);
}

.gd-msg {
  margin-top: 10px;
  padding: 10px 12px;
  border: 1px solid var(--v0-line);
  border-radius: 10px;
  background: var(--v0-line2);
  color: var(--v0-txt2);
  font-size: 12px;
  line-height: 18px;
}

.gd-msg.is-bad {
  border-color: var(--v0-bad);
  color: var(--v0-bad);
}

.gd-panel {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.gd-panel-row {
  display: flex;
  align-items: center;
  gap: 12px;
  font-size: 12.5px;
  color: var(--v0-mut);
}

.gd-panel-stack {
  flex-direction: column;
  align-items: stretch;
  gap: 6px;
}

.gd-source {
  word-break: break-all;
}

.gd-version-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.gd-hint {
  margin: 0;
  color: var(--v0-mut);
  font-size: 12px;
  line-height: 18px;
}

.gd-modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 14px;
}

.gd-modal-actions {
  display: flex;
  gap: 8px;
}

.gd-logs-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-bottom: 12px;
}

.gd-logs {
  margin: 0;
  max-height: 220px;
  overflow: auto;
  padding: 10px 12px;
  border: 1px solid var(--v0-line);
  border-radius: 10px;
  background: var(--v0-line2);
  color: var(--v0-txt2);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
