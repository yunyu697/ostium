import { expand_ipv6, is_ipv4, is_mac } from "@/lib/common";
import type {
  RuleTraceDirection,
  RuleTraceRequest,
  RuleTraceStageResult,
} from "@/api/route/rule_trace";

export type RuleChainErrorKey =
  | "src_required"
  | "dst_required"
  | "bad_mac"
  | "bad_src_ipv4"
  | "bad_src_ipv6"
  | "bad_dst_ipv4"
  | "bad_dst_ipv6"
  | "bad_port";

export interface RuleChainForm {
  direction: RuleTraceDirection;
  src_mac: string;
  src_ipv4: string;
  src_ipv6: string;
  dst_domain: string;
  dst_ipv4: string;
  dst_ipv6: string;
  dst_port: string;
  protocol: string;
  wan_link_id: string;
}

export type RuleChainBuildResult =
  | { ok: true; request: RuleTraceRequest }
  | { ok: false; error: RuleChainErrorKey };

function normalize_mac(value: string): string {
  return value.trim().toLowerCase().replace(/-/g, ":");
}

/** 前后端同一套输入约束：至少一个源、一个目的；空查询不猜。 */
export function build_rule_trace_request(
  form: RuleChainForm,
): RuleChainBuildResult {
  const src_mac = normalize_mac(form.src_mac);
  const src_ipv4 = form.src_ipv4.trim();
  const src_ipv6 = form.src_ipv6.trim();
  const dst_domain = form.dst_domain.trim();
  const dst_ipv4 = form.dst_ipv4.trim();
  const dst_ipv6 = form.dst_ipv6.trim();
  const dst_port = form.dst_port.trim();
  const protocol = form.protocol.trim().toLowerCase();

  if (!src_mac && !src_ipv4 && !src_ipv6) {
    return { ok: false, error: "src_required" };
  }
  if (!dst_domain && !dst_ipv4 && !dst_ipv6) {
    return { ok: false, error: "dst_required" };
  }
  if (src_mac && !is_mac(src_mac)) {
    return { ok: false, error: "bad_mac" };
  }
  if (src_ipv4 && !is_ipv4(src_ipv4)) {
    return { ok: false, error: "bad_src_ipv4" };
  }
  if (src_ipv6 && !expand_ipv6(src_ipv6)) {
    return { ok: false, error: "bad_src_ipv6" };
  }
  if (dst_ipv4 && !is_ipv4(dst_ipv4)) {
    return { ok: false, error: "bad_dst_ipv4" };
  }
  if (dst_ipv6 && !expand_ipv6(dst_ipv6)) {
    return { ok: false, error: "bad_dst_ipv6" };
  }
  if (dst_port && !/^\d{1,5}$/.test(dst_port)) {
    return { ok: false, error: "bad_port" };
  }
  const port = dst_port ? Number(dst_port) : undefined;
  if (port !== undefined && (port < 0 || port > 65535)) {
    return { ok: false, error: "bad_port" };
  }

  const request: RuleTraceRequest = { direction: form.direction };
  if (src_mac) request.src_mac = src_mac;
  if (src_ipv4) request.src_ipv4 = src_ipv4;
  if (src_ipv6) request.src_ipv6 = src_ipv6;
  if (dst_domain) request.dst_domain = dst_domain;
  if (dst_ipv4) request.dst_ipv4 = dst_ipv4;
  if (dst_ipv6) request.dst_ipv6 = dst_ipv6;
  if (port !== undefined) request.dst_port = port;
  if (protocol) request.protocol = protocol;
  if (form.direction === "wan_to_lan" && form.wan_link_id.trim()) {
    request.wan_link_id = form.wan_link_id.trim();
  }
  return { ok: true, request };
}

export type ExpectedFlowResult = "match" | "mismatch" | "unknown";

/**
 * Flow 详情页跳过来时用于核对“这条路径是否真的命中当前 Flow”。
 * Flow 0 是隐式默认 Flow，后端在未命中入口规则时给 Missing + 默认 Flow 文案。
 */
export function expected_flow_result(
  stages: RuleTraceStageResult[],
  expected: { id: number; name: string },
): ExpectedFlowResult | null {
  const flow = stages.find((item) => item.stage === "flow");
  if (!flow) return null;
  if (expected.id === 0) {
    return flow.status === "missing" && flow.summary.includes("默认")
      ? "match"
      : "mismatch";
  }
  if (!flow.rule_name) return "unknown";
  return flow.rule_name === expected.name ? "match" : "mismatch";
}
