<script setup lang="ts">
import { onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { Renew } from "@vicons/carbon";
import { useRouter } from "vue-router";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import UpdatePanel from "./UpdatePanel.vue";

const { t } = useI18n();
const router = useRouter();
const store = useSystemUpdateStore();

function open() {
  store.openPanel();
  if (router.currentRoute.value.path !== "/about") {
    void router.push({ path: "/about", query: { update: "1" } });
  }
}

onMounted(() => {
  void store.ensureFresh();
});
</script>

<template>
  <n-flex align="center">
    <n-badge dot :show="store.available" :offset="[-2, 2]">
      <n-button
        quaternary
        circle
        class="header-action update-trigger"
        :class="{ 'has-update': store.available }"
        :aria-label="t('about.update.title')"
        :title="
          store.available && store.latest
            ? `${t('about.update.newer')} · v${store.latest.version}`
            : t('about.update.title')
        "
        @click="open"
      >
        <template #icon>
          <n-icon :component="Renew" :size="18" />
        </template>
      </n-button>
    </n-badge>
    <span v-if="store.available && store.latest" class="update-label">
      v{{ store.latest.version }}
    </span>
    <UpdatePanel />
  </n-flex>
</template>

<style scoped>
.update-trigger.has-update {
  color: var(--hig-accent-on-tint);
}

.update-label {
  margin-left: 2px;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-accent-on-tint);
  white-space: nowrap;
}

@media (max-width: 720px) {
  .update-label {
    display: none;
  }
}
</style>
