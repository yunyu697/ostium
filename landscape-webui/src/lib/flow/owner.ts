import type { ApiFlowConfig as FlowConfig } from "@landscape-router/types/api/schemas";

/** 应用接线的最小只读字段，够判断 Flow 是否把流量送进应用自己的 TUN。 */
export interface FlowOwnerWiring {
  app_id: string;
  link_id?: string | null;
  iface_name?: string | null;
}

/**
 * 应用托管的判定：Flow 的任一出口指向应用接线登记的那条 link。
 *
 * 后端 `flow_targets[].target` 只暴露 `link_id`（interface 目标），不暴露网卡名；
 * 应用接线表恰好给了 `link_id`，所以这是目前唯一可靠的归属证据，不靠名称猜。
 * 命中后整行只读，编辑/删除都必须回应用页做。
 */
export function flow_app_owners(
  flow: FlowConfig,
  wirings: FlowOwnerWiring[],
): FlowOwnerWiring[] {
  const owners: FlowOwnerWiring[] = [];
  for (const target of flow.flow_targets) {
    if (target.target.t !== "interface") continue;
    const linkId = target.target.link_id;
    const wiring = wirings.find((w) => w.link_id === linkId);
    if (!wiring) continue;
    if (!owners.some((o) => o.app_id === wiring.app_id)) {
      owners.push(wiring);
    }
  }
  return owners;
}
