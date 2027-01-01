// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { readFileSync } from "node:fs";
// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

function readRepo(rel: string): string {
  return readFileSync(
    fileURLToPath(new URL(`../../../${rel}`, import.meta.url)),
    "utf8",
  );
}

describe("rules batch 49 shared switch setting rows", () => {
  it("defines the shared switch row geometry and text protection", () => {
    const form = readRepo("landscape-webui/src/styles/v0-form.css");
    const row = form.match(
      /html\[data-skin="hig"\] \.form-switch-row\s*\{([^}]*)\}/,
    );
    expect(row, "missing .form-switch-row rule").toBeTruthy();
    const body = row![1];
    expect(body).toMatch(/display:\s*flex\s*;/);
    expect(body).toMatch(/align-items:\s*center\s*;/);
    expect(body).toMatch(/justify-content:\s*space-between\s*;/);
    expect(body).toMatch(/gap:\s*16px\s*;/);
    expect(body).toMatch(/min-height:\s*70px\s*;/);
    expect(body).toMatch(
      /border-bottom:\s*1px solid var\(--v0-line2, #f1f4f8\)\s*;/,
    );
    expect(form).toMatch(
      /\.form-switch-row\s*>\s*\.form-switch-text,\s*html\[data-skin="hig"\] \.form-switch-row\s*>\s*\.form-switch-title\s*\{[^}]*flex:\s*1 1 auto\s*;[^}]*min-width:\s*0\s*;/,
    );
    expect(form).toMatch(
      /\.form-switch-row\s*>\s*\.n-switch\s*\{[^}]*flex:\s*0 0 auto\s*;/,
    );
  });

  it("migrates legacy custom switch rows to the shared row", () => {
    const wireguard = readRepo("landscape-webui/src/views/WireGuard.vue");
    expect(wireguard).toContain('class="form-switch-row"');
    expect(wireguard).not.toContain("wg-switch-field");

    const frp = readRepo("landscape-webui/src/views/Frp.vue");
    expect((frp.match(/class="form-switch-row"/g) || []).length).toBe(3);
    expect(frp).not.toContain("frp-switch-field");

    const portal = readRepo("landscape-webui/src/views/Portal.vue");
    expect(portal).toContain(
      'class="portal-field portal-field-wide form-switch-row"',
    );

    const upnp = readRepo("landscape-webui/src/views/firewall/UpnpDmz.vue");
    expect((upnp.match(/class="form-switch-row"/g) || []).length).toBe(2);

    const alerts = readRepo("landscape-webui/src/views/Alerts.vue");
    expect(
      (alerts.match(/class="al-field al-switch form-switch-row"/g) || [])
        .length,
    ).toBe(3);
    expect(alerts).toContain("grid-column: 1 / -1;");

    const device = readRepo("landscape-webui/src/views/DeviceManagement.vue");
    expect(device).toContain('class="dm-mgmt-switch form-switch-row"');
    expect(device).toContain("text-align: left;");

    const drawer = readRepo(
      "landscape-webui/src/components/apps/AppDrawer.vue",
    );
    expect((drawer.match(/app-row form-switch-row/g) || []).length).toBe(9);
    expect(drawer).toContain("app-row ts-ssh form-switch-row");
    expect(drawer).toContain(".app-row > :first-child");
  });

  it("audits shared switch rows and rejects unmanaged switches", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const switchRowAudit = { rows: 0, violations: [] };",
    );
    expect(narrow).toContain('host.querySelectorAll(".form-switch-row")');
    expect(narrow).toContain("应 ≥70px");
    expect(narrow).toContain("应为 16px");
    expect(narrow).toContain("所在设置行未纳管");
    expect(narrow).toContain("switchRowAudit,");
    expect(narrow).toContain(
      "r.switchRowAudit && r.switchRowAudit.violations.length",
    );
    expect(narrow).toContain("switchrow ${sw}");
  });
});
