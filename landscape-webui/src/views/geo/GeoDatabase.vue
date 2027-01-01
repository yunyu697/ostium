<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { geoDatabases, type GeoKind } from "@/api/geo";
import { useGeoCachePage } from "@/composables/useGeoCachePage";
import { useMobileLayout } from "@/composables/useMobileLayout";
import GeoRuleDetails from "@/components/geo/GeoRuleDetails.vue";

const { kind } = defineProps<{ kind: GeoKind }>();

const { t } = useI18n();
const mobile = useMobileLayout();
const {
  filter,
  rules,
  lookupValue,
  lookupKeys,
  matchedValues,
  loading,
  failed,
  refresh,
  applyFilter,
  detailKey,
  showDetail,
  openDetail,
  closeDetail,
} = useGeoCachePage(kind);

const lookupInput = ref("");
watch(
  lookupValue,
  (value) => {
    lookupInput.value = value;
  },
  { immediate: true },
);
const selectedId = computed(() =>
  showDetail.value && detailKey.value
    ? JSON.stringify([detailKey.value.name, detailKey.value.key])
    : undefined,
);
const rows = computed(() =>
  rules.value.map((entry) => ({
    key: JSON.stringify([entry.name, entry.key]),
    entry,
  })),
);
function setLookup(value: string) {
  lookupInput.value = value;
  if (lookupValue.value === value) return refresh();
  return applyFilter(value);
}
function submitLookup() {
  const raw = lookupInput.value.trim();
  if (kind === "ip" || !raw) return setLookup(raw);
  const host = raw
    .replace(/^[a-z][a-z\d+.-]*:\/\//i, "")
    .split(/[/?#]/)[0]
    .replace(/:\d+$/, "")
    .trim()
    .toLowerCase();
  if (host) return setLookup(host);
}

const refreshingCache = ref(false);
async function refreshCache() {
  refreshingCache.value = true;
  try {
    await geoDatabases[kind].refresh();
    await refresh();
  } finally {
    refreshingCache.value = false;
  }
}
const showSources = ref(false);

const stats = computed(() => ({
  total: rules.value.length,
  matched: matchedValues.value?.length ?? 0,
  filtered: Boolean(filter.value.name || filter.value.key),
  source: kind === "ip" ? "GeoIP" : "GeoSite",
}));
</script>
<template>
  <div class="pg-page geo-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("geo.page_title") }}</h1>
        <div class="pg-lede">{{ t("geo.page_lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button @click="showSources = true">{{
          t(
            kind === "ip"
              ? "common.ip_rule_source_config"
              : "common.domain_rule_source_config",
          )
        }}</n-button>
        <n-popconfirm
          :positive-button-props="{ loading: refreshingCache }"
          @positive-click="refreshCache"
        >
          <template #trigger
            ><n-button>{{ t("common.force_refresh") }}</n-button></template
          >
          {{
            t(
              kind === "ip"
                ? "common.force_refresh_confirm_long"
                : "common.force_refresh_confirm",
            )
          }}
        </n-popconfirm>
      </div>
    </div>

    <PageSubnav
      :items="[
        { label: t('geo.view_ip'), name: 'routes.geo-ip' },
        { label: t('geo.view_site'), name: 'routes.geo-domain' },
      ]"
    />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 6h16M4 12h16M4 18h10" />
            </svg>
          </span>
          <span class="k">{{ t("geo.stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ t("geo.stat_total_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="11" cy="11" r="6" />
              <path d="M15.5 15.5L20 20" />
            </svg>
          </span>
          <span class="k">{{ t("geo.stat_matched") }}</span>
        </div>
        <div class="v">{{ stats.matched }}</div>
        <div class="f">{{ t("geo.stat_matched_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 6h16l-6 7v5l-4 2v-7z" />
            </svg>
          </span>
          <span class="k">{{ t("geo.stat_filtered") }}</span>
        </div>
        <div class="v">
          {{
            stats.filtered
              ? t("geo.stat_filtered_on")
              : t("geo.stat_filtered_off")
          }}
        </div>
        <div class="f">{{ t("geo.stat_filtered_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <ellipse cx="12" cy="7" rx="7" ry="3" />
              <path d="M5 7v10c0 1.7 3.1 3 7 3s7-1.3 7-3V7" />
            </svg>
          </span>
          <span class="k">{{ t("geo.stat_source") }}</span>
        </div>
        <div class="v">{{ stats.source }}</div>
        <div class="f">{{ t("geo.stat_source_note") }}</div>
      </div>
    </div>

    <form
      class="filters"
      :aria-label="t('common.filters')"
      @submit.prevent="submitLookup"
    >
      <GeoCacheKeySelect
        :kind="kind"
        v-model:geo_key="filter.key"
        v-model:geo_name="filter.name"
        :lookup-keys="lookupKeys"
        @refresh="applyFilter()"
      />
      <n-input-group>
        <n-input
          v-model:value="lookupInput"
          clearable
          :input-props="{ 'aria-label': t(`geo.lookup.${kind}_action`) }"
          :placeholder="t(`geo.lookup.${kind}_placeholder`)"
          @clear="setLookup('')"
        />
        <n-button attr-type="submit" secondary type="primary">{{
          t(`geo.lookup.${kind}_action`)
        }}</n-button>
      </n-input-group>
    </form>

    <div class="panes" :class="{ 'has-rows': rows.length }">
      <n-card class="geo-pane" :aria-label="t(`geo.geo_${kind}.entries`)">
        <template #header>
          <span>
            {{ t(`geo.geo_${kind}.entries`) }}
            <span class="pg-note">{{ rows.length }}</span>
          </span>
        </template>
        <div v-if="loading" class="pane-state">
          <n-spin :description="t('common.loading')" />
        </div>
        <n-empty
          v-else-if="failed"
          class="pane-state"
          :description="t(`geo.geo_${kind}.load_failed`)"
        >
          <template #extra
            ><n-button size="small" @click="refresh">{{
              t("common.retry")
            }}</n-button></template
          >
        </n-empty>
        <n-empty
          v-else-if="!rows.length"
          class="pane-state"
          :description="
            stats.filtered || lookupValue
              ? t('geo.lookup.no_result')
              : t('geo.empty_no_source')
          "
        >
          <template
            v-if="
              kind === 'site' &&
              lookupValue &&
              !lookupValue.includes('.') &&
              !lookupKeys?.length
            "
            #extra
          >
            <n-button size="small" @click="setLookup(lookupValue + '.com')">{{
              t("geo.lookup.domain_notice_positive", {
                domain: lookupValue + ".com",
              })
            }}</n-button>
          </template>
        </n-empty>
        <n-virtual-list v-else :items="rows" :item-size="48" class="entry-list">
          <template #default="{ item }">
            <GeoCacheEntry
              :kind="kind"
              :entry="item.entry"
              :selected="selectedId === item.key"
              @details="openDetail"
            />
          </template>
        </n-virtual-list>
      </n-card>
      <n-card
        v-if="!mobile"
        class="geo-pane"
        :aria-label="t('geo.detail_drawer.rule_details')"
      >
        <template #header>
          <span>{{ t("geo.detail_drawer.rule_details") }}</span>
        </template>
        <template #header-extra>
          <n-button
            v-if="showDetail"
            size="tiny"
            quaternary
            @click="closeDetail"
            >{{ t("common.close") }}</n-button
          >
        </template>
        <GeoRuleDetails
          :kind="kind"
          v-if="showDetail && detailKey"
          class="details"
          :key="selectedId"
          :entry="detailKey"
          :matches="matchedValues"
        />
        <n-empty
          v-else
          class="pane-state"
          :description="t(`geo.geo_${kind}.select_entry`)"
        />
      </n-card>
    </div>
    <n-drawer
      v-if="mobile"
      :show="showDetail"
      placement="right"
      @update:show="closeDetail"
    >
      <n-drawer-content
        :title="t('geo.detail_drawer.rule_details')"
        closable
        body-content-style="height: 100%; box-sizing: border-box"
      >
        <GeoRuleDetails
          :kind="kind"
          v-if="showDetail && detailKey"
          :key="selectedId"
          :entry="detailKey"
          :matches="matchedValues"
        />
      </n-drawer-content>
    </n-drawer>
    <GeoIpDrawer
      v-if="kind === 'ip'"
      v-model:show="showSources"
      @refresh:keys="refresh"
    />
    <GeoSiteDrawer v-else v-model:show="showSources" @refresh:keys="refresh" />
  </div>
</template>
<style scoped>
.filters {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr));
  gap: 10px;
}
.filters > * {
  min-width: 0;
}
.panes {
  flex: 0 1 auto;
  align-items: start;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
  gap: 16px;
}
.panes.has-rows {
  flex: 1;
  align-items: stretch;
}
.geo-pane {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
}
.geo-pane :deep(.n-card__content) {
  display: flex;
  flex-direction: column;
  min-height: 0;
  padding: 0;
}
.pane-state {
  margin: auto;
  padding: 12px;
  text-align: center;
}
.entry-list,
.details {
  flex: 1;
  min-height: 0;
}
.details {
  padding: 16px 20px;
  overflow: auto;
}
@media (max-width: 768px) {
  .panes {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
