/**
 * U3-F5 判据的机核：隧道/协议 4 页专业概念锚点。
 *
 * 每页必须接入 ConceptAnchor 四段（是什么 / 在哪一层 / 影响谁 / 当前生效值），
 * 生效值绑定真实读数并保留未知态；路径条至少两个节点。
 * 同时锁中英文词条键位一致，防止只在单一语言下通过。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/views/WireGuard.vue",
    "/src/views/Frp.vue",
    "/src/views/status/RoutingForward.vue",
    "/src/views/status/Ipv6Status.vue",
    "/src/i18n/zh/wireguard/index.ts",
    "/src/i18n/en/wireguard/index.ts",
    "/src/i18n/zh/frp/index.ts",
    "/src/i18n/en/frp/index.ts",
    "/src/i18n/zh/routing_forward/index.ts",
    "/src/i18n/en/routing_forward/index.ts",
    "/src/i18n/zh/ipv6_status/index.ts",
    "/src/i18n/en/ipv6_status/index.ts",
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

const PAGES = [
  {
    file: "/src/views/WireGuard.vue",
    ns: "wireguard",
    what: "wireguard.anchor_what",
    layer: "wireguard.anchor_layer",
    impact: "wireguard.anchor_impact",
    requireActive: true,
    minKeys: 13,
    minSteps: 4,
  },
  {
    file: "/src/views/Frp.vue",
    ns: "frp",
    what: "frp.anchor_what",
    layer: "frp.anchor_layer",
    impact: "frp.anchor_impact",
    requireActive: true,
    minKeys: 13,
    minSteps: 4,
  },
  {
    file: "/src/views/status/RoutingForward.vue",
    ns: "routing_forward",
    what: "routing_forward.anchor_what",
    layer: "routing_forward.anchor_layer",
    impact: "routing_forward.anchor_impact",
    requireActive: true,
    minKeys: 11,
    minSteps: 4,
  },
  {
    file: "/src/views/status/Ipv6Status.vue",
    ns: "ipv6_status",
    what: "ipv6_status.anchor_what",
    layer: "ipv6_status.anchor_layer",
    impact: "ipv6_status.anchor_impact",
    requireActive: true,
    minKeys: 12,
    minSteps: 4,
  },
] as const;

const I18N_FILE = (lang: string, ns: string) =>
  `/src/i18n/${lang}/${ns}/index.ts`;

describe("U3-F5 隧道/协议 4 页概念锚点", () => {
  it("4 页模板均接入 ConceptAnchor，四段绑定与路径条齐全", () => {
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

  it("4 页当前生效值动态计算、含未知态，且路径条至少两个节点", () => {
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
    }
  });

  it("隧道/协议词条在 zh/en 两侧键位一致，且 4 页文案键均存在", () => {
    for (const page of PAGES) {
      const zh = src(I18N_FILE("zh", page.ns));
      const en = src(I18N_FILE("en", page.ns));
      const keys = (raw: string) =>
        [...raw.matchAll(/\banchor_[a-z_]+:/g)].map((m) => m[0]).sort();
      expect(keys(zh), page.ns).toEqual(keys(en));
      expect(keys(zh).length, page.ns).toBeGreaterThanOrEqual(page.minKeys);

      for (const key of [page.what, page.layer, page.impact]) {
        const leaf = `${key.split(".").pop()!}:`;
        expect(zh, `zh missing ${key}`).toContain(leaf);
        expect(en, `en missing ${key}`).toContain(leaf);
      }
    }
  });
});
