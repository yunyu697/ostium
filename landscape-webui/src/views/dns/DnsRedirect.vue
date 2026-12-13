<script lang="ts" setup>
import { get_dns_redirects } from "@/api/dns_rule/redirect";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import type { DNSRedirectRule } from "@landscape-router/types/api/schemas";
import { computed, ref, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useFetchIntervalStore } from "@/stores/fetch_interval";

const redirect_rules = ref<DNSRedirectRule[]>([]);
const { t } = useI18n();
const fetchIntervalStore = useFetchIntervalStore();
const loading = ref(true);

async function refresh_rules() {
  loading.value = true;
  try {
    redirect_rules.value = await get_dns_redirects();
    fetchIntervalStore.last_update = Date.now();
  } catch {
    redirect_rules.value = [];
  } finally {
    loading.value = false;
  }
}

const stats = computed(() => {
  const list = redirect_rules.value;
  const enabled = list.filter((rule) => rule.enable).length;
  return {
    total: list.length,
    enabled,
    disabled: list.length - enabled,
    flow: list.filter((rule) => (rule.apply_flows?.length ?? 0) > 0).length,
  };
});

onMounted(refresh_rules);

const show_edit_modal = ref(false);
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("dns.redirect_page_title") }}</div>
        <div class="pg-lede">{{ t("dns.redirect_page_lede") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button :loading="loading" @click="refresh_rules">{{
          t("common.refresh")
        }}</n-button>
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
              <path d="M5 6h14M5 12h14M5 18h9" />
              <path d="M17 16l3 3-3 3" />
            </svg>
          </span>
          <span class="k">{{ t("dns.redirect_stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ t("dns.redirect_stat_total_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12l4 4 10-10" />
            </svg>
          </span>
          <span class="k">{{ t("dns.redirect_stat_enabled") }}</span>
        </div>
        <div class="v">{{ stats.enabled }}</div>
        <div class="f">{{ t("dns.redirect_stat_enabled_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M8 12h8" />
            </svg>
          </span>
          <span class="k">{{ t("dns.redirect_stat_disabled") }}</span>
        </div>
        <div class="v">{{ stats.disabled }}</div>
        <div class="f">{{ t("dns.redirect_stat_disabled_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 7h9a5 5 0 0 1 0 10H8" />
              <path d="M7 14l-3 3 3 3" />
            </svg>
          </span>
          <span class="k">{{ t("dns.redirect_stat_flow") }}</span>
        </div>
        <div class="v">{{ stats.flow }}</div>
        <div class="f">{{ t("dns.redirect_stat_flow_note") }}</div>
      </div>
    </div>

    <div class="pg-sec">
      <div class="pg-sec__head">
        {{ t("dns.redirect_section") }}
        <span class="pg-note">{{
          t("dns.redirect_count_note", { n: redirect_rules.length })
        }}</span>
      </div>
      <n-spin :show="loading" :description="t('common.loading')">
        <div v-if="redirect_rules.length > 0" class="pg-sec__grid">
          <DnsRedirectCard
            v-for="rule in redirect_rules"
            :key="rule.id"
            :rule="rule"
            @refresh="refresh_rules()"
          />
        </div>
        <div v-else-if="!loading" class="pg-sec__empty">
          <n-empty :description="t('dns.redirect_empty')" />
        </div>
      </n-spin>
    </div>

    <DnsRedirectEditModal
      :rule_id="null"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    >
    </DnsRedirectEditModal>
  </div>
</template>
