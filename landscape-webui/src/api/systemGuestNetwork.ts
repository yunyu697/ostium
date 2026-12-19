import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/guest-networks", timeout: 30000 }),
);

export interface GuestNetwork {
  id: string;
  name: string;
  iface_name: string;
  parent: string;
  vlan_id: number;
  server_ip: string;
  prefix_len: number;
  range_start: string;
  range_end: string;
  lease_time: number;
  created_at: number;
}

export interface GuestNetworkSnapshot {
  networks: GuestNetwork[];
  firewall_available: boolean;
  lan_bridge: string;
}

export interface GuestNetworkInput {
  name: string;
  parent: string;
  vlan_id: number;
  server_ip: string;
  prefix_len: number;
  range_start?: string | null;
  range_end?: string | null;
  lease_time?: number | null;
}

export async function get_guest_networks(): Promise<GuestNetworkSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function create_guest_network(
  payload: GuestNetworkInput,
): Promise<GuestNetwork> {
  const body: any = await api.post("", payload);
  return body?.data ?? body;
}

export async function delete_guest_network(
  id: string,
): Promise<GuestNetwork[]> {
  const body: any = await api.delete(`/${encodeURIComponent(id)}`);
  return body?.data ?? body;
}
