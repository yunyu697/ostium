import { describe, expect, it } from "vitest";
import appDrawer from "@/components/apps/AppDrawer.vue?raw";
import zhApps from "@/i18n/zh/apps/index.ts?raw";
import enApps from "@/i18n/en/apps/index.ts?raw";

function between(source: string, start: string, end: string): string {
  const a = source.indexOf(start);
  expect(a, `missing start: ${start}`).toBeGreaterThanOrEqual(0);
  const b = source.indexOf(end, a + start.length);
  expect(b, `missing end: ${end}`).toBeGreaterThan(a);
  return source.slice(a, b);
}

describe("tailscale panel access", () => {
  it("tailscale panel access defaults on and switches off", () => {
    const tailscale = between(
      appDrawer,
      'if (props.kind === "tailscale")',
      '} else if (props.kind === "zerotier")',
    );
    expect(tailscale).toContain("panel_access: true");
    expect(appDrawer).toContain("panel_access: profile.panel_access !== false");
    expect(appDrawer).toContain(
      '<n-switch v-model:value="profile.panel_access" />',
    );
    expect(zhApps).toContain("通过 Tailscale 访问 Ostium");
    expect(enApps).toContain("Access Ostium over Tailscale");
  });
});
