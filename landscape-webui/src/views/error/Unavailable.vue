<script setup lang="ts">
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import StatusPage from "@/components/feedback/StatusPage.vue";

const { t } = useI18n();
const router = useRouter();

/** 守卫把原路径塞进 history.state.redirect；重试就再试一次那条路 */
const goRetry = () => {
  const target = (history.state?.redirect as string) || "/";
  router.push(target);
};

const goHome = () => {
  router.push("/");
};
</script>

<template>
  <StatusPage
    :title="t('unavailable.title')"
    :desc="t('unavailable.desc')"
  >
    <n-button type="primary" @click="goRetry">
      {{ t("unavailable.act_retry") }}
    </n-button>
    <n-button @click="goHome">{{ t("unavailable.act_home") }}</n-button>
  </StatusPage>
</template>
