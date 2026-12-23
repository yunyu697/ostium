import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/observability", timeout: 20000 }),
);

export type SnmpAuthProtocol =
  "none" | "md5" | "sha1" | "sha224" | "sha256" | "sha384" | "sha512";

export type SnmpPrivProtocol = "none" | "des" | "aes128";
export type SyslogTransport = "udp" | "tcp";
export type SyslogLevel = "error" | "warn" | "info" | "debug";

/** 提交给后端的配置形状。口令留空表示「保留已存的值」，不回填。 */
export interface SnmpConfigPayload {
  enabled: boolean;
  port: number;
  v2c_enabled: boolean;
  community: string;
  v3_enabled: boolean;
  v3_engine_id: string;
  v3_engine_boots: number;
  v3_username: string;
  v3_auth_protocol: SnmpAuthProtocol;
  v3_auth_secret: string;
  v3_priv_protocol: SnmpPrivProtocol;
  v3_priv_secret: string;
  allowed_sources: string[];
  sys_contact: string;
  sys_location: string;
}

export interface SyslogConfigPayload {
  enabled: boolean;
  target: string;
  port: number;
  transport: SyslogTransport;
  facility: number;
  min_level: SyslogLevel;
}

export interface FlowConfigPayload {
  enabled: boolean;
  collector: string;
  port: number;
  interval_secs: number;
  engine_id: number;
}

export interface ObservabilityPayload {
  snmp: SnmpConfigPayload;
  syslog: SyslogConfigPayload;
  flow: FlowConfigPayload;
}

export interface SnmpRuntime {
  enabled: boolean;
  listening: boolean;
  port: number;
  mib_entries: number;
  engine_boots: number;
  engine_time_secs: number;
  requests_total: number;
  v2c_requests: number;
  v3_requests: number;
  rejected_sets: number;
  rejected_auth: number;
  reports_sent: number;
  last_error: string | null;
  last_request_at: number | null;
}

export interface SyslogRuntime {
  enabled: boolean;
  queued: number;
  sent: number;
  failed: number;
  dropped: number;
  dropped_disabled: number;
  retried: number;
  consecutive_failures: number;
  last_error: string | null;
  last_error_at: number | null;
  last_sent_at: number | null;
}

export interface FlowRuntime {
  enabled: boolean;
  collector: string;
  port: number;
  interval_secs: number;
  tracked_flows: number;
  records_sent: number;
  packets_sent: number;
  skipped_ipv6: number;
  skipped_zero: number;
  consecutive_failures: number;
  last_error: string | null;
  last_export_at: number | null;
}

export interface SnmpView extends Omit<
  SnmpConfigPayload,
  "community" | "v3_auth_secret" | "v3_priv_secret"
> {
  community_configured: boolean;
  auth_secret_configured: boolean;
  priv_secret_configured: boolean;
  runtime: SnmpRuntime;
}

export interface ObservabilitySnapshot {
  snmp: SnmpView;
  syslog: SyslogConfigPayload & { runtime: SyslogRuntime };
  flow: FlowConfigPayload & { runtime: FlowRuntime };
  config_path: string;
  config_load_error: string | null;
}

/**
 * 目标测试的结论。
 * `ok` 有确定性证据，`unconfirmed` 只证明本端发出去了（UDP 没有回执），
 * `failed` 才是「不可达」。界面必须把三档分开显示，不能把 `unconfirmed` 画成绿。
 */
export type ProbeState = "ok" | "unconfirmed" | "failed";

export interface ProbeOutcome {
  target: string;
  state: ProbeState;
  detail: string;
  elapsed_ms: number;
}

export async function get_observability(): Promise<ObservabilitySnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function save_observability(
  payload: ObservabilityPayload,
): Promise<ObservabilitySnapshot> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

export async function test_observability(
  kind: "snmp" | "syslog" | "flow",
  payload: ObservabilityPayload,
): Promise<ProbeOutcome> {
  const body: any = await api.post(`/test/${kind}`, payload);
  return body?.data ?? body;
}
