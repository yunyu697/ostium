<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import { list_apps, type AppSummary } from "@/api/apps";
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  get_app_wirings,
  get_scope_snapshot,
  type AppWiring,
  type EgressScope,
} from "@/api/wiring";

type TagType = "default" | "success" | "warning" | "error" | "info";
type HealthState = "ok" | "partial" | "down" | "unknown";

const { t } = useI18n();

const loading = ref(true);
const error = ref("");
const wirings = ref<AppWiring[]>([]);
const scopes = ref<EgressScope[]>([]);
const apps = ref<AppSummary[]>([]);
const updatedAt = ref<number | null>(null);
const detail = ref<AppWiring | null>(null);

let timer: number | null = null;

async function load(silent = false) {
  if (!silent) loading.value = true;
  error.value = "";
  try {
    const [nextWirings, nextScopes, nextApps] = await Promise.all([
      get_app_wirings(),
      get_scope_snapshot(),
      list_apps(),
    ]);
    wirings.value = nextWirings;
    scopes.value = nextScopes.items;
    apps.value = nextApps;
    updatedAt.value = Date.now();
  } catch (e: any) {
    error.value = e?.displayed
      ? t("common.see_notice")
      : (e?.message ?? String(e));
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(() => {
  load();
  timer = window.setInterval(() => load(true), 15_000);
});

onBeforeUnmount(() => {
  if (timer) window.clearInterval(timer);
});

const appByKind = computed<Record<string, AppSummary>>(() => {
  const map: Record<string, AppSummary> = {};
  for (const app of apps.value) map[app.kind] = app;
  return map;
});

function appName(w: AppWiring): string {
  return appByKind.value[w.app_id]?.name ?? w.app_id;
}

function healthOf(w: AppWiring): HealthState {
  const h = w.health_json;
  if (!h || h.checked_at == null) return "unknown";
  const checks = [
    h.process_alive,
    h.mixed_port_ok,
    h.tun_present,
    h.proxy_ready,
    h.api_ready,
  ].filter((v): v is boolean => typeof v === "boolean");
  if (checks.length === 0) return "unknown";
  if (checks.every(Boolean)) return "ok";
  if (checks.some(Boolean)) return "partial";
  return "down";
}

function inService(w: AppWiring): boolean {
  return scopes.value.some(
    (s) => s.active_egress === w.wiring_id || s.standby_egress === w.wiring_id,
  );
}

function healthTone(w: AppWiring): TagType {
  if (!inService(w)) return "default";
  const state = healthOf(w);
  if (state === "ok") return "success";
  if (state === "partial") return "warning";
  if (state === "down") return "error";
  return "default";
}

function healthLabel(w: AppWiring): string {
  if (!inService(w)) return t("wiring.health_idle");
  return t(`wiring.health_${healthOf(w)}`);
}

function healthFacts(
  w: AppWiring,
): { key: string; label: string; ok: boolean }[] {
  const h = w.health_json;
  if (!h) return [];
  const facts: { key: string; label: string; ok: boolean }[] = [];
  if (typeof h.process_alive === "boolean") {
    facts.push({
      key: "process",
      label: t("wiring.process"),
      ok: h.process_alive,
    });
  }
  if (typeof h.tun_present === "boolean") {
    facts.push({ key: "tun", label: t("wiring.tun"), ok: h.tun_present });
  }
  if (typeof h.mixed_port_ok === "boolean") {
    facts.push({ key: "mixed", label: t("wiring.mixed"), ok: h.mixed_port_ok });
  }
  if (typeof h.proxy_ready === "boolean") {
    facts.push({ key: "proxy", label: t("wiring.proxy"), ok: h.proxy_ready });
  }
  if (typeof h.api_ready === "boolean") {
    facts.push({ key: "api", label: t("wiring.api"), ok: h.api_ready });
  }
  return facts;
}

function listenText(w: AppWiring): string {
  if (w.mixed_port == null) return "—";
  return `:${w.mixed_port}`;
}

function checkedText(w: AppWiring): string {
  const at = w.health_json?.checked_at ?? w.last_health_at;
  if (!at) return t("app_wiring.never");
  return new Date(at * 1000).toLocaleTimeString();
}

function scopeUse(w: AppWiring): string {
  const used = scopes.value.filter(
    (s) => s.active_egress === w.wiring_id || s.standby_egress === w.wiring_id,
  );
  if (used.length === 0) return t("app_wiring.not_in_service");
  return used
    .map((s) => {
      const key = `wiring.scope_kind_${s.scope_kind}`;
      const kind = t(key);
      return s.scope_kind === "default_lan" ? kind : s.scope_ref || kind;
    })
    .join(" · ");
}

const stats = computed(() => {
  const total = wirings.value.length;
  const active = wirings.value.filter(inService).length;
  const ready = wirings.value.filter(
    (w) => inService(w) && healthOf(w) === "ok",
  ).length;
  return { total, active, ready, idle: total - active };
});

const updatedText = computed(() =>
  updatedAt.value ? new Date(updatedAt.value).toLocaleTimeString() : "",
);

// U3-F4 概念锚点：生效值取接线三读数；首屏未读到就明说未知，不给出 0 条。
const anchor_effective = computed(() => {
  if (error.value && stats.value.total === 0) {
    return t("app_wiring.anchor_effective_unknown");
  }
  if (loading.value && stats.value.total === 0) {
    return t("app_wiring.anchor_effective_loading");
  }
  if (!updatedAt.value) return t("app_wiring.anchor_effective_unknown");
  return t("app_wiring.anchor_effective_loaded", {
    total: stats.value.total,
    active: stats.value.active,
    ready: stats.value.ready,
  });
});

const anchor_steps = computed(() => [
  { label: t("app_wiring.anchor_step_app") },
  { label: t("app_wiring.anchor_step_wiring"), active: true },
  { label: t("app_wiring.anchor_step_scope") },
  { label: t("app_wiring.anchor_step_egress") },
]);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("app_wiring.title") }}</h1>
        <div class="pg-lede">{{ t("app_wiring.subtitle") }}</div>
      </div>
      <PageFresh @refresh="load" />
    </div>

    <ConceptAnchor
      :what="t('app_wiring.anchor_what')"
      :layer="t('app_wiring.anchor_layer')"
      :impact="t('app_wiring.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="error" type="error" :bordered="false">
      {{ error }}
    </n-alert>

    <n-spin :show="loading" :description="t('common.loading')">
      <div class="pg-stats">
        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="prim">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M9 7V3M15 7V3M7 7h10v5a5 5 0 0 1-10 0zM12 17v4" />
              </svg>
            </span>
            <span class="k">{{ t("app_wiring.stat_total") }}</span>
          </div>
          <div class="v">{{ stats.total }}</div>
          <div class="f">{{ t("app_wiring.stat_total_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="ok">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 12h16M8 6l-4 6 4 6M16 6l4 6-4 6" />
              </svg>
            </span>
            <span class="k">{{ t("app_wiring.stat_active") }}</span>
          </div>
          <div class="v">{{ stats.active }}</div>
          <div class="f">{{ t("app_wiring.stat_active_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="ok">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 12l5 5L20 6" />
              </svg>
            </span>
            <span class="k">{{ t("app_wiring.stat_ready") }}</span>
          </div>
          <div class="v">{{ stats.ready }}</div>
          <div class="f">{{ t("app_wiring.stat_ready_foot") }}</div>
        </div>

        <div class="pg-stat">
          <div class="tp">
            <span class="ico" data-tone="gray">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M12 3v18M3 12h18" />
              </svg>
            </span>
            <span class="k">{{ t("app_wiring.stat_idle") }}</span>
          </div>
          <div class="v">{{ stats.idle }}</div>
          <div class="f">{{ t("app_wiring.stat_idle_foot") }}</div>
        </div>
      </div>

      <n-card class="m3-detail-card aw-card">
        <template #header>
          <div class="aw-card-title">
            <strong>{{ t("app_wiring.card_title") }}</strong>
          </div>
        </template>

        <n-empty
          v-if="!loading && wirings.length === 0"
          :description="t('app_wiring.empty')"
          class="aw-empty"
        >
          <template #extra>
            <div class="aw-empty-hint">{{ t("app_wiring.empty_hint") }}</div>
          </template>
        </n-empty>

        <div
          v-else
          class="aw-table"
          role="table"
          :aria-label="t('app_wiring.title')"
        >
          <div class="aw-head" role="row">
            <span role="columnheader">{{ t("app_wiring.col_app") }}</span>
            <span role="columnheader">{{ t("app_wiring.col_iface") }}</span>
            <span role="columnheader">{{ t("app_wiring.col_listen") }}</span>
            <span role="columnheader">{{ t("app_wiring.col_health") }}</span>
            <span role="columnheader">{{ t("app_wiring.col_checked") }}</span>
            <span role="columnheader" class="aw-head-ops">{{
              t("app_wiring.col_ops")
            }}</span>
          </div>

          <div
            v-for="wiring in wirings"
            :key="wiring.wiring_id"
            class="aw-row"
            role="row"
          >
            <div class="aw-cell aw-app" role="cell">
              <div class="aw-app-name">
                <span class="aw-dot" :data-on="inService(wiring)"></span>
                <span class="aw-name-text">{{ appName(wiring) }}</span>
                <n-tag v-if="!inService(wiring)" size="tiny" :bordered="false">
                  {{ t("wiring.health_idle") }}
                </n-tag>
              </div>
              <div class="aw-sub">{{ scopeUse(wiring) }}</div>
            </div>

            <div
              class="aw-cell aw-iface"
              role="cell"
              :data-label="t('app_wiring.col_iface')"
            >
              <span class="aw-mono">{{ wiring.iface_name ?? "—" }}</span>
              <span class="aw-sub-line">{{ wiring.subnet ?? "—" }}</span>
            </div>

            <div
              class="aw-cell aw-listen"
              role="cell"
              :data-label="t('app_wiring.col_listen')"
            >
              <span class="aw-mono">{{ listenText(wiring) }}</span>
              <span class="aw-sub-line">
                {{
                  t("app_wiring.listen_sub", {
                    controller: wiring.controller_port ?? "—",
                    dns: wiring.dns_port ?? "—",
                  })
                }}
              </span>
            </div>

            <div
              class="aw-cell aw-health"
              role="cell"
              :data-label="t('app_wiring.col_health')"
            >
              <n-tag :type="healthTone(wiring)" :bordered="false" size="small">
                {{ healthLabel(wiring) }}
              </n-tag>
              <div class="aw-facts">
                <n-tag
                  v-for="fact in healthFacts(wiring)"
                  :key="fact.key"
                  size="tiny"
                  :bordered="false"
                  :type="fact.ok ? 'success' : 'error'"
                >
                  {{ fact.label }}
                </n-tag>
              </div>
            </div>

            <div
              class="aw-cell aw-checked"
              role="cell"
              :data-label="t('app_wiring.col_checked')"
            >
              {{ checkedText(wiring) }}
            </div>

            <div class="aw-cell aw-ops" role="cell">
              <n-button text size="small" @click="detail = wiring">
                {{ t("wiring.detail") }}
              </n-button>
            </div>
          </div>
        </div>
      </n-card>
    </n-spin>

    <n-modal
      :show="Boolean(detail)"
      preset="card"
      class="aw-detail-modal"
      :title="detail ? t('wiring.detail_title', { app: appName(detail) }) : ''"
      @update:show="detail = null"
    >
      <template v-if="detail">
        <p class="aw-detail-note">{{ t("wiring.detail_note") }}</p>
        <dl class="aw-detail">
          <div>
            <dt>{{ t("wiring.wiring_id") }}</dt>
            <dd class="aw-mono">{{ detail.wiring_id }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.link_id") }}</dt>
            <dd class="aw-mono">{{ detail.link_id ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.iface") }}</dt>
            <dd class="aw-mono">{{ detail.iface_name ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.subnet") }}</dt>
            <dd class="aw-mono">{{ detail.subnet ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.mixed") }}</dt>
            <dd class="aw-mono">{{ detail.mixed_port ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.controller_port") }}</dt>
            <dd class="aw-mono">{{ detail.controller_port ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.dns_port") }}</dt>
            <dd class="aw-mono">{{ detail.dns_port ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.mtu") }}</dt>
            <dd class="aw-mono">{{ detail.mtu ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.ifindex") }}</dt>
            <dd class="aw-mono">{{ detail.last_ifindex ?? "—" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.checked_at") }}</dt>
            <dd>{{ checkedText(detail) }}</dd>
          </div>
        </dl>
        <n-alert v-if="detail.last_error" type="error" :bordered="false">
          {{ detail.last_error }}
        </n-alert>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.aw-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.aw-card-title strong {
  font-size: 16px;
  font-weight: 600;
}

.aw-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.aw-empty {
  padding: 48px 0;
}

.aw-empty-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
  margin-top: 6px;
}

.aw-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.aw-head,
.aw-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.55fr) minmax(0, 1.15fr) minmax(0, 1.45fr)
    minmax(0, 1.45fr) minmax(0, 0.75fr) 64px;
  align-items: center;
  gap: 16px;
}

.aw-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.aw-head-ops {
  text-align: right;
}

.aw-row {
  min-height: 64px;
  padding: 11px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.aw-cell {
  min-width: 0;
}

.aw-app-name {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.aw-name-text {
  font-weight: 600;
  font-size: 14px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.aw-dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.aw-dot[data-on="true"] {
  background: var(--n-success-color);
}

.aw-sub,
.aw-sub-line {
  display: block;
  margin-top: 3px;
  color: var(--n-text-color-3);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.aw-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
}

.aw-listen .aw-mono {
  font-weight: 600;
}

@media (max-width: 1100px) {
  .aw-listen .aw-sub-line {
    line-height: 1.35;
  }
}

.aw-facts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 5px;
}

.aw-checked {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.aw-ops {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}

.aw-detail-note {
  margin: 0 0 12px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.aw-detail {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px 24px;
  margin: 0;
}

.aw-detail > div {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--n-border-color);
}

.aw-detail dt {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.aw-detail dd {
  margin: 0;
  min-width: 0;
  text-align: right;
  word-break: break-all;
}

@media (max-width: 760px) {
  .aw-head {
    display: none;
  }

  .aw-row {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .aw-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .aw-app {
    display: block;
  }

  .aw-iface,
  .aw-listen,
  .aw-health,
  .aw-checked {
    font-size: 12px;
    color: var(--n-text-color-2);
    justify-content: flex-start;
    flex-wrap: wrap;
  }

  .aw-iface::before,
  .aw-listen::before,
  .aw-health::before,
  .aw-checked::before {
    content: attr(data-label);
    flex: 0 0 64px;
    color: var(--n-text-color-3);
  }

  .aw-health {
    align-items: flex-start;
  }

  .aw-facts {
    margin-top: 0;
  }

  .aw-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .aw-detail {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
