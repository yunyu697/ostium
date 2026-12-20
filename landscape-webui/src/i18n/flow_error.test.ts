import { describe, expect, it } from "vitest";
import en from "@/i18n/en/flow/error";
import zh from "@/i18n/zh/flow/error";

describe("flow rule error messages", () => {
  it("translates unknown_link_target in both locales", () => {
    expect(zh["flow_rule.unknown_link_target"]).toContain("未配置为 WAN 链路");
    expect(en["flow_rule.unknown_link_target"]).toContain(
      "configured WAN link",
    );
  });
});
