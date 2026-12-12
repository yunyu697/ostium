<script setup lang="ts">
import { computed, h, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  useMessage,
  useDialog,
  NButton,
  NTag,
  NDropdown,
  type DataTableColumns,
} from "naive-ui";
import {
  getFlowRules,
  delFlowRule,
} from "@landscape-router/types/api/flow-rules/flow-rules";
import type { ApiFlowConfig as FlowConfig } from "@landscape-router/types/api/schemas";
import { useRouter } from "vue-router";

import FlowEditModal from "@/components/flow/FlowEditModal.vue";
import DefaultFlowConfigCard from "@/components/flow/DefaultFlowConfigCard.vue";
import FlowConfigCard from "@/components/flow/FlowConfigCard.vue";
import DnsRuleDrawer from "@/components/dns/DnsRuleDrawer.vue";
import WanIpRuleDrawer from "@/components/flow/wan/WanIpRuleDrawer.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import { get_all_wan_links } from "@/api/services/wan_link";
import { link_label } from "@/lib/wan/wan_link";
import type { WanLink } from "@/lib/wan/wan_link";
import { get_app_wirings, type AppWiring } from "@/api/wiring";
import { list_apps } from "@/api/apps";
import { flow_app_owners } from "@/lib/flow/owner";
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
const lastUpdated = ref<number | null>(null);

const showEdit = ref(false);
const editId = ref<string | undefined>(undefined);
const showDetail = ref(false);
const detail = ref<FlowConfig | null>(null);
const showDns = ref(false);
const showIp = ref(false);
const activeFlowId = ref(0);

const updatedLabel = computed(() => {
  if (!lastUpdated.value) return "--:--:--";
  return new Date(lastUpdated.value).toLocaleTimeString("zh-CN", {
    hour12: false,
  });
});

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
    const [nextFlows, links, wirings, apps] = await Promise.all([
      getFlowRules(),
      get_all_wan_links().catch(() => [] as WanLink[]),
      get_app_wirings().catch(() => [] as AppWiring[]),
      list_apps().catch(() => []),
    ]);
    flows.value = nextFlows ?? [];
    wanLinks.value = links;
    appWirings.value = wirings;
    appNames.value = Object.fromEntries(
      (apps ?? []).map((app) => [app.kind, app.name]),
    );
    lastUpdated.value = Date.now();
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
  detail.value = flow;
  showDetail.value = true;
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

function rowActions(flow: FlowConfig) {
  const owners = flowOwners(flow);
  const actions = [
    h(
      NButton,
      { size: "small", secondary: true, onClick: () => openDetail(flow) },
      { default: () => t("flow.page.view") },
    ),
  ];

  if (owners.length > 0) {
    actions.push(
      h(
        NButton,
        {
          size: "small",
          tertiary: true,
          onClick: () => router.push(`/apps/${owners[0].app_id}`),
        },
        { default: () => t("flow.page.go_app") },
      ),
    );
    return h("div", { class: "flow-actions" }, actions);
  }

  actions.push(
    h(
      NButton,
      { size: "small", tertiary: true, onClick: () => openEdit(flow) },
      { default: () => t("common.edit") },
    ),
    h(
      NDropdown,
      {
        options: [
          { label: t("flow.page.dns"), key: "dns" },
          { label: t("flow.page.target_ip"), key: "ip" },
          { label: t("flow.page.delete_title"), key: "delete" },
        ],
        onSelect: (key: string | number) => {
          if (key === "dns") openDns(flow);
          if (key === "ip") openIp(flow);
          if (key === "delete") confirmDelete(flow);
        },
      },
      {
        default: () =>
          h(
            NButton,
            {
              size: "small",
              tertiary: true,
              "aria-label": t("flow.page.more"),
              title: t("flow.page.more"),
            },
            { default: () => "⋯" },
          ),
      },
    ),
  );
  return h("div", { class: "flow-actions" }, actions);
}

const columns = computed<DataTableColumns<FlowConfig>>(() => [
  {
    title: t("flow.page.col_flow"),
    key: "flow",
    width: 150,
    render: (row) => {
      const owners = flowOwners(row);
      return h("div", { class: "flow-cell" }, [
        h("div", { class: "flow-cell__title" }, [
          h("span", { class: "flow-cell__name" }, flowName(row)),
          h("span", { class: "flow-cell__id" }, `#${row.flow_id}`),
        ]),
        owners.length
          ? h(
              "div",
              { class: "flow-cell__owners" },
              owners.map((owner) =>
                h(
                  NTag,
                  { size: "tiny", bordered: false, type: "info" },
                  {
                    default: () =>
                      t("flow.page.owner_app", { app: appName(owner.app_id) }),
                  },
                ),
              ),
            )
          : null,
      ]);
    },
  },
  {
    title: t("flow.page.col_rules"),
    key: "rules",
    width: 70,
    render: (row) =>
      h("span", { class: "flow-num" }, String(row.flow_match_rules.length)),
  },
  {
    title: t("flow.page.col_targets"),
    key: "targets",
    width: 150,
    render: (row) =>
      row.flow_targets.length
        ? h(
            "div",
            { class: "flow-targets" },
            row.flow_targets.map((target) =>
              h(
                NTag,
                { size: "small", bordered: false },
                { default: () => targetText(target) },
              ),
            ),
          )
        : h("span", { class: "flow-empty-value" }, "—"),
  },
  {
    title: t("flow.page.col_state"),
    key: "state",
    width: 78,
    render: (row) =>
      h(
        NTag,
        {
          size: "small",
          bordered: false,
          type: row.enable ? "success" : "default",
        },
        {
          default: () =>
            row.enable ? t("flow.page.enabled") : t("flow.page.disabled"),
        },
      ),
  },
  {
    title: t("flow.page.col_update"),
    key: "update_at",
    width: 100,
    render: (row) => clock(row.update_at ?? 0),
  },
  {
    title: t("flow.page.col_actions"),
    key: "actions",
    width: 170,
    align: "right",
    render: (row) => rowActions(row),
  },
]);

const detailTitle = computed(() => {
  if (!detail.value) return t("flow.page.detail_title");
  return `${flowName(detail.value)} · #${detail.value.flow_id}`;
});
</script>

<template>
  <n-layout :native-scrollbar="false" content-style="padding: 10px 20px 20px">
    <div class="pg-page flow-page">
      <div class="pg-head">
        <div class="flow-head__text">
          <div class="pg-title">{{ t("flow.page.title") }}</div>
          <div class="pg-lede">{{ t("flow.page.lede") }}</div>
        </div>
        <span class="flow-fresh">
          {{ t("common.updated_at") }} {{ updatedLabel }}
        </span>
        <span class="pg-sp"></span>
        <div class="pg-actions">
          <n-button secondary size="small" :loading="loading" @click="refresh">
            <template #icon>
              <AppIcon role="refresh" :size="14" />
            </template>
            {{ t("common.refresh") }}
          </n-button>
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

      <n-alert
        v-if="managedCount > 0"
        type="info"
        :bordered="false"
        class="flow-owner-note"
      >
        {{ t("flow.page.app_note") }}
      </n-alert>

      <div class="flow-body">
        <aside class="flow-aside">
          <DefaultFlowConfigCard @create-flow="openCreate" />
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

          <n-data-table
            v-if="loading || flows.length > 0"
            :columns="columns"
            :data="flows"
            :loading="loading"
            :row-key="(row: FlowConfig) => row.flow_id"
            :scroll-x="720"
            :bordered="false"
            :single-line="false"
            size="small"
          />

          <div v-else class="flow-empty">
            <n-empty
              :description="t('flow.page.empty_title')"
              :show-icon="false"
            >
              <template #extra>
                <span class="flow-empty__hint">
                  {{ t("flow.page.empty_hint") }}
                </span>
                <n-button size="small" tertiary @click="openCreate">
                  {{ t("flow.page.new_flow") }}
                </n-button>
              </template>
            </n-empty>
          </div>
        </n-card>
      </div>

      <FlowEditModal
        v-model:show="showEdit"
        :rule_id="editId"
        @refresh="refresh"
      />
      <DnsRuleDrawer v-model:show="showDns" :flow_id="activeFlowId" />
      <WanIpRuleDrawer v-model:show="showIp" :flow_id="activeFlowId" />

      <n-drawer v-model:show="showDetail" :width="560" placement="right">
        <n-drawer-content :title="detailTitle" closable>
          <FlowConfigCard v-if="detail" :config="detail" :show_action="false" />
        </n-drawer-content>
      </n-drawer>
    </div>
  </n-layout>
</template>

<style scoped>
.flow-page {
  min-height: 100%;
}
.flow-head__text {
  min-width: 0;
}
.flow-fresh {
  flex: none;
  margin-left: auto;
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
  white-space: nowrap;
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
.flow-cell {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.flow-cell__title {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
}
.flow-cell__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
}
.flow-cell__id {
  flex: none;
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 11px;
  color: var(--hig-text3);
}
.flow-cell__owners {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.flow-num {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.flow-targets {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  min-width: 0;
}
.flow-empty-value {
  color: var(--hig-text3);
}
.flow-actions {
  display: flex;
  justify-content: flex-end;
  gap: 4px;
  flex-wrap: wrap;
}
.flow-actions :deep(.n-button) {
  padding: 0 8px;
}
.flow-owner-note {
  margin-top: -4px;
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

@media (max-width: 760px) {
  .flow-fresh {
    margin-left: auto;
  }
}
</style>
