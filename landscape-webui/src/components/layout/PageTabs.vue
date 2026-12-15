<script setup lang="ts">
/**
 * 页内分区切换：与 PageSubnav 同一套胶囊外观，但切换的是同页分区而不是路由。
 * 用在「设置 / 应用详情」这类一个页面放多组内容的场景，避免左侧再起一栏导航。
 */
export interface PageTab {
  id: string;
  label: string;
  disabled?: boolean;
}

const props = defineProps<{ items: PageTab[] }>();
const model = defineModel<string>({ required: true });
</script>

<template>
  <nav class="pg-tabs" role="tablist">
    <button
      v-for="item in props.items"
      :key="item.id"
      type="button"
      role="tab"
      class="pg-tabs__item"
      :class="{ 'is-on': model === item.id }"
      :aria-selected="model === item.id"
      :disabled="item.disabled"
      @click="model = item.id"
    >
      {{ item.label }}
    </button>
  </nav>
</template>

<style scoped>
.pg-tabs {
  display: inline-flex;
  align-self: flex-start;
  align-items: center;
  gap: 2px;
  padding: 3px;
  background: var(--hig-card);
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
}

.pg-tabs__item {
  display: inline-flex;
  align-items: center;
  height: 28px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--hig-r-8);
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
}

.pg-tabs__item:hover:not(:disabled) {
  background: var(--hig-hover);
}

.pg-tabs__item.is-on {
  background: var(--hig-selected);
  color: var(--hig-accent-on-tint);
  font-weight: 600;
  box-shadow: none;
}

.pg-tabs__item:disabled {
  color: var(--hig-text3);
  cursor: default;
}
</style>
