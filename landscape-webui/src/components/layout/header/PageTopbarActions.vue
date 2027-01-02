<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { page_topbar } from "@/stores/pageTopbar";
</script>

<template>
  <div
    v-if="page_topbar.actions.length || page_topbar.refresh"
    class="page-topbar-actions"
  >
    <PageFresh v-if="page_topbar.refresh" @refresh="page_topbar.refresh?.()" />
    <n-button
      v-for="action in page_topbar.actions"
      :key="action.key"
      size="small"
      :type="action.primary ? 'primary' : 'default'"
      :secondary="!action.primary"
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
</style>
