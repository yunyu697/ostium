<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import { useFetchIntervalStore } from "@/stores/fetch_interval";

const props = withDefaults(defineProps<{ hideAction?: boolean }>(), {
  hideAction: false,
});
const emit = defineEmits<{ refresh: [] }>();

const { t } = useI18n();
const fetchIntervalStore = useFetchIntervalStore();

/** 基线顶条固定是「HH:MM:SS 刷新」纯文本。
 *  时间取自全局轮询最近一次成功完成的时刻，不拿初始渲染时间冒充。 */
const stamp = computed(() => {
  const ts = fetchIntervalStore.last_update;
  if (!ts) return "--:--:--";
  return new Date(ts).toLocaleTimeString("zh-CN", { hour12: false });
});
</script>

<template>
  <div class="pg-fresh">
    <span class="pg-fresh__label">{{ stamp }}</span>
    <button
      v-if="!props.hideAction"
      type="button"
      class="pg-fresh__btn"
      :aria-label="t('common.refresh')"
      @click="
        fetchIntervalStore.refreshNow();
        emit('refresh');
      "
    >
      {{ t("common.refresh") }}
    </button>
  </div>
</template>

<style scoped>
.pg-fresh {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: none;
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.pg-fresh__label {
  white-space: nowrap;
}
.pg-fresh__btn {
  border: 0;
  padding: 0;
  background: transparent;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 16px;
  cursor: pointer;
  white-space: nowrap;
}
.pg-fresh__btn:hover {
  color: var(--hig-text1);
}
@media (max-width: 640px) {
  .pg-fresh__label {
    display: none;
  }
}
</style>
