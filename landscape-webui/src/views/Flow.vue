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
import DefaultFlowConfigCard from "@/components/flow/DefaultFlowConfigCard.vue";
import DnsRuleDrawer from "@/components/dns/DnsRuleDrawer.vue";
import WanIpRuleDrawer from "@/components/flow/wan/WanIpRuleDrawer.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import { get_all_wan_links } from "@/api/services/wan_link";
import { link_label } from "@/lib/wan/wan_link";
import type { WanLink } from "@/lib/wan/wan_link";
import { get_app_wirings, type AppWiring } from "@/api/wiring";
import { list_apps } from "@/api/apps";
import { flow_app_owners } from "@/lib/flow/owner";
import { get_flow_audit, type FlowAudit } from "@/api/flow/audit";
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

const showEdit = ref(false);
const editId = ref<string | undefined>(undefined);
const showDns = ref(false);
const showIp = ref(false);
const activeFlowId = ref(0);

const totalRules = computed(() =>
  flows.value.reduce((n, f) => n + f.flow_match_rules.length, 0),
);
const totalTargets = computed(() =>
  flows.value.reduce((n, f) => n + f.flow_targets.length, 0),
);
const managedCount = computed(
  () => flows.value.filter((f) => flowOwners(f).length > 0).length,
);
const latestUpdate = computed(() =>
  flows.value.reduce((max, f) => Math.max(max, f.update_at ?? 0), 0),
);
const latestLabel = computed(() =>
  latestUpdate.value > 0 ? clock(latestUpdate.value) : "—",
);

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

/** 清单选中一个策略：右侧出抽屉，未选中不占位。 */
const selectedId = ref<string | null>(null);
const selectedFlow = computed<FlowConfig | null>(() => {
  if (!selectedId.value) return null;
  return (
    flows.value.find((flow) => String(flow.flow_id) === selectedId.value) ??
    null
  );
});
/** 抽屉正文只在 v-if 命中时渲染，这里给模板一个非空视图。 */
const sf = computed(() => selectedFlow.value as FlowConfig);

/** 备注是自由文本，空就报破折号，不留半行空白。 */
function remarkText(flow: FlowConfig): string {
  return frontEndStore.MASK_INFO(flow.remark?.trim() || "") || "—";
}

/** 出口目标逐条文本，抽屉里一行一条。 */
function targetsText(flow: FlowConfig): string[] {
  return flow.flow_targets.map((target) => targetText(target));
}
</script>

<template>
  <div class="pg-page flow-page">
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

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <AppIcon role="split" :size="16" />
          </span>
          <span class="k">{{ t("flow.page.stat_total") }}</span>
        </div>
        <div class="v">{{ flows.length + 1 }}</div>
        <div class="f">
          {{
            t("flow.page.stat_total_foot", {
              custom: flows.length,
              managed: managedCount,
            })
          }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <AppIcon role="split" :size="16" />
          </span>
          <span class="k">{{ t("flow.page.stat_rules") }}</span>
        </div>
        <div class="v">{{ totalRules }}</div>
        <div class="f">{{ t("flow.page.stat_rules_foot") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <AppIcon role="exit" :size="16" />
          </span>
          <span class="k">{{ t("flow.page.stat_targets") }}</span>
        </div>
        <div class="v">{{ totalTargets }}</div>
        <div class="f">{{ t("flow.page.stat_targets_foot") }}</div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <AppIcon role="clock" :size="16" />
          </span>
          <span class="k">{{ t("flow.page.stat_updated") }}</span>
        </div>
        <div class="v is-text">{{ latestLabel }}</div>
        <div class="f">{{ t("flow.page.stat_updated_foot") }}</div>
      </div>
    </div>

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
        <aside class="flow-aside">
          <DefaultFlowConfigCard />
        </aside>

        <n-card
          class="pg-card flow-list"
          size="small"
          :title="t('flow.page.list_title')"
        >
          <template #header-extra>
            <span class="flow-list__count">
              {{ t("flow.page.list_sub", { count: flows.length }) }}
            </span>
          </template>

          <div v-if="loading" class="flow-empty">
            <n-spin :show="true" :description="t('common.loading')" />
          </div>

          <!-- 清单行与设备页同一套排法：表头 36 / 行 118 / 选中左 3px 主色条。
               这里不用 n-data-table：它的行高与表头由组件内部决定，套不上皮肤。 -->
          <div
            v-else-if="flows.length > 0"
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

            <div
              v-for="flow in flows"
              :key="flow.flow_id"
              class="fl-row"
              :class="{ 'is-sel': selectedId === String(flow.flow_id) }"
              role="row"
              tabindex="0"
              @click="selectedId = String(flow.flow_id)"
              @keydown.enter="selectedId = String(flow.flow_id)"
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
                    {{ t("flow.page.owner_app", { app: appName(owner.app_id) }) }}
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
                  {{ t("flow.page.view") }}
                </n-button>
                <template v-if="flowOwners(flow).length">
                  <n-button
                    text
                    size="small"
                    @click.stop="router.push(`/apps/${flowOwners(flow)[0].app_id}`)"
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

          <div v-else class="flow-empty">
            <n-empty :description="t('flow.page.empty_title')" :show-icon="false">
              <template #extra>
                <span class="flow-empty__hint">
                  {{ t("flow.page.empty_hint") }}
                </span>
              </template>
            </n-empty>
          </div>
        </n-card>
      </div>

      <aside
        v-if="selectedFlow"
        class="fl-drawer"
        role="complementary"
        :aria-label="t('flow.page.list_title')"
      >
        <div class="fl-drawer__head">
          <span class="fl-dot" :data-on="sf.enable"></span>
          <div class="fl-drawer__tt">
            <div class="fl-drawer__title">{{ flowName(sf) }}</div>
            <div class="fl-drawer__sub">#{{ sf.flow_id }}</div>
          </div>
          <button
            class="fl-drawer__x"
            type="button"
            :aria-label="t('common.close')"
            @click="selectedId = null"
          >
            ×
          </button>
        </div>

        <div class="fl-drawer__body">
          <div class="fl-kv">
            <span class="k">{{ t("flow.page.col_rules") }}</span>
            <span class="v">{{ sf.flow_match_rules.length }}</span>
          </div>
          <div class="fl-kv">
            <span class="k">{{ t("flow.page.col_targets") }}</span>
            <span class="v fl-lines">
              <span v-for="(line, i) in targetsText(sf)" :key="i">{{ line }}</span>
              <span v-if="!targetsText(sf).length">—</span>
            </span>
          </div>
          <div class="fl-kv">
            <span class="k">{{ t("flow.page.drawer_owner") }}</span>
            <span class="v fl-lines">
              <span
                v-for="owner in flowOwners(sf)"
                :key="owner.app_id"
                >{{ appName(owner.app_id) }}</span
              >
              <span v-if="!flowOwners(sf).length">—</span>
            </span>
          </div>
          <div class="fl-kv">
            <span class="k">{{ t("flow.page.col_state") }}</span>
            <span class="v">
              {{
                sf.enable ? t("flow.page.enabled") : t("flow.page.disabled")
              }}
            </span>
          </div>
          <div class="fl-kv">
            <span class="k">{{ t("flow.page.col_update") }}</span>
            <span class="v">{{ clock(sf.update_at ?? 0) }}</span>
          </div>
          <div class="fl-kv">
            <span class="k">{{ t("flow.edit.remark") }}</span>
            <span class="v">{{ remarkText(sf) }}</span>
          </div>
        </div>

        <div class="fl-drawer__foot">
          <n-button size="small" @click="openDetail(sf)">
            {{ t("flow.page.view") }}
          </n-button>
          <n-button
            v-if="!flowOwners(sf).length"
            size="small"
            quaternary
            @click="openEdit(sf)"
          >
            {{ t("common.edit") }}
          </n-button>
        </div>
      </aside>
    </div>

    <FlowEditModal
      v-model:show="showEdit"
      :rule_id="editId"
      @refresh="refresh"
    />
    <DnsRuleDrawer v-model:show="showDns" :flow_id="activeFlowId" />
    <WanIpRuleDrawer v-model:show="showIp" :flow_id="activeFlowId" />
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
  display: grid;
  /* 与上方四张统计卡共用同一套网格：默认 Flow 占第 1 列，列表吃第 2–4 列。
   * 固定 360px 的左栏会比统计卡窄 18px，两张卡的四边就对不齐。 */
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 16px;
  align-items: stretch;
  min-width: 0;
}
.flow-aside {
  display: flex;
  min-width: 0;
  grid-column: 1;
}
.flow-aside :deep(.n-card) {
  flex: 1;
}
.flow-list {
  min-width: 0;
  grid-column: 2 / -1;
}
.flow-list__count {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
/* render() 生成的行单元格挂 CellRender 的 scope，本组件 scoped 选择器需 :deep()。 */
:deep(.flow-cell) {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
:deep(.flow-cell__title) {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
}
:deep(.flow-cell__name) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
}
:deep(.flow-cell__id) {
  flex: none;
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 11px;
  color: var(--hig-text3);
}
:deep(.flow-cell__owners) {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
:deep(.flow-num) {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
:deep(.flow-targets) {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  min-width: 0;
}
:deep(.flow-empty-value) {
  color: var(--hig-text3);
}
:deep(.flow-actions) {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
  flex-wrap: wrap;
}
:deep(.flow-actions .n-button) {
  padding: 0 8px;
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

@media (max-width: 1100px) {
  .flow-body {
    grid-template-columns: minmax(0, 1fr);
  }
  .flow-aside,
  .flow-list {
    grid-column: 1 / -1;
  }
}
</style>
