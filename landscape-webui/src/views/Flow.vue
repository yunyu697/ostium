<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage, useDialog } from "naive-ui";
import {
  getFlowRules,
  delFlowRule,
} from "@landscape-router/types/api/flow-rules/flow-rules";
import type { ApiFlowConfig as FlowConfig } from "@landscape-router/types/api/schemas";
import { useRouter } from "vue-router";

import FlowEditModal from "@/components/flow/FlowEditModal.vue";
import RouteTraceDrawer from "@/components/flow/RouteTraceDrawer.vue";

import DnsRuleDrawer from "@/components/dns/DnsRuleDrawer.vue";
import WanIpRuleDrawer from "@/components/flow/wan/WanIpRuleDrawer.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { get_all_wan_links } from "@/api/services/wan_link";
import { link_label } from "@/lib/wan/wan_link";
import type { WanLink } from "@/lib/wan/wan_link";
import { get_app_wirings, type AppWiring } from "@/api/wiring";
import { list_apps } from "@/api/apps";
import { flow_app_owners } from "@/lib/flow/owner";
import { get_flow_audit, type FlowAudit } from "@/api/flow/audit";
import { reset_cache } from "@/api/route/cache";

import { useFrontEndStore } from "@/stores/front_end_config";

const { t } = useI18n({ useScope: "global" });
const message = useMessage();
const dialog = useDialog();
const router = useRouter();
const frontEndStore = useFrontEndStore();

const flows = ref<FlowConfig[]>([]);
const wanLinks = ref<WanLink[]>([]);
const appWirings = ref<AppWiring[]>([]);
const appNames = ref<Record<string, string>>({});
const loading = ref(false);
/** 首屏是否读到过清单：未读到就是未知，不能拿「0 条」冒充读数。 */
const loaded = ref(false);
/** 出口审计：只读，读不到就当没有结论，不渲染黄条。 */
const audit = ref<FlowAudit | null>(null);
const dangling = computed(() => audit.value?.dangling ?? []);
const uncheckedTargets = computed(() => audit.value?.unchecked_targets ?? 0);

const REASON_KEY: Record<string, string> = {
  unknown_link: "flow.page.audit_unknown_link",
  iface_absent: "flow.page.audit_iface_absent",
};

function auditItem(issue: FlowAudit["dangling"][number]) {
  return t("flow.page.audit_item", {
    flow: issue.flow_id,
    name: frontEndStore.MASK_INFO(issue.name || t("common.unnamed")),
    label: frontEndStore.MASK_INFO(issue.label),
    reason: t(REASON_KEY[issue.reason] ?? "flow.page.audit_iface_absent"),
  });
}

/** 筛选条：搜索 + 两个筛（状态 / 归属），T2 A 段只给这两项。 */
const q = ref("");
const stateFilter = ref<"all" | "on" | "off">("all");
const ownerFilter = ref<"all" | "owned" | "free">("all");
const onCount = computed(() => flows.value.filter((f) => f.enable).length);

// U3-F4 概念锚点：生效值是三条真实读数（启用条数 / 总条数 / 出口数），
// 读到之前一律给未知态，不拿 0 冒充。
const anchor_effective = computed(() => {
  if (!loaded.value) {
    return loading.value
      ? t("flow.page.anchor_effective_loading")
      : t("flow.page.anchor_effective_unknown");
  }
  if (dangling.value.length) {
    return t("flow.page.anchor_effective_dangling", {
      on: onCount.value,
      total: flows.value.length,
      links: wanLinks.value.length,
      dangling: dangling.value.length,
    });
  }
  return t("flow.page.anchor_effective_loaded", {
    on: onCount.value,
    total: flows.value.length,
    links: wanLinks.value.length,
  });
});

const anchor_steps = computed(() => [
  { label: t("flow.page.anchor_step_conn") },
  { label: t("flow.page.anchor_step_flow"), active: true },
  { label: t("flow.page.anchor_step_egress") },
  { label: t("flow.page.anchor_step_nat") },
]);
const filteredFlows = computed(() => {
  const kw = q.value.trim().toLowerCase();
  return flows.value.filter((flow) => {
    if (stateFilter.value === "on" && !flow.enable) return false;
    if (stateFilter.value === "off" && flow.enable) return false;
    const owned = flowOwners(flow).length > 0;
    if (ownerFilter.value === "owned" && !owned) return false;
    if (ownerFilter.value === "free" && owned) return false;
    if (!kw) return true;
    return `${flow.name ?? ""} ${flow.remark ?? ""} #${flow.flow_id}`
      .toLowerCase()
      .includes(kw);
  });
});
const isFiltered = computed(
  () => filteredFlows.value.length !== flows.value.length,
);
function clearFilter() {
  q.value = "";
  stateFilter.value = "all";
  ownerFilter.value = "all";
}

const showEdit = ref(false);
const editId = ref<string | undefined>(undefined);
const showDns = ref(false);
const showIp = ref(false);
const activeFlowId = ref(0);
const showTrace = ref(false);

/** 默认 Flow 的几个既有入口：收进行尾 ⋯，不单独立卡，也不另开面板。 */
const defaultOps = computed(() => [
  { label: t("flow.page.dns"), key: "dns" },
  { label: t("flow.page.target_ip"), key: "ip" },
  { label: t("flow.default_card.clear_route_cache"), key: "cache" },
  { label: t("flow.default_card.trace"), key: "trace" },
]);

function openDetail0() {
  router.push("/flow/0");
}

async function onDefaultOp(key: string | number) {
  if (key === "dns") {
    activeFlowId.value = 0;
    showDns.value = true;
  } else if (key === "ip") {
    activeFlowId.value = 0;
    showIp.value = true;
  } else if (key === "cache") {
    await reset_cache();
  } else if (key === "trace") {
    showTrace.value = true;
  }
}

const managedCount = computed(
  () => flows.value.filter((f) => flowOwners(f).length > 0).length,
);
const latestUpdate = computed(() =>
  flows.value.reduce((max, f) => Math.max(max, f.update_at ?? 0), 0),
);
const latestLabel = computed(() =>
  latestUpdate.value > 0 ? clock(latestUpdate.value) : "—",
);
/* A 段两组 chip：文案与计数在模板里 t()，这样切语言会跟着变 */
const stateChips = computed(() => [
  {
    value: "all" as const,
    labelKey: "flow.page.tools_chip_all",
    count: flows.value.length,
  },
  {
    value: "on" as const,
    labelKey: "flow.page.tools_chip_on",
    count: onCount.value,
  },
  {
    value: "off" as const,
    labelKey: "flow.page.tools_chip_off",
    count: flows.value.length - onCount.value,
  },
]);
const ownerChips = computed(() => [
  {
    value: "owned" as const,
    labelKey: "flow.page.tools_chip_managed",
    count: managedCount.value,
  },
  {
    value: "free" as const,
    labelKey: "flow.page.tools_chip_free",
    count: flows.value.length - managedCount.value,
  },
]);

function clock(ts: number) {
  if (!ts) return "—";
  const ms = ts < 1e12 ? ts * 1000 : ts;
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function flowOwners(flow: FlowConfig) {
  return flow_app_owners(flow, appWirings.value);
}

function flowName(flow: FlowConfig) {
  const raw = flow.name?.trim() || flow.remark?.trim() || t("common.unnamed");
  return frontEndStore.MASK_INFO(raw);
}

function appName(appId: string) {
  return appNames.value[appId] || appId;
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

async function refresh() {
  loading.value = true;
  try {
    const [nextFlows, links, wirings, apps, nextAudit] = await Promise.all([
      getFlowRules(),
      get_all_wan_links().catch(() => [] as WanLink[]),
      get_app_wirings().catch(() => [] as AppWiring[]),
      list_apps().catch(() => []),
      get_flow_audit().catch(() => null),
    ]);
    flows.value = nextFlows ?? [];
    wanLinks.value = links;
    appWirings.value = wirings;
    audit.value = nextAudit;
    appNames.value = Object.fromEntries(
      (apps ?? []).map((app) => [app.kind, app.name]),
    );
    loaded.value = true;
  } catch {
    message.error(t("flow.select.get_list_failed"));
  } finally {
    loading.value = false;
  }
}

onMounted(refresh);

function openCreate() {
  editId.value = undefined;
  showEdit.value = true;
}

function openEdit(flow: FlowConfig) {
  if (!flow.id || flowOwners(flow).length > 0) return;
  editId.value = flow.id;
  showEdit.value = true;
}

function openDetail(flow: FlowConfig) {
  router.push(`/flow/${flow.flow_id}`);
}

function openDns(flow: FlowConfig) {
  if (flowOwners(flow).length > 0) return;
  activeFlowId.value = flow.flow_id;
  showDns.value = true;
}

function openIp(flow: FlowConfig) {
  if (flowOwners(flow).length > 0) return;
  activeFlowId.value = flow.flow_id;
  showIp.value = true;
}

function confirmDelete(flow: FlowConfig) {
  if (flowOwners(flow).length > 0) return;
  dialog.warning({
    title: t("flow.page.delete_title"),
    content: t("common.confirm_delete"),
    positiveText: t("common.delete"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => removeFlow(flow),
  });
}

async function removeFlow(flow: FlowConfig) {
  if (!flow.id || flowOwners(flow).length > 0) return;
  try {
    await delFlowRule(flow.id);
    message.success(t("flow.page.deleted"));
    await refresh();
  } catch {
    message.error(t("flow.page.delete_failed"));
  }
}
</script>

<template>
  <div class="pg-page flow-page pg-wide">
    <div class="pg-head">
      <div class="flow-head__text">
        <h1 class="pg-title">{{ t("flow.page.title") }}</h1>
        <div class="pg-lede">{{ t("flow.page.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button type="primary" size="small" @click="openCreate">
          {{ t("flow.page.new_flow") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('flow.page.anchor_what')"
      :layer="t('flow.page.anchor_layer')"
      :impact="t('flow.page.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="dangling.length" class="flow-audit" role="status">
      <span class="flow-audit__tag">{{ t("flow.page.audit_tag") }}</span>
      <span class="flow-audit__body">
        <span class="flow-audit__lede">
          {{ t("flow.page.audit_lede", { count: dangling.length }) }}
        </span>
        <span
          v-for="(issue, i) in dangling"
          :key="`${issue.flow_id}-${i}`"
          class="flow-audit__item"
        >
          {{ auditItem(issue) }}
        </span>
        <span v-if="uncheckedTargets > 0" class="flow-audit__more">
          {{ t("flow.page.audit_unchecked", { count: uncheckedTargets }) }}
        </span>
        <span class="flow-audit__tip">{{ t("flow.page.audit_tip") }}</span>
      </span>
    </div>

    <div class="flow-shell">
      <div class="flow-body">
        <n-card class="pg-card flow-list" size="small">
          <!-- T2 A 段（帧 f-t2 砖头形态）：chip 分段筛选 + 240 搜索 + 右缘一句读数。
               控件形态、高 58、chip 30 一律取帧；不再用下拉、不再另立独立工具条。 -->
          <div class="pg-tools pg-tools--bar" data-testid="flow-tools">
            <button
              v-for="chip in stateChips"
              :key="chip.value"
              type="button"
              class="pg-chip"
              :class="{ 'is-on': stateFilter === chip.value }"
              @click="
                stateFilter =
                  stateFilter === chip.value && chip.value !== 'all'
                    ? 'all'
                    : chip.value
              "
            >
              {{ t(chip.labelKey, { count: chip.count }) }}
            </button>
            <span class="pg-tools__div"></span>
            <button
              v-for="chip in ownerChips"
              :key="chip.value"
              type="button"
              class="pg-chip"
              :class="{ 'is-on': ownerFilter === chip.value }"
              @click="
                ownerFilter = ownerFilter === chip.value ? 'all' : chip.value
              "
            >
              {{ t(chip.labelKey, { count: chip.count }) }}
            </button>
            <n-input
              v-model:value="q"
              size="small"
              clearable
              class="pg-tools__search"
              :placeholder="t('flow.page.tools_search')"
              :aria-label="t('flow.page.tools_search')"
            />
            <button
              v-if="isFiltered"
              type="button"
              class="pg-tools__clear"
              @click="clearFilter"
            >
              {{ t("flow.page.tools_clear") }}
            </button>
            <span class="pg-tools__gap"></span>
            <span class="pg-tools__meta">
              {{
                t("flow.page.tools_show", {
                  shown: filteredFlows.length,
                  total: flows.length,
                })
              }}
              · {{ t("flow.page.tools_recent", { at: latestLabel }) }}
            </span>
          </div>
          <div v-if="loading" class="flow-empty">
            <n-spin :show="true" :description="t('common.loading')" />
          </div>

          <!-- 清单行与设备页同一套排法：表头 36 / 行 118 / 白砖内无外框。
               这里不用 n-data-table：它的行高与表头由组件内部决定，套不上皮肤。
               表体恒在——默认 Flow 是页面固有对象，空态与筛空时它仍要在，五个入口不能随空态消失。 -->
          <div
            v-else
            class="fl-table"
            role="table"
            :aria-label="t('flow.page.list_title')"
          >
            <div class="fl-head" role="row">
              <span role="columnheader">{{ t("flow.page.col_flow") }}</span>
              <span role="columnheader">{{ t("flow.page.col_rules") }}</span>
              <span role="columnheader">{{ t("flow.page.col_targets") }}</span>
              <span role="columnheader">{{ t("flow.page.col_state") }}</span>
              <span role="columnheader">{{ t("flow.page.col_update") }}</span>
              <span role="columnheader" class="fl-head-ops">{{
                t("flow.page.col_actions")
              }}</span>
            </div>

            <!-- 默认 Flow 也是一个对象：按帧 f-t2「一行一个对象」压成首行，不再单独立卡、
                 也不另开面板；几个既有入口收在行尾 ⋯，与其它行同形。 -->
            <div class="fl-row fl-row--default" role="row">
              <div class="fl-cell fl-flow">
                <div class="fl-flow__title">
                  <span class="fl-name">{{
                    t("flow.default_card.title")
                  }}</span>
                  <span class="fl-id">#0</span>
                </div>
                <div class="fl-flow__note">
                  {{ t("flow.page.default_row_note") }}
                </div>
              </div>

              <div class="fl-cell fl-rules">
                <span class="fl-muted">—</span>
              </div>

              <div class="fl-cell fl-targets">
                <span class="fl-muted">{{
                  t("flow.page.default_row_target")
                }}</span>
              </div>

              <div class="fl-cell">
                <n-tag size="small" :bordered="false" type="success">
                  {{ t("flow.page.default_row_state") }}
                </n-tag>
              </div>

              <div class="fl-cell fl-update fl-muted">—</div>

              <div class="fl-cell fl-ops">
                <n-button text size="small" @click="openDetail0">
                  {{ t("flow.page.enter") }}
                </n-button>
                <n-dropdown
                  trigger="click"
                  :options="defaultOps"
                  @select="onDefaultOp"
                >
                  <n-button
                    text
                    size="small"
                    :aria-label="t('flow.page.more')"
                    :title="t('flow.page.more')"
                  >
                    ⋯
                  </n-button>
                </n-dropdown>
              </div>
            </div>
            <div
              v-for="flow in filteredFlows"
              :key="flow.flow_id"
              class="fl-row"
              role="row"
            >
              <div class="fl-cell fl-flow">
                <div class="fl-flow__title">
                  <span class="fl-name">{{ flowName(flow) }}</span>
                  <span class="fl-id">#{{ flow.flow_id }}</span>
                </div>
                <div v-if="flowOwners(flow).length" class="fl-owners">
                  <n-tag
                    v-for="owner in flowOwners(flow)"
                    :key="owner.app_id"
                    size="tiny"
                    :bordered="false"
                    type="info"
                  >
                    {{
                      t("flow.page.owner_app", { app: appName(owner.app_id) })
                    }}
                  </n-tag>
                </div>
              </div>

              <div class="fl-cell fl-rules">
                <span class="fl-num">{{ flow.flow_match_rules.length }}</span>
              </div>

              <div class="fl-cell fl-targets">
                <template v-if="flow.flow_targets.length">
                  <n-tag
                    v-for="(target, i) in flow.flow_targets"
                    :key="i"
                    size="small"
                    :bordered="false"
                  >
                    {{ targetText(target) }}
                  </n-tag>
                </template>
                <span v-else class="fl-muted">—</span>
              </div>

              <div class="fl-cell">
                <n-tag
                  size="small"
                  :bordered="false"
                  :type="flow.enable ? 'success' : 'default'"
                >
                  {{
                    flow.enable
                      ? t("flow.page.enabled")
                      : t("flow.page.disabled")
                  }}
                </n-tag>
              </div>

              <div class="fl-cell fl-update">
                {{ clock(flow.update_at ?? 0) }}
              </div>

              <!-- 行内按钮一律 .stop：点动作不该顺手把这一行选中。 -->
              <div class="fl-cell fl-ops">
                <n-button text size="small" @click.stop="openDetail(flow)">
                  {{ t("flow.page.enter") }}
                </n-button>
                <template v-if="flowOwners(flow).length">
                  <n-button
                    text
                    size="small"
                    @click.stop="
                      router.push(`/apps/${flowOwners(flow)[0].app_id}`)
                    "
                  >
                    {{ t("flow.page.go_app") }}
                  </n-button>
                </template>
                <template v-else>
                  <n-button text size="small" @click.stop="openEdit(flow)">
                    {{ t("common.edit") }}
                  </n-button>
                  <n-dropdown
                    trigger="click"
                    :options="[
                      { label: t('flow.page.dns'), key: 'dns' },
                      { label: t('flow.page.target_ip'), key: 'ip' },
                      { label: t('flow.page.delete_title'), key: 'delete' },
                    ]"
                    @select="
                      (key: string | number) => {
                        if (key === 'dns') openDns(flow);
                        if (key === 'ip') openIp(flow);
                        if (key === 'delete') confirmDelete(flow);
                      }
                    "
                  >
                    <n-button
                      text
                      size="small"
                      :aria-label="t('flow.page.more')"
                      :title="t('flow.page.more')"
                    >
                      ⋯
                    </n-button>
                  </n-dropdown>
                </template>
              </div>
            </div>
          </div>

          <!-- 两种空态分开：没有数据 vs 筛掉了，后者给清除出口；
               都在默认 Flow 那一行之下，行表结构不因空态改形。 -->
          <div
            v-if="flows.length > 0 && filteredFlows.length === 0"
            class="flow-empty"
          >
            <n-empty
              :description="t('flow.page.empty_filtered_title')"
              :show-icon="false"
            >
              <template #extra>
                <span class="flow-empty__hint">
                  {{ t("flow.page.empty_filtered_hint") }}
                </span>
                <n-button size="small" @click="clearFilter">
                  {{ t("flow.page.tools_clear") }}
                </n-button>
              </template>
            </n-empty>
          </div>

          <div v-if="flows.length === 0" class="flow-empty">
            <n-empty
              :description="t('flow.page.empty_title')"
              :show-icon="false"
            >
              <template #extra>
                <span class="flow-empty__hint">
                  {{ t("flow.page.empty_hint") }}
                </span>
                <n-button size="small" @click="openCreate">
                  {{ t("flow.page.new_flow") }}
                </n-button>
              </template>
            </n-empty>
          </div>
        </n-card>
      </div>
    </div>

    <FlowEditModal
      v-model:show="showEdit"
      :rule_id="editId"
      @refresh="refresh"
    />
    <DnsRuleDrawer v-model:show="showDns" :flow_id="activeFlowId" />
    <WanIpRuleDrawer v-model:show="showIp" :flow_id="activeFlowId" />
    <RouteTraceDrawer v-model:show="showTrace" />
  </div>
</template>

<style scoped>
.flow-page {
  min-height: 100%;
}
.flow-head__text {
  min-width: 0;
}
/* 出口审计条：只讲事实与出口，不承接任何写操作 */
.flow-audit {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid color-mix(in srgb, var(--hig-warning) 32%, transparent);
  border-radius: 8px;
  background: color-mix(in srgb, var(--hig-warning) 10%, var(--m3-card-bg));
  font-size: 12px;
  line-height: 18px;
}
.flow-audit__tag {
  flex: none;
  font-weight: 600;
  color: var(--hig-warning);
}
.flow-audit__body {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  min-width: 0;
  color: var(--hig-text2);
}
.flow-audit__lede {
  font-weight: 600;
  color: var(--hig-text1);
}
.flow-audit__item {
  overflow-wrap: anywhere;
}
.flow-audit__more,
.flow-audit__tip {
  color: var(--hig-text3);
}
.flow-body {
  /* 帧 f-t2 形态：单栏清单铺满，行尾「进入」进详情页；不设面板、不设抽屉、不占左栏。 */
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.flow-list {
  min-width: 0;
}
/* 默认 Flow 行：同一栅格、同一行高，只换底色与不可点语义 */
.fl-row--default {
  background: var(--v0-line2);
  cursor: default;
}
.fl-flow__note {
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.flow-empty {
  padding: 48px 20px;
}
.flow-empty__hint {
  display: block;
  margin-bottom: 12px;
  font-size: 12px;
  line-height: 1.6;
  color: var(--hig-text3);
}
</style>
