import { describe, expect, it } from "vitest";
import bondCard from "@/components/config/BondingConfigCard.vue?raw";
import zhBond from "@/i18n/zh/config/bonding.ts?raw";
import enBond from "@/i18n/en/config/bonding.ts?raw";

describe("batch 32 rule gates", () => {
  it("bond member picker explains blocked ports instead of warning about losing network", () => {
    for (const text of [zhBond, enBond, bondCard]) {
      expect(text).not.toMatch(/小心断网|断网|失联|劝告/);
      expect(text).not.toMatch(
        /network (?:outage|will drop)|lose (?:network|connectivity)|be careful/i,
      );
    }
    expect(zhBond).toContain(
      'bond_blocked_has_address: "正在使用（已有地址）"',
    );
    expect(zhBond).toContain('bond_blocked_in_bridge: "已在桥或聚合口里"');
    expect(zhBond).toContain('bond_blocked_has_upper: "上面挂了 VLAN"');
    expect(zhBond).toContain('bond_blocked_not_ethernet: "不是以太网口"');
    expect(zhBond).toContain("成员必须是没有地址、没挂桥或 VLAN 的口");
    expect(enBond).toContain(
      'bond_blocked_has_address: "In use (has an address)"',
    );
    expect(enBond).toContain(
      'bond_blocked_in_bridge: "Already in a bridge or bond"',
    );
    expect(enBond).toContain(
      'bond_blocked_has_upper: "A VLAN is stacked on it"',
    );
    expect(enBond).toContain(
      'bond_blocked_not_ethernet: "Not an ethernet port"',
    );
    expect(enBond).toContain("Members must have no address");
    expect(bondCard).toContain("const blocked_text = computed");
    expect(bondCard).toContain('v-if="blocked_text"');
    expect(bondCard).toContain("bond-blocked");
  });
});
