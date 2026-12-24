import type { LldpNeighbor } from "@/api/systemLldp";

/** 对端在本机拓扑里的落点：来自本机接口的配置，不是对端自报。 */
export interface PeerLocalSide {
  /** 该本地口的「手工归属」：网桥名或容器名，独立口为 null。 */
  controller: string | null;
  /** 本地口所在分区（lan / wan / undefined）。 */
  zone: string | null;
  /** 本地口是否 up。 */
  up: boolean;
}

export interface PeerLink {
  iface: string;
  port_id: string;
  port_kind: string;
  port_desc: string | null;
  ttl_secs: number;
  expires_at: number;
  local: PeerLocalSide;
}

export type PeerConflictKind =
  "iface_multi_peer" | "peer_multi_iface" | "peer_on_wan";

export interface PeerConflict {
  kind: PeerConflictKind;
  /** 涉及的本地口。 */
  ifaces: string[];
  /** 涉及的对端 id（按 `peer_id_of` 生成）。 */
  peers: string[];
}

export interface Peer {
  /** `lldp:<chassis_id>`：同机箱的多个端口归成一个对端。 */
  id: string;
  chassis_id: string;
  chassis_kind: string;
  system_name: string | null;
  system_desc: string | null;
  mgmt_addr: string | null;
  /** 该对端在本机有几个口连着，按本地口名排序。 */
  links: PeerLink[];
  conflicts: PeerConflictKind[];
}

export interface PeerGraph {
  peers: Peer[];
  conflicts: PeerConflict[];
}

const UNKNOWN_LOCAL: PeerLocalSide = {
  controller: null,
  zone: null,
  up: false,
};

export function peer_id_of(neighbor: Pick<LldpNeighbor, "chassis_id">): string {
  return `lldp:${neighbor.chassis_id}`;
}

/** 画布与卡面共用的一行标题：系统名优先，没有就退回机箱 ID。 */
export function peer_label(
  peer: Pick<Peer, "system_name" | "chassis_id">,
): string {
  const name = peer.system_name?.trim();
  if (name !== undefined && name !== "") {
    return name;
  }
  return peer.chassis_id;
}

/** 对端端口的一行说明：描述优先，没有就退回端口 ID（与 K1 邻居卡同一口径）。 */
export function peer_port_label(
  link: Pick<PeerLink, "port_desc" | "port_id">,
): string {
  const desc = link.port_desc?.trim();
  if (desc !== undefined && desc !== "") {
    return desc;
  }
  return link.port_id;
}

/**
 * 把 LLDP 邻居归并对端。
 *
 * 归并键是 `chassis_id`：同一台交换机的每个口都会各发一条 LLDP，机箱 ID 相同，
 * 端口 ID 不同。按 `(iface, port_id)` 再去重，避免同一口重复收帧时画出两条链接。
 *
 * `local_of` 由调用方按本机接口快照注入，用来表达「手工归属」——这里只读不改，
 * 所以叠加上去永远不会覆盖手工接线。
 */
export function group_peers(
  neighbors: readonly LldpNeighbor[],
  local_of: (iface: string) => PeerLocalSide = () => UNKNOWN_LOCAL,
): PeerGraph {
  const by_peer = new Map<string, Peer>();
  const seen_link = new Set<string>();

  for (const neighbor of neighbors) {
    const id = peer_id_of(neighbor);
    let peer = by_peer.get(id);
    if (peer === undefined) {
      peer = {
        id,
        chassis_id: neighbor.chassis_id,
        chassis_kind: neighbor.chassis_kind,
        system_name: neighbor.system_name,
        system_desc: neighbor.system_desc,
        mgmt_addr: neighbor.mgmt_addr,
        links: [],
        conflicts: [],
      };
      by_peer.set(id, peer);
    } else {
      // 同一机箱的多条邻居里，谁带了更多身份信息就用谁的；不要因为先到的一条是空的就丢。
      peer.system_name = peer.system_name ?? neighbor.system_name;
      peer.system_desc = peer.system_desc ?? neighbor.system_desc;
      peer.mgmt_addr = peer.mgmt_addr ?? neighbor.mgmt_addr;
    }

    // 去重只针对「同一个对端的同一口同一端口」：把对端 id 也放进键里，
    // 否则一个本地口下挂两台设备时，后一台的链接会被当成重复帧丢掉。
    const link_key = `${id}|${neighbor.iface}|${neighbor.port_id}`;
    if (seen_link.has(link_key)) {
      continue;
    }
    seen_link.add(link_key);
    peer.links.push({
      iface: neighbor.iface,
      port_id: neighbor.port_id,
      port_kind: neighbor.port_kind,
      port_desc: neighbor.port_desc,
      ttl_secs: neighbor.ttl_secs,
      expires_at: neighbor.expires_at,
      local: local_of(neighbor.iface),
    });
  }

  const peers = [...by_peer.values()];
  for (const peer of peers) {
    peer.links.sort(
      (a, b) =>
        a.iface.localeCompare(b.iface) || a.port_id.localeCompare(b.port_id),
    );
  }
  peers.sort(
    (a, b) =>
      peer_label(a).localeCompare(peer_label(b)) ||
      a.chassis_id.localeCompare(b.chassis_id),
  );

  // 一个本地口对上多台设备：这个口下挂了不说话的交换机，或者上游有多台 LLDP 设备。
  const peers_by_iface = new Map<string, Peer[]>();
  for (const peer of peers) {
    for (const iface of new Set(peer.links.map((link) => link.iface))) {
      const list = peers_by_iface.get(iface) ?? [];
      list.push(peer);
      peers_by_iface.set(iface, list);
    }
  }

  const conflicts: PeerConflict[] = [];
  for (const [iface, list] of [...peers_by_iface.entries()].sort((a, b) =>
    a[0].localeCompare(b[0]),
  )) {
    if (list.length > 1) {
      conflicts.push({
        kind: "iface_multi_peer",
        ifaces: [iface],
        peers: list.map((peer) => peer.id),
      });
      for (const peer of list) {
        peer.conflicts.push("iface_multi_peer");
      }
    }
  }

  for (const peer of peers) {
    const ifaces = [...new Set(peer.links.map((link) => link.iface))];
    if (ifaces.length > 1) {
      conflicts.push({
        kind: "peer_multi_iface",
        ifaces,
        peers: [peer.id],
      });
      peer.conflicts.push("peer_multi_iface");
    }
    // WAN 侧的 LLDP 对端是上游设备（运营商/光猫），不是内网设备，画布上要能区分。
    if (peer.links.some((link) => link.local.zone === "wan")) {
      conflicts.push({
        kind: "peer_on_wan",
        ifaces: peer.links
          .filter((link) => link.local.zone === "wan")
          .map((link) => link.iface),
        peers: [peer.id],
      });
      peer.conflicts.push("peer_on_wan");
    }
  }

  conflicts.sort(
    (a, b) =>
      a.kind.localeCompare(b.kind) ||
      (a.ifaces[0] ?? "").localeCompare(b.ifaces[0] ?? ""),
  );

  return { peers, conflicts };
}

/** 本地口上有几个对端在门口；给接口卡的可选徽标与详情卡用。 */
export function peers_by_iface(peers: readonly Peer[]): Map<string, Peer[]> {
  const map = new Map<string, Peer[]>();
  for (const peer of peers) {
    for (const iface of new Set(peer.links.map((link) => link.iface))) {
      const list = map.get(iface) ?? [];
      list.push(peer);
      map.set(iface, list);
    }
  }
  return map;
}
