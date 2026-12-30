/**
 * U3-F2 判据的机核：安全区 8 页专业概念锚点。
 *
 * 每页必须接入 ConceptAnchor 四段（是什么 / 在哪一层 / 影响谁 / 当前生效值），
 * 生效值动态绑定真实读数并保留未知态；路径条至少两个节点。
 * 同时锁中英文词条键位一致，防止只在单一语言下通过。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/views/firewall/Firewall.vue",
    "/src/views/firewall/StaticNatMappingV4.vue",
    "/src/views/firewall/StaticNatMappingV6.vue",
    "/src/views/firewall/UpnpDmz.vue",
    "/src/views/dns/DnsUpstream.vue",
    "/src/views/dns/DnsRedirect.vue",
    "/src/views/Guard.vue",
    "/src/views/Gateway.vue",
    "/src/i18n/zh/firewall/index.ts",
    "/src/i18n/en/firewall/index.ts",
    "/src/i18n/zh/upnp/index.ts",
    "/src/i18n/en/upnp/index.ts",
    "/src/i18n/zh/dns/index.ts",
    "/src/i18n/en/dns/index.ts",
    "/src/i18n/zh/guard.ts",
    "/src/i18n/en/guard.ts",
    "/src/i18n/zh/gateway/index.ts",
    "/src/i18n/en/gateway/index.ts",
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

const PAGES = [
  {
    file: "/src/views/firewall/Firewall.vue",
    ns: "firewall",
    what: "firewall.fw_anchor_what",
    layer: "firewall.fw_anchor_layer",
    impact: "firewall.fw_anchor_impact",
  },
  {
    file: "/src/views/firewall/StaticNatMappingV4.vue",
    ns: "firewall",
    what: "firewall.nat_v4_anchor_what",
    layer: "firewall.nat_v4_anchor_layer",
    impact: "firewall.nat_v4_anchor_impact",
  },
  {
    file: "/src/views/firewall/StaticNatMappingV6.vue",
    ns: "firewall",
    what: "firewall.nat_v6_anchor_what",
    layer: "firewall.nat_v6_anchor_layer",
    impact: "firewall.nat_v6_anchor_impact",
  },
  {
    file: "/src/views/firewall/UpnpDmz.vue",
    ns: "upnp",
    what: "upnp.anchor_what",
    layer: "upnp.anchor_layer",
    impact: "upnp.anchor_impact",
  },
  {
    file: "/src/views/dns/DnsUpstream.vue",
    ns: "dns",
    what: "dns.upstream_anchor_what",
    layer: "dns.upstream_anchor_layer",
    impact: "dns.upstream_anchor_impact",
  },
  {
    file: "/src/views/dns/DnsRedirect.vue",
    ns: "dns",
    what: "dns.redirect_anchor_what",
    layer: "dns.redirect_anchor_layer",
    impact: "dns.redirect_anchor_impact",
  },
  {
    file: "/src/views/Guard.vue",
    ns: "guard",
    what: "guard.anchor_what",
    layer: "guard.anchor_layer",
    impact: "guard.anchor_impact",
  },
  {
    file: "/src/views/Gateway.vue",
    ns: "gateway",
    what: "gateway.anchor_what",
    layer: "gateway.anchor_layer",
    impact: "gateway.anchor_impact",
  },
] as const;

function slice_block(raw: string, start: string, end: string): string {
  const a = raw.indexOf(start);
  if (a === -1) return "";
  const b = raw.indexOf(end, a + start.length);
  return b === -1 ? raw.slice(a) : raw.slice(a, b);
}

describe("U3-F2 安全区 8 页概念锚点", () => {
  it("8 页模板均接入 ConceptAnchor，四段绑定与路径条齐全", () => {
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

  it("8 页当前生效值动态计算、含未知态，且路径条至少两个节点", () => {
    for (const page of PAGES) {
      const raw = src(page.file);
      expect(raw, page.file).toContain("const anchor_effective = computed(");
      const effective = slice_block(
        raw,
        "const anchor_effective = computed(",
        "});",
      );
      expect(effective, page.file).toMatch(/\.value/);
      expect(effective, page.file).toMatch(/anchor_(effective_)?unknown/);

      expect(raw, page.file).toContain("const anchor_steps = computed(");
      const steps = slice_block(raw, "const anchor_steps = computed(", "});");
      const labels = steps.match(/\{\s*label:\s*t\(/g) ?? [];
      expect(labels.length, page.file).toBeGreaterThanOrEqual(2);
      expect(steps, page.file).toContain("active: true");
    }
  });

  it("安全区词条在 zh/en 两侧键位一致，且 8 页文案键均存在", () => {
    const files: [string, string, RegExp][] = [
      [
        "/src/i18n/zh/firewall/index.ts",
        "/src/i18n/en/firewall/index.ts",
        /\b(?:fw|nat|nat_v4|nat_v6)_(?:anchor_[a-z_]+|step_[a-z_]+):/g,
      ],
      [
        "/src/i18n/zh/upnp/index.ts",
        "/src/i18n/en/upnp/index.ts",
        /\banchor_[a-z_]+:/g,
      ],
      [
        "/src/i18n/zh/dns/index.ts",
        "/src/i18n/en/dns/index.ts",
        /\b(?:upstream|redirect)_anchor_[a-z_]+:/g,
      ],
      ["/src/i18n/zh/guard.ts", "/src/i18n/en/guard.ts", /\banchor_[a-z_]+:/g],
      [
        "/src/i18n/zh/gateway/index.ts",
        "/src/i18n/en/gateway/index.ts",
        /\banchor_[a-z_]+:/g,
      ],
    ];
    for (const [zhFile, enFile, re] of files) {
      const zh = src(zhFile);
      const en = src(enFile);
      const keys = (raw: string) =>
        [...raw.matchAll(re)].map((m) => m[0]).sort();
      expect(keys(zh), zhFile).toEqual(keys(en));
      expect(keys(zh).length, zhFile).toBeGreaterThanOrEqual(8);
    }

    const i18n_file = (lang: string, ns: string) =>
      ns === "guard"
        ? `/src/i18n/${lang}/guard.ts`
        : `/src/i18n/${lang}/${ns}/index.ts`;
    const zhAll = PAGES.map((page) => src(i18n_file("zh", page.ns))).join("\n");
    const enAll = PAGES.map((page) => src(i18n_file("en", page.ns))).join("\n");
    for (const page of PAGES) {
      for (const key of [page.what, page.layer, page.impact]) {
        const leaf = key.split(".").pop()!;
        expect(zhAll, `zh missing ${key}`).toContain(`${leaf}:`);
        expect(enAll, `en missing ${key}`).toContain(`${leaf}:`);
      }
    }
  });
});
