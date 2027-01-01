<script setup lang="ts">
/**
 * `/system/diagnostics` 系统设置「诊断」页签（帧 `docs/design/v0/screens.html#p-diagnostics`）。
 * 读数来自已有接口：版本、配置指纹、告警中心最近事件；事件保留 / 日志级别 / 占用
 * 当前没有后端接口，统一显示「未接入」，不补 0、不放假输入框。
 */
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import type { LandscapeSystemInfo } from "@landscape-router/types/api/schemas";
import type { AlertList } from "@/api/systemAlerts";
import type { ConfigRevisionList } from "@/api/systemConfigRevision";
import type { LandscapeVersionInfo } from "@/api/sys";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import { get_sysinfo, get_version_info } from "@/api/sys";
import { list_alerts } from "@/api/systemAlerts";
import { list_config_revisions } from "@/api/systemConfigRevision";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import { copy_with_fallback } from "@/lib/common";
import { diagnostics_model } from "@/lib/host/host_overview";

const { t } = useI18n();
const message = useMessage();
const update = useSystemUpdateStore();

const sysinfo = ref<LandscapeSystemInfo | null>(null);
const version_info = ref<LandscapeVersionInfo | null>(null);
const revisions = ref<ConfigRevisionList | null>(null);
const alerts = ref<AlertList | null>(null);
const loading = ref(true);
const load_error = ref(false);
const loaded_at = ref("");
const copying = ref(false);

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
  return { cur };
}

const model = computed(() => {
  const { cur } = revision_meta();
  return diagnostics_model({
    version:
      update.current ||
      version_info.value?.version ||
      sysinfo.value?.landscape_version ||
      null,
    sysinfo: sysinfo.value,
    revision_sha256: cur?.sha256 ?? null,
    revision_created_at: cur?.created_at ?? null,
    alerts: alerts.value ? (alerts.value.events ?? []) : null,
    alerts_total: alerts.value?.total ?? null,
  });
});

const stored_text = computed(() => {
  if (model.value.stored_days === null) return t("diagnostics.stored_empty");
  return `${model.value.stored_days} ${t("diagnostics.unit_day")}`;
});

const recent_count_text = computed(() =>
  model.value.recent_total === null
    ? t("diagnostics.unknown")
    : t("diagnostics.recent_errors_value", { n: model.value.recent_total }),
);

const row_list = computed(() =>
  model.value.recent.map((r) => ({
    ...r,
    severity_label: t(`diagnostics.sev_${r.severity}`),
  })),
);

const cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("diagnostics.col_time"), w: "96px" },
  { key: "source", label: t("diagnostics.col_source"), w: "140px" },
  { key: "severity", label: t("diagnostics.col_severity"), w: "96px" },
  { key: "summary", label: t("diagnostics.col_summary") },
]);

function clock_text(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

async function refresh_all() {
  loading.value = true;
  load_error.value = false;
  const [sys, ver, rev, alertData] = await Promise.all([
    safe(get_sysinfo),
    safe(get_version_info),
    safe(list_config_revisions),
    safe(() => list_alerts({ limit: 200 })),
  ]);
  sysinfo.value = sys;
  version_info.value = ver;
  revisions.value = rev;
  alerts.value = alertData;
  load_error.value = !sys && !rev && !alertData;
  loaded_at.value = clock_text();
  loading.value = false;
}

async function copy_summary() {
  if (copying.value) return;
  copying.value = true;
  try {
    const ok = await copy_with_fallback(model.value.summary);
    if (ok) message.success(t("diagnostics.copy_ok"));
    else message.error(t("diagnostics.copy_fail"));
  } finally {
    copying.value = false;
  }
}

onMounted(() => {
  void update.load().catch(() => {});
  void refresh_all();
});
</script>

<template>
  <div class="diag-page">
    <div v-if="load_error" class="diag-error" role="alert">
      <span>{{ t("diagnostics.load_failed") }}</span>
      <button type="button" class="dbtn" @click="refresh_all">
        {{ t("diagnostics.retry") }}
      </button>
    </div>

    <section class="brick">
      <div class="bh">
        <span class="t">{{ t("diagnostics.title") }}</span>
        <span class="s">{{ t("diagnostics.sub") }}</span>
        <span class="sp"></span>
        <span v-if="loaded_at" class="meta">{{
          t("diagnostics.refresh_at", { time: loaded_at })
        }}</span>
        <button
          type="button"
          class="dbtn"
          :disabled="loading"
          @click="refresh_all"
        >
          {{ t("diagnostics.refresh") }}
        </button>
        <button
          type="button"
          class="dbtn p"
          :disabled="copying"
          @click="copy_summary"
        >
          {{ t("diagnostics.copy") }}
        </button>
      </div>
      <div class="readings">
        <div class="kv">
          <span class="k">{{ t("diagnostics.retention") }}</span>
          <span class="mid mid-sm">{{ t("diagnostics.unknown") }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("diagnostics.stored") }}</span>
          <span class="mid">{{ stored_text }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("diagnostics.log_level") }}</span>
          <span class="mid mid-sm">{{ t("diagnostics.unknown") }}</span>
        </div>
        <div class="kv">
          <span class="k">{{ t("diagnostics.size") }}</span>
          <span class="mid mid-sm">{{ t("diagnostics.unknown") }}</span>
        </div>
      </div>
    </section>

    <div class="split">
      <section class="brick grow">
        <div class="bh">
          <span class="t">{{ t("diagnostics.settings_title") }}</span>
          <span class="s">{{ t("diagnostics.settings_sub") }}</span>
        </div>
        <div class="settings-list">
          <div class="setting-row">
            <span class="sk">{{ t("diagnostics.retention") }}</span>
            <span class="sv">{{ t("diagnostics.unknown") }}</span>
            <span class="sh">{{ t("diagnostics.retention_sub") }}</span>
          </div>
          <div class="setting-row">
            <span class="sk">{{ t("diagnostics.log_level") }}</span>
            <span class="sv">{{ t("diagnostics.unknown") }}</span>
            <span class="sh">{{ t("diagnostics.log_level_sub") }}</span>
          </div>
          <div class="setting-row">
            <span class="sk">{{ t("diagnostics.recent_errors") }}</span>
            <span class="sv">{{ recent_count_text }}</span>
            <span class="sh">{{ t("diagnostics.recent_errors_sub") }}</span>
          </div>
        </div>
      </section>

      <section class="brick side">
        <div class="bh">
          <span class="t">{{ t("diagnostics.summary_title") }}</span>
          <span class="s">{{ t("diagnostics.summary_sub") }}</span>
        </div>
        <p class="summary-desc">{{ t("diagnostics.summary_desc") }}</p>
        <div>
          <button
            type="button"
            class="dbtn p"
            :disabled="copying"
            @click="copy_summary"
          >
            {{ t("diagnostics.copy") }}
          </button>
        </div>
      </section>
    </div>

    <section class="brick table-brick">
      <div class="bh">
        <span class="t">{{ t("diagnostics.errors_title") }}</span>
        <span class="s">{{ t("diagnostics.errors_sub") }}</span>
      </div>
      <ListTable
        :cols="cols"
        :rows="row_list"
        density="compact"
        :loading="loading && alerts === null"
        :empty-title="t('diagnostics.empty_title')"
        :empty-hint="t('diagnostics.empty_hint')"
      >
        <template #cell-time="{ row }">
          <span class="cell-text">{{ row.time }}</span>
        </template>
        <template #cell-source="{ row }">
          <span class="cell-text">{{ row.source }}</span>
        </template>
        <template #cell-severity="{ row }">
          <span class="cell-text">{{ row.severity_label }}</span>
        </template>
        <template #cell-summary="{ row }">
          <span class="cell-text">{{ row.summary }}</span>
        </template>
      </ListTable>
    </section>
  </div>
</template>

<style scoped>
.diag-page {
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
.dbtn {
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
.dbtn.p {
  background: var(--v0-acc);
  color: #fff;
  font-weight: 600;
}
.dbtn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}
.diag-error {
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
.side {
  flex: 1 1 460px;
}
.settings-list {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.setting-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 12px;
  padding: 12px 0;
  border-bottom: 1px solid var(--v0-line2);
  min-width: 0;
}
.setting-row:last-child {
  border-bottom: 0;
}
.sk {
  flex: 0 0 110px;
  font-size: var(--v0-fs-item);
  font-weight: 600;
  color: var(--v0-txt);
}
.sv {
  flex: 0 1 160px;
  min-width: 0;
  font-size: var(--v0-fs-body);
  color: #3d4753;
  overflow-wrap: anywhere;
}
.sh {
  flex: 1 1 180px;
  min-width: 0;
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
.summary-desc {
  margin: 0;
  font-size: var(--v0-fs-body);
  line-height: 1.8;
  color: #4a545f;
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
  .sk {
    flex-basis: 100%;
  }
}
</style>
