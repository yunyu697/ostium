<script setup lang="ts">
import { useRoute } from "vue-router";

/** 合并页的页内视图切换：侧栏一个入口，页内用 IPv4 / IPv6、上游 / 拦截 两档。 */
const props = defineProps<{
  items: { label: string; name: string }[];
}>();

const route = useRoute();
const is_on = (name: string) => route.name === name;
</script>

<template>
  <nav class="pg-subnav" aria-label="页面视图">
    <router-link
      v-for="item in props.items"
      :key="item.name"
      :to="{ name: item.name }"
      :class="{ 'is-on': is_on(item.name) }"
    >
      {{ item.label }}
    </router-link>
  </nav>
</template>

<style scoped>
.pg-subnav {
  display: inline-flex;
  align-self: flex-start;
  align-items: center;
  gap: 2px;
  padding: 3px;
  margin-bottom: 14px;
  background: var(--hig-card);
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
}
.pg-subnav a {
  display: inline-flex;
  align-items: center;
  height: 28px;
  padding: 0 10px;
  border-radius: var(--hig-r-8);
  color: var(--hig-text2);
  font-size: 13px;
  font-weight: 500;
  line-height: 1;
  text-decoration: none;
  white-space: nowrap;
}
.pg-subnav a:hover {
  background: var(--hig-hover);
}
.pg-subnav a.is-on {
  background: var(--hig-selected);
  color: var(--hig-accent-on-tint);
  font-weight: 600;
  box-shadow: none;
}
</style>
