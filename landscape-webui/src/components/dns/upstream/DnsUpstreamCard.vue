<script setup lang="ts">
import { computed, ref } from "vue";
import type { DnsUpstreamConfig } from "@landscape-router/types/api/schemas";
import { upstream_mode_exhibit_name, UPSTREAM_OPTIONS } from "@/lib/dns";
import { delete_dns_upstream } from "@/api/dns_rule/upstream";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useI18n } from "vue-i18n";

const frontEndStore = useFrontEndStore();
const { t } = useI18n();
type Props = {
  rule: DnsUpstreamConfig;
  show_action?: boolean;
};

const props = withDefaults(defineProps<Props>(), {
  show_action: true,
});
const emit = defineEmits(["refresh"]);

const show_edit_modal = ref(false);
async function del() {
  if (props.rule.id) {
    await delete_dns_upstream(props.rule.id);
    emit("refresh");
  }
}

const domain = computed(() => {
  if (props.rule.mode.t === "plaintext") {
    return t("dns.upstream_card.no_config");
  } else if (props.rule.mode.t === "https") {
    let url = props.rule.mode.http_endpoint ?? "/dns-query";
    return frontEndStore.MASK_INFO(`${props.rule.mode.domain}${url}`);
  } else {
    return frontEndStore.MASK_INFO(props.rule.mode.domain);
  }
});
const effective_port = computed(() => {
  if (props.rule.port != null) return props.rule.port;
  return UPSTREAM_OPTIONS.find((option) => option.value === props.rule.mode.t)
    ?.defaultPort;
});
const title = computed(
  () => props.rule.name?.trim() || props.rule.remark || t("common.unnamed"),
);
</script>

<template>
  <n-card size="small" class="upstream-card">
    <template #header>
      <n-ellipsis>
        {{ title }}
      </n-ellipsis>
    </template>

    <template v-if="show_action" #header-extra>
      <n-flex>
        <n-button
          size="small"
          type="warning"
          secondary
          @click="show_edit_modal = true"
        >
          {{ t("dns.upstream_card.edit") }}
        </n-button>

        <n-popconfirm @positive-click="del()">
          <template #trigger>
            <n-button size="small" type="error" secondary @click="">
              {{ t("dns.upstream_card.delete") }}
            </n-button>
          </template>
          {{ t("dns.upstream_card.confirm_delete") }}
        </n-popconfirm>
      </n-flex>
    </template>

    <div class="upstream-summary">
      <div class="summary-cell">
        <div class="cell-label">
          {{ t("dns.upstream_card.request_mode") }}
        </div>
        <div class="cell-value">
          {{ upstream_mode_exhibit_name(rule.mode.t) }}
        </div>
      </div>
      <div class="summary-cell">
        <div class="cell-label">
          {{ t("dns.upstream_card.request_port") }}
        </div>
        <div class="cell-value mono">
          {{ frontEndStore.MASK_INFO(effective_port?.toString()) }}
        </div>
      </div>
    </div>

    <div class="upstream-field">
      <div class="field-label">{{ t("dns.upstream_card.domain_addr") }}</div>
      <div class="field-value mono">{{ domain }}</div>
    </div>

    <div class="upstream-field">
      <div class="field-label">{{ t("dns.upstream_card.upstream_ip") }}</div>
      <div class="ip-list">
        <span v-for="ip in rule.ips" :key="ip" class="ip-chip">
          {{ frontEndStore.MASK_INFO(ip) }}
        </span>
      </div>
    </div>

    <div v-if="rule.name && rule.remark" class="upstream-remark">
      <div class="field-label">{{ t("common.remark") }}</div>
      <div class="field-value">{{ rule.remark }}</div>
    </div>
  </n-card>
  <UpstreamEditModal
    @refresh="emit('refresh')"
    :rule_id="rule.id"
    v-model:show="show_edit_modal"
  >
  </UpstreamEditModal>
</template>

<style scoped>
.upstream-card {
  flex: 1;
  height: 100%;
}

.upstream-card :deep(.n-card-content) {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.upstream-summary {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 24px;
}

.summary-cell {
  min-width: 0;
}

.cell-label,
.field-label {
  margin-bottom: 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.cell-value {
  font-size: 18px;
  font-weight: 500;
  line-height: 1.2;
}

.field-value {
  font-size: 14px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.mono {
  font-family: var(--font-mono);
}

.ip-list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
}

.ip-chip {
  font-family: var(--font-mono);
  font-size: 13px;
  color: var(--hig-text);
}

.upstream-remark {
  margin-top: auto;
  padding-top: 2px;
}
</style>
