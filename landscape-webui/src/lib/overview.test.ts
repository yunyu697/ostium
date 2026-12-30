import { describe, expect, it } from "vitest";
import type {
  IfaceRealtimeStat,
  IpRealtimeStat,
} from "@landscape-router/types/api/schemas";
import {
  appendSample,
  appendUsageSample,
  buildTopTalkers,
  curveRuns,
  curveY,
  formatAxisTick,
  formatRate,
  meanReading,
  niceMax,
  peakReading,
  pickRateScale,
  runAreaPath,
  runLinePath,
  sumIfaceStats,
  sumIpStats,
  toIpRates,
  type CurveDot,
  type TrafficSample,
  wiringHealthy,
} from "./overview";

const iface = (
  ifindex: number,
  ingress: number,
  egress: number,
): IfaceRealtimeStat =>
  ({
    ifindex,
    last_report_time: 1,
    stats: {
      ingress_bps: ingress,
      egress_bps: egress,
      ingress_pps: 0,
      egress_pps: 0,
      active_conns: 1,
    },
  }) as IfaceRealtimeStat;

const ip = (addr: string, ingress: number, egress: number): IpRealtimeStat =>
  ({
    ip: addr,
    stats: {
      ingress_bps: ingress,
      egress_bps: egress,
      ingress_pps: 0,
      egress_pps: 0,
      active_conns: 1,
    },
  }) as IpRealtimeStat;

/** 缺读数的口：`stats` 整块缺失（后端还没给这口采到样）。 */
const ifaceBare = (ifindex: number): IfaceRealtimeStat =>
  ({
    ifindex,
    last_report_time: 1,
    stats: null,
  }) as unknown as IfaceRealtimeStat;

/** 目的 IP 缺读数：`stats` 缺失即这一项没读到。 */
const ipBare = (addr: string): IpRealtimeStat =>
  ({ ip: addr, stats: null }) as unknown as IpRealtimeStat;

const sample = (
  at: number,
  ips: Array<[string, number, number]>,
): TrafficSample => ({
  at,
  down: ips.reduce((sum, [, down]) => sum + down, 0),
  up: ips.reduce((sum, [, , up]) => sum + up, 0),
  ips: ips.map(([addr, down, up]) => ({ ip: addr, down, up })),
});

/** 带缺口的样本：`null` 表示那一秒没读到。 */
const gapSample = (
  at: number,
  down: number | null,
  up: number | null,
): TrafficSample => ({ at, down, up, ips: [] });

describe("rate scale", () => {
  it("uses the unit that keeps idle traffic readable", () => {
    expect(pickRateScale(0)).toEqual({ unit: "bps", divisor: 1 });
    expect(pickRateScale(4_896)).toEqual({ unit: "Kbps", divisor: 1e3 });
    expect(pickRateScale(38_400_000)).toEqual({
      unit: "Mbps",
      divisor: 1e6,
    });
    expect(pickRateScale(1_200_000_000)).toEqual({
      unit: "Gbps",
      divisor: 1e9,
    });
  });

  it("formats rate and axis without printing 0.0 Mbps for 4.9 Kbps", () => {
    const scale = pickRateScale(4_896);
    expect(formatRate(4_896, scale)).toBe("4.9");
    expect(formatRate(0, scale)).toBe("0");
    expect(formatAxisTick(1.25)).toBe("1.3");
    expect(formatAxisTick(10)).toBe("10");
  });

  it("rounds the chart top to 1/2/5 x 10^n", () => {
    expect(niceMax(4_896)).toBe(5_000);
    expect(niceMax(38_000_000)).toBe(50_000_000);
    expect(niceMax(0)).toBe(1);
  });
});

describe("iface aggregation", () => {
  it("每口都读到才有合计，0 也算读到了", () => {
    const total = sumIfaceStats([iface(2, 4_000, 900), iface(3, 0, 0)]);
    expect(total).toEqual({ down: 4_000, up: 900 });
    expect(sumIfaceStats([])).toEqual({ down: null, up: null });
  });

  it("缺一口不代表那口是 0：合计直接未知（R3-F7）", () => {
    expect(sumIfaceStats([iface(2, 4_000, 900), ifaceBare(3)])).toEqual({
      down: null,
      up: null,
    });
    expect(
      sumIpStats([ip("1.1.1.1", 4_896, 2_592), ipBare("2.2.2.2")]),
    ).toEqual({ down: null, up: null });
  });

  it("maps destination stats without inventing rows", () => {
    expect(toIpRates([ip("45.32.139.184", 4_896, 2_592)])).toEqual([
      { ip: "45.32.139.184", down: 4_896, up: 2_592 },
    ]);
    expect(toIpRates([ipBare("2.2.2.2")])).toEqual([
      { ip: "2.2.2.2", down: null, up: null },
    ]);
  });
});

describe("traffic samples", () => {
  it("ignores duplicate backend reports and keeps a 60 s ring", () => {
    const first = sample(1_000, [["1.1.1.1", 100, 10]]);
    const same = sample(1_000, [["1.1.1.1", 200, 20]]);
    expect(appendSample([], first)).toHaveLength(1);
    expect(appendSample([first], same)).toHaveLength(1);

    const many = Array.from({ length: 70 }, (_, i) =>
      sample(i * 1_000, [["1.1.1.1", 100, 10]]),
    );
    expect(appendSample(many.slice(0, 60), many[60])).toHaveLength(60);
  });

  it("averages top talkers over the window and merges the tail", () => {
    const samples = [
      sample(1_000, [
        ["1.1.1.1", 1_000, 100],
        ["2.2.2.2", 500, 50],
      ]),
      sample(2_000, [
        ["1.1.1.1", 2_000, 200],
        ["2.2.2.2", 0, 0],
      ]),
    ];
    const rows = buildTopTalkers(samples, 2);
    expect(rows.map((r) => [r.ip, r.down, r.up])).toEqual([
      ["1.1.1.1", 1_500, 150],
      ["2.2.2.2", 250, 25],
    ]);

    const six = Array.from({ length: 6 }, (_, i) =>
      sample(1_000, [[`10.0.0.${i}`, (6 - i) * 100, 0]]),
    );
    const merged = buildTopTalkers(six, 5);
    expect(merged).toHaveLength(5);
    expect(merged[4].other).toBe(true);
    // 每个 IP 只在 1 个样本里出现 → 均值除以它自身的 1 个样本，不是除以 6 个采样点；
    // 余下两行（200 + 100）合并 = 300。旧实现按窗口长度 6 除，得到 50（R3-F7 改）
    expect(merged[4].total).toBe(300);
  });

  it("does not treat stale targets as current", () => {
    const stale = sample(1_000, [["1.1.1.1", 1_000, 0]]);
    const fresh = sample(120_000, [["2.2.2.2", 1_000, 0]]);
    expect(buildTopTalkers([stale, fresh], 5).map((r) => r.ip)).toEqual([
      "2.2.2.2",
    ]);
  });

  it("没读到的那一秒不进均值分母，也不凭空造行（R3-F7）", () => {
    const known = sample(1_000, [
      ["1.1.1.1", 1_000, 0],
      ["2.2.2.2", 0, 0],
    ]);
    // 这一秒 1.1.1.1 读到了 2_000，2.2.2.2 没读到（不进分母）
    const partial: TrafficSample = {
      at: 2_000,
      down: 2_000,
      up: 0,
      ips: [
        { ip: "1.1.1.1", down: 2_000, up: 0 },
        { ip: "2.2.2.2", down: null, up: null },
      ],
    };
    const rows = buildTopTalkers([known, partial], 5);
    // 1.1.1.1 用两秒算：(1000 + 2000) / 2 = 1500；2.2.2.2 只用读到的第一秒 = 0
    expect(rows.map((r) => [r.ip, r.down, r.total])).toEqual([
      ["1.1.1.1", 1_500, 1_500],
      ["2.2.2.2", 0, 0],
    ]);

    const noneRead: TrafficSample = {
      at: 3_000,
      down: null,
      up: null,
      ips: [{ ip: "3.3.3.3", down: null, up: null }],
    };
    expect(buildTopTalkers([noneRead], 5)).toEqual([]);
  });
});

describe("bandwidth curve with gaps", () => {
  it("读数未知不折成 0 —— 那个位置没有点", () => {
    expect(curveY(50, 100)).toBe(100);
    expect(curveY(0, 100)).toBe(200);
    expect(curveY(100, 100)).toBe(0);
    expect(curveY(null, 100)).toBe(null);
    expect(curveY(undefined, 100)).toBe(null);
    expect(curveY(-1, 100)).toBe(null);
    expect(curveY(50, 0)).toBe(null);
  });

  it("缺口把线断成两段，不画一条穿过缺口的直线", () => {
    const dots: Array<CurveDot | null> = [
      { x: 0, y: 100 },
      { x: 16.9, y: 120 },
      null,
      null,
      { x: 67.8, y: 140 },
    ];
    const runs = curveRuns(dots);
    expect(runs).toHaveLength(2);
    expect(runs[0]).toHaveLength(2);
    expect(runs[1]).toHaveLength(1);
    expect(runLinePath(runs[0])).toBe("M0.0 100.0 L16.9 120.0");
    // 孤立单点不画线，交给圆点标出来
    expect(runLinePath(runs[1])).toBe("");
    expect(curveRuns([null, null])).toEqual([]);
  });

  it("面积只覆盖自己那一段，左右边界不外扩", () => {
    expect(
      runAreaPath([
        { x: 10, y: 100 },
        { x: 20, y: 150 },
      ]),
    ).toBe("M10.0 100.0 L20.0 150.0 L20.0 200 L10.0 200 Z");
    expect(runAreaPath([{ x: 10, y: 100 }])).toBe("");
  });

  it("峰值与均值只按读到的算，全没读到就写「无」", () => {
    const samples = [
      gapSample(1_000, 4_000, 1_000),
      gapSample(2_000, null, null),
      gapSample(3_000, 2_000, 0),
    ];
    expect(peakReading(samples)).toBe(4_000);
    expect(meanReading(samples, "down")).toBe(3_000);
    expect(meanReading(samples, "up")).toBe(500);
    expect(peakReading([gapSample(1_000, null, null)])).toBe(null);
    expect(meanReading([gapSample(1_000, null, null)], "down")).toBe(null);
  });
});

describe("usage history", () => {
  it("dedupes by sample time and caps the window", () => {
    let rows: ReturnType<typeof appendUsageSample> = [];
    for (let i = 0; i < 25; i++) {
      rows = appendUsageSample(rows, { at: i * 3_000, value: i }, 20);
    }
    expect(rows).toHaveLength(20);
    expect(rows[0]).toEqual({ at: 15_000, value: 5 });
    expect(rows[19]).toEqual({ at: 72_000, value: 24 });

    const same = appendUsageSample(rows, { at: 72_000, value: 99 }, 20);
    expect(same).toBe(rows);
  });
});

describe("wiring health", () => {
  it("requires every probe instead of truthy partials", () => {
    expect(
      wiringHealthy({
        process_alive: true,
        tun_present: true,
        mixed_port_ok: true,
        controller_ok: true,
        proxy_ready: true,
      }),
    ).toBe(true);
    expect(wiringHealthy({ process_alive: true, proxy_ready: true })).toBe(
      false,
    );
    expect(wiringHealthy(null)).toBe(false);
  });
});
