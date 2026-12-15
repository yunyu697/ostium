<script setup lang="ts">
import { ref } from "vue";
import { useRouter } from "vue-router";
import { ModelBuilder } from "@vicons/carbon";
import DnsRuleDrawer from "@/components/dns/DnsRuleDrawer.vue";
import RouteTraceDrawer from "@/components/flow/RouteTraceDrawer.vue";
import { reset_cache } from "@/api/route/cache";
import { useI18n } from "vue-i18n";

const emit = defineEmits(["create-flow"]);
const { t } = useI18n();
const router = useRouter();

const show_dns_rule = ref(false);
const show_ip_rule = ref(false);
const show_route_trace = ref(false);

async function create_flow() {
  emit("create-flow");
}

async function clear_route_cache() {
  reset_cache();
}
</script>

<template>
  <n-card
    style="min-height: 224px"
    size="small"
    :title="t('flow.default_card.title')"
    :hoverable="true"
  >
    <template #header-extra>
      <n-flex>
        <n-button secondary @click="show_dns_rule = true" size="small">
          DNS
        </n-button>
        <n-button secondary @click="show_ip_rule = true" size="small">
          {{ t("flow.default_card.target_ip") }}
        </n-button>
      </n-flex>
    </template>

    <n-empty>
      <n-flex vertical align="center">
        <n-flex>{{ t("flow.default_card.unmatched_traffic") }}</n-flex>
        <n-flex>{{ t("flow.default_card.process_by_default") }}</n-flex>
      </n-flex>

      <template #icon>
        <n-icon>
          <ModelBuilder />
        </n-icon>
      </template>
      <template #extra>
        <n-flex class="default-actions">
          <n-button type="primary" @click="router.push('/flow/0')" size="small">
            {{ t("flow.default_card.detail") }}
          </n-button>
          <n-button @click="create_flow" size="small">
            {{ t("flow.default_card.create_new") }}
          </n-button>
          <n-button @click="clear_route_cache" size="small">
            {{ t("flow.default_card.clear_route_cache") }}
          </n-button>
          <n-button @click="show_route_trace = true" size="small">
            {{ t("flow.default_card.trace") }}
          </n-button>
        </n-flex>
      </template>
    </n-empty>

    <DnsRuleDrawer v-model:show="show_dns_rule" :flow_id="0"> </DnsRuleDrawer>
    <WanIpRuleDrawer v-model:show="show_ip_rule" :flow_id="0" />
    <RouteTraceDrawer v-model:show="show_route_trace" />
  </n-card>
</template>

<style scoped>
:deep(.n-card-header__main) {
  min-width: 0;
}
:deep(.n-card-header__extra) {
  margin-left: auto;
}
.default-actions {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  width: 100%;
}
.default-actions :deep(.n-button) {
  width: 100%;
}
</style>
