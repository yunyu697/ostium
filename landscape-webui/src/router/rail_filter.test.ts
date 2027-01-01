import { describe, expect, it } from "vitest";
import { RAIL_GROUPS } from "./object_tree";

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
