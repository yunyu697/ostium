<script setup lang="ts">
import { useI18n } from "vue-i18n";

export interface ChangeRow {
  id: string;
  /** epoch 毫秒；0 表示不知道时间。 */
  at: number;
  reason: string;
  current: boolean;
}

defineProps<{ rows: ChangeRow[]; max: number }>();
const { t } = useI18n({ useScope: "global" });

function stamp(ms: number) {
  if (!ms) return "—";
  const d = new Date(ms < 1e12 ? ms * 1000 : ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}
</script>

<template>
  <section class="ov-card ov-span-third ov-change">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.change_title") }}</div>
      <span class="n">{{
        t("overview_ext.change_note", { n: rows.length, max })
      }}</span>
      <span class="sp"></span>
      <RouterLink
        class="ov-card-r"
        :to="{ name: 'routes.config' }"
        custom
        v-slot="{ href, navigate }"
      >
        <a :href="href" @click="navigate">{{
          t("overview_ext.change_open")
        }}</a>
      </RouterLink>
    </div>
    <div class="ov-card-b">
      <div v-if="rows.length" class="ov-ch-list">
        <div v-for="row in rows" :key="row.id" class="ov-ch-row">
          <span class="at">{{ stamp(row.at) }}</span>
          <span class="tx">{{ row.reason }}</span>
          <span class="tag" :data-cur="row.current">
            {{
              row.current
                ? t("overview_ext.change_current")
                : t("overview_ext.change_prev")
            }}
          </span>
        </div>
      </div>
      <div v-else class="ov-eg-empty">
        {{ t("overview_ext.change_empty") }}
        <router-link class="ov-link" :to="{ name: 'routes.config' }">
          {{ t("overview_ext.change_open") }}
        </router-link>
      </div>
    </div>
  </section>
</template>
