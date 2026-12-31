/** bonding 读数缺失时统一显示长横线，绝不把缺值补成 0。 */
export function bond_reading_text(value: string | null | undefined): string {
  const text = typeof value === "string" ? value.trim() : "";
  if (!text || text === "unknown" || text === "missing") return "—";
  return text;
}

export function bond_speed_text(speed_mbps: number | null | undefined): string {
  return typeof speed_mbps === "number" &&
    Number.isFinite(speed_mbps) &&
    speed_mbps > 0
    ? `${speed_mbps} Mbps`
    : "—";
}
