import axios from "axios";
import { applyInterceptors } from "@/api";

const revAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system", timeout: 30000 }),
);

export interface ConfigRevisionMeta {
  id: string;
  created_at: number;
  reason: string;
  version: string;
  bytes: number;
  sha256: string;
  lines: number;
  current: boolean;
}

export interface ConfigRevisionList {
  revisions: ConfigRevisionMeta[];
  current_id: string | null;
  max_revisions: number;
}

export interface ConfigRevisionDetail {
  meta: ConfigRevisionMeta;
  content: string;
}

export interface ConfigRevisionDiffLine {
  kind: "same" | "add" | "remove";
  text: string;
}

export interface ConfigRevisionDiff {
  left_id: string;
  right_id: string;
  added: number;
  removed: number;
  truncated: boolean;
  lines: ConfigRevisionDiffLine[];
}

export interface RestoreConfigRevisionResponse {
  staged: boolean;
  restart_required: boolean;
  filename: string;
  backup_id: string;
  version: string;
}

export async function list_config_revisions(): Promise<ConfigRevisionList> {
  const resp: any = await revAxios.get("/config/revisions");
  return resp?.data ?? { revisions: [], current_id: null, max_revisions: 0 };
}

export async function create_config_revision(
  reason: string,
): Promise<ConfigRevisionMeta> {
  const resp: any = await revAxios.post("/config/revisions", { reason });
  return resp?.data;
}

export async function get_config_revision(
  id: string,
): Promise<ConfigRevisionDetail> {
  const resp: any = await revAxios.get(`/config/revisions/${id}`);
  return resp?.data;
}

export async function diff_config_revision(
  id: string,
  against?: string,
): Promise<ConfigRevisionDiff> {
  const resp: any = await revAxios.get(`/config/revisions/${id}/diff`, {
    params: against ? { against } : undefined,
  });
  return resp?.data;
}

export async function restore_config_revision(
  id: string,
): Promise<RestoreConfigRevisionResponse> {
  const resp: any = await revAxios.post(`/config/revisions/${id}/restore`);
  return resp?.data;
}

export async function download_config_revision(
  meta: ConfigRevisionMeta,
): Promise<void> {
  const blob: any = await revAxios.get(
    `/config/revisions/${meta.id}/download`,
    { responseType: "blob" },
  );
  const url = window.URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `ostium_init_v${meta.version}_${meta.id}.toml`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.URL.revokeObjectURL(url);
}
