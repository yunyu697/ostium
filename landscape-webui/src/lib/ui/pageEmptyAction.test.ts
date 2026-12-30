/**
 * U1-F2 判据的机核：`docs/design/audit-2026-12-31-u1/README.md` §2「C2 空态给动作」。
 *
 * 判法：页面模板与概览组件模板里的每一块块级空态都必须带一个可点控件。
 *   - `OverviewEmpty`：带 `to=` 且带 `label`；
 *   - `n-empty`：带 `#extra` 或 `@click`；
 *   - `ListTable`：带 `empty-label`，且带 `empty-to` 或 `empty-clickable`；
 *   - 其它空态块（类名在 DIVSET 里）：块内有 `<button` / `<router-link` / `RouterLink` / `@click`。
 *
 * 与 `docs/design/audit-2026-12-31-u1/audit.py` 同一套判据、同一批文件；
 * 表内计数锁死 36/36 与 15/15，空态块增删、改名或丢动作都会红。
 */
import { describe, expect, it } from "vitest";

const VIEWS = import.meta.glob("/src/views/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const OVERVIEW = import.meta.glob("/src/components/overview/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** 与 audit.py 的 PAGES 同一批 18 页；值是块级空态总数（= 带动作数）。 */
const PAGES: Record<string, number> = {
  "/src/views/Overview.vue": 0,
  "/src/views/Links.vue": 1,
  "/src/views/LinkDetail.vue": 3,
  "/src/views/LinkQuality.vue": 4,
  "/src/views/LinkSettings.vue": 3,
  "/src/views/NetSettings.vue": 3,
  "/src/views/WanQuality.vue": 5,
  "/src/views/WanFailover.vue": 2,
  "/src/views/Speedtest.vue": 4,
  "/src/views/Topology.vue": 1,
  "/src/views/RuleChain.vue": 1,
  "/src/views/Rules.vue": 1,
  "/src/views/Guard.vue": 3,
  "/src/views/Capture.vue": 1,
  "/src/views/WifiGuestAp.vue": 1,
  "/src/views/GuestNetwork.vue": 1,
  "/src/views/Config.vue": 0,
  "/src/views/Gateway.vue": 2,
};

/** 概览组件各文件的块级空态总数（= 带动作数）。 */
const OVERVIEW_COUNTS: Record<string, number> = {
  "/src/components/overview/BandwidthChart.vue": 1,
  "/src/components/overview/DeviceVitalsCard.vue": 1,
  "/src/components/overview/OverviewAppsCard.vue": 1,
  "/src/components/overview/OverviewChangesCard.vue": 1,
  "/src/components/overview/OverviewClientsCard.vue": 1,
  "/src/components/overview/OverviewEgressCard.vue": 1,
  "/src/components/overview/OverviewEmpty.vue": 0,
  "/src/components/overview/OverviewIssuesCard.vue": 2,
  "/src/components/overview/OverviewSplitCard.vue": 1,
  "/src/components/overview/OverviewStats.vue": 0,
  "/src/components/overview/PowerHealthSummary.vue": 0,
  "/src/components/overview/RecentEvents.vue": 1,
  "/src/components/overview/ScopeTopology.vue": 0,
  "/src/components/overview/ServicesHealth.vue": 4,
  "/src/components/overview/TopTalkers.vue": 1,
};

/** 块级空态类名记号，与 audit.py 的 DIVSET 同步。 */
const DIVSET = new Set([
  "ov-lc-empty",
  "ov-eg-empty",
  "lq-empty-plot",
  "lq-seg__empty",
  "ld-health__empty",
  "wq-chart__empty",
  "wq-seg__empty",
  "wq-rec-empty",
  "wf-empty",
  "spt-empty",
  "pg-sel__empty",
  "list-empty",
  "add-empty",
  "ov-empty",
  "ls-empty",
  "wf-events-empty",
  "gd-logs-empty",
]);

/** i 指向 `<`；返回到配对 `>` 之后的下标（跳过引号里的 `>`）。 */
function tagEnd(src: string, i: number): number {
  let q = "";
  while (i < src.length) {
    const c = src[i];
    if (q) {
      if (c === q) q = "";
    } else if (c === '"' || c === "'") {
      q = c;
    } else if (c === ">") {
      return i + 1;
    }
    i += 1;
  }
  return src.length;
}

function templateOf(raw: string): string {
  const a = raw.indexOf("<template>");
  const b = raw.lastIndexOf("</template>");
  return a === -1 || b === -1 ? "" : raw.slice(a, b);
}

/** 从 start（指向 `<div`）起取配平的 div 块。 */
function balancedDiv(src: string, start: number): string {
  const re = /<(\/?)div\b/g;
  let i = start;
  let depth = 0;
  while (i < src.length) {
    re.lastIndex = i;
    const m = re.exec(src);
    if (!m) break;
    const e = tagEnd(src, m.index);
    const open = src.slice(m.index, e);
    if (m[1] === "/") {
      depth -= 1;
      i = e;
      if (depth === 0) return src.slice(start, i);
      continue;
    }
    if (open.trimEnd().endsWith("/>")) {
      if (depth === 0) return src.slice(start, e);
      i = e;
      continue;
    }
    depth += 1;
    i = e;
  }
  return src.slice(start);
}

function elementAt(tpl: string, i: number, tag: string): string {
  const e = tagEnd(tpl, i);
  const openTag = tpl.slice(i, e);
  if (tag !== "div") {
    if (openTag.trimEnd().endsWith("/>")) return openTag;
    const j = tpl.indexOf(`</${tag}>`, e);
    return tpl.slice(i, j === -1 ? e : j + tag.length + 3);
  }
  if (openTag.trimEnd().endsWith("/>")) return openTag;
  return balancedDiv(tpl, i);
}

interface Block {
  kind: string;
  snip: string;
}

function blocks(tpl: string): Block[] {
  const out: Block[] = [];
  for (const m of tpl.matchAll(/<OverviewEmpty\b/g)) {
    out.push({
      kind: "OverviewEmpty",
      snip: elementAt(tpl, m.index ?? 0, "OverviewEmpty"),
    });
  }
  for (const m of tpl.matchAll(/<n-empty\b/g)) {
    out.push({
      kind: "n-empty",
      snip: elementAt(tpl, m.index ?? 0, "n-empty"),
    });
  }
  for (const m of tpl.matchAll(/<ListTable\b/g)) {
    const i = m.index ?? 0;
    const tag = tpl.slice(i, tagEnd(tpl, i));
    if (tag.includes("empty-title")) {
      out.push({ kind: "ListTable", snip: elementAt(tpl, i, "ListTable") });
    }
  }
  const re = /<([A-Za-z][\w-]*)\b/g;
  for (const m of tpl.matchAll(re)) {
    const tag = m[1];
    if (tag === "OverviewEmpty" || tag === "n-empty" || tag === "ListTable") {
      continue;
    }
    const i = m.index ?? 0;
    const openTag = tpl.slice(i, tagEnd(tpl, i));
    const cm = /(?<!:)class="([^"]*)"/.exec(openTag);
    if (!cm) continue;
    const base = cm[1].split(/\s+/)[0];
    if (!DIVSET.has(base)) continue;
    out.push({ kind: `block:${base}`, snip: elementAt(tpl, i, tag) });
  }
  return out;
}

function hasAction(kind: string, snip: string): boolean {
  if (kind === "OverviewEmpty")
    return snip.includes("to=") && snip.includes("label");
  if (kind === "n-empty")
    return snip.includes("#extra") || snip.includes("@click");
  if (kind === "ListTable") {
    return (
      snip.includes("empty-label") &&
      (snip.includes("empty-to") || snip.includes("empty-clickable"))
    );
  }
  return /<button|<router-link|RouterLink|@click/.test(snip);
}

function audit(tpl: string): { total: number; action: number } {
  const bs = blocks(tpl);
  return {
    total: bs.length,
    action: bs.filter((b) => hasAction(b.kind, b.snip)).length,
  };
}

describe("U1-F2 空态给动作", () => {
  for (const [file, want] of Object.entries(PAGES)) {
    it(`${file} 空态块 ${want} 个且全部带动作`, () => {
      const raw = VIEWS[file];
      expect(typeof raw, `登记的文件不存在：${file}`).toBe("string");
      const r = audit(templateOf(raw));
      expect(r.total).toBe(want);
      expect(r.action, `${file} 存在无动作空态块`).toBe(r.total);
    });
  }

  for (const [file, want] of Object.entries(OVERVIEW_COUNTS)) {
    it(`${file} 空态块 ${want} 个且全部带动作`, () => {
      const raw = OVERVIEW[file];
      expect(typeof raw, `登记的文件不存在：${file}`).toBe("string");
      const r = audit(templateOf(raw));
      expect(r.total).toBe(want);
      expect(r.action, `${file} 存在无动作空态块`).toBe(r.total);
    });
  }

  it("概览组件没有未登记的文件，且总数锁死 15", () => {
    expect(Object.keys(OVERVIEW).sort()).toEqual(
      Object.keys(OVERVIEW_COUNTS).sort(),
    );
    const total = Object.values(OVERVIEW_COUNTS).reduce((a, b) => a + b, 0);
    expect(total).toBe(15);
  });

  it("回放：抹掉 Links 的 empty-label 即红", () => {
    const tpl = templateOf(VIEWS["/src/views/Links.vue"]);
    expect(audit(tpl).action).toBe(audit(tpl).total);
    const broken = tpl.replace(/:empty-label="[^"]*"/, "");
    expect(audit(broken).action).toBe(audit(tpl).total - 1);
  });

  it("回放：抹掉 GuestNetwork 的 #extra 即红", () => {
    const tpl = templateOf(VIEWS["/src/views/GuestNetwork.vue"]);
    expect(audit(tpl).action).toBe(1);
    const broken = tpl.replace(/<template #extra>[\s\S]*?<\/template>/, "");
    expect(audit(broken).action).toBe(0);
  });

  it("回放：抹掉 NetSettings 的 empty-clickable 即红", () => {
    const tpl = templateOf(VIEWS["/src/views/NetSettings.vue"]);
    expect(audit(tpl).action).toBe(3);
    const broken = tpl.replace(/\s*empty-clickable\b/, "");
    expect(audit(broken).action).toBe(2);
  });

  it("回放：抹掉 OverviewAppsCard 的 router-link 即红", () => {
    const tpl = templateOf(
      OVERVIEW["/src/components/overview/OverviewAppsCard.vue"],
    );
    expect(audit(tpl).action).toBe(1);
    const broken = tpl.replace(/<router-link[\s\S]*?<\/router-link>/, "");
    expect(audit(broken).action).toBe(0);
  });
});
