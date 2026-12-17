import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/platform/fail2ban", timeout: 30000 }),
);

export interface GuardConfig {
  bantime: number;
  findtime: number;
  maxretry: number;
  ignoreip: string[];
  sshd: boolean;
  ostium: boolean;
  mosquitto: boolean;
}

export interface GuardJailStatus {
  id: string;
  name: string;
  port: string;
  enabled: boolean;
  active: boolean;
  currently_failed: number;
  total_failed: number;
  currently_banned: number;
  total_banned: number;
  banned_ips: string[];
}

export interface GuardStatus {
  supported: boolean;
  installed: boolean;
  running: boolean;
  enabled: boolean;
  health: boolean;
  current_version: string;
  unit: string;
  config_path: string;
  audit_path: string;
  banned_total: number;
  jails: GuardJailStatus[];
  config: GuardConfig;
}

export interface GuardReleases {
  current: string;
  latest: string;
  versions: string[];
  source: string;
}

export interface GuardLogs {
  unit: string;
  logs: string;
  audit: string;
}

export async function get_fail2ban(): Promise<GuardStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function get_fail2ban_releases(): Promise<GuardReleases> {
  const body: any = await api.get("/releases");
  return body?.data ?? body;
}

export async function install_fail2ban(version = ""): Promise<GuardStatus> {
  const body: any = await api.post(
    "/install",
    { version },
    { timeout: 360000 },
  );
  return body?.data ?? body;
}

export async function start_fail2ban(): Promise<GuardStatus> {
  const body: any = await api.post("/start", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function stop_fail2ban(): Promise<GuardStatus> {
  const body: any = await api.post("/stop", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function uninstall_fail2ban(): Promise<GuardStatus> {
  const body: any = await api.post("/uninstall", null, { timeout: 120000 });
  return body?.data ?? body;
}

export async function get_fail2ban_logs(tail = 120): Promise<GuardLogs> {
  const body: any = await api.get("/logs", { params: { tail } });
  return body?.data ?? body;
}

export async function save_fail2ban_config(
  config: GuardConfig,
): Promise<GuardStatus> {
  const body: any = await api.post("/config", config, { timeout: 60000 });
  return body?.data ?? body;
}

export async function unban_fail2ban_ip(
  jail: string,
  ip: string,
): Promise<GuardStatus> {
  const body: any = await api.post(
    "/unban",
    { jail, ip },
    { timeout: 30000 },
  );
  return body?.data ?? body;
}
