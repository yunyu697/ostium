import { describe, expect, it } from "vitest";

import indexSrc from "./index.ts?raw";
import metricSrc from "./metric.ts?raw";
import selfMonitorSrc from "./self_monitor.ts?raw";
import serviceStatusSrc from "./service_status.ts?raw";

function routeNames(src: string): string[] {
  return [...src.matchAll(/name:\s*"([^"]+)"/g)].map((m) => m[1]);
}

describe("路由表静态闸", () => {
  it("路由名全局唯一（同名会把先注册的路径从 matcher 里删掉）", () => {
    const all = [
      ...routeNames(indexSrc),
      ...routeNames(serviceStatusSrc),
      ...routeNames(metricSrc),
      ...routeNames(selfMonitorSrc),
    ];
    const dup = all.filter((name, i) => all.indexOf(name) !== i);
    expect(dup).toEqual([]);
  });

  it("/network/egress 作为 /egress 的别名保留，不另注册同名记录", () => {
    expect(indexSrc).toContain('alias: "/network/egress"');
    expect(serviceStatusSrc).not.toContain('"/network/egress"');
  });
});
