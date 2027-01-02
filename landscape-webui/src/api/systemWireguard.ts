import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/wireguard", timeout: 30000 }),
);

export interface WireGuardConfigView {
  address: string;
  listen_port: number;
  endpoint: string;
  access_lan: boolean;
  lan_iface: string;
  wan_iface: string;
  updated_at: number;
}

export interface WireGuardPeerView {
  id: string;
  name: string;
  public_key: string;
  tunnel_ip: string;
  handshake_secs: number;
  rx_bytes: number;
  tx_bytes: number;
  online: boolean;
  exportable: boolean;
  enabled: boolean;
}

export interface WireGuardIface {
  name: string;
  ipv4: string;
}

export interface WireGuardStatus {
  supported: boolean;
  installed: boolean;
  up: boolean;
  public_key: string;
  server_address: string;
  listen_port: number;
  iface_rx_bytes: number;
  iface_tx_bytes: number;
  config: WireGuardConfigView;
  peers: WireGuardPeerView[];
  ifaces: WireGuardIface[];
  last_error: string;
}

export interface WireGuardConfigInput {
  address: string;
  listen_port: number;
  endpoint: string;
  access_lan: boolean;
  lan_iface: string;
  wan_iface: string;
}

export interface WireGuardClientConfig {
  filename: string;
  content: string;
}

export async function get_wireguard(): Promise<WireGuardStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function install_wireguard(): Promise<WireGuardStatus> {
  const body: any = await api.post("/install");
  return body?.data ?? body;
}

export async function save_wireguard_config(
  payload: WireGuardConfigInput,
): Promise<WireGuardStatus> {
  const body: any = await api.put("/config", payload);
  return body?.data ?? body;
}

export async function up_wireguard(): Promise<WireGuardStatus> {
  const body: any = await api.post("/up");
  return body?.data ?? body;
}

export async function down_wireguard(): Promise<WireGuardStatus> {
  const body: any = await api.post("/down");
  return body?.data ?? body;
}

export async function add_wireguard_peer(
  name: string,
): Promise<WireGuardStatus> {
  const body: any = await api.post("/peers", { name });
  return body?.data ?? body;
}

export async function delete_wireguard_peer(
  id: string,
): Promise<WireGuardStatus> {
  const body: any = await api.delete(`/peers/${id}`);
  return body?.data ?? body;
}

export async function set_wireguard_peer_enabled(
  id: string,
  enabled: boolean,
): Promise<WireGuardStatus> {
  const body: any = await api.post(`/peers/${id}/enabled`, { enabled });
  return body?.data ?? body;
}

export async function export_wireguard_config(): Promise<WireGuardClientConfig> {
  const body: any = await api.post("/config/export");
  return body?.data ?? body;
}

export async function import_wireguard_config(
  content: string,
): Promise<WireGuardStatus> {
  const body: any = await api.post("/config/import", { content });
  return body?.data ?? body;
}

export async function get_wireguard_peer_config(
  id: string,
): Promise<WireGuardClientConfig> {
  const body: any = await api.get(`/peers/${id}/config`);
  return body?.data ?? body;
}
