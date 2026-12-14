<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { navigation, parentOf } from "@/router/navigation";

const route = useRoute();
const { t, te } = useI18n();

/** 与侧栏同一口径：连接的子视图共用 activeMenu，标题栏也要按它归组，
 *  否则 /metrics/conn/{history,iface,src,dst} 会掉父级只显示一级标题。 */
const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

/* 已启用应用的详情入口是侧栏运行时挂到「应用」组里的，静态导航表没有这一项，
   只按 parentOf 查会掉成光秃秃一个「mihomo」。这里补上组归属，顶栏出「应用 › mihomo」。 */
const currentGroup = computed(() => {
  const parent = parentOf(activeMenu.value);
  if (parent) return parent;
  if (!activeMenu.value.startsWith("routes.app-")) return undefined;
  return navigation.find((group) => group.name === "routes.group_apps");
});

const page_parent = computed(() => {
  const group = currentGroup.value;
  if (!group) return undefined;
  return t(group.name);
});

/* t() returns the key itself when a translation is missing, so a route name
   without a matching entry used to print the raw key in the title bar. */
const page_title = computed(() => {
  const key = String(route.name);
  return te(key) ? t(key) : "Dashboard";
});
</script>

<template>
  <!-- 原型顶栏只有一条面包屑（组 › 页），没有「系统概览 / 网络拓扑」页签条：
       页签把同组页面变成横向 switch，跟左侧栏的操作模型是两套，已撤掉。 -->
  <div class="m3-tabs">
    <div class="page-location">
      <span v-if="page_parent" class="page-location__parent">{{
        page_parent
      }}</span>
      <span v-if="page_parent" class="page-location__sep">›</span>
      <span class="page-location__current">{{ page_title }}</span>
    </div>
  </div>
</template>
