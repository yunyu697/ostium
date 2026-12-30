import type {
  IfaceRealtimeStat,
  IpRealtimeStat,
} from "@landscape-router/types/api/schemas";
import {
  maxOrNull,
  meanOrNull,
  numOrNull,
  sumOrNull,
} from "@/lib/network/aggregate";

/**
 * 概览页自己维护的 1 s 环形样本；后端只给瞬时值，没有 iface 历史接口。
 *
 * `down` / `up` 可空（R3-F7）：某一秒所有接口的读数没齐（后端没回、字段缺、
 * 某口还没上报），这一秒就是**未知**，不是 0 bps。曲线在未知处断开，
 * hero 与均值只按读到的样本算，不拿 0 补位。
 */
export interface TrafficSample {
  /** 采样时刻，毫秒。取 iface_stats 的 last_report_time，避免重复上报被当成新样本。 */
  at: number;
  down: number | null;
  up: number | null;
  ips: IpRate[];
}

/** 单个目标的读数；某字段没读到就是 `null`，不写 0（排行与均值都据此跳过）。 */
export interface IpRate {
  ip: string;
  down: number | null;
  up: number | null;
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

/**
 * 后端按 ifindex 给瞬时值；页面的「合计」只有每口都读到才成立（R3-F7）。
 *
 * 原来逐口 `Number(x) || 0` 再把缺项当 0 加上去，读不到的口会被算成「这口没流量」，
 * 合计数偏小而看上去像真的。现在任一口未知 → 合计未知，由页面写「—」。
 */
export function sumIfaceStats(stats: IfaceRealtimeStat[]): {
  down: number | null;
  up: number | null;
} {
  return {
    down: sumOrNull(stats.map((item) => numOrNull(item.stats?.ingress_bps))),
    up: sumOrNull(stats.map((item) => numOrNull(item.stats?.egress_bps))),
  };
}

/** 同上，目标是按 IP 的瞬时值（连接指标页的目的排行用）。 */
export function sumIpStats(stats: IpRealtimeStat[]): {
  down: number | null;
  up: number | null;
} {
  return {
    down: sumOrNull(stats.map((item) => numOrNull(item.stats?.ingress_bps))),
    up: sumOrNull(stats.map((item) => numOrNull(item.stats?.egress_bps))),
  };
}

export function toIpRates(stats: IpRealtimeStat[]): IpRate[] {
  return stats.map((item) => ({
    ip: item.ip,
    down: numOrNull(item.stats?.ingress_bps),
    up: numOrNull(item.stats?.egress_bps),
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
 *
 * R3-F7：**没读到的那一秒不进分母**——读不到不等于流量 0，除进去会把均值拽低。
 * 只有 down / up 都读到的一条读数才算一个样本；一个样本都没有的 IP 不进榜。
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
  const acc = new Map<string, { down: number; up: number; n: number }>();
  for (const sample of inWindow) {
    for (const rate of sample.ips) {
      if (rate.down === null || rate.up === null) continue;
      const item = acc.get(rate.ip) ?? { down: 0, up: 0, n: 0 };
      item.down += rate.down;
      item.up += rate.up;
      item.n += 1;
      acc.set(rate.ip, item);
    }
  }
  const rows: TopTalker[] = [...acc.entries()]
    .filter(([, sum]) => sum.n > 0)
    .map(([ip, sum]) => ({
      ip,
      down: sum.down / sum.n,
      up: sum.up / sum.n,
      total: (sum.down + sum.up) / sum.n,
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

// ───────────────────────────────────────────── 带宽曲线的「缺口」口径（R3-F7）

/** 一个曲线点：`x` 是 0–1000 的画布横坐标，`y` 是 0–200 的纵坐标。 */
export interface CurveDot {
  x: number;
  y: number;
}

/**
 * 速率 → 曲线纵坐标（200 顶 = 0 bps，0 顶 = 峰值）。
 * 读数未知（`null` / `NaN` / 负数）→ `null`：这一处**没有点**，
 * 不许折算成 0 再画到最底下——那看上去像「这一秒开始就没流量了」。
 */
export function curveY(
  bps: number | null | undefined,
  topBps: number,
): number | null {
  if (bps === null || bps === undefined) return null;
  const n = Number(bps);
  if (!Number.isFinite(n) || n < 0 || !(topBps > 0)) return null;
  return 200 - (n / topBps) * 200;
}

/**
 * 把逐点序列按「有没有读数」切成一段一段：
 * 中间缺采样就把线断开，而不是拉一条穿过缺口的直线冒充实测。
 */
export function curveRuns(dots: ReadonlyArray<CurveDot | null>): CurveDot[][] {
  const runs: CurveDot[][] = [];
  let run: CurveDot[] = [];
  for (const dot of dots) {
    if (dot === null) {
      if (run.length) runs.push(run);
      run = [];
      continue;
    }
    run.push(dot);
  }
  if (run.length) runs.push(run);
  return runs;
}

/** 一段折线的 `d`；只有一个点时不画线（由点标出来，别画一条零长度的线）。 */
export function runLinePath(run: ReadonlyArray<CurveDot>): string {
  if (run.length < 2) return "";
  return run
    .map((dot, i) => `${i ? "L" : "M"}${dot.x.toFixed(1)} ${dot.y.toFixed(1)}`)
    .join(" ");
}

/** 一段折线回到底边的面积路径；同样要至少两个点。 */
export function runAreaPath(
  run: ReadonlyArray<CurveDot>,
  baseline = 200,
): string {
  if (run.length < 2) return "";
  const first = run[0];
  const last = run[run.length - 1];
  return `${runLinePath(run)} L${last.x.toFixed(1)} ${baseline} L${first.x.toFixed(1)} ${baseline} Z`;
}

/** 窗口内的最高读数：全未知 → `null`（不返回 0，免得 hero 写「峰值 0」）。 */
export function peakReading(
  samples: ReadonlyArray<TrafficSample>,
): number | null {
  return maxOrNull(samples.flatMap((sample) => [sample.down, sample.up]));
}

/** 窗口内的均值：只除读到的采样数，一个都没读到 → `null`。 */
export function meanReading(
  samples: ReadonlyArray<TrafficSample>,
  key: "down" | "up",
): number | null {
  return meanOrNull(samples.map((sample) => sample[key]));
}
