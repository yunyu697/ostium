<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { page_object } from "@/stores/pageObject";
import { page_topbar } from "@/stores/pageTopbar";

const route = useRoute();
const { t, te } = useI18n();

/** 与侧栏同一口径：连接的子视图共用 activeMenu，标题栏也要按它取标题。 */
const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

/* 帧口径（`screens.html` 7 处 `.crumb`）：
 *   L46 总览 / L1168 拓扑全图 / L1360 事件日志 = 单级；
 *   L258「链路 全部链路」/ L528「链路 WAN1 电信 1000M」/ L780「链路 WAN1 设置」/
 *   L993「链路 · WAN1 质量」= 父级是**对象**，不是导航组。
 * 帧里没有任何一处把组名当父级。对象家页在挂载时登记「父级对象 + 自己的标题」
 * （`stores/pageObject.ts`），顶条据此出两级；没登记的页照旧单级。 */
const obj = computed(() => page_object.value);

const page_title = computed(() => {
  if (obj.value) return obj.value.title;
  const key = String(activeMenu.value);
  return te(key) ? t(key) : "Dashboard";
});
</script>

<template>
  <!-- 单级（帧 L46 / L1168 / L1360）与对象父级（帧 L258 / L528 / L780 / L993）两种形态 -->
  <div class="m3-tabs">
    <div class="page-location">
      <template v-if="obj">
        <span class="page-location__parent">{{ obj.parent }}</span>
        <span class="page-location__current">{{ page_title }}</span>
      </template>
      <span v-else class="page-location__current">{{ page_title }}</span>
      <span
        v-if="page_topbar.statusText"
        class="page-location__state"
        :class="`is-${page_topbar.statusTone}`"
      >
        <i class="page-location__dot"></i>{{ page_topbar.statusText }}
      </span>
      <span
        v-for="(item, i) in page_topbar.meta"
        :key="i"
        class="page-location__meta"
        >{{ item }}</span
      >
    </div>
  </div>
</template>
