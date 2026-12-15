import axios from "axios";
import { applyInterceptors } from "@/api";
const http = applyInterceptors(
  axios.create({ baseURL: "/api/v1", timeout: 30000 }),
);
export interface ManagementAccessConfig {
  enabled: boolean;
  ipv4_cidrs: string[];
  ipv6_cidrs: string[];
}
export interface ManagementAccessView {
  config: ManagementAccessConfig;
  current_source: string;
  panel_https_port: number;
}
export async function get_management_access(): Promise<ManagementAccessView> {
  const { data } = await http.get("/system/config/management_access");
  return data;
}
export async function update_management_access(
  config: ManagementAccessConfig,
): Promise<ManagementAccessConfig> {
  const { data } = await http.put("/system/config/management_access", config);
  return data;
}
