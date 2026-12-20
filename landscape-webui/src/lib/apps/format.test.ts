import { describe, expect, it } from "vitest";
import {
  egressState,
  entryItems,
  entryPorts,
  entryState,
  formatBytes,
  formatCpu,
  formatUptime,
  wiringWarns,
} from "./format";

describe("应用资源格式", () => {
  it("内存按 1024 进制缩写", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1.5 KiB");
    expect(formatBytes(48 * 1024 * 1024)).toBe("48.0 MiB");
  });

  it("CPU 按累计秒数显示", () => {
    expect(formatCpu(null)).toBe("—");
    expect(formatCpu(1_250_000_000)).toBe("1.3 s");
    expect(formatCpu(42_000_000_000)).toBe("42 s");
    expect(formatCpu(7_200_000_000_000)).toBe("2.0 h");
  });

  it("运行时长按人类可读单位显示", () => {
    expect(formatUptime(null)).toBe("—");
    expect(formatUptime(45)).toBe("45 秒");
    expect(formatUptime(125)).toBe("2 分钟");
    expect(formatUptime(3 * 3600 + 12 * 60)).toBe("3 小时 12 分");
    expect(formatUptime(2 * 86400)).toBe("2 天");
  });
});

describe("接线概览入口侧", () => {
  const loopback = {
    port: 9090,
    proto: "tcp",
    addr: "127.0.0.1:9090",
    scope: "loopback" as const,
  };

  it("读不到 ss 就说读不到，不写没监听", () => {
    expect(entryState([], "unavailable", true)).toBe("unknown");
    expect(entryState(null, null, true)).toBe("unknown");
  });

  it("未运行且无监听不算异常", () => {
    expect(entryState([], "ss", false)).toBe("idle");
    expect(entryState([], "ss", true)).toBe("silent");
  });

  it("只要有一条绑在全部网卡就算对外暴露", () => {
    expect(entryState([loopback], "ss", true)).toBe("listening");
    expect(
      entryState(
        [loopback, { port: 7890, proto: "tcp", addr: "*:7890", scope: "all" }],
        "ss",
        true,
      ),
    ).toBe("exposed");
  });

  it("同地址同协议只留一条", () => {
    const dup = [loopback, { ...loopback }];
    expect(entryItems(dup)).toHaveLength(1);
    expect(entryItems(null)).toEqual([]);
  });

  it("按端口归并 tcp/udp，多网卡同端口只算一条", () => {
    const items = [
      {
        port: 1053,
        proto: "tcp",
        addr: "127.0.0.1:1053",
        scope: "loopback" as const,
      },
      {
        port: 1053,
        proto: "udp",
        addr: "127.0.0.1:1053",
        scope: "loopback" as const,
      },
      { port: 9994, proto: "udp", addr: "0.0.0.0:9994", scope: "all" as const },
      {
        port: 9994,
        proto: "udp",
        addr: "10.0.0.220:9994",
        scope: "ip" as const,
      },
      {
        port: 9095,
        proto: "tcp",
        addr: "127.0.0.1:9095",
        scope: "loopback" as const,
      },
      {
        port: 7891,
        proto: "tcp",
        addr: "127.0.0.1:7891",
        scope: "loopback" as const,
      },
    ];
    const { ports, hidden } = entryPorts(items, 3);
    expect(ports).toEqual([
      { port: 1053, protos: ["tcp", "udp"] },
      { port: 7891, protos: ["tcp"] },
      { port: 9095, protos: ["tcp"] },
    ]);
    expect(hidden).toBe(1);
    expect(entryPorts(items, 10).hidden).toBe(0);
    expect(entryPorts(null)).toEqual({ ports: [], hidden: 0 });
  });
});

describe("接线概览出口侧", () => {
  it("TUN 关闭不是缺陷，不进告警", () => {
    expect(wiringWarns("listening", "disabled")).toBe(false);
    expect(wiringWarns("exposed", "disabled")).toBe(true);
    expect(wiringWarns("listening", "missing")).toBe(true);
  });

  it("没有接线行就不是出口应用", () => {
    expect(egressState({ supported: false })).toBe("none");
    expect(egressState(null)).toBe("none");
    expect(
      egressState({ supported: false, error: "wiring_store_unavailable" }),
    ).toBe("unknown");
  });

  it("网卡不在、载波断、状态非 active 各自可辨", () => {
    expect(
      egressState({ supported: true, iface_present: false, state: "active" }),
    ).toBe("missing");
    // 应用自己关着 TUN：网卡不存在是设计，不报「网卡不在」。
    expect(
      egressState({
        supported: true,
        iface_present: false,
        state: "disabled",
        tun_enabled: false,
      }),
    ).toBe("disabled");
    expect(
      egressState({
        supported: true,
        iface_present: false,
        state: "active",
        tun_enabled: true,
      }),
    ).toBe("missing");
    expect(
      egressState({
        supported: true,
        iface_present: true,
        carrier: false,
        state: "active",
      }),
    ).toBe("down");
    expect(
      egressState({
        supported: true,
        iface_present: true,
        carrier: true,
        state: "detached",
      }),
    ).toBe("detached");
    expect(
      egressState({
        supported: true,
        iface_present: true,
        carrier: true,
        state: "degraded",
      }),
    ).toBe("degraded");
    expect(
      egressState({
        supported: true,
        iface_present: true,
        carrier: true,
        state: "active",
      }),
    ).toBe("ok");
  });

  it("只有真缺陷才标黄：对外暴露、网卡缺、载波断", () => {
    expect(wiringWarns("exposed", "ok")).toBe(true);
    expect(wiringWarns("listening", "missing")).toBe(true);
    expect(wiringWarns("listening", "down")).toBe(true);
    expect(wiringWarns("listening", "detached")).toBe(false);
    expect(wiringWarns("unknown", "none")).toBe(false);
  });
});
