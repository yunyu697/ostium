import { describe, expect, it } from "vitest";
import { RAIL_GROUPS, type RailRow } from "./object_tree";
import {
  finderItemMatches,
  finderStatusOf,
  type RailFinderItem,
} from "../lib/rail/finder";

describe("左栏内联类型筛选（N72）", () => {
  const rows = RAIL_GROUPS.flatMap((g) => g.rows ?? []);

  it("策略组三行归入策略，系统与拓扑归入服务", () => {
    const policy = rows.filter((r) => r.filter === "policy").map((r) => r.key);
    expect(policy).toEqual(["rule-direct", "rule-proxy", "rule-block"]);
    const service = rows
      .filter((r) => r.filter === "service")
      .map((r) => r.key);
    expect(service).toEqual([
      "sys-log",
      "sys-backup",
      "sys-update",
      "sys-about",
      "q-topology",
    ]);
  });

  it("每个对象行都有类型筛选值，动作行不入类型清单", () => {
    const objects = rows.filter((r) => !r.action);
    expect(objects.length).toBeGreaterThan(0);
    for (const row of objects) expect(row.filter).toBeTruthy();
    expect(rows.find((r) => r.key === "q-export")?.filter).toBeUndefined();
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
