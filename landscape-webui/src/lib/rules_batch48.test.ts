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

describe("rules batch 48 narrow text clipping gate", () => {
  it("audits narrow text clipping across every route", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "const textClipAudit = { elements: 0, violations: [] };",
    );
    expect(narrow).toContain("if (vw <= 760) {");
    expect(narrow).toContain("const truncX =");
    expect(narrow).toContain("el.scrollWidth > el.clientWidth + 1");
    expect(narrow).toContain('cs.textOverflow === "ellipsis"');
    expect(narrow).toContain("const truncY =");
    expect(narrow).toContain("textClipAudit.violations.push(");
    expect(narrow).toContain("textClipAudit,");
    expect(narrow).toContain(
      "r.textClipAudit && r.textClipAudit.violations.length",
    );
    expect(narrow).toContain("textclip ${tc}");
  });

  it("keeps narrow text unclipped on forms, stats, devices, flows and list rows", () => {
    const form = readRepo("landscape-webui/src/styles/v0-form.css");
    expect(form).toContain("-webkit-line-clamp: none;");
    expect(form).toContain("flex: 1 1 100%;");
    expect(form).toContain("flex-wrap: wrap;");
    const shell = readRepo("landscape-webui/src/styles/v0-shell.css");
    expect(shell).toContain(
      "grid-template-columns: repeat(2, minmax(0, 1fr));",
    );
    expect(shell).toContain('html[data-skin="hig"] .pg-page.dm-page .dm-row');
    expect(shell).toContain('html[data-skin="hig"] .pg-page.flow-page .fl-row');
    expect(shell).toContain(
      'html[data-skin="hig"] .pg-page.flow-page .fl-flow__note',
    );
    const list = readRepo("landscape-webui/src/styles/v0-list.css");
    expect(list).toContain("@media (max-width: 760px) {");
    expect(list).toContain("width: max-content;");
    const about = readRepo("landscape-webui/src/views/About.vue");
    expect(about).toContain("overflow-wrap: anywhere;");
    const portal = readRepo("landscape-webui/src/views/Portal.vue");
    expect(portal).toContain(".portal-sum {");
    expect(portal).toContain("overflow-wrap: anywhere;");
    const dns = readRepo("landscape-webui/src/views/dns/DnsUpstream.vue");
    expect(dns).toContain(".up-domain {");
    expect(dns).toContain("overflow-wrap: anywhere;");
    const iface = readRepo(
      "landscape-webui/src/components/iface/IfaceSettingsForm.vue",
    );
    expect(iface).toContain("min-height: 28px;");
    expect(iface).toContain("white-space: normal;");
    const power = readRepo("landscape-webui/src/views/PowerHealth.vue");
    expect(power).toContain("flex: 1 1 100%;");
    expect(power).toContain("white-space: normal;");
  });
});
