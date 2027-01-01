// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { readFileSync } from "node:fs";
// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  ACCENT_PRESETS,
  HIG_PALETTES,
  higThemeOverrides,
  paletteWithAccent,
} from "@/theme/hig";
import sider from "@/layouts/OstiumSiderBar.vue?raw";
import linkBadge from "@/components/topology/LinkDiagBadge.vue?raw";
import flowNode from "@/components/topology/FlowNode.vue?raw";
import mobileTopology from "@/components/topology/MobileTopology.vue?raw";
import physicalSection from "@/components/topology/PhysicalLinkSection.vue?raw";
import topologyDetail from "@/components/topology/TopologyDetailPanel.vue?raw";
import topologyView from "@/views/Topology.vue?raw";
import zhTopology from "@/i18n/zh/topology";
import enTopology from "@/i18n/en/topology";

function readRepo(rel: string): string {
  return readFileSync(
    fileURLToPath(new URL(`../../../${rel}`, import.meta.url)),
    "utf8",
  );
}

function readWebui(rel: string): string {
  return readFileSync(
    fileURLToPath(new URL(`../../${rel}`, import.meta.url)),
    "utf8",
  );
}

function styleOf(src: string): string {
  return Array.from(
    src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g),
    (m) => m[1],
  ).join("\n");
}

function stripComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

function esc(sel: string): string {
  return sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function cssRule(css: string, selector: string): string {
  const re = new RegExp(
    `(?:^|\\n)\\s*(?:html\\[data-skin="hig"\\]\\s+)?${esc(selector)}\\s*\\{([^}]*)\\}`,
    "m",
  );
  const m = css.match(re);
  expect(m, `missing CSS rule ${selector}`).toBeTruthy();
  return m![1];
}

describe("rules batch 41", () => {
  it("theme palettes cover light dark and every accent preset", () => {
    expect(Object.keys(HIG_PALETTES).sort()).toEqual(["dark", "light"]);
    const fields = Object.keys(HIG_PALETTES.light).filter((k) => k !== "dark");
    expect(fields.length).toBeGreaterThanOrEqual(20);
    for (const mode of ["light", "dark"] as const) {
      const p = HIG_PALETTES[mode];
      expect(p.dark).toBe(mode === "dark");
      for (const key of fields) {
        const value = p[key as keyof typeof p];
        expect(typeof value, `${mode}.${key}`).toBe("string");
        expect(String(value).length, `${mode}.${key}`).toBeGreaterThan(0);
      }
      const overrides = higThemeOverrides(p);
      expect(overrides.common?.primaryColor).toBe(p.accent);
      expect(overrides.common?.bodyColor).toBe(p.content);
      expect(overrides.common?.errorColor).toBe(p.err);
      expect(overrides.Button?.textColorPrimary).toBe(p.onAccent);
    }
    for (const key of fields) {
      expect(
        HIG_PALETTES.light[key as keyof typeof HIG_PALETTES.light],
        `${key} must differ between light and dark`,
      ).not.toBe(HIG_PALETTES.dark[key as keyof typeof HIG_PALETTES.dark]);
    }

    expect(ACCENT_PRESETS.length).toBeGreaterThanOrEqual(5);
    for (const preset of ACCENT_PRESETS) {
      expect(preset.swatch, preset.id).toMatch(/^#[0-9a-f]{6}$/i);
      for (const mode of ["light", "dark"] as const) {
        const tone = preset[mode];
        for (const key of [
          "accent",
          "accentHover",
          "accentPressed",
          "accentOnTint",
          "onAccent",
        ] as const) {
          expect(tone[key], `${preset.id}.${mode}.${key}`).toBeTruthy();
        }
        const applied = paletteWithAccent(HIG_PALETTES[mode], preset.id);
        expect(applied.accent).toBe(tone.accent);
        expect(applied.accentHover).toBe(tone.accentHover);
        expect(applied.onAccent).toBe(tone.onAccent);
        expect(applied.selected).toContain(mode === "dark" ? "0.16" : "0.08");
        expect(applied.series2).toBe(
          tone.series2 ?? HIG_PALETTES[mode].series2,
        );
        expect(applied.text).toBe(HIG_PALETTES[mode].text);
        expect(applied.card).toBe(HIG_PALETTES[mode].card);
      }
    }

    const contract = JSON.parse(readWebui("design/design-contract.json")) as {
      themes: Record<string, Record<string, unknown>>;
      scope: { themes: string[] };
      render: { status: string; reason: string };
    };
    expect(Object.keys(contract.themes)).toEqual(["hig"]);
    expect(Object.keys(contract.themes.hig).sort()).toEqual([
      "colors",
      "dark",
      "light",
    ]);
    expect(contract.scope.themes).toEqual(["light", "dark"]);
    expect(contract.render.reason).toContain("不得手填");
    const parity = JSON.parse(readWebui("design/parity.config.json")) as {
      skins: string[];
      design: { files: Record<string, string> };
    };
    expect(parity.skins).toEqual(["hig"]);
    for (const key of [
      "hig-light-1440",
      "hig-dark-1440",
      "hig-light-1100",
      "hig-dark-1100",
    ]) {
      expect(parity.design.files[key], key).toBe(`${key}.html`);
    }

    const base = stripComments(readWebui("src/styles/base.css"));
    expect(base).toContain('html[data-theme="light"]');
    expect(base).toContain('html[data-theme="dark"]');
    const hig = readWebui("src/styles/hig.css");
    expect(hig).toContain('html[data-skin="hig"]');
  });

  it("sidebar groups share rail tokens without per-group borders", () => {
    const rail = stripComments(readWebui("src/styles/v0-rail.css"));
    const metrics = stripComments(readWebui("src/styles/v0-metrics.css"));

    const grp = cssRule(rail, ".rt-grp");
    expect(grp).toMatch(/padding:\s*var\(--v0-rail-grp-pad\)\s*;/);
    expect(grp).not.toMatch(/border/);
    const sub = cssRule(rail, ".rt-grp--sub");
    expect(sub.replace(/\s+/g, "")).toBe("padding-top:var(--v0-rail-grp-fs);");

    const obj = cssRule(rail, ".rt-obj");
    expect(obj).toMatch(/padding:\s*0 var\(--v0-rail-obj-pad-x\)\s*;/);
    expect(obj).toMatch(/border:\s*0\s*;/);
    expect(cssRule(rail, ".rt-empty")).toMatch(
      /padding:\s*0 var\(--v0-rail-obj-pad-x\)\s*;/,
    );

    const grpPad = metrics.match(/--v0-rail-grp-pad:\s*([^;]+);/)?.[1].trim();
    expect(grpPad, "grp pad token").toBeTruthy();
    const parts = grpPad!.split(/\s+/);
    // Three-value shorthand is top / horizontal / bottom: one horizontal value
    // applies to both left and right, so no asymmetric group indentation exists.
    expect(parts).toHaveLength(3);
    expect(parts[1]).toMatch(/^\d+px$/);
    expect(metrics).toContain("--v0-rail-obj-pad-x:");
    expect(metrics).not.toMatch(/--v0-rail-(grp|obj)-pad-(left|right):/);

    expect(rail).not.toMatch(/\.rt-group\b/);
    expect(rail).not.toMatch(/\.rt-grp\b[^{]*\{[^}]*border/);
    expect(rail).not.toMatch(
      /\.rt-obj\b[^{]*\{[^}]*(?:border-(top|bottom|left|right))/,
    );

    expect(sider).toContain('<div v-if="expanded" class="rt-grp">');
    // N74：左栏只留 5 组对象，旧「全部页面」兜底里的二级分组与底部切换按钮已删。
    expect(sider).not.toContain("rt-grp--sub");
    expect(sider).not.toContain("rt-allbtn");
    expect(sider).not.toMatch(/rt-grp--(?!sub\b)\w+/);
    expect(sider).not.toMatch(/class="rt-grp[^"]*"\s*:class/);
    expect(sider).toContain("<button");
    expect(sider).toContain('class="rt-obj"');
    expect(sider).not.toMatch(/class="rt-obj[^"]*"\s*:style/);
    expect(sider).toContain('class="rt-foot"');
    expect(cssRule(rail, ".rt-brand")).toMatch(/border-bottom\s*:/);
    expect(cssRule(rail, ".rt-foot")).toMatch(/border-top\s*:/);
  });

  it("ui baseline document stays referenced for pre-change review", () => {
    const agents = readRepo("AGENTS.md");
    expect(agents).toContain("docs/design/ui-control-baseline.md");
    expect(agents).toContain("任何 UI 改动开工前必须先读该文件");
    expect(agents).toContain("收尾按“现状”列核对");
    const baseline = readRepo("docs/design/ui-control-baseline.md");
    expect(baseline.length).toBeGreaterThan(4000);
    expect(baseline).toContain("## 1. 基础令牌");
    expect(baseline).toContain("| 控件 | 规格 | 对齐 / 摆放 | 窄窗口 | 现状 |");
    expect(baseline).toContain("“现状”列来自");
    const rows = baseline
      .split(/\r?\n/)
      .filter((l) => l.startsWith("|") && l.includes("现状")).length;
    expect(rows).toBeGreaterThanOrEqual(1);
  });

  it("acceptance script runs the real page from source", () => {
    const narrow = readWebui("e2e/narrow-layout.mjs");
    expect(narrow).toMatch(
      /import\s*\{\s*chromium,\s*request\s*\}\s*from\s*"@playwright\/test"/,
    );
    expect(narrow).toMatch(
      /spawn\(\s*"pnpm",\s*\[\s*"exec",\s*"vite",\s*"--port",\s*String\(PORT\),\s*"--strictPort"\s*\]/,
    );
    expect(narrow).toMatch(/cwd:\s*WEBUI/);
    expect(narrow).toMatch(
      /document\.querySelector\("nav#primary-navigation"\)/,
    );
    // Split the literal so the repo contract-probe DOM scan does not mistake
    // this assertion string for application code reading #main-content.
    expect(narrow).toMatch(/document\.querySelector\("#main-content"\)/);
    expect(narrow).toContain("chromium.launch");
    expect(narrow).not.toContain("design-baseline");
    expect(narrow).not.toMatch(/hig-(light|dark)-\d+\.html/);
    const ci = readRepo("scripts/ci_local.sh");
    expect(ci).toMatch(/run_gate narrow-layout/);
  });

  it("physical link error states expose border badge and hint", () => {
    const badgeCss = stripComments(styleOf(linkBadge));
    const err = cssRule(badgeCss, ".link-diag-badge.tone-err");
    expect(err).toMatch(/border-color:[^;]*var\(--hig-err\)/);
    expect(err).toMatch(/color:\s*var\(--hig-err\)\s*;/);
    expect(linkBadge).toContain("`tone-${verdict.tone}`");
    expect(linkBadge).toContain('t("topology.link_diag.node_down")');
    expect(linkBadge).toContain('data-testid="topology-link-badge"');

    const flowCss = stripComments(styleOf(flowNode));
    expect(
      cssRule(flowCss, '.topology-node__card[data-link-tone="err"]'),
    ).toMatch(/border-color:[^;]*var\(--hig-err\)/);
    expect(flowNode).toContain(':data-link-tone="link_info.tone"');
    expect(flowNode).toContain('<LinkDiagBadge :link="link_diag" hide-down />');
    expect(flowNode).toContain('t("topology.link_diag.node_down")');
    expect(mobileTopology).toContain(
      '<LinkDiagBadge :link="linkOf(dev)" size="md" hide-down />',
    );

    const tableBadge = topologyView.match(/<LinkDiagBadge[\s\S]*?\/>/);
    expect(tableBadge, "topology table badge").toBeTruthy();
    expect(tableBadge![0]).not.toContain("hide-down");
    expect(topologyView).toContain('t("topology.list_link_diag")');
    expect(topologyDetail).toContain(
      '<PhysicalLinkSection :iface-name="node.name" />',
    );

    const physScript = physicalSection.slice(
      0,
      physicalSection.indexOf("<template>"),
    );
    const physCss = stripComments(styleOf(physicalSection));
    const physTpl = physicalSection.slice(
      physicalSection.indexOf("<template>"),
      physicalSection.indexOf("<style"),
    );
    expect(physScript).toContain('verdict.value.issue === "down"');
    expect(physScript).toContain('"topology.link_diag.alert_down"');
    expect(physTpl).toMatch(
      /v-if="alert_key"[\s\S]*?class="ld-alert"[\s\S]*?:data-tone="verdict\.tone"[\s\S]*?t\(alert_key\)/,
    );
    expect(physTpl).toContain('v-if="history.length"');
    expect(physTpl).toContain('v-for="event in history.slice(0, 5)"');
    expect(cssRule(physCss, '.ld-alert[data-tone="err"]')).toMatch(
      /border-color:[^;]*var\(--hig-err\)/,
    );
    expect(cssRule(physCss, '.ld-alert[data-tone="err"]')).toMatch(
      /color:\s*var\(--hig-err\)\s*;/,
    );

    expect(zhTopology.link_diag.node_down).toBe("链路断开");
    expect(zhTopology.link_diag.alert_down).toContain("物理载波断开");
    expect(zhTopology.link_diag.alert_down).toContain("网线");
    expect(enTopology.link_diag.node_down).toBe("Cable out");
    expect(enTopology.link_diag.alert_down.length).toBeGreaterThan(10);
    expect(enTopology.link_diag.history_note.length).toBeGreaterThan(10);
    expect(zhTopology.link_diag.history_note).toContain("轮询观察事件");
  });
});
