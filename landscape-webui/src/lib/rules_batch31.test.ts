import { describe, expect, it } from "vitest";
import haCard from "@/components/config/HaConfigCard.vue?raw";
import zhHa from "@/i18n/zh/config/ha.ts?raw";
import enHa from "@/i18n/en/config/ha.ts?raw";
import powerHealth from "@/views/PowerHealth.vue?raw";

describe("batch 31 rule gates", () => {
  it("ha copy never calls an unobserved peer offline or claims HA is active", () => {
    expect(zhHa).toContain('ha_peer_unobserved: "未观测到对端"');
    expect(enHa).toContain('ha_peer_unobserved: "Peer not observed"');
    expect(zhHa).toContain("不等于对端已离线");
    expect(enHa).toContain("does not mean the peer is down");
    expect(zhHa).not.toMatch(/ha_peer_unobserved:[^\n]*(离线|不可达)/);
    expect(enHa).not.toMatch(/ha_peer_unobserved:[^\n]*(offline|unreachable)/i);
    expect(zhHa).not.toMatch(/已高可用|高可用已生效|已经高可用/);
    expect(enHa).not.toMatch(
      /HA is active|high availability is active|fully redundant/i,
    );
    expect(haCard).toContain('return t("config.ha_peer_unobserved")');
    expect(haCard).toContain('t("config.ha_peer_note")');
  });

  it("ha live view renders role and script verdict in separate rows", () => {
    const roleAt = haCard.indexOf('t("config.ha_live_role")');
    const serviceAt = haCard.indexOf('t("config.ha_live_service")');
    expect(roleAt).toBeGreaterThan(-1);
    expect(serviceAt).toBeGreaterThan(roleAt);
    const roleRow = haCard.slice(roleAt, serviceAt);
    expect(roleRow).toContain("role_text(cluster.role)");
    expect(roleRow).not.toContain("script_state");

    const healthAt = haCard.indexOf('t("config.ha_live_health")');
    const vridAt = haCard.indexOf('t("config.ha_live_vrid")');
    expect(healthAt).toBeGreaterThan(-1);
    expect(vridAt).toBeGreaterThan(healthAt);
    const healthRow = haCard.slice(healthAt, vridAt);
    expect(healthRow).toContain("script_text(cluster.script_state)");
    expect(healthRow).not.toContain("role_text");

    const scriptFn = haCard.slice(
      haCard.indexOf("function script_text("),
      haCard.indexOf("function script_tone("),
    );
    expect(scriptFn).not.toContain("role");
    expect(zhHa).toContain('ha_script_unknown: "未判过"');
    expect(enHa).toContain('ha_script_unknown: "Never judged"');
    expect(zhHa).toContain("服务在跑不等于脚本判过");
    expect(enHa).toContain("a running service does not mean the script passed");
    expect(haCard).toContain('t("config.ha_script_note")');
  });

  it("power health shows an em dash instead of zero for missing readings", () => {
    expect(powerHealth).toContain(
      'function fmt_num(value: number | null, unit = "", digits = 0) {\n  if (value === null || value === undefined) return "—";',
    );
    expect(powerHealth).toContain(
      'function fmt_runtime(seconds: number | null) {\n  if (seconds === null || seconds === undefined) return "—";',
    );
    expect(powerHealth).toContain(
      'function fmt_bytes(value: number | null) {\n  if (value === null || value === undefined) return "—";',
    );
    expect(powerHealth).toContain(
      'function fmt_time(ts: number | null) {\n  if (!ts) return "—";',
    );
    expect(powerHealth).toContain(
      'function charge_text() {\n  if (!ups.value.available) return t("power_health.offline");\n  if (ups.value.charge_pct === null) return "—";',
    );
    expect(powerHealth).toContain("{{ charge_text() }}");
    expect(powerHealth).not.toMatch(/charge_pct[^;\n]*(\?\?|\|\|)\s*0/);
    expect(powerHealth).not.toMatch(/return\s+0\s*;/);
    const template = powerHealth.slice(powerHealth.indexOf("<template>"));
    expect(template).not.toMatch(/\?\?\s*0|\|\|\s*0/);
  });
});
