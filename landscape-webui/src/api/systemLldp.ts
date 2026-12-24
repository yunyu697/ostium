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

/** 差异台账走同一条前缀，但需要子路径：单独建一个带尾斜杠的实例。 */
const claimApi = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/lldp/",
    timeout: 15000,
  }),
);

/** 一条「已确认的外接线」。 */
export interface LldpPeerClaim {
  id: string;
  iface: string;
  chassis_id: string;
  chassis_kind: string;
  port_id: string;
  port_kind: string;
  system_name: string | null;
  note: string | null;
  created_at: number;
}

/** 差异条目：邻居侧，带可选的台账 id（有 id 就是已确认）。 */
export interface LldpDiffLink {
  iface: string;
  chassis_id: string;
  chassis_kind: string;
  port_id: string;
  port_kind: string;
  system_name: string | null;
  mgmt_addr: string | null;
  last_seen: number;
  claim_id: string | null;
  note: string | null;
}

export type LldpVanishedReason = "iface_absent" | "not_heard";

export interface LldpVanishedLink {
  claim: LldpPeerClaim;
  reason: LldpVanishedReason;
}

export interface LldpPeerDiffCounts {
  neighbors: number;
  new_links: number;
  confirmed: number;
  vanished: number;
}

/** 自动发现（LLDP）与手工接线（确认台账）的差集。 */
export interface LldpPeerDiff {
  generated_at: number;
  supported: boolean;
  listening: number;
  new_links: LldpDiffLink[];
  confirmed_links: LldpDiffLink[];
  vanished_links: LldpVanishedLink[];
  counts: LldpPeerDiffCounts;
}

export interface LldpClaimPayload {
  iface: string;
  chassis_id: string;
  chassis_kind: string;
  port_id: string;
  port_kind: string;
  system_name: string | null;
  note: string | null;
}

export async function get_lldp_peer_diff(): Promise<LldpPeerDiff> {
  const body: any = await claimApi.get("diff", { silent: true } as never);
  return body?.data ?? body;
}

export async function create_lldp_peer_claim(
  payload: LldpClaimPayload,
): Promise<LldpPeerClaim> {
  const body: any = await claimApi.post("claims", payload);
  return body?.data ?? body;
}

export async function delete_lldp_peer_claim(
  id: string,
): Promise<LldpPeerClaim> {
  const body: any = await claimApi.delete(`claims/${encodeURIComponent(id)}`);
  return body?.data ?? body;
}
