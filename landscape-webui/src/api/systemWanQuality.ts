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
