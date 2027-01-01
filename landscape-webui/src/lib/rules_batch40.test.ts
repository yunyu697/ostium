// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { readFileSync } from "node:fs";
// @ts-expect-error -- vitest runs in Node; the frontend tsconfig omits Node types.
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import config from "@/views/Config.vue?raw";
import pageTabs from "@/components/layout/PageTabs.vue?raw";
import pageSubnav from "@/components/layout/PageSubnav.vue?raw";
import mdnsCard from "@/components/config/MdnsReflectConfigCard.vue?raw";

// `?raw` on a .css file is stubbed by Vitest's CSS handling, so read it from disk.
const higCss = readFileSync(
  fileURLToPath(new URL("../styles/hig.css", import.meta.url)),
  "utf8",
);

const views = import.meta.glob("../views/**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const configComponents = import.meta.glob("../components/config/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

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

function tabUsers(): [string, string][] {
  return Object.entries(views).filter(([, src]) =>
    /<Page(?:Tabs|Subnav)\b/.test(src),
  );
}

describe("rules batch 40", () => {
  it("same-level left edges keep zero horizontal offsets", () => {
    const hig = stripComments(higCss);
    const page = cssRule(hig, ".pg-page");
    expect(page).toMatch(/padding:\s*var\(--hig-gutter\)\s+0\s*;/);
    expect(page).toMatch(/margin-inline:\s*0 auto\s*;/);
    expect(cssRule(hig, ".pg-page > *")).toMatch(/margin-block:\s*0/);

    for (const sel of [".pg-head", ".pg-stats", ".pg-card"]) {
      const body = cssRule(hig, sel);
      expect(body, sel).not.toMatch(
        /(?:^|;)\s*(?:margin-left|margin-right|margin-inline)\s*:/,
      );
    }

    for (const [name, src] of tabUsers()) {
      const css = stripComments(styleOf(src));
      for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        const sel = m[1].trim();
        if (!/(?:tabs?|subnav)\b/i.test(sel)) continue;
        expect(m[2], `${name} ${sel}`).not.toMatch(
          /(?:^|;)\s*(?:margin-left|margin-right|margin-inline|padding-left|padding-right|padding-inline|width)\s*:/,
        );
        expect(m[2], `${name} ${sel}`).not.toMatch(/justify-content:\s*center/);
      }
    }
  });

  it("tabs frame aligns to content left edge", () => {
    const tabs = cssRule(stripComments(styleOf(pageTabs)), ".pg-tabs");
    expect(tabs).toMatch(/display:\s*inline-flex\s*;/);
    expect(tabs).toMatch(/align-self:\s*flex-start\s*;/);
    expect(tabs).not.toMatch(
      /(?:^|;)\s*(?:width|margin-left|margin-right|padding-left|padding-right|margin-inline|padding-inline)\s*:/,
    );

    const sub = cssRule(stripComments(styleOf(pageSubnav)), ".pg-subnav");
    expect(sub).toMatch(/display:\s*inline-flex\s*;/);
    expect(sub).toMatch(/align-self:\s*flex-start\s*;/);
    expect(sub).not.toMatch(
      /(?:^|;)\s*(?:width|margin-left|margin-right|padding-left|padding-right|margin-inline|padding-inline)\s*:/,
    );

    const users = tabUsers();
    expect(users.length).toBeGreaterThanOrEqual(7);
    for (const [name, src] of users) {
      expect(src, name).toMatch(/class="pg-page\b/);
      const css = stripComments(styleOf(src));
      for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        const sel = m[1].trim();
        if (!/(?:tabs?|subnav)\b/i.test(sel)) continue;
        expect(m[2], `${name} ${sel}`).not.toMatch(
          /(?:^|;)\s*(?:width|margin-left|margin-right|padding-left|padding-right|margin-inline|padding-inline)\s*:/,
        );
        expect(m[2], `${name} ${sel}`).not.toMatch(/justify-content:\s*center/);
        expect(m[2], `${name} ${sel}`).not.toMatch(
          /(?:^|;)\s*(?:border|border-left|border-right)\s*:/,
        );
      }
    }
  });

  it("setting rows share separator spacing and switch keeps width", () => {
    const css = stripComments(styleOf(config));
    const row = cssRule(css, ".cfg-page :deep(.n-form-item)");
    expect(row).toMatch(/margin-bottom:\s*0\s*;/);
    expect(row).toMatch(/padding:\s*18px 0\s*;/);
    expect(row).toMatch(
      /border-bottom:\s*1px solid var\(--v0-line2, #f1f4f8\)\s*;/,
    );
    expect(cssRule(css, ".cfg-page :deep(.n-form-item:last-child)")).toMatch(
      /border-bottom:\s*none\s*;/,
    );

    for (const [name, src] of Object.entries(configComponents)) {
      expect(
        stripComments(styleOf(src)),
        `${name} overrides .n-form-item`,
      ).not.toMatch(/\.n-form-item\b/);
    }

    const mdns = stripComments(styleOf(mdnsCard));
    const switchRow = cssRule(mdns, ".mdns-switch-row");
    expect(switchRow).toMatch(/padding:\s*18px 0\s*;/);
    expect(switchRow).toMatch(
      /border-bottom:\s*1px solid var\(--v0-line2, #f1f4f8\)\s*;/,
    );
    expect(switchRow).not.toMatch(/border-top\s*:/);
    expect(cssRule(mdns, ".mdns-switch-row > :deep(.n-switch)")).toMatch(
      /flex:\s*0 0 auto\s*;/,
    );
    const text = cssRule(mdns, ".mdns-switch-text");
    expect(text).toMatch(/flex:\s*1 1 auto\s*;/);
    expect(text).toMatch(/min-width:\s*0\s*;/);
  });

  it("config cards use twelve-column spans", () => {
    const css = stripComments(styleOf(config));
    const grid = cssRule(css, ".cfg-grid");
    expect(grid).toMatch(/display:\s*grid\s*;/);
    expect(grid).toMatch(
      /grid-template-columns:\s*repeat\(12, minmax\(0, 1fr\)\)\s*;/,
    );
    expect(grid).toMatch(/gap:\s*20px\s*;/);
    expect(grid).not.toMatch(/repeat\(2\b/);
    expect(css).not.toContain("566px");

    expect(cssRule(css, ".cfg-5")).toMatch(/grid-column:\s*span 5\s*;/);
    expect(cssRule(css, ".cfg-6")).toMatch(/grid-column:\s*span 6\s*;/);
    expect(cssRule(css, ".cfg-7")).toMatch(/grid-column:\s*span 7\s*;/);
    expect(cssRule(css, ".cfg-12")).toMatch(/grid-column:\s*1 \/ -1\s*;/);
    expect(
      cssRule(css, ".cfg-grid > :deep(.cfg-backdrop:has(.bd-solid))"),
    ).toMatch(/grid-column:\s*span 7\s*;/);

    const tpl = config.slice(0, config.indexOf("<style"));
    for (const cls of ["cfg-5", "cfg-6", "cfg-7", "cfg-12"]) {
      expect(tpl, `template uses ${cls}`).toContain(`class="${cls}`);
    }

    expect(css).toMatch(
      /@media \(max-width: 1199px\)\s*\{[\s\S]*?\.cfg-5,\s*\.cfg-7,[\s\S]*?grid-column:\s*span 6\s*;/,
    );
    expect(css).toMatch(
      /@media \(max-width: 999px\)\s*\{[\s\S]*?\.cfg-grid\s*\{[^}]*grid-template-columns:\s*minmax\(0, 1fr\)\s*;/,
    );
  });

  it("card rows align to top with natural heights", () => {
    const css = stripComments(styleOf(config));
    const grid = cssRule(css, ".cfg-grid");
    expect(grid).toMatch(/align-items:\s*start\s*;/);
    expect(grid).not.toMatch(/align-items:\s*stretch\s*;/);
    expect(cssRule(css, ".cfg-grid > :deep(.n-card)")).toMatch(
      /height:\s*auto\s*;/,
    );
  });
});
