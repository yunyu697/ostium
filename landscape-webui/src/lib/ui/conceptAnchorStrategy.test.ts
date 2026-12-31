/**
 * U3-F4 判据的机核：策略区 6 页专业概念锚点。
 *
 * 每页必须接入 ConceptAnchor 四段（是什么 / 在哪一层 / 影响谁 / 当前生效值），
 * 生效值绑定真实读数并保留未知态；路径条至少两个节点。
 * 同时锁中英文词条键位一致，防止只在单一语言下通过。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/views/Flow.vue",
    "/src/views/FlowDetail.vue",
    "/src/views/RuleChain.vue",
    "/src/views/status/EgressScopes.vue",
    "/src/views/Wiring.vue",
    "/src/views/Rules.vue",
    "/src/i18n/zh/flow/index.ts",
    "/src/i18n/en/flow/index.ts",
    "/src/i18n/zh/rules/index.ts",
    "/src/i18n/en/rules/index.ts",
    "/src/i18n/zh/app_wiring/index.ts",
    "/src/i18n/en/app_wiring/index.ts",
    "/src/i18n/zh/wiring/index.ts",
    "/src/i18n/en/wiring/index.ts",
    "/src/i18n/zh/rule_chain.ts",
    "/src/i18n/en/rule_chain.ts",
  ],
  { query: "?raw", import: "default", eager: true },
) as Record<string, string>;

function src(path: string): string {
  const text = SOURCES[path];
  if (text === undefined) throw new Error(`missing source ${path}`);
  return text;
}

function templateOf(raw: string): string {
  const a = raw.indexOf("<template>");
  const b = raw.lastIndexOf("</template>");
  return a === -1 || b === -1 ? "" : raw.slice(a, b + "</template>".length);
}

/** 取一个定义块：到下一个顶格 `});` 或 `]);` 为止（步骤条数组式收 `]);`）。 */
function blockAfter(raw: string, header: string): string {
  const a = raw.indexOf(header);
  if (a === -1) return "";
  const rest = raw.slice(a + header.length);
  const close = /\n(\}\);|\]\);)/.exec(rest);
  return close
    ? header + rest.slice(0, close.index + close[0].length)
    : header + rest;
}

function slice_block(raw: string, start: string, end: string): string {
  const a = raw.indexOf(start);
  if (a === -1) return "";
  const b = raw.indexOf(end, a + start.length);
  return b === -1 ? raw.slice(a) : raw.slice(a, b);
}

/** 词条块：flow 一文件两页，按 page / detail 段分别核键位。 */
function blockOf(ns: string, raw: string): [string, string] {
  if (ns === "flow.page")
    return [slice_block(raw, "  page: {", "  detail: {"), "page"];
  if (ns === "flow.detail")
    return [slice_block(raw, "  detail: {", "  default_card: {"), "detail"];
  return [raw, ""];
}

const PAGES = [
  {
    file: "/src/views/Flow.vue",
    ns: "flow.page",
    what: "flow.page.anchor_what",
    layer: "flow.page.anchor_layer",
    impact: "flow.page.anchor_impact",
    requireActive: true,
    minKeys: 10,
    minSteps: 4,
  },
  {
    file: "/src/views/FlowDetail.vue",
    ns: "flow.detail",
    what: "flow.detail.anchor_what",
    layer: "flow.detail.anchor_layer",
    impact: "flow.detail.anchor_impact",
    requireActive: true,
    minKeys: 10,
    minSteps: 3,
  },
  {
    file: "/src/views/RuleChain.vue",
    ns: "rule_chain",
    what: "rule_chain.anchor_what",
    layer: "rule_chain.anchor_layer",
    impact: "rule_chain.anchor_impact",
    // 规则链解释按「本次查询走到哪一段」给路径条，没有固定当前节点；
    // 节点由本次方向决定（出向 6 段 / 入向 2 段），所以按 stage 列表 map 出来。
    requireActive: false,
    minKeys: 7,
    minSteps: 1,
    dynamicSteps: true,
  },
  {
    file: "/src/views/status/EgressScopes.vue",
    ns: "wiring",
    what: "wiring.anchor_what",
    layer: "wiring.anchor_layer",
    impact: "wiring.anchor_impact",
    requireActive: true,
    minKeys: 10,
    minSteps: 4,
  },
  {
    file: "/src/views/Wiring.vue",
    ns: "app_wiring",
    what: "app_wiring.anchor_what",
    layer: "app_wiring.anchor_layer",
    impact: "app_wiring.anchor_impact",
    requireActive: true,
    minKeys: 10,
    minSteps: 4,
  },
  {
    file: "/src/views/Rules.vue",
    ns: "rules",
    what: "rules.anchor_what",
    layer: "rules.anchor_layer",
    impact: "rules.anchor_impact",
    requireActive: true,
    minKeys: 10,
    minSteps: 4,
  },
] as const;

const I18N_FILE = (lang: string, ns: string) => {
  const top = ns.split(".")[0];
  return top === "rule_chain"
    ? `/src/i18n/${lang}/rule_chain.ts`
    : `/src/i18n/${lang}/${top}/index.ts`;
};

describe("U3-F4 策略区 6 页概念锚点", () => {
  it("6 页模板均接入 ConceptAnchor，四段绑定与路径条齐全", () => {
    for (const page of PAGES) {
      const raw = src(page.file);
      const tpl = templateOf(raw);
      expect(raw, page.file).toContain(
        'import ConceptAnchor from "@/components/common/ConceptAnchor.vue";',
      );
      expect(tpl, page.file).toMatch(/<ConceptAnchor\b/);
      expect(tpl, page.file).toContain(`:what="t('${page.what}')"`);
      expect(tpl, page.file).toContain(`:layer="t('${page.layer}')"`);
      expect(tpl, page.file).toContain(`:impact="t('${page.impact}')"`);
      expect(tpl, page.file).toContain(':effective="anchor_effective"');
      expect(tpl, page.file).toContain(':steps="anchor_steps"');
    }
  });

  it("6 页当前生效值动态计算、含未知态，且路径条至少两个节点", () => {
    for (const page of PAGES) {
      const raw = src(page.file);
      expect(raw, page.file).toContain("const anchor_effective = computed(");
      const effective = blockAfter(raw, "const anchor_effective = computed(");
      expect(effective, page.file).toMatch(/\.value/);
      expect(effective, page.file).toMatch(/anchor_(effective_)?unknown/);

      expect(raw, page.file).toContain("const anchor_steps = computed(");
      const steps = blockAfter(raw, "const anchor_steps = computed(");
      const nodes = (steps.match(/\blabel:/g) ?? []).length;
      expect(nodes, page.file).toBeGreaterThanOrEqual(page.minSteps);
      if (page.requireActive) {
        expect(steps, page.file).toContain("active: true");
      }
      if ("dynamicSteps" in page && page.dynamicSteps) {
        expect(steps, page.file).toContain(".map(");
      }
    }
  });

  it("策略区词条在 zh/en 两侧键位一致，且 6 页文案键均存在", () => {
    for (const page of PAGES) {
      const zhRaw = src(I18N_FILE("zh", page.ns));
      const enRaw = src(I18N_FILE("en", page.ns));
      const [zh, tag] = blockOf(page.ns, zhRaw);
      const [en] = blockOf(page.ns, enRaw);
      const where = `${page.ns}${tag ? `(${tag})` : ""}`;
      expect(zh.length, where).toBeGreaterThan(0);
      expect(en.length, where).toBeGreaterThan(0);

      const keys = (raw: string) =>
        [...raw.matchAll(/\banchor_[a-z_]+:/g)].map((m) => m[0]).sort();
      expect(keys(zh), where).toEqual(keys(en));
      expect(keys(zh).length, where).toBeGreaterThanOrEqual(page.minKeys);

      for (const key of [page.what, page.layer, page.impact]) {
        const leaf = `${key.split(".").pop()!}:`;
        expect(zh, `zh missing ${key}`).toContain(leaf);
        expect(en, `en missing ${key}`).toContain(leaf);
      }
    }
  });
});
