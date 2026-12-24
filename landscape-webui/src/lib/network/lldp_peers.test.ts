import { describe, expect, it } from "vitest";

import type { LldpNeighbor } from "@/api/systemLldp";
import {
  group_peers,
  peer_id_of,
  peer_label,
  peer_port_label,
  peers_by_iface,
} from "./lldp_peers";

function neighbor(over: Partial<LldpNeighbor> = {}): LldpNeighbor {
  return {
    iface: "eth1",
    chassis_id: "02:11:22:33:44:55",
    chassis_kind: "mac",
    port_id: "Gi1/0/1",
    port_kind: "locally_assigned",
    port_desc: null,
    system_name: null,
    system_desc: null,
    mgmt_addr: null,
    ttl_secs: 120,
    first_seen: 100,
    last_seen: 100,
    expires_at: 220,
    ...over,
  };
}

const LAN = { controller: "br-lan", zone: "lan", up: true };
const WAN = { controller: null, zone: "wan", up: true };

describe("group_peers", () => {
  it("同一机箱的多个端口归成一个对端，链接按本地口排序", () => {
    const graph = group_peers([
      neighbor({ iface: "eth2", port_id: "Gi1/0/2" }),
      neighbor({ iface: "eth1", port_id: "Gi1/0/1" }),
    ]);

    expect(graph.peers).toHaveLength(1);
    expect(graph.peers[0].links.map((link) => link.iface)).toEqual([
      "eth1",
      "eth2",
    ]);
    expect(graph.conflicts.map((item) => item.kind)).toEqual([
      "peer_multi_iface",
    ]);
    expect(graph.peers[0].conflicts).toContain("peer_multi_iface");
  });

  it("同一接口收到两台设备：判 iface_multi_peer，两个对端都带标记", () => {
    const graph = group_peers([
      neighbor({ chassis_id: "aa:aa:aa:aa:aa:01", system_name: "sw-a" }),
      neighbor({ chassis_id: "aa:aa:aa:aa:aa:02", system_name: "sw-b" }),
    ]);

    expect(graph.peers).toHaveLength(2);
    expect(graph.conflicts).toHaveLength(1);
    expect(graph.conflicts[0]).toMatchObject({
      kind: "iface_multi_peer",
      ifaces: ["eth1"],
    });
    expect(graph.conflicts[0].peers).toEqual([
      "lldp:aa:aa:aa:aa:aa:01",
      "lldp:aa:aa:aa:aa:aa:02",
    ]);
    expect(
      graph.peers.every((peer) => peer.conflicts.includes("iface_multi_peer")),
    ).toBe(true);
  });

  it("WAN 口上的对端标 peer_on_wan，不当冲突文案用，但要能区分", () => {
    const graph = group_peers([neighbor({ iface: "eth0" })], () => WAN);

    expect(graph.conflicts).toEqual([
      {
        kind: "peer_on_wan",
        ifaces: ["eth0"],
        peers: ["lldp:02:11:22:33:44:55"],
      },
    ]);
    expect(graph.peers[0].links[0].local.zone).toBe("wan");
  });

  it("同一 (本地口, 端口) 重复收帧只留一条链接", () => {
    const graph = group_peers([
      neighbor({ last_seen: 100, expires_at: 220 }),
      neighbor({ last_seen: 110, expires_at: 230 }),
    ]);

    expect(graph.peers).toHaveLength(1);
    expect(graph.peers[0].links).toHaveLength(1);
    expect(graph.peers[0].links[0].expires_at).toBe(220);
  });

  it("先到的邻居缺身份信息时用后到的补齐", () => {
    const graph = group_peers([
      neighbor({ port_id: "Gi1/0/1" }),
      neighbor({
        port_id: "Gi1/0/2",
        system_name: "sw-lab-1",
        mgmt_addr: "192.168.5.2",
      }),
    ]);

    expect(graph.peers[0].system_name).toBe("sw-lab-1");
    expect(graph.peers[0].mgmt_addr).toBe("192.168.5.2");
  });

  it("本地归属原样透传，归并本身不改任何本地字段", () => {
    const graph = group_peers([neighbor()], () => LAN);

    expect(graph.peers[0].links[0].local).toEqual(LAN);
    expect(graph.conflicts).toEqual([]);
  });

  it("空输入不造出空对端，也不造假冲突", () => {
    expect(group_peers([])).toEqual({ peers: [], conflicts: [] });
  });
});

describe("peer 展示辅助", () => {
  it("标题优先系统名，缺了退回机箱 ID", () => {
    expect(peer_label({ system_name: "sw-lab-1", chassis_id: "aa" })).toBe(
      "sw-lab-1",
    );
    expect(peer_label({ system_name: "  ", chassis_id: "aa" })).toBe("aa");
    expect(peer_label({ system_name: null, chassis_id: "aa" })).toBe("aa");
  });

  it("端口说明优先描述，缺了退回端口 ID", () => {
    expect(
      peer_port_label({ port_desc: "GigabitEthernet1/0/1", port_id: "1" }),
    ).toBe("GigabitEthernet1/0/1");
    expect(peer_port_label({ port_desc: null, port_id: "Gi1/0/1" })).toBe(
      "Gi1/0/1",
    );
  });

  it("对端 id 由机箱 ID 决定，同一机箱不同端口算出同一个 id", () => {
    expect(peer_id_of(neighbor({ port_id: "a" }))).toBe(
      peer_id_of(neighbor({ port_id: "b" })),
    );
  });

  it("按本地口径反查：一个口对上两台设备时都要列出来", () => {
    const graph = group_peers([
      neighbor({ chassis_id: "aa:01", system_name: "sw-a" }),
      neighbor({ chassis_id: "aa:02", system_name: "sw-b" }),
    ]);
    const map = peers_by_iface(graph.peers);

    expect(map.get("eth1")).toHaveLength(2);
    expect(map.get("eth9")).toBeUndefined();
  });
});
