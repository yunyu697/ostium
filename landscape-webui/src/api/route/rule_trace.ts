import { customInstance } from "@landscape-router/types/mutator";

export type RuleTraceDirection = "lan_to_wan" | "wan_to_lan";
export type RuleTraceStageName =
  "flow" | "egress" | "firewall" | "nat" | "dns" | "proxy";
export type RuleTraceStatus =
  "matched" | "passed" | "skipped" | "blocked" | "missing" | "unknown";
export type RuleTraceVerdict =
  "allow" | "block" | "proxy" | "local" | "unknown";

export interface RuleTraceRequest {
  src_ipv4?: string;
  src_ipv6?: string;
  src_mac?: string;
  dst_ipv4?: string;
  dst_ipv6?: string;
  dst_domain?: string;
  dst_port?: number;
  protocol?: string;
  direction: RuleTraceDirection;
  wan_link_id?: string;
}

export interface RuleTraceDetail {
  label: string;
  value: string;
}

export interface RuleTraceStageResult {
  stage: RuleTraceStageName;
  status: RuleTraceStatus;
  summary: string;
  rule_id?: string | null;
  rule_name?: string | null;
  details: RuleTraceDetail[];
}

export interface RuleTraceFinal {
  verdict: RuleTraceVerdict;
  summary: string;
  egress?: string | null;
  blocked_by?: string | null;
  unknown_reasons: string[];
}

export interface RuleTraceResponse {
  direction: RuleTraceDirection;
  stages: RuleTraceStageResult[];
  final_verdict: RuleTraceFinal;
  hints: string[];
}

/**
 * D1 只读规则链解释。返回六段（出向）或入向防火墙 + 静态 NAT 的命中链；
 * 不做配置写入，也不下发数据面规则。
 */
export async function trace_rule_chain(
  req: RuleTraceRequest,
): Promise<RuleTraceResponse> {
  return await customInstance<RuleTraceResponse>({
    url: "/api/v1/services/routing/trace/rule_chain",
    method: "POST",
    headers: { "Content-Type": "application/json" },
    data: req,
  });
}
