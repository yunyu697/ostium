<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import {
  get_app_wirings,
  get_egress_latency,
  get_failover_events,
  get_scope_snapshot,
  type AppWiring,
  type EgressLatencyItem,
  type EgressLatencySnapshot,
  type EgressScope,
  type FailoverEvent,
} from "@/api/wiring";

type TagType = "default" | "success" | "warning" | "error" | "info";
type HealthState = "ok" | "partial" | "down" | "unknown";

const { t, te } = useI18n();

const loading = ref(true);
const error = ref("");
const wirings = ref<AppWiring[]>([]);
const scopes = ref<EgressScope[]>([]);
const events = ref<FailoverEvent[]>([]);
const latency = ref<EgressLatencySnapshot>({
  window_secs: 3600,
  sample_interval_secs: 15,
  items: [],
});
const membership = ref("source_cidr");
const updatedAt = ref<number | null>(null);

/** 与后端 `EVENT_PAGE_DEFAULT` 对齐：首屏 24 条只需要第一页。 */
const EVENTS_PAGE_SIZE = 50;
const eventsTotal = ref(0);
const modalEvents = ref<FailoverEvent[]>([]);
const modalTotal = ref(0);
const modalPage = ref(0);
const modalLoading = ref(false);

let timer: number | null = null;

async function load(silent = false) {
  if (!silent) loading.value = true;
  error.value = "";
  try {
    const [nextWirings, nextScopes, nextLatency] = await Promise.all([
      get_app_wirings(),
      get_scope_snapshot(),
      get_egress_latency(),
    ]);
    wirings.value = nextWirings;
    scopes.value = nextScopes.items;
    latency.value = nextLatency;
    membership.value = nextScopes.membership;
    const scopeId = nextScopes.items[0]?.scope_id;
    const page = await get_failover_events(scopeId, {
      limit: EVENTS_PAGE_SIZE,
      offset: 0,
    });
    events.value = page.items;
    eventsTotal.value = page.total;
    updatedAt.value = Date.now();
  } catch (e: any) {
    error.value = e?.response?.data?.message ?? e?.message ?? String(e);
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(() => {
  load();
  // 只读页没有操作入口，靠轮询跟上面板里的切换；静默刷新，不闪 spinner。
  timer = window.setInterval(() => load(true), 15000);
});

onBeforeUnmount(() => {
  if (timer) window.clearInterval(timer);
});

const firstScope = computed<EgressScope | null>(() => scopes.value[0] ?? null);

const wiringMap = computed<Record<string, AppWiring>>(() => {
  const map: Record<string, AppWiring> = {};
  for (const w of wirings.value) map[w.wiring_id] = w;
  return map;
});

function egressLabel(id?: string | null): string {
  if (!id) return t("wiring.none");
  const w = wiringMap.value[id];
  return w
    ? `${w.app_id} · ${w.iface_name ?? w.wiring_id.slice(0, 8)}`
    : id.slice(0, 8);
}

// 统计卡的大字只放出口名（原型 .v 是 24/700，一屏只放一个词）：
// 「mihomo · mihomo-tun」这种复合装在 24px 下会吃掉整格宽，网卡与端口退到脚注。
function egressName(id?: string | null): string {
  if (!id) return t("wiring.none");
  const w = wiringMap.value[id];
  return w ? w.app_id : id.slice(0, 8);
}

function egressFoot(id?: string | null): string {
  const w = wiringOf(id);
  if (!w) return "-";
  const parts = [w.iface_name ?? t("wiring.none"), w.subnet ?? "-"];
  if (w.mixed_port !== null && w.mixed_port !== undefined) {
    parts.push(`:${w.mixed_port}`);
  }
  return parts.join(" · ");
}

function wiringOf(id?: string | null): AppWiring | undefined {
  return id ? wiringMap.value[id] : undefined;
}

// 拓扑的「来源」等价于该 scope 的成员 CIDR；默认 scope 为空即全部 LAN。
// 一张 scope 表同时装 v4/v6 成员，两个家族分开下发；只有在混着的时候才打家族标，
// 单一家族直接给地址（`::` 本身就能认出 v6），不让常驻面多出一列无意义的标。
type MemberRow = { family: "ipv4" | "ipv6"; label: string; text: string };

function memberRows(scope: EgressScope): MemberRow[] {
  const v4 = scope.ipv4_cidrs ?? [];
  const v6 = scope.ipv6_cidrs ?? [];
  if (!v4.length && !v6.length) return [];
  const mixed = v4.length > 0 && v6.length > 0;
  const rows: MemberRow[] = [];
  if (v4.length) {
    rows.push({
      family: "ipv4",
      label: mixed ? t("wiring.members_ipv4") : "",
      text: v4.join(" "),
    });
  }
  if (v6.length) {
    rows.push({
      family: "ipv6",
      label: mixed ? t("wiring.members_ipv6") : "",
      text: v6.join(" "),
    });
  }
  return rows;
}

// 拓扑「来源」节点为空时的兜底文案（默认 scope 不填成员即覆盖整个 LAN）。
function membersEmptyLabel(): string {
  return t("wiring.topo_lan_default");
}

// 拓扑节点只放「一眼能验」的值：网卡名、子网、代理端口，细节还在详情抽屉里。
function egressFacts(id?: string | null): string {
  const w = wiringOf(id);
  if (!w) return "-";
  const parts = [w.iface_name ?? t("wiring.none"), w.subnet ?? "-"];
  if (w.mixed_port !== null && w.mixed_port !== undefined) {
    parts.push(`${t("wiring.mixed")}:${w.mixed_port}`);
  }
  return parts.join(" · ");
}

// 备用与当前出口是同一个接线时，再把它当"另一条路"展示会让读的人误以为
// 还有独立备份；此时只说明"与当前出口同一"，切换能力仍由 policy 那行交代。
function standbyLabel(scope?: EgressScope | null): string {
  if (!scope?.standby_egress) return t("wiring.none");
  if (scope.standby_egress === scope.active_egress) {
    return t("wiring.standby_same");
  }
  return egressLabel(scope.standby_egress);
}

function scopeLabel(scope: EgressScope): string {
  const key = `wiring.scope_kind_${scope.scope_kind}`;
  return te(key) ? t(key) : scope.scope_kind;
}

function stateLabel(state?: string | null): string {
  const key = `wiring.state_${state ?? "unknown"}`;
  return te(key) ? t(key) : t("wiring.state_unknown");
}

function policyLabel(policy?: string | null): string {
  const key = `wiring.policy_${policy ?? "manual"}`;
  return te(key) ? t(key) : (policy ?? "-");
}

function ipv6Label(policy?: string | null): string {
  const key = `wiring.ipv6_${policy ?? "direct"}`;
  return te(key) ? t(key) : (policy ?? "-");
}

function fallbackLabel(action?: string | null): string {
  const key = `wiring.fallback_${action ?? "direct"}`;
  return te(key) ? t(key) : (action ?? "-");
}

function flowStateLabel(state?: string | null): string {
  const key = `wiring.flow_${state ?? "disabled"}`;
  return te(key) ? t(key) : (state ?? "-");
}

function flowTone(state?: string | null): TagType {
  if (state === "active") return "success";
  if (state === "failed") return "error";
  if (state === "pending") return "warning";
  return "default";
}

function stateTone(state?: string | null): TagType {
  if (state === "normal") return "success";
  if (state === "standby_active" || state === "flapping") return "warning";
  if (state === "both_down") return "error";
  if (state === "manual_hold") return "info";
  return "default";
}

// 维护窗口结束但自动回切失败：scope 保持在备位上，界面必须说清"窗口已收尾、
// 回切没成功"，否则只能从 last_reason 的裸字符串猜。判据只看 scope 行，事件
// 只用来取失败原因文案；每次加载算一遍，模板里按键取。
const gaps = computed<
  Record<string, { target: string; kept: string; error: string | null }>
>(() => {
  const out: Record<
    string,
    { target: string; kept: string; error: string | null }
  > = {};
  const ev = events.value.find(
    (e) => e.reason === "maintenance_auto_failback_failed",
  );
  const raw = ev?.detail_json?.error;
  for (const scope of scopes.value) {
    if (scope.state !== "standby_active" || scope.maintenance) continue;
    if (scope.last_reason !== "maintenance_auto_failback_failed") continue;
    out[scope.scope_id] = {
      target: egressLabel(scope.preferred_primary_egress),
      kept: egressLabel(scope.active_egress),
      error: typeof raw === "string" ? raw : null,
    };
  }
  return out;
});

function healthOf(w: AppWiring): HealthState {
  const h = w.health_json;
  if (!h || h.checked_at == null) return "unknown";
  // 端口开 ≠ 代理真能用 ≠ 控制器真能读：`proxy_ready` 是真发一次 CONNECT 的结果，
  // `api_ready` 是真读一次 `/proxies` 的结果，两者都必须进总判定，否则端口通但节点
  // 全挂的接线会被标成“正常”。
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

// 「没在用」和「用了但坏了」是两件事：一条接线如果既不是任何作用域的当前出口、
// 也不是备用，它本来就不承担流量；此时按健康判据算出来的 partial 只是探测事实，
// 摆成「部分异常」等于天天报故障（sing-box 演练占位就是这样，DT-530 同族）。
// 这类接线单独说成「未启用」，逐项健康事实照旧列在下面，不隐藏任何一种状态。
function wiringInService(w: AppWiring): boolean {
  const id = w.wiring_id;
  return scopes.value.some(
    (s) => s.active_egress === id || s.standby_egress === id,
  );
}

const latencyById = computed<Record<string, EgressLatencyItem>>(() => {
  const map: Record<string, EgressLatencyItem> = {};
  for (const item of latency.value.items) map[item.wiring_id] = item;
  return map;
});

// 所有出口共用一个横轴，才能直接比较「谁的 p95 更长」；单行各自归一化会把
// 30 ms 和 300 ms 画成一样长。下限 10 ms 防止全 0 时出现除零。
const latencyScale = computed<number>(() => {
  const max = Math.max(0, ...latency.value.items.map((i) => i.max_ms ?? 0));
  return Math.max(10, Math.ceil(max / 10) * 10);
});

function latencyItem(w: AppWiring): EgressLatencyItem | undefined {
  return latencyById.value[w.wiring_id];
}

function latencyEmptyLabel(w: AppWiring): string {
  const item = latencyItem(w);
  if (!wiringInService(w)) return t("wiring.latency_idle");
  if (!item || item.samples === 0) return t("wiring.latency_waiting");
  return "";
}

function latencyPct(value?: number | null): string {
  const pct = Math.min(
    100,
    Math.max(0, ((value ?? 0) / latencyScale.value) * 100),
  );
  return `${pct}%`;
}

function latencyBand(from?: number | null, to?: number | null): string {
  const pct = Math.min(
    100,
    Math.max(0, (((to ?? 0) - (from ?? 0)) / latencyScale.value) * 100),
  );
  return `${pct}%`;
}

function healthTone(w: AppWiring): TagType {
  if (!wiringInService(w)) return "default";
  const state = healthOf(w);
  if (state === "ok") return "success";
  if (state === "partial") return "warning";
  if (state === "down") return "error";
  return "default";
}

function healthLabel(w: AppWiring): string {
  if (!wiringInService(w)) return t("wiring.health_idle");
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
  // 代理出口与控制接口是两件事：端口在、进程活着也可能节点全挂或 API 401。
  if (typeof h.proxy_ready === "boolean") {
    facts.push({ key: "proxy", label: t("wiring.proxy"), ok: h.proxy_ready });
  }
  if (typeof h.api_ready === "boolean") {
    facts.push({ key: "api", label: t("wiring.api"), ok: h.api_ready });
  }
  return facts;
}

function eventLabel(type: string): string {
  const key = `wiring.event_${type}`;
  return te(key) ? t(key) : t("wiring.event_unknown");
}

// 事件色按"结局"而不是"类型"：维护结束但回切失败要和普通维护结束区分开。
function eventTone(event: FailoverEvent): TagType {
  if (event.reason === "maintenance_auto_failback_failed") return "warning";
  return eventTypeTone(event.event_type);
}

function eventTypeTone(type: string): TagType {
  if (type === "both_down" || type === "failover_locked") return "error";
  if (
    type === "auto_failover" ||
    type === "standby_attach" ||
    type === "recovery"
  ) {
    return "warning";
  }
  if (
    type === "auto_failback" ||
    type === "failback" ||
    type === "manual_switch" ||
    type === "auto_recover"
  ) {
    return "info";
  }
  return "default";
}

function reasonLabel(reason?: string | null): string {
  if (!reason) return "-";
  const key = `wiring.reason_${reason}`;
  // 未登记的原因不回裸枚举值：界面上出现 `app_start_reattach` 这类内部标识
  // 既不可读也暴露实现细节，统一落到「其他原因」。
  return te(key) ? t(key) : t("wiring.reason_unknown");
}

function actorLabel(actor?: string | null): string {
  const key = `wiring.actor_${actor ?? "system"}`;
  return te(key) ? t(key) : (actor ?? "-");
}

function formatTime(ts?: number | null): string {
  if (!ts) return "-";
  return new Date(ts * 1000).toLocaleString();
}

const recentEvents = computed(() =>
  events.value
    .filter((e) => e.event_type !== "system_flow_publish")
    .slice(0, 24),
);

// 默认面只放最近 24 条（技术层不外露）；「显示全部」是显式触发，按页向后端
// 拉，不再整份下载：例行 Flow 发布增长快，整表轮询会把总线拖慢。
const modalPages = computed(() =>
  Math.max(1, Math.ceil(modalTotal.value / EVENTS_PAGE_SIZE)),
);

const showAllEvents = ref(false);
const detailWiring = ref<AppWiring | null>(null);

async function loadEventPage(page: number) {
  modalLoading.value = true;
  try {
    const data = await get_failover_events(firstScope.value?.scope_id, {
      limit: EVENTS_PAGE_SIZE,
      offset: page * EVENTS_PAGE_SIZE,
    });
    modalEvents.value = data.items;
    modalTotal.value = data.total;
    modalPage.value = page;
  } catch (e: any) {
    error.value = e?.response?.data?.message ?? e?.message ?? String(e);
  } finally {
    modalLoading.value = false;
  }
}

function openEventList() {
  showAllEvents.value = true;
  loadEventPage(0);
}

function gotoEventPage(page: number) {
  if (page < 0 || page >= modalPages.value || modalLoading.value) return;
  loadEventPage(page);
}

function openWiringDetail(wiring: AppWiring) {
  detailWiring.value = wiring;
}

const updatedText = computed(() =>
  updatedAt.value ? new Date(updatedAt.value).toLocaleTimeString() : "",
);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">
          {{ t("wiring.title") }}
          <n-tag
            v-if="membership === 'source_cidr'"
            size="small"
            type="info"
            :bordered="false"
            class="pg-title__tag"
            >{{ t("wiring.membership_source_cidr") }}</n-tag
          >
        </div>
        <div class="pg-lede">{{ t("wiring.subtitle") }}</div>
      </div>
      <span class="pg-sp" />
      <div class="pg-actions">
        <span v-if="updatedText" class="pg-updated">{{
          t("wiring.updated", { time: updatedText })
        }}</span>
        <n-button :loading="loading" @click="load()">
          {{ t("common.refresh") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="error" type="error" :title="t('wiring.error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="egress-error-text">{{ error }}</span>
        <n-button size="tiny" @click="load()">{{ t("wiring.retry") }}</n-button>
      </n-flex>
    </n-alert>

    <n-spin :show="loading" :description="t('wiring.loading')">
      <n-empty
        v-if="!loading && scopes.length === 0 && wirings.length === 0"
        :description="t('wiring.empty')"
        class="egress-empty"
      />

      <n-flex v-else vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 7h16M4 12h10M4 17h6" />
                </svg>
              </span>
              <span class="k">{{ t("wiring.state") }}</span>
            </div>
            <div class="v">{{ stateLabel(firstScope?.state) }}</div>
            <div class="f">
              <span
                class="eg-dot"
                :data-tone="stateTone(firstScope?.state)"
              ></span>
              {{ reasonLabel(firstScope?.last_reason) }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h14M13 6l6 6-6 6" />
                </svg>
              </span>
              <span class="k">{{ t("wiring.active") }}</span>
            </div>
            <div class="v">{{ egressName(firstScope?.active_egress) }}</div>
            <div class="f">{{ egressFoot(firstScope?.active_egress) }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h16M8 8l-4 4 4 4M16 8l4 4-4 4" />
                </svg>
              </span>
              <span class="k">{{ t("wiring.standby") }}</span>
            </div>
            <div class="v">{{ standbyLabel(firstScope) }}</div>
            <div class="f">{{ policyLabel(firstScope?.failover_policy) }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="8" />
                  <path d="M12 7v5l3 2" />
                </svg>
              </span>
              <span class="k">{{ t("wiring.switch_budget") }}</span>
            </div>
            <div class="v">
              {{
                t("wiring.budget_value", {
                  n: firstScope?.switch_count_1h ?? 0,
                })
              }}
            </div>
            <div class="f">
              {{ t("wiring.last_switch") }}:
              {{ formatTime(firstScope?.last_switch_at) }}
            </div>
          </div>
        </div>

        <n-card class="m3-detail-card egress-card">
          <template #header>
            <div class="section-title">
              <strong>{{ t("wiring.topology") }}</strong>
              <span class="section-hint">{{ t("wiring.topology_hint") }}</span>
            </div>
          </template>

          <n-empty
            v-if="scopes.length === 0"
            :description="t('wiring.empty')"
            class="section-empty"
          />
          <div v-else class="topo">
            <div
              v-for="scope in scopes"
              :key="scope.scope_id"
              class="topo-lane"
            >
              <div class="topo-node">
                <div class="topo-k">{{ t("wiring.topo_lan") }}</div>
                <div class="topo-v mono topo-wrap">
                  <div v-if="memberRows(scope).length === 0">
                    {{ membersEmptyLabel() }}
                  </div>
                  <div
                    v-for="row in memberRows(scope)"
                    :key="`${scope.scope_id}-${row.family}`"
                    class="member-row"
                  >
                    <span v-if="row.label" class="member-family">
                      {{ row.label }}
                    </span>
                    <span class="member-text">{{ row.text }}</span>
                  </div>
                </div>
              </div>
              <div class="topo-link" aria-hidden="true"></div>
              <div class="topo-node topo-scope">
                <div class="topo-k">{{ t("wiring.topo_scope") }}</div>
                <div class="topo-v">
                  {{ scopeLabel(scope) }} · {{ stateLabel(scope.state) }}
                </div>
                <div class="topo-sub">{{ reasonLabel(scope.last_reason) }}</div>
              </div>
              <div class="topo-link" aria-hidden="true"></div>
              <div class="topo-node topo-active">
                <div class="topo-k">{{ t("wiring.topo_egress") }}</div>
                <div class="topo-v">{{ egressLabel(scope.active_egress) }}</div>
                <div class="topo-sub mono">
                  {{ egressFacts(scope.active_egress) }}
                </div>
              </div>
            </div>
          </div>

          <div v-if="wirings.length" class="topo-pool">
            <div class="topo-pool-k">{{ t("wiring.topo_pool") }}</div>
            <div class="topo-chips">
              <div
                v-for="wiring in wirings"
                :key="wiring.wiring_id"
                class="topo-chip"
              >
                <span
                  class="topo-dot"
                  :class="`topo-dot-${healthTone(wiring)}`"
                  aria-hidden="true"
                ></span>
                <span class="topo-chip-name">{{ wiring.app_id }}</span>
                <span class="mono topo-chip-iface">
                  {{ wiring.iface_name ?? "-" }}
                </span>
                <span class="topo-chip-state">{{ healthLabel(wiring) }}</span>
              </div>
            </div>
          </div>

          <div class="topo-foot">
            <span>
              {{
                t("wiring.topo_fallback", {
                  action: fallbackLabel(
                    firstScope?.system_flow?.fallback_action,
                  ),
                })
              }}
            </span>
            <span>{{ t("wiring.topo_v6") }}</span>
          </div>
        </n-card>

        <n-grid cols="1 980:2" x-gap="16" y-gap="16">
          <n-grid-item>
            <n-card class="m3-detail-card egress-card">
              <template #header>
                <div class="section-title">
                  <strong>{{ t("wiring.scopes") }}</strong>
                  <span class="section-hint">{{ scopes.length }}</span>
                </div>
              </template>

              <n-empty
                v-if="scopes.length === 0"
                :description="t('wiring.empty')"
                class="section-empty"
              />
              <template v-else>
                <div
                  v-for="scope in scopes"
                  :key="scope.scope_id"
                  class="scope-row"
                >
                  <div class="scope-head">
                    <div>
                      <div class="scope-name">{{ scopeLabel(scope) }}</div>
                      <div class="mono">{{ scope.scope_id }}</div>
                    </div>
                    <n-tag
                      :type="stateTone(scope.state)"
                      :bordered="false"
                      size="small"
                    >
                      {{ stateLabel(scope.state) }}
                    </n-tag>
                    <n-tag v-if="scope.readonly" :bordered="false" size="small">
                      {{ t("wiring.readonly") }}
                    </n-tag>
                  </div>

                  <div v-if="gaps[scope.scope_id]" class="scope-gap">
                    <n-alert
                      type="warning"
                      :bordered="false"
                      :title="t('wiring.gap_title')"
                    >
                      <div class="gap-body">
                        {{
                          t("wiring.gap_body", {
                            target: gaps[scope.scope_id].target,
                            kept: gaps[scope.scope_id].kept,
                          })
                        }}
                      </div>
                      <div
                        v-if="gaps[scope.scope_id].error"
                        class="gap-body gap-reason"
                      >
                        {{
                          t("wiring.gap_error", {
                            error: gaps[scope.scope_id].error,
                          })
                        }}
                      </div>
                      <div class="gap-body">
                        {{
                          t("wiring.gap_action", {
                            target: gaps[scope.scope_id].target,
                            kept: gaps[scope.scope_id].kept,
                            id: scope.scope_id,
                          })
                        }}
                      </div>
                    </n-alert>
                  </div>

                  <div class="scope-path">
                    <div class="path-cell">
                      <div class="path-k">{{ t("wiring.primary") }}</div>
                      <div class="path-v">
                        {{ egressLabel(scope.preferred_primary_egress) }}
                      </div>
                    </div>
                    <div class="path-cell">
                      <div class="path-k">{{ t("wiring.standby") }}</div>
                      <div class="path-v">{{ standbyLabel(scope) }}</div>
                    </div>
                    <div class="path-cell">
                      <div class="path-k">{{ t("wiring.active") }}</div>
                      <div class="path-v">
                        {{ egressLabel(scope.active_egress) }}
                      </div>
                    </div>
                  </div>

                  <dl class="scope-facts">
                    <div>
                      <dt>{{ t("wiring.flow_state") }}</dt>
                      <dd>
                        <n-tag
                          :type="flowTone(scope.system_flow?.state)"
                          :bordered="false"
                          size="tiny"
                        >
                          {{ flowStateLabel(scope.system_flow?.state) }}
                        </n-tag>
                      </dd>
                    </div>
                    <div>
                      <dt>{{ t("wiring.revision") }}</dt>
                      <dd>{{ scope.system_flow?.compiled_revision ?? "-" }}</dd>
                    </div>
                    <div>
                      <dt>{{ t("wiring.fallback") }}</dt>
                      <dd>
                        {{ fallbackLabel(scope.system_flow?.fallback_action) }}
                      </dd>
                    </div>
                    <div>
                      <dt>{{ t("wiring.policy") }}</dt>
                      <dd>{{ policyLabel(scope.failover_policy) }}</dd>
                    </div>
                    <div class="fact-wide">
                      <dt>{{ t("wiring.members") }}</dt>
                      <dd class="mono">
                        <div v-if="memberRows(scope).length === 0">
                          {{ t("wiring.none") }}
                        </div>
                        <div
                          v-for="row in memberRows(scope)"
                          :key="row.family"
                          class="member-row"
                        >
                          <span v-if="row.label" class="member-family">
                            {{ row.label }}
                          </span>
                          <span class="member-text">{{ row.text }}</span>
                        </div>
                      </dd>
                    </div>
                    <div>
                      <dt>{{ t("wiring.ipv6_policy") }}</dt>
                      <dd>{{ ipv6Label(scope.ipv6_policy) }}</dd>
                    </div>
                    <div>
                      <dt>{{ t("wiring.maintenance") }}</dt>
                      <dd>
                        {{
                          scope.maintenance
                            ? t("wiring.maintenance_on")
                            : t("wiring.maintenance_off")
                        }}
                      </dd>
                    </div>
                  </dl>

                  <div v-if="scope.system_flow?.last_error" class="flow-error">
                    {{ t("wiring.flow_error") }}:
                    {{ scope.system_flow.last_error }}
                  </div>
                </div>
              </template>
            </n-card>
          </n-grid-item>

          <n-grid-item>
            <n-card class="m3-detail-card egress-card">
              <template #header>
                <div class="section-title">
                  <strong>{{ t("wiring.wirings") }}</strong>
                  <span class="section-hint">{{ wirings.length }}</span>
                </div>
              </template>

              <n-empty
                v-if="wirings.length === 0"
                :description="t('wiring.empty')"
                class="section-empty"
              />
              <template v-else>
                <div
                  v-for="wiring in wirings"
                  :key="wiring.wiring_id"
                  class="wiring-row"
                >
                  <div class="wiring-head">
                    <div>
                      <div class="wiring-name">{{ wiring.app_id }}</div>
                      <div class="mono">
                        {{ wiring.iface_name ?? wiring.wiring_id }}
                      </div>
                    </div>
                    <div class="wiring-head-right">
                      <n-tag
                        :type="healthTone(wiring)"
                        :bordered="false"
                        size="small"
                      >
                        {{ healthLabel(wiring) }}
                      </n-tag>
                      <n-button
                        size="small"
                        class="detail-btn"
                        @click="openWiringDetail(wiring)"
                      >
                        {{ t("wiring.detail") }}
                      </n-button>
                    </div>
                  </div>

                  <div class="wiring-facts">
                    <span>{{ wiring.subnet ?? "-" }}</span>
                    <span>
                      {{ t("wiring.mixed") }} :{{ wiring.mixed_port ?? "-" }}
                    </span>
                    <span v-if="wiring.last_ifindex !== null">
                      ifindex {{ wiring.last_ifindex }}
                    </span>
                  </div>

                  <div class="health-facts">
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

                  <div
                    v-if="!wiringInService(wiring)"
                    class="section-hint wiring-idle-note"
                  >
                    {{ t("wiring.idle_note") }}
                  </div>
                </div>
              </template>
            </n-card>
          </n-grid-item>
        </n-grid>

        <n-card class="m3-detail-card egress-card latency-card">
          <template #header>
            <div class="section-title">
              <strong>{{ t("wiring.latency_title") }}</strong>
              <span class="section-hint">{{ t("wiring.latency_hint") }}</span>
            </div>
          </template>

          <n-empty
            v-if="wirings.length === 0"
            :description="t('wiring.empty')"
            class="section-empty"
          />
          <div v-else class="lat-bars">
            <div
              v-for="wiring in wirings"
              :key="wiring.wiring_id"
              class="lat-row"
            >
              <div class="lat-head">
                <b>{{ wiring.app_id }}</b>
                <span class="lat-sp" />
                <i v-if="latencyItem(wiring)?.available">
                  {{ latencyItem(wiring)?.p95_ms }} ms · p95
                </i>
                <i v-else class="lat-muted">{{ latencyEmptyLabel(wiring) }}</i>
              </div>

              <div
                v-if="latencyItem(wiring)?.available"
                class="lat-track"
                role="img"
                :aria-label="`${wiring.app_id} p50 ${latencyItem(wiring)?.p50_ms} ms, p95 ${latencyItem(wiring)?.p95_ms} ms, max ${latencyItem(wiring)?.max_ms} ms`"
              >
                <i
                  class="a"
                  :style="{ width: latencyPct(latencyItem(wiring)?.p50_ms) }"
                ></i>
                <i
                  class="b"
                  :style="{
                    left: latencyPct(latencyItem(wiring)?.p50_ms),
                    width: latencyBand(
                      latencyItem(wiring)?.p50_ms,
                      latencyItem(wiring)?.p95_ms,
                    ),
                  }"
                ></i>
                <i
                  class="c"
                  :style="{
                    left: latencyPct(latencyItem(wiring)?.p95_ms),
                    width: latencyBand(
                      latencyItem(wiring)?.p95_ms,
                      latencyItem(wiring)?.max_ms,
                    ),
                  }"
                ></i>
              </div>

              <div v-if="latencyItem(wiring)?.available" class="lat-foot">
                <span>p50 {{ latencyItem(wiring)?.p50_ms }} ms</span>
                <span>p95 {{ latencyItem(wiring)?.p95_ms }} ms</span>
                <span>max {{ latencyItem(wiring)?.max_ms }} ms</span>
                <span class="lat-sp" />
                <span class="lat-muted">
                  {{
                    t("wiring.latency_samples", {
                      n: latencyItem(wiring)?.samples ?? 0,
                    })
                  }}
                  <template v-if="latencyItem(wiring)?.failures">
                    ·
                    {{
                      t("wiring.latency_failures", {
                        n: latencyItem(wiring)?.failures,
                      })
                    }}
                  </template>
                </span>
              </div>
              <div v-else class="lat-track lat-track-empty"></div>
            </div>

            <div class="lat-legend">
              <span
                ><i class="solid"></i>{{ t("wiring.latency_legend_p50") }}</span
              >
              <span
                ><i class="band"></i>{{ t("wiring.latency_legend_band") }}</span
              >
              <span
                ><i class="tail"></i>{{ t("wiring.latency_legend_tail") }}</span
              >
            </div>
            <div class="lat-scale" aria-hidden="true">
              <span>0 ms</span>
              <span>{{ latencyScale }} ms</span>
            </div>
            <div class="lat-cap">
              <span>{{ t("wiring.latency_probe") }}</span>
              <span class="lat-sp" />
              <span>{{ t("wiring.latency_window") }}</span>
            </div>
          </div>
        </n-card>

        <n-card class="m3-detail-card egress-card">
          <template #header>
            <div class="section-title">
              <strong>{{ t("wiring.events") }}</strong>
              <div class="section-actions">
                <span class="section-hint">
                  {{ t("wiring.events_note", { n: recentEvents.length }) }}
                </span>
                <n-button
                  size="tiny"
                  quaternary
                  :disabled="events.length === 0"
                  @click="openEventList"
                >
                  {{ t("wiring.events_all") }}
                </n-button>
              </div>
            </div>
          </template>

          <n-empty
            v-if="recentEvents.length === 0"
            :description="t('wiring.event_empty')"
            class="section-empty"
          />
          <div v-else class="event-list">
            <div
              v-for="event in recentEvents"
              :key="event.event_id"
              class="event-row"
            >
              <div class="event-time">{{ formatTime(event.occurred_at) }}</div>
              <div class="event-body">
                <div class="event-head">
                  <n-tag
                    :type="eventTone(event)"
                    :bordered="false"
                    size="small"
                  >
                    {{ eventLabel(event.event_type) }}
                  </n-tag>
                  <span class="event-reason">{{
                    reasonLabel(event.reason)
                  }}</span>
                  <n-tag
                    v-if="event.result !== 'success'"
                    type="error"
                    size="tiny"
                  >
                    {{ t("wiring.result_failure") }}
                  </n-tag>
                </div>
                <div class="event-path">
                  <span>{{ egressLabel(event.from_egress) }}</span>
                  <span class="event-sep" aria-hidden="true"></span>
                  <span>{{ egressLabel(event.to_egress) }}</span>
                </div>
              </div>
              <div class="event-actor">{{ actorLabel(event.actor) }}</div>
            </div>
          </div>
        </n-card>
      </n-flex>
    </n-spin>

    <n-modal
      v-model:show="showAllEvents"
      preset="card"
      :title="t('wiring.events_all_title')"
      class="event-modal"
      :style="{ width: 'min(960px, 92vw)', maxHeight: '88vh' }"
    >
      <div class="event-modal-meta">{{ t("wiring.events_all_note") }}</div>
      <div class="event-modal-count">
        {{ t("wiring.events_count", { n: modalTotal }) }}
      </div>
      <n-spin :show="modalLoading">
        <n-empty
          v-if="modalEvents.length === 0 && !modalLoading"
          :description="t('wiring.event_empty')"
          class="section-empty"
        />
        <div v-else class="event-list event-list-scroll">
          <div
            v-for="event in modalEvents"
            :key="event.event_id"
            class="event-row"
          >
            <div class="event-time">{{ formatTime(event.occurred_at) }}</div>
            <div class="event-body">
              <div class="event-head">
                <n-tag :type="eventTone(event)" :bordered="false" size="small">
                  {{ eventLabel(event.event_type) }}
                </n-tag>
                <span class="event-reason">{{
                  reasonLabel(event.reason)
                }}</span>
                <n-tag
                  v-if="event.result !== 'success'"
                  type="error"
                  size="tiny"
                >
                  {{ t("wiring.result_failure") }}
                </n-tag>
              </div>
              <div class="event-path">
                <span>{{ egressLabel(event.from_egress) }}</span>
                <span class="event-sep" aria-hidden="true"></span>
                <span>{{ egressLabel(event.to_egress) }}</span>
              </div>
            </div>
            <div class="event-actor">{{ actorLabel(event.actor) }}</div>
          </div>
        </div>
      </n-spin>
      <div v-if="modalPages > 1" class="event-modal-pager">
        <n-button
          size="tiny"
          :disabled="modalPage === 0 || modalLoading"
          @click="gotoEventPage(modalPage - 1)"
        >
          {{ t("wiring.events_prev") }}
        </n-button>
        <span class="event-modal-page">
          {{
            t("wiring.events_page", { page: modalPage + 1, pages: modalPages })
          }}
        </span>
        <n-button
          size="tiny"
          :disabled="modalPage + 1 >= modalPages || modalLoading"
          @click="gotoEventPage(modalPage + 1)"
        >
          {{ t("wiring.events_next") }}
        </n-button>
      </div>
    </n-modal>

    <n-drawer
      :show="detailWiring !== null"
      :width="'min(420px, 100vw)'"
      placement="right"
      @update:show="(v: boolean) => (detailWiring = v ? detailWiring : null)"
    >
      <n-drawer-content
        v-if="detailWiring"
        :title="t('wiring.detail_title', { app: detailWiring.app_id })"
        closable
      >
        <div class="detail-note">{{ t("wiring.detail_note") }}</div>
        <dl class="scope-facts detail-facts">
          <div>
            <dt>{{ t("wiring.app") }}</dt>
            <dd>{{ detailWiring.app_id }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.state") }}</dt>
            <dd>{{ stateLabel(detailWiring.state) }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.iface") }}</dt>
            <dd class="mono">
              {{ detailWiring.iface_name ?? t("wiring.none") }}
            </dd>
          </div>
          <div>
            <dt>{{ t("wiring.ifindex") }}</dt>
            <dd>
              {{
                detailWiring.last_ifindex ??
                detailWiring.health_json?.ifindex ??
                "-"
              }}
            </dd>
          </div>
          <div>
            <dt>{{ t("wiring.subnet") }}</dt>
            <dd class="mono">{{ detailWiring.subnet ?? "-" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.mixed") }}</dt>
            <dd>{{ detailWiring.mixed_port ?? "-" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.controller_port") }}</dt>
            <dd>{{ detailWiring.controller_port ?? "-" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.dns_port") }}</dt>
            <dd>{{ detailWiring.dns_port ?? "-" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.mtu") }}</dt>
            <dd>{{ detailWiring.mtu ?? "-" }}</dd>
          </div>
          <div>
            <dt>{{ t("wiring.checked_at") }}</dt>
            <dd>
              {{
                formatTime(
                  detailWiring.last_health_at ??
                    detailWiring.health_json?.checked_at,
                )
              }}
            </dd>
          </div>
        </dl>
        <div class="detail-ids">
          <div>
            <div class="detail-k">{{ t("wiring.wiring_id") }}</div>
            <div class="detail-v mono">{{ detailWiring.wiring_id }}</div>
          </div>
          <div>
            <div class="detail-k">{{ t("wiring.link_id") }}</div>
            <div class="detail-v mono">
              {{ detailWiring.link_id ?? t("wiring.none") }}
            </div>
          </div>
        </div>
        <div class="health-facts detail-health">
          <n-tag
            v-for="fact in healthFacts(detailWiring)"
            :key="fact.key"
            size="tiny"
            :bordered="false"
            :type="fact.ok ? 'success' : 'error'"
          >
            {{ fact.label }}
          </n-tag>
        </div>
        <div v-if="detailWiring.last_error" class="flow-error">
          {{ t("wiring.flow_error") }}: {{ detailWiring.last_error }}
        </div>
      </n-drawer-content>
    </n-drawer>
  </div>
</template>

<style scoped>
.pg-title__tag {
  margin-left: 8px;
  vertical-align: middle;
}

.pg-updated {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.egress-error-text {
  overflow-wrap: anywhere;
}

/* 状态色标：只做 6px 圆点，色调跟着状态走，替掉原先占满 .v 的 n-tag */
.eg-dot {
  width: 6px;
  height: 6px;
  border-radius: 999px;
  flex: none;
  background: var(--hig-text3);
}

.eg-dot[data-tone="success"] {
  background: var(--hig-ok);
}

.eg-dot[data-tone="warning"] {
  background: var(--hig-warn);
}

.eg-dot[data-tone="error"] {
  background: var(--hig-err);
}

.eg-dot[data-tone="info"] {
  background: var(--hig-accent);
}

.egress-empty {
  padding: 56px 0;
}

.egress-card {
  height: 100%;
}

.section-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
}

.section-title strong {
  font-size: 16px;
  font-weight: 600;
}

.section-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
  text-align: right;
}

.section-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  justify-content: flex-end;
}

/* 出口延迟：p50 实心、p50–p95 淡填、p95–max 斜纹；所有行共用一个横轴。 */
.lat-bars {
  display: flex;
  flex-direction: column;
  gap: 16px;
  margin-top: 4px;
}

.lat-row {
  display: flex;
  flex-direction: column;
  gap: 7px;
  min-width: 0;
}

.lat-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  font-size: 12px;
  color: var(--hig-text2);
  flex-wrap: wrap;
}

.lat-head b {
  color: var(--hig-text);
  font-size: 12.5px;
  font-weight: 600;
  white-space: nowrap;
}

.lat-head i {
  font-style: normal;
  font-size: 11px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.lat-sp {
  flex: 1;
  min-width: 8px;
}

.lat-muted {
  color: var(--hig-text3);
  font-style: normal;
}

.lat-track {
  position: relative;
  height: 10px;
  border-radius: 999px;
  background: var(--hig-subtle);
  overflow: hidden;
}

.lat-track i {
  position: absolute;
  top: 0;
  bottom: 0;
}

.lat-track i.a {
  left: 0;
  background: var(--hig-accent);
  opacity: 0.92;
}

.lat-track i.b {
  background: var(--hig-accent);
  opacity: 0.38;
}

.lat-track i.c {
  background: repeating-linear-gradient(
    90deg,
    var(--hig-accent) 0 3px,
    transparent 3px 7px
  );
  opacity: 0.55;
}

.lat-track-empty {
  opacity: 0.35;
}

.lat-legend {
  display: flex;
  gap: 16px;
  flex-wrap: wrap;
  font-size: 11px;
  color: var(--hig-text3);
}

.lat-legend span {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.lat-legend i {
  display: inline-block;
  width: 18px;
  height: 8px;
  border-radius: 2px;
}

.lat-legend .solid {
  background: var(--hig-accent);
  opacity: 0.92;
}

.lat-legend .band {
  background: var(--hig-accent);
  opacity: 0.38;
}

.lat-legend .tail {
  background: repeating-linear-gradient(
    90deg,
    var(--hig-accent) 0 3px,
    transparent 3px 7px
  );
  opacity: 0.55;
}

.lat-foot {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
  font-size: 11px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}

.lat-scale {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}

.lat-cap {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 2px;
  padding-top: 10px;
  border-top: 1px solid var(--hig-separator);
  font-size: 11px;
  color: var(--hig-text3);
}

.latency-card .section-title {
  flex-wrap: wrap;
}

.latency-card .section-title strong {
  white-space: nowrap;
}

@media (max-width: 640px) {
  .latency-card .section-title {
    flex-direction: column;
    align-items: flex-start;
  }

  .latency-card .section-hint {
    text-align: left;
  }
}

/* 行内次级动作：显式按钮，热区不低于 32px（DPP 可点击行口径）。 */
.detail-btn {
  min-height: 32px;
}

.wiring-head-right {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  justify-content: flex-end;
}

.event-list-scroll {
  padding-right: 4px;
  max-height: 60vh;
  overflow-y: auto;
}

.event-modal-meta {
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.5;
}

.event-modal-count {
  margin-top: 6px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.event-modal-pager {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 8px;
}

.event-modal-page {
  color: var(--n-text-color-3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.detail-note {
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.5;
}

.detail-facts {
  margin-top: 10px;
}

.detail-ids {
  margin-top: 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.detail-k {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.detail-v {
  margin-top: 2px;
  font-size: 12px;
  overflow-wrap: anywhere;
}

.detail-health {
  margin-top: 10px;
}

.section-empty {
  padding: 28px 0;
}

.scope-row + .scope-row,
.wiring-row + .wiring-row {
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--n-border-color);
}

/* 「未启用」的说明跟标注同宽左对齐，别继承 .section-hint 的右对齐（右对齐会把
   两行短句推到卡片右缘，读起来像脚注而不是对这一行的说明）。 */
.wiring-idle-note {
  text-align: left;
  margin-top: 6px;
}

.scope-head,
.wiring-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.scope-name,
.wiring-name {
  font-size: 14px;
  font-weight: 650;
}

.mono {
  margin-top: 2px;
  color: var(--n-text-color-3);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  overflow-wrap: anywhere;
}

.scope-gap {
  margin-top: 14px;
}

/* 圆角沿用全应用统一的 alert 形状（base.css：.n-alert 16px），不在这里单造一个值；
 * 页面顶部整页错误也用同一个 alert，同页不出现两种提醒形状。 */

.gap-body {
  /* 字号/行高不写死：沿用 HIG 主题的 fontSize 13 / lineHeight 1.35（合同 text.control.regular=13）。 */
  overflow-wrap: anywhere;
}

.gap-body + .gap-body {
  margin-top: 4px;
}

.gap-reason {
  color: var(--n-text-color-3);
}

.scope-path {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
  margin-top: 14px;
}

.path-cell {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--n-color-embedded);
  min-width: 0;
}

.path-k {
  color: var(--n-text-color-3);
  font-size: 11px;
}

.path-v {
  margin-top: 3px;
  font-size: 13px;
  font-weight: 550;
  overflow-wrap: anywhere;
}

.scope-facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 18px;
  margin: 14px 0 0;
}

.scope-facts > div {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  padding: 6px 0;
  border-bottom: 1px solid var(--n-border-color);
  font-size: 12px;
  min-width: 0;
}

.scope-facts dt {
  color: var(--n-text-color-3);
  flex: none;
}

.scope-facts dd {
  margin: 0;
  text-align: right;
  overflow-wrap: anywhere;
}

/* 成员地址一列里可能是一条 24 字符的 IPv6 前缀，挤在半列里会在地址中间折行，
 * 看着像把地址写坏了。这一行占满整行、值左对齐：前缀本来就不是右对齐的数值，
 * 左对齐也符合"成员列表"的读法。家族标宽 30px 只在这一行里起作用。 */
.scope-facts .fact-wide {
  grid-column: 1 / -1;
}

.scope-facts .fact-wide dd {
  flex: 1 1 auto;
  min-width: 0;
  text-align: left;
}

.flow-error {
  margin-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.wiring-facts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  margin-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.health-facts {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}

.event-list {
  display: flex;
  flex-direction: column;
}

.event-row {
  display: grid;
  grid-template-columns: 148px minmax(0, 1fr) 68px;
  gap: 14px;
  padding: 10px 0;
  border-top: 1px solid var(--n-border-color);
  align-items: start;
}

.event-row:first-child {
  border-top: none;
  padding-top: 0;
}

.event-time {
  color: var(--n-text-color-3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}

.event-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.event-reason {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.event-path {
  display: flex;
  align-items: center;
  margin-top: 5px;
  color: var(--n-text-color-3);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.event-sep {
  display: inline-block;
  flex: none;
  width: 14px;
  height: 1px;
  margin: 0 7px;
  background: var(--n-border-color);
}

.event-actor {
  color: var(--n-text-color-3);
  font-size: 12px;
  text-align: right;
}

.topo {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

/* 三节点一条泳道：来源 → 作用域判定 → 当前出口，连接线用 CSS 画，不用字符箭头。 */
.topo-lane {
  display: grid;
  grid-template-columns:
    minmax(0, 1fr) 34px minmax(0, 1.05fr) 34px
    minmax(0, 1.15fr);
  align-items: stretch;
}

.topo-node {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--n-border-color);
  border-radius: 10px;
  background: var(--n-color-embedded);
}

.topo-scope {
  border-style: dashed;
}

.topo-active {
  border-width: 2px;
}

.topo-k {
  color: var(--n-text-color-3);
  font-size: 11px;
}

.topo-v {
  font-size: 13px;
  font-weight: 600;
  line-height: 1.35;
  overflow-wrap: anywhere;
}

.topo-sub {
  color: var(--n-text-color-3);
  font-size: 11px;
  overflow-wrap: anywhere;
}

.topo-wrap {
  font-weight: 500;
  font-size: 12px;
}

/* 成员按家族分行：v4/v6 混在同一张 scope 表里，混着的时候才打家族标并固定标宽，
 * 让两行地址左边缘对齐；单一家族不渲染标，地址自然占满。
 * 字号、字形都跟宿主走（抽屉里是 .mono 的 11px，拓扑是 12px），不在这里另立一套。 */
.member-row {
  display: flex;
  align-items: baseline;
  gap: 6px;
}

.member-family {
  flex: 0 0 30px;
  color: var(--n-text-color-3);
  font-weight: 600;
  white-space: nowrap;
}

.member-text {
  flex: 1 1 auto;
  min-width: 0;
  /* 宿主 .mono 是 overflow-wrap:anywhere，会把 2408:…::d0/128 从冒号处劈成两截；
     地址优先在空格处换行，只有整条比容器还宽时才允许断在串内（窄屏保命）。 */
  overflow-wrap: break-word;
}

.topo-link {
  position: relative;
  align-self: center;
  height: 1px;
  background: var(--n-border-color);
}

.topo-link::after {
  content: "";
  position: absolute;
  top: -3px;
  right: -1px;
  width: 0;
  height: 0;
  border-top: 4px solid transparent;
  border-bottom: 4px solid transparent;
  border-left: 5px solid var(--n-border-color);
}

.topo-pool {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--n-border-color);
}

.topo-pool-k {
  color: var(--n-text-color-3);
  font-size: 11px;
}

.topo-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 8px;
}

.topo-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 9px;
  border: 1px solid var(--n-border-color);
  border-radius: 999px;
  font-size: 12px;
}

.topo-dot {
  flex: none;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.topo-dot-success {
  background: #18a058;
}

.topo-dot-warning {
  background: #f0a020;
}

.topo-dot-error {
  background: #d03050;
}

.topo-chip-iface,
.topo-chip-state {
  color: var(--n-text-color-3);
}

.topo-foot {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 16px;
  margin-top: 12px;
  color: var(--n-text-color-3);
  font-size: 11px;
}

@media (max-width: 760px) {
  .topo-lane {
    grid-template-columns: 1fr;
  }

  .topo-link {
    display: none;
  }
}

@media (max-width: 760px) {
  .scope-path,
  .scope-facts {
    grid-template-columns: 1fr;
  }

  .event-row {
    grid-template-columns: 1fr;
    gap: 4px;
  }

  .event-actor {
    text-align: left;
  }
}
</style>

<!-- n-modal 内容被 teleport 到 body，scoped 规则到不了卡片内部；class 落在
     wrapper（.n-modal）上，卡片是它的子节点，所以高度/滚动都从这里约束。 -->
<style>
.event-modal {
  display: flex;
  flex-direction: column;
}

.event-modal > .n-card-content {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding-bottom: 8px;
}
</style>
