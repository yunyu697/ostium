import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/update", timeout: 30000 }),
);

export type UpdateChannel = "stable" | "beta";

export interface UpdateSummary {
  version: string;
  tag: string;
  channel: string;
  published_at: string;
  notes?: string | null;
  prerelease: boolean;
  has_manifest: boolean;
  update_available: boolean;
}

export interface UpdateStatus {
  current_version: string;
  git: string;
  channel: UpdateChannel;
  notify: boolean;
  last_check_at?: number | null;
  latest?: UpdateSummary | null;
  last_error?: string | null;
  install_supported: boolean;
  install_reason?: string | null;
  rollback?: { version: string; backed_up_at: number } | null;
  pending_job?: string | null;
}

export interface CheckResult {
  current_version: string;
  channel: UpdateChannel;
  checked_at: number;
  latest?: UpdateSummary | null;
  update_available: boolean;
  from_cache: boolean;
  error?: string | null;
}

export interface UpdateJob {
  id: string;
  action: string;
  version?: string | null;
  phase: string;
  message: string;
  ok?: boolean | null;
  started_at: number;
  updated_at: number;
  log_tail?: string | null;
}

export async function get_status(): Promise<UpdateStatus> {
  const body: any = await api.get("/status");
  return body?.data ?? body;
}

export async function check_update(
  channel?: UpdateChannel,
  refresh = false,
): Promise<CheckResult> {
  const body: any = await api.post("/check", { channel, refresh }, {
    silent: true,
  } as any);
  return body?.data ?? body;
}

export async function list_versions(
  channel?: UpdateChannel,
): Promise<UpdateSummary[]> {
  const body: any = await api.get("/versions", {
    params: channel ? { channel } : undefined,
  });
  return body?.data ?? body ?? [];
}

export async function install_update(payload: {
  version?: string | null;
  channel?: UpdateChannel;
}): Promise<UpdateJob> {
  const body: any = await api.post("/install", payload);
  return body?.data ?? body;
}

export async function rollback_update(): Promise<UpdateJob> {
  const body: any = await api.post("/rollback");
  return body?.data ?? body;
}

export async function get_job(id: string): Promise<UpdateJob> {
  const body: any = await api.get("/job", { params: { id } });
  return body?.data ?? body;
}

export async function save_settings(payload: {
  channel?: UpdateChannel;
  notify?: boolean;
}): Promise<any> {
  const body: any = await api.post("/settings", payload);
  return body?.data ?? body;
}
