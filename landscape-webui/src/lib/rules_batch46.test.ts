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

describe("rules batch 46 real screenshots and setting row runtime audits", () => {
  it("captures real page screenshots and validates each PNG before reporting", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      'const SHOT_ROUTES = ["/apps", "/apps/mihomo", "/config"];',
    );
    expect(narrow).toContain("async function captureShot(page, name, width) {");
    expect(narrow).toContain(
      "await page.screenshot({ path, fullPage: true });",
    );
    expect(narrow).toContain("buf[0] !== 0x89 ||");
    expect(narrow).toContain("const w = buf.readUInt32BE(16);");
    expect(narrow).toContain("真实运行截图宽度 ${w}≠${width} ${name}");
    expect(narrow).toContain("缺少真实运行截图：${missingShots.join");
    expect(narrow).toContain("m.shot = await captureShot(");
  });

  it("audits page gutters, standard setting rows and switch text overlap", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const pageGutterAudit = { pages: 0, violations: [] };",
    );
    expect(narrow).toContain("左右页边距 ${r1(gl)}/${r1(gr)} 应 ≥12px");
    expect(narrow).toContain("与开关 ${sel(sw.el)} 相交");
    expect(narrow).toContain('host.querySelectorAll(".form-row")');
    expect(narrow).toContain("应 ≥70px");
    expect(narrow).toContain("应为 11px");
    expect(narrow).toContain(
      "r.pageGutterAudit && r.pageGutterAudit.violations.length",
    );
  });
});
