/** 状态卡主值统一出口：没有读数就是「—」，不写 0、不写空串。 */
export const STATUS_DASH = "—";

export function dash_missing(
  value: string | number | null | undefined,
): string {
  if (value === null || value === undefined) return STATUS_DASH;
  const text = String(value).trim();
  return text ? text : STATUS_DASH;
}

/** 成对计数（在线/总数、已授权/网络数）：任一项没读到就整项写「—」。 */
export function ratio_text(
  part: number | null | undefined,
  total: number | null | undefined,
): string {
  if (
    part === null ||
    part === undefined ||
    total === null ||
    total === undefined ||
    !Number.isFinite(part) ||
    !Number.isFinite(total)
  ) {
    return STATUS_DASH;
  }
  return `${part} / ${total}`;
}
