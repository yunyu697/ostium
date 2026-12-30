<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

export interface EgressRow {
  id: string;
  name: string;
  iface: string;
  /** active = 当前在用的主出口；standby = 配置了但没接管；other = 既不是主也不是备。 */
  role: "active" | "standby" | "other";
  /** alive = 进程在；down = 进程不在；unknown = 读不到健康。 */
  health: "alive" | "down" | "unknown";
  /** 这一条出口当前的收+发速率（bps）；读不到给 null，不写 0。 */
  bps: number | null;
}

const props = defineProps<{ rows: EgressRow[] }>();
const { t } = useI18n({ useScope: "global" });

/** 进度条按全场最大的那条出口归一，比值才有意义。 */
const peak = computed(() =>
  props.rows.reduce((max, row) => Math.max(max, row.bps ?? 0), 0),
);

const activeCount = computed(
  () => props.rows.filter((row) => row.role === "active").length,
);
const standbyCount = computed(
  () => props.rows.filter((row) => row.role === "standby").length,
);

function barPct(row: EgressRow) {
  if (row.bps === null || peak.value <= 0) return 0;
  return Math.max(
    row.bps > 0 ? 3 : 0,
    Math.round((row.bps / peak.value) * 100),
  );
}

function rateText(bps: number | null) {
  if (bps === null) return "—";
  if (bps >= 1e9) return `${(bps / 1e9).toFixed(1)}G`;
  if (bps >= 1e6) return `${(bps / 1e6).toFixed(bps >= 1e7 ? 0 : 1)}M`;
  if (bps >= 1e3) return `${(bps / 1e3).toFixed(0)}K`;
  return `${Math.round(bps)}`;
}

function roleLabel(row: EgressRow) {
  if (row.role === "active") return t("overview_ext.egress_active");
  if (row.role === "standby") return t("overview_ext.egress_standby");
  return "";
}

function dotTone(row: EgressRow) {
  if (row.health === "down") return "bad";
  if (row.health === "alive") return row.role === "active" ? "ok" : "idle";
  return "idle";
}
</script>

<template>
  <section class="ov-card ov-span-third ov-egress">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.egress_title") }}</div>
      <span class="n">
        {{
          t("overview_ext.egress_note", {
            total: props.rows.length,
            active: activeCount,
            standby: standbyCount,
          })
        }}
      </span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <div v-if="props.rows.length" class="ov-eg-list">
        <div v-for="row in props.rows" :key="row.id" class="ov-eg-row">
          <span class="dt" :data-tone="dotTone(row)"></span>
          <span class="nm">
            <b>{{ row.name }}</b>
            <i v-if="roleLabel(row)">{{ roleLabel(row) }}</i>
          </span>
          <span class="tr"><i :style="{ width: `${barPct(row)}%` }"></i></span>
          <span class="v">{{ rateText(row.bps) }}</span>
        </div>
      </div>
      <div v-else class="ov-eg-empty">
        {{ t("overview_ext.egress_empty") }}
        <router-link class="ov-link" :to="{ name: 'routes.wiring' }">
          {{ t("overview_ext.egress_open") }}
        </router-link>
      </div>
      <RouterLink
        class="ov-eg-open"
        :to="{ name: 'routes.wiring' }"
        custom
        v-slot="{ href, navigate }"
      >
        <a :href="href" @click="navigate">{{
          t("overview_ext.egress_open")
        }}</a>
      </RouterLink>
    </div>
  </section>
</template>
