import { describe, expect, it } from "vitest";
import { dash_missing, ratio_text } from "./status";
import appDetail from "@/views/apps/AppDetail.vue?raw";

describe("app status main values", () => {
  it("missing status reads render dash not zero", () => {
    expect(dash_missing(null)).toBe("—");
    expect(dash_missing(undefined)).toBe("—");
    expect(dash_missing("")).toBe("—");
    expect(dash_missing("   ")).toBe("—");
    expect(dash_missing(0)).toBe("0");
    expect(dash_missing("v1.2.3")).toBe("v1.2.3");

    expect(ratio_text(null, 3)).toBe("—");
    expect(ratio_text(2, undefined)).toBe("—");
    expect(ratio_text(Number.NaN, 4)).toBe("—");
    expect(ratio_text(0, 0)).toBe("0 / 0");
    expect(ratio_text(3, 5)).toBe("3 / 5");
  });

  it("status cards show dash for missing main values", () => {
    expect(appDetail).toContain("dash_missing(ts.value?.device.ips?.[0])");
    expect(appDetail).toContain("dash_missing(zt.value?.node_id)");
    expect(appDetail).toContain(
      "ratio_text(ts.value?.online_peers, ts.value?.peer_count)",
    );
    expect(appDetail).toContain(
      "ratio_text(zt.value?.authorized_count, zt.value?.network_count)",
    );
    expect(appDetail).toContain("const ztListen = computed(");
    expect(appDetail).toMatch(/\? ztListen\s+: listenAddr/);
    expect(appDetail).not.toContain("ts.value?.online_peers ?? 0");
    expect(appDetail).not.toContain("zt.value?.authorized_count ?? 0");
  });
});
