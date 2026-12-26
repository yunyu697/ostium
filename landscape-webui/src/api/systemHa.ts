import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/ha",
    timeout: 30000,
  }),
);

/** 角色只报系统读到的那一态：master 持 VIP，backup 在跑但没持，fault 自判失败。 */
export type HaRole = "master" | "backup" | "fault" | "unknown";

/** 对端只在收到别人通告时才叫 observed；单机永远是 unobserved。 */
export type HaPeer = "observed" | "unobserved" | "unknown";

/** 健康脚本结论，来自 journal 里脚本自己的行；服务活着不等于脚本判过。 */
export type HaScriptState = "ok" | "fail" | "unknown" | "disabled";

export interface HaEventView {
  seq: number;
  at: number;
  kind: string;
  detail: string;
}

export interface HaView {
  interface: string;
  vip: string;
  vrid: number;
  priority: number;
  advert_int_secs: number;
  /** 服务端只回掩码，真实口令不出主机。 */
  auth_pass_masked: string;
  created_at: number;
  service_state: string;
  role: HaRole;
  vip_held: boolean;
  peer: HaPeer;
  script_state: HaScriptState;
  health_enabled: boolean;
  health_interval_secs: number;
  health_fall: number;
  health_rise: number;
  unicast_peers: string[];
  last_error: string | null;
}

export interface HaSnapshot {
  ha: HaView | null;
  supported: boolean;
  unsupported_reason: string | null;
  iface_candidates: string[];
  keepalived_version: string | null;
  min_vrid: number;
  max_vrid: number;
  min_priority: number;
  max_priority: number;
  min_advert_secs: number;
  max_advert_secs: number;
  max_auth_len: number;
  default_advert_secs: number;
  min_health_interval_secs: number;
  max_health_interval_secs: number;
  default_health_interval_secs: number;
  min_health_fall: number;
  max_health_fall: number;
  default_health_fall: number;
  min_health_rise: number;
  max_health_rise: number;
  default_health_rise: number;
  max_unicast_peers: number;
  health_script_path: string;
  unit_name: string;
  fragment_path: string;
  events: HaEventView[];
}

export interface HaCreateInput {
  interface: string;
  /** `a.b.c.d/len`。 */
  vip: string;
  vrid: number;
  priority: number;
  auth_pass: string;
  advert_int_secs: number;
  health_enabled: boolean;
  health_interval_secs: number;
  health_fall: number;
  health_rise: number;
  /** 空数组 = 走组播。 */
  unicast_peers: string[];
}

export async function get_ha(): Promise<HaSnapshot> {
  const body: any = await api.get("", { silent: true } as never);
  return body?.data ?? body;
}

export async function create_ha(payload: HaCreateInput): Promise<HaView> {
  const body: any = await api.post("", payload);
  return body?.data ?? body;
}

export async function delete_ha(): Promise<string[]> {
  const body: any = await api.delete("");
  return body?.data ?? body;
}
