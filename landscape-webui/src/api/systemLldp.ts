import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/lldp",
    timeout: 15000,
  }),
);

export interface LldpNeighbor {
  iface: string;
  chassis_id: string;
  chassis_kind: string;
  port_id: string;
  port_kind: string;
  port_desc: string | null;
  system_name: string | null;
  system_desc: string | null;
  mgmt_addr: string | null;
  ttl_secs: number;
  first_seen: number;
  last_seen: number;
  expires_at: number;
}

export interface LldpIfaceState {
  name: string;
  listening: boolean;
  frames: number;
  last_frame_at: number | null;
  last_error: string | null;
}

export interface LldpSnapshot {
  supported: boolean;
  listening: number;
  ifaces: LldpIfaceState[];
  neighbors: LldpNeighbor[];
  frames_total: number;
  malformed_total: number;
  last_error: string | null;
  collected_at: number;
}

export async function get_lldp_neighbors(): Promise<LldpSnapshot> {
  // 后台轮询失败不弹提示，避免每 30 秒叠一条 toast。
  const body: any = await api.get("", { silent: true } as never);
  return body?.data ?? body;
}
