/**
 * 拓扑画布的节点总数：接口卡 + 路由核心 + LLDP 对端。
 *
 * 画布构图在 `stores/iface_node.ts` 的 `compute_layout(devs, heights, include_core)`：
 * `include_core` 为真、且至少有一个接口时，才多出「路由核心」这一块（`nodes` 里 id 为
 * `core` 的那个）；一个接口都没有时画布是空的，也没有核心。
 *
 * 左栏「拓扑全图」行的读数与画布必须同一条规则：两处各算一遍，同一时刻就会报两个数。
 */
export const CORE_NODES = 1;

export function topology_node_count(
  iface_count: number,
  peer_count: number,
): number {
  if (iface_count <= 0) return 0;
  return iface_count + CORE_NODES + Math.max(peer_count, 0);
}
