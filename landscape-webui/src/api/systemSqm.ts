import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/sqm", timeout: 30000 }),
);

export interface SqmConfig {
  enabled: boolean;
  wan_iface: string;
  lan_iface: string;
  upload_kbps: number;
  download_kbps: number;
  overhead: number;
  updated_at: number;
  last_error: string;
}

export interface SqmLinkStatus {
  role: "wan" | "lan";
  iface: string;
  configured_kbps: number;
  qdisc: string;
  applied: boolean;
}

export interface SqmPendingStatus {
  token: string;
  seconds_left: number;
}

export interface SqmStatus {
  config: SqmConfig;
  links: SqmLinkStatus[];
  pending: SqmPendingStatus | null;
  supported: boolean;
  now: number;
}

export interface SqmApplyResult {
  token: string;
  seconds_left: number;
  config: SqmConfig;
}

export interface SqmApplyPayload {
  wan_iface: string;
  lan_iface: string;
  upload_kbps: number;
  download_kbps: number;
  overhead: number;
}

export async function get_sqm(): Promise<SqmStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function apply_sqm(
  payload: SqmApplyPayload,
): Promise<SqmApplyResult> {
  const body: any = await api.post("/apply", payload);
  return body?.data ?? body;
}

export async function confirm_sqm(token: string): Promise<SqmStatus> {
  const body: any = await api.post("/confirm", { token });
  return body?.data ?? body;
}

export async function disable_sqm(): Promise<SqmStatus> {
  const body: any = await api.post("/disable");
  return body?.data ?? body;
}
