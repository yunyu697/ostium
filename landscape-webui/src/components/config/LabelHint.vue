<script setup lang="ts">
/**
 * 标签 + 「?」徽标：说明文字只在悬停/聚焦时出现，避免设置页每行下面挂一段常驻小字。
 * 徽标可 Tab 聚焦，键盘用户也能看到说明。
 */
defineProps<{ label: string; hint?: string }>();
</script>

<template>
  <span class="lh">
    <span class="lh__text">{{ label }}</span>
    <n-tooltip
      v-if="hint"
      trigger="hover"
      placement="top"
      :style="{ maxWidth: '320px' }"
    >
      <template #trigger>
        <span class="lh__q" tabindex="0" role="img" :aria-label="hint">?</span>
      </template>
      {{ hint }}
    </n-tooltip>
  </span>
</template>

<style scoped>
.lh {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}
.lh__text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lh__q {
  flex: none;
  width: 14px;
  height: 14px;
  border: 1px solid var(--hig-border);
  border-radius: 50%;
  color: var(--hig-text3);
  font-size: 10px;
  line-height: 12px;
  text-align: center;
  cursor: help;
}
.lh__q:focus-visible {
  outline: 2px solid var(--hig-accent);
  outline-offset: 1px;
}
</style>
