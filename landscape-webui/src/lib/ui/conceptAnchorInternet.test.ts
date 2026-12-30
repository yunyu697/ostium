/**
 * U3-F3 判据的机核：上网区 9 页专业概念锚点。
 *
 * 每页必须接入 ConceptAnchor 四段（是什么 / 在哪一层 / 影响谁 / 当前生效值），
 * 生效值动态绑定真实读数并保留加载/未知态；路径条至少两个节点。
 * 同时锁中英文词条键位一致，防止只在单一语言下通过。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob(
  [
    "/src/views/NetSettings.vue",
    "/src/views/Topology.vue",
    "/src/views/GuestNetwork.vue",
    "/src/views/WifiGuestAp.vue",
    "/src/views/WanQuality.vue",
    "/src/views/WanFailover.vue",
    "/src/views/LinkDetail.vue",
    "/src/views/LinkQuality.vue",
    "/src/views/LinkSettings.vue",
    "/src/i18n/zh/netset/index.ts",
    "/src/i18n/en/netset/index.ts",
    "/src/i18n/zh/topology/index.ts",
    "/src/i18n/en/topology/index.ts",
    "/src/i18n/zh/guest_network/index.ts",
    "/src/i18n/en/guest_network/index.ts",
    "/src/i18n/zh/wifi_guest_ap/index.ts",
    "/src/i18n/en/wifi_guest_ap/index.ts",
    "/src/i18n/zh/wan_quality/index.ts",
    "/src/i18n/en/wan_quality/index.ts",
    "/src/i18n/zh/wan_failover/index.ts",
    "/src/i18n/en/wan_failover/index.ts",
    "/src/i18n/zh/link_detail/index.ts",
    "/src/i18n/en/link_detail/index.ts",
    "/src/i18n/zh/link_quality/index.ts",
    "/src/i18n/en/link_quality/index.ts",
    "/src/i18n/zh/link_settings/index.ts",
    "/src/i18n/en/link_settings/index.ts",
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
    file: "/src/views/NetSettings.vue",
    ns: "netset",
    what: "netset.anchor_what",
    layer: "netset.anchor_layer",
    impact: "netset.anchor_impact",
  },
  {
    file: "/src/views/Topology.vue",
    ns: "topology",
    what: "topology.anchor_what",
    layer: "topology.anchor_layer",
    impact: "topology.anchor_impact",
  },
  {
    file: "/src/views/GuestNetwork.vue",
    ns: "guest_network",
    what: "guest_network.anchor_what",
    layer: "guest_network.anchor_layer",
    impact: "guest_network.anchor_impact",
  },
  {
    file: "/src/views/WifiGuestAp.vue",
    ns: "wifi_guest_ap",
    what: "wifi_guest_ap.anchor_what",
    layer: "wifi_guest_ap.anchor_layer",
    impact: "wifi_guest_ap.anchor_impact",
  },
  {
    file: "/src/views/WanQuality.vue",
    ns: "wan_quality",
    what: "wan_quality.anchor_what",
    layer: "wan_quality.anchor_layer",
    impact: "wan_quality.anchor_impact",
  },
  {
    file: "/src/views/WanFailover.vue",
    ns: "wan_failover",
    what: "wan_failover.anchor_what",
    layer: "wan_failover.anchor_layer",
    impact: "wan_failover.anchor_impact",
  },
  {
    file: "/src/views/LinkDetail.vue",
    ns: "link_detail",
    what: "link_detail.anchor_what",
    layer: "link_detail.anchor_layer",
    impact: "link_detail.anchor_impact",
  },
  {
    file: "/src/views/LinkQuality.vue",
    ns: "link_quality",
    what: "link_quality.anchor_what",
    layer: "link_quality.anchor_layer",
    impact: "link_quality.anchor_impact",
  },
  {
    file: "/src/views/LinkSettings.vue",
    ns: "link_settings",
    what: "link_settings.anchor_what",
    layer: "link_settings.anchor_layer",
    impact: "link_settings.anchor_impact",
  },
] as const;

function slice_block(raw: string, start: string, end: string): string {
  const a = raw.indexOf(start);
  if (a === -1) return "";
  const b = raw.indexOf(end, a + start.length);
  return b === -1 ? raw.slice(a) : raw.slice(a, b);
}

describe("U3-F3 上网区 9 页概念锚点", () => {
  it("9 页模板均接入 ConceptAnchor，四段绑定与路径条齐全", () => {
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

  it("9 页当前生效值动态计算、含加载与未知态，且路径条至少两个节点", () => {
    for (const page of PAGES) {
      const raw = src(page.file);
      expect(raw, page.file).toContain("const anchor_effective = computed(");
      const effective = slice_block(
        raw,
        "const anchor_effective = computed(",
        "});",
      );
      expect(effective, page.file).toMatch(/\.value/);
      expect(effective, page.file).toMatch(/anchor_effective_loading/);
      expect(effective, page.file).toMatch(/anchor_effective_unknown/);

      expect(raw, page.file).toContain("const anchor_steps = computed(");
      const steps = slice_block(raw, "const anchor_steps = computed(", "});");
      const labels = steps.match(/\{\s*label:\s*t\(/g) ?? [];
      expect(labels.length, page.file).toBeGreaterThanOrEqual(2);
      expect(steps, page.file).toContain("active: true");
    }
  });

  it("上网区词条在 zh/en 两侧键位一致，且 9 页文案键均存在", () => {
    for (const page of PAGES) {
      const zhFile = `/src/i18n/zh/${page.ns}/index.ts`;
      const enFile = `/src/i18n/en/${page.ns}/index.ts`;
      const zh = src(zhFile);
      const en = src(enFile);
      const re = /\banchor_[a-z_]+:/g;
      const keys = (raw: string) =>
        [...raw.matchAll(re)].map((m) => m[0]).sort();
      expect(keys(zh), zhFile).toEqual(keys(en));
      expect(keys(zh).length, zhFile).toBeGreaterThanOrEqual(8);
      for (const key of [page.what, page.layer, page.impact]) {
        const leaf = key.split(".").pop()!;
        expect(zh, `zh missing ${key}`).toContain(`${leaf}:`);
        expect(en, `en missing ${key}`).toContain(`${leaf}:`);
      }
    }
  });
});
