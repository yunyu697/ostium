import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/mdns-reflect",
    timeout: 15000,
  }),
);

/** 反射配置：默认全空 = 关闭。 */
export interface MdnsReflectConfig {
  enabled: boolean;
  /** 参与反射的接口，多选；≥2 才能开启。 */
  ifaces: string[];
  /** 服务类型白名单，形如 `_airplay._tcp`。 */
  whitelist: string[];
  /** 去重窗口（秒，0–60，0 = 不去重）。 */
  cache_ttl_secs: number;
}

export interface MdnsReflectStats {
  seen: number;
  reflected: number;
  dropped_no_service: number;
  dropped_not_allowed: number;
  dropped_cache: number;
  dropped_parse: number;
  dropped_send: number;
  last_reflected_at: number | null;
}

/** 一条最近事件；kind 是固定字符串，前端按 kind 决定文案与语气。 */
export interface MdnsReflectEvent {
  kind:
    "reflected" | "not_allowed" | "parse_error" | "send_error" | "iface_error";
  at: number;
  iface: string;
  detail: string;
  targets: string[];
}

export interface MdnsIfaceState {
  name: string;
  capturing: boolean;
  packets: number;
  ipv4: string | null;
  last_error: string | null;
}

/** 内核当前可选的接口，后端已合并「已配置但已消失」的接口。 */
export interface MdnsIfaceCandidate {
  name: string;
  /** `up` / `down` / `unknown`。 */
  state: string;
  ipv4: string | null;
  selected: boolean;
  capturing: boolean;
}

export interface MdnsReflectView {
  config: MdnsReflectConfig;
  running: boolean;
  /** 恒为 false：本模块从不 bind 5353。 */
  binds_5353: boolean;
  /** 本轮只做 IPv4，`ff02::fb` 未覆盖。 */
  ipv6_reflect: boolean;
  ifaces: MdnsIfaceState[];
  stats: MdnsReflectStats;
  /** 新的在前，最多 20 条。 */
  events: MdnsReflectEvent[];
  candidates: MdnsIfaceCandidate[];
  notes: string[];
  collected_at: number;
}

export async function get_mdns_reflect(): Promise<MdnsReflectView> {
  // 后台轮询失败不弹提示，避免每 10 秒叠一条 toast。
  const body: any = await api.get("", { silent: true } as never);
  return body?.data ?? body;
}

export async function save_mdns_reflect(
  payload: MdnsReflectConfig,
): Promise<MdnsReflectView> {
  const body: any = await api.put("", payload);
  return body?.data ?? body;
}

/** 只清事件列表，累计计数不动。 */
export async function clear_mdns_reflect_events(): Promise<MdnsReflectView> {
  const body: any = await api.post("/events/clear");
  return body?.data ?? body;
}
