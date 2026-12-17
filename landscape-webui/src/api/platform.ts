import axios from "axios";
import { applyInterceptors } from "@/api";

const platformAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/platform", timeout: 120000 }),
);

export interface ServiceApp {
  id: string;
  name: string;
  summary: string;
  package: string;
  unit: string;
  ports: number[];
  data_dirs: string[];
  config_dirs: string[];
  installed: boolean;
  running: boolean;
  enabled: boolean;
  health: boolean;
}

export interface BackupFile {
  file: string;
  target: string;
  bytes: number;
  sha256: string;
  created_at: number;
}

export interface BackupTarget {
  id: string;
  name: string;
  unit: string;
  data_path: string;
  data_bytes: number;
  backups: BackupFile[];
  latest: BackupFile | null;
}

export interface ComposeProject {
  name: string;
  path: string;
  updated_at: number;
  services: {
    Name?: string;
    Service?: string;
    State?: string;
    Status?: string;
  }[];
  running: number;
  state: string;
  error: string | null;
  content?: string;
  open_port?: number | null;
  template?: string | null;
}

export async function list_service_apps(): Promise<ServiceApp[]> {
  const resp: any = await platformAxios.get("/services");
  return Array.isArray(resp) ? resp : (resp?.data ?? []);
}

export async function service_action(
  id: string,
  action: "install" | "start" | "stop" | "uninstall",
): Promise<ServiceApp> {
  const resp: any = await platformAxios.post(`/services/${id}/${action}`);
  return resp?.status ?? resp;
}

export async function service_logs(id: string, tail = 120): Promise<string> {
  const resp: any = await platformAxios.get(`/services/${id}/logs`, {
    params: { tail },
  });
  return resp?.lines ?? "";
}

export async function list_workloads(): Promise<{
  available: boolean;
  tool: string | null;
  install_hint: string | null;
  projects: ComposeProject[];
}> {
  const resp: any = await platformAxios.get("/compose");
  return resp?.available !== undefined
    ? resp
    : { available: false, tool: null, install_hint: null, projects: [] };
}

export interface WorkloadMetaInput {
  open_port?: number | null;
  template?: string | null;
}

export async function save_workload(
  name: string,
  content: string,
  meta: WorkloadMetaInput = {},
) {
  const resp: any = await platformAxios.post("/compose", {
    name,
    content,
    open_port: meta.open_port ?? undefined,
    template: meta.template ?? undefined,
  });
  return resp;
}

export async function workload_action(
  name: string,
  action: "up" | "down" | "restart",
) {
  const resp: any = await platformAxios.post(`/compose/${name}/${action}`);
  return resp;
}

export async function workload_logs(name: string, tail = 120): Promise<string> {
  const resp: any = await platformAxios.get(`/compose/${name}/logs`, {
    params: { tail },
  });
  return resp?.lines ?? "";
}

export async function delete_workload(name: string) {
  const resp: any = await platformAxios.delete(`/compose/${name}`);
  return resp;
}

export async function list_backups(): Promise<BackupTarget[]> {
  const resp: any = await platformAxios.get("/backups");
  return resp?.targets ?? (Array.isArray(resp?.data) ? resp.data : []);
}

export async function create_backup(id: string): Promise<BackupFile> {
  const resp: any = await platformAxios.post(`/backups/${id}`);
  return resp;
}

export async function restore_backup(id: string, file: string) {
  const resp: any = await platformAxios.post(`/backups/${id}/restore`, {
    file,
  });
  return resp;
}

export function backup_download_url(id: string, file: string): string {
  return `/api/v1/platform/backups/${encodeURIComponent(id)}/${encodeURIComponent(file)}`;
}

export async function download_backup(id: string, file: string): Promise<Blob> {
  return (await platformAxios.get(
    `/backups/${encodeURIComponent(id)}/${encodeURIComponent(file)}`,
    { responseType: "blob" },
  )) as unknown as Blob;
}
