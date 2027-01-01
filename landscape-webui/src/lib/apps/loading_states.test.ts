import { describe, expect, it } from "vitest";
import routerIndex from "@/router/index.ts?raw";
import routerServiceStatus from "@/router/service_status.ts?raw";
import routerMetric from "@/router/metric.ts?raw";
import routerSelfMonitor from "@/router/self_monitor.ts?raw";
import app from "@/App.vue?raw";
import listTable from "@/components/common/ListTable.vue?raw";
import zhCommon from "@/i18n/zh/common.ts?raw";
import enCommon from "@/i18n/en/common.ts?raw";

const viewModules = import.meta.glob("/src/views/**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

function tags(source: string, name: string): string[] {
  const out: string[] = [];
  const pat = new RegExp(`<${name}(?=\\s|/|>)`, "g");
  for (const match of source.matchAll(pat)) {
    const i = match.index ?? 0;
    let j = i;
    let quote: string | null = null;
    while (j < source.length) {
      const c = source[j];
      if (quote) {
        if (c === quote) quote = null;
      } else if (c === '"' || c === "'") {
        quote = c;
      } else if (c === ">") {
        out.push(source.slice(i, j + 1));
        break;
      }
      j += 1;
    }
  }
  return out;
}

function templateOf(source: string): string {
  const i = source.lastIndexOf("<template>");
  return i >= 0 ? source.slice(i) : "";
}

const staticPages = new Set([
  "src/views/Login.vue",
  "src/views/error/NotFound.vue",
  "src/views/error/Unavailable.vue",
]);

const viewByPath = new Map(
  Object.entries(viewModules).map(([k, v]) => [k.replace(/^\//, ""), v]),
);

const routePaths = new Set<string>();
for (const raw of [
  routerIndex,
  routerServiceStatus,
  routerMetric,
  routerSelfMonitor,
]) {
  for (const m of raw.matchAll(
    /import\s+\w+\s+from\s+"@\/(views\/[^"]+\.vue)"/g,
  )) {
    routePaths.add(`src/${m[1]}`);
  }
}

describe("route page loading states", () => {
  it("every route page exposes text plus spinner or skeleton", () => {
    expect(routePaths.size).toBeGreaterThanOrEqual(55);

    const missing: string[] = [];
    for (const path of [...routePaths].sort()) {
      const source = viewByPath.get(path);
      expect(source, `view module missing: ${path}`).toBeTruthy();
      if (!source || staticPages.has(path)) continue;

      const template = templateOf(source);
      const listLoading = tags(template, "ListTable").some((tag) =>
        /(?::loading|v-bind:loading)=/.test(tag),
      );
      const spinWithText = tags(template, "n-spin").some((tag) =>
        /(?::description|description)=/.test(tag),
      );
      const skeletonWithText =
        template.includes("kh-skel") && template.includes("checking");
      if (!listLoading && !spinWithText && !skeletonWithText) {
        missing.push(path);
      }
    }
    expect(
      missing,
      `pages without loading text + spinner/skeleton: ${missing.join(", ")}`,
    ).toEqual([]);
  });

  it("shared loading indicators always render message text", () => {
    expect(zhCommon).toMatch(/loading:\s*"[^"]+"/);
    expect(enCommon).toMatch(/loading:\s*"[^"]+"/);
    expect(listTable).toContain("loading?: boolean;");
    expect(listTable).toContain('v-if="loading"');
    expect(listTable).toContain(
      '<n-spin :show="true" :description="t(\'common.loading\')" />',
    );
    expect(app).toContain('class="app-boot"');
    expect(app).toContain(":description=\"t('common.loading')\"");
    expect(app).toContain("router.isReady().finally");
  });

  it("loading flags are cleared after being raised", () => {
    const stuck: string[] = [];
    for (const path of [...routePaths].sort()) {
      const source = viewByPath.get(path);
      if (!source) continue;
      const raised = (source.match(/loading\.value\s*=\s*true/g) ?? []).length;
      const cleared = (source.match(/loading\.value\s*=\s*false/g) ?? [])
        .length;
      if (raised > 0 && cleared < raised) stuck.push(path);
      if (/const\s+loading\s*=\s*ref\(true\)/.test(source) && cleared === 0) {
        stuck.push(path);
      }
    }
    expect(stuck, `loading flags never cleared: ${stuck.join(", ")}`).toEqual(
      [],
    );
  });
});
