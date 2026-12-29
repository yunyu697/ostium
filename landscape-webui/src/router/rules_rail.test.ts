import { describe, expect, it } from "vitest";
import { RAIL_GROUPS, railRowMatches } from "./object_tree";

/**
 * 规则三行（直连 / 代理 / 阻断）的落点闸。
 *
 * 出过的错：三行同落 `/flow`，左栏只能点亮第一行——用户在「阻断规则」页上看到的是
 * 「直连规则」被选中。这里把「一对象一页」与「按参数点亮」都钉成可红的判据。
 */
const ruleGroup = RAIL_GROUPS.find((g) => g.key === "rules");
const ruleRows = ruleGroup?.rows ?? [];

describe("规则三行的落点", () => {
  it("三行各自落在同一路由的不同 scope 上，落点两两不同", () => {
    expect(ruleRows).toHaveLength(3);
    const targets = ruleRows.map((r) => `${r.name}#${r.params?.scope ?? ""}`);
    expect(new Set(targets).size).toBe(3);
    for (const row of ruleRows) {
      expect(row.name).toBe("routes.rules");
    }
  });

  it("scope 是闭集 direct / proxy / block，不多不少", () => {
    expect(ruleRows.map((r) => r.params?.scope).sort()).toEqual([
      "block",
      "direct",
      "proxy",
    ]);
  });

  it("三行都带 rules 读数（帧 L31–33 的条数）", () => {
    for (const row of ruleRows) {
      expect(row.reading).toBe("rules");
    }
  });
});

describe("左栏唯一 on 态", () => {
  it("阻断页只点亮阻断行，另两行不亮", () => {
    const on = ruleRows.filter((r) =>
      railRowMatches(r, "routes.rules", { scope: "block" }, "routes.rules"),
    );
    expect(on.map((r) => r.key)).toEqual(["rule-block"]);
  });

  it("路由参数缺失时三行都不亮（不退回「点亮第一行」）", () => {
    const on = ruleRows.filter((r) =>
      railRowMatches(r, "routes.rules", {}, "routes.rules"),
    );
    expect(on).toHaveLength(0);
  });

  it("动作行永不 on（导出配置没有页面）", () => {
    const exportRow = RAIL_GROUPS.find((g) => g.key === "quick")?.rows?.find(
      (r) => r.action === "export-config",
    );
    expect(exportRow).toBeTruthy();
    expect(
      railRowMatches(exportRow!, "routes.topology", {}, "routes.topology"),
    ).toBe(false);
  });
});
