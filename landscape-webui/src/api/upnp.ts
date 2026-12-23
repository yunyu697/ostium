import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/upnp", timeout: 20000 }),
);

export interface UpnpMappingView {
  rule_id: string;
  client_ip: string;
  external_port: number;
  internal_port: number;
  protocol: string;
  description: string;
  lease_secs: number;
  created_at: number;
  /** null = 永久映射 */
  expires_at: number | null;
  /** 剩余秒数；永久映射为 null */
  remaining_secs: number | null;
}

export interface UpnpStatusView {
  enabled: boolean;
  allow_natpmp: boolean;
  wan_link_id: string | null;
  default_lease_secs: number;
  max_lease_secs: number;
  reserved_ports: number[];
  lan_cidrs: string[];
  mappings: UpnpMappingView[];
}

export interface UpnpConfigUpdate {
  enabled: boolean;
  allow_natpmp: boolean;
  wan_link_id: string | null;
  default_lease_secs: number;
  max_lease_secs: number;
  reserved_ports: number[];
}

export interface UpnpAuditView {
  ts: number;
  outcome: "accepted" | "rejected" | "deleted" | "expired";
  client_ip: string | null;
  external_port: number | null;
  internal_port: number | null;
  protocol: string | null;
  description: string;
  detail: string;
}

export interface DmzView {
  enabled: boolean;
  target_ip: string | null;
  rule_id: string | null;
  excluded_below: number;
  excluded_by_rules: number;
}

export async function get_upnp_status(): Promise<UpnpStatusView> {
  const body: any = await api.get("/status");
  return body?.data ?? body;
}

export async function save_upnp_config(
  payload: UpnpConfigUpdate,
): Promise<UpnpStatusView> {
  const body: any = await api.put("/config", payload);
  return body?.data ?? body;
}

export async function get_upnp_mappings(): Promise<UpnpMappingView[]> {
  const body: any = await api.get("/mappings");
  return body?.data ?? body;
}

export async function delete_upnp_mapping(rule_id: string): Promise<void> {
  await api.delete(`/mappings/${rule_id}`);
}

export async function get_upnp_audit(limit = 100): Promise<UpnpAuditView[]> {
  const body: any = await api.get("/audit", { params: { limit } });
  return body?.data ?? body;
}

export async function get_dmz(): Promise<DmzView> {
  const body: any = await api.get("/dmz");
  return body?.data ?? body;
}

export async function save_dmz(
  enabled: boolean,
  target_ip: string | null,
): Promise<DmzView> {
  const body: any = await api.put("/dmz", { enabled, target_ip });
  return body?.data ?? body;
}

export async function clear_dmz(): Promise<DmzView> {
  const body: any = await api.delete("/dmz");
  return body?.data ?? body;
}
