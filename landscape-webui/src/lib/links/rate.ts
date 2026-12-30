/**
 * 速率读数三态（R3-F1 / V1）：**拿不到读数不等于 0 速率**。
 *
 * 帧口径（`/links` 表 L291/L319：`862 / 42.6`；L305 空闲写 `0 / 0`；≥1000 Mbps 写 `1.2G`）。
 * 未知写 `—`，与同一行 quality / hosts 的未知写法一致，不新造符号。
 *
 * 三个视图（`/links` 列表、`/links/:id` 详情、概览出口卡）共用这一份，
 * 不许各自 `?? 0`：那会把「没读到」画成「读到了 0」。
 */

export type RateReading =
  | { kind: "unknown"; mbps: null; text: "—" }
  | { kind: "zero"; mbps: 0; text: "0" }
  | { kind: "value"; mbps: number; text: string };

const UNKNOWN: RateReading = { kind: "unknown", mbps: null, text: "—" };

/** Mbps 数值 → 帧上的写法：≥1000 走 G、≥100 取整、其余一位小数 */
function numberText(mbps: number): string {
  if (mbps >= 1000) return `${(mbps / 1000).toFixed(1)}G`;
  if (mbps >= 100) return String(Math.round(mbps));
  return mbps.toFixed(1);
}

/**
 * bps（后端 `ingress_bps` / `egress_bps`）→ 三态读数。
 * `null` / `undefined` / `NaN` / 负数一律 unknown；四舍五入后为 0 的按 0 写（与帧一致）。
 */
export function rateReading(bps: number | null | undefined): RateReading {
  if (bps === null || bps === undefined) return UNKNOWN;
  const n = Number(bps);
  if (!Number.isFinite(n) || n < 0) return UNKNOWN;
  const mbps = Math.round((n / 1e6) * 10) / 10;
  if (mbps === 0) return { kind: "zero", mbps: 0, text: "0" };
  return { kind: "value", mbps, text: numberText(mbps) };
}

/** 单元格里的单个读数（`/links` 表、详情页大数字） */
export function rateText(bps: number | null | undefined): string {
  return rateReading(bps).text;
}

/** `下行 / 上行` 一格；某一侧未知只影响那一侧，两侧都未知写 `— / —` */
export function ratePairText(
  down: number | null | undefined,
  up: number | null | undefined,
): string {
  return `${rateText(down)} / ${rateText(up)}`;
}

/** 带单位的读数（详情页拓扑边：`862 Mbps`）；未知只写 `—`，不给空单位 */
export function rateWithUnit(
  bps: number | null | undefined,
  unit = "Mbps",
): string {
  const r = rateReading(bps);
  return r.kind === "unknown" ? r.text : `${r.text} ${unit}`;
}

/** 排序用数值：未知给 null，由 `compareRate` 统一沉到末尾 */
export function rateSortValue(bps: number | null | undefined): number | null {
  return rateReading(bps).mbps;
}

/** 速率排序：未知永远排在最后（升降序都不许把未知顶到前面） */
export function compareRate(
  a: number | null,
  b: number | null,
  desc: boolean,
): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  return desc ? b - a : a - b;
}
