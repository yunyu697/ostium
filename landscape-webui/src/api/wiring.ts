import axios from "axios";
import { applyInterceptors } from "@/api";

const wiringAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1", timeout: 30000 }),
);

/** 一条应用接线（app_wiring）。Phase 4 只读，不提供写入口。 */
export interface AppWiring {
  wiring_id: string;
  app_id: string;
  wiring_kind: string;
  iface_name: string | null;
  link_id: string | null;
  subnet: string | null;
  mixed_port: number | null;
  controller_port: number | null;
  dns_port: number | null;
  dns_upstream: string | null;
  mtu: number | null;
  state: string;
  last_error: string | null;
  last_health_at: number | null;
  last_ifindex: number | null;
  health_json: {
    process_alive?: boolean | null;
    mixed_port_ok?: boolean | null;
    controller_ok?: boolean | null;
    tun_present?: boolean | null;
    dns_port_ok?: boolean | null;
    proxy_ready?: boolean | null;
    api_ready?: boolean | null;
    checked_at?: number | null;
    ifindex?: number | null;
  } | null;
}

/** scope 的只读快照，system_flow 嵌在里面一起返回。 */
export interface EgressScope {
  scope_id: string;
  scope_kind: string;
  scope_ref: string | null;
  preferred_primary_egress: string | null;
  standby_egress: string | null;
  active_egress: string | null;
  failover_policy: string;
  ipv6_policy: string;
  state: string;
  maintenance: boolean;
  last_switch_at: number | null;
  switch_count_1h: number;
  health_epoch: number;
  last_reason: string | null;
  version: number;
  /** 只有 `default_lan` 为 true：它由启动回填创建，成员与删除一律拒写。 */
  readonly: boolean;
  /** 归属该 scope 的客户端源地址（`membership=source_cidr`）。 */
  ipv4_cidrs: string[];
  /** 同一张 scope 表里的 v6 成员；与 `ipv4_cidrs` 分列下发，展示时按家族分开。 */
  ipv6_cidrs: string[];
  system_flow: {
    system_flow_id: string;
    flow_id: number | null;
    flow_config_id: string | null;
    target_egress: string | null;
    fallback_action: string;
    compiled_revision: number;
    state: string;
    last_error: string | null;
  } | null;
}

export interface FailoverEvent {
  event_id: string;
  scope_id: string;
  event_type: string;
  actor: string;
  reason: string | null;
  from_egress: string | null;
  to_egress: string | null;
  result: string;
  occurred_at: number;
  completed_at: number | null;
  duration_ms: number | null;
  detail_json: Record<string, unknown> | null;
}

export interface EgressLatencyItem {
  wiring_id: string;
  samples: number;
  failures: number;
  p50_ms: number | null;
  p95_ms: number | null;
  max_ms: number | null;
  last_ms: number | null;
  available: boolean;
  checked_at: number | null;
}

export interface EgressLatencySnapshot {
  window_secs: number;
  sample_interval_secs: number;
  items: EgressLatencyItem[];
}

export async function get_egress_latency(): Promise<EgressLatencySnapshot> {
  const data: EgressLatencySnapshot = await wiringAxios.get("/egress-latency");
  return {
    window_secs: data.window_secs ?? 3600,
    sample_interval_secs: data.sample_interval_secs ?? 15,
    items: data.items ?? [],
  };
}

type ListResponse<T> = { items: T[]; readonly?: boolean };

/** `GET /scopes` 的集合信封：顶层不再全量只读，成员口径随 envelope 下发。 */
export interface ScopeSnapshot {
  items: EgressScope[];
  readonly: boolean;
  membership: string;
}

export async function get_app_wirings(): Promise<AppWiring[]> {
  const data: ListResponse<AppWiring> = await wiringAxios.get("/app-wirings");
  return data.items;
}

export async function get_scope_snapshot(): Promise<ScopeSnapshot> {
  const data: ScopeSnapshot = await wiringAxios.get("/scopes");
  return {
    items: data.items ?? [],
    readonly: Boolean(data.readonly),
    membership: data.membership ?? "source_cidr",
  };
}

/** 一页切换事件。后端按 `occurred_at` + `event_id` 倒序稳定排序。 */
export interface FailoverEventPage {
  items: FailoverEvent[];
  total: number;
  limit: number;
  offset: number;
}

/**
 * 切换事件分页拉取。服务端默认 50 条/页、硬上限 200 条，并按 scope 只保留
 * 最新 2000 条；这里传 `limit/offset` 而不是整份下载。
 */
export async function get_failover_events(
  scopeId?: string,
  page: { limit?: number; offset?: number } = {},
): Promise<FailoverEventPage> {
  const params: Record<string, string | number> = {};
  if (scopeId) params.scope_id = scopeId;
  if (page.limit !== undefined) params.limit = page.limit;
  if (page.offset !== undefined) params.offset = page.offset;
  const data: FailoverEventPage = await wiringAxios.get("/failover-events", {
    params,
  });
  return {
    items: data.items ?? [],
    total: data.total ?? data.items?.length ?? 0,
    limit: data.limit ?? page.limit ?? 50,
    offset: data.offset ?? page.offset ?? 0,
  };
}
