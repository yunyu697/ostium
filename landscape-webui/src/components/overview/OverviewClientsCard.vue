<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

export interface ClientRow {
  key: string;
  name: string;
  ip: string;
  /** 24 小时收+发字节；读不到给 null。 */
  bytes: number | null;
  /** 相对全表最大那条的占比（0–100）；读不到给 0。 */
  pct: number;
  /** 前 5 位之外合并成的一行。 */
  other?: boolean;
}

const props = defineProps<{
  rows: ClientRow[];
  online: number | null;
  total: number | null;
}>();

const { t } = useI18n({ useScope: "global" });

function sizeText(bytes: number | null) {
  if (bytes === null) return "—";
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)}G`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(bytes >= 1e7 ? 0 : 1)}M`;
  if (bytes >= 1e3) return `${(bytes / 1e3).toFixed(0)}K`;
  return `${Math.round(bytes)}`;
}

const onlineText = computed(() =>
  props.online === null ? "—" : String(props.online),
);
</script>

<template>
  <section class="ov-card ov-span-third ov-clients">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.clients_title") }}</div>
      <span class="n">
        {{ t("overview_ext.clients_note", { n: onlineText }) }}
      </span>
      <span class="sp"></span>
      <RouterLink
        class="ov-card-r"
        :to="{ name: 'routes.mac-binding' }"
        custom
        v-slot="{ href, navigate }"
      >
        <a :href="href" @click="navigate">{{
          t("overview_ext.clients_open")
        }}</a>
      </RouterLink>
    </div>
    <div class="ov-card-b">
      <div v-if="props.rows.length" class="ov-cl-list">
        <div
          v-for="row in props.rows"
          :key="row.key"
          class="ov-cl-row"
          :class="{ 'is-other': row.other }"
        >
          <span class="nm">
            <b>{{ row.name }}</b>
            <i>{{ row.ip }}</i>
          </span>
          <span class="tr"><i :style="{ width: `${row.pct}%` }"></i></span>
          <span class="v">{{ sizeText(row.bytes) }}</span>
        </div>
      </div>
      <div v-else class="ov-eg-empty">
        {{ t("overview_ext.clients_empty") }}
        <router-link class="ov-link" :to="{ name: 'routes.mac-binding' }">
          {{ t("overview_ext.clients_open") }}
        </router-link>
      </div>
      <div class="ov-cl-foot">
        <span>{{
          t("overview_ext.clients_foot_online", { n: onlineText })
        }}</span>
        <span v-if="props.total !== null">
          {{ t("overview_ext.clients_foot_all", { n: props.total }) }}
        </span>
        <span>{{ t("overview_ext.clients_foot_window") }}</span>
      </div>
    </div>
  </section>
</template>
