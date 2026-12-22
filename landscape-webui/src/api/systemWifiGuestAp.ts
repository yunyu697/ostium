import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/wifi-guest-ap",
    timeout: 30000,
  }),
);

export interface WifiPhyInfo {
  phy: string;
  supports_ap: boolean;
  channels_2g: number[];
  channels_5g: number[];
}

export interface WifiIfaceInfo {
  name: string;
  phy: WifiPhyInfo | null;
}

export interface WifiClient {
  mac: string;
  signal_dbm: number | null;
  rx_bytes: number | null;
  tx_bytes: number | null;
}

export interface WifiGuestApStatus {
  state: string;
  ssid: string;
  channel: number;
  stations: number;
  clients: WifiClient[];
}

export interface WifiGuestApView {
  iface: string;
  ssid: string;
  band: string;
  channel: number;
  isolation: boolean;
  server_ip: string;
  prefix_len: number;
  range_start: string;
  range_end: string;
  lease_time: number;
  created_at: number;
}

export interface WifiGuestApSnapshot {
  ap: WifiGuestApView | null;
  status: WifiGuestApStatus | null;
  ifaces: WifiIfaceInfo[];
  hostapd_available: boolean;
  firewall_available: boolean;
  lan_bridge: string;
}

export interface WifiGuestApInput {
  iface: string;
  ssid: string;
  passphrase: string;
  band: string;
  channel: number | null;
  isolation: boolean;
  server_ip: string;
  prefix_len: number;
  range_start: string | null;
  range_end: string | null;
  lease_time: number | null;
}

export interface WifiGuestApPreview {
  hostapd_config: string;
  channel: number;
  server_ip: string;
  range_start: string;
  range_end: string;
  warnings: string[];
}

export async function get_wifi_guest_ap(): Promise<WifiGuestApSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function preview_wifi_guest_ap(
  payload: WifiGuestApInput,
): Promise<WifiGuestApPreview> {
  const body: any = await api.post("/preview", payload);
  return body?.data ?? body;
}

export async function apply_wifi_guest_ap(
  payload: WifiGuestApInput,
): Promise<WifiGuestApStatus> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

export async function delete_wifi_guest_ap(): Promise<WifiGuestApView> {
  const body: any = await api.delete("");
  return body?.data ?? body;
}
