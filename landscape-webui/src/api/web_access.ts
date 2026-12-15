import axios from "axios";
import { applyInterceptors } from "@/api";

const http = applyInterceptors(
  axios.create({ baseURL: "/api/v1", timeout: 30000 }),
);

export interface WebAccessConfig {
  port: number;
  https_port: number;
  live_port: number;
  live_https_port: number;
  hash: string;
}

export interface WebAccessUpdateResult {
  restart_required: boolean;
}

export async function getWebAccessConfig(): Promise<WebAccessConfig> {
  const { data } = await http.get("/system/config/edit/web");
  return data;
}

export async function updateWebAccessConfig(payload: {
  port: number;
  https_port: number;
  expected_hash: string;
}): Promise<WebAccessUpdateResult> {
  const { data } = await http.post("/system/config/edit/web", payload);
  return data;
}
