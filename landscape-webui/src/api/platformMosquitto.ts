import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/platform/mosquitto", timeout: 30000 }),
);

export interface MosquittoConfig {
  port: number;
  bind_address: string;
  allow_anonymous: boolean;
  persistence: boolean;
}

export interface MosquittoStatus extends MosquittoConfig {
  supported: boolean;
  installed: boolean;
  running: boolean;
  enabled: boolean;
  health: boolean;
  current_version: string;
  config_path: string;
  passwd_path: string;
  unit: string;
  users: string[];
}

export interface MosquittoReleases {
  current: string;
  latest: string;
  versions: string[];
  source: string;
}

export interface MosquittoLogs {
  unit: string;
  logs: string;
}

export async function get_mosquitto(): Promise<MosquittoStatus> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function get_mosquitto_releases(): Promise<MosquittoReleases> {
  const body: any = await api.get("/releases");
  return body?.data ?? body;
}

export async function install_mosquitto(
  version = "",
): Promise<MosquittoStatus> {
  const body: any = await api.post(
    "/install",
    { version },
    { timeout: 360000 },
  );
  return body?.data ?? body;
}

export async function start_mosquitto(): Promise<MosquittoStatus> {
  const body: any = await api.post("/start", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function stop_mosquitto(): Promise<MosquittoStatus> {
  const body: any = await api.post("/stop", null, { timeout: 60000 });
  return body?.data ?? body;
}

export async function uninstall_mosquitto(): Promise<MosquittoStatus> {
  const body: any = await api.post("/uninstall", null, { timeout: 120000 });
  return body?.data ?? body;
}

export async function get_mosquitto_logs(tail = 120): Promise<MosquittoLogs> {
  const body: any = await api.get("/logs", { params: { tail } });
  return body?.data ?? body;
}

export async function save_mosquitto_config(
  config: MosquittoConfig,
): Promise<MosquittoStatus> {
  const body: any = await api.post("/config", config, { timeout: 60000 });
  return body?.data ?? body;
}

export async function add_mosquitto_user(
  username: string,
  password: string,
): Promise<MosquittoStatus> {
  const body: any = await api.post(
    "/users",
    { username, password },
    { timeout: 60000 },
  );
  return body?.data ?? body;
}

export async function remove_mosquitto_user(
  username: string,
): Promise<MosquittoStatus> {
  const body: any = await api.delete(`/users/${encodeURIComponent(username)}`, {
    timeout: 60000,
  });
  return body?.data ?? body;
}

/** 当前订阅数：broker 的 `$SYS/broker/subscriptions/count`。读不到时 `available` 为假、`note` 说原因。 */
export interface MosquittoSubscriptions {
  available: boolean;
  count: number | null;
  note: string;
}

export async function get_mosquitto_subscriptions(): Promise<MosquittoSubscriptions> {
  const body: any = await api.get("/subscriptions", { timeout: 20000 });
  return body?.data ?? body;
}
