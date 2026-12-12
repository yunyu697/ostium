import { describe, expect, it } from "vitest";
import type {
  IfaceRealtimeStat,
  IpRealtimeStat,
} from "@landscape-router/types/api/schemas";
import {
  appendSample,
  appendUsageSample,
  buildTopTalkers,
  formatAxisTick,
  formatRate,
  niceMax,
  pickRateScale,
  sumIfaceStats,
  toIpRates,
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

const sample = (
  at: number,
  ips: Array<[string, number, number]>,
): TrafficSample => ({
  at,
  down: ips.reduce((sum, [, down]) => sum + down, 0),
  up: ips.reduce((sum, [, , up]) => sum + up, 0),
  ips: ips.map(([addr, down, up]) => ({ ip: addr, down, up })),
});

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
  it("only adds interfaces that actually reported", () => {
    const total = sumIfaceStats([iface(2, 4_000, 900)]);
    expect(total).toEqual({ down: 4_000, up: 900 });
    expect(sumIfaceStats([])).toEqual({ down: 0, up: 0 });
  });

  it("maps destination stats without inventing rows", () => {
    expect(toIpRates([ip("45.32.139.184", 4_896, 2_592)])).toEqual([
      { ip: "45.32.139.184", down: 4_896, up: 2_592 },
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
    expect(merged[4].total).toBe(50);
  });

  it("does not treat stale targets as current", () => {
    const stale = sample(1_000, [["1.1.1.1", 1_000, 0]]);
    const fresh = sample(120_000, [["2.2.2.2", 1_000, 0]]);
    expect(buildTopTalkers([stale, fresh], 5).map((r) => r.ip)).toEqual([
      "2.2.2.2",
    ]);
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
