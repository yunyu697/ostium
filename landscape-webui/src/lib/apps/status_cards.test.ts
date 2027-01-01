/**
 * AGENTS §4.3：状态卡主值缺失显示「—」，不得把缺失值伪装成 0 或空字符串。
 *
 * 覆盖全站 `views/**` 所有 `.pg-stat` 卡片（目前 36 文件 / 127 张卡）：
 *   - 主值（class 含独立 `v` 的元素）不可为空；
 *   - 不允许用 `?? 0` / `|| 0` 把缺失读数折成 0。
 * AppDetail 四张应用状态卡的行为另有 `src/lib/apps/status.test.ts` 锁定。
 */
import { describe, expect, it } from "vitest";

const VIEWS = import.meta.glob("/src/views/**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

const CARD_RE = /<div[^>]*class="[^"]*\bpg-stat\b[^"]*"[^>]*>/g;
const VALUE_RE =
  /<(?:div|span)[^>]*class="[^"]*\bv\b[^"]*"[^>]*>([\s\S]*?)<\/(?:div|span)>/;

describe("status card main values across all views", () => {
  it("no stat card main value falls back to zero or empty", () => {
    const total: number[] = [];
    const bad: string[] = [];
    for (const [file, raw] of Object.entries(VIEWS).sort(([a], [b]) =>
      a.localeCompare(b),
    )) {
      const starts = Array.from(raw.matchAll(CARD_RE), (m) => m.index ?? 0);
      if (!starts.length) continue;
      total.push(starts.length);
      for (let i = 0; i < starts.length; i += 1) {
        const start = starts[i];
        const end = i + 1 < starts.length ? starts[i + 1] : raw.length;
        const block = raw.slice(start, end);
        const match = block.match(VALUE_RE);
        const expr = match ? match[1].replace(/\s+/g, " ").trim() : "";
        if (
          !expr ||
          expr === "" ||
          /\?\?\s*0\b/.test(expr) ||
          /\|\|\s*0\b/.test(expr)
        ) {
          const line = raw.slice(0, start).split("\n").length;
          bad.push(`${file}:${line} => ${expr || "(missing main value)"}`);
        }
      }
    }
    expect(total.reduce((a, b) => a + b, 0)).toBeGreaterThanOrEqual(120);
    expect(bad).toEqual([]);
  });
});
