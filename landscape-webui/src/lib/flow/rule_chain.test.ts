import { describe, expect, it } from "vitest";
import {
  build_rule_trace_request,
  expected_flow_result,
  type RuleChainForm,
} from "@/lib/flow/rule_chain";
import type { RuleTraceStageResult } from "@/api/route/rule_trace";

function form(overrides: Partial<RuleChainForm> = {}): RuleChainForm {
  return {
    direction: "lan_to_wan",
    src_mac: "",
    src_ipv4: "",
    src_ipv6: "",
    dst_domain: "",
    dst_ipv4: "",
    dst_ipv6: "",
    dst_port: "",
    protocol: "",
    wan_link_id: "",
    ...overrides,
  };
}

describe("build_rule_trace_request", () => {
  it("需要至少一个源和一个目的", () => {
    expect(build_rule_trace_request(form())).toEqual({
      ok: false,
      error: "src_required",
    });
    expect(
      build_rule_trace_request(form({ src_ipv4: "192.168.5.35" })),
    ).toEqual({ ok: false, error: "dst_required" });
  });

  it("归一 MAC 并保留端口与协议", () => {
    const out = build_rule_trace_request(
      form({
        src_mac: "BC-24-11-DE-6F-30",
        dst_domain: " d1-trace.example ",
        dst_port: "18080",
        protocol: "TCP",
      }),
    );
    expect(out).toEqual({
      ok: true,
      request: {
        direction: "lan_to_wan",
        src_mac: "bc:24:11:de:6f:30",
        dst_domain: "d1-trace.example",
        dst_port: 18080,
        protocol: "tcp",
      },
    });
  });

  it("拒绝非法 MAC、IPv4、IPv6 与端口", () => {
    expect(
      build_rule_trace_request(
        form({ src_mac: "not-a-mac", dst_ipv4: "1.1.1.1" }),
      ),
    ).toEqual({ ok: false, error: "bad_mac" });
    expect(
      build_rule_trace_request(
        form({ src_ipv4: "192.168.5.999", dst_ipv4: "1.1.1.1" }),
      ),
    ).toEqual({ ok: false, error: "bad_src_ipv4" });
    expect(
      build_rule_trace_request(
        form({ src_ipv6: "2001:db8::zz", dst_ipv4: "1.1.1.1" }),
      ),
    ).toEqual({ ok: false, error: "bad_src_ipv6" });
    expect(
      build_rule_trace_request(
        form({
          src_ipv4: "192.168.5.35",
          dst_ipv4: "1.1.1.1",
          dst_port: "0x50",
        }),
      ),
    ).toEqual({ ok: false, error: "bad_port" });
  });

  it("入向查询只在 wan_to_lan 带 WAN link", () => {
    const out = build_rule_trace_request(
      form({
        direction: "wan_to_lan",
        src_ipv4: "198.51.100.10",
        dst_ipv4: "10.0.0.220",
        dst_port: "18080",
        wan_link_id: "26f5f2f0-5347-45fd-a8c2-13fbe05b660a",
      }),
    );
    expect(out.ok).toBe(true);
    if (out.ok) {
      expect(out.request.direction).toBe("wan_to_lan");
      expect(out.request.wan_link_id).toBe(
        "26f5f2f0-5347-45fd-a8c2-13fbe05b660a",
      );
    }
  });
});

describe("expected_flow_result", () => {
  const flow = (
    patch: Partial<RuleTraceStageResult>,
  ): RuleTraceStageResult => ({
    stage: "flow",
    status: "matched",
    summary: "",
    details: [],
    ...patch,
  });

  it("命中同名 Flow 为 match，不同名为 mismatch", () => {
    expect(
      expected_flow_result([flow({ rule_name: "d1-ip-proxy" })], {
        id: 2,
        name: "d1-ip-proxy",
      }),
    ).toBe("match");
    expect(
      expected_flow_result([flow({ rule_name: "d1-ip-proxy" })], {
        id: 1,
        name: "d1-mac-direct",
      }),
    ).toBe("mismatch");
    expect(
      expected_flow_result([flow({ rule_name: null })], {
        id: 1,
        name: "d1-mac-direct",
      }),
    ).toBe("unknown");
  });

  it("默认 Flow 以 Missing + 默认文案为 match", () => {
    expect(
      expected_flow_result(
        [
          flow({
            status: "missing",
            summary: "未命中任何 Flow 入口规则，使用默认 Flow 0",
          }),
        ],
        { id: 0, name: "默认 Flow" },
      ),
    ).toBe("match");
    expect(
      expected_flow_result([flow({ rule_name: "d1-mac-direct" })], {
        id: 0,
        name: "默认 Flow",
      }),
    ).toBe("mismatch");
  });

  it("没有 Flow 段时不做判断", () => {
    expect(expected_flow_result([], { id: 1, name: "x" })).toBeNull();
  });
});
