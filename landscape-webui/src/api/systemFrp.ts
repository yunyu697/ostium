import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/frp", timeout: 30000 }),
);

export interface FrpProxyView {
  name: string;
  type: string;
  local_ip: string;
  local_port: number;
  remote_port: number | null;
  custom_domains: string;
  subdomain: string;
  enabled: boolean;
  online: boolean;
}

export interface FrpConfigView {
  server_addr: string;
  server_port: number;
  has_token: boolean;
  tls_enable: boolean;
  transport: string;
  login_fail_exit: boolean;
  check_updates: boolean;
  proxies: FrpProxyView[];
  updated_at: number;
}

export interface FrpStatus {
  supported: boolean;
  installed: boolean;
  running: boolean;
  enabled: boolean;
  current_version: string;
  binary_path: string;
  config_path: string;
  unit: string;
  config: FrpConfigView;
  last_error: string;
}

export interface FrpConfigInput {
  server_addr: string;
  server_port: number;
  token?: string;
  clear_token: boolean;
  tls_enable: boolean;
  transport: string;
  login_fail_exit: boolean;
  check_updates: boolean;
  proxies: FrpProxyView[];
}

export interface FrpReleaseInfo {
  current: string;
  latest: string;
  versions: string[];
  source: string;
}

export interface FrpLogs {
  unit: string;
  tail: string;
  lines: string;
  error: string;
}

export async function get_frp(): Promise<FrpStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function get_frp_releases(): Promise<FrpReleaseInfo> {
  const body: any = await api.get("/releases");
  return body?.data ?? body;
}

export async function install_frp(version = ""): Promise<FrpStatus> {
  const body: any = await api.post("/install", { version });
  return body?.data ?? body;
}

export async function save_frp_config(
  payload: FrpConfigInput,
): Promise<FrpStatus> {
  const body: any = await api.put("/config", payload);
  return body?.data ?? body;
}

export async function start_frp(): Promise<FrpStatus> {
  const body: any = await api.post("/start");
  return body?.data ?? body;
}

export async function stop_frp(): Promise<FrpStatus> {
  const body: any = await api.post("/stop");
  return body?.data ?? body;
}

export async function export_frp_config(): Promise<FrpConfigExport> {
  const body: any = await api.get("/config/export");
  return body?.data ?? body;
}

export async function reconnect_frp(): Promise<FrpStatus> {
  const body: any = await api.post("/reconnect");
  return body?.data ?? body;
}

export async function get_frp_logs(tail = 120): Promise<FrpLogs> {
  const body: any = await api.get("/logs", { params: { tail } });
  return body?.data ?? body;
}

export interface FrpConfigExport {
  filename: string;
  content: string;
}

export async function get_frp_panel_hint(): Promise<{
  panel_port: number;
  exposed: boolean;
  hint: string;
}> {
  const body: any = await api.get("/panel-hint");
  return body?.data ?? body;
}
