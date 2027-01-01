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

describe("rules batch 47 physical link diagnostics three-state screenshots", () => {
  it("captures normal, history and down link diagnostics at each viewport", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      'const LINK_DIAG_SCENARIOS = ["normal", "history", "down"];',
    );
    expect(narrow).toContain(
      "function mutateLinkSnapshot(payload, scenario, ifaceName) {",
    );
    expect(narrow).toContain("snapshot.ethtool = ");
    expect(narrow).toContain('scenario === "history"');
    expect(narrow).toContain('scenario === "down"');
    expect(narrow).toContain(
      "async function openLinkDiagState(page, target, scenario) {",
    );
    expect(narrow).toContain("async function waitTopologyNode(page, target) {");
    expect(narrow).toContain("function measureLinkDiagDownNode({ target }) {");
    expect(narrow).toContain("const nodeTag = `${tag}-node`;");
    expect(narrow).toContain("const tag = `link-${scenario}-${pw.w}`;");
    expect(narrow).toContain(
      "const shot = await captureShot(page, tag, pw.w);",
    );
    expect(narrow).toContain("物理链路 ${pw.w} ${scenario}");
    expect(narrow).toContain("物理链路节点 ${pw.w} down");
    expect(narrow).toContain("r.violations && r.violations.length");
  });

  it("audits red border, red down label and detail alert for down state", () => {
    const narrow = readRepo("landscape-webui/e2e/narrow-layout.mjs");
    expect(narrow).toContain(
      "function measureLinkDiagState({ scenario, target, width }) {",
    );
    expect(narrow).toContain('if (tone !== "err")');
    expect(narrow).toContain('if (!statusText.includes("链路断开"))');
    expect(narrow).toContain('if (statusTone !== "err")');
    expect(narrow).toContain("if (statusColor !== errColor)");
    expect(narrow).toContain('if (!visible(alert) || alertTone !== "err")');
    expect(narrow).toContain('if (!alertText.includes("物理载波断开")');
    expect(narrow).toContain("data-link-tone");
    const mobile = readRepo(
      "landscape-webui/src/components/topology/MobileTopology.vue",
    );
    expect(mobile).toContain(':data-link-tone="linkToneOf(dev)"');
    expect(mobile).toContain(
      ":data-tone=\"carrierDown(dev) ? 'err' : undefined\"",
    );
    expect(mobile).toContain('.mt-card[data-link-tone="err"]');
    expect(mobile).toContain('.mt-state[data-tone="err"]');
  });
});
