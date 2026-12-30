/**
 * U3 判据的机核：专业概念页的「可视锚点」。
 *
 * 每页概念锚点必须具备四段固定内容（是什么 / 在哪一层 / 影响谁 / 当前生效值），
 * 当前生效值必须是动态绑定且允许未知态；并用至少两节点的路径条标出所在层。
 * 另锁 ≤760 单列回落与横向溢出约束，并锁首个样板页 RuleChain 的接线。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/components/common/ConceptAnchor.vue",
    "/src/views/RuleChain.vue",
    "/src/i18n/zh/common.ts",
    "/src/i18n/en/common.ts",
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

describe("U3 概念锚点组件与样板页", () => {
  it("A1 共享组件带固定入口，且四段齐全", () => {
    const component = src("/src/components/common/ConceptAnchor.vue");
    const tpl = templateOf(component);
    expect(tpl).toContain('data-testid="concept-anchor"');
    expect(tpl).toContain('role="note"');

    const props = component.slice(
      component.indexOf("defineProps<{"),
      component.indexOf("}>();"),
    );
    for (const name of ["what", "layer", "impact", "effective", "steps"]) {
      expect(props).toContain(`${name}`);
    }
    for (const binding of [
      "{{ what }}",
      "{{ layer }}",
      "{{ impact }}",
      "{{ effective }}",
    ]) {
      expect(tpl).toContain(binding);
    }
    for (const label of ["what", "layer", "impact", "effective"]) {
      expect(tpl).toContain(`common.concept_anchor.${label}`);
    }
  });

  it("A2 路径条按步骤渲染，节点之间带连接符，可标当前节点", () => {
    const tpl = templateOf(src("/src/components/common/ConceptAnchor.vue"));
    expect(tpl).toMatch(/v-if="steps\.length"/);
    expect(tpl).toMatch(/v-for="\(step, index\) in steps"/);
    expect(tpl).toContain("step.label");
    expect(tpl).toContain("data-active=\"step.active ? 'true' : undefined\"");
    expect(tpl).toMatch(/v-if="index < steps\.length - 1"/);
    expect(tpl).toContain("→");
  });

  it("A3 RuleChain 接入锚点，当前生效值动态绑定且包含未知态", () => {
    const page = src("/src/views/RuleChain.vue");
    const tpl = templateOf(page);
    expect(page).toContain(
      'import ConceptAnchor from "@/components/common/ConceptAnchor.vue";',
    );
    expect(tpl).toMatch(/<ConceptAnchor\b/);
    expect(tpl).toContain(":what=\"t('rule_chain.anchor_what')\"");
    expect(tpl).toContain(":layer=\"t('rule_chain.anchor_layer')\"");
    expect(tpl).toContain(":impact=\"t('rule_chain.anchor_impact')\"");
    expect(tpl).toContain(':effective="anchor_effective"');
    expect(tpl).toContain(':steps="anchor_steps"');

    expect(page).toContain("const anchor_effective = computed(");
    expect(page).toContain("rule_chain.anchor_effective_loading");
    expect(page).toContain("rule_chain.anchor_effective_traced");
    expect(page).toContain("rule_chain.anchor_effective_unknown");
    expect(page).toContain("rule_chain.anchor_effective_idle");
    expect(page).toContain("context_loaded.value");
    expect(page).toContain("result.value.stages.length");
  });

  it("A4 RuleChain 路径条至少两个节点，出向六段、入向两段", () => {
    const page = src("/src/views/RuleChain.vue");
    expect(page).toContain("const anchor_steps = computed(");
    expect(page).toContain('form.direction === "wan_to_lan"');
    expect(page).toContain('? ["firewall", "nat"]');
    expect(page).toContain(
      ': ["flow", "egress", "firewall", "nat", "dns", "proxy"]',
    );
    expect(page).toContain(
      "stages.map((stage) => ({ label: stageLabel(stage) }))",
    );
  });

  it("A5 响应式：≤760 单列，路径条折行不横向溢出", () => {
    const style = src("/src/components/common/ConceptAnchor.vue");
    expect(style).toMatch(/@media \(max-width: 760px\)/);
    expect(style).toContain("grid-template-columns: minmax(0, 1fr);");
    expect(style).toMatch(/flex-wrap:\s*wrap/);
    expect(style).toMatch(/min-width:\s*0/);
    expect(style).toMatch(/overflow-wrap:\s*anywhere/);
  });

  it("A6 中英文词条键位一致，四段标签与生效值各态齐全", () => {
    const key_set = (raw: string, prefix: string) =>
      [...raw.matchAll(new RegExp(`\\b${prefix}_[a-z_]+:`, "g"))]
        .map((m) => m[0].replace(":", ""))
        .sort();

    for (const page of ["common", "rule_chain"]) {
      const zh = src(`/src/i18n/zh/${page}.ts`);
      const en = src(`/src/i18n/en/${page}.ts`);
      const prefix = page === "common" ? "concept_anchor" : "anchor";
      const zh_keys = key_set(
        zh.slice(
          zh.indexOf(page === "common" ? "concept_anchor:" : "anchor_what:"),
        ),
        prefix,
      );
      const en_keys = key_set(
        en.slice(
          en.indexOf(page === "common" ? "concept_anchor:" : "anchor_what:"),
        ),
        prefix,
      );
      expect(zh_keys).toEqual(en_keys);
    }

    const zh_common = src("/src/i18n/zh/common.ts");
    const en_common = src("/src/i18n/en/common.ts");
    expect(zh_common).toContain("concept_anchor:");
    expect(en_common).toContain("concept_anchor:");

    const zh_rc = src("/src/i18n/zh/rule_chain.ts");
    const en_rc = src("/src/i18n/en/rule_chain.ts");
    for (const key of [
      "anchor_what:",
      "anchor_layer:",
      "anchor_impact:",
      "anchor_effective_loading:",
      "anchor_effective_unknown:",
      "anchor_effective_idle:",
      "anchor_effective_traced:",
    ]) {
      expect(zh_rc).toContain(key);
      expect(en_rc).toContain(key);
    }
  });
});
