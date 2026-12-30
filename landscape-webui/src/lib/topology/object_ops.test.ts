import { describe, expect, it } from "vitest";
import type { LldpPeerDiff } from "@/api/systemLldp";
import {
  MAX_ISP_CHARS,
  MAX_RATED_MBPS,
  link_identity_dirty,
  link_identity_draft,
  link_identity_view,
  parse_rated_mbps,
  peer_link_claim_state,
} from "./object_ops";

function diff_of(partial: Partial<LldpPeerDiff>): LldpPeerDiff {
  return {
    generated_at: 0,
    supported: true,
    listening: 1,
    new_links: [],
    confirmed_links: [],
    vanished_links: [],
    counts: { neighbors: 0, new_links: 0, confirmed: 0, vanished: 0 },
    ...partial,
  };
}

describe("peer_link_claim_state", () => {
  const peer = { chassis_id: "aa:bb" };
  const link = { iface: "ens18", port_id: "Gi0/1" };
  const base = {
    iface: "ens18",
    chassis_id: "aa:bb",
    chassis_kind: "mac",
    port_id: "Gi0/1",
    port_kind: "mac",
    system_name: "sw1",
    mgmt_addr: null,
    last_seen: 0,
    claim_id: null,
    note: null,
  };

  it("差异清单没读到时是 unknown，不能当成未记录", () => {
    expect(peer_link_claim_state(null, peer, link).state).toBe("unknown");
  });

  it("confirmed_links 命中的才显示已确认并带 claim_id", () => {
    const diff = diff_of({
      confirmed_links: [{ ...base, claim_id: "claim-1" }],
    });
    expect(peer_link_claim_state(diff, peer, link)).toMatchObject({
      state: "confirmed",
      claim_id: "claim-1",
    });
  });

  it("new_links 命中的是未记录", () => {
    const diff = diff_of({ new_links: [base] });
    expect(peer_link_claim_state(diff, peer, link)).toMatchObject({
      state: "new",
    });
  });

  it("清单里没有该条也不算已确认", () => {
    expect(peer_link_claim_state(diff_of({}), peer, link).state).toBe("new");
  });

  it("同一个本地口下另一台对端不串状态", () => {
    const diff = diff_of({
      confirmed_links: [
        { ...base, chassis_id: "cc:dd", claim_id: "claim-2" },
      ],
    });
    expect(peer_link_claim_state(diff, peer, link).state).toBe("new");
  });
});

describe("link_identity", () => {
  it("空额定带宽展示为空串，提交时归 0", () => {
    expect(link_identity_draft({ isp: "", rated_mbps: 0 })).toEqual({
      isp: "",
      rated_mbps: "",
    });
    expect(link_identity_view({ isp: "", rated_mbps: "" })).toEqual({
      isp: "",
      rated_mbps: 0,
    });
  });

  it("运营商去首尾空白并限制 16 字符、拒绝控制字符", () => {
    expect(link_identity_view({ isp: " 电信 ", rated_mbps: "" })).toEqual({
      isp: "电信",
      rated_mbps: 0,
    });
    expect(
      link_identity_view({ isp: "x".repeat(MAX_ISP_CHARS), rated_mbps: "" }),
    ).not.toBe("invalid_isp");
    expect(
      link_identity_view({
        isp: "x".repeat(MAX_ISP_CHARS + 1),
        rated_mbps: "",
      }),
    ).toBe("invalid_isp");
    expect(
      link_identity_view({ isp: "电信\n移动", rated_mbps: "" }),
    ).toBe("invalid_isp");
  });

  it("额定带宽只收 1–100000 的整数", () => {
    expect(parse_rated_mbps("1000")).toBe(1000);
    expect(parse_rated_mbps("")).toBeNull();
    expect(parse_rated_mbps("0")).toBeNull();
    expect(parse_rated_mbps("abc")).toBe("invalid");
    expect(parse_rated_mbps("1.5")).toBe("invalid");
    expect(parse_rated_mbps(String(MAX_RATED_MBPS))).toBe(MAX_RATED_MBPS);
    expect(parse_rated_mbps(String(MAX_RATED_MBPS + 1))).toBe("invalid");
  });

  it("只有相对后端值有变化才算 dirty", () => {
    const link = { isp: "电信", rated_mbps: 1000 };
    expect(
      link_identity_dirty(link, { isp: " 电信 ", rated_mbps: "1000" }),
    ).toBe(false);
    expect(
      link_identity_dirty(link, { isp: "联通", rated_mbps: "1000" }),
    ).toBe(true);
    expect(
      link_identity_dirty(link, { isp: "电信", rated_mbps: "2000" }),
    ).toBe(true);
    expect(
      link_identity_dirty(link, { isp: "电信", rated_mbps: "bad" }),
    ).toBe(true);
  });
});
