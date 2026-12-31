export type WanQualityStatus =
  "healthy" | "degraded" | "unreachable" | "disabled" | "wait_probe";

/**
 * 状态语义只有四种业务态，外加「待探测」空档：
 * - disabled：总开关或目标关闭，优先于任何样本；
 * - unreachable：loss=100，或没有可读样本但本轮只有 last_error；
 * - degraded：0 < loss < 100；
 * - healthy：loss=0；
 * - wait_probe：没有样本也没有错误，缺失值不当 0 判正常。
 */
export function wan_quality_status(
  master_enabled: boolean,
  target_enabled: boolean,
  loss_pct: number | null | undefined,
  last_error: string | null | undefined,
): WanQualityStatus {
  if (!master_enabled || !target_enabled) return "disabled";
  if (typeof loss_pct === "number" && Number.isFinite(loss_pct)) {
    if (loss_pct >= 100) return "unreachable";
    if (loss_pct > 0) return "degraded";
    return "healthy";
  }
  return last_error ? "unreachable" : "wait_probe";
}
