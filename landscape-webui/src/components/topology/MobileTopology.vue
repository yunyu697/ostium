<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useThemeVars } from "naive-ui";
import { ChevronRight } from "@vicons/carbon";
import { get_visible_devices, useIfaceNodeStore } from "@/stores/iface_node";
import { useLinkDiagStore } from "@/stores/linkDiag";
import { useTopologyPeerStore } from "@/stores/topologyPeers";
import {
  peer_label,
  peer_port_label,
  type Peer,
} from "@/lib/network/lldp_peers";
import type { NetDev } from "@/lib/network/dev";
import { link_is_down, link_verdict } from "@/lib/network/link_diag";
import LinkDiagBadge from "./LinkDiagBadge.vue";
import TopologyDetailDrawer from "./TopologyDetailDrawer.vue";

const emit = defineEmits<{ "select-peer": [id: string] }>();

const { t, te } = useI18n();
const theme = useThemeVars();
const store = useIfaceNodeStore();
const linkDiagStore = useLinkDiagStore();
const peerStore = useTopologyPeerStore();
const selectedIndex = ref<number>();

/**
 * 画布在 960px 以下整体换成移动列表，画布上的对端节点也就跟着没了。
 * 这里把同一份 peerStore 数据以列表形态再给一遍：数据同源，只读叠加，
 * 不因为换布局就说「这台交换机不存在」。
 */
const peers = computed(() => peerStore.peers);

function peer_route(peer: Peer): string {
  const first = peer.links[0];
  if (first === undefined) {
    return "—";
  }
  return `${first.iface} → ${peer_port_label(first)}`;
}

function peer_more(peer: Peer): string | null {
  const ifaces = new Set(peer.links.map((link) => link.iface));
  if (ifaces.size <= 1) {
    return null;
  }
  return t("topology.peer.local_ports", { n: ifaces.size });
}

function peer_marks(peer: Peer): string[] {
  const marks: string[] = [];
  if (peer.conflicts.includes("iface_multi_peer")) {
    marks.push(t("topology.peer.conflict_multi_peer"));
  }
  if (peer.conflicts.includes("peer_multi_iface")) {
    marks.push(t("topology.peer.conflict_multi_iface"));
  }
  if (peer.conflicts.includes("peer_on_wan")) {
    marks.push(t("topology.peer.upstream"));
  }
  return marks;
}

const devices = computed(() => get_visible_devices(store.net_devs, false));
const selected = computed(() =>
  devices.value.find((d) => d.index === selectedIndex.value),
);

function parentName(index?: number) {
  if (index === undefined) return undefined;
  return store.FIND_DEV_BY_IFINDEX(index)?.name;
}

function zoneOf(dev: NetDev) {
  if (dev.zone_type && dev.zone_type !== "undefined") return dev.zone_type;
  if (dev.controller_id !== undefined) {
    const parent = store.FIND_DEV_BY_IFINDEX(dev.controller_id);
    if (parent?.zone_type && parent.zone_type !== "undefined") {
      return parent.zone_type;
    }
  }
  return "undefined";
}

function zoneLabel(dev: NetDev) {
  const zone = zoneOf(dev);
  return zone === "undefined"
    ? t("interface.zone_undefined")
    : zone.toUpperCase();
}

/** 与桌面端同一套枚举映射：dev_type 原文只在缺键时回落。 */
function devKindLabel(dev: NetDev) {
  if (dev.dev_kind === "bridge") return t("topology.bridge");
  const key = `topology.dev_type.${String(dev.dev_type).toLowerCase()}`;
  return te(key) ? t(key) : String(dev.dev_type);
}

function stateLabel(dev: NetDev) {
  if (link_is_down(linkDiagStore.get_by_name(dev.name))) {
    return t("topology.link_diag.node_down");
  }
  const key = `topology.link_state.${dev.dev_status.t}`;
  return te(key) ? t(key) : dev.dev_status.t;
}

function carrierDown(dev: NetDev) {
  return link_is_down(linkDiagStore.get_by_name(dev.name));
}

function linkOf(dev: NetDev) {
  return linkDiagStore.get_by_name(dev.name);
}

function linkToneOf(dev: NetDev) {
  return link_verdict(linkOf(dev)).tone;
}
</script>

<template>
  <section class="mobile-topo" aria-label="移动拓扑">
    <div v-for="(dev, i) in devices" :key="dev.index" class="mt-row">
      <div class="mt-spine">
        <span class="mt-dot" :class="zoneOf(dev)" />
        <span v-if="i < devices.length - 1" class="mt-line" />
      </div>
      <button
        class="mt-card"
        :data-link-tone="linkToneOf(dev)"
        @click="selectedIndex = dev.index"
      >
        <div class="mt-head">
          <span class="mt-name">{{ dev.name }}</span>
          <span
            class="mt-state"
            :class="{ down: dev.dev_status.t !== 'up' || carrierDown(dev) }"
            :data-tone="carrierDown(dev) ? 'err' : undefined"
          >
            {{ stateLabel(dev) }}
          </span>
          <span class="mt-chev"><ChevronRight /></span>
        </div>
        <div class="mt-meta">
          <span class="mt-zone">{{ zoneLabel(dev) }}</span>
          <span>{{ devKindLabel(dev) }}</span>
          <LinkDiagBadge :link="linkOf(dev)" size="md" hide-down />
          <span v-if="dev.controller_id !== undefined" class="mt-rel">
            ↔ {{ parentName(dev.controller_id) || "br-lan" }}
          </span>
          <span v-else class="mt-rel"> → {{ t("topology.core.title") }} </span>
        </div>
      </button>
    </div>
    <TopologyDetailDrawer :node="selected" @close="selectedIndex = undefined" />

    <div
      v-if="peers.length > 0"
      class="mt-peers"
      data-testid="topology-peer-list"
    >
      <div class="mt-peers__head">
        <span class="mt-peers__title">{{ t("topology.peer.title") }}</span>
        <span class="mt-peers__badge">{{
          t("topology.peer.source_badge")
        }}</span>
        <span class="mt-peers__note">{{
          t("topology.peer.readonly_note")
        }}</span>
      </div>
      <button
        v-for="peer in peers"
        :key="peer.id"
        class="mt-peer"
        data-testid="topology-peer-node"
        @click="emit('select-peer', peer.id)"
      >
        <span class="mt-peer__head">
          <span class="mt-peer__name">{{ peer_label(peer) }}</span>
          <span
            v-for="mark in peer_marks(peer)"
            :key="mark"
            class="mt-peer__mark"
            >{{ mark }}</span
          >
          <span class="mt-chev"><ChevronRight /></span>
        </span>
        <span class="mt-peer__meta">
          <span class="mt-peer__route">{{ peer_route(peer) }}</span>
          <span v-if="peer_more(peer)" class="mt-peer__more">{{
            peer_more(peer)
          }}</span>
          <span v-if="peer.mgmt_addr" class="mt-peer__mgmt">{{
            peer.mgmt_addr
          }}</span>
        </span>
      </button>
    </div>
  </section>
</template>

<style scoped>
.mobile-topo {
  box-sizing: border-box;
  height: 100%;
  overflow-y: auto;
  padding: 12px 14px 24px;
}
.mt-row {
  display: flex;
  gap: 8px;
}
.mt-spine {
  position: relative;
  width: 14px;
  flex: 0 0 14px;
  display: flex;
  justify-content: center;
}
.mt-dot {
  width: 8px;
  height: 8px;
  margin-top: 22px;
  border-radius: 50%;
  background: var(--hig-accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--hig-accent) 14%, transparent);
}
.mt-dot.lan {
  background: var(--hig-ok);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--hig-ok) 14%, transparent);
}
.mt-line {
  position: absolute;
  top: 30px;
  bottom: -8px;
  width: 1px;
  background: var(--hig-separator);
}
.mt-card {
  flex: 1;
  min-width: 0;
  margin-bottom: 10px;
  padding: 12px 14px;
  border: 0.5px solid var(--hig-separator);
  border-radius: var(--hig-r-7);
  background: var(--hig-card);
  color: var(--hig-text);
  text-align: left;
}
.mt-card[data-link-tone="err"] {
  border-color: color-mix(in srgb, var(--hig-err) 48%, var(--hig-border));
}
.mt-card[data-link-tone="warn"] {
  border-color: color-mix(in srgb, var(--hig-warn) 42%, var(--hig-border));
}
.mt-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.mt-name {
  font-size: 15px;
  font-weight: 600;
}
.mt-state {
  margin-left: auto;
  font-size: 11px;
  color: var(--hig-ok);
}
.mt-state.down {
  color: var(--hig-text3);
}
.mt-state[data-tone="err"] {
  color: var(--hig-err);
}
.mt-chev {
  display: grid;
  place-items: center;
  width: 16px;
  color: var(--hig-text3);
}
.mt-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
  font-size: 11px;
  color: var(--hig-text3);
}
.mt-zone {
  padding: 1px 7px;
  border-radius: var(--hig-r-5);
  background: var(--hig-subtle);
  color: var(--hig-text2);
}
.mt-rel {
  color: var(--hig-accent);
}

.mt-peers {
  margin-top: 18px;
  display: flex;
  flex-direction: column;
}

.mt-peers__head {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0 2px 8px;
  font-size: 12px;
}

.mt-peers__title {
  color: var(--hig-text2);
  font-weight: 600;
}

.mt-peers__badge {
  padding: 0 6px;
  height: 18px;
  border: 1px solid color-mix(in srgb, var(--hig-accent) 42%, transparent);
  border-radius: var(--hig-r-4);
  color: var(--hig-accent);
  font-size: 10px;
  font-weight: 700;
  line-height: 16px;
  letter-spacing: 0.04em;
}

.mt-peers__note {
  margin-left: auto;
  color: var(--hig-text3);
  font-size: 11px;
}

.mt-peer {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
  margin-bottom: 8px;
  padding: 10px 12px;
  border: 1px solid
    color-mix(in srgb, var(--hig-accent) 28%, var(--hig-separator));
  border-radius: var(--hig-r-7);
  background: var(--hig-card);
  color: var(--hig-text);
  text-align: left;
}

.mt-peer__head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.mt-peer__name {
  overflow: hidden;
  font-size: 14px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mt-peer__mark {
  flex: none;
  padding: 0 6px;
  border-radius: var(--hig-r-4);
  color: var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 12%, transparent);
  font-size: 10.5px;
  font-weight: 600;
}

.mt-peer__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 10px;
  font-size: 11.5px;
  color: var(--hig-text3);
}

.mt-peer__route {
  color: var(--hig-text2);
  word-break: break-all;
}

.mt-peer__mgmt {
  font-variant-numeric: tabular-nums;
}
</style>
