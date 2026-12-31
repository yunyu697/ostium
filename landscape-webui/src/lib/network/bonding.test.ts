import { describe, expect, it } from "vitest";
import { bond_reading_text, bond_speed_text } from "./bonding";
import card from "@/components/config/BondingConfigCard.vue?raw";

describe("bonding readings", () => {
  it("missing readings render as dash and never zero", () => {
    expect(bond_reading_text(null)).toBe("—");
    expect(bond_reading_text(undefined)).toBe("—");
    expect(bond_reading_text("")).toBe("—");
    expect(bond_reading_text("unknown")).toBe("—");
    expect(bond_reading_text("missing")).toBe("—");
    expect(bond_reading_text("full")).toBe("full");
    expect(bond_speed_text(null)).toBe("—");
    expect(bond_speed_text(0)).toBe("—");
    expect(bond_speed_text(-1)).toBe("—");
    expect(bond_speed_text(Number.NaN)).toBe("—");
    expect(bond_speed_text(1000)).toBe("1000 Mbps");
  });

  it("bonding card renders null member readings with the shared dash", () => {
    expect(card).toContain("bond_reading_text(member.duplex)");
    expect(card).toContain("bond_speed_text(member.speed_mbps)");
    expect(card).toContain("bond_reading_text(candidate.operstate)");
    expect(card).not.toContain("member.speed_mbps > 0");
    expect(card).not.toContain("-1 是内核读不到");
  });
});
