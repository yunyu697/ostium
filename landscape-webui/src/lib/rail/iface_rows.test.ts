import { describe, expect, it } from "vitest";

import type { LinkInterface } from "@/api/systemLinkDiagnostics";
import {
  duplicate_ifindex,
  format_link_speed,
  format_port_rate,
  iface_facts,
  port_reading,
  select_port_facts,
  split_iface_rows,
} from "./iface_rows";

function link(
  partial: Partial<LinkInterface> & { name: string },
): LinkInterface {
  return {
    name: partial.name,
    kind: partial.kind ?? "virtual",
    physical: partial.physical ?? false,
    ifindex: partial.ifindex ?? null,
    iface_type: null,
    mac: null,
    operstate: partial.operstate ?? "up",
    carrier: partial.carrier ?? true,
    mtu: null,
    driver: null,
    bus_address: null,
    speed_mbps: partial.speed_mbps ?? null,
    duplex: partial.duplex ?? null,
    auto_negotiation: null,
    link_detected: null,
    speed_source: null,
    duplex_source: null,
    link_detected_source: null,
    crc_errors: null,
    crc_source: null,
    stats: {
      rx_bytes: null,
      tx_bytes: null,
      rx_packets: null,
      tx_packets: null,
      rx_errors: null,
      tx_errors: null,
      rx_dropped: null,
      tx_dropped: null,
      collisions: null,
      carrier_changes: null,
    },
    ethtool_stats: [],
    notes: [],
    rx_bps: partial.rx_bps ?? null,
    tx_bps: partial.tx_bps ?? null,
    rate_window_secs: partial.rate_window_secs ?? null,
  };
}

describe("iface_facts：成员判据只认后端 physical", () => {
  it("虚拟口（tun / veth / bridge）不进物理组，哪怕 dev_kind 看着像 ethernet", () => {
    const ifaces = [
      { name: "ens18", index: 2 },
      { name: "mihomo-tun", index: 7 },
      { name: "veth1544457", index: 11 },
      { name: "br-lan", index: 6 },
    ];
    const facts = iface_facts(ifaces, [
      link({ name: "ens18", physical: true, ifindex: 2 }),
      link({ name: "mihomo-tun", physical: false, ifindex: 7 }),
      link({ name: "veth1544457", physical: false, ifindex: 11 }),
      link({ name: "br-lan", physical: false, ifindex: 6 }),
    ]);
    expect(select_port_facts(facts, []).map((f) => f.name)).toEqual(["ens18"]);
  });

  it("诊断没拿到时不退回名字猜法：整组为空", () => {
    const facts = iface_facts(
      [
        { name: "ens18", index: 2 },
        { name: "tailscale0", index: 5 },
      ],
      [],
    );
    expect(select_port_facts(facts, []).map((f) => f.name)).toEqual([]);
  });

  it("已被链路占用的 ifindex 不再进物理组（同一对象只出现一次）", () => {
    const facts = iface_facts(
      [
        { name: "ens18", index: 2 },
        { name: "ens19", index: 3 },
      ],
      [
        link({ name: "ens18", physical: true, ifindex: 2 }),
        link({ name: "ens19", physical: true, ifindex: 3 }),
      ],
    );
    expect(select_port_facts(facts, [2]).map((f) => f.name)).toEqual(["ens19"]);
  });
});

describe("port_reading：三档读数", () => {
  const base = {
    name: "ens18",
    index: 2,
    label: "ens18",
    physical: true,
  };

  it("协商速率 + 双工 → 帧 L21 的形态", () => {
    expect(
      port_reading({
        ...base,
        speed_mbps: 1000,
        duplex: "full",
        rx_bps: null,
        tx_bps: null,
      }),
    ).toEqual({ kind: "link", speed: "1G", duplex: "full" });
  });

  it("只有速率没有双工 → 不编造双工", () => {
    expect(
      port_reading({
        ...base,
        speed_mbps: 2500,
        duplex: null,
        rx_bps: null,
        tx_bps: null,
      }),
    ).toEqual({ kind: "link", speed: "2.5G", duplex: null });
  });

  it("virtio 报不出速率时回落到 sysfs 差分吞吐（帧 L22 的形态）", () => {
    expect(
      port_reading({
        ...base,
        speed_mbps: null,
        duplex: null,
        rx_bps: 807_000_000,
        tx_bps: 0,
      }),
    ).toEqual({ kind: "rate", bps: 807_000_000 });
  });

  it("两个来源都没有 → 不出数，不写「未知」", () => {
    expect(
      port_reading({
        ...base,
        speed_mbps: null,
        duplex: null,
        rx_bps: null,
        tx_bps: null,
      }),
    ).toEqual({ kind: "none" });
  });
});

describe("读数格式", () => {
  it("速率前缀照帧的写法", () => {
    expect(format_link_speed(1000)).toBe("1G");
    expect(format_link_speed(2500)).toBe("2.5G");
    expect(format_link_speed(100)).toBe("100M");
    expect(format_link_speed(null)).toBeNull();
    expect(format_link_speed(0)).toBeNull();
    expect(format_link_speed(-1)).toBeNull();
  });

  it("端口吞吐不带箭头，0 就是 0", () => {
    expect(format_port_rate(807_000_000)).toBe("807M");
    expect(format_port_rate(0)).toBe("0");
    expect(format_port_rate(7_900)).toBe("8K");
  });
});

describe("split_iface_rows：两组切分（220 现场口径）", () => {
  // 220 实测：ens18 被 WanLink 绑定（名字为空）、ens19 是没绑的第二个硬件口，
  // 其余 tun/veth/bridge 都是虚拟设备。
  const ifaces = [
    { name: "ens18", index: 2 },
    { name: "ens19", index: 3 },
    { name: "ztad7qb777", index: 4 },
    { name: "tailscale0", index: 5 },
    { name: "br-lan", index: 6 },
    { name: "mihomo-tun", index: 7 },
    { name: "veth1544457", index: 11 },
  ];
  const diag = [
    link({
      name: "ens18",
      physical: true,
      ifindex: 2,
      rx_bps: 7000,
      tx_bps: 5000,
    }),
    link({ name: "ens19", physical: true, ifindex: 3, rx_bps: 0, tx_bps: 0 }),
    link({ name: "ztad7qb777", ifindex: 4 }),
    link({ name: "tailscale0", ifindex: 5 }),
    link({ name: "br-lan", ifindex: 6 }),
    link({ name: "mihomo-tun", ifindex: 7 }),
    link({ name: "veth1544457", ifindex: 11 }),
  ];

  const facts = iface_facts(ifaces, diag);

  it("WAN 行来自 WanLink，没绑定的硬件口才进物理组", () => {
    const split = split_iface_rows(
      [{ id: "26f5f2f0", name: "", attach_iface_name: "ens18" }],
      facts,
    );
    expect(split.wan.map((w) => w.label)).toEqual(["ENS18"]);
    expect(split.port.map((p) => p.label)).toEqual(["ens19"]);
  });

  it("同一个 ifindex 不会在两组各出一行", () => {
    const split = split_iface_rows(
      [{ id: "26f5f2f0", name: "", attach_iface_name: "ens18" }],
      facts,
    );
    expect(duplicate_ifindex([...split.wan, ...split.port])).toEqual([]);
  });

  it("没绑端口的链路（如 ppp 会话）不出端口名，也不和端口抢 ifindex", () => {
    const split = split_iface_rows(
      [{ id: "ppp-1", name: "WAN3 移动", attach_iface_name: "ppp0" }],
      facts,
    );
    expect(split.wan[0]?.label).toBe("WAN3 移动");
    expect(split.port.map((p) => p.label)).toEqual(["ens18", "ens19"]);
    expect(duplicate_ifindex([...split.wan, ...split.port])).toEqual([]);
  });
});

describe("duplicate_ifindex：同一对象不许出现两次", () => {
  it("同一 ifindex 两行 → 报出来", () => {
    expect(
      duplicate_ifindex([{ ifindex: 2 }, { ifindex: 3 }, { ifindex: 2 }]),
    ).toEqual([2]);
  });

  it("没有 ifindex 的行（静态行）不参与", () => {
    expect(
      duplicate_ifindex([{ ifindex: null }, { ifindex: null }, { ifindex: 2 }]),
    ).toEqual([]);
  });
});
