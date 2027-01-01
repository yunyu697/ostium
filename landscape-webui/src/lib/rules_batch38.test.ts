import { describe, expect, it } from "vitest";
import zhTopology from "@/i18n/zh/topology";
import enTopology from "@/i18n/en/topology";
import physicalLinkSection from "@/components/topology/PhysicalLinkSection.vue?raw";

describe("rules batch 38", () => {
  it("carrier history copy states polling observations and merge behavior", () => {
    expect(zhTopology.link_diag.history_note).toContain("轮询观察事件");
    expect(zhTopology.link_diag.history_note).toContain("短于采样间隔");
    expect(zhTopology.link_diag.history_note).toContain("合并为一条");
    expect(zhTopology.link_diag.history_empty).toContain("每 15 秒采样");
    expect(enTopology.link_diag.history_note).toContain("Polling observations");
    expect(enTopology.link_diag.history_note).toContain("merge into one event");
    expect(enTopology.link_diag.history_empty).toContain("every 15 s");
    expect(
      physicalLinkSection.match(/t\("topology\.link_diag\.history_note"\)/g)
        ?.length,
    ).toBeGreaterThanOrEqual(2);
    expect(
      physicalLinkSection.match(/t\("topology\.link_diag\.history_empty"\)/g)
        ?.length,
    ).toBeGreaterThanOrEqual(2);
  });
});
