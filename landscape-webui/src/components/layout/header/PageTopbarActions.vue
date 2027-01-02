<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { page_topbar } from "@/stores/pageTopbar";
</script>

<template>
  <div
    v-if="
      page_topbar.metrics.length ||
      page_topbar.note ||
      page_topbar.actions.length ||
      page_topbar.refresh
    "
    class="page-topbar-actions"
  >
    <span
      v-for="metric in page_topbar.metrics"
      :key="metric.key"
      class="page-topbar-metric"
    >
      <span class="page-topbar-metric__k">{{ metric.label }}</span>
      <b class="page-topbar-metric__v">{{ metric.value }}</b>
    </span>
    <span v-if="page_topbar.note" class="page-topbar-note">{{
      page_topbar.note
    }}</span>
    <PageFresh v-if="page_topbar.refresh" @refresh="page_topbar.refresh?.()" />
    <n-button
      v-for="action in page_topbar.actions"
      :key="action.key"
      size="small"
      :type="action.primary ? 'primary' : 'default'"
      :secondary="!action.primary"
      :disabled="action.disabled"
      :loading="action.loading"
      @click="action.onClick()"
    >
      {{ action.label }}
    </n-button>
  </div>
</template>

<style scoped>
.page-topbar-actions {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.page-topbar-metric {
  display: inline-flex;
  align-items: baseline;
  gap: 4px;
  white-space: nowrap;
}
.page-topbar-metric__k {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3, #6a7480);
}
.page-topbar-metric__v {
  font-size: 12px;
  line-height: 16px;
  font-weight: 650;
  color: var(--hig-text, #222b36);
}
.page-topbar-note {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3, #6a7480);
  white-space: nowrap;
}
</style>
