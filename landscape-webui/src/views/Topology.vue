<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

import LinkDiagBadge from "@/components/topology/LinkDiagBadge.vue";
import LldpNeighborSection from "@/components/topology/LldpNeighborSection.vue";
import MobileInterfaceList from "@/components/topology/MobileInterfaceList.vue";
import NetFlow from "@/components/topology/NetFlow.vue";
import PeerDetailCard from "@/components/topology/PeerDetailCard.vue";
import TopologyDetailPanel from "@/components/topology/TopologyDetailPanel.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import { useMobileLayout } from "@/composables/useMobileLayout";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useLinkDiagStore } from "@/stores/linkDiag";
import { useLldpStore } from "@/stores/lldpNeighbors";
import { useTopologyPeerStore } from "@/stores/topologyPeers";
import { link_is_down, link_verdict } from "@/lib/network/link_diag";
import { ServiceExhibitSwitch } from "@/lib/network/services";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import type { IconRole } from "@/icons/lucide.gen";

interface TopoStat {
  key: string;
  label: string;
  value: number;
  note: string;
  icon: IconRole;
  tone: string;
}

const { t, te } = useI18n();
const mobile = useMobileLayout();
const mode = ref<"graph" | "list">("graph");
const selectedIndex = ref<number | null>(null);
/** 选中的外部对端（`lldp:<chassis_id>`）；与接口选中互斥，点对端就清接口。 */
const selectedPeerId = ref<string | null>(null);
const ifaceNodeStore = useIfaceNodeStore();
const linkDiagStore = useLinkDiagStore();
const lldpStore = useLldpStore();
const peerStore = useTopologyPeerStore();
const flowRef = ref<{ fit_view: () => void } | null>(null);

function fit_view() {
  flowRef.value?.fit_view();
}

function toggle_down() {
  ifaceNodeStore.HIDE_DOWN(!ifaceNodeStore.hide_down_dev);
}

const devs = computed(() => ifaceNodeStore.visible_net_devs);

const link_anomalies = computed(() =>
  devs.value.filter((dev) => {
    const link = linkDiagStore.get_by_name(dev.name);
    if (link?.physical !== true) return false;
    const verdict = link_verdict(link);
    return verdict.tone === "err" || verdict.tone === "warn";
  }),
);

/** 页头四卡：数量全部由画布同一份节点派生，不另起一套口径。 */
const stats = computed<TopoStat[]>(() => {
  const list = devs.value;
  const connected = list.filter((d) => d.dev_status.t === "up").length;
  const unzoned = list.filter(
    (d) => d.zone_type === IfaceZoneType.undefined && d.dev_kind !== "bridge",
  ).length;
  const services = list.reduce((n, d) => {
    const s = new ServiceExhibitSwitch(d as never);
    return (
      n +
      (s.mss_clamp ? 1 : 0) +
      (s.nat_config ? 1 : 0) +
      (s.firewall ? 1 : 0) +
      (s.ipv6pd ? 1 : 0)
    );
  }, 0);
  const ethernet = list.filter((d) => d.dev_type === "ethernet").length;
  const tun = list.filter((d) => d.dev_type !== "ethernet").length;
  const connected_note = list
    .filter((d) => d.dev_status.t === "up")
    .map((d) => d.name)
    .slice(0, 3)
    .join(" · ");
  const anomaly_note =
    link_anomalies.value.length > 0
      ? t("topology.link_diag.anomaly_note", {
          count: link_anomalies.value.length,
        })
      : "";
  return [
    {
      key: "ifaces",
      label: t("topology.stat_ifaces"),
      value: list.length,
      note: t("topology.stat_ifaces_note", { eth: ethernet, tun }),
      icon: "network",
      tone: "prim",
    },
    {
      key: "connected",
      label: t("topology.stat_connected"),
      value: connected,
      note: [connected_note, anomaly_note].filter(Boolean).join(" · "),
      icon: "devices",
      tone: link_anomalies.value.length > 0 ? "warn" : "prim",
    },
    {
      key: "services",
      label: t("topology.stat_services"),
      value: services,
      note: t("topology.stat_services_note"),
      icon: "flow",
      tone: "",
    },
    {
      key: "unzoned",
      label: t("topology.stat_unzoned"),
      value: unzoned,
      note: list
        .filter(
          (d) =>
            d.zone_type === IfaceZoneType.undefined && d.dev_kind !== "bridge",
        )
        .map((d) => d.name)
        .slice(0, 4)
        .join(" · "),
      icon: "warning",
      tone: "warn",
    },
  ];
});

const detailNode = computed(
  () => devs.value.find((d) => d.index === selectedIndex.value) ?? null,
);

const selectedPeer = computed(() => peerStore.get_by_id(selectedPeerId.value));
/** 剩余有效期按最后一次采样时间算，不按渲染时刻：数据是 15 秒一份的快照。 */
const peer_now = computed(
  () => lldpStore.snapshot?.collected_at ?? Math.floor(Date.now() / 1000),
);

function zoneLabel(zone: IfaceZoneType): string {
  return zone === IfaceZoneType.undefined
    ? t("interface.zone_undefined")
    : zone.toUpperCase();
}

function typeLabel(dev: (typeof devs.value)[number]): string {
  if (dev.dev_kind === "tun") {
    // 旧接口把 TUN 的 dev_type 报成 `unsupport`，按 dev_kind 收敛成 TUN。
    return "TUN";
  }
  const key = `topology.dev_type.${String(dev.dev_type)}`;
  return te(key) ? t(key) : String(dev.dev_type);
}

/** 应用 TUN 的启停由应用进程决定，详情卡头不能沿用内核网卡的 `unknown`。 */
function linkStateLabel(dev: (typeof devs.value)[number]): string {
  if (link_is_down(linkDiagStore.get_by_name(dev.name))) {
    return t("topology.link_diag.node_down");
  }
  const wiring = ifaceNodeStore.app_wiring_by_iface.get(dev.name);
  if (wiring !== undefined) {
    const key = `topology.panel.app_wiring_state_${wiring.state}`;
    return te(key) ? t(key) : t("topology.panel.app_wiring_unknown");
  }
  return t(`topology.link_state.${dev.dev_status.t}`);
}

function attachPoint(dev: (typeof devs.value)[number]): string {
  if (dev.dev_kind === "bridge") {
    return t("topology.core.relation_downlink");
  }
  if (dev.controller_id !== undefined) {
    return dev.zone_type === IfaceZoneType.wan
      ? t("topology.core.relation_uplink")
      : t("topology.core.relation_downlink");
  }
  return t("topology.list_detached");
}

function serviceEntry(dev: (typeof devs.value)[number]): string {
  const s = new ServiceExhibitSwitch(dev as never);
  const list = [
    s.mss_clamp ? "MSS" : "",
    s.nat_config ? "NAT" : "",
    s.firewall ? "FW" : "",
    s.ipv6pd ? "PD" : "",
  ].filter(Boolean);
  return list.length ? list.join(" · ") : "—";
}

function selectDev(dev: (typeof devs.value)[number]) {
  selectedPeerId.value = null;
  selectedIndex.value = dev.index;
}

// 首次进来落到第一个已连接口；原型默认就停在 WAN 的详情上。
watch(
  devs,
  (list) => {
    if (
      selectedIndex.value !== null &&
      list.some((d) => d.index === selectedIndex.value)
    ) {
      return;
    }
    const preferred = list.find((d) => d.dev_status.t === "up") ?? list[0];
    selectedIndex.value = preferred?.index ?? null;
  },
  { immediate: true },
);

onMounted(() => {
  ifaceNodeStore.UPDATE_INFO();
  linkDiagStore.START();
  lldpStore.START();
});

onUnmounted(() => {
  linkDiagStore.STOP();
  lldpStore.STOP();
});

function refresh_all() {
  ifaceNodeStore.UPDATE_INFO();
  linkDiagStore.UPDATE_INFO();
  lldpStore.UPDATE_INFO();
}
</script>

<template>
  <div class="pg-page topology-page">
    <div class="pg-head">
      <div>
        <h2 class="pg-title">{{ t("routes.topology") }}</h2>
        <div class="pg-lede">{{ t("topology.page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_all" />
      <span class="pg-sp" />
    </div>

    <div class="pg-stats topology-stats">
      <div v-for="s in stats" :key="s.key" class="pg-stat">
        <div class="tp">
          <span class="ico" :data-tone="s.tone">
            <AppIcon :role="s.icon" :size="16" />
          </span>
          <span class="k">{{ s.label }}</span>
        </div>
        <div class="v">{{ s.value }}</div>
        <div class="f">{{ s.note || "--" }}</div>
      </div>
    </div>

    <section class="pg-card pg-board">
      <div class="pg-board__head">
        <strong>{{ t("topology.board_title") }}</strong>
        <span class="pg-sp" />
      </div>
      <div class="pg-board__body">
        <div class="pg-toolbar">
          <div
            class="pg-seg"
            role="group"
            :aria-label="t('topology.interfaces')"
          >
            <button
              type="button"
              :class="{ on: mode === 'graph' }"
              :aria-pressed="mode === 'graph'"
              @click="mode = 'graph'"
            >
              {{ t("topology.graph_view") }}
            </button>
            <button
              type="button"
              :class="{ on: mode === 'list' }"
              :aria-pressed="mode === 'list'"
              @click="mode = 'list'"
            >
              {{ t("topology.list_view") }}
            </button>
          </div>

          <span class="pg-sp" />

          <div
            v-if="mode === 'graph'"
            class="pg-tools"
            role="toolbar"
            :aria-label="t('topology.canvas_tools')"
          >
            <button
              type="button"
              data-testid="topology-fit-view"
              @click="fit_view"
            >
              {{ t("topology.fit_view") }}
            </button>
            <button type="button" @click="toggle_down">
              {{
                ifaceNodeStore.hide_down_dev
                  ? t("topology.show_down_devices")
                  : t("topology.hide_down_devices")
              }}
            </button>
            <button type="button" @click="ifaceNodeStore.TOGGLE_VIEW_LOCK">
              {{
                ifaceNodeStore.view_locked
                  ? t("topology.unlock_view")
                  : t("topology.lock_view")
              }}
            </button>
          </div>
        </div>

        <div
          v-if="mode === 'graph'"
          class="pg-canvas"
          :class="{ 'is-locked': ifaceNodeStore.view_locked }"
        >
          <NetFlow
            ref="flowRef"
            v-model:selected="selectedIndex"
            v-model:selected-peer="selectedPeerId"
            class="topology"
          />
        </div>
        <div v-if="mode === 'graph'" class="pg-legend-row">
          <span
            v-for="item in [
              { key: 'live', cls: 'live' },
              { key: 'idle', cls: 'idle' },
              { key: 'disabled', cls: 'disabled' },
              { key: 'broken', cls: 'broken' },
              { key: 'port', cls: 'port' },
            ]"
            :key="item.key"
            class="pg-legend-row__item"
          >
            <i :class="'pg-legend-row__line is-' + item.cls" />
            {{ t(`topology.legend.${item.key}`) }}
          </span>
        </div>

        <MobileInterfaceList v-if="mobile && mode === 'list'" />
        <table v-if="!mobile" class="pg-iftbl" data-testid="topology-list">
          <thead>
            <tr>
              <th>{{ t("topology.list_iface") }}</th>
              <th>{{ t("topology.list_zone") }}</th>
              <th>{{ t("topology.list_type") }}</th>
              <th>{{ t("topology.list_attach") }}</th>
              <th>{{ t("topology.list_link") }}</th>
              <th>{{ t("topology.list_link_diag") }}</th>
              <th>{{ t("topology.list_services") }}</th>
              <th>{{ t("topology.list_ops") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="d in devs"
              :key="d.index"
              :class="{ sel: d.index === selectedIndex }"
              @click="selectDev(d)"
            >
              <td>
                <span class="nm">{{ d.name }}</span>
              </td>
              <td>{{ zoneLabel(d.zone_type) }}</td>
              <td>{{ typeLabel(d) }}</td>
              <td class="dim">{{ attachPoint(d) }}</td>
              <td>
                <span
                  class="chip"
                  :data-tone="d.dev_status.t === 'up' ? 'mint' : 'gray'"
                >
                  <i class="dot" />
                  {{ linkStateLabel(d) }}
                </span>
              </td>
              <td>
                <LinkDiagBadge
                  v-if="linkDiagStore.get_by_name(d.name)?.physical"
                  :link="linkDiagStore.get_by_name(d.name)"
                />
                <span v-else class="dim">—</span>
              </td>
              <td class="dim">{{ serviceEntry(d) }}</td>
              <td class="ops">
                <button type="button" @click.stop="selectDev(d)">
                  {{ t("topology.detail_title") }}
                </button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <LldpNeighborSection />

    <PeerDetailCard
      v-if="selectedPeer"
      :key="selectedPeer.id"
      :peer="selectedPeer"
      :now="peer_now"
      :peers_on_iface="peerStore.sibling_count(selectedPeer)"
    />

    <section v-if="detailNode" class="pg-card pg-ifdet">
      <div class="pg-ifdet__head">
        <strong
          >{{ detailNode.name }} · {{ t("topology.detail_title") }}</strong
        >
        <span class="pg-ifdet__meta">
          {{ zoneLabel(detailNode.zone_type) }} · {{ typeLabel(detailNode) }} ·
          {{ linkStateLabel(detailNode) }}
        </span>
        <span class="pg-sp" />
      </div>
      <div class="pg-ifdet__body">
        <TopologyDetailPanel
          :key="detailNode.index"
          :node="detailNode"
          readonly
          @close="selectedIndex = null"
        />
      </div>
    </section>
  </div>
</template>

<style scoped>
/* 画布卡：卡头 16/600 + 12 说明；正文先放「拓扑图 / 列表」分段，再放画布 */
.pg-board {
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  min-height: 0;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
  overflow: hidden;
}
.pg-board__head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 16px 20px 0;
  flex: 0 0 auto;
}
.pg-board__head > strong {
  font-size: 16px;
  font-weight: 600;
  line-height: 20px;
  color: var(--hig-text);
}
.pg-board__note,
.pg-board__hint {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.pg-board__hint {
  white-space: nowrap;
}
.pg-board__body {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
  flex-direction: column;
  padding: 12px 20px 16px;
}
.pg-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
  min-height: 32px;
}
.pg-toolbar__hint {
  color: var(--hig-text3);
  font-size: 11.5px;
  white-space: nowrap;
}
.pg-tools {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
}
.pg-tools button {
  height: 28px;
  padding: 0 10px;
  border: 0;
  border-radius: calc(var(--hig-r-ctl) - 4px);
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
  white-space: nowrap;
}
.pg-tools button:hover {
  background: var(--hig-card);
  color: var(--hig-text);
}
.pg-canvas-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-top: 12px;
  flex: 0 0 auto;
}
.pg-canvas-head span {
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
}
.pg-canvas-head em {
  color: var(--hig-text3);
  font-size: 11px;
  font-style: normal;
}
.pg-canvas {
  position: relative;
  flex: 0 0 auto;
  height: 380px;
  margin-top: 6px;
  border: 1px solid var(--hig-separator);
  border-radius: 12px;
  background:
    radial-gradient(
        circle at 1px 1px,
        color-mix(in srgb, var(--hig-text3) 18%, transparent) 1px,
        transparent 0
      )
      0 0 / 18px 18px,
    var(--hig-field);
  overflow: hidden;
  box-shadow: inset 0 1px 3px rgb(7 19 31 / 5%);
}
.pg-canvas.is-locked {
  border-color: color-mix(in srgb, var(--hig-accent) 34%, var(--hig-separator));
}
.pg-legend-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 16px;
  padding: 10px 2px 0;
  color: var(--hig-text3);
  font-size: 11px;
}
.pg-legend-row__item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}
.pg-legend-row__line {
  width: 18px;
  height: 0;
  flex: none;
  border-top: 1.6px solid var(--hig-accent);
}
.pg-legend-row__line.is-idle {
  border-top-width: 1.2px;
  border-top-color: color-mix(in srgb, var(--hig-accent) 32%, transparent);
}
.pg-legend-row__line.is-disabled {
  border-top: 1.2px dotted var(--hig-warn);
}
.pg-legend-row__line.is-broken {
  border-top: 1.6px dashed var(--hig-err);
}
.pg-legend-row__line.is-port {
  width: 7px;
  height: 7px;
  border: 0;
  border-radius: 50%;
  background: var(--hig-accent);
}
.pg-seg {
  display: inline-flex;
  align-self: flex-start;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  flex: 0 0 auto;
}
.pg-seg button {
  height: 28px;
  padding: 0 12px;
  border: 0;
  border-radius: calc(var(--hig-r-ctl) - 4px);
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}
.pg-seg button.on {
  background: var(--hig-card);
  color: var(--hig-text);
  font-weight: 600;
  box-shadow: 0 1px 2px rgb(7 19 31 / 8%);
}
.pg-canvas > .topology {
  width: 100%;
  height: 100%;
}

.pg-canvas :deep(.topology-shell) {
  width: 100%;
  height: 100%;
  min-height: 0;
  margin-top: 0;
}

.pg-canvas :deep(.topology-flow) {
  min-height: 0;
  background: transparent;
}

@media (max-width: 1199px) {
  .pg-iftbl th,
  .pg-iftbl td {
    padding: 0 8px;
  }
  .pg-iftbl th:nth-child(1) {
    width: 110px;
  }
  .pg-iftbl th:nth-child(2),
  .pg-iftbl th:nth-child(3) {
    width: 72px;
  }
  .pg-iftbl th:nth-child(4) {
    width: 120px;
  }
  .pg-iftbl th:nth-child(5) {
    width: 92px;
  }
  .pg-iftbl th:nth-child(6) {
    width: 140px;
  }
  .pg-iftbl th:nth-child(7) {
    width: 84px;
  }
}

@media (max-width: 900px) {
  .pg-canvas {
    height: 320px;
  }
  .pg-toolbar {
    flex-wrap: wrap;
  }
  .pg-toolbar__hint {
    white-space: normal;
  }
}

/* 接口列表：原型同款七列，行高 40，操作两处都落到下面详情卡 */
.pg-iftbl {
  width: 100%;
  margin-top: 10px;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: 13px;
  color: var(--hig-text2);
}
.pg-iftbl th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 500;
  text-align: left;
}
.pg-iftbl td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pg-iftbl tr.sel td {
  background: var(--hig-selected);
}
.pg-iftbl .nm {
  color: var(--hig-text);
  font-weight: 600;
}
.pg-iftbl .dim {
  color: var(--hig-text3);
}
.pg-iftbl .chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 20px;
  padding: 0 7px;
  border-radius: 999px;
  background: var(--hig-hover);
  color: var(--hig-text2);
  font-size: 11px;
}
.pg-iftbl .chip[data-tone="mint"] {
  background: color-mix(in srgb, var(--hig-ok) 12%, transparent);
  color: var(--hig-ok);
}
.pg-iftbl .dot {
  width: 6px;
  height: 6px;
  border-radius: 999px;
  background: currentColor;
}
.pg-iftbl .ops button {
  border: 0;
  background: transparent;
  color: var(--hig-accent);
  font: inherit;
  cursor: pointer;
  padding: 0;
}
.pg-iftbl .sep {
  padding: 0 4px;
  color: var(--hig-text3);
}
.pg-iftbl th:nth-child(1) {
  width: 130px;
}
.pg-iftbl th:nth-child(2) {
  width: 88px;
}
.pg-iftbl th:nth-child(3) {
  width: 88px;
}
.pg-iftbl th:nth-child(4) {
  width: 148px;
}
.pg-iftbl th:nth-child(5) {
  width: 108px;
}
.pg-iftbl th:nth-child(6) {
  width: 124px;
}
.pg-iftbl th:nth-child(7) {
  width: 172px;
}
.pg-iftbl th:nth-child(8) {
  width: 92px;
}

/* 接口详情卡：标题+元信息在卡头，正文整幅铺开，不再是右侧浮层 */
.pg-ifdet {
  flex: 0 0 auto;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
  overflow: hidden;
}
.pg-ifdet__head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 16px 20px 0;
}
.pg-ifdet__head > strong {
  font-size: 16px;
  font-weight: 600;
  line-height: 20px;
  color: var(--hig-text);
}
.pg-ifdet__meta {
  font-size: 12px;
  line-height: 16px;
  color: var(--hig-text3);
}
.pg-ifdet__link {
  border: 0;
  background: transparent;
  color: var(--hig-accent);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}
.pg-ifdet__body {
  padding: 12px 20px 20px;
}
.pg-ifdet__body :deep(.service-list) {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
  padding: 0;
  border: 0;
  border-radius: 0;
}
.pg-ifdet__body :deep(.service-list h4) {
  display: block;
  grid-column: 1 / -1;
  margin: 0;
  padding: 0;
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
  line-height: 16px;
  white-space: normal;
  overflow-wrap: anywhere;
}
.pg-ifdet__body :deep(.n-card.topology-detail__card--plain) {
  border: 0;
  background: transparent;
  box-shadow: none;
}
.pg-ifdet__body :deep(.n-card.topology-detail__card--plain > .n-card-header) {
  padding: 0 0 10px;
  border: 0;
}
.pg-ifdet__body :deep(.n-card-header__main) {
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
  line-height: 16px;
}
.pg-ifdet__body :deep(.n-card.topology-detail__card--plain > .n-card__content) {
  padding: 0;
}
.pg-ifdet__body :deep(.service-row) {
  display: flex;
  min-height: 0;
  height: auto;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding: 10px 12px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  text-align: start;
}
/* 服务入口是并排三列小卡（原型 .ifsrv .s），不需要行间分隔线 */
.pg-ifdet__body :deep(.service-row + .service-row) {
  border-top: 1px solid var(--hig-separator);
}
.pg-ifdet__body :deep(.service-row .n-icon) {
  display: none;
}
.pg-ifdet__body :deep(.service-state) {
  font-size: 11.5px;
}
.pg-ifdet__body :deep(.topology-detail__content-inner) {
  padding: 0;
}

.pg-ifdet__body :deep(.topology-detail-shell) {
  display: block;
  height: auto;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  overflow: visible;
}
.pg-ifdet__body :deep(.topology-detail) {
  width: 100%;
  height: auto;
  border-radius: 0;
  background: transparent;
  backdrop-filter: none;
  overflow: visible;
}
.pg-ifdet__body :deep(.topology-detail__header) {
  display: none;
}
.pg-ifdet__body :deep(.topology-detail__content) {
  height: auto;
  max-height: none;
  overflow: visible;
}
.pg-ifdet__body :deep(.topology-detail__content-inner) {
  width: auto;
}
.pg-ifdet__body :deep(.topology-detail__rail-shell) {
  display: flex;
  width: 100%;
  height: auto;
  padding: 0;
  border-right: 0;
  background: transparent;
  margin-bottom: 12px;
}
.pg-ifdet__body :deep(.topology-detail__rail) {
  width: 100%;
  height: auto;
  flex-direction: row;
  flex-wrap: wrap;
  align-items: stretch;
  gap: 8px;
}
.pg-ifdet__body :deep(.topology-detail__rail-caption) {
  display: block;
  width: 100%;
  padding: 0 0 10px;
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
  line-height: 16px;
  text-align: left;
  letter-spacing: 0;
}
.pg-ifdet__body :deep(.topology-detail__rail-button) {
  width: auto;
  height: 32px;
  padding: 0 14px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 500;
}
.pg-ifdet__body :deep(.topology-detail__rail-button:hover) {
  border-color: var(--hig-accent);
  color: var(--hig-text);
  transform: none;
}
</style>
