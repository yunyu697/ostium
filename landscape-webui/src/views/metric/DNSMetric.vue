<script setup lang="ts">
import { ref, shallowRef, reactive, onMounted, h, computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import type { LandscapeDnsRecordType } from "@landscape-router/types/api/schemas";
import { get_dns_history } from "@/api/metric";
import {
  NDataTable,
  NTag,
  NTime,
  NButton,
  NInput,
  NDatePicker,
  NIcon,
  NTooltip,
  NSelect,
  NInputNumber,
  NFlex,
  NEllipsis,
} from "naive-ui";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";

const enrolledDeviceStore = useEnrolledDeviceStore();
import type { DataTableColumns } from "naive-ui";
import { parseDnsAnswer, type DnsLogEntry } from "@/lib/metric/dnsAnswer";
import DnsAnswerDrawer from "@/components/metric/dns/DnsAnswerDrawer.vue";
import {
  RefreshOutline,
  ChevronForwardOutline,
  HelpCircleOutline,
  TimeOutline,
  Search,
  GlobeOutline,
} from "@vicons/ionicons5";
import { useDebounceFn } from "@vueuse/core";
import DNSDashboard from "@/components/metric/dns/DNSDashboard.vue";
import FlowExhibit from "@/components/flow/FlowExhibit.vue";
import CheckDomainDrawer from "@/components/dns/CheckDomainDrawer.vue";
import { SearchLocate } from "@vicons/carbon";
import { usePreferenceStore } from "@/stores/preference";
import { useQueryState } from "@/composables/useQueryState";

const flowId = defineModel<number | null>("flowId", { required: true });

const prefStore = usePreferenceStore();

const activeTab = useQueryState("tab", "history", ["history", "dashboard"]);
const dashboardRef = ref<InstanceType<typeof DNSDashboard> | null>(null);
const logFailed = ref(false);
const failed = computed(() =>
  activeTab.value === "history"
    ? logFailed.value
    : !!dashboardRef.value?.failed,
);
const showCheckDomainDrawer = ref(false);
const checkDomainName = ref("");
const checkDomainFlowId = ref(0);
const checkDomainType = ref<LandscapeDnsRecordType>("A");
const { t, n } = useI18n();

const data = ref<DnsLogEntry[]>([]);
const selectedQuery = shallowRef<DnsLogEntry>();
const showAnswers = ref(false);
const loading = ref(false);

/** 四张统计卡只对当前页求和，口径写在卡片脚注里。 */
const pageStats = computed(() => {
  const rows = data.value ?? [];
  const count = rows.length;
  const totalMs = rows.reduce((sum, row) => sum + (row.duration_ms || 0), 0);
  return {
    matched: pagination.itemCount,
    page: count,
    avgMs: count ? `${Math.round(totalMs / count)} ms` : "–",
    hits: rows.filter((row) => row.status === "hit").length,
  };
});

const DEFAULT_TIME_WINDOW = 10 * 60 * 1000; // 10 minutes

const searchParams = reactive({
  domain: "",
  src_ip: "",
  query_type: null as string | null,
  status: null as string | null,
  min_duration_ms: null as number | null,
  max_duration_ms: null as number | null,
  timeRange: [Date.now() - DEFAULT_TIME_WINDOW, Date.now()] as
    [number, number] | null,
  sort_key: "time",
  sort_order: "desc" as "asc" | "desc",
});

const pagination = reactive({
  page: 1,
  pageSize: 15, // Default 15
  itemCount: 0,
  showSizePicker: true,
  pageSlot: 5,
  prefix: ({ itemCount }: { itemCount?: number }) =>
    t("metric.dns.records_found", { count: n(itemCount ?? 0) }),
  pageSizes: [15, 30, 50, 100],
  onChange: (page: number) => {
    pagination.page = page;
    loadData();
  },
  onUpdatePageSize: (pageSize: number) => {
    pagination.pageSize = pageSize;
    pagination.page = 1;
    loadData();
  },
});

const formatIp = (ip: string) => {
  if (ip.startsWith("::ffff:")) {
    return ip.substring(7);
  }
  return ip;
};

const queryTypeOptions = computed(() => [
  { label: t("metric.dns.all_types"), value: undefined },
  { label: "A (IPv4)", value: "A" },
  { label: "AAAA (IPv6)", value: "AAAA" },
  { label: "CNAME", value: "CNAME" },
  { label: "MX", value: "MX" },
  { label: "TXT", value: "TXT" },
  { label: "NS", value: "NS" },
  { label: "PTR", value: "PTR" },
  { label: "SOA", value: "SOA" },
  { label: "SRV", value: "SRV" },
]);

const statusOptions = computed(() => [
  { label: t("metric.dns.all_status"), value: undefined },
  { label: t("metric.dns.status_hit"), value: "hit" },
  { label: t("metric.dns.status_normal"), value: "normal" },
  { label: t("metric.dns.status_block"), value: "block" },
  { label: t("metric.dns.status_local"), value: "local" },
  { label: t("metric.dns.status_nxdomain"), value: "nxdomain" },
  { label: t("metric.dns.status_filter"), value: "filter" },
  { label: t("metric.dns.status_error"), value: "error" },
]);

const columns = computed<DataTableColumns<DnsLogEntry>>(() => [
  {
    title: t("metric.dns.col_time"),
    key: "report_time",
    width: 186,
    sorter: true,
    sortOrder:
      searchParams.sort_key === "time"
        ? searchParams.sort_order === "asc"
          ? "ascend"
          : "descend"
        : false,
    render(row) {
      return h(NTime, {
        time: Number(row.report_time),
        type: "datetime",
        timeZone: prefStore.timezone,
      });
    },
  },
  {
    title: t("metric.dns.col_domain"),
    key: "domain",
    width: 212,
    sorter: true,
    sortOrder:
      searchParams.sort_key === "domain"
        ? searchParams.sort_order === "asc"
          ? "ascend"
          : "descend"
        : false,
    render(row) {
      return h(
        NFlex,
        { align: "center", size: "small", wrap: false },
        {
          default: () => [
            h(
              NEllipsis,
              { tooltip: true, style: "flex: 1; min-width: 0" },
              { default: () => row.domain },
            ),
            h(
              NTooltip,
              { trigger: "hover" },
              {
                trigger: () =>
                  h(
                    NButton,
                    {
                      size: "tiny",
                      class: "domain-action",
                      "aria-label": t("metric.dns.tip.search_domain"),
                      quaternary: true,
                      circle: true,
                      onClick: (e) => {
                        e.stopPropagation();
                        searchParams.domain = row.domain;
                        loadData(true);
                      },
                    },
                    {
                      icon: () => h(NIcon, null, { default: () => h(Search) }),
                    },
                  ),
                default: () => t("metric.dns.tip.search_domain"),
              },
            ),
            h(
              NTooltip,
              { trigger: "hover" },
              {
                trigger: () =>
                  h(
                    NButton,
                    {
                      size: "tiny",
                      class: "domain-action",
                      "aria-label": t("metric.dns.tip.check_domain"),
                      quaternary: true,
                      circle: true,
                      onClick: (e) => {
                        e.stopPropagation();
                        checkDomainName.value = row.domain;
                        checkDomainFlowId.value = row.flow_id || 0;
                        checkDomainType.value = (row.query_type ||
                          "A") as LandscapeDnsRecordType;
                        showCheckDomainDrawer.value = true;
                      },
                    },
                    {
                      icon: () =>
                        h(NIcon, null, { default: () => h(SearchLocate) }),
                    },
                  ),
                default: () => t("metric.dns.tip.check_domain"),
              },
            ),
            h(
              RouterLink,
              {
                class: "domain-action geosite-link",
                to: {
                  name: "routes.geo-domain",
                  query: { domain: row.domain },
                },
                title: t("metric.dns.tip.lookup_geosite", {
                  domain: row.domain,
                }),
                "aria-label": t("metric.dns.tip.lookup_geosite", {
                  domain: row.domain,
                }),
              },
              {
                default: () =>
                  h(NIcon, { component: GlobeOutline, "aria-hidden": true }),
              },
            ),
          ],
        },
      );
    },
  },
  {
    title: t("metric.dns.col_type"),
    key: "query_type",
    width: 62,
    render(row) {
      return h("span", { class: "query-type" }, row.query_type);
    },
  },
  {
    title: t("metric.dns.col_src_ip"),
    key: "src_ip",
    width: 112,
    render(row) {
      return enrolledDeviceStore.GET_NAME_WITH_FALLBACK(
        formatIp(String(row.src_ip)),
      );
    },
  },
  {
    title: t("metric.dns.col_flow"),
    key: "flow_id",
    width: 120,
    render(row) {
      if (!row.flow_id || row.flow_id === 0) {
        return h(
          "span",
          { class: "default-flow" },
          t("metric.dns.tip.default_flow"),
        );
      }
      return h(FlowExhibit, { flow_id: row.flow_id });
    },
  },
  {
    title: t("metric.dns.col_resp_code"),
    key: "response_code",
    width: 116,
    render(row) {
      const code = String(row.response_code || "").toLowerCase();
      const isOk = code === "noerror" || code === "no error";
      return h(
        "span",
        { class: isOk ? "response-ok" : "response-error" },
        row.response_code,
      );
    },
  },
  {
    title: t("metric.dns.col_status"),
    key: "status",
    width: 92,
    render(row) {
      const statusMap: Record<string, { type: any; label: string }> = {
        local: { type: "success", label: t("metric.dns.status_local") },
        block: { type: "warning", label: t("metric.dns.status_block") },
        hit: { type: "info", label: t("metric.dns.status_hit").split(" (")[0] },
        nxdomain: { type: "default", label: t("metric.dns.status_nxdomain") },
        filter: { type: "warning", label: t("metric.dns.status_filter") },
        normal: { type: "default", label: t("metric.dns.status_normal") },
        error: { type: "error", label: t("metric.dns.status_error") },
      };
      const s = statusMap[row.status] || { type: "default", label: row.status };
      return h(
        NTag,
        {
          type: s.type,
          size: "small",
          bordered: false,
          round: true,
        },
        { default: () => s.label },
      );
    },
  },
  {
    title: t("metric.dns.col_duration"),
    key: "duration_ms",
    align: "right",
    width: 110,
    sorter: true,
    sortOrder:
      searchParams.sort_key === "duration"
        ? searchParams.sort_order === "asc"
          ? "ascend"
          : "descend"
        : false,
  },
  {
    title: t("metric.dns.col_answers"),
    key: "answers",
    width: 140,
    render(row) {
      const first = row.records[0];
      if (!first) return "—";
      const preview =
        row.records.find((r) => r.type === "A" || r.type === "AAAA") ?? first;
      const value = enrolledDeviceStore.GET_NAME_WITH_FALLBACK(
        formatIp(preview.value),
      );
      return h(
        "button",
        {
          class: "answer-preview",
          type: "button",
          "aria-haspopup": "dialog",
          "aria-label": t("metric.dns.show_answers", { domain: row.domain }),
          onClick: () => {
            selectedQuery.value = row;
            showAnswers.value = true;
          },
        },
        [
          h("span", { class: "answer-value" }, value),
          row.records.length > 1
            ? h("small", `+${row.records.length - 1}`)
            : null,
          h(NIcon, {
            component: ChevronForwardOutline,
            size: 13,
            "aria-hidden": true,
          }),
        ],
      );
    },
  },
]);

let requestId = 0;
const loadData = async (resetPage = false) => {
  if (resetPage) pagination.page = 1;
  if (activeTab.value === "dashboard") {
    return dashboardRef.value?.refresh();
  }

  const id = ++requestId;
  loading.value = true;
  try {
    const params: any = {
      limit: pagination.pageSize,
      offset: (pagination.page - 1) * pagination.pageSize,
      sort_key: searchParams.sort_key,
      sort_order: searchParams.sort_order,
    };

    if (searchParams.domain && searchParams.domain.trim()) {
      params.domain = searchParams.domain.trim();
    }
    if (searchParams.src_ip && searchParams.src_ip.trim()) {
      params.src_ip = searchParams.src_ip.trim();
    }
    if (searchParams.query_type) {
      params.query_type = searchParams.query_type;
    }
    if (searchParams.status) {
      params.status = searchParams.status;
    }
    if (
      searchParams.min_duration_ms !== null &&
      searchParams.min_duration_ms !== undefined
    ) {
      params.min_duration_ms = searchParams.min_duration_ms;
    }
    if (
      searchParams.max_duration_ms !== null &&
      searchParams.max_duration_ms !== undefined
    ) {
      params.max_duration_ms = searchParams.max_duration_ms;
    }
    if (flowId.value !== null) {
      params.flow_id = flowId.value;
    }

    const now = Date.now();
    params.start_time =
      searchParams.timeRange?.[0] || now - DEFAULT_TIME_WINDOW;
    params.end_time = searchParams.timeRange?.[1] || now;

    const res = await get_dns_history(params, { silent: true });
    if (id !== requestId) return;
    data.value = res.items.map((row, index) => ({
      ...row,
      rowIndex: params.offset + index,
      records: (row.answers ?? []).map(parseDnsAnswer),
    }));
    pagination.itemCount = res.total;
    logFailed.value = false;
  } catch (e) {
    if (id === requestId) logFailed.value = true;
    console.error(e);
  } finally {
    if (id === requestId) loading.value = false;
  }
};

const debouncedLoadData = useDebounceFn(() => {
  loadData(true);
}, 500);

watch(
  () => [
    searchParams.domain,
    searchParams.src_ip,
    searchParams.query_type,
    searchParams.status,
    searchParams.min_duration_ms,
    searchParams.max_duration_ms,
  ],
  () => debouncedLoadData(),
);

watch(
  () => [searchParams.timeRange, flowId.value],
  () => {
    // 仅在历史记录模式下触发 loadData
    // 仪表盘模式下，DNSDashboard 组件内部会自行执行其 timeRange 的监听逻辑
    if (activeTab.value === "history") {
      loadData(true);
    }
  },
);

const handleSorterChange = (sorter: any) => {
  if (!sorter || !sorter.order) {
    searchParams.sort_key = "time";
    searchParams.sort_order = "desc";
  } else {
    const keyMap: Record<string, string> = {
      report_time: "time",
      domain: "domain",
      duration_ms: "duration",
    };
    searchParams.sort_key = keyMap[sorter.columnKey] || "time";
    searchParams.sort_order = sorter.order === "ascend" ? "asc" : "desc";
  }
  loadData(true);
};

const shortcuts = {
  "20m": () => [Date.now() - 20 * 60 * 1000, Date.now()] as [number, number],
  "1h": () => [Date.now() - 60 * 60 * 1000, Date.now()] as [number, number],
  "12h": () =>
    [Date.now() - 12 * 60 * 60 * 1000, Date.now()] as [number, number],
  "24h": () =>
    [Date.now() - 24 * 60 * 60 * 1000, Date.now()] as [number, number],
};

const syncToNow = () => {
  if (searchParams.timeRange && searchParams.timeRange.length === 2) {
    const duration = searchParams.timeRange[1] - searchParams.timeRange[0];
    const now = Date.now();
    searchParams.timeRange = [now - duration, now];
  } else {
    searchParams.timeRange = [Date.now() - DEFAULT_TIME_WINDOW, Date.now()];
  }
  // 不再手动调用 loadData(true)
  // 1. 对于历史模式，上面的 searchParams.timeRange 变化会触发 watch
  // 2. 对于仪表盘模式，子组件的 props.timeRange 变化会触发其内部加载
};

watch(
  () => activeTab.value,
  (tab) => {
    if (tab === "dashboard") {
      dashboardRef.value?.refresh();
    } else {
      loadData(true);
    }
  },
);

const handleReset = () => {
  searchParams.domain = "";
  searchParams.src_ip = "";
  searchParams.query_type = null;
  searchParams.status = null;
  searchParams.min_duration_ms = null;
  searchParams.max_duration_ms = null;
  flowId.value = null;
  searchParams.timeRange = [Date.now() - DEFAULT_TIME_WINDOW, Date.now()];
  searchParams.sort_key = "time";
  searchParams.sort_order = "desc";
  loadData(true);
};
onMounted(() => loadData());
defineExpose({ refresh: () => loadData(), failed });
</script>

<template>
  <div class="dns-history">
    <div class="pg-switch" role="tablist">
      <label>
        <input
          type="radio"
          name="dns-history-view"
          value="history"
          :checked="activeTab === 'history'"
          @change="activeTab = 'history'"
        />
        {{ t("metric.dns.query_log") }}
      </label>
      <label>
        <input
          type="radio"
          name="dns-history-view"
          value="dashboard"
          :checked="activeTab === 'dashboard'"
          @change="activeTab = 'dashboard'"
        />
        {{ t("metric.dns.range_stats") }}
      </label>
    </div>

    <div v-if="activeTab === 'history'" class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="11" cy="11" r="6" />
              <path d="M16 16l4 4" />
            </svg>
          </span>
          <span class="k">{{ t("metric.dns.stat_matched") }}</span>
        </div>
        <div class="v">{{ pageStats.matched }}</div>
        <div class="f">{{ t("metric.dns.stat_matched_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="4" y="5" width="16" height="14" rx="2" />
              <path d="M4 10h16M9 5v14" />
            </svg>
          </span>
          <span class="k">{{ t("metric.dns.stat_page") }}</span>
        </div>
        <div class="v">{{ pageStats.page }}</div>
        <div class="f">{{ t("metric.dns.stat_page_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="warn">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 8v4l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("metric.dns.stat_avg") }}</span>
        </div>
        <div class="v">{{ pageStats.avgMs }}</div>
        <div class="f">{{ t("metric.dns.stat_avg_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12l4 4 10-10" />
            </svg>
          </span>
          <span class="k">{{ t("metric.dns.stat_hits") }}</span>
        </div>
        <div class="v">{{ pageStats.hits }}</div>
        <div class="f">{{ t("metric.dns.stat_hits_note") }}</div>
      </div>
    </div>

    <div class="dns-controls">
      <div class="history-toolbar">
        <div class="history-time">
          <n-date-picker
            v-model:value="searchParams.timeRange"
            class="history-dates"
            size="small"
            type="datetimerange"
            clearable
            :shortcuts="shortcuts"
            :placeholder="t('metric.dns.time_range')"
            :time-picker-props="{ timeZone: prefStore.timezone }"
          />
          <n-tooltip>
            <template #trigger>
              <n-button size="small" secondary @click="syncToNow">
                <template #icon
                  ><n-icon><TimeOutline /></n-icon
                ></template>
                {{ t("metric.dns.now") }}
              </n-button>
            </template>
            {{ t("metric.dns.sync_to_now_tip") }}
          </n-tooltip>
          <n-button size="small" quaternary @click="handleReset">
            <template #icon
              ><n-icon><RefreshOutline /></n-icon
            ></template>
            {{ t("metric.dns.reset") }}
          </n-button>
        </div>
      </div>
    </div>
    <div v-if="activeTab === 'history'" class="dns-bar dns-filters">
      <n-input
        v-model:value="searchParams.domain"
        class="dns-f dns-f--domain"
        :input-props="{ id: 'dns-domain' }"
        size="small"
        :placeholder="t('metric.dns.col_domain')"
        clearable
      >
        <template #prefix><n-icon :component="Search" /></template>
        <template #suffix>
          <n-tooltip
            ><template #trigger
              ><n-icon
                :component="HelpCircleOutline"
                tabindex="0"
                :aria-label="t('metric.dns.auto_search_tip')" /></template
            >{{ t("metric.dns.auto_search_tip") }}</n-tooltip
          >
        </template>
      </n-input>
      <n-input
        v-model:value="searchParams.src_ip"
        class="dns-f dns-f--ip"
        :input-props="{ id: 'dns-source-ip' }"
        size="small"
        :placeholder="t('metric.dns.col_src_ip')"
        clearable
      />
      <n-select
        v-model:value="searchParams.query_type"
        class="dns-f dns-f--type"
        :input-props="{ id: 'dns-query-type' }"
        size="small"
        :options="queryTypeOptions"
        :placeholder="t('metric.dns.all_types')"
        clearable
      />
      <n-select
        v-model:value="searchParams.status"
        class="dns-f dns-f--status"
        :input-props="{ id: 'dns-query-status' }"
        size="small"
        :options="statusOptions"
        :placeholder="t('metric.dns.all_status')"
        clearable
      />
      <div class="dns-f dns-f--dur duration-filter">
        <n-input-number
          v-model:value="searchParams.min_duration_ms"
          :input-props="{ 'aria-label': t('metric.dns.min_ms') }"
          size="small"
          :placeholder="t('metric.dns.min_ms')"
          clearable
          :min="0"
          :show-button="false"
        />
        <span aria-hidden="true">–</span>
        <n-input-number
          v-model:value="searchParams.max_duration_ms"
          :input-props="{ 'aria-label': t('metric.dns.max_ms') }"
          size="small"
          :placeholder="t('metric.dns.max_ms')"
          clearable
          :min="0"
          :show-button="false"
        />
      </div>
    </div>
    <n-card v-if="activeTab === 'history'" class="pg-card dns-card">
      <n-data-table
        table-layout="fixed"
        :scroll-x="1150"
        remote
        :columns="columns"
        :data="data"
        :loading="loading"
        :pagination="pagination"
        @update:sorter="handleSorterChange"
        size="small"
        :row-key="(row) => row.rowIndex"
        :bordered="false"
        :theme-overrides="{
          thPaddingSmall: '9px 12px',
          tdPaddingSmall: '7px 12px',
          paginationMargin: '0',
        }"
        class="dns-history-table"
      />
    </n-card>
    <DNSDashboard
      v-else
      ref="dashboardRef"
      :time-range="searchParams.timeRange"
      :flow-id="flowId"
    />
    <DnsAnswerDrawer
      v-if="selectedQuery"
      v-model:show="showAnswers"
      :query="selectedQuery"
    />
    <CheckDomainDrawer
      v-model:show="showCheckDomainDrawer"
      :initial-domain="checkDomainName"
      :flow_id="checkDomainFlowId"
      :initial-type="checkDomainType"
    />
  </div>
</template>

<style scoped>
.dns-history {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}
.dns-card,
.history-dates,
.dns-f {
  min-width: 0;
}
.dns-controls {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.history-toolbar,
.history-time {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  max-width: 100%;
}
.history-dates {
  width: 340px;
  max-width: 100%;
}
.dns-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 10px;
}
.dns-f--domain {
  width: 220px;
}
.dns-f--ip {
  width: 170px;
}
.dns-f--type,
.dns-f--status {
  width: 130px;
}
.dns-f--dur {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 220px;
}
.dns-f--dur > * {
  min-width: 0;
  flex: 1 1 0;
}
.dns-f--dur > span {
  flex: none;
  color: var(--hig-text3);
  font-size: 12px;
}
.dns-history-table {
  overflow: hidden;
  font-variant-numeric: tabular-nums;
}
.dns-history-table :deep(.n-data-table__pagination) {
  padding: 10px 20px;
}
.dns-history-table :deep(.n-pagination) {
  width: 100%;
  justify-content: flex-end;
  flex-wrap: wrap;
  row-gap: 6px;
}
.dns-history-table :deep(.n-pagination-prefix) {
  margin-right: auto;
  color: var(--hig-text3);
  font-size: 12px;
}
.dns-history-table :deep(.default-flow) {
  color: var(--hig-text3);
}
.dns-history-table :deep(.answer-preview) {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  padding: 2px 0;
  border: 0;
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  cursor: pointer;
}
.dns-history-table :deep(.answer-value) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dns-history-table :deep(.answer-preview small) {
  color: var(--hig-text3);
}
.dns-history-table :deep(.answer-preview:hover),
.dns-history-table :deep(.answer-preview:focus-visible) {
  color: var(--hig-accent);
}
.dns-history-table :deep(.query-type),
.dns-history-table :deep(.response-ok),
.dns-history-table :deep(.response-error) {
  font-size: 12px;
  font-weight: 500;
}
.dns-history-table :deep(.response-ok) {
  color: var(--hig-ok);
}
.dns-history-table :deep(.response-error) {
  color: var(--hig-err);
}
.dns-history-table :deep(.geosite-link) {
  flex: none;
  display: inline-grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  color: inherit;
}
.dns-history-table :deep(.geosite-link:hover),
.dns-history-table :deep(.geosite-link:focus-visible) {
  background: var(--hig-hover);
  color: var(--hig-accent);
}
@media (hover: hover) {
  .dns-history-table :deep(tr:not(:hover):not(:focus-within) .domain-action) {
    opacity: 0;
  }
}
@media (max-width: 1100px) {
  .dns-f--domain {
    width: 190px;
  }
}
@media (max-width: 860px) {
  .dns-filters .dns-f {
    width: calc(50% - 5px);
  }
  .dns-f--dur {
    width: 100%;
  }
}
@media (max-width: 560px) {
  .dns-filters .dns-f {
    width: 100%;
  }
  .history-dates {
    width: 100%;
  }
}
</style>
