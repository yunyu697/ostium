/**
 * 可空数值的求和 / 取最大（R3-F3 / V4）：**缺一项不等于那一项是 0**。
 *
 * 后端有的计数以大整数或字符串下发（`iface_stats.ingress_bps`、
 * `traffic_24h.ingress_bytes`、`rules[].hits`），前端过去写 `Number(x) || 0`
 * 再把几项相加：字段缺失、空串、`NaN` 都被折成 0，于是「读不到」被画成一个
 * 偏小的合计数，看上去像是真的。这里只保留两种结果——**可算**与**未知**：
 * 参与求和的任一项未知，合计就是未知；不再用 0 补位。
 */

/** 单个字段转可空数：接受 `string | number | null`，非有限数一律未知。 */
export function numOrNull(
  v: string | number | null | undefined,
): number | null {
  if (v === null || v === undefined) return null;
  if (typeof v === "string" && v.trim() === "") return null;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}

/** 求和：任一项未知 → `null`（不是把缺项当 0 少算）。 */
export function sumOrNull(
  values: ReadonlyArray<number | null | undefined>,
): number | null {
  if (!values.length) return null;
  let total = 0;
  for (const v of values) {
    if (v === null || v === undefined || !Number.isFinite(v)) return null;
    total += v;
  }
  return total;
}

/** 取最大：全未知 → `null`；忽略未知项不影响已知项的判断。 */
export function maxOrNull(
  values: ReadonlyArray<number | null | undefined>,
): number | null {
  let best: number | null = null;
  for (const v of values) {
    if (v === null || v === undefined || !Number.isFinite(v)) continue;
    if (best === null || v > best) best = v;
  }
  return best;
}

/** 一组值里有多少项未知（用于「N 项没读到」这类提示，不参与计算）。 */
export function countUnknown(
  values: ReadonlyArray<number | null | undefined>,
): number {
  let n = 0;
  for (const v of values) {
    if (v === null || v === undefined || !Number.isFinite(v)) n += 1;
  }
  return n;
}

/**
 * 均值：**只除读到的那些样本**（R3-F7）。一个都没读到 → `null`，不是 0。
 *
 * 与求和不同——求和的任一项未知会让合计失效，均值的分母本来就是「有多少个样本」，
 * 所以缺样本不该把均值拽向 0：曲线有 3 个点没采到，均值仍按采到的那些点算。
 */
export function meanOrNull(
  values: ReadonlyArray<number | null | undefined>,
): number | null {
  let total = 0;
  let known = 0;
  for (const v of values) {
    if (v === null || v === undefined || !Number.isFinite(v)) continue;
    total += v;
    known += 1;
  }
  return known ? total / known : null;
}
