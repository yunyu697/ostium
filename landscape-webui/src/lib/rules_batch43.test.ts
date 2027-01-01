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

describe("rules batch 43 runtime layout audits", () => {
  it("sidebar group runtime audit stays wired", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const groupAudit = { groups: 0, rows: rows.length, violations: [] };",
    );
    expect(narrow).toContain('auditSet(\n    "rt-grp",');
    expect(narrow).toContain('auditSet(\n    "rt-grp--sub",');
    expect(narrow).toContain('auditSet("rt-obj", rows);');
    expect(narrow).toContain("const borders = s.bw.some((w) => w > 0);");
    expect(narrow).toContain("r.groupAudit && r.groupAudit.violations.length");
  });

  it("page left edge runtime audit stays wired", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const leftAudit = { pages: 0, blocks: 0, violations: [] };",
    );
    expect(narrow).toContain(
      'const pages = Array.from(host.querySelectorAll(".pg-page")).filter(visible);',
    );
    expect(narrow).toContain("if (Math.abs(b.l - first.l) > 1) {");
    expect(narrow).toContain("r.leftAudit && r.leftAudit.violations.length");
  });

  it("card grids keep natural height top alignment", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const cardGridAudit = { grids: 0, cards: 0, violations: [] };",
    );
    expect(narrow).toContain('gcs.alignItems === "stretch"');
    expect(narrow).toContain("parseFloat(gcs.flexGrow) > 0");
    expect(narrow).toContain(
      "r.cardGridAudit && r.cardGridAudit.violations.length",
    );
    const upnp = readRepo("landscape-webui/src/views/firewall/UpnpDmz.vue");
    expect(upnp).toMatch(/\.up-grid\s*\{[^}]*align-items:\s*start;/);
    const hig = readRepo("landscape-webui/src/styles/hig.css");
    expect(hig).toMatch(
      /html\[data-skin="hig"\]\s+\.ov-grid\s*\{[^}]*align-items:\s*start;/,
    );
    expect(hig).not.toMatch(
      /html\[data-skin="hig"\]\s+\.ov-grid\s*\{[^}]*align-items:\s*stretch;/,
    );
  });
});
