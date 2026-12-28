import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/wan-quality", timeout: 120000 }),
);

export interface WanQualitySample {
  ts: number;
  sent: number;
  received: number;
  loss_pct: number;
  rtt_avg_ms: number | null;
  rtt_min_ms: number | null;
  rtt_max_ms: number | null;
  jitter_ms: number | null;
}

export interface WanQualityTargetView {
  id: string;
  label: string;
  iface: string;
  host: string;
  enabled: boolean;
  latest: WanQualitySample | null;
  samples: WanQualitySample[];
  last_error: string | null;
}

export interface WanQualitySnapshot {
  enabled: boolean;
  interval_secs: number;
  updated_at: number | null;
  targets: WanQualityTargetView[];
  probe_available: boolean;
}

export interface WanQualityTargetInput {
  id?: string | null;
  label: string;
  iface?: string | null;
  host: string;
  enabled: boolean;
}

export interface WanQualityConfigInput {
  enabled: boolean;
  interval_secs: number;
  targets: WanQualityTargetInput[];
}

/** 5 分钟一桶；缺样本的桶不会出现在 series 里，界面不得给空档补 0 点。 */
export interface WanQualityBucketView {
  start: number;
  samples: number;
  rtt_avg_ms: number | null;
  rtt_max_ms: number | null;
  jitter_avg_ms: number | null;
  loss_pct: number | null;
  over: number;
}

export interface WanQualityThresholds {
  rtt_ms: number;
  loss_pct: number;
  jitter_ms: number;
}

export interface WanQualitySegmentView {
  start: number;
  end: number;
  samples: number;
  rtt_avg_ms: number | null;
  rtt_max_ms: number | null;
  worst_at: number | null;
  jitter_avg_ms: number | null;
  loss_pct: number | null;
  over: number;
  complete: boolean;
}

export interface WanQualitySummaryView {
  samples: number;
  rtt_avg_ms: number | null;
  rtt_max_ms: number | null;
  worst_at: number | null;
  jitter_avg_ms: number | null;
  loss_pct: number | null;
  over: number;
}

export interface WanQualityCoverageView {
  expected_buckets: number;
  covered_buckets: number;
  samples: number;
  from: number | null;
  to: number | null;
}

export interface WanQualityHistory {
  target: string;
  label: string;
  iface: string;
  host: string;
  window_secs: number;
  bucket_secs: number;
  segment_secs: number;
  thresholds: WanQualityThresholds;
  summary: WanQualitySummaryView;
  coverage: WanQualityCoverageView;
  series: WanQualityBucketView[];
  segments: WanQualitySegmentView[];
}

export async function get_wan_quality(): Promise<WanQualitySnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function save_wan_quality(
  payload: WanQualityConfigInput,
): Promise<WanQualitySnapshot> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

export async function probe_wan_quality(): Promise<WanQualitySnapshot> {
  const body: any = await api.post("/probe");
  return body?.data ?? body;
}

export async function get_wan_quality_history(
  target?: string,
  window_secs?: number,
): Promise<WanQualityHistory> {
  const params: Record<string, string | number> = {};
  if (target) params.target = target;
  if (window_secs) params.window_secs = window_secs;
  const body: any = await api.get("/history", { params });
  return body?.data ?? body;
}
