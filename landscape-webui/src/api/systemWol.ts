import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/wol", timeout: 30000 }),
);

export interface WolDevice {
  id: string;
  name: string;
  mac: string;
  iface: string;
  port: number;
  last_woken_at: number;
  created_at: number;
  updated_at: number;
}

export interface WolIface {
  name: string;
  ipv4: string;
  broadcast: string;
}

export interface WolSnapshot {
  devices: WolDevice[];
  ifaces: WolIface[];
  supported: boolean;
  online_macs?: string[];
}

export interface WolDeviceInput {
  name: string;
  mac: string;
  iface: string;
  port: number;
}

export interface WolWakeResult {
  sent: boolean;
  mac: string;
  iface: string;
  local_ip: string;
  target: string;
}

export async function get_wol(): Promise<WolSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function create_wol_device(
  payload: WolDeviceInput,
): Promise<WolDevice> {
  const body: any = await api.post("/devices", payload);
  return body?.data ?? body;
}

export async function update_wol_device(
  id: string,
  payload: WolDeviceInput,
): Promise<WolDevice> {
  const body: any = await api.put(`/devices/${id}`, payload);
  return body?.data ?? body;
}

export async function delete_wol_device(id: string): Promise<WolDevice[]> {
  const body: any = await api.delete(`/devices/${id}`);
  return body?.data ?? body;
}

export async function wake_wol_device(id: string): Promise<WolWakeResult> {
  const body: any = await api.post(`/devices/${id}/wake`);
  return body?.data ?? body;
}
