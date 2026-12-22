import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/power-health", timeout: 60000 }),
);

export interface PowerHealthConfig {
  enabled: boolean;
  interval_secs: number;
  ups_enabled: boolean;
  ups_name: string;
  disk_enabled: boolean;
  disk_device: string;
  smart_temp_max_c: number;
  smart_reallocated_max: number;
  smart_pending_max: number;
  smart_uncorrectable_max: number;
}

export interface UpsView {
  available: boolean;
  tool_present: boolean;
  reason: string | null;
  name: string;
  state: "online" | "on_battery" | "low_battery" | "unavailable";
  status_flags: string[];
  on_battery: boolean;
  low_battery: boolean;
  charge_pct: number | null;
  runtime_secs: number | null;
  load_pct: number | null;
  input_voltage: number | null;
  battery_voltage: number | null;
  manufacturer: string | null;
  model: string | null;
  status_text: string | null;
}

export interface DiskView {
  available: boolean;
  tool_present: boolean;
  reason: string | null;
  device: string;
  model: string | null;
  serial: string | null;
  size_bytes: number | null;
  smart_supported: boolean | null;
  health_passed: boolean | null;
  temperature_c: number | null;
  power_on_hours: number | null;
  reallocated_sectors: number | null;
  pending_sectors: number | null;
  uncorrectable_sectors: number | null;
  warn_reasons: string[];
  state: "healthy" | "warn" | "unavailable";
}

export interface DiskSummary {
  name: string;
  model: string | null;
  size_bytes: number | null;
  rotational: boolean | null;
  removable: boolean | null;
}

export interface PowerHealthEvent {
  seq: number;
  ts: number;
  target: string;
  kind: string;
  level: "info" | "warning" | "critical" | "recovered";
  detail: string;
}

export interface PowerHealthSnapshot {
  config: PowerHealthConfig;
  ups: UpsView;
  disk: DiskView;
  disks: DiskSummary[];
  events: PowerHealthEvent[];
  updated_at: number | null;
  upsc_present: boolean;
  smartctl_present: boolean;
}

export async function get_power_health(): Promise<PowerHealthSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function save_power_health(
  payload: PowerHealthConfig,
): Promise<PowerHealthSnapshot> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

export async function refresh_power_health(): Promise<PowerHealthSnapshot> {
  const body: any = await api.post("/refresh");
  return body?.data ?? body;
}
