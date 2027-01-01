import { describe, expect, it } from "vitest";
import haCard from "@/components/config/HaConfigCard.vue?raw";
import zhHa from "@/i18n/zh/config/ha.ts?raw";
import enHa from "@/i18n/en/config/ha.ts?raw";

describe("batch 30 rule gates", () => {
  it("ha unicast copy requires the same list on both ends and disclaims verification", () => {
    expect(zhHa).toContain("两端必须配同一份对端列表");
    expect(zhHa).toContain("单边配置时对端听不到");
    expect(zhHa).toContain("服务端无法验证对端，填了不代表对端已收到");
    expect(enHa).toContain("Both hosts must use the same peer list");
    expect(enHa).toContain("configuring one side alone");
    expect(enHa).toContain("The server cannot verify the peer");
    expect(haCard).toContain('t("config.ha_unicast_feedback")');
    expect(zhHa).not.toContain("填了就生效");
    expect(enHa).not.toContain("takes effect once filled");
  });

  it("ha health toggle surfaces the gap note and script permission in the card", () => {
    expect(zhHa).toContain(
      'ha_health_off_note: "关掉健康检查后，Ostium 挂了 VIP 会留在本机"',
    );
    expect(enHa).toContain(
      "With the health check off, the VIP stays on this host when Ostium dies",
    );
    expect(haCard).toContain('t("config.ha_health_feedback")');
    expect(haCard).toContain('t("config.ha_health_off_note")');
    expect(zhHa).toContain("0700");
    expect(enHa).toContain("0700");
  });
});
