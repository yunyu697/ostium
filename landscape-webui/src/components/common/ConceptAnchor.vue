<script lang="ts" setup>
import { useI18n } from "vue-i18n";

interface ConceptAnchorStep {
  label: string;
  active?: boolean;
}

withDefaults(
  defineProps<{
    /** 它是什么：一句话说明概念本身。 */
    what: string;
    /** 在哪一层：在数据通路/对象关系中的位置。 */
    layer: string;
    /** 影响谁：受这个概念约束或改变的流量/对象。 */
    impact: string;
    /** 当前生效值：必须来自页面真实读数或明确未知态。 */
    effective: string;
    /** 路径/层级条，至少两个节点；可标出当前所在节点。 */
    steps?: ConceptAnchorStep[];
  }>(),
  { steps: () => [] },
);

const { t } = useI18n();
</script>

<template>
  <section
    class="concept-anchor"
    data-testid="concept-anchor"
    role="note"
    :aria-label="t('common.concept_anchor.aria')"
  >
    <div class="concept-anchor__what">
      <span class="concept-anchor__tag">{{
        t("common.concept_anchor.what")
      }}</span>
      <p class="concept-anchor__statement">{{ what }}</p>
    </div>

    <dl class="concept-anchor__grid">
      <div class="concept-anchor__field">
        <dt>{{ t("common.concept_anchor.layer") }}</dt>
        <dd>{{ layer }}</dd>
      </div>
      <div class="concept-anchor__field">
        <dt>{{ t("common.concept_anchor.impact") }}</dt>
        <dd>{{ impact }}</dd>
      </div>
      <div class="concept-anchor__field">
        <dt>{{ t("common.concept_anchor.effective") }}</dt>
        <dd class="concept-anchor__effective">{{ effective }}</dd>
      </div>
    </dl>

    <ol
      v-if="steps.length"
      class="concept-anchor__path"
      :aria-label="t('common.concept_anchor.path')"
    >
      <li
        v-for="(step, index) in steps"
        :key="`${index}-${step.label}`"
        class="concept-anchor__step"
        :data-active="step.active ? 'true' : undefined"
      >
        <span class="concept-anchor__node">{{ step.label }}</span>
        <span
          v-if="index < steps.length - 1"
          class="concept-anchor__link"
          aria-hidden="true"
          >→</span
        >
      </li>
    </ol>
  </section>
</template>

<style scoped>
.concept-anchor {
  display: grid;
  grid-template-columns: minmax(0, 1.3fr) minmax(0, 2fr);
  gap: 12px 24px;
  min-width: 0;
  margin: 0;
  padding: 16px 20px;
  border: 1px solid var(--hig-separator);
  border-radius: 14px;
  background: var(--hig-card);
  color: var(--hig-text);
  overflow-wrap: anywhere;
}

.concept-anchor__what {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
}

.concept-anchor__tag {
  color: var(--hig-accent);
  font-size: 12px;
  font-weight: 600;
  line-height: 18px;
}

.concept-anchor__statement {
  margin: 0;
  color: var(--hig-text);
  font-size: 13px;
  line-height: 20px;
}

.concept-anchor__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px 20px;
  min-width: 0;
  margin: 0;
}

.concept-anchor__field {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
}

.concept-anchor__field dt {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.concept-anchor__field dd {
  margin: 0;
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}

.concept-anchor__effective {
  color: var(--hig-text);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.concept-anchor__path {
  display: flex;
  grid-column: 1 / -1;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin: 0;
  padding: 12px 0 0;
  border-top: 1px solid var(--hig-separator);
  list-style: none;
}

.concept-anchor__step {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.concept-anchor__node {
  display: inline-flex;
  align-items: center;
  min-height: 28px;
  padding: 0 10px;
  border-radius: 999px;
  background: var(--hig-subtle);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
}

.concept-anchor__step[data-active="true"] .concept-anchor__node {
  background: color-mix(in srgb, var(--hig-accent) 14%, transparent);
  color: var(--hig-accent);
  font-weight: 600;
}

.concept-anchor__link {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

@media (max-width: 760px) {
  .concept-anchor {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
    padding: 16px;
  }

  .concept-anchor__grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
}
</style>
