<script lang="ts" setup>
import { get_dns_upstreams } from "@/api/dns_rule/upstream";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import type { DnsUpstreamConfig } from "@landscape-router/types/api/schemas";
import { computed, ref, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useFetchIntervalStore } from "@/stores/fetch_interval";

const redirect_rules = ref<DnsUpstreamConfig[]>([]);
const { t } = useI18n();
const fetchIntervalStore = useFetchIntervalStore();
const loading = ref(true);

async function refresh_rules() {
  loading.value = true;
  try {
    redirect_rules.value = await get_dns_upstreams();
    fetchIntervalStore.last_update = Date.now();
  } catch {
    redirect_rules.value = [];
  } finally {
    loading.value = false;
  }
}

const stats = computed(() => {
  const list = redirect_rules.value;
  return {
    total: list.length,
    ips: list.reduce((sum, rule) => sum + (rule.ips?.length ?? 0), 0),
    check: list.filter((rule) => rule.enable_ip_validation).length,
    bind: list.filter((rule) => rule.bind_config).length,
  };
});

onMounted(refresh_rules);

const show_edit_modal = ref(false);
</script>
<template>
  <div class="pg-page dns-upstream-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("dns.upstream_page_title") }}</h1>
        <div class="pg-lede">{{ t("dns.upstream_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_rules" />
      <div class="pg-actions">
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <PageSubnav
      :items="[
        { label: t('dns.view_upstream'), name: 'routes.dns-upstream' },
        { label: t('dns.view_redirect'), name: 'routes.dns-redirect' },
      ]"
    />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path
                d="M3 12h18M12 3c3 3.4 3 14.6 0 18M12 3c-3 3.4-3 14.6 0 18"
              />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ t("dns.upstream_stat_total_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 7h16M4 12h16M4 17h10" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_ips") }}</span>
        </div>
        <div class="v">{{ stats.ips }}</div>
        <div class="f">{{ t("dns.upstream_stat_ips_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4l7 3v5c0 4-3 6.4-7 8-4-1.6-7-4-7-8V7z" />
              <path d="M9 12l2 2 4-4" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_check") }}</span>
        </div>
        <div class="v">{{ stats.check }}</div>
        <div class="f">{{ t("dns.upstream_stat_check_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M10 14l4-4" />
              <path d="M8 12l-2 2a3 3 0 0 0 4 4l2-2" />
              <path d="M16 12l2-2a3 3 0 0 0-4-4l-2 2" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_bind") }}</span>
        </div>
        <div class="v">{{ stats.bind }}</div>
        <div class="f">{{ t("dns.upstream_stat_bind_note") }}</div>
      </div>
    </div>

    <div class="pg-sec">
      <div class="pg-sec__head">
        {{ t("dns.upstream_section") }}
        <span class="pg-note">{{
          t("dns.upstream_count_note", { n: redirect_rules.length })
        }}</span>
      </div>
      <n-spin :show="loading" :description="t('common.loading')">
        <div v-if="redirect_rules.length > 0" class="pg-sec__grid">
          <DnsUpstreamCard
            v-for="rule in redirect_rules"
            :key="rule.id"
            :rule="rule"
            @refresh="refresh_rules()"
          />
        </div>
        <div v-else-if="!loading" class="pg-sec__empty">
          <n-empty :description="t('dns.upstream_empty')" />
        </div>
      </n-spin>
    </div>

    <UpstreamEditModal
      :rule_id="null"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    >
    </UpstreamEditModal>
  </div>
</template>

<style scoped>
.dns-upstream-page :deep(.pg-sec__grid) {
  grid-template-columns: minmax(0, 1fr);
}

.dns-upstream-page :deep(.upstream-card .n-card-content) {
  display: grid;
  grid-template-columns: minmax(180px, 0.9fr) minmax(0, 1.3fr) minmax(0, 1fr);
  align-items: start;
  gap: 14px 24px;
}

.dns-upstream-page :deep(.upstream-remark) {
  grid-column: 1 / -1;
  margin-top: 0;
}

@media (max-width: 760px) {
  .dns-upstream-page :deep(.upstream-card .n-card-content) {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
