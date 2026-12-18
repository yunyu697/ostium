import {
  getLanDeviceTraffic,
  getLanDevices,
} from "@landscape-router/types/api/lan-devices/lan-devices";
import type {
  LanDeviceTrafficResponse,
  LanDeviceView,
} from "@landscape-router/types/api/schemas";

export async function get_lan_devices(): Promise<LanDeviceView[]> {
  return (await getLanDevices()) ?? [];
}

export async function get_lan_device_traffic(): Promise<LanDeviceTrafficResponse> {
  return (
    (await getLanDeviceTraffic()) ?? {
      generated_at: 0,
      window_24h_start: 0,
      window_7d_start: 0,
      window_end: 0,
      available: false,
      reason: "empty response",
      items: [],
    }
  );
}
