<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";

import { CountdownInst, CountdownProps } from "naive-ui";
import AppIcon from "@/components/icons/AppIcon.vue";
import { useI18n } from "vue-i18n";

import { useFetchIntervalStore } from "@/stores/fetch_interval";

// import { Spinner } from "@vicons/fa";

const props = withDefaults(defineProps<{ mobile?: boolean }>(), {
  mobile: false,
});
const fetchIntervalStore = useFetchIntervalStore();
const { t } = useI18n();

const countdownRef = ref<CountdownInst | null>();
onMounted(() => {
  fetchIntervalStore.start(() => {
    countdownRef.value?.reset();
  });
});

onUnmounted(() => {
  fetchIntervalStore.stop();
});

const renderCountdown: CountdownProps["render"] = ({
  hours,
  minutes,
  seconds,
}) => {
  if (hours !== 0) {
    return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(
      2,
      "0",
    )}:${String(seconds).padStart(2, "0")}`;
  } else if (minutes !== 0) {
    return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  } else if (seconds != 0) {
    return `${String(seconds).padStart(2, "0")}`;
  } else {
    return `00`;
  }
};

const edit_interval = ref(fetchIntervalStore.interval_time);
const has_error = computed(
  () => fetchIntervalStore.error_message !== undefined,
);

function toggleRefresh() {
  if (has_error.value) {
    fetchIntervalStore.refreshNow();
    return;
  }
  fetchIntervalStore.enable_interval = !fetchIntervalStore.enable_interval;
}

function handleUpdateShow() {
  edit_interval.value = fetchIntervalStore.interval_time;
}

function confirmInterval() {
  if (edit_interval.value == null) return;
  fetchIntervalStore.interval_time = edit_interval.value;
  fetchIntervalStore.refreshNow();
}
</script>

<template>
  <n-button
    v-if="props.mobile"
    quaternary
    circle
    class="header-action"
    :class="{ 'is-on': fetchIntervalStore.enable_interval }"
    :title="
      fetchIntervalStore.enable_interval
        ? t('common.auto_refresh')
        : t('common.refresh_paused')
    "
    :aria-label="t('common.auto_refresh')"
    @click="
      fetchIntervalStore.enable_interval = !fetchIntervalStore.enable_interval
    "
  >
    <template #icon>
      <AppIcon
        :role="fetchIntervalStore.enable_interval ? 'clock' : 'pause'"
        :size="18"
      />
    </template>
  </n-button>

  <n-popover
    v-else
    trigger="hover"
    placement="bottom-end"
    @update:show="handleUpdateShow"
  >
    <template #trigger>
      <n-button
        quaternary
        circle
        class="header-action"
        :class="{
          'is-on': fetchIntervalStore.enable_interval && !has_error,
          'is-error': has_error,
        }"
        :title="
          has_error ? t('common.refresh_paused') : t('common.auto_refresh')
        "
        :aria-label="t('common.auto_refresh')"
        @click="toggleRefresh"
      >
        <template #icon>
          <AppIcon
            :role="
              has_error
                ? 'refresh'
                : fetchIntervalStore.enable_interval
                  ? 'clock'
                  : 'pause'
            "
            :size="18"
            :class="{
              element: fetchIntervalStore.enable_interval && !has_error,
            }"
          />
        </template>
      </n-button>
    </template>

    <n-flex vertical :size="12" style="width: 240px">
      <n-flex justify="space-between" align="center">
        <span>{{ t("common.auto_refresh") }}</span>
        <n-switch
          v-model:value="fetchIntervalStore.enable_interval"
          :round="fetchIntervalStore.enable_interval"
        />
      </n-flex>
      <n-flex
        v-if="fetchIntervalStore.enable_interval"
        justify="space-between"
        align="center"
      >
        <span style="color: var(--m3-on-surface-variant)">
          {{ t("common.refresh_interval_ms") }}
        </span>
        <n-countdown
          :render="renderCountdown"
          ref="countdownRef"
          :duration="fetchIntervalStore.interval_time"
          :active="fetchIntervalStore.enable_interval"
        />
      </n-flex>
      <n-flex v-if="has_error" vertical :size="4">
        <span style="color: var(--m3-error); font-size: 12px">
          {{ fetchIntervalStore.error_message }}
        </span>
        <n-button
          size="small"
          type="warning"
          secondary
          @click="fetchIntervalStore.refreshNow()"
        >
          {{ t("common.refresh_paused") }}
        </n-button>
      </n-flex>
      <n-input-group>
        <n-input-number
          style="width: 130px"
          :min="500"
          :max="50000"
          v-model:value="edit_interval"
          :step="500"
        />
        <n-button ghost type="primary" @click="confirmInterval">
          {{ t("common.confirm") }}
        </n-button>
      </n-input-group>
    </n-flex>
  </n-popover>
</template>

<style scoped>
.header-action.is-error {
  color: var(--m3-error) !important;
}
.element {
  animation: rotateAnimation 5s linear infinite;
  /* animation: rotateAnimation 5s cubic-bezier(0.25, 0.1, 0.25, 1) infinite; */
}

@keyframes rotateAnimation {
  from {
    transform: rotate(0deg); /* 初始角度为 0 度 */
  }
  to {
    transform: rotate(360deg); /* 最终角度为 360 度 */
  }
}
</style>
