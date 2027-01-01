<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import {
  GLOBAL_NAV,
  activeGlobalNav,
  type GlobalNavDef,
} from "@/router/object_tabs";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();

const current = computed(() => activeGlobalNav(route.name));

function go(item: GlobalNavDef) {
  if (current.value === item.key) return;
  if (!router.hasRoute(item.targetName)) return;
  void router.push({ name: item.targetName });
}
</script>

<template>
  <nav class="topnav" :aria-label="t('routes.nav_aria')">
    <button
      v-for="item in GLOBAL_NAV"
      :key="item.key"
      type="button"
      class="topnav__btn"
      :class="{ 'is-on': current === item.key }"
      :aria-current="current === item.key ? 'page' : undefined"
      @click="go(item)"
    >
      {{ t(item.labelKey) }}
    </button>
  </nav>
</template>
