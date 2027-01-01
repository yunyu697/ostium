<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { getFlowRuleByFlowId } from "@landscape-router/types/api/flow-rules/flow-rules";
import type { ApiFlowConfig as FlowConfig } from "@landscape-router/types/api/schemas";
import type { DNSRedirectRule } from "@landscape-router/types/api/schemas";
import type { WanIpRuleConfig } from "@landscape-router/types/api/schemas";

import AppIcon from "@/components/icons/AppIcon.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import FlowEditModal from "@/components/flow/FlowEditModal.vue";
import DnsRuleDrawer from "@/components/dns/DnsRuleDrawer.vue";
import WanIpRuleDrawer from "@/components/flow/wan/WanIpRuleDrawer.vue";
import { get_dns_redirects } from "@/api/dns_rule/redirect";
import { get_flow_dst_ip_rules } from "@/api/dst_ip_rule";
import { get_all_wan_links } from "@/api/services/wan_link";
import { link_label, type WanLink } from "@/lib/wan/wan_link";
import { get_app_wirings, type AppWiring } from "@/api/wiring";
import { list_apps } from "@/api/apps";
import { get_flow_hits, type FlowHits } from "@/api/flow_hits";
import { flow_app_owners } from "@/lib/flow/owner";
import { useFrontEndStore } from "@/stores/front_end_config";

const { t } = useI18n({ useScope: "global" });
const route = useRoute();
const router = useRouter();
const message = useMessage();
const frontEndStore = useFrontEndStore();

const flowId = computed(() => Number(route.params.flow_id));

const loading = ref(false);
const flow = ref<FlowConfig | null>(null);
const dnsRules = ref<DNSRedirectRule[]>([]);
const ipRules = ref<WanIpRuleConfig[]>([]);
const wanLinks = ref<WanLink[]>([]);
const appWirings = ref<AppWiring[]>([]);
const appNames = ref<Record<string, string>>({});
const hits = ref<FlowHits | null>(null);
const showEdit = ref(false);
const showDns = ref(false);
const showIp = ref(false);

const owners = computed(() =>
  flow.value ? flow_app_owners(flow.value, appWirings.value) : [],
);
const isDefault = computed(() => flowId.value === 0);
const readOnly = computed(() => owners.value.length > 0 || isDefault.value);

function clock(ts: number) {
  if (!ts) return "—";
  const ms = ts < 1e12 ? ts * 1000 : ts;
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function flowName(item: FlowConfig) {
  const raw = item.name?.trim() || item.remark?.trim() || t("common.unnamed");
  return frontEndStore.MASK_INFO(raw);
}

function openRuleChain() {
  if (!flow.value) return;
  router.push({
    name: "routes.rule-chain",
    query: { flow_id: String(flow.value.flow_id) },
  });
}

function targetLabel(target: FlowConfig["flow_targets"][number]["target"]) {
  if (target.t === "netns") return target.container_name;
  const wiring = appWirings.value.find((w) => w.link_id === target.link_id);
  return (
    link_label(wanLinks.value, target.link_id) ||
    wiring?.iface_name ||
    t("common.deleted_link")
  );
}

function targetText(target: FlowConfig["flow_targets"][number]) {
  const label = frontEndStore.MASK_INFO(targetLabel(target.target));
  return (target.weight ?? 1) === 1 ? label : `${label} ×${target.weight}`;
}

function targetSummary(item: FlowConfig) {
  if (!item.flow_targets.length) return "—";
  return item.flow_targets.map((target) => targetText(target)).join(" / ");
}

function fallbackTarget(item: FlowConfig) {
  const summary = targetSummary(item);
  if (summary !== "—") return summary;
  return isDefault.value ? t("flow.detail.default_no_target") : summary;
}

function geoKind(attributeKey: string | null) {
  return (attributeKey || "geo").replace(/_/g, " ").toUpperCase();
}

function domainKind(matchType: string) {
  switch (matchType) {
    case "regex":
      return "REGEX";
    case "full":
      return "FULL";
    default:
      return "DOMAIN";
  }
}

function markAction(rule: WanIpRuleConfig) {
  const action = rule.mark?.action;
  if (!action) return "—";
  switch (action.t) {
    case "direct":
      return t("flow.trace.action_direct");
    case "drop":
      return t("flow.trace.action_drop");
    case "redirect":
      return t("flow.trace.action_redirect", { flow_id: rule.mark.flow_id });
    default:
      return t("flow.trace.action_keep_going");
  }
}

function dnsAction(rule: DNSRedirectRule) {
  if (rule.answer_mode === "all_local_ips") {
    return t("flow.detail.dns_all_local");
  }
  const ips = rule.result_info?.filter(Boolean) ?? [];
  return ips.length
    ? t("flow.detail.dns_static", { ips: ips.join(", ") })
    : t("flow.detail.dns_static_empty");
}

type RuleRow = {
  key: string;
  kind: string;
  match: string;
  action: string;
  editable: boolean;
  source: "entry" | "dns" | "ip" | "fallback";
  entryIndex?: number;
};

const ruleRows = computed<RuleRow[]>(() => {
  const item = flow.value;
  if (!item) return [];
  const rows: RuleRow[] = [];

  item.flow_match_rules.forEach((rule, index) => {
    const mode = rule.mode;
    if (mode.t === "mac") {
      rows.push({
        key: `entry-${index}`,
        kind: "MAC",
        match: mode.mac_addr,
        action: t("flow.detail.entry_action"),
        editable: !readOnly.value,
        source: "entry",
        entryIndex: index,
      });
      return;
    }
    if (mode.t === "ip") {
      rows.push({
        key: `entry-${index}`,
        kind: "CIDR",
        match: `${mode.ip}/${mode.prefix_len}`,
        action: t("flow.detail.entry_action"),
        editable: !readOnly.value,
        source: "entry",
        entryIndex: index,
      });
      return;
    }
    rows.push({
      key: `entry-${index}`,
      kind: "DEVICE",
      match: mode.device_id,
      action: t("flow.detail.entry_action"),
      editable: !readOnly.value,
      source: "entry",
      entryIndex: index,
    });
  });

  const applicableDns = dnsRules.value.filter((rule) =>
    rule.apply_flows?.includes(item.flow_id),
  );
  applicableDns.forEach((rule, ruleIndex) => {
    rule.match_rules.forEach((source, sourceIndex) => {
      const kind =
        source.t === "geo_key"
          ? geoKind(source.attribute_key)
          : domainKind(source.match_type);
      const match =
        source.t === "geo_key" ? source.name || source.key : source.value;
      rows.push({
        key: `dns-${ruleIndex}-${sourceIndex}`,
        kind,
        match,
        action: dnsAction(rule),
        editable: !readOnly.value,
        source: "dns",
      });
    });
  });

  ipRules.value.forEach((rule, ruleIndex) => {
    rule.source.forEach((source, sourceIndex) => {
      const kind =
        source.t === "geo_key" ? geoKind(source.attribute_key) : "CIDR";
      const match =
        source.t === "geo_key"
          ? source.name || source.key
          : `${source.ip}/${source.prefix}`;
      rows.push({
        key: `ip-${ruleIndex}-${sourceIndex}`,
        kind,
        match,
        action: markAction(rule),
        editable: !readOnly.value,
        source: "ip",
      });
    });
  });

  rows.push({
    key: "fallback",
    kind: "MATCH",
    match: "—",
    action: t("flow.detail.fallback_action", {
      target: fallbackTarget(item),
    }),
    editable: false,
    source: "fallback",
  });

  return rows;
});

const ruleTotal = computed(() => ruleRows.value.length);

const hitsAvailable = computed(() => hits.value?.available === true);

const hitByIndex = computed(() => {
  const map = new Map<number, number>();
  for (const entry of hits.value?.entries ?? []) {
    if (entry.hits != null) map.set(entry.index, entry.hits);
  }
  return map;
});

function rowHits(row: RuleRow): string {
  if (row.entryIndex == null) return "—";
  const n = hitByIndex.value.get(row.entryIndex);
  return n == null ? "—" : String(n);
}

const hitBars = computed(() => {
  const mac = hits.value?.entries
    .filter((entry) => entry.kind === "MAC")
    .reduce((sum, entry) => sum + (entry.hits ?? 0), 0);
  const cidr = hits.value?.entries
    .filter((entry) => entry.kind === "CIDR")
    .reduce((sum, entry) => sum + (entry.hits ?? 0), 0);
  const other = hits.value?.other ?? 0;
  const bars = [
    { kind: "MAC", label: "MAC", hits: mac ?? 0 },
    { kind: "CIDR", label: "CIDR", hits: cidr ?? 0 },
    { kind: "OTHER", label: t("flow.detail.hits_kind_other"), hits: other },
  ];
  const max = Math.max(1, ...bars.map((bar) => bar.hits));
  return bars.map((bar) => ({
    ...bar,
    pct: bar.hits ? Math.max(4, (bar.hits / max) * 100) : 0,
  }));
});

const hitsEmptyTitle = computed(() =>
  hitsAvailable.value
    ? t("flow.detail.hits_empty_title")
    : t("flow.detail.hits_unavailable_title"),
);

// U3-F4 概念锚点：生效值取本 Flow 的规则条数与命中区间数，命中表读不到就明说，
// 不把「命中 0」当成零流量。
const anchor_effective = computed(() => {
  if (!flow.value) {
    return loading.value
      ? t("flow.detail.anchor_effective_loading")
      : t("flow.detail.anchor_effective_unknown");
  }
  if (!hitsAvailable.value) {
    return t("flow.detail.anchor_effective_no_hits", {
      rules: ruleTotal.value,
    });
  }
  return t("flow.detail.anchor_effective_loaded", {
    rules: ruleTotal.value,
    hits: hitByIndex.value.size,
  });
});

const anchor_steps = computed(() => [
  { label: t("flow.detail.anchor_step_list") },
  { label: t("flow.detail.anchor_step_rules"), active: true },
  { label: t("flow.detail.anchor_step_egress") },
]);

async function refresh() {
  loading.value = true;
  try {
    const [nextFlow, links, wirings, apps, dns, ips, nextHits] =
      await Promise.all([
        getFlowRuleByFlowId(flowId.value),
        get_all_wan_links().catch(() => [] as WanLink[]),
        get_app_wirings().catch(() => [] as AppWiring[]),
        list_apps().catch(() => []),
        get_dns_redirects().catch(() => [] as DNSRedirectRule[]),
        get_flow_dst_ip_rules(flowId.value).catch(
          () => [] as WanIpRuleConfig[],
        ),
        get_flow_hits(flowId.value).catch(() => null),
      ]);
    flow.value = nextFlow ?? null;
    wanLinks.value = links;
    appWirings.value = wirings;
    appNames.value = Object.fromEntries(
      (apps ?? []).map((app) => [app.kind, app.name]),
    );
    dnsRules.value = dns;
    ipRules.value = ips;
    hits.value = nextHits;
  } catch {
    message.error(t("flow.select.get_list_failed"));
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);

function openEdit() {
  if (readOnly.value) return;
  showEdit.value = true;
}
</script>

<template>
  <div class="pg-page flow-detail">
    <div class="pg-head">
      <div class="flow-detail__head-text">
        <div class="flow-titlebar">
          <n-button
            text
            size="small"
            class="flow-back"
            @click="router.push('/flow')"
          >
            <template #icon>
              <AppIcon role="chevron-left" :size="14" />
            </template>
            {{ t("flow.detail.back") }}
          </n-button>
          <h1 class="pg-title">
            <span class="flow-title">
              {{ flow ? flowName(flow) : t("flow.detail.not_found") }}
            </span>
            <span v-if="flow" class="flow-id">#{{ flow.flow_id }}</span>
            <n-tag v-if="isDefault" size="small" type="info" :bordered="false">
              {{ t("flow.detail.default_tag") }}
            </n-tag>
            <n-tag
              v-else-if="readOnly && owners.length"
              size="small"
              type="info"
              :bordered="false"
            >
              {{
                t("flow.page.owner_app", {
                  app: appNames[owners[0].app_id] || owners[0].app_id,
                })
              }}
            </n-tag>
          </h1>
        </div>
        <div class="pg-lede">
          {{
            isDefault ? t("flow.detail.default_lede") : t("flow.detail.lede")
          }}
        </div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button :disabled="!flow" @click="openRuleChain">
          {{ t("flow.detail.rule_chain") }}
        </n-button>
        <n-button
          v-if="!readOnly"
          type="primary"
          :disabled="!flow"
          @click="openEdit"
        >
          {{ t("flow.detail.edit_flow") }}
        </n-button>
      </div>
    </div>

    <n-spin v-if="loading" :description="t('common.loading')" />

    <ConceptAnchor
      :what="t('flow.detail.anchor_what')"
      :layer="t('flow.detail.anchor_layer')"
      :impact="t('flow.detail.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <AppIcon role="split" :size="16" />
          </span>
          <span class="k">{{ t("flow.detail.stat_rules") }}</span>
        </div>
        <div class="v">{{ ruleTotal }}</div>
        <div class="f">{{ t("flow.detail.stat_rules_foot") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <AppIcon role="metrics" :size="16" />
          </span>
          <span class="k">{{ t("flow.detail.stat_hits") }}</span>
        </div>
        <div class="v" :class="{ 'is-text': !hitsAvailable }">
          {{ hitsAvailable && hits?.total != null ? hits.total : "—" }}
        </div>
        <div class="f">{{ t("flow.detail.stat_hits_foot") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <AppIcon role="exit" :size="16" />
          </span>
          <span class="k">{{ t("flow.detail.stat_targets") }}</span>
        </div>
        <div class="v">{{ flow ? flow.flow_targets.length : "—" }}</div>
        <div class="f">
          {{ targetSummary(flow ?? ({ flow_targets: [] } as any)) }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <AppIcon role="clock" :size="16" />
          </span>
          <span class="k">{{ t("flow.detail.stat_updated") }}</span>
        </div>
        <div class="v is-text">
          {{ flow?.update_at ? clock(flow.update_at) : "—" }}
        </div>
        <div class="f">
          {{
            isDefault
              ? t("flow.detail.stat_updated_foot_default")
              : t("flow.detail.stat_updated_foot")
          }}
        </div>
      </div>
    </div>

    <div class="flow-detail__body">
      <n-card
        class="pg-card hit-map"
        size="small"
        :title="t('flow.detail.hits_title')"
      >
        <template #header-extra>
          <span class="hit-map__sub">{{ t("flow.detail.hits_sub") }}</span>
        </template>
        <div class="hit-map__body">
          <div class="hit-map__note">{{ t("flow.detail.hits_note") }}</div>
          <div v-if="hitsAvailable" class="hit-bars">
            <div v-for="bar in hitBars" :key="bar.kind" class="hit-bar">
              <div class="hit-bar__head">
                <span class="hit-bar__kind">{{ bar.label }}</span>
                <span class="hit-bar__count">{{ bar.hits }}</span>
              </div>
              <div class="hit-bar__track">
                <span
                  class="hit-bar__fill"
                  :style="{ width: `${bar.pct}%` }"
                ></span>
              </div>
            </div>
            <div v-if="(hits?.total ?? 0) === 0" class="hit-bars__empty">
              {{ t("flow.detail.hits_zero_desc") }}
            </div>
          </div>
          <div v-else class="hit-map__empty">
            <div class="hit-map__empty-title">{{ hitsEmptyTitle }}</div>
            <div class="hit-map__empty-desc">
              {{ t("flow.detail.hits_unavailable_desc") }}
            </div>
          </div>
        </div>
      </n-card>

      <n-card
        class="pg-card rule-list"
        size="small"
        :title="t('flow.detail.rules_title')"
      >
        <template #header-extra>
          <span class="rule-list__sub">
            {{
              isDefault
                ? t("flow.detail.rules_sub_default", { count: ruleTotal })
                : t("flow.detail.rules_sub", { count: ruleTotal })
            }}
          </span>
        </template>

        <table v-if="ruleRows.length" class="rule-table">
          <thead>
            <tr>
              <th class="rule-table__idx">#</th>
              <th class="rule-table__kind">
                {{ t("flow.detail.col_kind") }}
              </th>
              <th class="rule-table__match">
                {{ t("flow.detail.col_match") }}
              </th>
              <th class="rule-table__action">
                {{ t("flow.detail.col_action") }}
              </th>
              <th class="rule-table__hit">{{ t("flow.detail.col_hit") }}</th>
              <th class="rule-table__edit">
                {{ t("flow.detail.col_edit") }}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="row in ruleRows"
              :key="row.key"
              :class="`rule-row rule-row--${row.source}`"
            >
              <td class="rule-table__idx">#</td>
              <td :data-label="t('flow.detail.col_kind')">
                <span class="rule-kind">{{ row.kind }}</span>
              </td>
              <td
                class="rule-table__match"
                :data-label="t('flow.detail.col_match')"
              >
                <span class="rule-match">{{ row.match }}</span>
              </td>
              <td
                class="rule-table__action"
                :data-label="t('flow.detail.col_action')"
              >
                {{ row.action }}
              </td>
              <td
                class="rule-table__hit"
                :data-label="t('flow.detail.col_hit')"
              >
                {{ rowHits(row) }}
              </td>
              <td
                class="rule-table__edit"
                :data-label="t('flow.detail.col_edit')"
              >
                <button
                  v-if="row.editable"
                  type="button"
                  class="list-act is-muted"
                  @click="
                    row.source === 'dns'
                      ? (showDns = true)
                      : row.source === 'ip'
                        ? (showIp = true)
                        : openEdit()
                  "
                >
                  {{ t("flow.detail.edit") }}
                </button>
                <span v-else class="rule-readonly">
                  {{ t("flow.detail.readonly") }}
                </span>
              </td>
            </tr>
          </tbody>
        </table>

        <div v-else class="rule-empty">
          {{ t("flow.detail.no_rules") }}
        </div>
      </n-card>
    </div>

    <div class="flow-detail__note">
      {{
        isDefault
          ? t("flow.detail.coverage_note_default")
          : t("flow.detail.coverage_note")
      }}
    </div>

    <FlowEditModal
      v-model:show="showEdit"
      :rule_id="String(flowId)"
      @refresh="refresh"
    />
    <DnsRuleDrawer v-model:show="showDns" :flow_id="flowId" />
    <WanIpRuleDrawer v-model:show="showIp" :flow_id="flowId" />
  </div>
</template>

<style scoped>
.flow-detail {
  min-height: 100%;
}
.flow-titlebar {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  min-width: 0;
}
.flow-detail__head-text {
  min-width: 0;
}
.flow-detail .pg-title {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.flow-back {
  font-size: 12px;
  color: var(--hig-text3);
}
.flow-title {
  font-weight: 600;
}
.flow-id {
  font-size: 12px;
  color: var(--hig-text3);
  font-family: "Fira Code", monospace;
}
.flow-detail__body {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}
.hit-map__sub,
.rule-list__sub {
  font-size: 12px;
  color: var(--hig-text3);
}
.hit-map__body {
  padding: 0 16px 16px;
}
.hit-map__note {
  margin-bottom: 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
.hit-bars {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.hit-bar__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  margin-bottom: 5px;
}
.hit-bar__kind {
  font-family: "Fira Code", monospace;
  font-size: 11px;
  color: var(--hig-text2);
}
.hit-bar__count {
  font-family: "Fira Code", monospace;
  font-size: 12px;
  color: var(--hig-text);
}
.hit-bar__track {
  height: 6px;
  border-radius: 999px;
  background: var(--hig-subtle);
  overflow: hidden;
}
.hit-bar__fill {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--hig-accent);
}
.hit-bars__empty {
  font-size: 12px;
  line-height: 19px;
  color: var(--hig-text3);
}
.hit-map__empty {
  padding: 18px 16px;
  border-radius: 12px;
  background: var(--hig-subtle);
}
.hit-map__empty-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--hig-text);
}
.hit-map__empty-desc {
  margin-top: 6px;
  font-size: 12px;
  line-height: 19px;
  color: var(--hig-text3);
  max-width: 70ch;
}
.rule-list {
  min-width: 0;
}
.rule-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}
.rule-table th {
  height: 36px;
  text-align: left;
  font-size: 12px;
  font-weight: 500;
  color: var(--hig-text3);
  padding: 0 16px;
  border-bottom: 1px solid var(--hig-separator);
  white-space: nowrap;
}
.rule-table td {
  height: 40px;
  padding: 0 16px;
  color: var(--hig-text);
  line-height: 20px;
  border-bottom: 1px solid var(--hig-separator);
  vertical-align: middle;
}
.rule-table tbody tr:last-child td {
  border-bottom: none;
}
.rule-table__idx {
  width: 44px;
  color: var(--hig-text3);
  text-align: right;
}
.rule-table__kind {
  width: 96px;
}
.rule-table__match {
  min-width: 220px;
}
.rule-table__action {
  width: 210px;
}
.rule-table__hit {
  width: 64px;
  text-align: right;
  color: var(--hig-text3);
}
.rule-table__edit {
  width: 64px;
  text-align: right;
}
.rule-kind {
  display: inline-block;
  min-width: 56px;
  padding: 2px 8px;
  border-radius: 6px;
  background: var(--hig-subtle);
  font-family: "Fira Code", monospace;
  font-size: 11px;
  color: var(--hig-text2);
}
.rule-match {
  font-family: "Fira Code", monospace;
  font-size: 12px;
  word-break: break-all;
}
.rule-readonly {
  font-size: 11px;
  color: var(--hig-text3);
}
.rule-empty {
  padding: 24px 0;
  text-align: center;
  font-size: 12px;
  color: var(--hig-text3);
}
.flow-detail__note {
  margin-top: 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
@media (max-width: 1100px) {
  .rule-table__action {
    width: auto;
  }
  .rule-table__kind {
    width: 76px;
  }
}
@media (max-width: 640px) {
  .flow-titlebar {
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }
  .flow-detail .pg-title {
    gap: 8px;
    font-size: 22px;
  }
  .rule-table thead {
    display: none;
  }
  .rule-table,
  .rule-table tbody {
    display: block;
    width: 100%;
  }
  .rule-table tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px 12px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--hig-separator);
  }
  .rule-table tbody tr:last-child {
    border-bottom: none;
  }
  .rule-table td {
    display: block;
    width: auto;
    padding: 0;
    border: 0;
    text-align: left;
  }
  .rule-table__idx {
    display: none !important;
  }
  .rule-table td::before {
    content: attr(data-label);
    display: block;
    margin-bottom: 3px;
    font-size: 11px;
    line-height: 14px;
    color: var(--hig-text3);
  }
  .rule-table__match,
  .rule-table__action {
    grid-column: 1 / -1;
  }
  .rule-table__action {
    line-height: 19px;
    word-break: break-word;
  }
  .rule-table__hit,
  .rule-table__edit {
    text-align: left;
  }
}
</style>
