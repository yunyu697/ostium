<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { LinkCarrierEvent } from "@/api/systemLinkDiagnostics";
import {
  format_link_speed,
  link_error_count,
  link_verdict,
} from "@/lib/network/link_diag";
import { useLinkDiagStore } from "@/stores/linkDiag";

const props = defineProps<{ ifaceName: string }>();
const { t } = useI18n();
const store = useLinkDiagStore();

const link = computed(() => store.get_by_name(props.ifaceName));
const history = computed(() => store.get_history(props.ifaceName));
const verdict = computed(() => link_verdict(link.value));
const unavailable = computed(
  () => store.snapshot !== null && !store.snapshot.available,
);
const error_text = computed(
  () => store.snapshot?.read_error || store.error || "—",
);
const is_physical = computed(() => link.value?.physical === true);
const section_title = computed(() =>
  is_physical.value
    ? t("topology.link_diag.title")
    : t("topology.link_diag.title_all"),
);
const section_note = computed(() =>
  is_physical.value
    ? t("topology.link_diag.note")
    : t("topology.link_diag.note_all"),
);

const alert_key = computed(() => {
  if (verdict.value.issue === "down") return "topology.link_diag.alert_down";
  if (verdict.value.issue === "mismatch")
    return "topology.link_diag.alert_mismatch";
  if (verdict.value.issue === "errors")
    return "topology.link_diag.alert_errors";
  return "";
});

function counter(value: number | null | undefined): string {
  return value === null || value === undefined ? "—" : String(value);
}

function duplex_label(value: string | null | undefined): string {
  if (value === null || value === undefined) {
    return t("topology.link_diag.duplex_unknown");
  }
  const normalized = value.toLowerCase();
  if (normalized.includes("full")) return t("topology.link_diag.duplex_full");
  if (normalized.includes("half")) return t("topology.link_diag.duplex_half");
  return value;
}

function carrier_label(
  value: boolean | null | undefined,
  down = false,
): string {
  if (value === true) return t("topology.link_diag.carrier_up");
  if (value === false || (value === null && down)) {
    return t("topology.link_diag.carrier_down");
  }
  return t("topology.link_diag.carrier_unknown");
}

function auto_label(value: boolean | null | undefined): string {
  if (value === true) return t("topology.link_diag.on");
  if (value === false) return t("topology.link_diag.off");
  return "—";
}

function event_label(event: LinkCarrierEvent): string {
  if (event.transition === "up") return t("topology.link_diag.event_up");
  if (event.transition === "down") return t("topology.link_diag.event_down");
  return t("topology.link_diag.event_changed");
}

function event_time(at: number): string {
  if (!at) return "—";
  return new Date(at * 1000).toLocaleString(undefined, {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function event_note(event: LinkCarrierEvent): string {
  return [
    `${t("topology.link_diag.carrier")} ${carrier_label(event.carrier)}`,
    `${t("topology.link_diag.speed")} ${format_link_speed(event.speed_mbps)}`,
    `${t("topology.link_diag.carrier_changes")} ${counter(event.carrier_changes)}`,
  ].join(" · ");
}

const rows = computed(() => {
  const value = link.value;
  if (!value) return [];
  return [
    {
      key: "carrier",
      label: t("topology.link_diag.carrier"),
      value: carrier_label(value.carrier, verdict.value.issue === "down"),
      tone: verdict.value.tone,
    },
    {
      key: "speed",
      label: t("topology.link_diag.speed"),
      value: format_link_speed(value.speed_mbps),
      tone: value.speed_mbps === null ? "unknown" : "plain",
    },
    {
      key: "duplex",
      label: t("topology.link_diag.duplex"),
      value: duplex_label(value.duplex),
      tone: value.duplex === null ? "unknown" : "plain",
    },
    {
      key: "autoneg",
      label: t("topology.link_diag.autoneg"),
      value: auto_label(value.auto_negotiation),
      tone: value.auto_negotiation === null ? "unknown" : "plain",
    },
    {
      key: "driver",
      label: t("topology.link_diag.driver"),
      value: value.driver || "—",
      tone: "muted",
    },
    {
      key: "bus",
      label: t("topology.link_diag.bus"),
      value: value.bus_address || "—",
      tone: "muted",
    },
    {
      key: "mac",
      label: t("topology.link_diag.mac"),
      value: value.mac || "—",
      tone: "muted",
    },
    {
      key: "mtu",
      label: t("topology.link_diag.mtu"),
      value: counter(value.mtu),
      tone: value.mtu === null ? "unknown" : "muted",
    },
  ];
});

const counters = computed(() => {
  const value = link.value;
  if (!value) return [];
  return [
    {
      key: "rx_errors",
      label: t("topology.link_diag.rx_errors"),
      value: counter(value.stats.rx_errors),
      bad: (value.stats.rx_errors ?? 0) > 0,
    },
    {
      key: "tx_errors",
      label: t("topology.link_diag.tx_errors"),
      value: counter(value.stats.tx_errors),
      bad: (value.stats.tx_errors ?? 0) > 0,
    },
    {
      key: "crc",
      label: t("topology.link_diag.crc"),
      value: counter(value.crc_errors),
      bad: (value.crc_errors ?? 0) > 0,
    },
    {
      key: "dropped",
      label: t("topology.link_diag.dropped"),
      value: `${counter(value.stats.rx_dropped)} / ${counter(value.stats.tx_dropped)}`,
      bad: false,
    },
    {
      key: "collisions",
      label: t("topology.link_diag.collisions"),
      value: counter(value.stats.collisions),
      bad: (value.stats.collisions ?? 0) > 0,
    },
    {
      key: "carrier_changes",
      label: t("topology.link_diag.carrier_changes"),
      value: counter(value.stats.carrier_changes),
      bad: false,
    },
  ];
});

const total_errors = computed(() =>
  link.value ? link_error_count(link.value) : 0,
);
</script>

<template>
  <section class="ifsec link-diag-section" data-testid="physical-link-section">
    <header class="ld-head">
      <span class="ld-title">{{ section_title }}</span>
      <span class="ld-note">{{ section_note }}</span>
      <span v-if="store.snapshot" class="ld-note ld-collected">
        {{
          t("topology.link_diag.collected_at", {
            time: event_time(store.snapshot.collected_at),
          })
        }}
      </span>
    </header>

    <p
      v-if="store.load_state === 'loading' && !store.snapshot"
      class="ld-empty"
    >
      {{ t("topology.link_diag.loading") }}
    </p>

    <div
      v-else-if="unavailable || (!store.snapshot && store.error)"
      class="ld-alert"
      data-tone="err"
    >
      <span class="ld-alert__dot" aria-hidden="true" />
      <span>
        <b>{{ t("topology.link_diag.unavailable") }}</b>
        <span class="ld-alert__note">
          {{ t("topology.link_diag.unavailable_note") }}
          {{ t("topology.link_diag.read_error", { error: error_text }) }}
        </span>
      </span>
    </div>

    <p v-else-if="!link" class="ld-empty">
      {{ t("topology.link_diag.not_returned") }}
    </p>

    <template v-else-if="!is_physical">
      <p class="ld-virtual">
        {{ t("topology.link_diag.virtual") }}
      </p>
      <div class="ld-subhead">
        <span>{{ t("topology.link_diag.history") }}</span>
        <span class="ld-subhead__note">{{
          t("topology.link_diag.history_note")
        }}</span>
      </div>
      <ul v-if="history.length" class="ld-history">
        <li
          v-for="event in history.slice(0, 5)"
          :key="`${event.at}-${event.transition}-${event.carrier_changes}`"
          class="ld-history__row"
          data-testid="link-history-event"
        >
          <span class="ld-history__time">{{ event_time(event.at) }}</span>
          <span
            class="ld-history__event"
            :data-tone="
              event.transition === 'down'
                ? 'err'
                : event.transition === 'up'
                  ? 'ok'
                  : 'warn'
            "
          >
            {{ event_label(event) }}
          </span>
          <span class="ld-history__meta">{{ event_note(event) }}</span>
        </li>
      </ul>
      <p v-else class="ld-empty">{{ t("topology.link_diag.history_empty") }}</p>
    </template>

    <template v-else>
      <div v-if="alert_key" class="ld-alert" :data-tone="verdict.tone">
        <span class="ld-alert__dot" aria-hidden="true" />
        <span>{{ t(alert_key) }}</span>
      </div>

      <div class="ld-grid">
        <div
          v-for="row in rows"
          :key="row.key"
          class="ld-item"
          :data-tone="row.tone"
          :data-testid="`link-field-${row.key}`"
        >
          <span class="ld-label">{{ row.label }}</span>
          <span class="ld-value">{{ row.value }}</span>
        </div>
      </div>

      <div class="ld-subhead">
        <span>{{ t("topology.link_diag.counters") }}</span>
        <span v-if="total_errors > 0" class="ld-subhead__bad" data-tone="warn">
          {{ total_errors }}
        </span>
      </div>
      <div class="ld-grid ld-grid--counters">
        <div
          v-for="item in counters"
          :key="item.key"
          class="ld-item"
          :data-tone="
            item.bad
              ? 'warn'
              : item.value === '—' || item.value.includes('—')
                ? 'unknown'
                : 'plain'
          "
          :data-testid="`link-counter-${item.key}`"
        >
          <span class="ld-label">{{ item.label }}</span>
          <span class="ld-value">{{ item.value }}</span>
        </div>
      </div>

      <p
        v-if="store.snapshot && !store.snapshot.ethtool.available"
        class="ld-empty ld-ethtool"
      >
        {{ t("topology.link_diag.no_ethtool") }}
      </p>

      <div class="ld-subhead">
        <span>{{ t("topology.link_diag.history") }}</span>
        <span class="ld-subhead__note">{{
          t("topology.link_diag.history_note")
        }}</span>
      </div>
      <ul v-if="history.length" class="ld-history">
        <li
          v-for="event in history.slice(0, 5)"
          :key="`${event.at}-${event.transition}-${event.carrier_changes}`"
          class="ld-history__row"
          data-testid="link-history-event"
        >
          <span class="ld-history__time">{{ event_time(event.at) }}</span>
          <span
            class="ld-history__event"
            :data-tone="
              event.transition === 'down'
                ? 'err'
                : event.transition === 'up'
                  ? 'ok'
                  : 'warn'
            "
          >
            {{ event_label(event) }}
          </span>
          <span class="ld-history__meta">{{ event_note(event) }}</span>
        </li>
      </ul>
      <p v-else class="ld-empty">{{ t("topology.link_diag.history_empty") }}</p>
    </template>
  </section>
</template>

<style scoped>
.link-diag-section {
  min-width: 0;
}

.ld-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin: 0 0 10px;
  min-width: 0;
}

.ld-title {
  flex: none;
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
  line-height: 16px;
}

.ld-note,
.ld-collected {
  min-width: 0;
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 400;
  line-height: 16px;
}

.ld-collected {
  margin-left: auto;
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.ld-empty {
  margin: 0;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 18px;
  overflow-wrap: anywhere;
}

.ld-virtual {
  margin: 0;
  padding: 8px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-8);
  color: var(--hig-text2);
  font-size: 11px;
  line-height: 18px;
}

.ld-alert {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin: 0 0 10px;
  padding: 9px 10px;
  min-width: 0;
  border: 1px solid color-mix(in srgb, var(--hig-warn) 38%, transparent);
  border-radius: var(--hig-r-8);
  background: color-mix(in srgb, var(--hig-warn) 8%, transparent);
  color: var(--hig-warn);
  font-size: 11px;
  line-height: 17px;
  overflow-wrap: anywhere;
}

.ld-alert[data-tone="err"] {
  border-color: color-mix(in srgb, var(--hig-err) 38%, transparent);
  background: color-mix(in srgb, var(--hig-err) 8%, transparent);
  color: var(--hig-err);
}

.ld-alert__dot {
  width: 6px;
  height: 6px;
  flex: none;
  margin-top: 5px;
  border-radius: 50%;
  background: currentColor;
}

.ld-alert__note {
  display: block;
  margin-top: 2px;
  color: var(--hig-text3);
}

.ld-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 20px;
  min-width: 0;
}

.ld-item {
  display: flex;
  align-items: baseline;
  gap: 12px;
  min-width: 0;
  padding-bottom: 6px;
  border-bottom: 1px solid var(--hig-separator);
}

.ld-label {
  flex: none;
  width: 72px;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}

.ld-value {
  min-width: 0;
  color: var(--hig-text);
  font-size: 11px;
  font-weight: 500;
  line-height: 16px;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}

.ld-item[data-tone="ok"] .ld-value {
  color: var(--hig-ok);
}

.ld-item[data-tone="err"] .ld-value {
  color: var(--hig-err);
}

.ld-item[data-tone="warn"] .ld-value {
  color: var(--hig-warn);
}

.ld-item[data-tone="unknown"] .ld-value,
.ld-item[data-tone="muted"] .ld-value {
  color: var(--hig-text3);
  font-weight: 400;
}

.ld-subhead {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin: 12px 0 8px;
  min-width: 0;
  color: var(--hig-text2);
  font-size: 11px;
  font-weight: 600;
  line-height: 16px;
}

.ld-subhead__bad {
  color: var(--hig-warn);
  font-weight: 600;
}

.ld-subhead__note {
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 400;
  line-height: 16px;
  overflow-wrap: anywhere;
}

.ld-grid--counters .ld-label {
  width: 80px;
}

.ld-ethtool {
  margin-top: 8px;
  color: var(--hig-warn);
}

.ld-history {
  margin: 8px 0 0;
  padding: 0;
  list-style: none;
}

.ld-history__row {
  display: grid;
  grid-template-columns: auto auto minmax(0, 1fr);
  gap: 8px;
  align-items: baseline;
  padding: 5px 0;
  border-bottom: 1px solid var(--hig-separator);
  font-size: 11px;
  line-height: 16px;
}

.ld-history__time {
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.ld-history__event {
  color: var(--hig-warn);
  font-weight: 600;
  white-space: nowrap;
}

.ld-history__event[data-tone="ok"] {
  color: var(--hig-ok);
}

.ld-history__event[data-tone="err"] {
  color: var(--hig-err);
}

.ld-history__meta {
  min-width: 0;
  color: var(--hig-text3);
  overflow-wrap: anywhere;
}

@media (max-width: 640px) {
  .ld-head {
    flex-wrap: wrap;
  }

  .ld-collected {
    margin-left: 0;
    text-align: left;
  }

  .ld-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
  }

  .ld-label {
    width: 84px;
  }

  .ld-history__row {
    grid-template-columns: auto minmax(0, 1fr);
  }

  .ld-history__meta {
    grid-column: 1 / -1;
  }
}
</style>
