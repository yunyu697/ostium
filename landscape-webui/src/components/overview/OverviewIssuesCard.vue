<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { AlertEvent } from "@/api/systemAlerts";

const props = defineProps<{
  alerts: AlertEvent[];
  unacked: number;
  total: number;
  critical: number;
  /** 接口失败时为 true：说"读不到"，不说"没有告警"。 */
  degraded: boolean;
}>();

const { t } = useI18n({ useScope: "global" });

function tone(alert: AlertEvent) {
  if (alert.severity === "critical") return "bad";
  if (alert.severity === "warning") return "warn";
  return "acc";
}

function clock(ts: number) {
  if (!ts) return "";
  const ms = ts < 1e12 ? ts * 1000 : ts;
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 详情只留一行，多余部分交给告警中心；概览不展开长文本。 */
function line(alert: AlertEvent) {
  const detail = (alert.detail || "").replace(/\s+/g, " ").trim();
  if (!detail) return "";
  return detail.length > 46 ? `${detail.slice(0, 46)}…` : detail;
}

const note = computed(() =>
  t("overview_ext.issues_note", {
    n: props.critical,
    total: props.total,
  }),
);
</script>

<template>
  <section class="ov-card ov-span-third ov-issues">
    <div class="ov-card-h">
      <div class="t">{{ t("overview_ext.issues_title") }}</div>
      <span class="n">
        <template v-if="props.degraded">{{
          t("overview_ext.issues_degraded")
        }}</template>
        <template v-else>{{ note }}</template>
      </span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <div v-if="props.alerts.length" class="ov-is-list">
        <div v-for="alert in props.alerts" :key="alert.id" class="ov-is-row">
          <span class="dt" :data-tone="tone(alert)"></span>
          <span class="tx">
            <b>{{ alert.title }}</b>
            <i v-if="line(alert)">{{ line(alert) }}</i>
          </span>
          <span class="at">
            {{ clock(alert.last_at) }}
            <em v-if="alert.count > 1">×{{ alert.count }}</em>
          </span>
        </div>
      </div>
      <div v-else-if="props.degraded" class="ov-eg-empty">
        {{ t("overview_ext.issues_read_failed") }}
        <router-link class="ov-link" to="/alerts">
          {{ t("overview_ext.issues_open") }}
        </router-link>
      </div>
      <div v-else class="ov-eg-empty">
        {{ t("overview_ext.issues_empty") }}
        <router-link class="ov-link" to="/alerts">
          {{ t("overview_ext.issues_open") }}
        </router-link>
      </div>
      <div class="ov-is-foot">
        <span>{{
          t("overview_ext.issues_foot_unacked", { n: props.unacked })
        }}</span>
        <span>{{
          t("overview_ext.issues_foot_total", { n: props.total })
        }}</span>
        <span class="sp"></span>
        <RouterLink
          class="ov-card-r"
          :to="{ name: 'routes.alerts' }"
          custom
          v-slot="{ href, navigate }"
        >
          <a :href="href" @click="navigate">{{
            t("overview_ext.issues_open")
          }}</a>
        </RouterLink>
      </div>
    </div>
  </section>
</template>
