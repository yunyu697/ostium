<script lang="ts" setup>
import { computed, onMounted, reactive, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NCard,
  NEmpty,
  NForm,
  NFormItem,
  NInput,
  NSelect,
  NSpin,
  NTag,
} from "naive-ui";
import type { ApiFlowConfig } from "@landscape-router/types/api/schemas";
import { getFlowRules } from "@landscape-router/types/api/flow-rules/flow-rules";

import {
  trace_rule_chain,
  type RuleTraceResponse,
  type RuleTraceStageName,
  type RuleTraceStatus,
  type RuleTraceVerdict,
} from "@/api/route/rule_trace";
import { get_all_wan_links } from "@/api/services/wan_link";
import { link_label, type WanLink } from "@/lib/wan/wan_link";
import {
  build_rule_trace_request,
  expected_flow_result,
  type ExpectedFlowResult,
  type RuleChainForm,
} from "@/lib/flow/rule_chain";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import { useFrontEndStore } from "@/stores/front_end_config";
import { errorText } from "@/lib/http/error";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";

type TagTone = "default" | "success" | "info" | "warning" | "error";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const enrolledDeviceStore = useEnrolledDeviceStore();
const frontEndStore = useFrontEndStore();

const loading = ref(false);
const result = ref<RuleTraceResponse | null>(null);
const requestError = ref("");
const formError = ref("");
const selectedDevice = ref<string | null>(null);
const flows = ref<ApiFlowConfig[]>([]);
const wanLinks = ref<WanLink[]>([]);
const context_loaded = ref(false);
const expectedFlowId = ref<number | null>(null);

const form = reactive<RuleChainForm>({
  direction: "lan_to_wan",
  src_mac: "",
  src_ipv4: "",
  src_ipv6: "",
  dst_domain: "",
  dst_ipv4: "",
  dst_ipv6: "",
  dst_port: "",
  protocol: "",
  wan_link_id: "",
});

const directionOptions = computed(() => [
  { label: t("rule_chain.direction_lan_wan"), value: "lan_to_wan" },
  { label: t("rule_chain.direction_wan_lan"), value: "wan_to_lan" },
]);

const protocolOptions = computed(() => [
  { label: t("rule_chain.protocol_any"), value: "" },
  { label: "TCP", value: "tcp" },
  { label: "UDP", value: "udp" },
  { label: "ICMP", value: "icmp" },
]);

const deviceOptions = computed(() =>
  enrolledDeviceStore.bindings
    .filter((item) => item.ipv4 || item.ipv6 || item.mac)
    .map((item) => ({
      label: `${enrolledDeviceStore.GET_DISPLAY_NAME(item.mac)} (${frontEndStore.MASK_INFO(
        item.ipv4 || item.ipv6 || item.mac,
      )})`,
      value: item.mac,
    })),
);

const wanLinkOptions = computed(() => [
  { label: t("rule_chain.wan_link_any"), value: "" },
  ...wanLinks.value.map((link) => ({
    label: link_label(wanLinks.value, link.id),
    value: link.id,
  })),
]);

const expectedFlow = computed(
  () =>
    flows.value.find((flow) => flow.flow_id === expectedFlowId.value) ?? null,
);

const expectedName = computed(() => {
  const flow = expectedFlow.value;
  if (!flow) return "";
  return flow.name?.trim() || flow.remark?.trim() || t("common.unnamed");
});

const expectedDisplay = computed(() =>
  expectedFlowId.value === null
    ? ""
    : `Flow ${expectedFlowId.value}${expectedName.value ? ` · ${frontEndStore.MASK_INFO(expectedName.value)}` : ""}`,
);

const expectedResult = computed<ExpectedFlowResult | null>(() => {
  if (!result.value || expectedFlowId.value === null) return null;
  if (expectedFlowId.value !== 0 && !expectedFlow.value) return "unknown";
  return expected_flow_result(result.value.stages, {
    id: expectedFlowId.value,
    name: expectedName.value,
  });
});

const expectedMessage = computed(() => {
  if (expectedFlowId.value === null || !expectedResult.value) return "";
  if (expectedFlowId.value === 0) {
    return expectedResult.value === "match"
      ? t("rule_chain.expected_flow_default_match")
      : t("rule_chain.expected_flow_default_miss");
  }
  if (expectedResult.value === "match") {
    return t("rule_chain.expected_flow_hit");
  }
  if (expectedResult.value === "unknown") {
    return t("rule_chain.expected_flow_unknown");
  }
  const flowStage = result.value?.stages.find(
    (stage) => stage.stage === "flow",
  );
  return t("rule_chain.expected_flow_miss", {
    actual: frontEndStore.MASK_INFO(flowStage?.rule_name || "—"),
    expected: frontEndStore.MASK_INFO(expectedName.value || "—"),
  });
});

const expectedTone = computed<TagTone>(() => {
  if (expectedResult.value === "match") return "success";
  if (expectedResult.value === "mismatch") return "warning";
  return "default";
});

function queryValue(value: unknown): string {
  if (Array.isArray(value)) return queryValue(value[0]);
  return typeof value === "string" ? value : "";
}

function applyRouteQuery() {
  const query = route.query;
  form.src_mac = queryValue(query.src_mac);
  form.src_ipv4 = queryValue(query.src_ipv4);
  form.src_ipv6 = queryValue(query.src_ipv6);
  form.dst_domain = queryValue(query.dst_domain);
  form.dst_ipv4 = queryValue(query.dst_ipv4);
  form.dst_ipv6 = queryValue(query.dst_ipv6);
  form.dst_port = queryValue(query.dst_port);
  form.protocol = queryValue(query.protocol);
  form.wan_link_id = queryValue(query.wan_link_id);
  if (queryValue(query.direction) === "wan_to_lan") {
    form.direction = "wan_to_lan";
  }
  const rawFlowId = queryValue(query.flow_id);
  const flowId = rawFlowId ? Number(rawFlowId) : Number.NaN;
  expectedFlowId.value = Number.isFinite(flowId) && flowId >= 0 ? flowId : null;
  selectedDevice.value =
    enrolledDeviceStore.bindings.find(
      (item) => item.mac.toLowerCase() === form.src_mac.toLowerCase(),
    )?.mac ?? null;
}

async function loadContext() {
  const results = await Promise.allSettled([
    enrolledDeviceStore.UPDATE_INFO(),
    getFlowRules(),
    get_all_wan_links(),
  ]);
  const flowResult = results[1];
  const linkResult = results[2];
  if (flowResult.status === "fulfilled") {
    flows.value = flowResult.value ?? [];
  }
  if (linkResult.status === "fulfilled") {
    wanLinks.value = linkResult.value ?? [];
  }
  context_loaded.value =
    flowResult.status === "fulfilled" && linkResult.status === "fulfilled";
  selectedDevice.value =
    enrolledDeviceStore.bindings.find(
      (item) => item.mac.toLowerCase() === form.src_mac.toLowerCase(),
    )?.mac ?? null;
}

function onDeviceSelect(mac: string | null) {
  selectedDevice.value = mac;
  if (!mac) {
    form.src_mac = "";
    form.src_ipv4 = "";
    form.src_ipv6 = "";
    return;
  }
  const device = enrolledDeviceStore.bindings.find((item) => item.mac === mac);
  if (!device) {
    selectedDevice.value = null;
    return;
  }
  form.src_mac = device.mac;
  form.src_ipv4 = device.ipv4 ?? "";
  form.src_ipv6 = device.ipv6 ?? "";
}

function resetForm() {
  form.src_mac = "";
  form.src_ipv4 = "";
  form.src_ipv6 = "";
  form.dst_domain = "";
  form.dst_ipv4 = "";
  form.dst_ipv6 = "";
  form.dst_port = "";
  form.protocol = "";
  form.wan_link_id = "";
  selectedDevice.value = null;
  result.value = null;
  requestError.value = "";
  formError.value = "";
}

/**
 * 本页失败文案要带一句域内默认（后端没给 message 时说「规则链读取失败」），
 * 取文案统一走 `errorText`，不再自己 `String()`。
 */
function failureText(err: unknown): string {
  const payload = err as { message?: string };
  if (payload?.message) return payload.message;
  const text = errorText(err);
  return !text || text === "[object Object]"
    ? t("rule_chain.error.request_failed")
    : text;
}

async function runTrace() {
  formError.value = "";
  requestError.value = "";
  const built = build_rule_trace_request(form);
  if (!built.ok) {
    formError.value = t(`rule_chain.error.${built.error}`);
    return;
  }

  loading.value = true;
  result.value = null;
  try {
    result.value = await trace_rule_chain(built.request);
  } catch (err) {
    requestError.value = failureText(err);
  } finally {
    loading.value = false;
  }
}

function onDirectionChange(value: string) {
  form.direction = value === "wan_to_lan" ? "wan_to_lan" : "lan_to_wan";
  if (form.direction === "lan_to_wan") {
    form.wan_link_id = "";
  }
}

function statusType(status: RuleTraceStatus): TagTone {
  switch (status) {
    case "matched":
      return "info";
    case "passed":
      return "success";
    case "blocked":
      return "error";
    case "missing":
    case "unknown":
      return "warning";
    default:
      return "default";
  }
}

function statusLabel(status: RuleTraceStatus): string {
  return t(`rule_chain.status_${status}`);
}

function verdictType(verdict: RuleTraceVerdict): TagTone {
  switch (verdict) {
    case "allow":
      return "success";
    case "block":
      return "error";
    case "proxy":
    case "local":
      return "info";
    default:
      return "warning";
  }
}

function verdictLabel(verdict: RuleTraceVerdict): string {
  return t(`rule_chain.verdict_${verdict}`);
}

function stageLabel(stage: RuleTraceStageName): string {
  return t(`rule_chain.stage_${stage}`);
}

const anchor_steps = computed(() => {
  const stages: RuleTraceStageName[] =
    form.direction === "wan_to_lan"
      ? ["firewall", "nat"]
      : ["flow", "egress", "firewall", "nat", "dns", "proxy"];
  return stages.map((stage) => ({ label: stageLabel(stage) }));
});

const anchor_effective = computed(() => {
  if (loading.value) return t("rule_chain.anchor_effective_loading");
  if (result.value) {
    return t("rule_chain.anchor_effective_traced", {
      verdict: verdictLabel(result.value.final_verdict.verdict),
      stages: result.value.stages.length,
    });
  }
  if (!context_loaded.value) return t("rule_chain.anchor_effective_unknown");
  return t("rule_chain.anchor_effective_idle", {
    flows: flows.value.length,
    links: wanLinks.value.length,
  });
});

onMounted(async () => {
  applyRouteQuery();
  await loadContext();
});
</script>

<template>
  <div class="pg-page rc-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("rule_chain.title") }}</h1>
        <div class="pg-lede">{{ t("rule_chain.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button :disabled="loading" @click="resetForm">
          {{ t("rule_chain.reset") }}
        </n-button>
        <n-button type="primary" :loading="loading" @click="runTrace">
          {{ t("rule_chain.query") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('rule_chain.anchor_what')"
      :layer="t('rule_chain.anchor_layer')"
      :impact="t('rule_chain.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-card class="m3-detail-card rc-card">
      <template #header>
        <div class="rc-card-title">
          <strong>{{ t("rule_chain.form_title") }}</strong>
          <span class="rc-card-hint">{{ t("rule_chain.form_hint") }}</span>
        </div>
      </template>

      <div v-if="expectedFlowId !== null" class="rc-context">
        <n-tag size="small" type="info" :bordered="false" class="rc-flow-tag">
          {{ t("rule_chain.expected_flow") }} · {{ expectedDisplay }}
        </n-tag>
      </div>

      <n-alert v-if="formError" type="error" class="rc-form-error">
        {{ formError }}
      </n-alert>

      <n-form
        class="rc-form"
        label-placement="left"
        label-width="160"
        :show-feedback="false"
      >
        <div class="rc-form-grid">
          <n-form-item class="rc-span-2" :label="t('rule_chain.direction')">
            <n-select
              :value="form.direction"
              :options="directionOptions"
              @update:value="onDirectionChange"
            />
          </n-form-item>

          <div class="rc-section rc-span-2">
            <span>{{ t("rule_chain.source_title") }}</span>
            <small>{{ t("rule_chain.at_least_one") }}</small>
          </div>

          <n-form-item class="rc-span-2" :label="t('rule_chain.src_device')">
            <n-select
              :value="selectedDevice"
              :options="deviceOptions"
              clearable
              filterable
              :placeholder="t('rule_chain.src_device_placeholder')"
              @update:value="onDeviceSelect"
            />
          </n-form-item>

          <n-form-item :label="t('rule_chain.src_mac')">
            <n-input
              v-model:value="form.src_mac"
              placeholder="bc:24:11:de:6f:30"
            />
          </n-form-item>
          <n-form-item :label="t('rule_chain.src_ipv4')">
            <n-input v-model:value="form.src_ipv4" placeholder="192.168.5.35" />
          </n-form-item>
          <n-form-item :label="t('rule_chain.src_ipv6')">
            <n-input v-model:value="form.src_ipv6" placeholder="2001:db8::1" />
          </n-form-item>

          <div class="rc-section rc-span-2">
            <span>{{ t("rule_chain.dest_title") }}</span>
            <small>{{ t("rule_chain.at_least_one") }}</small>
          </div>

          <n-form-item :label="t('rule_chain.dst_domain')">
            <n-input
              v-model:value="form.dst_domain"
              placeholder="example.com"
            />
          </n-form-item>
          <n-form-item :label="t('rule_chain.dst_ipv4')">
            <n-input v-model:value="form.dst_ipv4" placeholder="203.0.113.9" />
          </n-form-item>
          <n-form-item :label="t('rule_chain.dst_ipv6')">
            <n-input v-model:value="form.dst_ipv6" placeholder="2001:db8::2" />
          </n-form-item>
          <n-form-item :label="t('rule_chain.dst_port')">
            <n-input
              v-model:value="form.dst_port"
              inputmode="numeric"
              :placeholder="t('rule_chain.dst_port_placeholder')"
            />
          </n-form-item>
          <n-form-item :label="t('rule_chain.protocol')">
            <n-select
              v-model:value="form.protocol"
              :options="protocolOptions"
            />
          </n-form-item>

          <n-form-item
            v-if="form.direction === 'wan_to_lan'"
            class="rc-span-2"
            :label="t('rule_chain.wan_link')"
          >
            <n-select
              v-model:value="form.wan_link_id"
              :options="wanLinkOptions"
            />
          </n-form-item>
        </div>
      </n-form>
    </n-card>

    <n-card class="m3-detail-card rc-card">
      <template #header>
        <div class="rc-card-title">
          <strong>{{ t("rule_chain.result_title") }}</strong>
          <span v-if="loading" class="rc-card-hint">
            {{ t("rule_chain.querying") }}
          </span>
        </div>
      </template>
      <template #header-extra>
        <n-tag
          v-if="result"
          size="small"
          :bordered="false"
          :type="result.direction === 'wan_to_lan' ? 'warning' : 'info'"
        >
          {{
            result.direction === "wan_to_lan"
              ? t("rule_chain.direction_wan_lan")
              : t("rule_chain.direction_lan_wan")
          }}
        </n-tag>
      </template>

      <div class="rc-result-body">
        <div v-if="loading" class="rc-state">
          <n-spin size="small" />
          <span>{{ t("rule_chain.querying") }}</span>
        </div>

        <n-alert v-else-if="requestError" type="error" class="rc-state-alert">
          <span>{{ requestError }}</span>
          <button
            type="button"
            class="list-act"
            :disabled="loading"
            @click="runTrace()"
          >
            {{ t("common.retry") }}
          </button>
        </n-alert>

        <div v-else-if="!result" class="rc-state">
          <n-empty class="rc-empty">
            <template #default>
              <div class="rc-empty-title">
                {{ t("rule_chain.result_empty_title") }}
              </div>
              <div class="rc-empty-desc">
                {{ t("rule_chain.result_empty_desc") }}
              </div>
            </template>
            <template #extra>
              <button type="button" class="list-act" @click="runTrace">
                {{ t("rule_chain.query") }}
              </button>
            </template>
          </n-empty>
        </div>

        <template v-else>
          <n-alert
            v-if="expectedMessage"
            :type="expectedTone === 'success' ? 'success' : 'warning'"
            class="rc-expected-alert"
          >
            {{ expectedMessage }}
          </n-alert>

          <div class="rc-verdict">
            <div class="rc-verdict-main">
              <span class="rc-verdict-label">{{
                t("rule_chain.final_title")
              }}</span>
              <n-tag
                size="small"
                :bordered="false"
                :type="verdictType(result.final_verdict.verdict)"
              >
                {{ verdictLabel(result.final_verdict.verdict) }}
              </n-tag>
            </div>
            <p class="rc-verdict-summary">{{ result.final_verdict.summary }}</p>
            <div class="rc-meta">
              <span v-if="result.final_verdict.egress" class="rc-meta-item">
                <small>{{ t("rule_chain.egress") }}</small>
                <strong>{{ result.final_verdict.egress }}</strong>
              </span>
              <span v-if="result.final_verdict.blocked_by" class="rc-meta-item">
                <small>{{ t("rule_chain.blocked_by") }}</small>
                <strong>{{ result.final_verdict.blocked_by }}</strong>
              </span>
            </div>
          </div>

          <n-alert
            v-if="result.final_verdict.unknown_reasons.length"
            type="warning"
            class="rc-expected-alert"
          >
            <strong>{{ t("rule_chain.unknown_reasons") }}</strong>
            <ul class="rc-list">
              <li
                v-for="item in result.final_verdict.unknown_reasons"
                :key="item"
              >
                {{ item }}
              </li>
            </ul>
          </n-alert>

          <div class="rc-stages-head">
            {{ t("rule_chain.stages_title") }}
          </div>
          <div class="rc-stages">
            <div
              v-for="(stage, index) in result.stages"
              :key="stage.stage"
              class="rc-stage"
              :data-status="stage.status"
            >
              <span class="rc-stage-index">{{ index + 1 }}</span>
              <div class="rc-stage-main">
                <div class="rc-stage-head">
                  <strong>{{ stageLabel(stage.stage) }}</strong>
                  <n-tag
                    size="small"
                    :bordered="false"
                    :type="statusType(stage.status)"
                  >
                    {{ statusLabel(stage.status) }}
                  </n-tag>
                  <span v-if="stage.rule_name" class="rc-rule-name">
                    {{ t("rule_chain.rule_name") }} · {{ stage.rule_name }}
                  </span>
                </div>
                <p class="rc-stage-summary">{{ stage.summary }}</p>
                <div v-if="stage.details.length" class="rc-facts">
                  <span
                    v-for="item in stage.details"
                    :key="`${item.label}:${item.value}`"
                    class="rc-fact"
                  >
                    <small>{{ item.label }}</small>
                    <strong>{{ item.value }}</strong>
                  </span>
                </div>
              </div>
            </div>
          </div>

          <n-alert
            v-if="result.hints.length"
            type="info"
            class="rc-expected-alert"
          >
            <strong>{{ t("rule_chain.hints") }}</strong>
            <ul class="rc-list">
              <li v-for="item in result.hints" :key="item">{{ item }}</li>
            </ul>
          </n-alert>

          <p class="rc-note">{{ t("rule_chain.read_only_note") }}</p>
        </template>
      </div>
    </n-card>
  </div>
</template>

<style scoped>
.rc-card {
  /* m3-detail-card 默认 height:100%，单卡页面用它铺满；本页两张卡叠放，
     不覆盖会让每张卡都撑成一屏高，页尾出现几百像素空白。 */
  height: auto;
}

.rc-card-title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 12px;
  min-width: 0;
}

.rc-card-title strong {
  font-size: 16px;
  line-height: 24px;
  font-weight: 600;
}

.rc-card-hint {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.rc-form {
  --rc-label-w: 160px;
}

.rc-form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  column-gap: 24px;
  row-gap: 0;
  align-items: start;
}

.rc-span-2 {
  grid-column: 1 / -1;
}

.rc-section {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin: 4px 0 12px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}

.rc-section:first-child {
  margin-top: 0;
  padding-top: 0;
  border-top: 0;
}

.rc-section span {
  font-size: 15px;
  line-height: 22px;
  font-weight: 600;
}

.rc-section small {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.rc-form :deep(.n-form-item) {
  grid-template-columns: var(--rc-label-w) minmax(0, 1fr) !important;
  margin-bottom: 12px;
}

.rc-form :deep(.n-form-item-label) {
  grid-column: 1;
  width: var(--rc-label-w) !important;
  padding: 0 12px 0 0;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text2);
  text-align: right;
}

.rc-form :deep(.n-form-item-blank) {
  grid-column: 2;
  min-height: 32px;
}

.rc-form :deep(.n-input),
.rc-form :deep(.n-select) {
  width: 100%;
  max-width: 520px;
}

.rc-context {
  display: flex;
  flex-wrap: wrap;
  margin-bottom: 12px;
}

.rc-flow-tag {
  max-width: 100%;
  height: auto;
  padding: 4px 8px;
  line-height: 18px;
  white-space: normal;
  overflow-wrap: anywhere;
}

.rc-form-error,
.rc-expected-alert {
  margin-bottom: 16px;
}

.rc-result-body {
  min-height: 240px;
}

.rc-state {
  min-height: 208px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  color: var(--hig-text3);
  text-align: center;
}

.rc-empty {
  max-width: 420px;
}

.rc-empty-title {
  font-size: 16px;
  line-height: 24px;
  color: var(--hig-text2);
}

.rc-empty-desc {
  max-width: 420px;
  margin-top: 4px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.rc-state-alert {
  min-height: 208px;
  display: flex;
  align-items: center;
  overflow-wrap: anywhere;
}

.rc-verdict {
  padding: 16px;
  border-radius: 10px;
  background: var(--hig-subtle);
}

.rc-verdict-main {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.rc-verdict-label {
  font-size: 15px;
  line-height: 22px;
  font-weight: 600;
}

.rc-verdict-summary {
  margin: 8px 0 0;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text);
  overflow-wrap: anywhere;
}

.rc-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 12px;
}

.rc-meta-item,
.rc-fact {
  display: inline-flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  padding: 4px 8px;
  border-radius: 8px;
  background: var(--hig-card);
}

.rc-meta-item small,
.rc-fact small {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
  white-space: nowrap;
}

.rc-meta-item strong,
.rc-fact strong {
  font-size: 12px;
  line-height: 18px;
  font-weight: 500;
  color: var(--hig-text);
  overflow-wrap: anywhere;
}

.rc-stages-head {
  margin: 20px 0 8px;
  font-size: 15px;
  line-height: 22px;
  font-weight: 600;
}

.rc-stages {
  border-top: 1px solid var(--hig-separator);
}

.rc-stage {
  display: grid;
  grid-template-columns: 28px minmax(0, 1fr);
  gap: 12px;
  padding: 14px 0;
  border-bottom: 1px solid var(--hig-separator);
}

.rc-stage-index {
  width: 28px;
  height: 28px;
  border-radius: 999px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--hig-subtle);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.rc-stage-main {
  min-width: 0;
}

.rc-stage-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.rc-stage-head strong {
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
}

.rc-rule-name {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
  overflow-wrap: anywhere;
}

.rc-stage-summary {
  margin: 4px 0 0;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text2);
  overflow-wrap: anywhere;
}

.rc-facts {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: 8px;
  margin-top: 8px;
}

.rc-fact {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
}

.rc-list {
  margin: 4px 0 0;
  padding-left: 18px;
}

.rc-list li {
  font-size: 12px;
  line-height: 18px;
  overflow-wrap: anywhere;
}

.rc-note {
  margin: 16px 0 0;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

@media (max-width: 900px) {
  .rc-form-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .rc-span-2 {
    grid-column: auto;
  }
}

@media (max-width: 640px) {
  .rc-form :deep(.n-form-item) {
    display: flex !important;
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
  }

  .rc-form :deep(.n-form-item-label) {
    width: auto !important;
    min-height: 20px !important;
    padding: 0 !important;
    text-align: left;
  }

  .rc-form :deep(.n-form-item-blank) {
    width: 100%;
  }

  .rc-stage {
    grid-template-columns: 24px minmax(0, 1fr);
    gap: 8px;
  }

  .rc-stage-index {
    width: 24px;
    height: 24px;
  }

  .rc-facts {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
