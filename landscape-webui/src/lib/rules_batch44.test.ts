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

describe("rules batch 44 three-width runtime layout audits", () => {
  it("defaults to 1440 760 390 and lets geo panes keep content height when empty", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      'process.env.NARROW_PAGE_WIDTHS || "1440x900,760x900,390x844"',
    );
    const geo = readRepo("landscape-webui/src/views/geo/GeoDatabase.vue");
    expect(geo).toMatch(/\.panes\s*\{[^}]*align-items:\s*start;/);
    expect(geo).toMatch(
      /\.panes\.has-rows\s*\{[^}]*flex:\s*1;[^}]*align-items:\s*stretch;/,
    );
  });

  it("switch setting row and vertical list audits stay wired", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const switchAudit = { switches: 0, violations: [] };",
    );
    expect(narrow).toContain(
      "Math.abs(rb.w - 40) > 1 || Math.abs(rb.h - 22) > 1",
    );
    expect(narrow).toContain(
      "const settingRowAudit = { rows: 0, violations: [] };",
    );
    expect(narrow).toContain('host.querySelectorAll(".cfg-page .n-form-item")');
    expect(narrow).toContain("Math.abs(parseFloat(rcs.paddingTop) - 16) > 0.5");
    expect(narrow).toContain(
      "const listAudit = { groups: 0, items: 0, violations: [] };",
    );
    expect(narrow).toContain('if (cls.startsWith("n-form-item")) continue;');
    expect(narrow).toContain("overlapY < Math.min(first.h, b.h) * 0.5");
    expect(narrow).toContain(
      "r.switchAudit && r.switchAudit.violations.length",
    );
    expect(narrow).toContain(
      "r.settingRowAudit && r.settingRowAudit.violations.length",
    );
    expect(narrow).toContain("r.listAudit && r.listAudit.violations.length");
  });
});
