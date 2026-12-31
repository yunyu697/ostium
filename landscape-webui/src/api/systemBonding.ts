import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/bonding",
    timeout: 20000,
  }),
);

/** 只提供两个模式：802.3ad（需交换机配 LACP）与 active-backup（主备）。 */
export type BondMode = "802.3ad" | "active-backup";

export interface BondSlaveView {
  name: string;
  /** `up` / `down`；读不到是 null。 */
  operstate: string | null;
  carrier: boolean | null;
  /** Mbps；读不到是 null。 */
  speed_mbps: number | null;
  /** `full` / `half`；读不到是 null。 */
  duplex: string | null;
}

export interface BondView {
  /** sysfs 里这个聚合口是否存在；配置有、现场没有时是 false。 */
  present: boolean;
  name: string;
  mode: string;
  miimon_ms: number;
  slaves: BondSlaveView[];
  active_slave: string | null;
  operstate: string;
  created_at: number;
}

export interface BondCandidate {
  name: string;
  operstate: string | null;
  speed_mbps: number | null;
  carrier: boolean | null;
}

/** 不可选的口；reason 是固定原因码，界面按它给文案。 */
export interface BondBlocked {
  name: string;
  reason: "has_address" | "in_bridge" | "has_upper" | "not_ethernet" | string;
}

export interface BondingSnapshot {
  bond: BondView | null;
  candidates: BondCandidate[];
  blocked: BondBlocked[];
  supported: boolean;
  unsupported_reason: string | null;
  min_slaves: number;
  max_slaves: number;
  /** 内核接受的模式名，顺序即界面顺序。 */
  modes: string[];
  default_miimon_ms: number;
}

export interface BondCreateInput {
  name: string;
  mode: BondMode;
  slaves: string[];
  miimon_ms: number;
}

export async function get_bonding(): Promise<BondingSnapshot> {
  const body: any = await api.get("", { silent: true } as never);
  return body?.data ?? body;
}

export async function create_bonding(
  payload: BondCreateInput,
): Promise<BondView> {
  const body: any = await api.post("", payload);
  return body?.data ?? body;
}

export async function delete_bonding(): Promise<string[]> {
  const body: any = await api.delete("");
  return body?.data ?? body;
}
