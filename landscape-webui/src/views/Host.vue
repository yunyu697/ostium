<script setup lang="ts">
/**
 * `/host` 主机对象家页（帧 `docs/design/v0/screens.html#p-host`）。
 * 四个页签（概览 / 服务网关 / 内存 / 电源与磁盘）归本对象；本页只放主机自身读数。
 * 所有读数来自已有真源接口，缺失一律显示「未接入 / 尚未采集」，不补 0。
 */
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import type {
  LandscapeStatus,
  LandscapeSystemInfo,
} from "@landscape-router/types/api/schemas";
import type { AppKind, KernelInfo } from "@/api/apps";
import type { BackupTarget } from "@/api/platform";
import type {
  GatewayStatus,
  HttpUpstreamRuleConfig,
} from "@landscape-router/types/api/schemas";
import type { ConfigRevisionList } from "@/api/systemConfigRevision";
import type { PowerHealthSnapshot, UpsView } from "@/api/systemPowerHealth";
import type { MemorySnapshot } from "@landscape-router/types/api/schemas";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import { get_kernel } from "@/api/apps";
import { get_gateway_rules, get_gateway_status } from "@/api/gateway";
import { list_backups } from "@/api/platform";
import { get_memory_modules } from "@/api/self_monitor";
import { get_sysinfo, interval_fetch_info } from "@/api/sys";
import { list_alerts, type AlertEvent } from "@/api/systemAlerts";
import { list_config_revisions } from "@/api/systemConfigRevision";
import { get_power_health } from "@/api/systemPowerHealth";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import { get_service_status_label } from "@/lib/network/services";
import {
  format_bytes,
  format_hhmm,
  format_mmdd,
  format_uptime_secs,
  host_overview_model,
  type HostOverviewInput,
} from "@/lib/host/host_overview";

const { t } = useI18n();
const router = useRouter();
const update = useSystemUpdateStore();

const sysinfo = ref<LandscapeSystemInfo | null>(null);
const status = ref<LandscapeStatus | null>(null);
const power = ref<PowerHealthSnapshot | null>(null);
const kernels = ref<Partial<Record<AppKind, string>>>({});
const revisions = ref<ConfigRevisionList | null>(null);
const backups = ref<BackupTarget[] | null>(null);
const gateway_status = ref<GatewayStatus | null>(null);
const gateway_rules = ref<HttpUpstreamRuleConfig[] | null>(null);
const memory = ref<MemorySnapshot | null>(null);
const events = ref<AlertEvent[] | null>(null);
const loading = ref(true);
const load_error = ref(false);
const loaded_at = ref("");

async function safe<T>(p: () => Promise<T>): Promise<T | null> {
  try {
    return await p();
  } catch {
    return null;
  }
}

function revision_meta() {
  const list = revisions.value?.revisions ?? [];
  const cur = list.find((r) => r.current) ?? list[0] ?? null;
  const i = cur ? list.findIndex((r) => r.id === cur.id) : -1;
  return { cur, prev: i >= 0 ? (list[i + 1] ?? null) : null };
}

const overview_input = computed<HostOverviewInput>(() => {
  const { cur, prev } = revision_meta();
  const targets = backups.value ?? null;
  let backup_total: number | null = null;
  let backup_latest: number | null = null;
  if (targets) {
    backup_total = 0;
    for (const target of targets) {
      const files = target.backups ?? [];
      backup_total += files.length;
      for (const f of files) {
        const at = f.created_at ?? 0;
        if (at && (backup_latest === null || at > backup_latest)) {
          backup_latest = at;
        }
      }
    }
  }
  return {
    sysinfo: sysinfo.value,
    status: status.value,
    power: power.value,
    kernel_versions: kernels.value,
    version: update.current || sysinfo.value?.landscape_version || null,
    revision_sha256: cur?.sha256 ?? null,
    revision_prev_sha256: prev?.sha256 ?? null,
    backup_count: backup_total,
    backup_latest,
  };
});

const model = computed(() => host_overview_model(overview_input.value));

function pct(v: number | null, digits = 0): string {
  return v === null ? "—" : `${v.toFixed(digits)}%`;
}

function temp(v: number | null): string {
  return v === null ? "—" : `${v.toFixed(0)} °C`;
}

const mem_text = computed(() => {
  const r = model.value.readings;
  if (r.mem_used_bytes === null || r.mem_pct === null) return "—";
  return t("host.mem_value", {
    used: format_bytes(r.mem_used_bytes),
    pct: Math.round(r.mem_pct),
  });
});

const uptime_text = computed(() => {
  const u = format_uptime_secs(model.value.readings.uptime_secs);
  if (u.unit === "day") {
    return `${u.value} ${t("host.unit_day")}`;
  }
  if (u.unit === "hour") {
    return `${u.value} ${t("host.unit_hour")}`;
  }
  return "—";
});

const smart_text = computed(() => {
  const s = model.value.readings.disk_state;
  if (s === "ok") return t("host.smart_ok");
  if (s === "warn") return t("host.smart_warn");
  return t("host.unknown");
});

const gateway_text = computed(() => {
  const st = gateway_status.value;
  if (!st) return t("host.gateway_na");
  const label = get_service_status_label(st.status, t) || t("host.gateway_na");
  const rules =
    typeof st.rule_count === "number"
      ? st.rule_count
      : gateway_rules.value
        ? gateway_rules.value.length
        : "—";
  return t("host.gateway_sub", { status: label, rules });
});

const memory_text = computed(() => {
  const rss = memory.value?.meta?.process_rss_bytes ?? null;
  if (rss === null) return t("host.memory_na");
  const total = model.value.readings.mem_total_bytes;
  const share =
    total !== null && total > 0 ? `${Math.round((rss / total) * 100)}%` : "—";
  return t("host.memory_sub", { rss: format_bytes(rss), pct: share });
});

function ups_label(ups: UpsView | undefined): string {
  if (!ups || !ups.available) return t("host.unknown");
  if (ups.state === "online") return t("host.ups_online");
  if (ups.state === "low_battery") return t("host.ups_low");
  if (ups.state === "on_battery") return t("host.ups_battery");
  return t("host.unknown");
}

const power_text = computed(() => {
  const snap = power.value;
  if (!snap) return t("host.power_na");
  const d = snap.disk;
  const temp =
    d && d.available && typeof d.temperature_c === "number"
      ? `${d.temperature_c.toFixed(0)} °C`
      : t("host.unknown");
  const at = snap.updated_at
    ? format_hhmm(snap.updated_at)
    : t("host.not_collected");
  return t("host.power_sub", { ups: ups_label(snap.ups), temp, at });
});

const profile_rows = computed(() => {
  const p = model.value.profile;
  let fingerprint = t("host.fp_unknown");
  if (p.fingerprint) {
    const rel =
      p.fingerprint_rel === "same"
        ? t("host.fp_same")
        : p.fingerprint_rel === "changed"
          ? t("host.fp_changed")
          : p.fingerprint_rel === "single"
            ? t("host.fp_single")
            : t("host.fp_unknown");
    fingerprint = `${p.fingerprint} · ${rel}`;
  }
  let backup = t("host.backup_na");
  if (p.backup_count !== null) {
    backup =
      p.backup_count > 0
        ? t("host.backup_value", {
            n: p.backup_count,
            date: format_mmdd(p.backup_latest),
          })
        : t("host.backup_none");
  }
  return [
    { key: "device", label: t("host.device"), value: p.device ?? "—" },
    { key: "system", label: t("host.system"), value: p.system ?? "—" },
    { key: "kernel", label: t("host.kernel"), value: p.kernel ?? "—" },
    { key: "version", label: t("host.version"), value: p.version ?? "—" },
    { key: "fp", label: t("host.fingerprint"), value: fingerprint },
    { key: "backup", label: t("host.backup"), value: backup },
  ];
});

function result_label(e: AlertEvent): string {
  if (e.resolved) return t("host.result_resolved");
  if (e.acknowledged) return t("host.result_acked");
  if (e.severity === "critical") return t("host.result_critical");
  if (e.severity === "warning") return t("host.result_warning");
  return t("host.result_info");
}

const event_rows = computed(() => {
  const list = events.value;
  if (!list) return [];
  return list.slice(0, 8).map((e) => ({
    id: e.id,
    time: format_hhmm(e.last_at ?? e.first_at),
    source: e.source || "—",
    summary: e.detail ? `${e.title} · ${e.detail}` : e.title || e.kind,
    result: result_label(e),
  }));
});

const event_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("host.col_time"), w: "96px" },
  { key: "source", label: t("host.col_source"), w: "140px" },
  { key: "summary", label: t("host.col_event") },
  { key: "result", label: t("host.col_result"), w: "96px" },
]);

function clock_text(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

async function refresh_all() {
  loading.value = true;
  load_error.value = false;
  const kinds: AppKind[] = ["sing-box", "mihomo"];
  const [sys, st, pw, rev, bk, gwSt, gwRules, mem, alertList] =
    await Promise.all([
      safe(get_sysinfo),
      safe(interval_fetch_info),
      safe(get_power_health),
      safe(list_config_revisions),
      safe(list_backups),
      safe(get_gateway_status),
      safe(get_gateway_rules),
      safe(get_memory_modules),
      safe(() => list_alerts({ limit: 8 })),
    ]);
  const kernelInfos = await Promise.all(
    kinds.map(async (k) => {
      const info: KernelInfo | null = await safe(() => get_kernel(k));
      return [k, info?.installed?.version ?? null] as const;
    }),
  );
  sysinfo.value = sys;
  status.value = st;
  power.value = pw;
  revisions.value = rev;
  backups.value = bk ? (Array.isArray(bk) ? bk : []) : null;
  gateway_status.value = gwSt;
  gateway_rules.value = gwRules;
  memory.value = mem;
  events.value = alertList ? (alertList.events ?? []) : null;
  const next_kernels: Partial<Record<AppKind, string>> = {};
  for (const [kind, version] of kernelInfos) {
    if (version) next_kernels[kind] = version;
  }
  kernels.value = next_kernels;
  load_error.value = !sys && !st;
  loaded_at.value = clock_text();
  loading.value = false;
}

onMounted(() => {
  void update.load().catch(() => {});
  void refresh_all();
});
</script>

<template>
  <div class="host-page">
    <div v-if="load_error" class="host-error" role="alert">
      <span>{{ t("host.load_failed") }}</span>
      <button type="button" class="hbtn" @click="refresh_all">
        {{ t("host.retry") }}
      </button>
    </div>

    <section class="brick">
      <div class="bh">
        <span class="t">{{ t("host.overview_title") }}</span>
        <span class="s">{{ t("host.overview_sub") }}</span>
        <span class="sp"></span>
        <span v-if="loaded_at" class="meta">{{
          t("host.refresh_at", { time: loaded_at })
        }}</span>
        <button
          type="button"
          class="hbtn"
          :disabled="loading"
          @click="refresh_all"
        >
          {{ t("host.refresh") }}
        </button>
        <button
          type="button"
          class="hbtn p"
          @click="router.push({ name: 'routes.about' })"
        >
          {{ t("host.health_link") }}
        </button>
      </div>
      <div class="readings">
        <div class="kv">
          <span class="k">{{ t("host.cpu") }}</span>
          <span class="mid">{{ pct(model.readings.cpu_pct) }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("host.memory") }}</span>
          <span class="mid">{{ mem_text }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("host.temp") }}</span>
          <span class="mid">{{ temp(model.readings.cpu_temp_c) }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("host.uptime") }}</span>
          <span class="mid">{{ uptime_text }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("host.load") }}</span>
          <span class="mid">{{
            model.readings.load_one === null
              ? "—"
              : model.readings.load_one.toFixed(2)
          }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("host.disk_smart") }}</span>
          <span class="mid mid-sm">{{ smart_text }}</span>
        </div>
      </div>
    </section>

    <div class="split">
      <section class="brick grow">
        <div class="bh">
          <span class="t">{{ t("host.works_title") }}</span>
          <span class="s">{{ t("host.works_sub") }}</span>
        </div>
        <div class="work-list">
          <button
            type="button"
            class="work-row"
            @click="router.push({ name: 'routes.gateway' })"
          >
            <span class="nm">{{ t("host.gateway") }}</span>
            <span class="desc">{{ gateway_text }}</span>
            <span class="go">{{ t("host.open_gateway") }}</span>
          </button>
          <button
            type="button"
            class="work-row"
            @click="router.push({ name: 'routes.self-monitor-memory' })"
          >
            <span class="nm">{{ t("host.memory_monitor") }}</span>
            <span class="desc">{{ memory_text }}</span>
            <span class="go">{{ t("host.open_memory") }}</span>
          </button>
          <button
            type="button"
            class="work-row"
            @click="router.push({ name: 'routes.power-health' })"
          >
            <span class="nm">{{ t("host.power_disk") }}</span>
            <span class="desc">{{ power_text }}</span>
            <span class="go">{{ t("host.open_power") }}</span>
          </button>
        </div>
      </section>

      <section class="brick profile">
        <div class="bh">
          <span class="t">{{ t("host.profile_title") }}</span>
          <span class="s">{{ t("host.profile_sub") }}</span>
        </div>
        <div class="profile-grid">
          <div v-for="row in profile_rows" :key="row.key" class="prow">
            <span class="pk">{{ row.label }}</span>
            <span class="pv">{{ row.value }}</span>
          </div>
        </div>
      </section>
    </div>

    <section class="brick table-brick">
      <div class="bh">
        <span class="t">{{ t("host.events_title") }}</span>
        <span class="s">{{ t("host.events_sub") }}</span>
      </div>
      <ListTable
        :cols="event_cols"
        :rows="event_rows"
        density="compact"
        :loading="loading && events === null"
        :empty-title="t('host.events_empty')"
        :empty-hint="t('host.events_empty_hint')"
      >
        <template #cell-time="{ row }">
          <span class="cell-text">{{ row.time }}</span>
        </template>
        <template #cell-source="{ row }">
          <span class="cell-text">{{ row.source }}</span>
        </template>
        <template #cell-summary="{ row }">
          <span class="cell-text">{{ row.summary }}</span>
        </template>
        <template #cell-result="{ row }">
          <span class="cell-text">{{ row.result }}</span>
        </template>
      </ListTable>
    </section>
  </div>
</template>

<style scoped>
.host-page {
  flex: 1;
  min-width: 0;
  min-height: 0;
  width: 100%;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 12px;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 12px;
  color: var(--v0-txt);
  font-family: var(--v0-font);
}
.brick {
  min-width: 0;
  background: var(--v0-panel);
  border: 1px solid var(--v0-line);
  border-radius: var(--v0-r-brick);
  padding: 16px 20px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  box-sizing: border-box;
}
.bh {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 10px;
  min-width: 0;
}
.bh .t {
  font-size: var(--v0-fs-h);
  font-weight: 650;
}
.bh .s {
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
.bh .sp {
  flex: 1 1 auto;
}
.bh .meta {
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
.hbtn {
  font-family: inherit;
  font-size: var(--v0-fs-body);
  border: 0;
  border-radius: 8px;
  height: 34px;
  padding: 0 14px;
  background: var(--v0-line2);
  color: #3d4753;
  cursor: pointer;
  white-space: nowrap;
}
.hbtn.p {
  background: var(--v0-acc);
  color: #fff;
  font-weight: 600;
}
.hbtn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}
.host-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-radius: 10px;
  background: #fdeaea;
  color: var(--v0-bad);
  font-size: var(--v0-fs-body);
}
.readings {
  display: flex;
  flex-wrap: wrap;
  gap: 12px 36px;
  align-items: flex-end;
}
.kv {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}
.k {
  font-size: var(--v0-fs-cap);
  color: var(--v0-mut);
}
.mid {
  font-size: var(--v0-fs-lg);
  font-weight: 650;
  line-height: 1.1;
  white-space: nowrap;
}
.mid-sm {
  font-size: var(--v0-fs-md);
}
.split {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  align-items: stretch;
  min-width: 0;
}
.grow {
  flex: 1 1 460px;
}
.profile {
  flex: 1 1 460px;
}
.work-list {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.work-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 12px;
  min-width: 0;
  padding: 12px 0;
  border: 0;
  border-bottom: 1px solid var(--v0-line2);
  background: transparent;
  font-family: inherit;
  text-align: left;
  cursor: pointer;
}
.work-row:last-child {
  border-bottom: 0;
}
.work-row:hover .nm,
.work-row:hover .go {
  color: var(--v0-acc);
}
.nm {
  flex: 0 0 110px;
  font-size: var(--v0-fs-item);
  font-weight: 600;
  color: var(--v0-txt);
}
.desc {
  flex: 1 1 220px;
  min-width: 0;
  font-size: var(--v0-fs-aux);
  color: var(--v0-mut);
  overflow-wrap: anywhere;
}
.go {
  font-size: var(--v0-fs-cap);
  color: var(--v0-acc);
  white-space: nowrap;
}
.profile-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 20px;
  font-size: var(--v0-fs-body);
}
.prow {
  display: flex;
  gap: 10px;
  min-width: 0;
  line-height: 1.8;
}
.pk {
  flex: 0 0 auto;
  color: var(--v0-faint);
}
.pv {
  min-width: 0;
  color: #4a545f;
  overflow-wrap: anywhere;
}
.table-brick {
  flex: 1 1 auto;
  min-height: 220px;
}
.table-brick :deep(.list-table) {
  min-height: 0;
}
.cell-text {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--v0-fs-body);
  color: #3d4753;
}
@media (max-width: 720px) {
  .profile-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .nm {
    flex-basis: 100%;
  }
}
</style>
