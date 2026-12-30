<template>
  <div class="ov-empty-block">
    <div class="ov-empty-dot" :class="`is-${tone}`" aria-hidden="true"></div>
    <div class="ov-empty-t">{{ title }}</div>
    <div v-if="hint" class="ov-empty-h">{{ hint }}</div>
    <router-link v-if="to" class="ov-empty-a" :to="to">
      {{ label }}<span class="ov-empty-arrow" aria-hidden="true">→</span>
    </router-link>
    <button
      v-else-if="clickable && label"
      type="button"
      class="ov-empty-a"
      @click="emit('action')"
    >
      {{ label }}<span class="ov-empty-arrow" aria-hidden="true">→</span>
    </button>
  </div>
</template>

<script setup lang="ts">
/*
 * 概览砖的空态：一句「没有什么」，一句「为什么空 / 口径」，一个出口。
 *
 * 为什么抽成组件：总览上事件、服务、电源三块都会空，三处各写一份文案与排版，
 * 迟早变成三种说法。这里固定三段式，文案由调用方按 i18n 传入。
 * 只给出口链接，不做假开关——空态里没有可执行动作时就不传 to。
 */
const emit = defineEmits<{ (e: "action"): void }>();

withDefaults(
  defineProps<{
    title: string;
    hint?: string;
    to?: string;
    label?: string;
    tone?: "ok" | "warn" | "bad" | "idle";
    clickable?: boolean;
  }>(),
  { hint: "", to: "", label: "", tone: "idle", clickable: false },
);
</script>

<style scoped>
button.ov-empty-a {
  padding: 0;
  border: 0;
  background: none;
  font: inherit;
  cursor: pointer;
}
</style>
