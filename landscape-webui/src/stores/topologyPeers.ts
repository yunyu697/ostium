import { defineStore } from "pinia";
import { computed } from "vue";

import {
  group_peers,
  peers_by_iface,
  type Peer,
} from "@/lib/network/lldp_peers";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useLldpStore } from "@/stores/lldpNeighbors";

/**
 * 拓扑叠加层的数据源：LLDP 邻居 + 本机接口快照 → 对端。
 * 画布与详情卡共用这一份，避免两处各算一套归并口径。
 * 这里只读：任何字段都不会写回接口配置，因此叠加层不可能覆盖手工接线。
 */
export const useTopologyPeerStore = defineStore("topologyPeers", () => {
  const ifaceNodeStore = useIfaceNodeStore();
  const lldpStore = useLldpStore();

  const peers = computed<Peer[]>(() => {
    const devs = ifaceNodeStore.visible_net_devs;
    const by_name = new Map(devs.map((dev) => [dev.name, dev]));
    const by_index = new Map(devs.map((dev) => [dev.index, dev]));
    return group_peers(lldpStore.neighbors, (iface) => {
      const dev = by_name.get(iface);
      if (dev === undefined) {
        return { controller: null, zone: null, up: false };
      }
      const controller =
        dev.controller_id === undefined
          ? null
          : (by_index.get(dev.controller_id)?.name ?? null);
      return {
        controller,
        zone: dev.zone_type === undefined ? null : String(dev.zone_type),
        up: dev.dev_status.t === "up",
      };
    }).peers;
  });

  const by_iface = computed(() => peers_by_iface(peers.value));

  function get_by_id(id: string | null): Peer | null {
    if (id === null) {
      return null;
    }
    return peers.value.find((peer) => peer.id === id) ?? null;
  }

  /** 当前对端涉及的本地口里，最挤的那个有几个对端——多对端解释文案要用。 */
  function sibling_count(peer: Peer): number {
    return peer.links.reduce((max, link) => {
      const list = by_iface.value.get(link.iface) ?? [];
      return Math.max(max, list.length);
    }, 1);
  }

  return { peers, by_iface, get_by_id, sibling_count };
});
