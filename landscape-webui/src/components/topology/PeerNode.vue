<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { Peer } from "@/lib/network/lldp_peers";
import { peer_label, peer_port_label } from "@/lib/network/lldp_peers";

/**
 * 画布上的「外部对端」：LLDP 被动发现出来的对端设备，不是本机网口。
 * 与 FlowNode 的区别必须一眼可见——虚线边、左上角来源徽标、不给可点操作，
 * 因为这一层是只读叠加，改不了任何手工接线。
 */
const props = defineProps<{ peer: Peer; selected?: boolean }>();

const { t } = useI18n();

const name = computed(() => peer_label(props.peer));
const port_count = computed(() => props.peer.links.length);
const conflict_tone = computed(() =>
  props.peer.conflicts.includes("iface_multi_peer") ? "warn" : "",
);
const conflict_label = computed(() => {
  if (props.peer.conflicts.includes("iface_multi_peer")) {
    return t("topology.peer.conflict_multi_peer");
  }
  if (props.peer.conflicts.includes("peer_multi_iface")) {
    return t("topology.peer.conflict_multi_iface");
  }
  if (props.peer.conflicts.includes("peer_on_wan")) {
    return t("topology.peer.upstream");
  }
  return "";
});
/** 卡面上只留最上面一条链接做样例，其余折成计数：画布节点不是详情页。 */
const first_link = computed(() => props.peer.links[0]);
const more_count = computed(() => Math.max(port_count.value - 1, 0));
</script>

<template>
  <div
    class="peer-node"
    :class="{ 'is-selected': props.selected }"
    data-testid="topology-peer-node"
    :data-peer-id="props.peer.id"
  >
    <div class="peer-node__card" :data-tone="conflict_tone">
      <div class="peer-node__r1">
        <span class="peer-node__nm" :title="name">{{ name }}</span>
        <span class="peer-node__src" :title="t('topology.peer.source_title')">{{
          t("topology.peer.source_badge")
        }}</span>
      </div>

      <div class="peer-node__tags">
        <span class="peer-node__tg">{{
          t("topology.peer.local_ports", { n: port_count })
        }}</span>
        <span v-if="conflict_label" class="peer-node__tg" data-tone="warn">{{
          conflict_label
        }}</span>
      </div>

      <div v-if="first_link" class="peer-node__link">
        <span class="peer-node__iface">{{ first_link.iface }}</span>
        <span class="peer-node__arrow">→</span>
        <span class="peer-node__port" :title="first_link.port_id">{{
          peer_port_label(first_link)
        }}</span>
      </div>
      <div v-if="more_count > 0" class="peer-node__more">
        {{ t("topology.peer.more_links", { n: more_count }) }}
      </div>

      <div class="peer-node__foot">{{ t("topology.peer.readonly_note") }}</div>
    </div>
  </div>
</template>

<style scoped>
/* 对端卡宽 200：画布上它是二级信息，不能和 248 的网口卡抢层级。 */
.peer-node {
  width: 200px;
  box-sizing: border-box;
}

.peer-node__card {
  width: 200px;
  min-height: 96px;
  padding: 9px 11px;
  border: 1px dashed var(--hig-border);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  box-shadow: 0 1px 2px rgb(7 19 31 / 5%);
  box-sizing: border-box;
  transition:
    border-color 0.2s ease,
    box-shadow 0.2s ease;
}

.peer-node__card[data-tone="warn"] {
  border-color: color-mix(in srgb, var(--hig-warn) 48%, transparent);
}

.peer-node:hover .peer-node__card,
.peer-node.is-selected .peer-node__card {
  border-style: solid;
  border-color: color-mix(in srgb, var(--hig-accent) 40%, transparent);
}

.peer-node.is-selected .peer-node__card {
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--hig-accent) 10%, transparent);
}

.peer-node__r1 {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 18px;
}

.peer-node__nm {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 600;
  line-height: 18px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 来源徽标：这一层不是手工接线，必须自报出处 */
.peer-node__src {
  flex: none;
  padding: 0 5px;
  height: 16px;
  border: 1px solid color-mix(in srgb, var(--hig-accent) 42%, transparent);
  border-radius: var(--hig-r-4);
  color: var(--hig-accent);
  font-size: 9.5px;
  font-weight: 700;
  line-height: 14px;
  letter-spacing: 0.04em;
}

.peer-node__tags {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 5px;
}

.peer-node__tg {
  padding: 0 5px;
  border-radius: var(--hig-r-4);
  color: var(--hig-text2);
  background: var(--hig-subtle);
  font-size: 10px;
  line-height: 16px;
}

.peer-node__tg[data-tone="warn"] {
  color: var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 12%, transparent);
}

.peer-node__link {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: 6px;
  min-width: 0;
  color: var(--hig-text2);
  font-size: 10.5px;
  line-height: 14px;
}

.peer-node__iface {
  flex: none;
  color: var(--hig-text);
  font-weight: 600;
}

.peer-node__arrow {
  flex: none;
  color: var(--hig-text3);
}

.peer-node__port {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.peer-node__more {
  margin-top: 2px;
  color: var(--hig-text3);
  font-size: 10px;
  line-height: 14px;
}

.peer-node__foot {
  margin-top: 6px;
  color: var(--hig-text3);
  font-size: 9.5px;
  line-height: 13px;
}
</style>
