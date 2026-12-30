<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import LinkDiagBadge from "@/components/topology/LinkDiagBadge.vue";
import LldpNeighborSection from "@/components/topology/LldpNeighborSection.vue";
import MobileInterfaceList from "@/components/topology/MobileInterfaceList.vue";
import NetFlow from "@/components/topology/NetFlow.vue";
import PeerDetailCard from "@/components/topology/PeerDetailCard.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import { useMobileLayout } from "@/composables/useMobileLayout";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useLinkDiagStore } from "@/stores/linkDiag";
import { useLldpStore } from "@/stores/lldpNeighbors";
import { useTopologyPeerStore } from "@/stores/topologyPeers";
import {
  format_link_speed,
  link_is_down,
  link_verdict,
} from "@/lib/network/link_diag";
import { ServiceExhibitSwitch } from "@/lib/network/services";
import { topology_node_count } from "@/lib/topology/node_count";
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
const router = useRouter();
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
const canvasRef = ref<HTMLElement | null>(null);

const loadError = computed(() => {
  const failed =
    ifaceNodeStore.loadState === "failed" ||
    linkDiagStore.load_state === "failed" ||
    lldpStore.load_state === "failed";
  if (!failed) return "";
  return (
    [linkDiagStore.error, lldpStore.error].filter(Boolean).join(" · ") ||
    t("common.load_error")
  );
});

function fit_view() {
  flowRef.value?.fit_view();
}

/* 画布宽度变了（拖侧栏、开/关 420 面板）布局会重排，视口必须重新适配，
   否则宽屏排出来的 3 列会被窄画布直接切掉右半边。 */
let fit_timer: number | undefined;
let canvas_observer: ResizeObserver | null = null;
function schedule_fit() {
  if (fit_timer !== undefined) window.clearTimeout(fit_timer);
  fit_timer = window.setTimeout(() => fit_view(), 160);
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

/* ---- T6 骨架（N43）：选中读数放画布右侧 420，未选中即 0 宽不占位 ---- */
const panel_open = computed(
  () => detailNode.value !== null || selectedPeer.value !== null,
);
const link_of = (name: string) => linkDiagStore.get_by_name(name);
/** 四读数全部取自已有的 link_diag 与节点快照；读不到的落「—」，不印 0。 */
const panel_readings = computed(() => {
  const dev = detailNode.value;
  if (dev === null) return [];
  const link = link_of(dev.name);
  const duplex = link?.duplex ?? null;
  return [
    {
      key: "speed",
      label: t("topology.sel.speed"),
      value: format_link_speed(link?.speed_mbps),
      note: duplex === null ? "" : String(duplex),
    },
    {
      key: "mtu",
      label: t("topology.sel.mtu"),
      value: link?.mtu == null ? "—" : String(link.mtu),
      note: "",
    },
    {
      key: "zone",
      label: t("topology.sel.zone"),
      value: zoneLabel(dev.zone_type),
      note: typeLabel(dev),
    },
    {
      key: "attach",
      label: t("topology.sel.attach"),
      value: attachPoint(dev),
      note: dev.controller_name ?? "",
    },
  ];
});
const panel_mac = computed(() => {
  const dev = detailNode.value;
  const mac =
    link_of(dev?.name ?? "")?.mac ?? dev?.perm_mac ?? dev?.mac ?? null;
  return mac === null || mac === "" ? "—" : String(mac);
});
const panel_peers = computed(() => {
  const dev = detailNode.value;
  if (dev === null) return [];
  return peerStore.by_iface.get(dev.name) ?? [];
});
const panel_services = computed(() =>
  detailNode.value === null ? "—" : serviceEntry(detailNode.value),
);
/** 对端 TTL 按最后一次采样时间算剩余秒，负数说明快照已过期（照实写，不补成 0）。 */
const panel_peer_ttl = computed(() => {
  const peer = selectedPeer.value;
  if (peer === null || peer.links.length === 0) return "—";
  const left = peer.links[0].expires_at - peer_now.value;
  return `${left}s`;
});
const settings_href = computed(() =>
  detailNode.value === null
    ? "/net-settings"
    : `/net-settings?iface=${encodeURIComponent(detailNode.value.name)}`,
);
/** LLDP 被动发现的边数：画布上对端节点全由它派生，图例里的「发现方式」按实数写。 */
const lldp_peers = computed(() => lldpStore.snapshot?.neighbors.length ?? 0);
const lldp_at = computed(() =>
  lldpStore.snapshot === null
    ? ""
    : new Date(lldpStore.snapshot.collected_at * 1000).toLocaleTimeString(),
);

function close_panel() {
  selectedIndex.value = null;
  selectedPeerId.value = null;
}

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
    const key = `topology.sel.app_wiring_state_${wiring.state}`;
    return te(key) ? t(key) : t("topology.sel.app_wiring_unknown");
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

// 首屏不预选：画布要先以主体出现，面板只在点中节点后才滑出（C23）。
watch(
  devs,
  (list) => {
    if (
      selectedIndex.value !== null &&
      !list.some((d) => d.index === selectedIndex.value)
    ) {
      selectedIndex.value = null;
    }
  },
  { immediate: true },
);

/* 节点集合或选中变化会让布局重排（选中会顶出 420 面板），视口必须跟一次适配；
   首次进入 vue-flow 还没量完尺寸，所以延后再补一次。 */
watch([devs, selectedIndex, selectedPeerId], () => schedule_fit(), {
  flush: "post",
});

onMounted(() => {
  void ifaceNodeStore.UPDATE_INFO().catch(() => {});
  linkDiagStore.START();
  lldpStore.START();
  if (canvasRef.value !== null) {
    canvas_observer = new ResizeObserver(schedule_fit);
    canvas_observer.observe(canvasRef.value);
  }
  schedule_fit();
  window.setTimeout(schedule_fit, 400);
});

onUnmounted(() => {
  if (fit_timer !== undefined) window.clearTimeout(fit_timer);
  canvas_observer?.disconnect();
  canvas_observer = null;
  linkDiagStore.STOP();
  lldpStore.STOP();
});

function refresh_all() {
  void ifaceNodeStore.UPDATE_INFO().catch(() => {});
  void linkDiagStore.UPDATE_INFO().catch(() => {});
  void lldpStore.UPDATE_INFO().catch(() => {});
}
</script>

<template>
  <div class="pg-page topology-page">
    <div class="pg-head">
      <div>
        <h2 class="pg-title">{{ t("routes.topology") }}</h2>
        <div class="pg-lede">{{ t("topology.page_lede") }}</div>
        <div class="pg-head__meta" data-testid="topology-meta">
          {{
            t("topology.head_meta", {
              nodes: topology_node_count(devs.length, lldp_peers),
              peers: lldp_peers,
              at: lldp_at || "—",
            })
          }}
        </div>
      </div>
      <PageFresh @refresh="refresh_all" />
      <div class="pg-actions">
        <n-button
          type="primary"
          size="small"
          @click="router.push({ name: 'routes.net-settings' })"
        >
          {{ t("topology.act_net_settings") }}
        </n-button>
      </div>
      <span class="pg-sp" />
    </div>

    <n-alert v-if="loadError" type="error" class="topo-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refresh_all">
        {{ t("common.retry") }}
      </button>
    </n-alert>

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

        <div v-if="mode === 'graph'" class="pg-graph">
          <div
            ref="canvasRef"
            class="pg-canvas"
            :class="{ 'is-locked': ifaceNodeStore.view_locked }"
          >
            <NetFlow
              ref="flowRef"
              v-model:selected="selectedIndex"
              v-model:selected-peer="selectedPeerId"
              class="topology"
            />
            <div class="pg-canvas__note">
              {{ t("topology.canvas_note") }}
            </div>
          </div>

          <!-- 选中读数：画布右侧 420，未选中不占位（C23） -->
          <aside v-if="panel_open" class="pg-sel" data-testid="topology-panel">
            <div class="pg-sel__head">
              <i
                :class="'pg-sel__dot is-' + (selectedPeer ? 'peer' : 'node')"
              />
              <b>{{
                detailNode?.name ??
                selectedPeer?.system_name ??
                selectedPeer?.chassis_id ??
                ""
              }}</b>
              <span class="pg-sel__meta">{{
                detailNode
                  ? linkStateLabel(detailNode)
                  : t("topology.sel.lldp_peer")
              }}</span>
              <button
                type="button"
                class="pg-sel__x"
                :aria-label="t('topology.sel.close')"
                @click="close_panel"
              >
                ×
              </button>
            </div>

            <div class="pg-sel__body">
              <!-- 选中对端：面板换成本地口侧的读数（对端自报字段只做标注，不写入配置） -->
              <template v-if="selectedPeer">
                <div class="pg-sel__sec">{{ t("topology.sel.peer") }}</div>
                <div class="pg-sel__rows">
                  <div class="pg-sel__row">
                    <span class="k">{{ t("topology.sel.chassis") }}</span>
                    <span class="v mono">{{ selectedPeer.chassis_id }}</span>
                  </div>
                  <div class="pg-sel__row">
                    <span class="k">{{ t("topology.sel.peer_name") }}</span>
                    <span class="v">{{ selectedPeer.system_name ?? "—" }}</span>
                  </div>
                  <div
                    v-for="l in selectedPeer.links"
                    :key="l.iface"
                    class="pg-sel__row"
                  >
                    <span class="k">{{ l.iface }}</span>
                    <span class="v"
                      >{{ l.port_id }} · {{ l.port_desc ?? "—" }}</span
                    >
                  </div>
                  <div class="pg-sel__row">
                    <span class="k">{{ t("topology.sel.ttl") }}</span>
                    <span class="v">{{ panel_peer_ttl }}</span>
                  </div>
                </div>
              </template>
              <template v-else>
                <div class="pg-sel__sec">{{ t("topology.sel.now") }}</div>
                <div class="pg-sel__kv">
                  <div
                    v-for="r in panel_readings"
                    :key="r.key"
                    class="pg-sel__cell"
                  >
                    <span class="k">{{ r.label }}</span>
                    <span class="v">{{ r.value }}</span>
                    <span v-if="r.note" class="n">{{ r.note }}</span>
                  </div>
                </div>

                <div class="pg-sel__sec">{{ t("topology.sel.l2") }}</div>
                <div class="pg-sel__rows">
                  <div class="pg-sel__row">
                    <span class="k">{{ t("topology.sel.mac") }}</span>
                    <span class="v mono">{{ panel_mac }}</span>
                  </div>
                  <div class="pg-sel__row">
                    <span class="k">{{ t("topology.sel.services") }}</span>
                    <span class="v">{{ panel_services }}</span>
                  </div>
                </div>

                <div class="pg-sel__sec">{{ t("topology.sel.lldp") }}</div>
                <div v-if="panel_peers.length === 0" class="pg-sel__empty">
                  {{ t("topology.sel.no_peer") }}
                  <router-link class="list-act" :to="settings_href">
                    {{ t("topology.sel.settings") }}
                  </router-link>
                </div>
                <div v-else class="pg-sel__peers">
                  <button
                    v-for="p in panel_peers"
                    :key="p.id"
                    type="button"
                    class="pg-sel__peer"
                    @click="selectedPeerId = p.id"
                  >
                    <span class="nm">{{ p.system_name ?? p.chassis_id }}</span>
                    <span class="meta">{{ p.chassis_id }}</span>
                  </button>
                </div>
              </template>
            </div>

            <div class="pg-sel__foot">
              <router-link
                v-if="!selectedPeer"
                class="list-act"
                :to="settings_href"
                >{{ t("topology.sel.settings") }}</router-link
              >
              <button
                v-if="detailNode"
                type="button"
                class="list-act"
                @click="selectedPeerId = panel_peers[0]?.id ?? null"
                :disabled="panel_peers.length === 0"
              >
                {{ t("topology.sel.open_peer") }}
              </button>
            </div>
          </aside>
        </div>

        <div v-if="mode === 'graph'" class="pg-legend-band">
          <div class="pg-legend-band__t">
            {{ t("topology.legend_band.title") }}
            <span>{{ t("topology.legend_band.note") }}</span>
          </div>
          <div class="pg-legend-band__cols">
            <div>
              <div class="psec">{{ t("topology.legend_band.line") }}</div>
              <span
                v-for="item in [
                  { key: 'live', cls: 'live' },
                  { key: 'idle', cls: 'idle' },
                  { key: 'disabled', cls: 'disabled' },
                  { key: 'broken', cls: 'broken' },
                ]"
                :key="item.key"
                class="pg-legend-band__item"
              >
                <i :class="'pg-legend-band__line is-' + item.cls" />
                {{ t(`topology.legend.${item.key}`) }}
              </span>
            </div>
            <div>
              <div class="psec">{{ t("topology.legend_band.discover") }}</div>
              <div class="pg-legend-band__text">
                {{
                  t("topology.legend_band.discover_text", {
                    count: lldp_peers,
                    at: lldp_at,
                  })
                }}
              </div>
            </div>
            <div>
              <div class="psec">{{ t("topology.legend_band.read") }}</div>
              <div class="pg-legend-band__text">
                {{ t("topology.legend_band.read_text") }}
              </div>
            </div>
          </div>
        </div>

        <MobileInterfaceList v-if="mobile && mode === 'list'" />
        <table
          v-if="mode === 'list'"
          class="pg-iftbl"
          data-testid="topology-list"
        >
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
  </div>
</template>

<style scoped>
/* 画布卡：卡头 16/600 + 12 说明；正文先放「拓扑图 / 列表」分段，再放画布 */
.pg-board {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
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
/* 画布主体（N43）：图形模式 = 左画布 + 右 420 选中读数。
   高度按视口 62vh 显式给定（稿侧要求画布占视口 ≥60%，两档都按同一比例、不改窗口凑一屏）。 */
.pg-graph {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
  height: 62vh;
  min-height: 460px;
  flex: 0 0 auto;
  margin-top: 6px;
}
.pg-graph:has(.pg-sel) {
  grid-template-columns: minmax(0, 1fr) 420px;
}
.pg-canvas {
  position: relative;
  flex: 1 1 auto;
  height: 100%;
  min-height: 0;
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
.pg-canvas__note {
  position: absolute;
  left: 12px;
  bottom: 10px;
  z-index: 2;
  padding: 4px 8px;
  border-radius: 6px;
  background: color-mix(in srgb, var(--hig-card) 88%, transparent);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 15px;
  pointer-events: none;
}
.pg-canvas.is-locked {
  border-color: color-mix(in srgb, var(--hig-accent) 34%, var(--hig-separator));
}
/* 选中读数面板：只在选中后出现，420 宽，头/身/脚三段 */
.pg-sel {
  display: flex;
  min-width: 0;
  flex-direction: column;
  border: 1px solid var(--hig-separator);
  border-radius: 12px;
  background: var(--hig-card);
  overflow: hidden;
}
.pg-sel__head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 14px 14px 12px;
  border-bottom: 1px solid var(--hig-separator);
  flex: 0 0 auto;
}
.pg-sel__dot {
  width: 8px;
  height: 8px;
  flex: none;
  border-radius: 50%;
  background: var(--hig-accent);
}
.pg-sel__dot.is-peer {
  background: var(--hig-warn);
}
.pg-sel__head > b {
  font-size: 15px;
  font-weight: 600;
  color: var(--hig-text);
}
.pg-sel__meta {
  color: var(--hig-text3);
  font-size: 11.5px;
}
.pg-sp {
  flex: 1 1 auto;
}
.pg-sel__x {
  margin-left: auto;
  width: 24px;
  height: 24px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--hig-text3);
  font: inherit;
  font-size: 15px;
  line-height: 1;
  cursor: pointer;
}
.pg-sel__x:hover {
  background: var(--hig-field);
  color: var(--hig-text);
}
.pg-sel__body {
  flex: 1 1 auto;
  min-height: 0;
  padding: 12px 14px 14px;
  overflow-y: auto;
}
.pg-sel__sec {
  margin: 0 0 8px;
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
}
.pg-sel__kv {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 14px;
}
.pg-sel__cell {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
  padding: 8px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
}
.pg-sel__cell .k {
  color: var(--hig-text3);
  font-size: 11px;
}
.pg-sel__cell .v {
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 600;
}
.pg-sel__cell .n {
  color: var(--hig-text3);
  font-size: 11px;
}
.pg-sel__rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.pg-sel__row {
  display: flex;
  align-items: baseline;
  gap: 10px;
  font-size: 12px;
  line-height: 17px;
}
.pg-sel__row .k {
  width: 96px;
  flex: none;
  color: var(--hig-text3);
}
.pg-sel__row .v {
  min-width: 0;
  color: var(--hig-text);
  overflow-wrap: anywhere;
}
.pg-sel__row .v.mono,
.pg-sel__body .mono {
  font-family: var(--hig-font-mono, ui-monospace, SFMono-Regular, monospace);
}
.pg-sel__empty {
  padding: 8px 0 0;
  color: var(--hig-text3);
  font-size: 12px;
}
.pg-sel__peers {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 8px;
}
.pg-sel__peer {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 6px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  color: var(--hig-text);
  font: inherit;
  font-size: 12px;
  text-align: start;
  cursor: pointer;
}
.pg-sel__peer:hover {
  border-color: var(--hig-accent);
}
.pg-sel__peer .meta {
  margin-left: auto;
  color: var(--hig-text3);
}
.pg-sel__foot {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 10px 14px;
  border-top: 1px solid var(--hig-separator);
  flex: 0 0 auto;
}
/* 图例带：稿侧 168 高四列；这里三列（线型 / 发现方式 / 读图）都有源 */
.pg-legend-band {
  display: flex;
  height: 168px;
  flex: 0 0 168px;
  flex-direction: column;
  gap: 10px;
  margin-top: 12px;
  padding: 14px 16px;
  border: 1px solid var(--hig-separator);
  border-radius: 12px;
  background: var(--hig-card);
  overflow: hidden;
}
.pg-legend-band__t {
  display: flex;
  align-items: baseline;
  gap: 8px;
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
}
.pg-legend-band__t > span {
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 400;
}
.pg-legend-band__cols {
  display: grid;
  grid-template-columns: 1.2fr 1fr 1fr;
  gap: 16px;
  min-height: 0;
}
.pg-legend-band__cols .psec {
  margin-bottom: 8px;
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
}
.pg-legend-band__item {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
  color: var(--hig-text2);
  font-size: 11.5px;
  white-space: nowrap;
}
.pg-legend-band__line {
  width: 22px;
  height: 0;
  flex: none;
  border-top: 2px solid var(--hig-accent);
}
.pg-legend-band__line.is-idle {
  border-top-width: 1.5px;
  border-top-color: color-mix(in srgb, var(--hig-accent) 34%, transparent);
}
.pg-legend-band__line.is-disabled {
  border-top: 1.5px dotted var(--hig-warn);
}
.pg-legend-band__line.is-broken {
  border-top: 2px dashed var(--hig-err);
}
.pg-legend-band__text {
  color: var(--hig-text2);
  font-size: 11.5px;
  line-height: 17px;
}
.pg-legend-band__text > span {
  color: var(--hig-text3);
}
.pg-head__meta {
  margin-top: 4px;
  color: var(--hig-text3);
  font-size: 11.5px;
}
/* 托底：`.pg-page > *` 在 hig.css 里被钉成 flex:0 0 auto，画布卡的高度由上面的 62vh 决定。 */
.topology-page {
  display: flex;
  flex-direction: column;
  min-height: 0;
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
</style>
