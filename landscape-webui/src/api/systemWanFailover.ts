import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/wan-failover", timeout: 120000 }),
);

export type WanFailoverState =
  | "disabled"
  | "normal"
  | "degraded"
  | "failover"
  | "waiting_primary"
  | "waiting_idle"
  | "both_down"
  | "error";

export interface WanFailoverLinkView {
  link_id: string;
  name: string;
  iface: string;
  role: "primary" | "standby";
  healthy: boolean | null;
  loss_pct: number | null;
  rtt_avg_ms: number | null;
  jitter_ms: number | null;
  consecutive_failures: number;
  consecutive_successes: number;
  last_probe_ts: number | null;
  last_error: string | null;
}

export interface WanFailoverEvent {
  ts: number;
  event_type: string;
  from_link: string | null;
  to_link: string | null;
  reason: string;
  result: string;
  detail: string;
}

export interface WanFailoverSnapshot {
  enabled: boolean;
  primary_link_id: string | null;
  standby_link_ids: string[];
  check_interval_secs: number;
  failure_rounds: number;
  recovery_rounds: number;
  failback_hold_secs: number;
  sticky_idle_secs: number;
  max_loss_pct: number;
  max_rtt_ms: number;
  probe_host: string;
  active_link_id: string | null;
  state: WanFailoverState;
  state_label: string;
  state_reason: string;
  state_since: number | null;
  last_switch_ts: number | null;
  last_switch_reason: string | null;
  active_sessions: number | null;
  sticky_state: "idle" | "busy" | "unknown";
  probe_available: boolean;
  links: WanFailoverLinkView[];
  events: WanFailoverEvent[];
}

export interface WanFailoverConfigInput {
  enabled: boolean;
  primary_link_id: string | null;
  standby_link_ids: string[];
  check_interval_secs: number;
  failure_rounds: number;
  recovery_rounds: number;
  failback_hold_secs: number;
  sticky_idle_secs: number;
  max_loss_pct: number;
  max_rtt_ms: number;
  probe_host: string;
}

export async function get_wan_failover(): Promise<WanFailoverSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function save_wan_failover(
  payload: WanFailoverConfigInput,
): Promise<WanFailoverSnapshot> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

export async function probe_wan_failover(): Promise<WanFailoverSnapshot> {
  const body: any = await api.post("/probe");
  return body?.data ?? body;
}

export async function force_failback_wan_failover(): Promise<WanFailoverSnapshot> {
  const body: any = await api.post("/failback");
  return body?.data ?? body;
}
