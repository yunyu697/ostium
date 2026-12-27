<script setup lang="ts">
import { computed, ref } from "vue";
import { delete_dns_redirect } from "@/api/dns_rule/redirect";
import type { DNSRedirectRule } from "@landscape-router/types/api/schemas";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useI18n } from "vue-i18n";

const frontEndStore = useFrontEndStore();
const { t } = useI18n();
type Props = {
  rule: DNSRedirectRule;
};

const props = defineProps<Props>();
const emit = defineEmits(["refresh"]);

const show_edit_modal = ref(false);
const answerModeText = computed(() =>
  props.rule.answer_mode === "all_local_ips"
    ? t("dns.redirect_card.answer_mode_all_local_ips")
    : t("dns.redirect_card.answer_mode_static_ips"),
);
const blockMetadataQueriesText = computed(() =>
  props.rule.block_metadata_queries !== false
    ? t("dns.redirect_card.block_metadata_queries_on")
    : t("dns.redirect_card.block_metadata_queries_off"),
);
const title = computed(
  () => props.rule.name?.trim() || props.rule.remark || t("common.unnamed"),
);

async function del() {
  if (props.rule.id) {
    await delete_dns_redirect(props.rule.id);
    emit("refresh");
  }
}
</script>

<template>
  <article class="dsr-card">
    <header class="dsr-head">
      <span class="dsr-chip" :data-tone="rule.enable ? 'ok' : 'off'">
        {{
          rule.enable
            ? t("dns.redirect_card.state_on")
            : t("dns.redirect_card.state_off")
        }}
      </span>
      <span class="dsr-name" :title="title">{{ title }}</span>
      <button
        type="button"
        class="list-act is-muted"
        @click="show_edit_modal = true"
      >
        {{ t("common.edit") }}
      </button>
      <n-popconfirm @positive-click="del()">
        <template #trigger>
          <button type="button" class="list-act is-danger">
            {{ t("common.delete") }}
          </button>
        </template>
        {{ t("common.confirm_delete") }}
      </n-popconfirm>
    </header>

    <dl class="dsr-facts">
      <div class="dsr-fact">
        <dt>{{ t("dns.redirect_card.answer_mode") }}</dt>
        <dd>{{ answerModeText }}</dd>
      </div>
      <div class="dsr-fact">
        <dt>{{ t("dns.redirect_card.block_metadata_queries") }}</dt>
        <dd>{{ blockMetadataQueriesText }}</dd>
      </div>
      <div class="dsr-fact is-wide">
        <dt>{{ t("dns.redirect_card.apply_to") }}</dt>
        <dd class="dsr-tags">
          <span
            v-for="value in rule.apply_flows"
            :key="value"
            class="dsr-tag"
            >{{
              value === 0 ? t("dns.redirect_card.default_flow") : value
            }}</span
          >
          <span v-if="rule.apply_flows.length === 0">{{
            t("dns.redirect_card.all_flows")
          }}</span>
        </dd>
      </div>
      <div class="dsr-fact is-wide">
        <dt>{{ t("dns.redirect_card.response_info") }}</dt>
        <dd class="dsr-tags">
          <span v-if="rule.answer_mode === 'all_local_ips'">{{
            t("dns.redirect_card.response_all_local_ips")
          }}</span>
          <template v-else-if="rule.result_info.length > 0">
            <span
              v-for="value in rule.result_info"
              :key="value"
              class="dsr-tag mono"
              >{{ frontEndStore.MASK_INFO(value) }}</span
            >
          </template>
          <span v-else>{{ t("dns.redirect_card.response_block") }}</span>
        </dd>
      </div>
    </dl>

    <div class="dsr-match">
      <span class="dsr-label">{{ t("dns.rule_card.match_rules") }}</span>
      <div class="dsr-match__list">
        <RuleSourceExhibit
          v-for="(item, index) in rule.match_rules"
          :key="index"
          :source="item"
        >
        </RuleSourceExhibit>
      </div>
    </div>

    <div v-if="rule.name && rule.remark" class="dsr-remark">
      <span class="dsr-label">{{ t("common.remark") }}</span>
      <span class="dsr-remark__v">{{ rule.remark }}</span>
    </div>
  </article>
  <DnsRedirectEditModal
    @refresh="emit('refresh')"
    :rule_id="rule.id"
    v-model:show="show_edit_modal"
  >
  </DnsRedirectEditModal>
</template>

<style scoped>
/* 卡片型清单的对象卡：不套 n-card（砖套砖，多两道边、卡头 60 压不到 22 chip 档）。
 * 卡外墙是段体面板，卡自己只留 1px 线与 16 圆角。 */
.dsr-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  padding: 14px 16px;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 16px;
}

.dsr-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

/* 状态 chip 22 档（页头对象 chip 同档）：卡头最左一眼读启用与否。
 * 颜色只承担状态（C9）：启用走成功绿，停用走 idle 灰，不拿主色蓝当"启用"。 */
.dsr-chip {
  flex: 0 0 auto;
  height: 22px;
  padding: 0 8px;
  display: inline-flex;
  align-items: center;
  border-radius: 8px;
  font-size: 11.5px;
  line-height: 1;
  background: #e8f6ee;
  color: var(--v0-ok, #15803d);
}
.dsr-chip[data-tone="off"] {
  background: var(--v0-line2, #f1f4f8);
  color: var(--v0-mut, #6a7480);
}

.dsr-name {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 14.5px;
  font-weight: 600;
  line-height: 20px;
  color: var(--v0-txt, #161b23);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 事实清单单列：卡宽 383/365 时两列各 175，标签与值会连读成
 * 「回答模式 静态 IP 列表 元数据查询 已放行」，读者分不清哪个值属于哪个标签。 */
.dsr-facts {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 4px;
  margin: 0;
}

.dsr-fact {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}
.dsr-fact dt {
  flex: 0 0 68px;
  margin: 0;
  font-size: 11.5px;
  line-height: 18px;
  color: var(--v0-faint, #98a1ad);
}
.dsr-fact dd {
  margin: 0;
  min-width: 0;
  font-size: 12.5px;
  line-height: 18px;
  color: var(--v0-txt, #161b23);
  overflow-wrap: anywhere;
}
.dsr-fact.is-wide {
  grid-column: 1 / -1;
}

.dsr-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.dsr-tag {
  padding: 1px 8px;
  border-radius: 8px;
  background: var(--v0-line2, #f1f4f8);
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-txt, #161b23);
}
.mono {
  font-family: var(--font-mono);
}

.dsr-label {
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-faint, #98a1ad);
}

.dsr-match {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.dsr-match__list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  max-height: 96px;
  overflow-y: auto;
}

.dsr-remark {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  padding-top: 8px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
}
.dsr-remark__v {
  min-width: 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-mut, #6a7480);
  overflow-wrap: anywhere;
}
</style>
