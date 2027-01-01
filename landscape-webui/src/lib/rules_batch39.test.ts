import { describe, expect, it } from "vitest";
import appMark from "@/components/apps/AppMark.vue?raw";
import appsApi from "@/api/apps.ts?raw";

function appKinds(): string[] {
  const match = appsApi.match(/export type AppKind\s*=([^;]+);/);
  expect(match, "missing AppKind union").toBeTruthy();
  return Array.from(match![1].matchAll(/"([^"]+)"/g), (m) => m[1]);
}

function appBranches(): Map<string, string> {
  const out = new Map<string, string>();
  const re = /<svg\s+v-(?:if|else-if)="kind === '([^']+)'"[\s\S]*?<\/svg>/g;
  for (const match of appMark.matchAll(re)) {
    out.set(match[1], match[0]);
  }
  return out;
}

function sourceMarker(kind: string): RegExp {
  if (kind === "zerotier") return /官方[^\n]*Media Kit/;
  if (kind === "tailscale") return /官方品牌资源/;
  return /官方仓库标识/;
}

describe("rules batch 39", () => {
  it("app marks use recorded official shapes without letter placeholders", () => {
    const branches = appBranches();
    expect(Array.from(branches.keys()).sort()).toEqual(appKinds().sort());

    for (const [kind, branch] of branches) {
      expect(branch, kind).toContain('viewBox="0 0 24 24"');
      expect(branch, kind).toContain("currentColor");
      expect(branch, kind).toMatch(sourceMarker(kind));
      expect(branch, kind).not.toMatch(/<text\b|<image\b|<img\b/i);
      expect(branch, kind).not.toMatch(/>\s*[A-Za-z0-9]\s*</);
    }

    const mihomo = branches.get("mihomo")!;
    expect(mihomo).toContain("猫脸");
    expect((mihomo.match(/<path\b/g) || []).length).toBeGreaterThanOrEqual(5);

    const singBox = branches.get("sing-box")!;
    expect(singBox).toContain("<mask");
    expect((singBox.match(/<path\b/g) || []).length).toBeGreaterThanOrEqual(3);

    const zeroTier = branches.get("zerotier")!;
    expect((zeroTier.match(/<rect\b/g) || []).length).toBe(2);
    expect((zeroTier.match(/<circle\b/g) || []).length).toBe(1);
    expect(zeroTier).not.toContain("polygon");

    const tailscale = branches.get("tailscale")!;
    expect((tailscale.match(/<circle\b/g) || []).length).toBe(9);
  });

  it("every app kind has an official source mark branch", () => {
    const branches = appBranches();
    for (const kind of appKinds()) {
      const branch = branches.get(kind);
      expect(branch, `missing AppMark branch for ${kind}`).toBeTruthy();
      expect(branch!, `${kind} needs official source comment`).toMatch(
        sourceMarker(kind),
      );
    }
    const fallback = appMark.match(/<svg\s+v-else(?=[\s>])[\s\S]*?<\/svg>/);
    expect(fallback, "missing unknown-app fallback").toBeTruthy();
    expect(fallback![0]).toContain("未知应用");
    expect(fallback![0]).toContain("避免落到某个具体产品的图标上");
  });
});
