import { describe, expect, it } from "vitest";

import { APP_BADGE } from "./object_tree";
import { APP_ROUTE, appRouteOf, navigation } from "./navigation";

/** 目录里能出现的应用就是这七类：`GET /apps` 的闭集，与磁盘上七张卡一一对应。 */
const CATALOG_KINDS = [
  "mihomo",
  "sing-box",
  "tailscale",
  "zerotier",
  "adguard",
  "mosquitto",
  "docker",
];

describe("应用设置落点", () => {
  it("七类应用都有落点，不多不少", () => {
    expect(Object.keys(APP_ROUTE).sort()).toEqual([...CATALOG_KINDS].sort());
  });

  it("徽标表与路由表认同一组应用（两份闭集不许漂移）", () => {
    expect(Object.keys(APP_BADGE).sort()).toEqual(
      Object.keys(APP_ROUTE).sort(),
    );
  });

  it("一类应用一个落点，七类互不共用路由名", () => {
    const targets = Object.values(APP_ROUTE);
    expect(new Set(targets).size).toBe(targets.length);
  });

  it("查不到落点时返回 undefined，调用方据此不出按钮", () => {
    expect(appRouteOf("docker")).toBe("routes.docker");
    expect(appRouteOf("nope")).toBeUndefined();
  });
});

describe("侧栏导航不随运行状态增减", () => {
  const groupApps = navigation.find((g) => g.name === "routes.group_apps");

  it("应用组的子项是常量：四个固定页，不按已启用应用生成", () => {
    const names = groupApps?.children?.map((c) => c.name) ?? [];
    expect(names).toEqual([
      "routes.apps-manage",
      "routes.portal",
      "routes.mosquitto",
      "routes.guard",
    ]);
  });

  it("整棵树里没有挂 pending 之类的动态标记", () => {
    const flat = navigation.flatMap((g) => [g, ...(g.children ?? [])]);
    for (const item of flat) {
      expect(Object.keys(item).sort()).not.toContain("pending");
      expect(item.disabled ?? false).toBe(false);
    }
  });
});
