import { describe, expect, it } from "vitest";
import type { RailRow } from "./object_tree";
import { railRowMatches } from "./object_tree";

/**
 * 桥行与接口行同落 `/net-settings`（那一页是接口清单，T2 骨架）。
 *
 * 出过的错：两行都没有对象参数，点 `eth0` 落的是不带对象的清单，左栏 on 态又只认
 * 「第一个命中」——亮起来的是 `br-lan` 那一行。这里把「查询串必须逐项相等」钉成判据：
 * 对象放进 `query`（路由没有该段参数，放 `params` 会被路由丢掉）。
 */
const bridgeRow: RailRow = {
  key: "br1",
  label: "br-lan 桥接",
  badge: "BR",
  name: "routes.net-settings",
  query: { iface: "br-lan" },
  reading: "bridge-ports",
  frame: "L19 桥接行",
};

const ifaceRow: RailRow = {
  key: "eth0",
  label: "eth0 · 2.5G",
  badge: "et",
  name: "routes.net-settings",
  query: { iface: "eth0" },
  reading: "iface-port",
  frame: "L21–23 接口行",
};

const rows = [bridgeRow, ifaceRow];

describe("接口清单上的对象定位", () => {
  it("点 eth0 只点亮 eth0 行，桥行不亮", () => {
    const on = rows.filter((r) =>
      railRowMatches(r, "routes.net-settings", {}, null, { iface: "eth0" }),
    );
    expect(on.map((r) => r.key)).toEqual(["eth0"]);
  });

  it("点 br-lan 只点亮桥行", () => {
    const on = rows.filter((r) =>
      railRowMatches(r, "routes.net-settings", {}, null, { iface: "br-lan" }),
    );
    expect(on.map((r) => r.key)).toEqual(["br1"]);
  });

  it("清单页不带对象（没 ?iface=）时两行都不亮", () => {
    const on = rows.filter((r) =>
      railRowMatches(r, "routes.net-settings", {}, null, {}),
    );
    expect(on).toHaveLength(0);
  });

  it("对象名不完全相等时也不亮（不信前缀或包含关系）", () => {
    const on = rows.filter((r) =>
      railRowMatches(r, "routes.net-settings", {}, null, { iface: "eth" }),
    );
    expect(on).toHaveLength(0);
  });

  it("两行落点都指向接口清单这一个路由（不另开第二张清单）", () => {
    expect(bridgeRow.name).toBe("routes.net-settings");
    expect(ifaceRow.name).toBe("routes.net-settings");
  });

  it("params 与 query 同时存在时必须都相等", () => {
    const both: RailRow = {
      ...ifaceRow,
      params: { tab: "detail" },
    };
    expect(
      railRowMatches(both, "routes.net-settings", { tab: "detail" }, null, {
        iface: "eth0",
      }),
    ).toBe(true);
    expect(
      railRowMatches(both, "routes.net-settings", { tab: "list" }, null, {
        iface: "eth0",
      }),
    ).toBe(false);
    expect(
      railRowMatches(both, "routes.net-settings", { tab: "detail" }, null, {}),
    ).toBe(false);
  });
});
