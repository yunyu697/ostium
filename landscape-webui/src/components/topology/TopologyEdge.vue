<script setup lang="ts">
import { computed } from "vue";
import type { EdgeProps } from "@vue-flow/core";
import { useIfaceNodeStore } from "@/stores/iface_node";

const props = defineProps<EdgeProps>();
const ifaceNodeStore = useIfaceNodeStore();

const CORE_ID = "core";

/** 应用托管口不画端口点：它是应用创建并锁定的接线，不是用户可插拔的网口。
    只影响端点圆点，边本身仍保留，用来表达核心到应用 TUN 的实际链路。 */
function is_app_endpoint(id: string | undefined): boolean {
  if (id === undefined || id === CORE_ID) {
    return false;
  }
  const index = Number(id);
  if (Number.isNaN(index)) {
    return false;
  }
  const dev = ifaceNodeStore.visible_net_devs.find(
    (item) => item.index === index,
  );
  return dev !== undefined && ifaceNodeStore.app_wiring_by_iface.has(dev.name);
}

const hide_start_cap = computed(() => is_app_endpoint(props.source));
const hide_end_cap = computed(() => is_app_endpoint(props.target));

const state = computed(
  () => (props.data?.state as string | undefined) ?? "live",
);
const is_bridge = computed(
  () => props.data?.kind === "bridge" || props.data?.relation === "bridge",
);
/** LLDP 对端边：来源是被动发现，不是本机配置出来的接线，形态必须区分。 */
const is_peer = computed(() => props.data?.relation === "lldp");
/** 上联边代表 WAN 链路对象：给一条宽命中区，点线即打开链路面板。 */
const is_uplink = computed(() => props.data?.relation === "uplink");

/** 核心节点是 120×92 的竖排块：44px 圆环在上半部，环心比节点中心高 20px。
    普通接口卡直接用 Vue Flow 给的边中点（节点左右缘、垂直居中）。 */
function is_core(id: string | undefined) {
  return id === CORE_ID;
}

const geometry = computed(() => {
  let sx = props.sourceX;
  let sy = props.sourceY;
  let tx = props.targetX;
  let ty = props.targetY;
  if (is_core(props.source)) {
    sx -= 38;
  }
  if (is_core(props.target)) {
    tx += 38;
  }
  const dx = Math.max(0, tx - sx);
  const out = Math.min(34, Math.max(12, dx * 0.34));
  const inx = Math.min(44, Math.max(10, dx * 0.44));
  const d = `M ${sx} ${sy} C ${sx + out} ${sy}, ${tx - inx} ${ty}, ${tx} ${ty}`;
  return { start: { x: sx, y: sy }, end: { x: tx, y: ty }, d };
});
</script>

<template>
  <g
    class="topo-edge"
    :class="[
      `state-${state}`,
      {
        'is-selected': props.selected,
        'is-bridge': is_bridge,
        'is-peer': is_peer,
      },
    ]"
  >
    <path v-if="is_uplink" :d="geometry.d" class="topo-edge__hit" />
    <path :d="geometry.d" class="topo-edge__line" />
    <!-- 端口点：实心对应 live / idle，空心环对应 disabled / broken（linkEdges 1277–1283） -->
    <circle
      v-if="
        !is_peer && (state === 'live' || state === 'idle') && !hide_start_cap
      "
      :cx="geometry.start.x"
      :cy="geometry.start.y"
      r="3.2"
      class="topo-edge__cap is-filled"
    />
    <circle
      v-if="!is_peer && (state === 'live' || state === 'idle') && !hide_end_cap"
      :cx="geometry.end.x"
      :cy="geometry.end.y"
      r="3.2"
      class="topo-edge__cap is-filled"
    />
    <circle
      v-if="(state === 'disabled' || state === 'broken') && !hide_start_cap"
      :cx="geometry.start.x"
      :cy="geometry.start.y"
      r="3.2"
      class="topo-edge__cap is-ring"
    />
    <circle
      v-if="(state === 'disabled' || state === 'broken') && !hide_end_cap"
      :cx="geometry.end.x"
      :cy="geometry.end.y"
      r="3.2"
      class="topo-edge__cap is-ring"
    />
    <!-- 原型「已连接 · 有数据」的线上有流动光点（IFEDGES live → fdot，1440 行） -->
    <circle v-if="state === 'live'" class="topo-edge__dot" r="2.4">
      <animateMotion
        :path="geometry.d"
        :dur="'2.4s'"
        repeatCount="indefinite"
      />
    </circle>
  </g>
</template>

<style scoped>
.topo-edge__line {
  fill: none;
  stroke: var(--topology-flow-edge, #79747e);
  stroke-width: 1.2;
  stroke-linecap: round;
  stroke-opacity: 0.72;
  transition:
    stroke-opacity 0.18s ease,
    stroke-width 0.18s ease;
}

.topo-edge__hit {
  fill: none;
  stroke: transparent;
  stroke-width: 18;
  pointer-events: stroke;
  cursor: pointer;
}

.topo-edge:has(.topo-edge__hit):hover .topo-edge__line {
  stroke-width: 2.4;
  stroke-opacity: 1;
}

/* 已连接 · 有数据：主色细实线 + 流动光点 */
.state-live .topo-edge__line {
  stroke: var(--topology-flow-edge-active, currentColor);
  stroke-width: 1.6;
  stroke-opacity: 0.9;
}

/* 已连接 · 无数据：主色但压淡，仍是实线 */
.state-idle .topo-edge__line {
  stroke: var(--topology-flow-edge-active, currentColor);
  stroke-width: 1.2;
  stroke-opacity: 0.32;
}

/* 已连接 · 未启用：琥珀点线 */
.state-disabled .topo-edge__line {
  stroke: var(--hig-warn);
  stroke-width: 1.2;
  stroke-dasharray: 3 6;
  stroke-opacity: 0.8;
}

/* 已接线 · 对端不通：err 虚线 */
.state-broken .topo-edge__line {
  stroke: var(--hig-err);
  stroke-width: 1.4;
  stroke-opacity: 0.85;
  stroke-dasharray: 6 8;
}

/* 网桥成员关系恒为虚线（原型 IFEDGES dash:1），颜色仍按线态 */
.is-bridge .topo-edge__line {
  stroke-dasharray: 6 5;
  stroke-opacity: 0.7;
}

/* LLDP 对端线：来源是邻居自报，不是本机接线——细点线 + 压淡，且不带流动光点 */
.is-peer .topo-edge__line {
  stroke-dasharray: 2 4;
  stroke-opacity: 0.55;
}

.is-peer.is-selected .topo-edge__line {
  stroke-dasharray: none;
  stroke-opacity: 0.95;
}

.topo-edge__cap {
  pointer-events: none;
}

.is-filled {
  fill: var(--topology-flow-edge-active, currentColor);
  opacity: 0.9;
}

.state-idle .is-filled {
  opacity: 0.32;
}

.is-ring {
  fill: none;
  stroke-width: 1.3;
}

.state-disabled .is-ring {
  stroke: var(--hig-warn);
}

.state-broken .is-ring {
  stroke: var(--hig-err);
}

.topo-edge {
  cursor: pointer;
}

.topo-edge:hover .topo-edge__line {
  stroke-opacity: 1;
}

.topo-edge.is-selected .topo-edge__line {
  stroke: var(--topology-flow-edge-active, currentColor);
  stroke-opacity: 1;
  stroke-width: 2;
  stroke-dasharray: none;
}

.topo-edge__dot {
  fill: color-mix(
    in srgb,
    var(--topology-flow-edge-active, currentColor) 72%,
    transparent
  );
  stroke: none;
}

@media (prefers-reduced-motion: reduce) {
  .topo-edge__dot {
    display: none;
  }
}
</style>
