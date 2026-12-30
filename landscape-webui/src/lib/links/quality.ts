/**
 * 质量读数三态（R3-F2 / V2）：**没采到丢包不等于丢包 0%**。
 *
 * 顶条那颗状态灯原来按 `loss ?? 0` 判阈值：只要 RTT 有值、丢包没值，就落进
 * 「丢包 0% → 正常」的绿档。后端把「没采到」表达为 `loss: null`
 * （`WanQualitySample`，`landscape-webserver/src/system/wan_quality.rs:99–102`），
 * 所以这里把三态收成一个函数：`ok` 要求 RTT 与丢包**都在**且都低于阈值。
 *
 * 返回值沿用页面既有的四个灯色类（`lq-dot is-idle / is-ok / is-warn / is-bad`），
 * 未知落 `idle`——「还没测」与「测了没事」必须长得不一样。
 */

export type QualityTone = "idle" | "ok" | "warn" | "bad";

export interface QualityThresholds {
  rtt_ms: number;
  loss_pct: number;
}

export interface QualitySampleView {
  rtt: number | null;
  loss: number | null;
}

export const DEFAULT_QUALITY_THRESHOLDS: QualityThresholds = {
  rtt_ms: 20,
  loss_pct: 1,
};

/**
 * 顶条状态灯：
 * - 没有样本 / 缺 RTT → `idle`（未探测）；
 * - 有 RTT 但缺丢包 → `idle`（不许把缺的当 0 判成正常）；
 * - 丢包 ≥ 阈值 → `bad`；RTT ≥ 阈值 → `warn`；两项都在且都低 → `ok`。
 */
export function qualityTone(
  sample: QualitySampleView | null | undefined,
  thresholds: QualityThresholds = DEFAULT_QUALITY_THRESHOLDS,
): QualityTone {
  if (!sample) return "idle";
  const rtt = sample.rtt;
  const loss = sample.loss;
  if (rtt === null || rtt === undefined) return "idle";
  if (loss === null || loss === undefined) return "idle";
  if (!Number.isFinite(rtt) || !Number.isFinite(loss)) return "idle";
  if (loss >= thresholds.loss_pct) return "bad";
  if (rtt >= thresholds.rtt_ms) return "warn";
  return "ok";
}

/** 顶条文案该用哪一个键：两项齐 → `ok`；只有 RTT → `partial`；都没有 → `none` */
export type QualityNowKind = "ok" | "partial" | "none";

export function qualityNowKind(
  sample: QualitySampleView | null | undefined,
): QualityNowKind {
  if (!sample || sample.rtt === null || sample.rtt === undefined) return "none";
  if (!Number.isFinite(sample.rtt)) return "none";
  if (sample.loss === null || sample.loss === undefined) return "partial";
  if (!Number.isFinite(sample.loss)) return "partial";
  return "ok";
}
