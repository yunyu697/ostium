<script setup lang="ts">
import { computed } from "vue";
import type { CSSProperties } from "vue";
import { useI18n } from "vue-i18n";

defineOptions({ inheritAttrs: false });

const show = defineModel<boolean>("show", { required: true });
const enabled = defineModel<boolean>("enabled", { required: true });

const props = withDefaults(
  defineProps<{
    title: string;
    width?: string | number;
    maxHeight?: string;
    closable?: boolean;
    switchDisabled?: boolean;
  }>(),
  {
    width: "600px",
    closable: true,
    switchDisabled: false,
  },
);

const { t } = useI18n();

const cardStyle = computed<CSSProperties>(() => {
  const style: CSSProperties = {
    maxWidth: "calc(100% - 24px)",
    width: typeof props.width === "number" ? `${props.width}px` : props.width,
  };

  if (props.maxHeight) {
    style.maxHeight = props.maxHeight;
  }

  return style;
});

const headerStyle = computed<CSSProperties>(() => {
  const style: CSSProperties = {
    alignItems: "center",
    display: "flex",
    flexWrap: "nowrap",
    gap: "12px",
    width: "100%",
  };

  if (props.closable) {
    style.paddingRight = "28px";
  }

  return style;
});

function closeModal() {
  show.value = false;
}
</script>

<template>
  <n-modal v-bind="$attrs" v-model:show="show" :auto-focus="false">
    <n-card
      class="config-modal-card"
      :style="cardStyle"
      :bordered="false"
      :closable="closable"
      size="small"
      role="dialog"
      aria-modal="true"
      @close="closeModal"
    >
      <template #header>
        <div :style="headerStyle">
          <span class="config-modal-title">{{ title }}</span>
          <n-switch
            v-model:value="enabled"
            class="config-modal-switch"
            :disabled="switchDisabled"
            :aria-label="t('common.enable')"
          >
            <template #checked>{{ t("common.enable") }}</template>
            <template #unchecked>{{ t("common.disable") }}</template>
          </n-switch>
        </div>
      </template>

      <slot v-if="$slots.default" :enabled="enabled" :disabled="!enabled" />

      <template v-if="$slots.footer" #footer>
        <slot name="footer" :enabled="enabled" :disabled="!enabled" />
      </template>
    </n-card>
  </n-modal>
</template>

<style scoped>
.config-modal-card {
  display: flex;
  flex-direction: column;
  max-height: calc(100vh - 24px);
}
.config-modal-title {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.config-modal-switch {
  flex: 0 0 auto;
  margin-left: auto;
}
.config-modal-card :deep(.n-card-header) {
  padding-bottom: 12px !important;
}
.config-modal-card :deep(.n-card-header),
.config-modal-card :deep(.n-card__footer) {
  flex: 0 0 auto;
}
.config-modal-card :deep(.n-card-content) {
  padding: 16px 20px 12px !important;
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
}
</style>
