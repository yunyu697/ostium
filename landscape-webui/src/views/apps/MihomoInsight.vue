<script setup lang="ts">
import type {
  CheckChainDnsResult,
  CheckDomainParams,
} from "@landscape-router/types/api/schemas";
import {
  AlertCircleOutline,
  CheckmarkCircleOutline,
  Refresh,
  Search,
  SpeedometerOutline,
} from "@vicons/ionicons5";
import { useMessage } from "naive-ui";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import type {
  AppInsight,
  AppKind,
  InsightConnection,
  InsightGroup,
  InsightNode,
} from "@/api/apps";
import { get_insight, run_speedtest } from "@/api/apps";
import { check_domain } from "@/api/dns_service";
import DnsQueryRecords from "@/components/dns/DnsQueryRecords.vue";
import { catDnsNote } from "@/data/catalog-i18n";

const props = defineProps<{ kind: AppKind }>();
const { t } = useI18n();
const router = useRouter();
const message = useMessage();

const data = ref<AppInsight>();
const loading = ref(true);
const refreshing = ref(false);
const testing = ref(false);
const now = ref(Date.now());
let poll: ReturnType<typeof setInterval> | undefined;
let tick: ReturnType<typeof setInterval> | undefined;

const nodes = computed(() => {
  const list = [...(data.value?.nodes ?? [])];
  // 没测到延迟的排后面，其余按延迟升序：用户扫一眼就是想要「哪个快」。
  list.sort((a, b) => {
    const x = a.delay ?? Number.MAX_SAFE_INTEGER;
    const y = b.delay ?? Number.MAX_SAFE_INTEGER;
    return x - y;
  });
  return list;
});
const groups = computed(() => data.value?.groups ?? []);
/// 「当前走」那行已经写了选中的组，同名组再列一遍是重复；只补其它组。
const other_groups = computed(() =>
  groups.value.filter((g) => g.name !== data.value?.selected_group),
);
const connections = computed(() => data.value?.connections ?? []);

/// 组里选中的可能还是下一层组（sing-box 的 LAND-PROXY → LAND-AUTO）。
/// 后端已给 `now_leaf`，这里只做兼容回落，别再自己猜一层。
function group_now(g: InsightGroup): string {
  return g.now_leaf || g.now || "—";
}
function group_title(g: InsightGroup): string {
  const leaf = group_now(g);
  const chain = g.now && g.now !== leaf ? `${g.now} → ${leaf}` : leaf;
  return `${chain} · ${t("apps.mihomo_insight.group_count", { n: g.nodes })}`;
}

/// 连接一多（造一次压测就十几条）靠肉眼找很累：给一个域名过滤 + 排序。
/// 后端已按 up+down 降序给过一次，这里重排是为了「切了就立刻有变化」，
/// 也让「时长」这种后端没排过的口径能和流量并列选。
const conn_q = ref("");
const conn_sort = ref<"bytes" | "since" | "host">("bytes");
const sort_options = computed(() => [
  { label: t("apps.mihomo_insight.sort_bytes"), value: "bytes" },
  { label: t("apps.mihomo_insight.sort_since"), value: "since" },
  { label: t("apps.mihomo_insight.sort_host"), value: "host" },
]);
const visible_connections = computed(() => {
  const q = conn_q.value.trim().toLowerCase();
  const list = q
    ? connections.value.filter(
        (c) =>
          (c.host ?? "").toLowerCase().includes(q) ||
          (c.dest ?? "").toLowerCase().includes(q),
      )
    : [...connections.value];
  if (conn_sort.value === "since") {
    // 刚建立的排前面：排障时最先想知道的是「这条是不是刚开的」。
    list.sort((a, b) => Date.parse(b.start) - Date.parse(a.start));
  } else if (conn_sort.value === "host") {
    list.sort((a, b) => (a.host ?? "").localeCompare(b.host ?? ""));
  } else {
    list.sort((a, b) => b.upload + b.download - (a.upload + a.download));
  }
  return list;
});
/// 分母只算真正的出口节点（后端已把策略组和 DIRECT 滤掉）。
const okCount = computed(
  () => nodes.value.filter((n) => n.delay != null).length,
);
/// 没有出口节点时，控制器仍可读，但测速没有任何意义；别让按钮点下去只弹一句失败。
const can_speedtest = computed(
  () => nodes.value.length > 0 && data.value?.proxy_ready !== false,
);

/// 上次检查超过这个秒数就当“没测过”：url-test 是 300 秒一轮，两轮没结果就是没在测。
const FRESH_SECS = 600;

/// 三态，别把「没测过」和「测了不通」混成一个词。
function delay_state(node: InsightNode): "ok" | "down" | "none" {
  if (node.delay != null) return "ok";
  const at = node.tested_at;
  if (
    node.last_failed &&
    at != null &&
    Math.floor(now.value / 1000) - at <= FRESH_SECS
  )
    return "down";
  return "none";
}

function fmt_bytes(bytes: number): string {
  if (!bytes) return "0";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

function fmt_since(start: string): string {
  const at = Date.parse(start);
  if (!at) return "—";
  const s = Math.max(0, Math.floor((now.value - at) / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400)
    return `${Math.floor(s / 3600)}h${Math.floor((s % 3600) / 60)}m`;
  return `${Math.floor(s / 86400)}d`;
}

/// 后端给的是 epoch **秒**（insight.rs 的 `now_secs()`）。当毫秒用会画成 1970 年，
/// 界面上「更新于 02:59:57」就是这么来的——一个看着正常、其实完全错的时间。
/// 顺手兼容秒/毫秒两种量级：1e11 秒是公元 5138 年，现实数据不可能超过。
function fmt_time(ts?: number): string {
  if (!ts) return "—";
  const ms = ts < 1e11 ? ts * 1000 : ts;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "—";
  const p = (x: number) => String(x).padStart(2, "0");
  const clock = `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
  // 只留时分秒的话，页面挂一夜再看就不知道是今天还是昨天的数据。
  const today = new Date();
  const sameDay =
    d.getFullYear() === today.getFullYear() &&
    d.getMonth() === today.getMonth() &&
    d.getDate() === today.getDate();
  return sameDay ? clock : `${p(d.getMonth() + 1)}-${p(d.getDate())} ${clock}`;
}

/// 流量是 0 时别写「↑0 ↓0」——那是"没有流量"，不是"流量是零字节"，画成破折号更省眼。
function fmt_flow(up: number, down: number): string {
  if (!up && !down) return "—";
  return `↑${fmt_bytes(up)} ↓${fmt_bytes(down)}`;
}

/// 后端把规则名和参数拼成「Match,geosite:cn」；没有参数的规则（Match、DIRECT 之外的内建）
/// 老版本会拼出「Match,」。这里兜一下尾部逗号，别让界面出现半截标点。
function fmt_rule(rule: string): string {
  const s = (rule ?? "").trim().replace(/,$/, "");
  // sing-box 的兜底命中在连接表里叫 `final`（mihomo 叫 Match），直接显示英文
  // 会和中文界面混排；两者语义相同，统一成本地化文案。
  if (s === "final") return t("apps.mihomo_insight.rule_final");
  return s || "—";
}

/// 「IPCIDR,104.16.0.0/16」在 390 宽里一行放不下，直接 anywhere 折行会断成
/// 「IPCIDR,104.16.0.」+「0/16」——看着像两个值。按逗号拆开，窄屏分两行显示。
function rule_parts(rule: string): { name: string; payload: string } {
  const s = fmt_rule(rule);
  const i = s.indexOf(",");
  if (i < 0) return { name: s, payload: "" };
  return { name: s.slice(0, i), payload: s.slice(i + 1) };
}

function delay_class(node: InsightNode): string {
  const st = delay_state(node);
  if (st === "down") return "chip chip--off";
  if (st === "none") return "chip chip--none";
  const delay = node.delay ?? 0;
  if (delay < 200) return "chip chip--good";
  if (delay < 500) return "chip chip--mid";
  return "chip chip--bad";
}

function delay_text(node: InsightNode): string {
  const st = delay_state(node);
  if (st === "down") return t("apps.mihomo_insight.unreachable");
  if (st === "none") return t("apps.mihomo_insight.untested");
  return `${node.delay} ms`;
}

async function load(silent = false) {
  if (!silent) loading.value = true;
  refreshing.value = true;
  try {
    data.value = await get_insight(props.kind);
    now.value = Date.now();
  } catch (err: any) {
    if (!silent) message.error(err?.message ?? String(err));
  } finally {
    loading.value = false;
    refreshing.value = false;
  }
}

async function speedtest() {
  if (!can_speedtest.value) return;
  testing.value = true;
  try {
    const res = await run_speedtest(props.kind);
    if (!res.ok) {
      message.warning(res.reason || t("apps.mihomo_insight.speedtest_failed"));
    } else {
      message.success(t("apps.mihomo_insight.speedtest_done"));
    }
    await load(true);
  } catch (err: any) {
    message.error(err?.message ?? String(err));
  } finally {
    testing.value = false;
  }
}

// ------------------------------------------------------------------ DNS 自检

const probe = ref("");
const probing = ref(false);
const probe_result = ref<CheckChainDnsResult>();
const probe_failed = ref("");
const probe_hit = computed(() => {
  const r = probe_result.value;
  if (!r) return "";
  if (r.rule_id)
    return t("apps.mihomo_insight.dns_hit_rule", { id: r.rule_id });
  return t("apps.mihomo_insight.dns_hit_none");
});

async function run_probe() {
  const domain = probe.value.trim();
  if (!domain) return;
  probing.value = true;
  probe_failed.value = "";
  probe_result.value = undefined;
  try {
    const req: CheckDomainParams = { flow_id: 0, domain, record_type: "A" };
    probe_result.value = await check_domain(req);
  } catch (err: any) {
    probe_failed.value = err?.message ?? String(err);
  } finally {
    probing.value = false;
  }
}

function go_apps() {
  router.push({ name: "routes.apps" });
}

onMounted(() => {
  load();
  // 连接列表和流量是会动的，15s 静默重取一次；切走就停。
  poll = setInterval(() => {
    if (document.visibilityState === "visible") load(true);
  }, 15000);
  tick = setInterval(() => {
    now.value = Date.now();
  }, 1000);
});

onBeforeUnmount(() => {
  if (poll) clearInterval(poll);
  if (tick) clearInterval(tick);
});
</script>

<template>
  <div class="insight">
    <n-spin v-if="loading" :description="t('common.loading')" />
    <n-empty
      v-else-if="data && !data.active"
      :description="data.reason || t('apps.mihomo_insight.inactive')"
    >
      <template #extra>
        <n-button secondary @click="go_apps">{{
          t("apps.mihomo_insight.open_apps")
        }}</n-button>
      </template>
    </n-empty>

    <template v-else-if="data">
      <div class="bar">
        <!-- 运行状态与版本已由页头统一展示，这里只留本页自己的元信息，避免同屏两处互否 -->
        <span v-if="data.mode" class="bar__meta">{{ data.mode }}</span>
        <span class="bar__spacer" />
        <span class="bar__meta">{{
          t("apps.mihomo_insight.updated", {
            time: fmt_time(data.generated_at),
          })
        }}</span>
        <n-button
          quaternary
          size="small"
          :loading="refreshing"
          :aria-label="t('common.refresh')"
          @click="load()"
        >
          <template #icon><n-icon :component="Refresh" /></template>
        </n-button>
      </div>

      <!-- 1. 可用节点 -->
      <section class="card">
        <header class="card__head">
          <h2 class="card__title">{{ t("apps.mihomo_insight.nodes") }}</h2>
          <span class="card__sub">{{
            t("apps.mihomo_insight.nodes_sub", {
              ok: okCount,
              total: nodes.length,
            })
          }}</span>
          <n-button
            size="small"
            secondary
            :loading="testing"
            :disabled="!can_speedtest"
            @click="speedtest"
          >
            <template #icon
              ><n-icon :component="SpeedometerOutline"
            /></template>
            {{ t("apps.mihomo_insight.speedtest") }}
          </n-button>
        </header>
        <div v-if="nodes.length" class="table nodes">
          <div class="tr th" role="row">
            <span>{{ t("apps.mihomo_insight.col_node") }}</span>
            <span>{{ t("apps.mihomo_insight.col_type") }}</span>
            <span>{{ t("apps.mihomo_insight.col_delay") }}</span>
            <span>{{ t("apps.mihomo_insight.col_traffic") }}</span>
            <span class="num">{{ t("apps.mihomo_insight.col_conns") }}</span>
          </div>
          <div v-for="node in nodes" :key="node.name" class="tr" role="row">
            <span class="cell-main" :title="`${node.name} · ${node.type}`">
              <span class="cell-name">{{ node.name }}</span>
              <em v-if="node.name === data.selected" class="tag">{{
                t("apps.mihomo_insight.egress_tag")
              }}</em>
            </span>
            <span class="muted">{{ node.type }}</span>
            <span
              ><i :class="delay_class(node)">{{ delay_text(node) }}</i></span
            >
            <span class="muted num-flow">
              {{ fmt_flow(node.upload, node.download) }}
            </span>
            <span class="num muted">{{ node.connections }}</span>
          </div>
        </div>
        <p v-else class="empty-line">
          {{ t("apps.mihomo_insight.nodes_empty") }}
        </p>
      </section>

      <!-- 3. DNS -->
      <section class="card">
        <header class="card__head">
          <h2 class="card__title">{{ t("apps.mihomo_insight.dns") }}</h2>
        </header>
        <div class="dns__state">
          <!-- 内核 DNS 开着是"要注意"，不是"坏了"：用 ⚠ 不用 ✕，
               否则用户第一眼以为内核挂了，其实流量正常在跑。 -->
          <n-icon
            :component="
              data.dns?.mihomo_enabled
                ? AlertCircleOutline
                : CheckmarkCircleOutline
            "
            :class="[
              'dns__icon',
              data.dns?.mihomo_enabled ? 'is-warn' : 'is-ok',
            ]"
            :size="18"
          />
          <div>
            <p class="dns__head">
              {{
                data.dns?.mihomo_enabled
                  ? t("apps.mihomo_insight.dns_on")
                  : t("apps.mihomo_insight.dns_off")
              }}
            </p>
            <p class="muted dns__note">
              {{ catDnsNote(data.dns?.note ?? "") }}
            </p>
          </div>
        </div>
        <div class="probe">
          <n-input
            v-model:value="probe"
            size="small"
            :placeholder="t('apps.mihomo_insight.probe_placeholder')"
            :disabled="probing"
            @keyup.enter="run_probe"
          />
          <n-button
            size="small"
            secondary
            :loading="probing"
            :disabled="!probe.trim()"
            @click="run_probe"
          >
            <template #icon><n-icon :component="Search" /></template>
            {{ t("apps.mihomo_insight.probe") }}
          </n-button>
        </div>
        <p v-if="probe_failed" class="warn-line">{{ probe_failed }}</p>
        <div v-else-if="probe_result" class="probe-out">
          <div class="probe-out__row">
            <span class="muted">{{ t("apps.mihomo_insight.probe_rule") }}</span>
            <span>{{ probe_hit }}</span>
          </div>
          <div class="probe-out__row">
            <span class="muted">{{
              t("apps.mihomo_insight.probe_filter")
            }}</span>
            <span>{{
              probe_result.query_filtered
                ? t("apps.mihomo_insight.probe_filtered")
                : t("apps.mihomo_insight.probe_passed")
            }}</span>
          </div>
          <div
            v-if="probe_result.dynamic_redirect_source"
            class="probe-out__row"
          >
            <span class="muted">{{
              t("apps.mihomo_insight.probe_redirect")
            }}</span>
            <span>{{ probe_result.dynamic_redirect_source }}</span>
          </div>
          <div v-if="probe_result.records?.length" class="probe-out__block">
            <span class="muted">{{
              t("apps.mihomo_insight.probe_records")
            }}</span>
            <DnsQueryRecords :records="probe_result.records" />
          </div>
          <div
            v-if="probe_result.cache_records?.length"
            class="probe-out__block"
          >
            <span class="muted">{{
              t("apps.mihomo_insight.probe_cache")
            }}</span>
            <DnsQueryRecords :records="probe_result.cache_records" />
          </div>
        </div>
      </section>

      <!-- 4. 连接列表（出口节点并进这张卡：单独一张卡只有一行组，占一整张卡的面积） -->
      <section class="card">
        <header class="card__head card__head--conns">
          <h2 class="card__title">
            {{ t("apps.mihomo_insight.connections") }}
          </h2>
          <span v-if="connections.length" class="card__sub">
            {{
              conn_q.trim()
                ? t("apps.mihomo_insight.conns_match", {
                    n: visible_connections.length,
                    total: connections.length,
                  })
                : t("apps.mihomo_insight.connections_sub", {
                    n: connections.length,
                  })
            }}
          </span>
          <span v-else class="bar__spacer" />
          <div v-if="connections.length > 1" class="conn-tools">
            <n-input
              v-model:value="conn_q"
              class="conn-tools__q"
              size="small"
              clearable
              :placeholder="t('apps.mihomo_insight.filter_placeholder')"
            >
              <template #prefix><n-icon :component="Search" /></template>
            </n-input>
            <n-select
              v-model:value="conn_sort"
              class="conn-tools__sort"
              size="small"
              :options="sort_options"
            />
          </div>
        </header>
        <div class="egress">
          <span class="egress__label">{{
            t("apps.mihomo_insight.egress_now")
          }}</span>
          <strong class="egress__name" :title="data.selected">{{
            data.selected || t("apps.mihomo_insight.egress_none")
          }}</strong>
          <span v-if="data.selected_group" class="egress__tag">{{
            data.selected_group
          }}</span>
          <span
            v-for="group in other_groups"
            :key="group.name"
            class="egress__tag"
            :title="group_title(group)"
          >
            {{ group.name }} · {{ group_now(group) }}
          </span>
        </div>
        <div v-if="visible_connections.length" class="table conns">
          <div class="tr th" role="row">
            <span>{{ t("apps.mihomo_insight.col_host") }}</span>
            <span>{{ t("apps.mihomo_insight.col_rule") }}</span>
            <span>{{ t("apps.mihomo_insight.col_via") }}</span>
            <span>{{ t("apps.mihomo_insight.col_flow") }}</span>
            <span class="num">{{ t("apps.mihomo_insight.col_since") }}</span>
          </div>
          <div
            v-for="(conn, i) in visible_connections"
            :key="`${conn.host}-${i}`"
            class="tr"
            role="row"
          >
            <span class="cell-main cell-host">
              <span class="cell-host__name" :title="conn.host">{{
                conn.host || "—"
              }}</span>
              <span class="muted mono cell-host__dest">{{ conn.dest }}</span>
            </span>
            <span class="muted cell-rule" :title="fmt_rule(conn.rule)">
              <span class="rule__name">{{
                rule_parts(conn.rule).name
              }}</span><span
                v-if="rule_parts(conn.rule).payload"
                class="rule__sep"
                >,</span
              ><span
                v-if="rule_parts(conn.rule).payload"
                class="rule__payload"
                >{{ rule_parts(conn.rule).payload }}</span
              >
            </span>
            <span class="cell-via" :title="conn.node">{{
              conn.node || conn.target || "—"
            }}</span>
            <span class="muted num-flow">{{
              fmt_flow(conn.upload, conn.download)
            }}</span>
            <span class="num muted">{{ fmt_since(conn.start) }}</span>
          </div>
        </div>
        <p v-else-if="connections.length" class="empty-line">
          {{ t("apps.mihomo_insight.conns_no_match") }}
        </p>
        <p v-else class="empty-line">
          {{ t("apps.mihomo_insight.connections_empty") }}
        </p>
      </section>

      <p v-if="data.errors?.length" class="warn-line">
        {{ data.errors.join(" · ") }}
      </p>
    </template>
  </div>
</template>

<style scoped>
.insight {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}

.bar {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  padding: 0 2px;
  font-size: 13px;
}
.bar__state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-weight: 600;
}
.dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--m3-success);
}
.bar__meta {
  color: var(--m3-on-surface-variant);
  font-variant-numeric: tabular-nums;
}
.bar__spacer {
  flex: 1;
}
.mono {
  font-family: var(--font-mono);
}

.card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  padding: 16px;
  border-radius: 16px;
  background: var(--m3-card-bg);
  border: 1px solid var(--m3-outline-divider);
}
.card__head {
  display: flex;
  align-items: center;
  gap: 10px;
}
.card__title {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
  color: var(--m3-on-surface);
}
.card__sub {
  flex: 1;
  color: var(--m3-on-surface-variant);
  font-size: 12.5px;
  font-variant-numeric: tabular-nums;
}

/* 过滤 + 排序：放在连接卡标题行右侧，不另起一行工具条 */
.conn-tools {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-inline-start: auto;
}
.conn-tools__q {
  width: 190px;
}
.conn-tools__sort {
  width: 104px;
}

.table {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.nodes {
  --cols: minmax(0, 1fr) 76px 82px 148px 56px;
}
.conns {
  --cols: minmax(0, 1.6fr) minmax(0, 1fr) minmax(0, 0.9fr) 124px 56px;
}
.tr {
  display: grid;
  grid-template-columns: var(--cols);
  align-items: center;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 10px;
  font-size: 13px;
  min-width: 0;
}
.th {
  padding: 0 10px 8px;
  border-radius: 0;
  color: var(--m3-on-surface-variant);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--m3-outline-divider);
}
.tr:not(.th):hover {
  background: color-mix(in srgb, var(--m3-surface-high) 70%, transparent);
}
.cell-main {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  overflow: hidden;
}
.cell-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cell-rule,
.cell-via {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cell-host {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.cell-host__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cell-host__dest {
  font-size: 11.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.muted {
  color: var(--m3-on-surface-variant);
}
.num {
  text-align: end;
  font-variant-numeric: tabular-nums;
}
.num-flow {
  font-variant-numeric: tabular-nums;
  font-size: 12px;
  white-space: nowrap;
}

.tag {
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--m3-primary-container);
  color: var(--m3-on-primary-container);
  font-size: 10.5px;
  font-style: normal;
  white-space: nowrap;
  flex: none;
}

.chip {
  display: inline-flex;
  align-items: center;
  height: 16px;
  padding: 0 6px;
  border-radius: 999px;
  font-size: 10px;
  line-height: 13px;
  font-style: normal;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.chip--good {
  background: color-mix(in srgb, var(--hig-ok) 14%, transparent);
  color: color-mix(in srgb, var(--hig-ok) 84%, #000);
}
.chip--mid {
  background: color-mix(in srgb, var(--m3-primary) 14%, transparent);
  color: var(--m3-primary);
}
.chip--bad {
  background: color-mix(in srgb, var(--m3-error) 14%, transparent);
  color: var(--m3-error);
}
.chip--none,
.chip--off {
  background: var(--m3-surface-high);
  color: var(--m3-on-surface-variant);
}

/* ------------------------------------------------------------ 出口（并入连接卡） */
.egress {
  display: flex;
  align-items: baseline;
  gap: 8px;
  flex-wrap: wrap;
  padding: 8px 10px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--m3-surface-container) 60%, transparent);
  min-width: 0;
}
.egress__label {
  color: var(--m3-on-surface-variant);
  font-size: 12.5px;
}
.egress__name {
  font-size: 13.5px;
  font-weight: 600;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.egress__tag {
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--m3-surface-high);
  color: var(--m3-on-surface-variant);
  font-size: 11.5px;
  white-space: nowrap;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* ------------------------------------------------------------ DNS */
.dns__state {
  display: flex;
  gap: 10px;
  align-items: flex-start;
}
.dns__icon {
  margin-top: 1px;
}
.dns__icon.is-ok {
  color: var(--m3-success);
}
.dns__icon.is-warn {
  color: var(--m3-error);
}
.dns__head {
  margin: 0;
  font-size: 13.5px;
  font-weight: 500;
}
.dns__note {
  margin: 2px 0 0;
  font-size: 12.5px;
  line-height: 1.5;
}
.probe {
  display: flex;
  gap: 8px;
  align-items: center;
}
.probe-out {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px;
  border-radius: 12px;
  background: color-mix(in srgb, var(--m3-surface-container) 70%, transparent);
  font-size: 13px;
}
.probe-out__row {
  display: grid;
  grid-template-columns: 92px minmax(0, 1fr);
  gap: 10px;
}
.probe-out__block {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.probe-out__block > .muted {
  font-size: 12px;
}

.empty-line {
  margin: 0;
  padding: 6px 2px;
  color: var(--m3-on-surface-variant);
  font-size: 13px;
}
.warn-line {
  margin: 0;
  color: var(--m3-error);
  font-size: 12.5px;
}

@media (max-width: 760px) {
  /* 连接卡的标题行让工具换到第二行占满宽度：390 下标题+共N条+输入框+下拉塞不进一行 */
  .card__head--conns {
    flex-wrap: wrap;
  }
  .conn-tools {
    width: 100%;
    margin-inline-start: 0;
  }
  .conn-tools__q {
    flex: 1;
    width: auto;
    min-width: 0;
  }
  .conn-tools__sort {
    width: 96px;
    flex: none;
  }
  /* 390 下 1fr 只有 134px，节点名 "trojan-tcp-reality-vl4g0pp5" 需 165px 被 ellipsis 裁 21px；
     延迟列 78→60（"123 ms" 实测 52）、连接列 56→44（多为 1–2 位）、gap 10→8，1fr 回到 188。
     见 LS-34。 */
  .nodes {
    --cols: minmax(0, 1fr) 60px 44px;
  }
  .nodes .tr {
    gap: 8px;
  }
  /* 选中的出口标记不再和长节点名抢同一行：390 下 cell-main 只有 188px，
     "出口"胶囊会被裁成半个字。名称仍单行省略，标记落到第二行。 */
  .nodes .cell-main {
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .nodes .th > :nth-child(2),
  .nodes .tr > :nth-child(2),
  .nodes .th > :nth-child(4),
  .nodes .tr > :nth-child(4) {
    display: none;
  }
  /* 连接列表：390 下只剩域名和"经过多久"，规则/流量/经哪个节点全丢了——
     排障时最需要的恰好是后三个。不再砍列，改成三段式卡片：
     第一段 域名 + 存活时长，第二段 目标地址 + 流量，第三段 规则 → 节点。 */
  .conns .th {
    display: none;
  }
  .conns .tr:not(.th) {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
    grid-template-areas:
      "host host since"
      "host host flow"
      "rule via  via";
    row-gap: 2px;
    align-items: start;
    padding: 10px;
  }
  .conns .tr:not(.th) > :nth-child(1) {
    grid-area: host;
  }
  /* 规则名带参数会长到「IPCIDR,104.16.0.0/16」，手机上再截就只剩「IPCIDR,10…」——
     排障时要看的恰好是后半截。按逗号拆成两行：IPCIDR / 104.16.0.0/16，别在数字中间断。 */
  .conns .tr:not(.th) > :nth-child(2) {
    grid-area: rule;
    font-size: 11.5px;
    white-space: normal;
    text-overflow: clip;
  }
  .conns .tr:not(.th) .rule__sep {
    display: none;
  }
  .conns .tr:not(.th) .rule__payload {
    display: block;
  }
  .conns .tr:not(.th) > :nth-child(3) {
    grid-area: via;
    font-size: 11.5px;
  }
  .conns .tr:not(.th) > :nth-child(3)::before {
    content: "→ ";
    color: var(--m3-on-surface-variant);
  }
  .conns .tr:not(.th) > :nth-child(4) {
    grid-area: flow;
    text-align: end;
  }
  .conns .tr:not(.th) > :nth-child(5) {
    grid-area: since;
    text-align: end;
    font-size: 11.5px;
    white-space: nowrap;
  }
}

/* ≤480：三列下 1fr 只有 168px，最长节点名 "trojan-tcp-reality-vl4g0pp5" 需 191px，
   仍被裁 23px。再收一列——连接数（第 5 格，多为 1–2 位）在手机上信息量最低，
   让位给节点名后 1fr = 220px。见 LS-34。 */
@media (max-width: 480px) {
  .nodes {
    --cols: minmax(0, 1fr) 60px;
  }
  .nodes .th > :nth-child(5),
  .nodes .tr > :nth-child(5) {
    display: none;
  }
}
</style>
