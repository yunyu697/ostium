<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { AppWiring, FailoverEvent } from "@/api/wiring";
import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";

const props = withDefaults(
  defineProps<{
    events: FailoverEvent[];
    wirings: AppWiring[];
    limit?: number;
  }>(),
  { events: () => [], wirings: () => [], limit: 5 },
);

const { t, te } = useI18n({ useScope: "global" });

function label(prefix: string, key?: string | null, fallback = "—") {
  if (!key) return fallback;
  const full = `${prefix}${key}`;
  return te(full) ? t(full) : key;
}

function appName(id?: string | null) {
  if (!id) return "";
  const app = props.wirings.find((w) => w.wiring_id === id)?.app_id;
  return app || id.slice(0, 6);
}

function tone(event: FailoverEvent) {
  if (event.event_type.includes("both_down")) return "amber";
  if (event.result === "failed" || event.result === "error") return "coral";
  if (event.result === "success") return "mint";
  return "gray";
}

function timeOf(at: number) {
  const d = new Date(at > 1e12 ? at : at * 1000);
  const now = new Date();
  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  return d.toLocaleString("zh-CN", {
    hour12: false,
    ...(sameDay
      ? { hour: "2-digit", minute: "2-digit", second: "2-digit" }
      : {
          month: "2-digit",
          day: "2-digit",
          hour: "2-digit",
          minute: "2-digit",
        }),
  });
}

const rows = computed(() =>
  props.events
    .filter((e) => e.event_type !== "system_flow_publish")
    .slice(0, props.limit)
    .map((event) => {
      const from = appName(event.from_egress);
      const to = appName(event.to_egress);
      const path = from && to ? `${from} → ${to}` : from || to;
      return {
        id: event.event_id,
        at: event.occurred_at,
        time: timeOf(event.occurred_at),
        title: label("wiring.event_", event.event_type),
        meta:
          path || label("wiring.reason_", event.reason, event.reason || "—"),
        duration: event.duration_ms != null ? `${event.duration_ms} ms` : "",
        tone: tone(event),
      };
    }),
);
</script>

<template>
  <div class="ov-events">
    <div v-if="rows.length" class="ov-timeline">
      <div v-for="row in rows" :key="row.id" class="ov-tl-row">
        <span class="ov-tl-time mono">{{ row.time }}</span>
        <div class="ov-tl-body">
          <div class="ov-tl-title">
            {{ row.title }}
            <span v-if="row.duration" class="ov-tl-dur mono">
              {{ row.duration }}
            </span>
          </div>
          <div class="ov-tl-meta mono">{{ row.meta }}</div>
        </div>
        <span class="ov-tl-dot" :class="`is-${row.tone}`"></span>
      </div>
    </div>
    <OverviewEmpty
      v-else
      :title="t('sysinfo.overview.events_empty')"
      :hint="t('sysinfo.overview.events_empty_hint')"
      to="/switch-log"
      :label="t('sysinfo.overview.events_open')"
    />
  </div>
</template>
