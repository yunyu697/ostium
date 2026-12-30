<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

export interface AppCell {
  key: string;
  name: string;
  /** 两字缩写，占位图标位；不引入图标资源。 */
  badge: string;
  summary: string;
  /** ok = 在跑；idle = 装了没跑/未启用；off = 没装；unknown = 读不到。 */
  tone: "ok" | "idle" | "off" | "unknown";
}

const props = defineProps<{
  cells: AppCell[];
  running: number;
  known: number;
}>();
const { t } = useI18n({ useScope: "global" });

const note = computed(() =>
  t("overview_ext.apps_note", { total: props.known, running: props.running }),
);
</script>

<template>
  <section class="ov-card ov-span-third ov-apps">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.apps_title") }}</div>
      <span class="n">{{ note }}</span>
      <span class="sp"></span>
      <RouterLink
        class="ov-card-r"
        :to="{ name: 'routes.apps-manage' }"
        custom
        v-slot="{ href, navigate }"
      >
        <a :href="href" @click="navigate">{{ t("overview_ext.apps_open") }}</a>
      </RouterLink>
    </div>
    <div class="ov-card-b">
      <div v-if="props.cells.length" class="ov-ap-grid">
        <div
          v-for="cell in props.cells"
          :key="cell.key"
          class="ov-ap-cell"
          :data-tone="cell.tone"
        >
          <span class="ic">{{ cell.badge }}</span>
          <span class="nm">{{ cell.name }}</span>
          <span class="v">{{ cell.summary }}</span>
        </div>
      </div>
      <div v-else class="ov-eg-empty">
        {{ t("overview_ext.apps_empty") }}
        <router-link class="ov-link" :to="{ name: 'routes.apps-manage' }">
          {{ t("overview_ext.apps_open") }}
        </router-link>
      </div>
      <div v-if="props.cells.length" class="ov-cl-foot">
        <span>{{
          t("overview_ext.apps_foot", {
            run: props.running,
            idle: props.known - props.running,
          })
        }}</span>
      </div>
    </div>
  </section>
</template>
