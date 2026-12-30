/**
 * U2 判据的机核：拓扑页「可操作的可视化」对象样板。
 *
 * 三类对象必须同时有「图上直达入口 + 真实写入口 + 写后回读」：
 *   1. 端口/接口：右侧 TopologyDetailPanel（与移动端抽屉同一组件）启停/接线/服务；
 *   2. 对端设备：右侧对端面板直接收编 / 撤销确认（只写确认台账）；
 *   3. WAN 链路：点上联线打开 WAN 口面板，链路段保存运营商/额定带宽并回读。
 * 另锁 1440 桌面右侧栏与 ≤960 单列回落，防止面板在 760/390 挤出横向滚动。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/views/Topology.vue",
    "/src/components/topology/TopologyDetailPanel.vue",
    "/src/components/topology/TopologyLinkOps.vue",
    "/src/components/topology/FlowNode.vue",
    "/src/components/topology/NetFlow.vue",
    "/src/components/topology/TopologyEdge.vue",
    "/src/stores/lldpNeighbors.ts",
  ],
  { query: "?raw", import: "default", eager: true },
) as Record<string, string>;

function src(path: string): string {
  const text = SOURCES[path];
  if (text === undefined) throw new Error(`missing source ${path}`);
  return text;
}

function templateOf(raw: string): string {
  const a = raw.indexOf("<template>");
  const b = raw.lastIndexOf("</template>");
  return a === -1 || b === -1 ? "" : raw.slice(a, b);
}

describe("U2 拓扑页对象操作样板", () => {
  it("端口对象：桌面右侧栏直接挂可操作面板，写后刷新节点", () => {
    const topo = src("/src/views/Topology.vue");
    const tpl = templateOf(topo);
    expect(tpl).toMatch(/<TopologyDetailPanel\b/);
    expect(tpl).toMatch(/:node="detailNode"/);
    expect(tpl).toMatch(/\bin-drawer\b/);
    expect(topo).not.toContain("panel_readings");

    const panel = src("/src/components/topology/TopologyDetailPanel.vue");
    expect(panel).toContain("changeDeviceStatus");
    expect(panel).toContain("saveWiring");
    expect(panel).toContain("ifaceNodeStore.UPDATE_INFO");
  });

  it("对端设备对象：选中对端后按链接状态出收编/撤销按钮", () => {
    const topo = src("/src/views/Topology.vue");
    const tpl = templateOf(topo);
    expect(tpl).toContain('data-testid="topology-peer-claim"');
    expect(tpl).toContain('data-testid="topology-peer-unclaim"');
    expect(tpl).toContain('data-testid="topology-peer-retry"');
    expect(tpl).toContain("peer_link_states");
    expect(topo).toContain("lldpStore.CLAIM_PEER_LINK");
    expect(topo).toContain("lldpStore.UNCLAIM_LINK");
    expect(topo).toContain("peer_link_claim_state");

    const store = src("/src/stores/lldpNeighbors.ts");
    expect(store).toContain("async function CLAIM_PEER_LINK");
    expect(store).toContain("await UPDATE_DIFF()");
    expect(store).toMatch(/CLAIM_PEER_LINK\s*,/);
  });

  it("WAN 链路对象：点上联线开 WAN 口面板，链路段保存并回读", () => {
    const netflow = src("/src/components/topology/NetFlow.vue");
    expect(netflow).toContain("onEdgeClick");
    expect(netflow).toContain('edge.data?.relation !== "uplink"');
    expect(netflow).toContain(":elements-selectable=\"true\"");

    const edge = src("/src/components/topology/TopologyEdge.vue");
    expect(edge).toContain("topo-edge__hit");
    expect(edge).toContain("is_uplink");

    const panel = src("/src/components/topology/TopologyDetailPanel.vue");
    const panel_tpl = templateOf(panel);
    expect(panel_tpl).toMatch(/<TopologyLinkOps\b/);
    expect(panel_tpl).toMatch(/:link="node_link"/);
    expect(panel_tpl).toContain('@saved="refreshGraph"');

    const link_ops = src("/src/components/topology/TopologyLinkOps.vue");
    expect(link_ops).toContain('data-testid="topology-link-ops"');
    expect(link_ops).toContain('data-testid="topology-link-save"');
    expect(link_ops).toContain("update_wan_link(next)");
    expect(link_ops).toContain("wanLinkStore.UPDATE_INFO()");
    expect(link_ops).toContain("ifaceNodeStore.UPDATE_INFO()");
    expect(link_ops).toContain("readback_failed");
  });

  it("三类对象都在拓扑画布/右侧面板可达：端口、对端、上联线", () => {
    const flow = src("/src/components/topology/FlowNode.vue");
    expect(flow).toContain("topology-node-");
    const topo = src("/src/views/Topology.vue");
    expect(templateOf(topo)).toContain('data-testid="topology-panel"');
    expect(src("/src/components/topology/NetFlow.vue")).toContain(
      "onEdgeClick",
    );
  });

  it("三档可用：≤960 右侧面板单列回落，不挤在画布右侧", () => {
    const topo = src("/src/views/Topology.vue");
    expect(topo).toMatch(/@media \(max-width: 960px\)/);
    expect(topo).toContain("grid-template-columns: minmax(0, 1fr);");
    expect(topo).toContain(".pg-graph:has(.pg-sel) .pg-canvas");
  });
});
