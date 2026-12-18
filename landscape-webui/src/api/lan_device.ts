import {
  getDeviceGuard,
  getDeviceGuardAudit,
  getLanDeviceTraffic,
  getLanDevices,
  updateDeviceGuard,
} from "@landscape-router/types/api/lan-devices/lan-devices";
import type {
  DeviceGuardActionRequest,
  DeviceGuardAuditResponse,
  DeviceGuardControl,
  DeviceGuardStateView,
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

export async function get_device_guard(): Promise<DeviceGuardStateView> {
  return (
    (await getDeviceGuard()) ?? {
      server_time: 0,
      available: false,
      last_error: "empty response",
      last_applied_at: null,
      controls: [],
    }
  );
}

export async function get_device_guard_audit(
  limit = 20,
): Promise<DeviceGuardAuditResponse> {
  return (await getDeviceGuardAudit({ limit })) ?? { total: 0, entries: [] };
}

export async function update_device_guard(
  entry_id: string,
  body: DeviceGuardActionRequest,
): Promise<DeviceGuardControl> {
  return await updateDeviceGuard(entry_id, body);
}
