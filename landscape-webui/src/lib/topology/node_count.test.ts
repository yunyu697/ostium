import { describe, expect, it } from "vitest";

import { CORE_NODES, topology_node_count } from "./node_count";

describe("topology_node_count", () => {
  it("没有接口时画布是空的，连核心块也不画", () => {
    expect(topology_node_count(0, 3)).toBe(0);
  });

  it("接口 + 核心 + 对端三项相加", () => {
    expect(topology_node_count(10, 2)).toBe(10 + CORE_NODES + 2);
  });

  it("没有对端时核心仍算一个节点", () => {
    expect(topology_node_count(4, 0)).toBe(4 + CORE_NODES);
  });

  it("负数对端按 0 处理，不把总数算小", () => {
    expect(topology_node_count(2, -1)).toBe(2 + CORE_NODES);
  });
});
