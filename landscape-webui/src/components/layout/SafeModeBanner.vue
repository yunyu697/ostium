<script setup lang="ts">
import { NButton, useDialog, useMessage } from "naive-ui";
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import { useI18n } from "vue-i18n";

import { useSafeModeStore } from "@/stores/safe_mode";

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();
const store = useSafeModeStore();

const visible = computed(() => store.active);
const tone = computed(() => (store.critical ? "critical" : "active"));
const text = computed(() => {
  const seconds = store.seconds_left;
  if (!store.applied) return t("safe_mode.safe_mode_armed", { seconds });
  if (store.critical) return t("safe_mode.safe_mode_critical", { seconds });
  return t("safe_mode.safe_mode_applied", { seconds });
});

function ask_confirm() {
  dialog.warning({
    title: t("safe_mode.safe_mode_confirm_title"),
    content: t("safe_mode.safe_mode_confirm_body"),
    positiveText: t("safe_mode.safe_mode_confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      const ok = await store.confirm();
      if (!ok) message.error(t("safe_mode.safe_mode_confirm_failed"));
    },
  });
}

function ask_rollback() {
  dialog.warning({
    title: t("safe_mode.safe_mode_rollback_title"),
    content: t("safe_mode.safe_mode_rollback_body"),
    positiveText: t("safe_mode.safe_mode_rollback"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      const ok = await store.rollback();
      if (!ok) message.error(t("safe_mode.safe_mode_rollback_failed"));
    },
  });
}

const OUTCOME_KEY = "ostium_safe_mode_outcome_at";
let last_active = false;
const bannerEl = ref<HTMLElement | null>(null);
let resize_observer: ResizeObserver | null = null;

function sync_banner_height() {
  const height = Math.ceil(bannerEl.value?.getBoundingClientRect().height ?? 0);
  document.documentElement.style.setProperty(
    "--safe-banner-height",
    `${height}px`,
  );
}

function observe_banner() {
  resize_observer?.disconnect();
  if (bannerEl.value) {
    resize_observer = new ResizeObserver(sync_banner_height);
    resize_observer.observe(bannerEl.value);
  }
  sync_banner_height();
}

function announce_outcome() {
  const outcome = store.status?.outcome;
  if (!outcome) return;
  const seen = Number(localStorage.getItem(OUTCOME_KEY) || 0);
  if (outcome.at <= seen) return;
  localStorage.setItem(OUTCOME_KEY, String(outcome.at));
  if (outcome.state === "rolled_back") {
    message.warning(t("safe_mode.safe_mode_outcome_rolled_back"));
  } else if (outcome.state === "confirmed") {
    message.success(t("safe_mode.safe_mode_outcome_confirmed"));
  } else if (outcome.state === "cancelled") {
    message.info(t("safe_mode.safe_mode_outcome_cancelled"));
  }
}

onMounted(() => {
  last_active = store.active;
  const outcome = store.status?.outcome;
  if (outcome) localStorage.setItem(OUTCOME_KEY, String(outcome.at));
  if (visible.value) void nextTick(observe_banner);
});

watch(visible, (active) => {
  if (active) {
    void nextTick(observe_banner);
  } else {
    resize_observer?.disconnect();
    document.documentElement.style.setProperty("--safe-banner-height", "0px");
  }
});

onBeforeUnmount(() => {
  resize_observer?.disconnect();
  document.documentElement.style.setProperty("--safe-banner-height", "0px");
});

watch(
  () => store.active,
  (active) => {
    if (!active && last_active) announce_outcome();
    last_active = active;
  },
);
</script>

<template>
  <div
    v-if="visible"
    ref="bannerEl"
    class="safe-banner"
    :class="`is-${tone}`"
    role="status"
  >
    <div class="safe-banner__text">
      <strong>{{ t("safe_mode.safe_mode_title") }}</strong>
      <span>{{ text }}</span>
    </div>
    <div class="safe-banner__actions">
      <NButton
        size="small"
        type="warning"
        :loading="store.busy"
        :disabled="!store.applied"
        @click="ask_confirm"
      >
        {{ t("safe_mode.safe_mode_confirm") }}
      </NButton>
      <NButton
        size="small"
        secondary
        :loading="store.busy"
        @click="ask_rollback"
      >
        {{ t("safe_mode.safe_mode_rollback") }}
      </NButton>
    </div>
  </div>
</template>

<style scoped>
.safe-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  box-sizing: border-box;
  min-height: 56px;
  padding: 0 var(--m3-header-inset, 16px);
  border-bottom: 1px solid var(--n-border-color);
  background: var(--n-color-embedded, rgba(127, 127, 127, 0.08));
  color: var(--n-text-color);
  flex: 0 0 auto;
}
.safe-banner.is-critical {
  background: rgba(208, 48, 80, 0.14);
}

.safe-banner__text {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  font-size: 13px;
  line-height: 1.4;
}
.safe-banner__text strong {
  flex: 0 0 auto;
  font-weight: 600;
}
.safe-banner__text span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.safe-banner__actions {
  display: flex;
  flex: 0 0 auto;
  gap: 8px;
}

@media (max-width: 640px) {
  .safe-banner {
    align-items: stretch;
    flex-direction: column;
    gap: 8px;
    min-height: 88px;
    padding: 8px 16px;
  }
  .safe-banner__text {
    flex-wrap: wrap;
    gap: 2px 8px;
  }
  .safe-banner__text span {
    white-space: normal;
    overflow: visible;
  }
  .safe-banner__actions :deep(.n-button) {
    flex: 1;
  }
}
</style>
