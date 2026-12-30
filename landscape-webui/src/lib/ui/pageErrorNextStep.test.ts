/**
 * U1-F3 判据的机核：`docs/design/audit-2026-12-31-u1/README.md` §1.3「C3 异常态给下一步」。
 *
 * 判法（限页面级取数失败，不含表单提交 / 单个目标诊断）：
 *   页面模板中以取数错误变量
 *   `loadError / load_error / requestError / historyError / recordsError / sqmError`
 *   为条件的错误块，块内必须有可点控件（`<button>` / `<router-link>` / `RouterLink` / `<n-button>`）。
 *   - Links / Rules 的读失败走 `ListTable` 空态：空态动作必须是 `common.retry` 并调用本页刷新；
 *   - 表内计数锁死 18 页预期错误块数（共 21 块）；块增删、丢按钮或改条件都会红。
 */
import { describe, expect, it } from "vitest";

const VIEWS = import.meta.glob("/src/views/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** 18 页（与 audit.py 的 PAGES 同一批）；值是取数错误块总数（= 带可点下一步数）。 */
const PAGES: Record<string, number> = {
  "/src/views/Overview.vue": 1,
  "/src/views/Links.vue": 0,
  "/src/views/LinkDetail.vue": 1,
  "/src/views/LinkQuality.vue": 3,
  "/src/views/LinkSettings.vue": 1,
  "/src/views/NetSettings.vue": 2,
  "/src/views/WanQuality.vue": 3,
  "/src/views/WanFailover.vue": 1,
  "/src/views/Speedtest.vue": 1,
  "/src/views/Topology.vue": 1,
  "/src/views/RuleChain.vue": 1,
  "/src/views/Rules.vue": 0,
  "/src/views/Guard.vue": 1,
  "/src/views/Capture.vue": 1,
  "/src/views/WifiGuestAp.vue": 1,
  "/src/views/GuestNetwork.vue": 1,
  "/src/views/Config.vue": 1,
  "/src/views/Gateway.vue": 1,
};

const ERROR_TOKENS =
  /\b(?:loadError|load_error|requestError|historyError|recordsError|sqmError)\b/;
const ACTION_RE = /<button\b|<router-link\b|<RouterLink\b|<n-button\b/;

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

/** 从 start（指向 `<tag`）起取配平的同类元素块（支持同名嵌套与自闭合）。 */
function elementAt(src: string, start: number, tag: string): string {
  const openEnd = tagEnd(src, start);
  const openTag = src.slice(start, openEnd);
  if (openTag.trimEnd().endsWith("/>")) return openTag;
  const safe = tag.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(`<(/?)${safe}\\b`, "g");
  let i = start;
  let depth = 0;
  while (i < src.length) {
    re.lastIndex = i;
    const m = re.exec(src);
    if (!m) return src.slice(start);
    const e = tagEnd(src, m.index);
    const ot = src.slice(m.index, e);
    if (m[1] === "/") {
      depth -= 1;
      i = e;
      if (depth === 0) return src.slice(start, i);
      continue;
    }
    if (ot.trimEnd().endsWith("/>")) {
      i = e;
      continue;
    }
    depth += 1;
    i = e;
  }
  return src.slice(start);
}

interface ErrorBlock {
  tag: string;
  cond: string;
  snip: string;
}

function errorBlocks(tpl: string): ErrorBlock[] {
  const out: ErrorBlock[] = [];
  const re = /<([A-Za-z][\w-]*)\b/g;
  for (const m of tpl.matchAll(re)) {
    const tag = m[1];
    const i = m.index ?? 0;
    const openTag = tpl.slice(i, tagEnd(tpl, i));
    const cm = /\bv-(?:if|else-if)="([^"]*)"/.exec(openTag);
    if (!cm || !ERROR_TOKENS.test(cm[1])) continue;
    out.push({ tag, cond: cm[1], snip: elementAt(tpl, i, tag) });
  }
  return out;
}

function hasNextStep(snip: string): boolean {
  return ACTION_RE.test(snip);
}

function audit(tpl: string): { total: number; action: number } {
  const bs = errorBlocks(tpl);
  return {
    total: bs.length,
    action: bs.filter((b) => hasNextStep(b.snip)).length,
  };
}

function linksRetryOk(raw: string): boolean {
  return (
    raw.includes(':empty-to="linksOk ? \'/net-settings\' : \'\'"') &&
    raw.includes("t('common.retry')") &&
    raw.includes(':empty-clickable="!linksOk"') &&
    raw.includes('@empty-action="refresh"') &&
    raw.includes('linksOk.value = links.status === "fulfilled"')
  );
}

function rulesRetryOk(raw: string): boolean {
  const tpl = templateOf(raw);
  return (
    tpl.includes(":empty-label=\"empty_action_label\"") &&
    tpl.includes("empty-clickable") &&
    tpl.includes('@empty-action="empty_action"') &&
    raw.includes('if (error.value) return t("common.retry");') &&
    raw.includes("if (error.value) {\n    void refresh();")
  );
}

describe("U1-F3 异常态给下一步", () => {
  for (const [file, want] of Object.entries(PAGES)) {
    it(`${file} 取数错误块 ${want} 个且全部带可点下一步`, () => {
      const raw = VIEWS[file];
      expect(typeof raw, `登记的文件不存在：${file}`).toBe("string");
      const r = audit(templateOf(raw));
      expect(r.total).toBe(want);
      expect(r.action, `${file} 存在无下一步的取数错误块`).toBe(r.total);
    });
  }

  it("Links：读失败态由 ListTable 空态内联重试承接", () => {
    const raw = VIEWS["/src/views/Links.vue"];
    expect(linksRetryOk(raw)).toBe(true);
  });

  it("Rules：读失败态由 ListTable 空态内联重试承接", () => {
    const raw = VIEWS["/src/views/Rules.vue"];
    expect(rulesRetryOk(raw)).toBe(true);
  });

  it("回放：抹掉 LinkQuality 错误块里的重试按钮即红", () => {
    const tpl = templateOf(VIEWS["/src/views/LinkQuality.vue"]);
    const before = audit(tpl);
    expect(before.total).toBe(3);
    expect(before.action).toBe(3);
    const broken = tpl.replace(
      '<button type="button" class="list-act" @click="load()">',
      "<span>",
    );
    expect(audit(broken).action).toBe(before.action - 1);
  });

  it("回放：抹掉 Overview 页级异常态里的重试按钮即红", () => {
    const tpl = templateOf(VIEWS["/src/views/Overview.vue"]);
    const before = audit(tpl);
    expect(before.total).toBe(1);
    expect(before.action).toBe(1);
    const broken = tpl.replace(
      /<button[\s\S]*?common\.retry[\s\S]*?<\/button>/,
      "",
    );
    expect(audit(broken).action).toBe(0);
  });

  it("回放：抹掉 Topology 页级异常态里的重试按钮即红", () => {
    const tpl = templateOf(VIEWS["/src/views/Topology.vue"]);
    const before = audit(tpl);
    expect(before.total).toBe(1);
    expect(before.action).toBe(1);
    const broken = tpl.replace(
      /<button[\s\S]*?common\.retry[\s\S]*?<\/button>/,
      "",
    );
    expect(audit(broken).action).toBe(0);
  });

  it("回放：抹掉 NetSettings 的 sqmError 重试按钮即红", () => {
    const tpl = templateOf(VIEWS["/src/views/NetSettings.vue"]);
    const before = audit(tpl);
    expect(before.total).toBe(2);
    expect(before.action).toBe(2);
    const broken = tpl.replace(
      '<button type="button" class="list-act" @click="loadSqm()">',
      "<span>",
    );
    expect(audit(broken).action).toBe(1);
  });

  it("回放：抹掉 Links 的 empty-clickable 即红", () => {
    const raw = VIEWS["/src/views/Links.vue"];
    expect(linksRetryOk(raw)).toBe(true);
    expect(linksRetryOk(raw.replace(':empty-clickable="!linksOk"', ""))).toBe(
      false,
    );
  });

  it("回放：Rules 的失败态文案退回非重试即红", () => {
    const raw = VIEWS["/src/views/Rules.vue"];
    expect(rulesRetryOk(raw)).toBe(true);
    expect(
      rulesRetryOk(
        raw.replace(
          'if (error.value) return t("common.retry");',
          'if (error.value) return t("common.clear_filters");',
        ),
      ),
    ).toBe(false);
  });
});
