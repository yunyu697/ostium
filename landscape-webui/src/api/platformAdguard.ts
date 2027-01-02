import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/platform/adguard", timeout: 30000 }),
);

export interface AdguardStatus {
  supported: boolean;
  installed: boolean;
  running: boolean;
  enabled: boolean;
  current_version: string;
  binary_path: string;
  config_path: string;
  unit: string;
  dns_port: number;
  web_port: number;
  upstream: string;
}

export interface AdguardReleases {
  current: string;
  latest: string;
  versions: string[];
  source: string;
}

export interface AdguardInstallResult extends AdguardStatus {
  version: string;
  admin_password: string | null;
}

export interface AdguardLogs {
  logs: string;
}

/** 拦截统计：AdGuard 自己的 `/control/stats`。读不到时 `available` 为假、`note` 说原因。 */
export interface AdguardStats {
  available: boolean;
  queries: number;
  blocked: number;
  /** 拦截率百分比（0–100，一位小数）；查询数为 0 时是 null。 */
  blocked_percent: number | null;
  /** 今日查询数（服务器本地时间 0 点起）；取不到为 null。 */
  today_queries?: number | null;
  /** 本次运行天数；取不到为 null。 */
  uptime_days?: number | null;
  note: string;
}

export interface AdguardRecentRow {
  time: string;
  kind: "dns" | "upstream" | "service" | string;
  blocked: boolean;
  text: string;
  elapsed_ms: number | null;
}

export interface AdguardRecent {
  available: boolean;
  rows: AdguardRecentRow[];
  note: string;
}

export async function get_adguard(): Promise<AdguardStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function get_adguard_releases(): Promise<AdguardReleases> {
  const body: any = await api.get("/releases");
  return body?.data ?? body;
}

export async function install_adguard(
  version = "",
  upstream = "",
): Promise<AdguardInstallResult> {
  const body: any = await api.post(
    "/install",
    { version, upstream },
    { timeout: 360000 },
  );
  return body?.data ?? body;
}

export async function start_adguard(): Promise<AdguardStatus> {
  const body: any = await api.post("/start", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function stop_adguard(): Promise<AdguardStatus> {
  const body: any = await api.post("/stop", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function uninstall_adguard(): Promise<AdguardStatus> {
  const body: any = await api.post("/uninstall", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function get_adguard_logs(): Promise<AdguardLogs> {
  const body: any = await api.get("/logs");
  return body?.data ?? body;
}

export async function get_adguard_stats(): Promise<AdguardStats> {
  const body: any = await api.get("/stats");
  return body?.data ?? body;
}

export async function get_adguard_recent(): Promise<AdguardRecent> {
  const body: any = await api.get("/recent");
  return body?.data ?? body;
}
