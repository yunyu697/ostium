import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/platform/portal", timeout: 30000 }),
);

export interface PortalApp {
  id: string;
  name: string;
  summary: string;
  port: number;
  mode: "proxy" | "direct";
  upstream_bind: "loopback" | "lan";
  base_path: string;
  health_path: string;
  enabled: boolean;
  upstream_open: boolean;
  open_path: string;
}

export interface PortalAppInput {
  id: string;
  name: string;
  summary: string;
  port: number;
  mode: "proxy" | "direct";
  upstream_bind: "loopback" | "lan";
  base_path: string;
  health_path: string;
  enabled: boolean;
}

export interface PortalTicket {
  ticket: string;
  expires_in: number;
  open_path: string;
}

export async function get_portal_apps(): Promise<PortalApp[]> {
  const body: any = await api.get("");
  return body?.apps ?? body?.data?.apps ?? [];
}

export async function create_portal_app(
  payload: PortalAppInput,
): Promise<PortalApp> {
  const body: any = await api.post("/apps", payload);
  return body?.app ?? body?.data?.app;
}

export async function update_portal_app(
  id: string,
  payload: PortalAppInput,
): Promise<PortalApp> {
  const body: any = await api.put(`/apps/${id}`, payload);
  return body?.app ?? body?.data?.app;
}

export async function delete_portal_app(id: string): Promise<boolean> {
  const body: any = await api.delete(`/apps/${id}`);
  return Boolean(body?.deleted ?? body?.data?.deleted);
}

export async function get_portal_ticket(id: string): Promise<PortalTicket> {
  const body: any = await api.post(`/ticket/${id}`);
  return body?.data ?? body;
}
