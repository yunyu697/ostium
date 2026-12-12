import type {
  IfaceRealtimeStat,
  IpRealtimeStat,
} from "@landscape-router/types/api/schemas";

/** 概览页自己维护的 1 s 环形样本；后端只给瞬时值，没有 iface 历史接口。 */
export interface TrafficSample {
  /** 采样时刻，毫秒。取 iface_stats 的 last_report_time，避免重复上报被当成新样本。 */
  at: number;
  down: number;
  up: number;
  ips: IpRate[];
}

export interface IpRate {
  ip: string;
  down: number;
  up: number;
}

/** CPU / 内存这类单值指标的历史点，采样节奏跟 systeminfo 轮询走。 */
export interface UsageSample {
  at: number;
  value: number;
}

export interface TopTalker {
  ip: string;
  down: number;
  up: number;
  total: number;
  /** 超过前 5 位后余下目标合并成的一行。 */
  other?: boolean;
}

export type RateUnit = "bps" | "Kbps" | "Mbps" | "Gbps";

export interface RateScale {
  unit: RateUnit;
  divisor: number;
}

const RATE_STEPS: Array<{ unit: RateUnit; divisor: number }> = [
  { unit: "bps", divisor: 1 },
  { unit: "Kbps", divisor: 1e3 },
  { unit: "Mbps", divisor: 1e6 },
  { unit: "Gbps", divisor: 1e9 },
];

/** 按当前窗口的峰值选单位，避免 4.9 Kbps 被写成 0.0 Mbps。 */
export function pickRateScale(maxBps: number): RateScale {
  const abs = Math.abs(Number.isFinite(maxBps) ? maxBps : 0);
  if (abs >= 1e9) return RATE_STEPS[3];
  if (abs >= 1e6) return RATE_STEPS[2];
  if (abs >= 1e3) return RATE_STEPS[1];
  return RATE_STEPS[0];
}

/** 小数位按量级收：小流量保留两位，大流量不显示无意义的小数。 */
export function formatRate(bps: number, scale: RateScale): string {
  const abs = Math.abs(Number.isFinite(bps) ? bps : 0) / scale.divisor;
  if (abs === 0) return "0";
  if (abs < 1) return abs.toFixed(2);
  if (abs < 10) return abs.toFixed(1);
  if (abs < 100) return abs.toFixed(1);
  return Math.round(abs).toLocaleString("en-US");
}

/** 轴刻度不要 "1.25 / 2.5 / 3.75" 这种半位小数叠在一起。 */
export function formatAxisTick(value: number): string {
  if (value === 0) return "0";
  if (value < 1) return value.toFixed(2);
  if (value < 10) return value.toFixed(1).replace(/\.0$/, "");
  return Math.round(value).toLocaleString("en-US");
}

/** 1 / 2 / 5 × 10^n，给折线图一个能整除的顶。 */
export function niceMax(value: number): number {
  const abs = Math.abs(Number.isFinite(value) ? value : 0);
  if (abs <= 0) return 1;
  const exp = Math.floor(Math.log10(abs));
  const base = 10 ** exp;
  const f = abs / base;
  const n = f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10;
  return n * base;
}

/** 后端按 ifindex 给瞬时值；页面的“合计”只加有采样的接口，不补假值。 */
export function sumIfaceStats(stats: IfaceRealtimeStat[]): {
  down: number;
  up: number;
} {
  return stats.reduce(
    (acc, item) => {
      acc.down += Number(item.stats?.ingress_bps) || 0;
      acc.up += Number(item.stats?.egress_bps) || 0;
      return acc;
    },
    { down: 0, up: 0 },
  );
}

export function toIpRates(stats: IpRealtimeStat[]): IpRate[] {
  return stats.map((item) => ({
    ip: item.ip,
    down: Number(item.stats?.ingress_bps) || 0,
    up: Number(item.stats?.egress_bps) || 0,
  }));
}

/**
 * 追加一条样本。同一 `at` 重复到达（轮询快于后端采样）不再入队，
 * 否则折线会在同一秒里堆出多个点，视觉上像瞬间抖动。
 */
export function appendSample(
  samples: TrafficSample[],
  sample: TrafficSample,
  limit = 60,
): TrafficSample[] {
  if (samples.length && samples[samples.length - 1].at === sample.at) {
    return samples;
  }
  return [...samples, sample].slice(-limit);
}

/**
 * 追加一条单值样本。systeminfo 每 3 s 采样一次，同一 `updatedAt`
 * 重复到达时不再入队，避免刷新按钮把曲线挤出尖刺。
 */
export function appendUsageSample(
  samples: UsageSample[],
  sample: UsageSample,
  limit = 20,
): UsageSample[] {
  if (samples.length && samples[samples.length - 1].at === sample.at) {
    return samples;
  }
  return [...samples, sample].slice(-limit);
}

/**
 * Top 目标按时间窗均值算，不是拿最近一秒的瞬时值排名：
 * 瞬时值一秒一跳，列表会闪；均值也把“某秒没流量”算进分母，不虚高。
 */
export function buildTopTalkers(
  samples: TrafficSample[],
  limit = 5,
  windowMs = 60_000,
): TopTalker[] {
  if (!samples.length) return [];
  const now = samples[samples.length - 1].at;
  const inWindow = samples.filter((s) => s.at >= now - windowMs);
  if (!inWindow.length) return [];
  const acc = new Map<string, { down: number; up: number }>();
  for (const sample of inWindow) {
    for (const rate of sample.ips) {
      const item = acc.get(rate.ip) ?? { down: 0, up: 0 };
      item.down += rate.down;
      item.up += rate.up;
      acc.set(rate.ip, item);
    }
  }
  const rows: TopTalker[] = [...acc.entries()]
    .map(([ip, sum]) => ({
      ip,
      down: sum.down / inWindow.length,
      up: sum.up / inWindow.length,
      total: (sum.down + sum.up) / inWindow.length,
    }))
    .sort((a, b) => b.total - a.total || a.ip.localeCompare(b.ip));
  if (rows.length <= limit) return rows;
  const head = rows.slice(0, limit - 1);
  const rest = rows.slice(limit - 1);
  const other = rest.reduce(
    (sum, row) => ({
      down: sum.down + row.down,
      up: sum.up + row.up,
      total: sum.total + row.total,
    }),
    { down: 0, up: 0, total: 0 },
  );
  return [...head, { ip: "", other: true, ...other }];
}

/** 服务卡的健康口径：进程、TUN、端口、代理四项都过才算可用。 */
export function wiringHealthy(health: unknown): boolean {
  if (!health || typeof health !== "object") return false;
  const h = health as Record<string, unknown>;
  const checks = [
    "process_alive",
    "tun_present",
    "mixed_port_ok",
    "controller_ok",
    "proxy_ready",
  ];
  return checks.every((key) => h[key] === true);
}
