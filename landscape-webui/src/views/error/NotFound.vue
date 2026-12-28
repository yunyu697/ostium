<script setup lang="ts">
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import StatusPage from "@/components/feedback/StatusPage.vue";

const { t } = useI18n();
const router = useRouter();

const goHome = () => {
  router.push("/");
};
</script>

<template>
  <StatusPage
    code="404"
    :title="t('not_found.title')"
    :desc="t('not_found.desc')"
    show-codes
  >
    <n-button type="primary" @click="goHome">
      {{ t("not_found.act_home") }}
    </n-button>
  </StatusPage>
</template>
