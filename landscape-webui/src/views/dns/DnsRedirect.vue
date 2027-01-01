<script lang="ts" setup>
import { get_dns_redirects } from "@/api/dns_rule/redirect";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import type { DNSRedirectRule } from "@landscape-router/types/api/schemas";
import { computed, ref, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useFetchIntervalStore } from "@/stores/fetch_interval";
import { useQueryState } from "@/composables/useQueryState";

const redirect_rules = ref<DNSRedirectRule[]>([]);
const { t } = useI18n();
const fetchIntervalStore = useFetchIntervalStore();
const loading = ref(true);
const load_error = ref(false);
const show_edit_modal = ref(false);

/* 段头按状态收窄（C25）：计数取未叠加筛选的全量，0 条的项照样显示。 */
type RuleFilter = "all" | "on" | "off";
const filter = useQueryState<RuleFilter>("filter", "all", ["all", "on", "off"]);

async function refresh_rules() {
  loading.value = true;
  load_error.value = false;
  try {
    redirect_rules.value = await get_dns_redirects();
    fetchIntervalStore.last_update = Date.now();
  } catch {
    redirect_rules.value = [];
    load_error.value = true;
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

const anchor_steps = computed(() => [
  { label: t("dns.redirect_anchor_step_client") },
  { label: t("dns.redirect_anchor_step_redirect"), active: true },
  { label: t("dns.redirect_anchor_step_upstream") },
]);

const anchor_effective = computed(() => {
  if (loading.value) return t("dns.redirect_anchor_loading");
  if (load_error.value) return t("dns.redirect_anchor_unknown");
  return t("dns.redirect_anchor_effective", {
    total: stats.value.total,
    enabled: stats.value.enabled,
    flow: stats.value.flow,
  });
});

const visible_rules = computed(() => {
  const list = redirect_rules.value;
  if (filter.value === "on") return list.filter((rule) => rule.enable);
  if (filter.value === "off") return list.filter((rule) => !rule.enable);
  return list;
});

onMounted(refresh_rules);
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("dns.redirect_page_title") }}</h1>
        <div class="pg-lede">{{ t("dns.redirect_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_rules" />
      <div class="pg-actions">
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('dns.redirect_anchor_what')"
      :layer="t('dns.redirect_anchor_layer')"
      :impact="t('dns.redirect_anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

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

    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("dns.redirect_section") }}
        <div class="list-chips" role="tablist">
          <button
            type="button"
            class="list-chip"
            :class="{ 'is-on': filter === 'all' }"
            role="tab"
            :aria-selected="filter === 'all'"
            @click="filter = 'all'"
          >
            {{ t("dns.redirect_chip_all")
            }}<span class="list-chip__n">{{ stats.total }}</span>
          </button>
          <button
            type="button"
            class="list-chip"
            :class="{ 'is-on': filter === 'on' }"
            role="tab"
            :aria-selected="filter === 'on'"
            @click="filter = 'on'"
          >
            {{ t("dns.redirect_chip_on")
            }}<span class="list-chip__n">{{ stats.enabled }}</span>
          </button>
          <button
            type="button"
            class="list-chip"
            :class="{ 'is-on': filter === 'off' }"
            role="tab"
            :aria-selected="filter === 'off'"
            @click="filter = 'off'"
          >
            {{ t("dns.redirect_chip_off")
            }}<span class="list-chip__n">{{ stats.disabled }}</span>
          </button>
        </div>
        <span class="pg-note">{{
          t("dns.redirect_count_note", { n: redirect_rules.length })
        }}</span>
      </div>
      <div class="pg-sec__body">
        <n-spin :show="loading" :description="t('common.loading')">
          <div v-if="visible_rules.length > 0" class="dsr-grid">
            <DnsRedirectCard
              v-for="rule in visible_rules"
              :key="rule.id"
              :rule="rule"
              @refresh="refresh_rules()"
            />
          </div>
          <div v-else-if="!loading" class="dsr-empty">
            <span class="dsr-empty__t">{{
              t("dns.redirect_empty_title")
            }}</span>
            <span class="dsr-empty__h">{{ t("dns.redirect_empty_hint") }}</span>
            <button
              type="button"
              class="list-act"
              @click="show_edit_modal = true"
            >
              {{ t("dns.redirect_empty_action") }}
            </button>
          </div>
        </n-spin>
      </div>
    </section>

    <DnsRedirectEditModal
      :rule_id="null"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    >
    </DnsRedirectEditModal>
  </div>
</template>

<style scoped>
/* 卡片墙：列数由容器决定（2560 里 1600 → 4 列、1440 里 1152 → 3 列），不写死列数。 */
.dsr-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(360px, 1fr));
  gap: 12px;
}

/* 空态三段式：一句现状 + 一句怎么用 + 一个出口，不画插画。 */
.dsr-empty {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding: 28px 4px;
}
.dsr-empty__t {
  font-size: 14.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
}
.dsr-empty__h {
  max-width: 560px;
  font-size: 12.5px;
  line-height: 18px;
  color: var(--v0-mut, #6a7480);
}
</style>
