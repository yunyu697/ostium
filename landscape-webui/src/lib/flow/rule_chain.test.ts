import { describe, expect, it } from "vitest";
import {
  build_rule_trace_request,
  expected_flow_result,
  type RuleChainForm,
} from "@/lib/flow/rule_chain";
import type { RuleTraceStageResult } from "@/api/route/rule_trace";
import zhRuleChain from "@/i18n/zh/rule_chain";
import ruleChainSource from "@/views/RuleChain.vue?raw";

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

  it("空白来源目的按空处理", () => {
    expect(
      build_rule_trace_request(form({ src_mac: "  ", dst_ipv4: "1.1.1.1" })),
    ).toEqual({ ok: false, error: "src_required" });
    expect(
      build_rule_trace_request(
        form({ src_ipv4: "192.168.5.35", dst_domain: "   " }),
      ),
    ).toEqual({ ok: false, error: "dst_required" });
  });

  it("拒绝非法目的IPv4与IPv6", () => {
    expect(
      build_rule_trace_request(
        form({ src_ipv4: "192.168.5.35", dst_ipv4: "1.1.1.999" }),
      ),
    ).toEqual({ ok: false, error: "bad_dst_ipv4" });
    expect(
      build_rule_trace_request(
        form({ src_ipv4: "192.168.5.35", dst_ipv6: "2001:db8::zz" }),
      ),
    ).toEqual({ ok: false, error: "bad_dst_ipv6" });
  });

  it("端口边界保留越界与非十进制拒绝", () => {
    for (const port of ["0", "1", "65535"]) {
      const out = build_rule_trace_request(
        form({ src_ipv4: "192.168.5.35", dst_ipv4: "1.1.1.1", dst_port: port }),
      );
      expect(out).toEqual({
        ok: true,
        request: {
          direction: "lan_to_wan",
          src_ipv4: "192.168.5.35",
          dst_ipv4: "1.1.1.1",
          dst_port: Number(port),
        },
      });
    }
    for (const port of ["65536", "-1", "+80", "0x50", "655350", "8 0"]) {
      expect(
        build_rule_trace_request(
          form({
            src_ipv4: "192.168.5.35",
            dst_ipv4: "1.1.1.1",
            dst_port: port,
          }),
        ),
      ).toEqual({ ok: false, error: "bad_port" });
    }
  });

  it("出向不带入向WAN链路", () => {
    const out = build_rule_trace_request(
      form({
        direction: "lan_to_wan",
        src_ipv4: "192.168.5.35",
        dst_ipv4: "1.1.1.1",
        wan_link_id: "26f5f2f0-5347-45fd-a8c2-13fbe05b660a",
      }),
    );
    expect(out.ok).toBe(true);
    if (out.ok) {
      expect(out.request).not.toHaveProperty("wan_link_id");
    }
  });
});

describe("规则链结果六态展示", () => {
  const statuses = [
    "matched",
    "passed",
    "skipped",
    "blocked",
    "missing",
    "unknown",
  ] as const;

  it("六种状态原样映射且不出现通过", () => {
    const labels = statuses.map((status) => zhRuleChain[`status_${status}`]);
    expect(labels).toEqual(["命中", "放行", "跳过", "阻断", "无规则", "未知"]);
    expect(labels).not.toContain("通过");
    expect(new Set(labels).size).toBe(6);
  });

  it("未证明项与只读说明直接呈现不折叠", () => {
    expect(ruleChainSource).toContain("t(`rule_chain.status_${status}`)");
    expect(ruleChainSource).toContain(':data-status="stage.status"');
    expect(ruleChainSource).toContain(
      'v-if="result.final_verdict.unknown_reasons.length"',
    );
    expect(ruleChainSource).toContain(
      'v-for="item in result.final_verdict.unknown_reasons"',
    );
    expect(ruleChainSource).toContain('t("rule_chain.read_only_note")');
    expect(ruleChainSource).not.toContain("n-collapse");
    expect(ruleChainSource).toContain(
      "v-if=\"form.direction === 'wan_to_lan'\"",
    );
    expect(ruleChainSource).toContain("t('rule_chain.wan_link')");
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
