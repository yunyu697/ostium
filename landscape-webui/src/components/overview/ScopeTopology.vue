<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMediaQuery } from "@vueuse/core";
import type { AppSummary } from "@/api/apps";
import type { AppWiring, EgressScope } from "@/api/wiring";
import { wiringHealthy } from "@/lib/overview";

const props = withDefaults(
  defineProps<{
    scope?: EgressScope | null;
    wirings: AppWiring[];
    apps: AppSummary[];
  }>(),
  { scope: null, wirings: () => [], apps: () => [] },
);

const { t, te } = useI18n({ useScope: "global" });
const wrap = ref<HTMLElement | null>(null);
const scale = ref(1);
const isMobile = useMediaQuery("(max-width: 600px)");
const TOPO_W = 1080;
const TOPO_H = 236;

function fit() {
  const width = wrap.value?.clientWidth ?? TOPO_W;
  // 旧下限 .72 在 390 下算出 778px，宽出容器一倍；让画布真正随容器缩，
  // 600 以下另有纵向堆叠版，不再靠缩字号硬塞。
  scale.value = Math.min(1, Math.max(0.25, width / TOPO_W));
}
let ro: ResizeObserver | undefined;
onMounted(async () => {
  await nextTick();
  fit();
  if (typeof ResizeObserver !== "undefined" && wrap.value) {
    ro = new ResizeObserver(fit);
    ro.observe(wrap.value);
  }
});
onBeforeUnmount(() => ro?.disconnect());

function label(key: string, fallback: string) {
  return te(key) ? t(key) : fallback;
}

const activeId = computed(() => props.scope?.active_egress ?? "");
const primary = computed(() => {
  const id = props.scope?.preferred_primary_egress;
  return (
    props.wirings.find((w) => w.wiring_id === id) ||
    props.wirings.find((w) => w.wiring_id === activeId.value) ||
    null
  );
});
const standby = computed(
  () =>
    props.wirings.find((w) => w.wiring_id === props.scope?.standby_egress) ||
    null,
);
const mainLive = computed(
  () => Boolean(primary.value) && activeId.value === primary.value?.wiring_id,
);
const standbyLive = computed(
  () => Boolean(standby.value) && activeId.value === standby.value?.wiring_id,
);
const lanLive = computed(
  () => Boolean(props.scope?.scope_id) && Boolean(activeId.value),
);

function appName(id?: string | null) {
  if (!id) return "";
  const app = props.apps.find((a) => a.kind === id);
  return app?.name || id;
}

function nameOf(wiring: AppWiring | null) {
  if (!wiring) return "";
  return appName(wiring.app_id);
}

function nodeText(wiring: AppWiring | null) {
  if (!wiring) return "—";
  return `${nameOf(wiring)} · ${wiring.iface_name || t("sysinfo.overview.no_iface")}`;
}

function addrOf(wiring: AppWiring | null) {
  if (!wiring) return "--";
  const addr = wiring.subnet || t("sysinfo.overview.no_iface");
  return `${addr} · :${wiring.mixed_port ?? "--"}`;
}

function stateOf(wiring: AppWiring | null) {
  if (!wiring) return t("sysinfo.overview.not_enabled");
  const key = `wiring.state_${wiring.state}`;
  if (te(key)) return t(key);
  return wiring.state;
}

const scopeState = computed(() => {
  const state = props.scope?.state || "unknown";
  return label(`wiring.state_${state}`, state);
});

const scopeKind = computed(() => {
  const kind = props.scope?.scope_kind || "default_lan";
  return label(`wiring.scope_kind_${kind}`, kind);
});

const lastReason = computed(() => {
  const reason = props.scope?.last_reason;
  if (!reason) return "";
  return label(`wiring.reason_${reason}`, reason);
});

const lanSub = computed(() => {
  const v4 = props.scope?.ipv4_cidrs?.length ?? 0;
  const v6 = props.scope?.ipv6_cidrs?.length ?? 0;
  if (!v4 && !v6) return t("sysinfo.overview.unbound");
  return [
    v4 ? t("sysinfo.overview.v4_count", { n: v4 }) : "",
    v6 ? t("sysinfo.overview.v6_count", { n: v6 }) : "",
  ]
    .filter(Boolean)
    .join(" · ");
});

const mainTone = computed(() => {
  if (!primary.value) return "gray";
  if (mainLive.value && wiringHealthy(primary.value.health_json)) return "mint";
  if (mainLive.value) return "amber";
  return props.scope?.state === "standby_active" ? "coral" : "gray";
});

const standbyTone = computed(() => {
  if (!standby.value) return "gray";
  return standbyLive.value ? "mint" : "gray";
});

const mainSub = computed(() => {
  if (!primary.value) return t("sysinfo.overview.not_wired");
  if (!mainLive.value && props.scope?.state === "standby_active")
    return `${t("sysinfo.overview.standby")} ${t("wiring.state_standby_active")} · ${addrOf(primary.value)}`;
  return addrOf(primary.value);
});

const standbySub = computed(() => {
  if (!standby.value)
    return `${t("sysinfo.overview.not_enabled")} · ${t("sysinfo.overview.no_standby")}`;
  return `${stateOf(standby.value)} · ${addrOf(standby.value)}`;
});

const standbyEdge = computed(() => ({
  d: "M628 118 C692 118 716 180 768 180",
  live: standbyLive.value,
}));

const legend = computed(() =>
  [lanLive.value, mainLive.value, standbyLive.value].some(Boolean)
    ? [
        { key: "live", label: t("sysinfo.overview.edge_live") },
        { key: "disabled", label: t("sysinfo.overview.edge_disabled") },
      ]
    : [{ key: "disabled", label: t("sysinfo.overview.edge_disabled") }],
);

const fallbackText = computed(() => {
  const action = props.scope?.system_flow?.fallback_action;
  if (!action) return "--";
  return label(`wiring.fallback_${action}`, action);
});

const pool = computed(() =>
  props.wirings.map((wiring) => ({
    id: wiring.wiring_id,
    name: nameOf(wiring) || wiring.app_id,
    iface: wiring.iface_name || t("sysinfo.overview.no_iface"),
    state:
      activeId.value === wiring.wiring_id
        ? t("wiring.state_active")
        : stateOf(wiring),
    tone:
      activeId.value === wiring.wiring_id
        ? wiringHealthy(wiring.health_json)
          ? "mint"
          : "amber"
        : "gray",
  })),
);

const v6Text = computed(() =>
  props.scope?.ipv6_policy === "direct"
    ? t("sysinfo.overview.v6")
    : `IPv6 ${props.scope?.ipv6_policy || "--"}`,
);
</script>

<template>
  <div class="ov-topo-block">
    <div ref="wrap" class="ov-topo-scroll" :class="{ 'is-mobile': isMobile }">
      <div v-if="isMobile" class="ov-mtopo">
        <div class="ov-mnode">
          <span class="ov-mk">{{ t("sysinfo.overview.lan_source") }}</span>
          <strong>{{
            scope?.scope_kind === "default_lan"
              ? t("sysinfo.overview.all_lan")
              : scope?.scope_ref || "--"
          }}</strong>
          <small>{{ lanSub }}</small>
        </div>
        <i class="ov-mflow" aria-hidden="true"></i>
        <div class="ov-mnode">
          <span class="ov-mk">{{ t("sysinfo.overview.scope") }}</span>
          <strong>{{ scopeKind }} · {{ scopeState }}</strong>
          <small class="mono">{{
            lastReason || (scope?.scope_id ? scope.scope_id.slice(0, 8) : "--")
          }}</small>
        </div>
        <i class="ov-mflow" aria-hidden="true"></i>
        <div class="ov-mnode" :data-tone="mainTone">
          <span class="ov-mk">{{ t("sysinfo.overview.primary") }}</span>
          <strong>{{ primary ? nodeText(primary) : "—" }}</strong>
          <small class="mono">{{ mainSub }}</small>
        </div>
        <div
          class="ov-mnode"
          :class="{ 'is-standby': true }"
          :data-tone="standbyTone"
        >
          <span class="ov-mk">{{ t("sysinfo.overview.standby") }}</span>
          <strong>{{ standby ? nodeText(standby) : "—" }}</strong>
          <small class="mono">{{ standbySub }}</small>
        </div>
      </div>
      <div
        v-else
        class="ov-topo-box"
        :style="{ width: `${TOPO_W * scale}px`, height: `${TOPO_H * scale}px` }"
      >
        <div
          class="ov-topo"
          :style="{ transform: `scale(${scale})` }"
          :data-scale="scale"
        >
          <svg
            class="ov-topo-svg"
            viewBox="0 0 1080 236"
            width="1080"
            height="236"
            aria-hidden="true"
          >
            <defs>
              <linearGradient
                id="ov-edge-lan"
                gradientUnits="userSpaceOnUse"
                x1="240"
                y1="130"
                x2="348"
                y2="118"
              >
                <stop
                  offset="0"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".28"
                />
                <stop
                  offset="1"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".85"
                />
              </linearGradient>
              <linearGradient
                id="ov-edge-main"
                gradientUnits="userSpaceOnUse"
                x1="628"
                y1="118"
                x2="768"
                y2="56"
              >
                <stop
                  offset="0"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".28"
                />
                <stop
                  offset="1"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".85"
                />
              </linearGradient>
              <linearGradient
                id="ov-edge-standby"
                gradientUnits="userSpaceOnUse"
                x1="628"
                y1="118"
                x2="768"
                y2="180"
              >
                <stop
                  offset="0"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".28"
                />
                <stop
                  offset="1"
                  stop-color="var(--hig-accent)"
                  stop-opacity=".85"
                />
              </linearGradient>
            </defs>

            <g class="ov-edge" :class="{ live: lanLive }">
              <title>
                {{ t("sysinfo.overview.edge_live") }} ·
                {{ t("sysinfo.overview.edge_why_live") }}
              </title>
              <path
                d="M240 130 C294 130 300 118 348 118"
                :stroke="lanLive ? 'url(#ov-edge-lan)' : 'var(--hig-warn)'"
                :stroke-opacity="lanLive ? 1 : 0.45"
                :stroke-width="lanLive ? 1.7 : 1.2"
                :stroke-dasharray="lanLive ? undefined : '6 5'"
              />
              <circle
                cx="240"
                cy="130"
                r="3.2"
                :fill="lanLive ? 'var(--hig-accent)' : 'none'"
                :stroke="lanLive ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
              <circle
                cx="348"
                cy="118"
                r="3.2"
                :fill="lanLive ? 'var(--hig-accent)' : 'none'"
                :stroke="lanLive ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
            </g>

            <g class="ov-edge" :class="{ live: mainLive }">
              <title>
                {{ t("sysinfo.overview.edge_live") }} ·
                {{ t("sysinfo.overview.edge_why_live") }}
              </title>
              <path
                d="M628 118 C692 118 716 56 768 56"
                :stroke="mainLive ? 'url(#ov-edge-main)' : 'var(--hig-warn)'"
                :stroke-opacity="mainLive ? 1 : 0.45"
                :stroke-width="mainLive ? 1.7 : 1.2"
                :stroke-dasharray="mainLive ? undefined : '6 5'"
              />
              <circle
                cx="628"
                cy="118"
                r="3.2"
                :fill="mainLive ? 'var(--hig-accent)' : 'none'"
                :stroke="mainLive ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
              <circle
                cx="768"
                cy="56"
                r="3.2"
                :fill="mainLive ? 'var(--hig-accent)' : 'none'"
                :stroke="mainLive ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
            </g>

            <g class="ov-edge" :class="{ live: standbyEdge.live }">
              <title>
                {{ t("sysinfo.overview.edge_disabled") }} ·
                {{ t("sysinfo.overview.edge_why_disabled") }}
              </title>
              <path
                d="M628 118 C692 118 716 180 768 180"
                :stroke="
                  standbyEdge.live ? 'url(#ov-edge-standby)' : 'var(--hig-warn)'
                "
                :stroke-opacity="standbyEdge.live ? 1 : 0.45"
                :stroke-width="standbyEdge.live ? 1.7 : 1.2"
                :stroke-dasharray="standbyEdge.live ? undefined : '6 5'"
              />
              <circle
                cx="628"
                cy="118"
                r="3.2"
                :fill="standbyEdge.live ? 'var(--hig-accent)' : 'none'"
                :stroke="standbyEdge.live ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
              <circle
                cx="768"
                cy="180"
                r="3.2"
                :fill="standbyEdge.live ? 'var(--hig-accent)' : 'none'"
                :stroke="standbyEdge.live ? 'none' : 'var(--hig-warn)'"
                stroke-width="1.3"
              />
            </g>
          </svg>

          <div
            class="ov-tnode"
            style="left: 0; top: 88px; width: 236px; height: 84px"
            :title="`${t('sysinfo.overview.lan_source')} · ${lanSub}`"
          >
            <div class="k">
              <span class="bx" data-tone="gray">
                <svg viewBox="0 0 24 24">
                  <rect x="2" y="4" width="20" height="12" rx="2" />
                  <path d="M6 20h12M12 16v4" />
                </svg>
              </span>
              {{ t("sysinfo.overview.lan_source") }}
            </div>
            <div class="v">
              {{
                scope?.scope_kind === "default_lan"
                  ? t("sysinfo.overview.all_lan")
                  : scope?.scope_ref || "--"
              }}
            </div>
            <div class="s">{{ lanSub }}</div>
          </div>

          <div
            class="ov-tnode hi"
            style="left: 352px; top: 76px; width: 280px; height: 84px"
            :title="`${scopeKind} · ${scopeState} · ${lastReason}`"
          >
            <div class="k">
              <span class="bx" data-tone="prim">
                <svg viewBox="0 0 24 24">
                  <circle cx="18" cy="5" r="3" />
                  <circle cx="6" cy="12" r="3" />
                  <circle cx="18" cy="19" r="3" />
                  <path d="m8.6 10.7 6.8-4M8.6 13.3l6.8 4" />
                </svg>
              </span>
              {{ t("sysinfo.overview.scope") }}
            </div>
            <div class="v">{{ scopeKind }} · {{ scopeState }}</div>
            <div class="s mono">
              {{
                lastReason ||
                (scope?.scope_id ? scope.scope_id.slice(0, 8) : "--")
              }}
            </div>
          </div>

          <div
            class="ov-tnode"
            style="left: 772px; top: 14px; width: 308px; height: 84px"
            :data-tone="mainTone"
            :title="primary ? addrOf(primary) : t('sysinfo.overview.not_wired')"
          >
            <div class="k">
              <span class="bx" :data-tone="mainTone">
                <svg viewBox="0 0 24 24">
                  <path d="M4 12h12" />
                  <path d="m12 7 5 5-5 5" />
                  <path d="M20 5v14" />
                </svg>
              </span>
              {{ t("sysinfo.overview.primary") }}
            </div>
            <div class="v">{{ primary ? nodeText(primary) : "—" }}</div>
            <div class="s mono">{{ mainSub }}</div>
          </div>

          <div
            class="ov-tnode"
            style="left: 772px; top: 138px; width: 308px; height: 84px"
            :data-tone="standbyTone"
            :title="
              standby ? addrOf(standby) : t('sysinfo.overview.not_enabled')
            "
          >
            <div class="k">
              <span class="bx" :data-tone="standbyTone">
                <svg viewBox="0 0 24 24">
                  <path d="M12 2v6" />
                  <path d="M6 8h12l2 6H4Z" />
                  <path d="M12 14v8" />
                </svg>
              </span>
              {{ t("sysinfo.overview.standby") }}
            </div>
            <div class="v">{{ standby ? nodeText(standby) : "—" }}</div>
            <div class="s mono">{{ standbySub }}</div>
          </div>

          <i
            v-if="lanLive"
            class="ov-fdot"
            :style="{ offsetPath: `path('M240 130 C294 130 300 118 348 118')` }"
          ></i>
          <i
            v-if="mainLive"
            class="ov-fdot is-delayed"
            :style="{ offsetPath: `path('M628 118 C692 118 716 56 768 56')` }"
          ></i>
          <i
            v-if="standbyLive"
            class="ov-fdot is-delayed-2"
            :style="{ offsetPath: `path('M628 118 C692 118 716 180 768 180')` }"
          ></i>
        </div>
      </div>
    </div>

    <div class="ov-pool">
      <span class="ov-pool-k">{{ t("sysinfo.overview.pool") }}</span>
      <span v-for="item in pool" :key="item.id" class="ov-pc">
        <span class="ov-dot" :class="`is-${item.tone}`"></span>
        <b>{{ item.name }}</b>
        {{ item.iface }} {{ item.state }}
      </span>
      <span v-if="!pool.length" class="ov-pool-meta">
        {{ t("sysinfo.overview.no_wiring") }}
      </span>
      <span class="ov-pool-meta">
        {{ t("sysinfo.overview.fallback", { action: fallbackText }) }} ·
        {{ v6Text }}
      </span>
    </div>

    <div class="ov-legend-row">
      <span v-for="item in legend" :key="item.key" class="ov-edge-legend">
        <svg width="34" height="12" viewBox="0 0 34 12" aria-hidden="true">
          <path
            v-if="item.key === 'live'"
            d="M1 6h32"
            stroke="var(--hig-accent)"
            stroke-width="1.7"
            stroke-linecap="round"
          />
          <path
            v-else
            d="M1 6h32"
            stroke="var(--hig-warn)"
            stroke-opacity=".55"
            stroke-width="1.2"
            stroke-dasharray="6 5"
            stroke-linecap="round"
          />
          <circle
            cx="17"
            cy="6"
            r="3.2"
            :fill="item.key === 'live' ? 'var(--hig-accent)' : 'none'"
            :stroke="item.key === 'live' ? 'none' : 'var(--hig-warn)'"
            stroke-width="1.3"
          />
        </svg>
        {{ item.label }}
      </span>
    </div>
  </div>
</template>

<style scoped>
.ov-topo-scroll.is-mobile {
  overflow: visible;
}
.ov-mtopo {
  display: grid;
  gap: 0;
  min-width: 0;
}
.ov-mnode {
  display: grid;
  gap: 3px;
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--hig-separator);
  border-left: 3px solid var(--hig-text3);
  border-radius: 10px;
  background: var(--hig-surface);
}
.ov-mnode[data-tone="mint"] {
  border-left-color: var(--hig-mint, #2bb673);
}
.ov-mnode[data-tone="amber"] {
  border-left-color: var(--hig-warn, #c58a1c);
}
.ov-mnode[data-tone="prim"] {
  border-left-color: var(--hig-accent);
}
.ov-mk {
  color: var(--hig-text3);
  font-size: 10px;
  line-height: 14px;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.ov-mnode strong {
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 600;
  line-height: 18px;
  overflow-wrap: anywhere;
}
.ov-mnode small {
  color: var(--hig-text2);
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}
.ov-mflow {
  display: block;
  width: 1px;
  height: 14px;
  margin-left: 22px;
  background: var(--hig-separator);
}
.ov-mnode.is-standby {
  margin-top: 8px;
  border-left-style: dashed;
}
</style>
