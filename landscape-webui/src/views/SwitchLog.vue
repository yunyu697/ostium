<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

import { list_apps, type AppSummary } from "@/api/apps";
import {
  get_app_wirings,
  get_failover_events,
  get_scope_snapshot,
  type AppWiring,
  type EgressScope,
  type FailoverEvent,
} from "@/api/wiring";

const { t } = useI18n();

const PAGE_SIZE = 20;
const FETCH_LIMIT = 200;
const FETCH_MAX = 2000;

const loading = ref(true);
const error = ref("");
const events = ref<FailoverEvent[]>([]);
const scopes = ref<EgressScope[]>([]);
const wirings = ref<AppWiring[]>([]);
const apps = ref<AppSummary[]>([]);
const updatedAt = ref<number | null>(null);
const selectedScope = ref<string>("all");
const includeRoutine = ref(false);
const page = ref(1);
const loadedCount = ref(0);
const serverTotal = ref(0);
const truncated = ref(false);
const detail = ref<FailoverEvent | null>(null);

let alive = true;

async function load(silent = false) {
  if (!silent) loading.value = true;
  error.value = "";
  try {
    const scopeId =
      selectedScope.value === "all" ? undefined : selectedScope.value;
    const [nextScopes, nextWirings, nextApps] = await Promise.all([
      get_scope_snapshot(),
      get_app_wirings(),
      list_apps(),
    ]);
    const all: FailoverEvent[] = [];
    let total = 0;
    let offset = 0;
    while (offset < FETCH_MAX) {
      const pageData = await get_failover_events(scopeId, {
        limit: FETCH_LIMIT,
        offset,
      });
      total = pageData.total;
      all.push(...pageData.items);
      offset += pageData.items.length;
      if (pageData.items.length === 0 || all.length >= total) break;
    }
    if (!alive) return;
    scopes.value = nextScopes.items;
    wirings.value = nextWirings;
    apps.value = nextApps;
    events.value = all;
    loadedCount.value = all.length;
    serverTotal.value = total;
    truncated.value = total > all.length;
    updatedAt.value = Date.now();
    page.value = 1;
  } catch (e: any) {
    error.value = e?.response?.data?.message ?? e?.message ?? String(e);
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(() => {
  load();
});

onBeforeUnmount(() => {
  alive = false;
});

watch(selectedScope, () => load());

const scopeById = computed<Record<string, EgressScope>>(() => {
  const map: Record<string, EgressScope> = {};
  for (const scope of scopes.value) map[scope.scope_id] = scope;
  return map;
});

const appByKind = computed<Record<string, AppSummary>>(() => {
  const map: Record<string, AppSummary> = {};
  for (const app of apps.value) map[app.kind] = app;
  return map;
});

const wiringById = computed<Record<string, AppWiring>>(() => {
  const map: Record<string, AppWiring> = {};
  for (const wiring of wirings.value) map[wiring.wiring_id] = wiring;
  return map;
});

function scopeName(id: string): string {
  const scope = scopeById.value[id];
  if (!scope) return t("switch_log.scope_missing", { id: id.slice(0, 8) });
  if (scope.scope_kind === "default_lan") return t("switch_log.scope_default");
  if (scope.scope_kind === "group") {
    return t("switch_log.scope_group", {
      n: scope.ipv4_cidrs.length + scope.ipv6_cidrs.length,
    });
  }
  if (scope.scope_kind === "device") {
    return (
      scope.ipv4_cidrs[0] ?? scope.ipv6_cidrs[0] ?? t("switch_log.scope_device")
    );
  }
  return t(`wiring.scope_kind_${scope.scope_kind}`, {
    defaultValue: scope.scope_kind,
  });
}

function egressName(id?: string | null): string {
  if (!id) return "";
  const wiring = wiringById.value[id];
  if (wiring) return appByKind.value[wiring.app_id]?.name ?? wiring.app_id;
  return id.slice(0, 8);
}

function pathText(event: FailoverEvent): string {
  const from = egressName(event.from_egress);
  const to = egressName(event.to_egress);
  if (from && to) return `${from} → ${to}`;
  if (to) return `→ ${to}`;
  if (from) return from;
  return "—";
}

function eventLabel(event: FailoverEvent): string {
  return t(`wiring.event_${event.event_type}`, {
    defaultValue: event.event_type,
  });
}

function reasonLabel(event: FailoverEvent): string {
  if (!event.reason) return "—";
  return t(`wiring.reason_${event.reason}`, { defaultValue: event.reason });
}

function resultLabel(event: FailoverEvent): string {
  if (event.result === "success") return t("wiring.result_success");
  if (event.result === "failure" || event.result === "failed") {
    return t("wiring.result_failure");
  }
  return event.result;
}

function resultTone(event: FailoverEvent): "success" | "error" | "default" {
  if (event.result === "success") return "success";
  if (event.result === "failure" || event.result === "failed") return "error";
  return "default";
}

function eventTone(event: FailoverEvent): "warning" | "error" | "default" {
  if (event.result === "failure" || event.result === "failed") return "error";
  if (event.event_type.includes("both_down")) return "warning";
  if (event.event_type.includes("failover")) return "warning";
  return "default";
}

function timeText(at: number): string {
  const date = new Date(at > 1e12 ? at : at * 1000);
  const now = new Date();
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();
  return date.toLocaleString("zh-CN", {
    hour12: false,
    ...(sameDay
      ? { hour: "2-digit", minute: "2-digit", second: "2-digit" }
      : {
          month: "2-digit",
          day: "2-digit",
          hour: "2-digit",
          minute: "2-digit",
        }),
  });
}

function fullTime(at?: number | null): string {
  if (at == null) return "—";
  const date = new Date(at > 1e12 ? at : at * 1000);
  return date.toLocaleString("zh-CN", { hour12: false });
}

const filtered = computed(() =>
  includeRoutine.value
    ? events.value
    : events.value.filter((e) => e.event_type !== "system_flow_publish"),
);

const SWITCH_TYPES = new Set([
  "auto_failover",
  "auto_failback",
  "manual_switch",
  "failback",
  "both_down",
  "auto_recover",
  "maintenance_switch",
  "maintenance_end",
  "maintenance_fallback",
  "failover_locked",
]);

const stats = computed(() => {
  const ok = filtered.value.filter((e) => e.result === "success").length;
  const fail = filtered.value.filter(
    (e) => e.result === "failure" || e.result === "failed",
  ).length;
  const switches = filtered.value.filter((e) =>
    SWITCH_TYPES.has(e.event_type),
  ).length;
  return { total: filtered.value.length, ok, fail, switches };
});

const pages = computed(() =>
  Math.max(1, Math.ceil(filtered.value.length / PAGE_SIZE)),
);

const pageRows = computed(() => {
  const start = (page.value - 1) * PAGE_SIZE;
  return filtered.value.slice(start, start + PAGE_SIZE);
});

function goto(next: number) {
  page.value = Math.min(pages.value, Math.max(1, next));
}

watch([includeRoutine, pages], () => {
  if (page.value > pages.value) page.value = pages.value;
});

const updatedText = computed(() =>
  updatedAt.value ? new Date(updatedAt.value).toLocaleTimeString() : "",
);

const detailJson = computed(() =>
  detail.value?.detail_json
    ? JSON.stringify(detail.value.detail_json, null, 2)
    : "—",
);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("switch_log.title") }}</div>
        <div class="pg-sub">{{ t("switch_log.subtitle") }}</div>
      </div>
      <div class="pg-head-actions">
        <span v-if="updatedText" class="pg-updated">
          {{ t("wiring.updated", { time: updatedText }) }}
        </span>
        <n-button size="small" :loading="loading" @click="load()">
          {{ t("switch_log.refresh") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="error" type="error" :bordered="false">
      {{ error }}
    </n-alert>

    <n-spin :show="loading">
      <div class="pg-stats">
        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="prim">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 6h16M4 12h16M4 18h10" />
              </svg>
            </span>
            <span class="k">{{ t("switch_log.stat_total") }}</span>
          </div>
          <div class="v">{{ stats.total }}</div>
          <div class="f">{{ t("switch_log.stat_total_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="warn">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 12h16M8 6l-4 6 4 6M16 6l4 6-4 6" />
              </svg>
            </span>
            <span class="k">{{ t("switch_log.stat_switch") }}</span>
          </div>
          <div class="v">{{ stats.switches }}</div>
          <div class="f">{{ t("switch_log.stat_switch_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="ok">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 12l5 5L20 6" />
              </svg>
            </span>
            <span class="k">{{ t("switch_log.stat_ok") }}</span>
          </div>
          <div class="v">{{ stats.ok }}</div>
          <div class="f">{{ t("switch_log.stat_ok_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="err">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6 6l12 12M18 6L6 18" />
              </svg>
            </span>
            <span class="k">{{ t("switch_log.stat_fail") }}</span>
          </div>
          <div class="v">{{ stats.fail }}</div>
          <div class="f">{{ t("switch_log.stat_fail_foot") }}</div>
        </div>
      </div>

      <div class="sl-filters">
        <div class="sl-filter">
          <span class="sl-filter-label">{{
            t("switch_log.filter_scope")
          }}</span>
          <n-select
            v-model:value="selectedScope"
            size="small"
            :options="[
              { label: t('switch_log.all_scopes'), value: 'all' },
              ...scopes.map((s) => ({
                label: scopeName(s.scope_id),
                value: s.scope_id,
              })),
            ]"
          />
        </div>
        <n-checkbox v-model:checked="includeRoutine" size="small">
          {{ t("switch_log.include_routine") }}
        </n-checkbox>
        <span class="sl-count">
          {{
            t("switch_log.loaded", {
              n: loadedCount,
              total: serverTotal,
            })
          }}
        </span>
      </div>

      <n-alert
        v-if="truncated"
        type="warning"
        :bordered="false"
        class="sl-alert"
      >
        {{ t("switch_log.truncated", { max: FETCH_MAX }) }}
      </n-alert>

      <n-card class="m3-detail-card sl-card">
        <template #header>
          <div class="sl-card-title">
            <strong>{{ t("switch_log.card_title") }}</strong>
            <span class="sl-card-hint">{{ t("switch_log.card_hint") }}</span>
          </div>
        </template>

        <n-empty
          v-if="!loading && pageRows.length === 0"
          :description="t('switch_log.empty')"
          class="sl-empty"
        >
          <template #extra>
            <div class="sl-empty-hint">{{ t("switch_log.empty_hint") }}</div>
          </template>
        </n-empty>

        <div
          v-else
          class="sl-table"
          role="table"
          :aria-label="t('switch_log.title')"
        >
          <div class="sl-head" role="row">
            <span role="columnheader">{{ t("switch_log.col_time") }}</span>
            <span role="columnheader">{{ t("switch_log.col_scope") }}</span>
            <span role="columnheader">{{ t("switch_log.col_event") }}</span>
            <span role="columnheader">{{ t("switch_log.col_path") }}</span>
            <span role="columnheader">{{ t("switch_log.col_result") }}</span>
            <span role="columnheader">{{ t("switch_log.col_reason") }}</span>
            <span role="columnheader" class="sl-head-ops">{{
              t("switch_log.col_ops")
            }}</span>
          </div>

          <div
            v-for="event in pageRows"
            :key="event.event_id"
            class="sl-row"
            role="row"
          >
            <div
              class="sl-cell sl-time"
              role="cell"
              :data-label="t('switch_log.col_time')"
            >
              <span class="sl-mono">{{ timeText(event.occurred_at) }}</span>
            </div>

            <div
              class="sl-cell sl-scope"
              role="cell"
              :data-label="t('switch_log.col_scope')"
            >
              <span class="sl-scope-name">{{ scopeName(event.scope_id) }}</span>
            </div>

            <div
              class="sl-cell sl-event"
              role="cell"
              :data-label="t('switch_log.col_event')"
            >
              <n-tag :type="eventTone(event)" size="small" :bordered="false">
                {{ eventLabel(event) }}
              </n-tag>
            </div>

            <div
              class="sl-cell sl-path"
              role="cell"
              :data-label="t('switch_log.col_path')"
            >
              <span class="sl-mono">{{ pathText(event) }}</span>
            </div>

            <div
              class="sl-cell sl-result"
              role="cell"
              :data-label="t('switch_log.col_result')"
            >
              <n-tag :type="resultTone(event)" size="small" :bordered="false">
                {{ resultLabel(event) }}
              </n-tag>
            </div>

            <div
              class="sl-cell sl-reason"
              role="cell"
              :data-label="t('switch_log.col_reason')"
            >
              <span class="sl-reason-text">{{ reasonLabel(event) }}</span>
              <span class="sl-sub-line">
                {{
                  t(`wiring.actor_${event.actor}`, {
                    defaultValue: event.actor,
                  })
                }}
              </span>
            </div>

            <div class="sl-cell sl-ops" role="cell">
              <n-button text size="small" @click="detail = event">
                {{ t("wiring.detail") }}
              </n-button>
            </div>
          </div>
        </div>

        <div v-if="filtered.length > PAGE_SIZE" class="sl-pager">
          <n-button size="small" :disabled="page <= 1" @click="goto(page - 1)">
            {{ t("wiring.events_prev") }}
          </n-button>
          <span class="sl-page-text">
            {{ t("wiring.events_page", { page, pages }) }}
          </span>
          <n-button
            size="small"
            :disabled="page >= pages"
            @click="goto(page + 1)"
          >
            {{ t("wiring.events_next") }}
          </n-button>
        </div>
      </n-card>
    </n-spin>

    <n-modal
      :show="detail !== null"
      preset="card"
      class="m3-detail-modal sl-modal"
      :title="t('switch_log.detail_title')"
      @update:show="(value: boolean) => !value && (detail = null)"
    >
      <template v-if="detail">
        <p class="sl-detail-note">{{ t("switch_log.detail_note") }}</p>
        <n-descriptions
          :column="1"
          label-placement="left"
          bordered
          size="small"
        >
          <n-descriptions-item :label="t('switch_log.field_time')">
            {{ fullTime(detail.occurred_at) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_scope')">
            {{ scopeName(detail.scope_id) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_event')">
            {{ eventLabel(detail) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_path')">
            {{ pathText(detail) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_result')">
            {{ resultLabel(detail) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_reason')">
            {{ reasonLabel(detail) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_actor')">
            {{
              t(`wiring.actor_${detail.actor}`, { defaultValue: detail.actor })
            }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_completed')">
            {{ fullTime(detail.completed_at) }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_duration')">
            {{ detail.duration_ms != null ? `${detail.duration_ms} ms` : "—" }}
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_event_id')">
            <span class="sl-mono sl-break">{{ detail.event_id }}</span>
          </n-descriptions-item>
          <n-descriptions-item :label="t('switch_log.field_detail')">
            <pre class="sl-json">{{ detailJson }}</pre>
          </n-descriptions-item>
        </n-descriptions>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.sl-filters {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
  margin: 0 0 12px;
}

.sl-filter {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 240px;
}

.sl-filter-label {
  font-size: 12px;
  color: var(--n-text-color-3);
  white-space: nowrap;
}

.sl-count {
  margin-left: auto;
  font-size: 12px;
  color: var(--n-text-color-3);
}

.sl-alert {
  margin-bottom: 12px;
}

.sl-card-title {
  display: flex;
  align-items: baseline;
  gap: 10px;
  flex-wrap: wrap;
}

.sl-card-hint {
  font-size: 12px;
  color: var(--n-text-color-3);
}

.sl-table {
  width: 100%;
}

.sl-head,
.sl-row {
  display: grid;
  grid-template-columns:
    minmax(0, 0.78fr) minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 1.2fr)
    minmax(0, 0.62fr) minmax(0, 1.25fr) 52px;
  gap: 10px;
  align-items: center;
}

.sl-head {
  padding: 8px 10px;
  border-bottom: 1px solid var(--n-border-color);
  font-size: 11px;
  color: var(--n-text-color-3);
  letter-spacing: 0.02em;
}

.sl-row {
  padding: 11px 10px;
  border-bottom: 1px solid var(--n-border-color);
}

.sl-row:last-child {
  border-bottom: none;
}

.sl-cell {
  min-width: 0;
  font-size: 13px;
}

.sl-head-ops,
.sl-ops {
  text-align: right;
}

.sl-mono {
  font-family: "Fira Code", monospace;
  font-variant-numeric: tabular-nums;
}

.sl-scope-name {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sl-path .sl-mono {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sl-reason-text {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sl-sub-line {
  display: block;
  margin-top: 2px;
  font-size: 11px;
  color: var(--n-text-color-3);
}

.sl-pager {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
  padding-top: 12px;
}

.sl-page-text {
  font-size: 12px;
  color: var(--n-text-color-3);
}

.sl-detail-note {
  margin: 0 0 10px;
  font-size: 12px;
  color: var(--n-text-color-3);
}

.sl-break {
  word-break: break-all;
}

.sl-json {
  margin: 0;
  max-height: 220px;
  overflow: auto;
  font-family: "Fira Code", monospace;
  font-size: 12px;
  white-space: pre-wrap;
  word-break: break-all;
}

@media (max-width: 1100px) {
  .sl-head,
  .sl-row {
    grid-template-columns:
      minmax(0, 0.7fr) minmax(0, 1.1fr) minmax(0, 0.9fr) minmax(0, 1.1fr)
      minmax(0, 0.6fr) minmax(0, 1fr) 48px;
    gap: 8px;
  }
}

@media (max-width: 760px) {
  .sl-head {
    display: none;
  }

  .sl-row {
    display: grid;
    grid-template-columns: 1fr;
    gap: 6px;
    padding: 12px 4px;
  }

  .sl-cell {
    display: flex;
    gap: 10px;
    align-items: baseline;
  }

  .sl-cell::before {
    content: attr(data-label);
    flex: 0 0 86px;
    font-size: 11px;
    color: var(--n-text-color-3);
  }

  .sl-ops {
    justify-content: flex-end;
  }

  .sl-ops::before {
    content: "";
    flex: 0 0 0;
  }

  .sl-count {
    margin-left: 0;
  }
}
</style>
