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

describe("rules batch 45 theme render and self-drawn card grid audits", () => {
  it("audits five accent presets in light and dark mode from real computed styles", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain('const THEME_MODES = ["light", "dark"];');
    expect(narrow).toContain(
      '{ id: "blue", light: "#3568d8", dark: "#7ba0ff" }',
    );
    expect(narrow).toContain(
      '{ id: "rose", light: "#b3163f", dark: "#ff7a95" }',
    );
    expect(narrow).toContain(
      'expectedAccent: mode === "dark" ? accent.dark : accent.light,',
    );
    expect(narrow).toContain(
      "`--hig-accent=${vars.accent} 应为 ${req.expectedAccent}（${req.mode}/${req.accent}）`",
    );
    expect(narrow).toContain(
      "`meta theme-color=${out.meta} 应为 --hig-window=${vars.window}`",
    );
    expect(narrow).toContain(
      "`--m3-primary=${vars.m3Primary} 未桥接 --hig-accent=${vars.accent}`",
    );
    expect(narrow).toContain(
      "`on-accent 对比度 ${out.contrastOnAccent} < 4.5`",
    );
    expect(narrow).toContain(
      "`accent-on-tint 对比度 ${out.contrastOnTint} < 4.5`",
    );
    expect(narrow).toContain("await page.goto(`${PAGE_BASE}/geo/domain`");
    expect(narrow).toContain("r.themeAudit && r.themeAudit.violations.length");
  });

  it("only judges card grids that actually place cards on the same row", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain("const colorKey = (input) => {");
    expect(narrow).toContain("(colorKey(bg) === cardColorKey || shadow)");
    expect(narrow).toContain("let sameRow = false;");
    expect(narrow).toContain("sameRow = true;");
    expect(narrow).toMatch(
      /if \(\s*sameRow &&\s*\(gcs\.alignItems === "stretch" \|\| gcs\.alignItems === "normal"\)\s*\)/,
    );
  });
});
