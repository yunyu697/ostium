<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import AppIcon from "@/components/icons/AppIcon.vue";
import { useFetchIntervalStore } from "@/stores/fetch_interval";

const props = withDefaults(defineProps<{ hideAction?: boolean }>(), {
  hideAction: false,
});
const emit = defineEmits<{ refresh: [] }>();

const { t } = useI18n();
const fetchIntervalStore = useFetchIntervalStore();

/** 原型页头右侧固定是「更新于 HH:MM:SS + 刷新」这一对。
 *  时间取自全局轮询最近一次成功完成的时刻，不拿初始渲染时间冒充。 */
const stamp = computed(() => {
  const ts = fetchIntervalStore.last_update;
  if (!ts) return "--:--:--";
  return new Date(ts).toLocaleTimeString("zh-CN", { hour12: false });
});
</script>

<template>
  <div class="pg-fresh">
    <span class="pg-fresh__label">
      {{ t("common.updated_at") }} {{ stamp }}
    </span>
    <n-button
      v-if="!props.hideAction"
      size="small"
      secondary
      class="pg-fresh__btn"
      :aria-label="t('common.refresh')"
      @click="
        fetchIntervalStore.refreshNow();
        emit('refresh');
      "
    >
      <template #icon>
        <AppIcon role="refresh" :size="14" />
      </template>
      <span class="pg-fresh__text">{{ t("common.refresh") }}</span>
    </n-button>
  </div>
</template>

<style scoped>
.pg-fresh {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  flex: none;
}
.pg-fresh__label {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
  white-space: nowrap;
}
.pg-fresh__btn {
  height: var(--hig-ctl-h);
}
/* 窄屏只留一个图标按钮：更新时间不单独占一行页头。 */
@media (max-width: 640px) {
  .pg-fresh {
    gap: 0;
  }
  .pg-fresh__label,
  .pg-fresh__text {
    display: none;
  }
  .pg-fresh__btn {
    width: 32px;
    height: 32px;
    min-height: 32px;
    padding: 0;
  }
}
</style>
