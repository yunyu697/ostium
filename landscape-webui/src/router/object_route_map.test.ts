import { describe, expect, it } from "vitest";
import type { RailRow } from "./object_tree";
import {
  RAIL_OBJECT_ROUTE_ROLE,
  RAIL_OBJECT_ROUTE_ROW,
  railRowMatches,
} from "./object_tree";

/** 帧 p-connect-history 之外，N77 逐帧验收发现 20+ 个对象页左栏没有选中行；这里把归属钉住。 */
const row = (
  key: string,
  name: string,
  extra: Partial<RailRow> = {},
): RailRow => ({
  key,
  label: key,
  badge: key.slice(0, 2),
  name,
  frame: "N77 test",
  ...extra,
});

describe("对象页 → 左栏对象行归属（N77）", () => {
  it("链路 / 测速 / 抓包 / 路由等 WAN 对象页都命中 WAN 行", () => {
    const wan = row("wan", "routes.links", { objectRole: "wan" });
    for (const routeName of [
      "routes.links",
      "routes.link",
      "routes.link-settings",
      "routes.link-quality",
      "routes.speedtest",
      "routes.capture",
      "routes.routes",
      "routes.ipv6-pd",
      "routes.wan-quality",
      "routes.wan-failover",
    ]) {
      expect(RAIL_OBJECT_ROUTE_ROLE[routeName]).toBe("wan");
      expect(railRowMatches(wan, routeName, {}, routeName)).toBe(true);
    }
  });

  it("LAN / 桥 / 无线对象页分别命中对应动态行", () => {
    const lan = row("lan", "routes.lan-devices", { objectRole: "lan" });
    const bridge = row("br-lan", "routes.net-settings", {
      objectRole: "bridge",
    });
    const wlan = row("wlan0", "routes.net-settings", { objectRole: "wlan" });
    expect(railRowMatches(lan, "routes.wol", {}, null)).toBe(true);
    expect(railRowMatches(lan, "routes.mac-binding", {}, null)).toBe(true);
    expect(railRowMatches(bridge, "routes.guest-networks", {}, null)).toBe(
      true,
    );
    expect(railRowMatches(wlan, "routes.wifi-guest-ap", {}, null)).toBe(true);
    expect(railRowMatches(lan, "routes.guest-networks", {}, null)).toBe(false);
  });

  it("分流 / 出口 / DNS / NAT / 主机页命中各自静态对象行", () => {
    const cases: Array<[string, string]> = [
      ["routes.rule-chain", "flow-policy"],
      ["routes.wiring", "flow-policy"],
      ["routes.geo-ip", "flow-policy"],
      ["routes.geo-domain", "flow-policy"],
      ["routes.failover-events", "egress-ha"],
      ["routes.dns-provider-profiles", "dns-upstream"],
      ["routes.ddns", "dns-upstream"],
      ["routes.cert-accounts", "dns-upstream"],
      ["routes.certs", "dns-upstream"],
      ["routes.upnp", "nat-map"],
      ["routes.gateway", "host"],
      ["routes.self-monitor-memory", "host"],
      ["routes.power-health", "host"],
    ];
    for (const [routeName, rowKey] of cases) {
      expect(RAIL_OBJECT_ROUTE_ROW[routeName]).toBe(rowKey);
      const target = row(rowKey, "routes.whatever");
      expect(railRowMatches(target, routeName, {}, null)).toBe(true);
      expect(
        railRowMatches(row("other", "routes.whatever"), routeName, {}, null),
      ).toBe(false);
    }
  });

  it("接口定位仍按查询串精确匹配，不走角色兜底", () => {
    const iface = row("ens19", "routes.net-settings", {
      query: { iface: "ens19" },
    });
    expect(
      railRowMatches(iface, "routes.net-settings", {}, null, {
        iface: "ens19",
      }),
    ).toBe(true);
    expect(
      railRowMatches(iface, "routes.net-settings", {}, null, { iface: "eth0" }),
    ).toBe(false);
  });
});
