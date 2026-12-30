/**
 * 判据 12 的可回放反例：改区域的冲突消解只许在后端（`checked_set` + `error_id`）
 * 与前端唯一写出口 `lib/network/zoneChange.ts` 里，页面不许自己判、不许自己调写接口。
 *
 * 这条闸把「唯一出口」从口头约定变成能红的检查：任何 `.vue`/`.ts` 绕过
 * `useZoneChange().submitZoneChange` 直接引用 `change_zone`（或自己调只读预演再
 * 自己拼 confirm），下面三条就红。
 *
 * 先红：在 `components/iface/IfaceChangeZone.vue` 里加一行
 *   `import { change_zone } from "@/api/network";` → 第 1 条红（1 处变 2 处）。
 * 后绿：删掉该行 → 三条全绿。
 */
import { describe, expect, it } from "vitest";

/** 唯一写出口：只有这个文件可以引用写接口。 */
const EXIT = "/src/lib/network/zoneChange.ts";

/** API 转出口本体（`changeZone as change_zone` 就在里面），允许出现这两个名字。 */
const API_MODULE = "/src/api/network.ts";

/** 三个用户可达的改区域入口，都必须经唯一出口。 */
const ENTRIES = [
  "/src/components/iface/IfaceChangeZone.vue",
  "/src/components/iface/IfaceSettingsForm.vue",
  "/src/components/topology/TopologyDetailPanel.vue",
];

// 用 Vite 的 raw glob 取源码文本：不引 node 内置模块（本仓 tsconfig 无 node types）。
const raw = import.meta.glob("/src/**/*.{vue,ts}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

const files = Object.entries(raw)
  .filter(([path]) => !path.endsWith(".test.ts"))
  .map(([path, text]) => ({ path, text }));

/** 从 `@/api/network` 里 import 了哪些名字（只认 import 段，不认注释里的提及）。 */
function importedFromNetworkApi(text: string): string[] {
  const names: string[] = [];
  const re = /import\s*(?:type\s*)?\{([^}]*)\}\s*from\s*"@\/api\/network"/g;
  for (const m of text.matchAll(re)) {
    names.push(
      ...m[1]
        .split(",")
        .map((s) =>
          s
            .trim()
            .split(/\s+as\s+/)[0]
            .trim(),
        )
        .filter(Boolean),
    );
  }
  return names;
}

/** 引用了这个名字（import 或调用）；注释里提到不算。 */
function usesName(f: { text: string }, name: string): boolean {
  if (importedFromNetworkApi(f.text).includes(name)) return true;
  // 兜底：非 network.ts 来源的 import（如 `import { change_zone } from "../api/network"`）
  const directImport = new RegExp(
    `import\\s*(?:type\\s*)?\\{[^}]*\\b${name}\\b[^}]*\\}\\s*from`,
  );
  return directImport.test(f.text);
}

describe("改区域冲突消解的唯一出口", () => {
  const scanned = files.filter((f) => f.path !== API_MODULE);

  it("只有 lib/network/zoneChange.ts 引用写接口 change_zone", () => {
    const callers = scanned
      .filter((f) => usesName(f, "change_zone"))
      .map((f) => f.path);
    expect(callers).toEqual([EXIT]);
  });

  it("只有唯一出口引用只读预演端点 preview_zone_change", () => {
    const callers = scanned
      .filter((f) => usesName(f, "preview_zone_change"))
      .map((f) => f.path);
    expect(callers).toEqual([EXIT]);
  });

  it("三个入口都经 useZoneChange().submitZoneChange 写", () => {
    for (const entry of ENTRIES) {
      const f = files.find((x) => x.path === entry);
      expect(f, `入口文件缺失：${entry}`).toBeTruthy();
      expect(f!.text, `${entry} 未从唯一出口取 submitZoneChange`).toMatch(
        /useZoneChange\s*\(\s*\)/,
      );
      expect(f!.text, `${entry} 未调用 submitZoneChange`).toContain(
        "submitZoneChange(",
      );
    }
  });
});
