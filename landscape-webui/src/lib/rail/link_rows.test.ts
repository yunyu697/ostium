import { describe, expect, it } from "vitest";

import {
  BRIDGE_BADGE,
  LAN_BADGE,
  bridge_label,
  bridge_port_count,
  format_rated,
  lan_label,
  pick_ipv4,
  wan_badge,
  wan_link_active,
  wan_link_label,
  wan_reading,
  type RailLinkFacts,
} from "./link_rows";

function link(over: Partial<RailLinkFacts> = {}): RailLinkFacts {
  return {
    id: "l1",
    name: "",
    isp: "",
    rated_mbps: 0,
    link_chain_id: 1,
    attach_iface_name: "ens18",
    active: true,
    ...over,
  };
}

describe("wan_link_label：帧 L16 的三段", () => {
  it("槽号 + 运营商 + 额定 → `WAN1 电信 1000M`", () => {
    expect(wan_link_label(link({ isp: "电信", rated_mbps: 1000 }))).toBe(
      "WAN1 电信 1000M",
    );
  });

  it("缺哪段就不出哪段，不拿占位符补", () => {
    expect(wan_link_label(link({ isp: "", rated_mbps: 0 }))).toBe("WAN1");
    expect(wan_link_label(link({ isp: "联通", rated_mbps: 0 }))).toBe(
      "WAN1 联通",
    );
    expect(wan_link_label(link({ isp: "", rated_mbps: 300 }))).toBe(
      "WAN1 300M",
    );
  });

  it("槽号还没分配（0）→ 退回端口名，绝不空行", () => {
    expect(
      wan_link_label(
        link({
          link_chain_id: 0,
          isp: "",
          rated_mbps: 0,
          attach_iface_name: "ens18",
        }),
      ),
    ).toBe("ENS18");
  });

  it("用户显式命名的备注名优先，页面上不再拼第二套行名", () => {
    expect(
      wan_link_label(link({ name: "客厅宽带", isp: "电信", rated_mbps: 1000 })),
    ).toBe("客厅宽带");
  });

  it("额定带宽低于 1G 才用 M 写法，没有 0M 这种值", () => {
    expect(format_rated(1000)).toBe("1000M");
    expect(format_rated(0)).toBeNull();
    expect(format_rated(null)).toBeNull();
  });
});

describe("wan_link_active：与后端 active() 同一口径", () => {
  it("以太网：v4 或 PD 任一启用即算启用", () => {
    expect(
      wan_link_active({ v4: { enable: true }, pd: { enable: false } }),
    ).toBe(true);
    expect(
      wan_link_active({ v4: { enable: false }, pd: { enable: true } }),
    ).toBe(true);
    expect(
      wan_link_active({ v4: { enable: false }, pd: { enable: false } }),
    ).toBe(false);
  });

  it("PPPoE（pppd / pppoe_native）：只认 v4 开关", () => {
    expect(
      wan_link_active({
        kind: { t: "pppd" },
        v4: { enable: true },
        pd: { enable: true },
      }),
    ).toBe(true);
    expect(
      wan_link_active({ kind: { t: "pppoe_native" }, v4: { enable: false } }),
    ).toBe(false);
  });
});

describe("wan_reading：帧 L16–17 的两个形态", () => {
  it("在跑 → 吞吐（862↓ 的数值）", () => {
    expect(wan_reading(true, 862_000_000)).toEqual({
      kind: "rate",
      bps: 862_000_000,
    });
  });

  it("0 就是 0，不能写成待机", () => {
    expect(wan_reading(true, 0)).toEqual({ kind: "rate", bps: 0 });
  });

  it("没在跑 → 待机", () => {
    expect(wan_reading(false, 12_000)).toEqual({ kind: "standby" });
  });

  it("在跑但没采到吞吐 → 不出数（不编 0、不写待机）", () => {
    expect(wan_reading(true, null)).toEqual({ kind: "none" });
  });
});

describe("链路组徽标：帧 L16–19 逐行是 W1 / W2 / LA / BR", () => {
  it("WAN 行取链路槽号，不取承载端口名（ens18 截成 en 是接口行的写法）", () => {
    expect(wan_badge(1, 1)).toBe("W1");
    expect(wan_badge(2, 2)).toBe("W2");
  });

  it("槽号还没落库时退回序号，绝不空徽标", () => {
    expect(wan_badge(0, 3)).toBe("W3");
    expect(wan_badge(null, 2)).toBe("W2");
  });

  it("LAN 与桥接的徽标是固定的 LA / BR，不跟接口名走", () => {
    expect(LAN_BADGE).toBe("LA");
    expect(BRIDGE_BADGE).toBe("BR");
  });
});

describe("LAN / 桥接两行", () => {
  it("LAN 行名带运行时地址，读不到地址就只留 LAN", () => {
    expect(lan_label("192.168.5.1")).toBe("LAN 192.168.5.1");
    expect(lan_label("")).toBe("LAN");
    expect(lan_label(null)).toBe("LAN");
  });

  it("桥接行名 = 接口名 + 桥接", () => {
    expect(bridge_label("br-lan")).toBe("br-lan 桥接");
  });

  it("桥接口数按 controller_id 数，不按名字猜", () => {
    const ifaces = [
      { index: 1, controller_id: 6 },
      { index: 2, controller_id: 6 },
      { index: 3, controller_id: null },
      { index: 6, controller_id: null },
    ];
    expect(bridge_port_count(6, ifaces)).toBe(2);
    expect(bridge_port_count(9, ifaces)).toBe(0);
  });

  it("运行时地址只取 IPv4，IPv6 不算 LAN 地址", () => {
    expect(
      pick_ipv4([
        { address: "fe80::be24:11ff:fef3:e5b0" },
        { address: "2408:8256:1475:5ee4::1" },
        { address: "192.168.5.1" },
      ]),
    ).toBe("192.168.5.1");
    expect(pick_ipv4([])).toBeNull();
    expect(pick_ipv4(null)).toBeNull();
  });
});
