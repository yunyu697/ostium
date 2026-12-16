import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/capture", timeout: 30000 }),
);

export interface CaptureIface {
  name: string;
  mac: string;
  state: string;
}

export interface CaptureItem {
  id: string;
  iface: string;
  filter: string;
  note: string;
  seconds: number;
  created_at: number;
  ended_at: number | null;
  status: string;
  last_error: string;
  size: number;
  running: boolean;
  duration: number;
  file: string;
}

export interface CaptureSnapshot {
  supported: boolean;
  dir: string;
  ifaces: CaptureIface[];
  captures: CaptureItem[];
}

export interface CaptureStartInput {
  iface: string;
  filter: string;
  note: string;
  seconds: number;
}

export async function get_capture(): Promise<CaptureSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function start_capture(
  payload: CaptureStartInput,
): Promise<CaptureItem> {
  const body: any = await api.post("/start", payload);
  return body?.data ?? body;
}

export async function stop_capture(id: string): Promise<CaptureItem> {
  const body: any = await api.post(`/${id}/stop`);
  return body?.data ?? body;
}

export async function delete_capture(id: string): Promise<boolean> {
  const body: any = await api.delete(`/${id}`);
  return body?.data ?? body;
}

export async function download_capture(id: string): Promise<Blob> {
  const body: any = await api.get(`/${id}/download`, {
    responseType: "blob",
    timeout: 120000,
  });
  return body instanceof Blob ? body : body?.data;
}
