import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/alerts", timeout: 30000 }),
);

export type AlertSeverity = "info" | "warning" | "critical";

export interface AlertDelivery {
  status: string;
  attempts: number;
  last_at: number | null;
  last_error: string;
}

export interface AlertEvent {
  id: string;
  first_at: number;
  last_at: number;
  severity: AlertSeverity;
  source: string;
  kind: string;
  title: string;
  detail: string;
  dedupe_key: string;
  count: number;
  acknowledged: boolean;
  /** 只有「状态已恢复、由系统自动确认」才为 true；用户手工 ack 不算恢复。 */
  resolved: boolean;
  silenced_until: number | null;
  delivery: AlertDelivery;
}

export interface MaintenanceWindow {
  enabled: boolean;
  start_at: number | null;
  end_at: number | null;
  note: string;
}

export interface AlertSettings {
  enabled: boolean;
  disk_threshold_percent: number;
  cert_warn_days: number;
  maintenance: MaintenanceWindow;
}

export interface AlertStatus {
  total: number;
  unacked: number;
  critical_unacked: number;
  settings: AlertSettings;
  webhook_enabled: boolean;
  webhook_url: string;
  maintenance_active: boolean;
  maintenance_until: number | null;
}

export interface AlertList {
  events: AlertEvent[];
  total: number;
  unacked: number;
  critical_unacked: number;
}

export interface WebhookView {
  enabled: boolean;
  url: string;
  has_secret: boolean;
  timeout_ms: number;
  max_retries: number;
}

export interface WebhookInput {
  enabled: boolean;
  url: string;
  secret?: string | null;
  timeout_ms?: number | null;
  max_retries?: number | null;
  clear_secret?: boolean;
}

export interface WebhookTestResult {
  ok: boolean;
  attempts: number;
  error: string;
}

export interface AlertQuery {
  limit?: number;
  severity?: AlertSeverity | null;
  source?: string | null;
  unacked?: boolean | null;
}

export async function get_alert_status(): Promise<AlertStatus> {
  const body: any = await api.get("/status");
  return body?.data ?? body;
}

export async function list_alerts(query: AlertQuery = {}): Promise<AlertList> {
  const body: any = await api.get("", {
    params: {
      limit: query.limit ?? 200,
      severity: query.severity || undefined,
      source: query.source || undefined,
      unacked: query.unacked === true ? true : undefined,
    },
  });
  return body?.data ?? body;
}

export async function ack_alert(id: string): Promise<AlertEvent> {
  const body: any = await api.post(`/${id}/ack`);
  return body?.data ?? body;
}

export async function ack_all_alerts(): Promise<{ acknowledged: number }> {
  const body: any = await api.post("/ack-all");
  return body?.data ?? body;
}

export async function silence_alert(
  id: string,
  seconds: number,
): Promise<AlertEvent> {
  const body: any = await api.post(`/${id}/silence`, { seconds });
  return body?.data ?? body;
}

export async function get_alert_settings(): Promise<AlertSettings> {
  const body: any = await api.get("/settings");
  return body?.data ?? body;
}

export async function save_alert_settings(
  settings: AlertSettings,
): Promise<AlertSettings> {
  const body: any = await api.put("/settings", settings);
  return body?.data ?? body;
}

export async function get_alert_webhook(): Promise<WebhookView> {
  const body: any = await api.get("/webhook");
  return body?.data ?? body;
}

export async function save_alert_webhook(
  input: WebhookInput,
): Promise<WebhookView> {
  const body: any = await api.put("/webhook", input);
  return body?.data ?? body;
}

export async function test_alert_webhook(): Promise<WebhookTestResult> {
  const body: any = await api.post("/webhook/test");
  return body?.data ?? body;
}
