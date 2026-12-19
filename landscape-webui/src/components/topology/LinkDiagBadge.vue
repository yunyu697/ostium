<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { LinkInterface } from "@/api/systemLinkDiagnostics";
import {
  format_link_speed,
  link_verdict,
  show_link_badge,
} from "@/lib/network/link_diag";

const props = withDefaults(
  defineProps<{
    link?: LinkInterface;
    size?: "sm" | "md";
    hideDown?: boolean;
  }>(),
  { size: "sm", hideDown: false },
);

const { t } = useI18n();
const verdict = computed(() => link_verdict(props.link));
const visible = computed(
  () =>
    show_link_badge(props.link) &&
    !(props.hideDown && verdict.value.issue === "down"),
);

const label = computed(() => {
  switch (verdict.value.issue) {
    case "down":
      return t("topology.link_diag.node_down");
    case "errors":
      return t("topology.link_diag.node_errors", {
        count: verdict.value.error_count,
      });
    case "mismatch":
      return t("topology.link_diag.node_mismatch");
    case "unknown":
    case "missing":
      return t("topology.link_diag.node_unknown");
    default:
      if (
        props.link?.speed_mbps === null ||
        props.link?.speed_mbps === undefined
      ) {
        return t("topology.link_diag.node_ok_plain");
      }
      return t("topology.link_diag.node_ok", {
        speed: format_link_speed(props.link.speed_mbps),
      });
  }
});

const title = computed(() => {
  const link = props.link;
  if (!link) {
    return t("topology.link_diag.node_unknown");
  }
  return [
    `${t("topology.link_diag.carrier")}: ${
      link.carrier === true
        ? t("topology.link_diag.carrier_up")
        : link.carrier === false
          ? t("topology.link_diag.carrier_down")
          : t("topology.link_diag.carrier_unknown")
    }`,
    `${t("topology.link_diag.speed")}: ${format_link_speed(link.speed_mbps)}`,
    `${t("topology.link_diag.duplex")}: ${
      link.duplex === null
        ? t("topology.link_diag.duplex_unknown")
        : link.duplex
    }`,
  ].join(" · ");
});
</script>

<template>
  <span
    v-if="visible"
    class="link-diag-badge"
    :class="[`is-${size}`, `tone-${verdict.tone}`]"
    :data-tone="verdict.tone"
    :title="title"
    data-testid="topology-link-badge"
  >
    <i class="link-diag-badge__dot" aria-hidden="true" />
    <span class="link-diag-badge__text">{{ label }}</span>
  </span>
</template>

<style scoped>
.link-diag-badge {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex: 0 0 auto;
  min-width: 0;
  max-width: 100%;
  padding: 3px 6px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-4);
  color: var(--hig-text2);
  font-size: 10px;
  line-height: 1;
  white-space: nowrap;
}

.link-diag-badge.is-md {
  gap: 6px;
  padding: 4px 8px;
  font-size: 11px;
}

.link-diag-badge__dot {
  width: 5px;
  height: 5px;
  flex: none;
  border-radius: 50%;
  background: currentColor;
}

.link-diag-badge__text {
  overflow: hidden;
  text-overflow: ellipsis;
}

.link-diag-badge.tone-ok {
  border-color: color-mix(in srgb, var(--hig-ok) 40%, transparent);
  color: var(--hig-ok);
  background: color-mix(in srgb, var(--hig-ok) 8%, transparent);
}

.link-diag-badge.tone-warn {
  border-color: color-mix(in srgb, var(--hig-warn) 45%, transparent);
  color: var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 10%, transparent);
}

.link-diag-badge.tone-err {
  border-color: color-mix(in srgb, var(--hig-err) 45%, transparent);
  color: var(--hig-err);
  background: color-mix(in srgb, var(--hig-err) 10%, transparent);
}

.link-diag-badge.tone-unknown {
  color: var(--hig-text3);
}
</style>
