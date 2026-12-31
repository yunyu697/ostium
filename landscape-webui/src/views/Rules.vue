<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_apps_rules,
  type AppRuleItem,
  type AppRuleScope,
  type AppRulesPage,
} from "@/api/apps";

/**
 * 规则家页（N3-a）：左栏「规则 · 3 组」三行各落一页，一页一组。
 *
 * 为什么不能三行共落 `/flow`：那是「谁在分流」的对象（Flow），不是内核里的规则条目；
 * 三行落在同一页时左栏只能点亮第一行，用户看不出「我现在在哪一组」。
 *
 * 形态按 T2 清单骨架（帧 f-t2）：页头（标题 + 一句来源 + 刷新）→ 白砖内砖头
 * （三枚归类 chip + 搜索 + 右缘读数）→ 行表（line 档 56）。清单页没有 420 面板，
 * 一条规则没有「详情」可看，行不可点（ListTable 无 `@select` 时恒为静态）。
 */

const SCOPE_KEYS: AppRuleScope[] = ["direct", "proxy", "block"];

const route = useRoute();
const router = useRouter();
const { t } = useI18n();

function parse_scope(raw: unknown): AppRuleScope {
  const value = String(raw ?? "").toLowerCase();
  return (SCOPE_KEYS as string[]).includes(value)
    ? (value as AppRuleScope)
    : "direct";
}

const scope = computed<AppRuleScope>(() => parse_scope(route.params.scope));

const page = ref<AppRulesPage | null>(null);
const loading = ref(false);
const error = ref<string | null>(null);
const q = ref("");

async function refresh() {
  loading.value = true;
  error.value = null;
  try {
    const resp = await get_apps_rules(scope.value);
    page.value = resp?.rules ?? null;
  } catch (e) {
    page.value = null;
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}

// 换一组=换一页：路由参数变了就重读，不在前端按同一份全量清单自己筛一遍
// （筛法写在两处，左栏的计数与页上的行数迟早会不一致）。
watch(
  () => scope.value,
  () => {
    q.value = "";
    void refresh();
  },
  { immediate: true },
);

function goScope(next: AppRuleScope) {
  if (next === scope.value) return;
  void router.push({ name: "routes.rules", params: { scope: next } });
}

const counts = computed(() => page.value?.counts ?? null);

// U3-F4 概念锚点：生效值取本组条数、三类总数与规则来源；读不到就给未知态。
const anchor_effective = computed(() => {
  if (!page.value) {
    return loading.value
      ? t("rules.anchor_effective_loading")
      : t("rules.anchor_effective_unknown");
  }
  return t("rules.anchor_effective_loaded", {
    group: t(`rules.scope_${scope.value}`),
    n: counts.value ? counts.value[scope.value] : 0,
    all: page.value.total,
    kind: page.value.kind,
  });
});

const anchor_steps = computed(() => [
  { label: t("rules.anchor_step_egress") },
  { label: t("rules.anchor_step_kernel") },
  { label: t("rules.anchor_step_rule"), active: true },
  { label: t("rules.anchor_step_verdict") },
]);

const chips = computed(() =>
  SCOPE_KEYS.map((key) => ({
    key,
    label: t(`rules.scope_${key}`),
    count: counts.value ? counts.value[key] : null,
  })),
);

const rows = computed<AppRuleItem[]>(() => {
  const items = page.value?.items ?? [];
  const needle = q.value.trim().toLowerCase();
  if (!needle) return items;
  return items.filter((item) =>
    [item.type, item.value, item.target].some((field) =>
      String(field).toLowerCase().includes(needle),
    ),
  );
});

const cols = computed<ListColumn[]>(() => [
  { key: "index", label: t("rules.col_index"), w: "72px" },
  { key: "type", label: t("rules.col_type"), w: "200px" },
  { key: "value", label: t("rules.col_value") },
  { key: "target", label: t("rules.col_target"), w: "220px" },
  { key: "scope", label: t("rules.col_scope"), w: "120px" },
]);

const meta = computed(() => {
  if (!page.value) return "";
  return t("rules.meta", {
    shown: rows.value.length,
    total: page.value.items.length,
    all: page.value.total,
  });
});

const lede = computed(() => {
  if (!page.value) return t("rules.lede_none");
  return t("rules.lede", {
    kind: page.value.kind,
    file: page.value.file,
    total: page.value.total,
  });
});

const emptyTitle = computed(() => {
  if (error.value) return t("rules.err_title");
  if (!page.value) return t("rules.empty_title");
  return t("rules.empty_filter_title");
});

const emptyHint = computed(() => {
  if (error.value) return t("rules.err_hint", { err: error.value });
  if (!page.value) return t("rules.empty_hint");
  return t("rules.empty_filter_hint");
});

const empty_action_label = computed(() => {
  if (error.value) return t("common.retry");
  if (!page.value) return t("rules.empty_apps");
  return t("common.clear_filters");
});

function empty_action() {
  if (error.value) {
    void refresh();
    return;
  }
  if (!page.value) {
    void router.push({ name: "routes.apps-manage" });
    return;
  }
  q.value = "";
}
</script>

<template>
  <div class="pg-page pg-wide rules-page">
    <div class="pg-head">
      <div class="rules-head__text">
        <h1 class="pg-title">{{ t(`rules.title_${scope}`) }}</h1>
        <div class="pg-lede">{{ lede }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button
          type="primary"
          size="small"
          @click="router.push({ name: 'routes.rule-chain' })"
        >
          {{ t("rules.act_rule_chain") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('rules.anchor_what')"
      :layer="t('rules.anchor_layer')"
      :impact="t('rules.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-card class="pg-card rules-card" size="small">
      <div class="pg-tools pg-tools--bar">
        <button
          v-for="chip in chips"
          :key="chip.key"
          type="button"
          class="pg-chip"
          :class="{ 'is-on': scope === chip.key }"
          @click="goScope(chip.key)"
        >
          {{ chip.label }}
          <template v-if="chip.count !== null">{{ chip.count }}</template>
        </button>
        <n-input
          v-model:value="q"
          size="small"
          clearable
          class="pg-tools__search"
          :placeholder="t('rules.search')"
          :aria-label="t('rules.search')"
        />
        <span class="pg-tools__gap"></span>
        <span class="pg-tools__meta">{{ meta }}</span>
      </div>

      <ListTable
        :cols="cols"
        :rows="rows"
        density="line"
        :loading="loading"
        :empty-title="emptyTitle"
        :empty-hint="emptyHint"
        :empty-label="empty_action_label"
        empty-clickable
        @empty-action="empty_action"
      >
        <template #cell-index="{ row }">
          <span class="rules-idx">#{{ row.index }}</span>
        </template>
        <template #cell-type="{ row }">
          <span class="rules-type">{{ row.type || "—" }}</span>
        </template>
        <template #cell-value="{ row }">
          <span class="rules-value" :title="row.value">{{
            row.value || "—"
          }}</span>
        </template>
        <template #cell-target="{ row }">
          <span class="rules-target">{{ row.target }}</span>
        </template>
        <template #cell-scope="{ row }">
          <span class="rules-scope" :class="`is-${row.scope}`">
            {{ t(`rules.scope_${row.scope}`) }}
          </span>
        </template>
      </ListTable>

      <p v-if="page && page.truncated" class="rules-truncated">
        {{ t("rules.truncated", { shown: page.shown, total: page.total }) }}
      </p>
    </n-card>
  </div>
</template>

<style scoped>
/* 规则行：一行的值可能很长（域名后缀、CIDR、逻辑规则表达式），给单行省略 + title 出口，
   不换行——换行会把 line 档（56）的行高撑开，行表就变成一片高低不齐。 */
.rules-head__text {
  flex: 1;
  min-width: 0;
}
.rules-idx {
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
  font-variant-numeric: tabular-nums;
}
.rules-type {
  font-size: var(--v0-fs-aux);
  color: var(--v0-mut);
}
.rules-value,
.rules-target {
  font-size: var(--v0-fs-body);
  color: var(--v0-txt);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.rules-scope {
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
.rules-scope.is-block {
  color: var(--v0-bad);
}
.rules-truncated {
  margin: var(--v0-cell-pad) 0 0;
  font-size: var(--v0-fs-cap);
  color: var(--v0-faint);
}
</style>
