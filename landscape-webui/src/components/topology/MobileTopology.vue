<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useThemeVars } from "naive-ui";
import { ChevronRight } from "@vicons/carbon";
import { get_visible_devices, useIfaceNodeStore } from "@/stores/iface_node";
import { useLinkDiagStore } from "@/stores/linkDiag";
import type { NetDev } from "@/lib/network/dev";
import { link_is_down } from "@/lib/network/link_diag";
import LinkDiagBadge from "./LinkDiagBadge.vue";
import TopologyDetailDrawer from "./TopologyDetailDrawer.vue";

const { t, te } = useI18n();
const theme = useThemeVars();
const store = useIfaceNodeStore();
const linkDiagStore = useLinkDiagStore();
const selectedIndex = ref<number>();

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
</script>

<template>
  <section class="mobile-topo" aria-label="移动拓扑">
    <div v-for="(dev, i) in devices" :key="dev.index" class="mt-row">
      <div class="mt-spine">
        <span class="mt-dot" :class="zoneOf(dev)" />
        <span v-if="i < devices.length - 1" class="mt-line" />
      </div>
      <button class="mt-card" @click="selectedIndex = dev.index">
        <div class="mt-head">
          <span class="mt-name">{{ dev.name }}</span>
          <span
            class="mt-state"
            :class="{ down: dev.dev_status.t !== 'up' || carrierDown(dev) }"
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
  </section>
</template>

<style scoped>
.mobile-topo {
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
</style>
