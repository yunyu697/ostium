import { describe, expect, it } from "vitest";
import { RAIL_GROUPS, railAppRows, type RailRow } from "./object_tree";
import {
  finderItemMatches,
  finderStatusOf,
  type RailFinderItem,
} from "../lib/rail/finder";

describe("左栏内联类型筛选（N72）", () => {
  const rows = RAIL_GROUPS.flatMap((g) => g.rows ?? []);

  it("策略组五行归入策略，服务组四行归入服务", () => {
    const policy = rows.filter((r) => r.filter === "policy").map((r) => r.key);
    expect(policy).toEqual([
      "rule-direct",
      "rule-proxy",
      "rule-block",
      "flow-policy",
      "egress-ha",
    ]);
    const service = rows
      .filter((r) => r.filter === "service")
      .map((r) => r.key);
    expect(service).toEqual(["dns-upstream", "firewall", "nat-map", "host"]);
  });

  it("每个对象行都有类型筛选值和落点路由，旧动作行已移除", () => {
    const objects = rows.filter((r) => r.key !== "q-export");
    expect(objects.length).toBeGreaterThan(0);
    for (const row of objects) {
      expect(row.filter).toBeTruthy();
      expect(row.name).toBeTruthy();
    }
    expect(rows.find((r) => r.key === "q-export")).toBeUndefined();
  });
});

describe("对象树 5 组重排（N74）", () => {
  it("组与帧同序：链路 / 设备·接口 / 策略 / 应用·已启用 / 服务", () => {
    expect(RAIL_GROUPS.map((g) => g.key)).toEqual([
      "link",
      "iface",
      "policy",
      "apps",
      "service",
    ]);
    expect(RAIL_GROUPS.map((g) => g.labelKey)).toEqual([
      "routes.group_link",
      "routes.group_iface",
      "routes.group_policy",
      "routes.group_apps_enabled",
      "routes.group_service",
    ]);
  });

  it("旧系统 / 快捷组不再出现在对象树", () => {
    expect(RAIL_GROUPS.some((g) => g.key === "system")).toBe(false);
    expect(RAIL_GROUPS.some((g) => g.key === "quick")).toBe(false);
  });

  it("新增 6 个对象行各有真源读数与不重复的落点", () => {
    const rows = RAIL_GROUPS.flatMap((g) => g.rows ?? []);
    const added = rows.filter((r) =>
      [
        "flow-policy",
        "egress-ha",
        "dns-upstream",
        "firewall",
        "nat-map",
        "host",
      ].includes(r.key),
    );
    expect(added).toHaveLength(6);
    for (const row of added) {
      expect(row.reading).toBeTruthy();
      expect(row.name).toBeTruthy();
    }
    expect(new Set(added.map((r) => r.key)).size).toBe(6);
  });

  it("未启用应用不进对象树，已启用且有落点的才出行", () => {
    const built = railAppRows([
      { kind: "mihomo", enabled: true },
      { kind: "sing-box", enabled: false },
      { kind: "zerotier", enabled: true },
      { kind: "no-such-app", enabled: true },
    ]);
    expect(built.map((r) => r.key)).toEqual(["app-mihomo", "app-zerotier"]);
    for (const row of built) expect(row.name).toBeTruthy();
  });
});

describe("高级筛选（N73）", () => {
  const row = (patch: Partial<RailRow>): RailRow => ({
    key: "x",
    badge: "X",
    filter: "link",
    frame: "test",
    ...patch,
  });
  const item = (patch: Partial<RailFinderItem>): RailFinderItem => ({
    key: "x",
    groupKey: "link",
    groupLabelKey: "routes.group_link",
    row: row({}),
    status: "active",
    searchText: "wan1 电信 862↓ 链路 链路",
    ...patch,
  });

  it("类型、状态、关键词必须同时满足", () => {
    const it1 = item({});
    expect(finderItemMatches(it1, "all", "all", "")).toBe(true);
    expect(finderItemMatches(it1, "link", "active", "wan1")).toBe(true);
    expect(finderItemMatches(it1, "policy", "all", "wan1")).toBe(false);
    expect(finderItemMatches(it1, "all", "standby", "wan1")).toBe(false);
    expect(finderItemMatches(it1, "all", "all", "  WAN1 ")).toBe(true);
    expect(finderItemMatches(it1, "all", "all", "不存在")).toBe(false);
  });

  it("状态只从行上已有事实推断，不给缺数据的行编异常", () => {
    expect(finderStatusOf(row({ standby: true }), false)).toBe("standby");
    expect(finderStatusOf(row({ filter: "app" }), false)).toBe("stopped");
    expect(finderStatusOf(row({ filter: "app" }), true)).toBe("active");
    expect(finderStatusOf(row({ filter: "app" }), false, true)).toBe("error");
    expect(finderStatusOf(row({}), false)).toBe("active");
  });
});
