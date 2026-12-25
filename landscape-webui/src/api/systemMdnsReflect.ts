import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/mdns-reflect",
    timeout: 15000,
  }),
);

/** 源设备准入：open = 不看来源；allowlist = 只反射列表内 MAC。 */
export type MdnsSourceAclMode = "open" | "allowlist";

export interface MdnsSourceAcl {
  mode: MdnsSourceAclMode;
  /** 归一化后的小写 MAC（`aa:bb:cc:dd:ee:ff`）。 */
  entries: string[];
}

/** 反射配置：默认全空 = 关闭。 */
export interface MdnsReflectConfig {
  enabled: boolean;
  /** 参与反射的接口，多选；≥2 才能开启。 */
  ifaces: string[];
  /** 服务类型白名单，形如 `_airplay._tcp`。 */
  whitelist: string[];
  /** 去重窗口（秒，0–60，0 = 不去重）。 */
  cache_ttl_secs: number;
  /** 源设备准入。 */
  source_acl: MdnsSourceAcl;
}

export interface MdnsReflectStats {
  seen: number;
  /** `seen` 里来自 IPv6 的条数。 */
  seen_ipv6: number;
  reflected: number;
  /** `reflected` 里经 IPv6 发出去的条数。 */
  reflected_ipv6: number;
  dropped_no_service: number;
  dropped_not_allowed: number;
  /** 来源不在允许列表（仅「只允许列表内设备」时会增长）。 */
  dropped_source: number;
  dropped_cache: number;
  dropped_parse: number;
  dropped_send: number;
  last_reflected_at: number | null;
}

/** 一条最近事件；kind 是固定字符串，前端按 kind 决定文案与语气。 */
export interface MdnsReflectEvent {
  kind:
    | "reflected"
    | "not_allowed"
    | "denied_source"
    | "parse_error"
    | "send_error"
    | "iface_error";
  at: number;
  iface: string;
  /** 入包地址族：`v4` / `v6`；接口类错误没有报文，记 `-`。 */
  family: "v4" | "v6" | "-";
  detail: string;
  targets: string[];
}

export interface MdnsIfaceState {
  name: string;
  capturing: boolean;
  packets: number;
  ipv4: string | null;
  /** 该接口的 IPv6 地址（优先链路本地）；没有则作不了 IPv6 出口。 */
  ipv6: string | null;
  last_error: string | null;
}

/** 内核当前可选的接口，后端已合并「已配置但已消失」的接口。 */
export interface MdnsIfaceCandidate {
  name: string;
  /** `up` / `down` / `unknown`。 */
  state: string;
  ipv4: string | null;
  ipv6: string | null;
  selected: boolean;
  capturing: boolean;
}

export interface MdnsReflectView {
  config: MdnsReflectConfig;
  running: boolean;
  /** 恒为 false：本模块从不 bind 5353。 */
  binds_5353: boolean;
  /** 恒为 true：IPv4（`224.0.0.251`）与 IPv6（`ff02::fb`）两族都反射。 */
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
