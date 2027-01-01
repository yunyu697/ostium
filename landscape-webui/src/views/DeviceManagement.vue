<script lang="ts" setup>
import type {
  DeviceGuardAuditEntry,
  DeviceGuardControl,
  DeviceGuardStateView,
  LanDeviceTrafficView,
  LanDeviceView,
} from "@landscape-router/types/api/schemas";
import { Add, Renew, Edit, Document } from "@vicons/carbon";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import EnrolledDeviceEditModal from "@/components/device/EnrolledDeviceEditModal.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_device_guard,
  get_device_guard_audit,
  get_lan_device_traffic,
  update_device_guard,
} from "@/api/lan_device";
import {
  get_management_access,
  update_management_access,
} from "@/api/management_access";
import { get_scope_snapshot, type EgressScope } from "@/api/wiring";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useLanDeviceStore } from "@/stores/lan_device";
import { formatSize } from "@/lib/util";

const { t } = useI18n();
const router = useRouter();
const enrolledDeviceStore = useEnrolledDeviceStore();
const lanDeviceStore = useLanDeviceStore();
const frontEndStore = useFrontEndStore();

const loading = ref(false);
/** 清单里当前选中的设备（T2 清单模式：选中才出上下文，未选中不占位）。 */
const selectedId = ref<string | null>(null);
const error = ref("");
const updatedAt = ref(0);
const scopes = ref<EgressScope[]>([]);
const trafficByEntry = ref<Record<string, LanDeviceTrafficView>>({});
const trafficLoading = ref(false);
const trafficAvailable = ref(true);
const trafficReason = ref("");

async function loadTraffic() {
  trafficLoading.value = true;
  try {
    const data = await get_lan_device_traffic();
    const map: Record<string, LanDeviceTrafficView> = {};
    for (const item of data.items) {
      map[item.entry_id] = item;
    }
    trafficByEntry.value = map;
    trafficAvailable.value = data.available;
    trafficReason.value = data.reason ?? "";
  } catch (e) {
    trafficByEntry.value = {};
    trafficAvailable.value = false;
    trafficReason.value = e instanceof Error ? e.message : String(e);
  } finally {
    trafficLoading.value = false;
  }
}

const guard_state = ref<DeviceGuardStateView | null>(null);
const guard_audit = ref<DeviceGuardAuditEntry[]>([]);
const guard_error = ref("");
const guard_notice = ref("");
const guard_pending = ref("");
const isolate_target = ref<LanDeviceView | null>(null);
const show_isolate_modal = ref(false);
const schedule_target = ref<LanDeviceView | null>(null);
const show_schedule_modal = ref(false);
const schedule_days = ref<number[]>([0, 1, 2, 3, 4, 5, 6]);
const schedule_start = ref("08:00");
const schedule_end = ref("22:00");
const schedule_error = ref("");
const quota_target = ref<LanDeviceView | null>(null);
const show_quota_modal = ref(false);
const quota_gb = ref("1");
const quota_error = ref("");

async function loadGuard() {
  guard_error.value = "";
  try {
    const [state, audit] = await Promise.all([
      get_device_guard(),
      get_device_guard_audit(20),
    ]);
    guard_state.value = state;
    guard_audit.value = audit.entries;
  } catch (e) {
    guard_error.value = e instanceof Error ? e.message : String(e);
  }
}

function guardKey(device: LanDeviceView): string {
  return (device.mac || `entry:${device.entry_id}`).toLowerCase();
}

function guardFor(device: LanDeviceView): DeviceGuardControl | null {
  const key = guardKey(device);
  return (
    guard_state.value?.controls.find(
      (control) =>
        control.key.toLowerCase() === key ||
        control.entry_id === device.entry_id,
    ) ?? null
  );
}

function formatMinute(value: number): string {
  return `${String(Math.floor(value / 60)).padStart(2, "0")}:${String(value % 60).padStart(2, "0")}`;
}

function guardLabel(device: LanDeviceView): string {
  const control = guardFor(device);
  if (!control) return "";
  if (control.mode === "isolate") return t("device_mgmt.guard_isolated");
  if (control.mode === "schedule" && control.schedule) {
    const window = `${formatMinute(control.schedule.start_minute)}–${formatMinute(control.schedule.end_minute)}`;
    return t(
      control.blocked
        ? "device_mgmt.guard_schedule_blocked"
        : "device_mgmt.guard_schedule_open",
      { window },
    );
  }
  if (control.mode === "quota" && control.quota) {
    return t(
      control.blocked
        ? "device_mgmt.guard_quota_blocked"
        : "device_mgmt.guard_quota_open",
      {
        used: formatSize(control.used_bytes ?? 0),
        limit: formatSize(control.quota.limit_bytes),
      },
    );
  }
  const until = control.until
    ? new Date(control.until).toLocaleTimeString([], {
        hour: "2-digit",
        minute: "2-digit",
      })
    : "—";
  return t("device_mgmt.guard_paused", { time: until });
}

function guardTagType(device: LanDeviceView): "error" | "warning" | "success" {
  const control = guardFor(device);
  if (!control) return "warning";
  if (control.mode === "isolate") return "error";
  if (control.mode === "schedule" && !control.blocked) return "success";
  if (control.mode === "quota" && !control.blocked) return "success";
  return "warning";
}

function guardOptions(device: LanDeviceView) {
  const control = guardFor(device);
  const options = [
    { label: t("device_mgmt.guard_pause_30"), key: "pause_minutes_30" },
    { label: t("device_mgmt.guard_pause_1h"), key: "pause_hour_1" },
    { label: t("device_mgmt.guard_pause_tomorrow"), key: "pause_tomorrow" },
    { label: t("device_mgmt.guard_schedule"), key: "schedule" },
    { label: t("device_mgmt.guard_quota"), key: "quota" },
  ];
  if (control) {
    options.push({ label: t("device_mgmt.guard_resume"), key: "resume" });
  }
  if (control?.mode !== "isolate") {
    options.push({ label: t("device_mgmt.guard_isolate"), key: "isolate" });
  }
  return options;
}

async function applyGuard(
  device: LanDeviceView,
  body: {
    action: "pause" | "isolate" | "schedule" | "quota" | "resume";
    duration?: "minutes_30" | "hour_1" | "tomorrow";
    schedule?: {
      days: number[];
      start_minute: number;
      end_minute: number;
    };
    quota?: {
      limit_bytes: number;
    };
  },
) {
  guard_pending.value = guardKey(device);
  guard_error.value = "";
  guard_notice.value = "";
  try {
    await update_device_guard(device.entry_id, body);
    await loadGuard();
    guard_notice.value =
      body.action === "resume"
        ? t("device_mgmt.guard_resumed_notice")
        : body.action === "isolate"
          ? t("device_mgmt.guard_isolated_notice")
          : body.action === "schedule"
            ? t("device_mgmt.guard_scheduled_notice")
            : body.action === "quota"
              ? t("device_mgmt.guard_quota_notice")
              : t("device_mgmt.guard_paused_notice");
  } catch (e) {
    guard_error.value = e instanceof Error ? e.message : String(e);
  } finally {
    guard_pending.value = "";
  }
}

function onGuardSelect(device: LanDeviceView, key: string | number) {
  const action = String(key);
  if (action === "isolate") {
    isolate_target.value = device;
    show_isolate_modal.value = true;
    return;
  }
  if (action === "resume") {
    applyGuard(device, { action: "resume" });
    return;
  }
  if (action === "schedule") {
    openSchedule(device);
    return;
  }
  if (action === "quota") {
    openQuota(device);
    return;
  }
  const duration = action.replace("pause_", "") as
    "minutes_30" | "hour_1" | "tomorrow";
  if (
    duration === "minutes_30" ||
    duration === "hour_1" ||
    duration === "tomorrow"
  ) {
    applyGuard(device, { action: "pause", duration });
  }
}

function openSchedule(device: LanDeviceView) {
  const control = guardFor(device);
  schedule_target.value = device;
  schedule_error.value = "";
  if (control?.mode === "schedule" && control.schedule) {
    schedule_days.value = [...control.schedule.days].sort((a, b) => a - b);
    schedule_start.value = formatMinute(control.schedule.start_minute);
    schedule_end.value = formatMinute(control.schedule.end_minute);
  } else {
    schedule_days.value = [0, 1, 2, 3, 4, 5, 6];
    schedule_start.value = "08:00";
    schedule_end.value = "22:00";
  }
  show_schedule_modal.value = true;
}

function parseMinute(value: string): number | null {
  const match = /^(\d{1,2}):(\d{2})$/.exec(value.trim());
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour > 23 || minute > 59) return null;
  return hour * 60 + minute;
}

async function confirmSchedule() {
  const device = schedule_target.value;
  if (!device) return;
  const start = parseMinute(schedule_start.value);
  const end = parseMinute(schedule_end.value);
  if (
    schedule_days.value.length === 0 ||
    start === null ||
    end === null ||
    start === end
  ) {
    schedule_error.value = t("device_mgmt.guard_schedule_invalid");
    return;
  }
  show_schedule_modal.value = false;
  schedule_target.value = null;
  schedule_error.value = "";
  await applyGuard(device, {
    action: "schedule",
    schedule: {
      days: [...schedule_days.value].sort((a, b) => a - b),
      start_minute: start,
      end_minute: end,
    },
  });
}

function openQuota(device: LanDeviceView) {
  const control = guardFor(device);
  quota_target.value = device;
  quota_error.value = "";
  if (control?.mode === "quota" && control.quota) {
    const gb = control.quota.limit_bytes / 1024 ** 3;
    quota_gb.value = String(Number(gb.toFixed(2)));
  } else {
    quota_gb.value = "1";
  }
  show_quota_modal.value = true;
}

async function confirmQuota() {
  const device = quota_target.value;
  if (!device) return;
  const raw = quota_gb.value.trim();
  if (!/^\d+(\.\d{1,2})?$/.test(raw)) {
    quota_error.value = t("device_mgmt.guard_quota_invalid");
    return;
  }
  const gb = Number(raw);
  const limit_bytes = Math.round(gb * 1024 ** 3);
  if (!Number.isFinite(limit_bytes) || limit_bytes <= 0) {
    quota_error.value = t("device_mgmt.guard_quota_invalid");
    return;
  }
  show_quota_modal.value = false;
  quota_target.value = null;
  quota_error.value = "";
  await applyGuard(device, { action: "quota", quota: { limit_bytes } });
}

async function confirmIsolate() {
  const device = isolate_target.value;
  show_isolate_modal.value = false;
  if (device) await applyGuard(device, { action: "isolate" });
  isolate_target.value = null;
}

function auditDeviceName(entry: DeviceGuardAuditEntry): string {
  const device = lanDeviceStore.devices.find(
    (item) =>
      item.entry_id === entry.entry_id ||
      (entry.mac && item.mac?.toLowerCase() === entry.mac.toLowerCase()),
  );
  if (device) return deviceName(device) || t("device_mgmt.unnamed");
  if (entry.mac) return frontEndStore.MASK_INFO(entry.mac);
  return "—";
}

function auditTime(ts: number): string {
  return new Date(ts).toLocaleString([], {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

const guardAuditRows = computed(() => [...guard_audit.value].reverse());

const show_edit_modal = ref(false);
const edit_rule_id = ref<string | null>(null);
const initial_values = ref<{
  mac?: string;
  ipv4?: string;
  name?: string;
  iface_name?: string;
}>({});

const mgmt_enabled = ref(false);
const mgmt_whitelist = ref("");
const mgmt_source = ref("");
const mgmt_https_port = ref(6443);
const mgmt_loading = ref(false);
const mgmt_saving = ref(false);
const mgmt_error = ref("");
const mgmt_saved = ref(false);

async function refresh(includeTraffic = true) {
  loading.value = true;
  error.value = "";
  try {
    const [snapshot] = await Promise.all([
      get_scope_snapshot(),
      lanDeviceStore.UPDATE_INFO(),
      enrolledDeviceStore.UPDATE_INFO(),
      includeTraffic ? loadTraffic() : Promise.resolve(),
      loadGuard(),
    ]);
    scopes.value = snapshot.items;
    updatedAt.value = Date.now();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

let timer: number | null = null;
let trafficTimer: number | null = null;
onMounted(async () => {
  await refresh();
  await loadManagementAccess();
  timer = window.setInterval(() => refresh(false), 30_000);
  trafficTimer = window.setInterval(loadTraffic, 300_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
  if (trafficTimer) window.clearInterval(trafficTimer);
});

// ── IPv4/IPv6 CIDR matching: scope ownership is source-CIDR based. ──
function ipv4ToInt(ip: string): number | null {
  const parts = ip.trim().split(".");
  if (parts.length !== 4) return null;
  const nums = parts.map((part) => Number(part));
  if (nums.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return null;
  return (
    ((nums[0] << 24) >>> 0) +
    ((nums[1] << 16) >>> 0) +
    ((nums[2] << 8) >>> 0) +
    nums[3]
  );
}

function ipv4InCidr(ip: string, cidr: string): boolean {
  const [base, bitsText] = cidr.trim().split("/");
  const bits = bitsText === undefined ? 32 : Number(bitsText);
  if (!Number.isInteger(bits) || bits < 0 || bits > 32) return false;
  const ipInt = ipv4ToInt(ip);
  const baseInt = ipv4ToInt(base);
  if (ipInt === null || baseInt === null) return false;
  if (bits === 0) return true;
  const mask = (0xffffffff << (32 - bits)) >>> 0;
  return (ipInt & mask) === (baseInt & mask);
}

function ipv6InCidr(ip: string, cidr: string): boolean {
  const [base, bitsText] = cidr.trim().split("/");
  const bits = bitsText === undefined ? 128 : Number(bitsText);
  if (!Number.isInteger(bits) || bits < 0 || bits > 128) return false;
  try {
    const ipValue = BigInt(`0x${expand(ip).replace(/:/g, "")}`);
    const baseValue = BigInt(`0x${expand(base).replace(/:/g, "")}`);
    if (bits === 0) return true;
    const mask = ((1n << 128n) - 1n) ^ ((1n << BigInt(128 - bits)) - 1n);
    return (ipValue & mask) === (baseValue & mask);
  } catch {
    return false;
  }
}

function expand(ip: string): string {
  const normalized = ip.trim().toLowerCase().split("%")[0];
  const parts = normalized.split("::");
  if (parts.length > 2) throw new Error("bad ipv6");
  const head = parts[0] ? parts[0].split(":") : [];
  const tail = parts[1] ? parts[1].split(":") : [];
  const fill = parts.length === 2 ? 8 - head.length - tail.length : 0;
  if (fill < 0) throw new Error("bad ipv6");
  const full = [...head, ...Array.from({ length: fill }, () => "0"), ...tail];
  if (full.length !== 8) throw new Error("bad ipv6");
  return full.map((part) => part.padStart(4, "0")).join(":");
}

function customScopeFor(device: LanDeviceView): EgressScope | null {
  const ipv4 = device.ipv4?.ip;
  for (const scope of scopes.value) {
    if (scope.scope_kind === "default_lan") continue;
    if (ipv4 && scope.ipv4_cidrs.some((c) => ipv4InCidr(ipv4, c))) {
      return scope;
    }
    if (
      device.ipv6_addrs.some((a) =>
        scope.ipv6_cidrs.some((c) => ipv6InCidr(a.ip, c)),
      )
    ) {
      return scope;
    }
  }
  return null;
}

function defaultScope(): EgressScope | null {
  return (
    scopes.value.find((scope) => scope.scope_kind === "default_lan") ?? null
  );
}

function scope_label(device: LanDeviceView): string {
  const custom = customScopeFor(device);
  if (custom) {
    const id = (custom.scope_ref || custom.scope_id).slice(0, 8);
    return t("device_mgmt.custom_scope", { id });
  }
  return defaultScope() ? t("device_mgmt.default_scope") : "—";
}

function deviceName(device: LanDeviceView): string {
  return enrolledDeviceStore.GET_NAME_WITH_FALLBACK(
    device.mac,
    device.display_name || device.hostname || "",
  );
}

function isNamed(device: LanDeviceView): boolean {
  return Boolean(deviceName(device));
}

function primaryIpv6(device: LanDeviceView): string {
  const rank = (source: string) =>
    source === "static"
      ? 0
      : source === "dhcpv6"
        ? 1
        : source === "slaac"
          ? 2
          : 3;
  return (
    [...device.ipv6_addrs].sort((a, b) => rank(a.source) - rank(b.source))[0]
      ?.ip ?? ""
  );
}

function addressText(device: LanDeviceView): string {
  const raw = device.ipv4?.ip || primaryIpv6(device);
  return raw ? frontEndStore.MASK_INFO(raw) : "—";
}

function addressSource(device: LanDeviceView): string {
  if (device.ipv4?.source) return device.ipv4.source;
  const sorted = [...device.ipv6_addrs].sort((a, b) =>
    a.source === "static" ? -1 : b.source === "static" ? 1 : 0,
  );
  return sorted[0]?.source ?? "";
}

/** 地址来源文案：接口给的是 `dhcp`，词表里那一项叫 `source_lease`；
 *  没对齐就会把 key 原样印在界面上（`lan_device.source_dhcp`）。 */
const SOURCE_KEY: Record<string, string> = {
  dhcp: "lease",
  static: "static",
  static_suffix: "static_suffix",
  arp: "arp",
  dhcpv6: "dhcpv6",
  slaac: "slaac",
  link_local: "link_local",
};

function sourceLabel(device: LanDeviceView): string {
  const source = addressSource(device);
  if (!source) return "";
  const key = SOURCE_KEY[source];
  return key ? t(`lan_device.source_${key}`) : source;
}

function deviceSubline(device: LanDeviceView): string {
  const parts: string[] = [];
  if (device.iface_name) parts.push(device.iface_name);
  if (device.mac) parts.push(frontEndStore.MASK_INFO(device.mac));
  return parts.join(" · ");
}

function agoText(ts: number): string {
  if (!ts) return "—";
  const sec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (sec < 60) return t("device_mgmt.just_now");
  const min = Math.floor(sec / 60);
  if (min < 60) return t("device_mgmt.ago_minutes", { n: min });
  const hour = Math.floor(min / 60);
  if (hour < 24) return t("device_mgmt.ago_hours", { n: hour });
  return t("device_mgmt.ago_days", { n: Math.floor(hour / 24) });
}

function seenText(device: LanDeviceView): string {
  return device.online
    ? t("device_mgmt.online_ago", { d: agoText(device.last_active) })
    : t("device_mgmt.offline_ago", { d: agoText(device.last_active) });
}

const sortedDevices = computed(() => {
  return [...lanDeviceStore.devices].sort((a, b) => {
    if (a.online !== b.online) return a.online ? -1 : 1;
    return (b.last_active ?? 0) - (a.last_active ?? 0);
  });
});

/** 当选中的设备消失（刷新后下线/被移出清单）时，抽屉自动收起，不留一个空壳。 */
const selectedDevice = computed<LanDeviceView | null>(() => {
  if (!selectedId.value) return null;
  return (
    sortedDevices.value.find(
      (device) => String(device.entry_id) === selectedId.value,
    ) ?? null
  );
});

/** 抽屉正文只在 v-if 命中时渲染；这里给模板一个非空视图，省掉满屏的 ! 断言。 */
const dv = computed(() => selectedDevice.value as LanDeviceView);

const stats = computed(() => {
  const list = lanDeviceStore.devices;
  const online = list.filter((device) => device.online).length;
  const onlyV6 = list.filter(
    (device) => !device.ipv4 && device.ipv6_addrs.length > 0,
  ).length;
  const customBound = list.filter((device) => customScopeFor(device)).length;
  const unnamed = list.filter((device) => !isNamed(device)).length;
  const leases = list.filter((device) => device.dhcp_lease).length;
  return { total: list.length, online, onlyV6, customBound, unnamed, leases };
});

const leaseFoot = computed(() =>
  stats.value.leases > 0
    ? t("device_mgmt.stat_lease_foot", { n: stats.value.leases })
    : t("device_mgmt.stat_lease_foot_none"),
);

const updatedText = computed(() =>
  updatedAt.value ? new Date(updatedAt.value).toLocaleTimeString() : "",
);

const trafficHint = computed(() => {
  if (trafficLoading.value) {
    return t("device_mgmt.traffic_loading");
  }
  if (!trafficAvailable.value) {
    return t("device_mgmt.traffic_unavailable", {
      reason: trafficReason.value || t("device_mgmt.traffic_reason_empty"),
    });
  }
  return t("device_mgmt.traffic_hint");
});

function trafficText(device: LanDeviceView, window: "24h" | "7d"): string {
  const item = trafficByEntry.value[device.entry_id];
  const stat = window === "24h" ? item?.traffic_24h : item?.traffic_7d;
  if (!stat) return "—";
  return t("device_mgmt.traffic_pair", {
    up: formatSize(stat.egress_bytes),
    down: formatSize(stat.ingress_bytes),
  });
}

function openDetail(device: LanDeviceView) {
  edit_rule_id.value = enrolledDeviceStore.GET_BINDING_ID(device.mac);
  initial_values.value = {
    mac: device.mac,
    ipv4: device.ipv4?.ip,
    name: deviceName(device),
    iface_name: device.iface_name,
  };
  show_edit_modal.value = true;
}

function openRuleChain(device: LanDeviceView) {
  if (!device.mac) return;
  const query: Record<string, string> = { src_mac: device.mac };
  if (device.ipv4?.ip) query.src_ipv4 = device.ipv4.ip;
  router.push({ name: "routes.rule-chain", query });
}

function openAdd() {
  edit_rule_id.value = null;
  initial_values.value = {};
  show_edit_modal.value = true;
}

async function loadManagementAccess() {
  mgmt_loading.value = true;
  mgmt_error.value = "";
  try {
    const view = await get_management_access();
    mgmt_enabled.value = view.config.enabled;
    mgmt_source.value = view.current_source;
    mgmt_https_port.value = view.panel_https_port ?? 6443;
    mgmt_whitelist.value = [
      ...view.config.ipv4_cidrs,
      ...view.config.ipv6_cidrs,
    ].join("\n");
  } catch (e) {
    mgmt_error.value = e instanceof Error ? e.message : String(e);
  } finally {
    mgmt_loading.value = false;
  }
}

async function saveManagementAccess() {
  mgmt_saving.value = true;
  mgmt_error.value = "";
  mgmt_saved.value = false;
  try {
    const lines = mgmt_whitelist.value
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    const ipv4_cidrs = lines.filter((line) => !line.includes(":"));
    const ipv6_cidrs = lines.filter((line) => line.includes(":"));
    await update_management_access({
      enabled: mgmt_enabled.value,
      ipv4_cidrs,
      ipv6_cidrs,
    });
    mgmt_saved.value = true;
    await loadManagementAccess();
  } catch (e) {
    mgmt_error.value = e instanceof Error ? e.message : String(e);
  } finally {
    mgmt_saving.value = false;
  }
}
</script>

<template>
  <div class="pg-page dm-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("device_mgmt.title") }}</h1>
        <div class="pg-lede">{{ t("device_mgmt.lede") }}</div>
      </div>
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button type="primary" @click="openAdd">
          <template #icon>
            <n-icon><Add /></n-icon>
          </template>
          {{ t("device_mgmt.add") }}
        </n-button>
      </div>
      <PageFresh @refresh="refresh" />
    </div>

    <n-alert v-if="error" type="error" :title="t('device_mgmt.error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="dm-error-text">{{ error }}</span>
        <n-button size="tiny" @click="refresh">{{
          t("device_mgmt.retry")
        }}</n-button>
      </n-flex>
    </n-alert>

    <n-alert
      v-if="guard_error"
      type="error"
      :title="t('device_mgmt.guard_error')"
    >
      <span class="dm-error-text">{{ guard_error }}</span>
    </n-alert>

    <n-alert
      v-if="guard_state && !guard_state.available"
      type="warning"
      :title="t('device_mgmt.guard_enforcement_error')"
    >
      <span class="dm-error-text">{{ guard_state.last_error }}</span>
    </n-alert>

    <n-alert
      v-if="guard_notice"
      type="success"
      closable
      :title="guard_notice"
      @close="guard_notice = ''"
    />

    <!-- 清单页的上下文抽屉走「挤压」不走「覆盖」：选中一行，主区让出 540，
         不选时 0 宽不占位。 -->
    <div class="dm-body">
      <div class="dm-main">
        <n-spin :show="loading" :description="t('device_mgmt.loading')">
          <n-flex vertical :size="16">
            <div class="pg-stats">
              <div class="pg-stat">
                <div class="tp">
                  <span class="ico" data-tone="ok">
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M4 12h16M8 2v6M16 2v6M8 16v6M16 16v6" />
                    </svg>
                  </span>
                  <span class="k">{{ t("device_mgmt.stat_online") }}</span>
                </div>
                <div class="v">{{ stats.online }}</div>
                <div class="f">
                  {{
                    t("device_mgmt.stat_online_foot", {
                      total: stats.total,
                      v6: stats.onlyV6,
                    })
                  }}
                </div>
              </div>

              <div class="pg-stat">
                <div class="tp">
                  <span class="ico" data-tone="prim">
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M4 6h16M4 12h16M4 18h16" />
                    </svg>
                  </span>
                  <span class="k">{{ t("device_mgmt.stat_scope") }}</span>
                </div>
                <div class="v">{{ stats.customBound }}</div>
                <div class="f">
                  {{
                    stats.customBound > 0
                      ? t("device_mgmt.stat_scope_foot")
                      : t("device_mgmt.stat_scope_foot_default")
                  }}
                </div>
              </div>

              <div class="pg-stat">
                <div class="tp">
                  <span class="ico" data-tone="warn">
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path
                        d="M12 4v9M12 17h.01M12 2a10 10 0 100 20 10 10 0 000-20z"
                      />
                    </svg>
                  </span>
                  <span class="k">{{ t("device_mgmt.stat_unknown") }}</span>
                </div>
                <div class="v">{{ stats.unnamed }}</div>
                <div class="f">
                  {{
                    stats.unnamed > 0
                      ? t("device_mgmt.stat_unknown_foot")
                      : t("device_mgmt.stat_unknown_foot_ok")
                  }}
                </div>
              </div>

              <div class="pg-stat">
                <div class="tp">
                  <span class="ico" data-tone="gray">
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M5 4h14v16H5zM9 8h6M9 12h6M9 16h3" />
                    </svg>
                  </span>
                  <span class="k">{{ t("device_mgmt.stat_lease") }}</span>
                </div>
                <div class="v">{{ stats.leases }}</div>
                <div class="f">{{ leaseFoot }}</div>
              </div>
            </div>

            <n-card class="m3-detail-card dm-card">
              <template #header>
                <div class="dm-card-title">
                  <strong>{{ t("device_mgmt.card_title") }}</strong>
                  <span class="dm-card-hint">{{ trafficHint }}</span>
                </div>
              </template>

              <n-empty
                v-if="!loading && sortedDevices.length === 0"
                :description="t('device_mgmt.empty')"
                class="dm-empty"
              >
                <template #extra>
                  <div class="dm-empty-hint">
                    {{ t("device_mgmt.empty_hint") }}
                  </div>
                </template>
              </n-empty>

              <div
                v-else
                class="dm-table"
                role="table"
                :aria-label="t('device_mgmt.title')"
              >
                <div class="dm-head" role="row">
                  <span role="columnheader">{{
                    t("device_mgmt.col_device")
                  }}</span>
                  <span role="columnheader">{{
                    t("device_mgmt.col_addr")
                  }}</span>
                  <span role="columnheader">{{
                    t("device_mgmt.col_traffic")
                  }}</span>
                  <span role="columnheader">{{
                    t("device_mgmt.col_scope")
                  }}</span>
                  <span role="columnheader">{{
                    t("device_mgmt.col_online")
                  }}</span>
                  <span role="columnheader" class="dm-head-ops">{{
                    t("device_mgmt.col_ops")
                  }}</span>
                </div>

                <div
                  v-for="device in sortedDevices"
                  :key="device.entry_id"
                  class="dm-row"
                  :class="{ 'is-sel': selectedId === String(device.entry_id) }"
                  role="row"
                  tabindex="0"
                  @click="selectedId = String(device.entry_id)"
                  @keydown.enter="selectedId = String(device.entry_id)"
                >
                  <div class="dm-cell dm-device" role="cell">
                    <div class="dm-device-name">
                      <span class="dm-dot" :data-online="device.online"></span>
                      <span class="dm-name-text">
                        {{ deviceName(device) || t("device_mgmt.unnamed") }}
                      </span>
                      <n-tag
                        v-if="device.device_id"
                        size="tiny"
                        type="info"
                        :bordered="false"
                      >
                        {{ t("device_mgmt.enrolled") }}
                      </n-tag>
                      <n-tag
                        v-if="guardFor(device)"
                        size="tiny"
                        :type="guardTagType(device)"
                        :bordered="false"
                      >
                        {{ guardLabel(device) }}
                      </n-tag>
                    </div>
                    <div class="dm-device-sub">{{ deviceSubline(device) }}</div>
                  </div>

                  <div
                    class="dm-cell dm-addr"
                    role="cell"
                    :data-label="t('device_mgmt.col_addr')"
                  >
                    <span class="dm-mono">{{ addressText(device) }}</span>
                    <n-tag
                      v-if="sourceLabel(device)"
                      size="tiny"
                      :bordered="false"
                    >
                      {{ sourceLabel(device) }}
                    </n-tag>
                    <n-tag
                      v-if="!device.ipv4 && device.ipv6_addrs.length > 0"
                      size="tiny"
                      :bordered="false"
                    >
                      {{ t("device_mgmt.only_v6") }}
                    </n-tag>
                  </div>

                  <div
                    class="dm-cell dm-traffic"
                    role="cell"
                    :data-label="t('device_mgmt.traffic_label')"
                  >
                    <div class="dm-traffic-lines">
                      <span class="dm-traffic-line">
                        <span class="dm-traffic-k">24h</span>
                        <span class="dm-traffic-v">{{
                          trafficText(device, "24h")
                        }}</span>
                      </span>
                      <span class="dm-traffic-line">
                        <span class="dm-traffic-k">7d</span>
                        <span class="dm-traffic-v">{{
                          trafficText(device, "7d")
                        }}</span>
                      </span>
                    </div>
                  </div>

                  <div
                    class="dm-cell dm-scope"
                    role="cell"
                    :data-label="t('device_mgmt.col_scope')"
                  >
                    <span
                      class="dm-scope-chip"
                      :data-custom="Boolean(customScopeFor(device))"
                    >
                      {{ scope_label(device) }}
                    </span>
                  </div>

                  <div
                    class="dm-cell dm-seen"
                    role="cell"
                    :data-label="t('device_mgmt.col_online')"
                  >
                    <span class="dm-seen-text" :data-online="device.online">
                      {{ seenText(device) }}
                    </span>
                  </div>

                  <div class="dm-cell dm-ops" role="cell">
                    <n-button text size="small" @click="openDetail(device)">
                      <template #icon>
                        <n-icon>
                          <Edit v-if="!isNamed(device)" />
                          <Document v-else />
                        </n-icon>
                      </template>
                      {{
                        isNamed(device)
                          ? t("device_mgmt.action_detail")
                          : t("device_mgmt.action_name")
                      }}
                    </n-button>
                    <n-button text size="small" @click="openRuleChain(device)">
                      <template #icon>
                        <n-icon>
                          <AppIcon role="flow" :size="14" />
                        </n-icon>
                      </template>
                      {{ t("device_mgmt.action_rule_chain") }}
                    </n-button>
                    <n-dropdown
                      trigger="click"
                      :options="guardOptions(device)"
                      :disabled="guard_pending === guardKey(device)"
                      @select="
                        (key: string | number) => onGuardSelect(device, key)
                      "
                    >
                      <n-button
                        text
                        size="small"
                        :loading="guard_pending === guardKey(device)"
                      >
                        {{ t("device_mgmt.action_guard") }}
                      </n-button>
                    </n-dropdown>
                  </div>
                </div>
              </div>
            </n-card>

            <n-card class="m3-detail-card dm-card">
              <template #header>
                <div class="dm-card-title">
                  <strong>{{ t("device_mgmt.mgmt_title") }}</strong>
                  <n-tag
                    size="small"
                    :type="mgmt_enabled ? 'success' : 'default'"
                    :bordered="false"
                  >
                    {{
                      mgmt_enabled
                        ? t("device_mgmt.mgmt_on")
                        : t("device_mgmt.mgmt_off")
                    }}
                  </n-tag>
                </div>
              </template>

              <n-spin :show="mgmt_loading" :description="t('common.loading')">
                <n-flex vertical :size="12">
                  <div class="dm-mgmt-switch form-switch-row">
                    <div class="form-switch-text">
                      <div class="dm-mgmt-title">
                        {{ t("device_mgmt.mgmt_enable") }}
                      </div>
                      <div class="dm-card-hint">
                        {{
                          t("device_mgmt.mgmt_enable_hint", {
                            port: mgmt_https_port,
                          })
                        }}
                      </div>
                    </div>
                    <n-switch
                      v-model:value="mgmt_enabled"
                      :disabled="mgmt_saving"
                    />
                  </div>

                  <n-input
                    v-model:value="mgmt_whitelist"
                    type="textarea"
                    :rows="3"
                    :disabled="!mgmt_enabled || mgmt_saving"
                    :placeholder="t('device_mgmt.mgmt_placeholder')"
                  />

                  <div v-if="mgmt_enabled" class="dm-card-hint">
                    {{
                      t("device_mgmt.mgmt_source", { ip: mgmt_source || "—" })
                    }}
                  </div>

                  <n-alert v-if="mgmt_error" type="error" :bordered="false">
                    {{ mgmt_error }}
                  </n-alert>
                  <n-alert
                    v-else-if="mgmt_saved"
                    type="success"
                    :bordered="false"
                  >
                    {{ t("device_mgmt.mgmt_saved") }}
                  </n-alert>

                  <n-flex justify="end">
                    <n-button
                      type="primary"
                      :loading="mgmt_saving"
                      :disabled="mgmt_loading"
                      @click="saveManagementAccess"
                    >
                      {{ t("device_mgmt.mgmt_save") }}
                    </n-button>
                  </n-flex>
                </n-flex>
              </n-spin>
            </n-card>

            <n-card class="m3-detail-card dm-card">
              <template #header>
                <div class="dm-card-title">
                  <strong>{{ t("device_mgmt.guard_audit_title") }}</strong>
                  <span class="dm-card-hint">{{
                    t("device_mgmt.guard_audit_hint")
                  }}</span>
                </div>
              </template>

              <div
                v-if="guardAuditRows.length === 0"
                class="dm-card-hint dm-audit-empty"
              >
                {{ t("device_mgmt.guard_audit_empty") }}
              </div>
              <div v-else class="dm-audit">
                <div class="dm-audit-head" role="row">
                  <span>{{ t("device_mgmt.guard_audit_time") }}</span>
                  <span>{{ t("device_mgmt.guard_audit_device") }}</span>
                  <span>{{ t("device_mgmt.guard_audit_action") }}</span>
                  <span>{{ t("device_mgmt.guard_audit_note") }}</span>
                </div>
                <div
                  v-for="entry in guardAuditRows"
                  :key="entry.id"
                  class="dm-audit-row"
                  role="row"
                >
                  <span class="dm-audit-time">{{ auditTime(entry.at) }}</span>
                  <span class="dm-audit-device">{{
                    auditDeviceName(entry)
                  }}</span>
                  <span class="dm-audit-action" :data-action="entry.action">
                    {{ t(`device_mgmt.audit_action_${entry.action}`) }}
                  </span>
                  <span class="dm-audit-note">{{ entry.note || "—" }}</span>
                </div>
              </div>
            </n-card>
          </n-flex>
        </n-spin>
      </div>

      <aside
        v-if="selectedDevice"
        class="dm-drawer"
        role="complementary"
        :aria-label="t('device_mgmt.drawer_scope')"
      >
        <div class="dm-drawer__head">
          <span class="dm-dot" :data-online="dv.online"></span>
          <div class="dm-drawer__tt">
            <div class="dm-drawer__title">
              {{ deviceName(dv) || t("device_mgmt.unnamed") }}
            </div>
            <div class="dm-drawer__sub">{{ addressText(dv) }}</div>
          </div>
          <button
            class="dm-drawer__x"
            type="button"
            :aria-label="t('device_mgmt.drawer_close')"
            @click="selectedId = null"
          >
            ×
          </button>
        </div>

        <div class="dm-drawer__body">
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_addr") }}</span>
            <span class="v">
              {{ addressText(dv) }}
              <em v-if="sourceLabel(dv)"> · {{ sourceLabel(dv) }} </em>
            </span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_mac") }}</span>
            <span class="v mono">{{
              frontEndStore.MASK_INFO(dv.mac) || "—"
            }}</span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_iface") }}</span>
            <span class="v">{{ dv.iface_name || "—" }}</span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_scope") }}</span>
            <span class="v">{{ scope_label(dv) }}</span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_seen") }}</span>
            <span class="v" :data-online="dv.online">
              {{ seenText(dv) }}
            </span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_traffic") }}</span>
            <span class="v dm-flow-lines">
              <span>24h {{ trafficText(dv, "24h") }}</span>
              <span>7d {{ trafficText(dv, "7d") }}</span>
            </span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_lease") }}</span>
            <span class="v">{{
              dv.dhcp_lease
                ? t("device_mgmt.drawer_lease_yes")
                : t("device_mgmt.drawer_lease_none")
            }}</span>
          </div>
          <div class="dm-kv">
            <span class="k">{{ t("device_mgmt.drawer_guard") }}</span>
            <span class="v">{{
              guardFor(dv) ? guardLabel(dv) : t("device_mgmt.drawer_guard_none")
            }}</span>
          </div>
        </div>

        <div class="dm-drawer__foot">
          <n-button size="small" @click="openDetail(dv)">
            {{ t("device_mgmt.drawer_more") }}
          </n-button>
          <n-button size="small" quaternary @click="openRuleChain(dv)">
            {{ t("device_mgmt.drawer_rule_chain") }}
          </n-button>
        </div>
      </aside>
    </div>

    <n-modal
      v-model:show="show_isolate_modal"
      preset="dialog"
      type="warning"
      :title="t('device_mgmt.guard_isolate_title')"
      :positive-text="t('device_mgmt.guard_isolate_confirm')"
      :negative-text="t('device_mgmt.cancel')"
      @positive-click="confirmIsolate"
    >
      <div class="dm-isolate-confirm">
        {{
          t("device_mgmt.guard_isolate_body", {
            name: isolate_target
              ? deviceName(isolate_target) || t("device_mgmt.unnamed")
              : "",
          })
        }}
      </div>
    </n-modal>

    <n-modal
      v-model:show="show_schedule_modal"
      preset="card"
      style="width: min(440px, 92vw)"
      :title="t('device_mgmt.guard_schedule_title')"
    >
      <n-flex vertical :size="16">
        <p class="dm-schedule-body">
          {{ t("device_mgmt.guard_schedule_body") }}
        </p>
        <div class="dm-schedule-field">
          <span class="dm-schedule-label">{{
            t("device_mgmt.guard_schedule_days")
          }}</span>
          <n-checkbox-group v-model:value="schedule_days">
            <n-flex :size="8" :wrap="true">
              <n-checkbox
                v-for="day in 7"
                :key="day"
                :value="day - 1"
                :label="t(`device_mgmt.guard_day_${day - 1}`)"
              />
            </n-flex>
          </n-checkbox-group>
        </div>
        <div class="dm-schedule-field">
          <span class="dm-schedule-label">{{
            t("device_mgmt.guard_schedule_window")
          }}</span>
          <n-flex :size="8" align="center">
            <n-input
              v-model:value="schedule_start"
              class="dm-schedule-time"
              maxlength="5"
              :placeholder="t('device_mgmt.guard_schedule_start')"
            />
            <span>–</span>
            <n-input
              v-model:value="schedule_end"
              class="dm-schedule-time"
              maxlength="5"
              :placeholder="t('device_mgmt.guard_schedule_end')"
            />
          </n-flex>
          <span class="dm-card-hint">{{
            t("device_mgmt.guard_schedule_hint")
          }}</span>
        </div>
        <n-alert v-if="schedule_error" type="error" :bordered="false">
          {{ schedule_error }}
        </n-alert>
        <n-flex justify="end" :size="8">
          <n-button @click="show_schedule_modal = false">
            {{ t("device_mgmt.cancel") }}
          </n-button>
          <n-button type="primary" @click="confirmSchedule">
            {{ t("device_mgmt.guard_schedule_confirm") }}
          </n-button>
        </n-flex>
      </n-flex>
    </n-modal>

    <n-modal
      v-model:show="show_quota_modal"
      preset="card"
      style="width: min(440px, 92vw)"
      :title="t('device_mgmt.guard_quota_title')"
    >
      <n-flex vertical :size="16">
        <p class="dm-schedule-body">
          {{ t("device_mgmt.guard_quota_body") }}
        </p>
        <div class="dm-schedule-field">
          <span class="dm-schedule-label">{{
            t("device_mgmt.guard_quota_limit")
          }}</span>
          <n-input v-model:value="quota_gb" maxlength="7">
            <template #suffix>GB</template>
          </n-input>
          <span class="dm-card-hint">{{
            t("device_mgmt.guard_quota_hint")
          }}</span>
        </div>
        <n-alert v-if="quota_error" type="error" :bordered="false">
          {{ quota_error }}
        </n-alert>
        <n-flex justify="end" :size="8">
          <n-button @click="show_quota_modal = false">
            {{ t("device_mgmt.cancel") }}
          </n-button>
          <n-button type="primary" @click="confirmQuota">
            {{ t("device_mgmt.guard_quota_confirm") }}
          </n-button>
        </n-flex>
      </n-flex>
    </n-modal>

    <EnrolledDeviceEditModal
      v-model:show="show_edit_modal"
      :rule_id="edit_rule_id"
      :initial-values="initial_values"
      @refresh="refresh"
    />
  </div>
</template>

<style scoped>
.dm-error-text {
  min-width: 0;
  word-break: break-word;
}

.dm-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.dm-card-title strong {
  font-size: 16px;
  font-weight: 600;
}

.dm-mgmt-switch {
  gap: 16px;
}

.dm-mgmt-switch .dm-card-hint {
  text-align: left;
}

.dm-mgmt-title {
  font-size: 14px;
  font-weight: 600;
}

.dm-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
  text-align: right;
}

.dm-empty {
  padding: 48px 0;
}

.dm-empty-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
  margin-top: 6px;
}

.dm-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.dm-audit {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.dm-audit-head,
.dm-audit-row {
  display: grid;
  grid-template-columns: 116px minmax(0, 1fr) 88px minmax(0, 1.4fr);
  gap: 12px;
  align-items: center;
  padding: 8px 4px;
  border-bottom: 1px solid var(--n-border-color);
  font-size: 12px;
}

.dm-audit-head {
  color: var(--n-text-color-3);
  padding-top: 10px;
  padding-bottom: 10px;
}

.dm-audit-time,
.dm-audit-note {
  color: var(--n-text-color-3);
  font-family: var(--n-font-family-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-audit-device {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-audit-action[data-action="isolate"],
.dm-audit-action[data-action="apply_failed"] {
  color: var(--n-error-color);
}

.dm-audit-action[data-action="pause"],
.dm-audit-action[data-action="quota"],
.dm-audit-action[data-action="quota_blocked"],
.dm-audit-action[data-action="expired"] {
  color: var(--n-warning-color);
}

.dm-audit-action[data-action="quota_reset"] {
  color: var(--n-success-color);
}

.dm-audit-empty {
  padding: 20px 0;
  text-align: left;
}

.dm-isolate-confirm {
  font-size: 14px;
  line-height: 1.7;
}
.dm-schedule-body {
  margin: 0;
  color: var(--n-text-color-2);
  line-height: 1.7;
}
.dm-schedule-field {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.dm-schedule-label {
  font-size: 13px;
  color: var(--n-text-color-3);
}
.dm-schedule-time {
  width: 96px;
}

.dm-head,
.dm-row {
  display: grid;
  grid-template-columns:
    minmax(0, 2.1fr) minmax(0, 1.65fr) minmax(0, 1.7fr) minmax(0, 1.15fr)
    minmax(0, 1fr) 148px;
  align-items: center;
  gap: 16px;
}

.dm-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.dm-head-ops {
  text-align: right;
}

.dm-row {
  min-height: 56px;
  padding: 8px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.dm-cell {
  min-width: 0;
}

.dm-traffic-lines {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.dm-traffic-line {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
}

.dm-traffic-k {
  flex: 0 0 auto;
  color: var(--n-text-color-3);
  font-family: var(--n-font-family-mono);
  font-size: 11px;
  line-height: 16px;
}

.dm-traffic-v {
  min-width: 0;
  overflow: hidden;
  color: var(--n-text-color-2);
  font-family: var(--n-font-family-mono);
  font-size: 12px;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-device-name {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.dm-name-text {
  font-weight: 600;
  font-size: 14px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-device-sub {
  margin-top: 3px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-family: var(--n-font-family-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.dm-dot[data-online="true"] {
  background: var(--n-success-color);
}

.dm-addr {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.dm-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
}

.dm-scope-chip {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 12px;
  background: var(--n-action-color, rgba(0, 0, 0, 0.05));
  color: var(--n-text-color-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dm-scope-chip[data-custom="true"] {
  background: var(--n-color-embedded);
  color: var(--n-text-color-1);
  box-shadow: inset 0 0 0 1px var(--n-border-color);
}

.dm-seen-text {
  font-size: 12px;
  color: var(--n-text-color-3);
}

.dm-seen-text[data-online="true"] {
  color: var(--n-text-color-2);
}

.dm-ops {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}

@media (max-width: 760px) {
  .dm-head {
    display: none;
  }

  .dm-row {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .dm-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .dm-device {
    display: block;
  }

  .dm-card-title {
    flex-wrap: wrap;
    gap: 4px;
  }

  .dm-card-hint {
    text-align: left;
  }

  .dm-addr,
  .dm-scope,
  .dm-seen,
  .dm-traffic {
    font-size: 12px;
    color: var(--n-text-color-2);
    justify-content: flex-start;
    flex-wrap: wrap;
  }

  .dm-addr::before,
  .dm-scope::before,
  .dm-seen::before,
  .dm-traffic::before {
    content: attr(data-label);
    flex: 0 0 64px;
    color: var(--n-text-color-3);
  }

  .dm-traffic {
    display: flex;
    align-items: flex-start;
  }

  .dm-traffic-lines {
    flex: 1;
  }

  .dm-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .dm-audit-head {
    display: none;
  }

  .dm-audit-row {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 12px;
    padding: 10px 2px;
  }

  .dm-audit-device,
  .dm-audit-note {
    grid-column: 1 / -1;
    white-space: normal;
  }

  .dm-audit-note {
    line-height: 1.5;
  }
}
</style>
