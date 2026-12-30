/**
 * U1-F1 判据的机核：`docs/design/audit-2026-12-31-u1/README.md` §1.1「C1 首屏唯一主行动」。
 *
 * 判法：页面模板第一个内容块（统一 `pg-head`，概览是 `.ov-bar`）里可见的
 * `type="primary"` 恰好 1 个。两条限定照 §1.1：
 *   - `n-popover` / `n-modal` / `n-drawer` 里的按钮默认不可见，不算（Gateway）；
 *   - 同一层 `v-if` / `v-else` 互斥的一对 primary 算 1（Guard）。
 *
 * 判据自身会错的地方（改判据的人先看这段）：
 *   - 只数 `type="primary"` 字面量；`:type="..."` 动态类型数不到，所以主行动必须写成
 *     字面量 `type="primary"`（本仓约定，改动态类型等于把主行动从判据里藏掉）。
 *   - 只读第一个 `pg-head` / `ov-bar` 块；块改名或挪走、页面文件改名都红——
 *     红的是「表过期」，先改表再谈页面。
 *   - `Config.vue` 登记为 0 是判过「不作」的豁免，不是漏做：`CONTROLS.md` 规则 19，
 *     `/config` 20 张卡各自独立保存、后端 20 个独立接口，页头不收一条假的「保存全部」。
 */
import { describe, expect, it } from "vitest";

const VIEWS = import.meta.glob("/src/views/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

interface Entry {
  /** 页面文件（`/src/views/...`）。 */
  file: string;
  /** head 块内「可见 primary」应有个数。 */
  expect: number;
  /** 非 1 的限定/豁免说明。 */
  note?: string;
}

/** 与 `docs/design/audit-2026-12-31-u1/audit.py` 的 PAGES 同一批 18 页。 */
const PAGES: Entry[] = [
  { file: "/src/views/Overview.vue", expect: 1 },
  { file: "/src/views/Links.vue", expect: 1 },
  { file: "/src/views/LinkDetail.vue", expect: 1 },
  { file: "/src/views/LinkQuality.vue", expect: 1 },
  { file: "/src/views/LinkSettings.vue", expect: 1 },
  { file: "/src/views/NetSettings.vue", expect: 1 },
  { file: "/src/views/WanQuality.vue", expect: 1 },
  { file: "/src/views/WanFailover.vue", expect: 1 },
  { file: "/src/views/Speedtest.vue", expect: 1 },
  { file: "/src/views/Topology.vue", expect: 1 },
  { file: "/src/views/RuleChain.vue", expect: 1 },
  { file: "/src/views/Rules.vue", expect: 1 },
  { file: "/src/views/Guard.vue", expect: 1, note: "v-if/v-else 互斥对算 1" },
  { file: "/src/views/Capture.vue", expect: 1 },
  { file: "/src/views/WifiGuestAp.vue", expect: 1 },
  { file: "/src/views/GuestNetwork.vue", expect: 1 },
  {
    file: "/src/views/Gateway.vue",
    expect: 1,
    note: "设置 n-popover 内的不计",
  },
  {
    file: "/src/views/Config.vue",
    expect: 0,
    note: "判不作：CONTROLS.md 规则 19，多段设置页不做页级主行动",
  },
];

/** 从 `<` 起读到配对的 `>`（跳过引号里的 `>`）。 */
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

/** 从 `start`（指向 `<div`）起取配平的 div 块。 */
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

/** 页面模板第一个 `pg-head` / `ov-bar` 块；找不到返回空串。 */
function headBlock(tpl: string): string {
  const m = /<div\b[^>]*class="(?:pg-head[^"]*|ov-bar)"[^>]*>/.exec(tpl);
  return m ? balancedDiv(tpl, m.index) : "";
}

/** 去掉默认不可见的浮层子树（`n-popover` / `n-modal` / `n-drawer`）。 */
function stripLayers(head: string): string {
  let out = head;
  for (const tag of ["n-popover", "n-modal", "n-drawer"]) {
    const re = new RegExp(`<${tag}\\b`, "i");
    let m = re.exec(out);
    while (m) {
      const openEnd = tagEnd(out, m.index);
      const close = `</${tag}>`;
      const closeAt = out.toLowerCase().indexOf(close, openEnd);
      const end = closeAt === -1 ? openEnd : closeAt + close.length;
      out = out.slice(0, m.index) + out.slice(end);
      m = re.exec(out);
    }
  }
  return out;
}

/** 片段里所有起始标签文本（跳过闭合标签与注释）。 */
function openingTags(src: string): string[] {
  const tags: string[] = [];
  let i = 0;
  while (i < src.length) {
    const lt = src.indexOf("<", i);
    if (lt === -1) break;
    if (src.startsWith("<!--", lt)) {
      const end = src.indexOf("-->", lt);
      i = end === -1 ? src.length : end + 3;
      continue;
    }
    if (src[lt + 1] === "/" || src[lt + 1] === "!") {
      i = lt + 2;
      continue;
    }
    const e = tagEnd(src, lt);
    tags.push(src.slice(lt, e));
    i = e;
  }
  return tags;
}

/** head 块内可见的 `type="primary"` 个数；v-if / v-else 互斥对算 1。 */
function visiblePrimary(head: string): number {
  const prim = openingTags(stripLayers(head)).filter((tag) =>
    /\btype="primary"/.test(tag),
  );
  const vElse = prim.filter((tag) => /\bv-else(?=[\s>])/.test(tag)).length;
  const vIf = prim.filter((tag) => /\bv-if="/.test(tag)).length;
  return prim.length - Math.min(vIf, vElse);
}

describe("U1-F1 首屏唯一主行动", () => {
  for (const p of PAGES) {
    const title = `${p.file} 页头可见 primary = ${p.expect}${p.note ? `（${p.note}）` : ""}`;
    it(title, () => {
      const raw = VIEWS[p.file];
      expect(typeof raw, `登记的文件不存在：${p.file}`).toBe("string");
      const head = headBlock(templateOf(raw));
      expect(
        head.length,
        `${p.file} 找不到 pg-head / ov-bar 块`,
      ).toBeGreaterThan(0);
      expect(visiblePrimary(head)).toBe(p.expect);
    });
  }

  it("回放：抹掉 Links 页头 primary 即红", () => {
    const head = headBlock(templateOf(VIEWS["/src/views/Links.vue"]));
    expect(visiblePrimary(head)).toBe(1);
    const broken = head.replace('type="primary"', 'type="secondary"');
    expect(visiblePrimary(broken)).toBe(0);
  });

  it("回放：popover 内的 primary 不计；v-if/v-else 互斥对算 1", () => {
    const pop = `<div class="pg-head"><n-popover><n-button type="primary">保存</n-button></n-popover><n-button type="primary">新建</n-button></div>`;
    expect(visiblePrimary(pop)).toBe(1);
    const pair = `<div class="pg-head"><NButton v-if="ok" type="primary">保存</NButton><NButton v-else type="primary">安装</NButton></div>`;
    expect(visiblePrimary(pair)).toBe(1);
    const two = `<div class="pg-head"><n-button type="primary">A</n-button><n-button type="primary">B</n-button></div>`;
    expect(visiblePrimary(two)).toBe(2);
  });
});
