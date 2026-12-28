<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { navigation, parentOf } from "@/router/navigation";

const route = useRoute();
const { t, te } = useI18n();

/** 与侧栏同一口径：连接的子视图共用 activeMenu，标题栏也要按它取标题。 */
const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

/* 帧口径（`screens.html` 7 处 `.crumb`）：
 *   L46 总览 / L1168 拓扑全图 / L1360 事件日志 = 单级；
 *   L258「链路 全部链路」/ L528「链路 WAN1 电信 1000M」/ L780「链路 WAN1 设置」/
 *   L993「链路 · WAN1 质量」= 父级是**对象**，不是导航组。
 * 帧里没有任何一处把组名当父级。对象家页（T2–T5）尚未落地（N3），
 * 所以现在统一出单级：宁可比帧少一级，也不印一个帧里没有的组名。
 * 等对象家页建好后，父级从「对象」取，不再回到组名。 */
const page_title = computed(() => {
  const key = String(route.name);
  return te(key) ? t(key) : "Dashboard";
});

/* 仅供后续 N3 接对象父级时复用：组名只做内部查找，不上界面 */
void navigation;
void parentOf;
</script>

<template>
  <!-- 单级面包屑（帧 T1/T6/T7）；对象父级待 N3 家页落地后补 -->
  <div class="m3-tabs">
    <div class="page-location">
      <span class="page-location__current">{{ page_title }}</span>
    </div>
  </div>
</template>
