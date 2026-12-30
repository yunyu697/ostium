/**
 * L4 判据的机核：`docs/design/audit-2026-12-30-r2/README.md` §4.1 那张表
 * 「口径 → 文案键 → 落点文件」得真落在页面上，不是只往 i18n 里加一句。
 *
 * 加键不加消费点是最容易发生的退化：键还在、页面没引用、读者看不到，
 * 表里却写着「已完成」。所以这里按三件事判，缺一无条件红：
 *   1. zh / en 两侧都有这个键，且值非空字符串；
 *   2. 两侧占位符集合相同（`{iface}` 这种，中文有英文没有 = 会渲染出花括号或报错）；
 *   3. 表里登记的落点文件里真的出现 `"<namespace>.<path>"` 这个字面量。
 *
 * 判据自身会错的地方（写在测试里，改判据的人先看这段）：
 *   - 它只认**字面量**调用 `t("a.b.c")`；拼出来的键（`t(prefix + ".x")`）会漏判。
 *     本仓 i18n 没有动态拼键，一旦出现动态拼键，这条测试必须同步改成能解析拼装。
 *   - 它按「key 冒号后跟字符串/花括号」的小解析器读 TS，不执行文件；
 *     所以 i18n 文件里一旦出现函数、三元、`...spread` 之类的值形态，解析会跳过该键 → 报缺。
 *   - 落点文件按路径全等比对：文件改名/搬家时红的不是「文案丢了」而是「表过期」，两种都要处理。
 */
import { describe, expect, it } from "vitest";

const SOURCES = import.meta.glob("/src/**/*.{ts,vue}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

interface Entry {
  /** §4.1 的序号，红的时候直接照这个去翻表。 */
  id: string;
  /** 完整键，如 `wan_failover.enabled_hint`。 */
  key: string;
  /** 表里登记的唯一落点文件（`/src/...` 形态）。 */
  consumer: string;
}

const ENTRIES: Entry[] = [
  {
    id: "①",
    key: "wan_failover.enabled_hint",
    consumer: "/src/views/WanFailover.vue",
  },
  {
    id: "①'",
    key: "wiring.scope_split_note",
    consumer: "/src/views/status/EgressScopes.vue",
  },
  {
    id: "②",
    key: "config.doh_http_endpoint",
    consumer: "/src/components/config/DNSConfigCard.vue",
  },
  {
    id: "②'",
    key: "dns.upstream_edit.url",
    consumer: "/src/components/dns/upstream/UpstreamEditModal.vue",
  },
  {
    id: "③",
    key: "firewall.nat_v6_page_lede",
    consumer: "/src/views/firewall/StaticNatMappingV6.vue",
  },
  {
    id: "④",
    key: "wan_failover.probe_host_hint",
    consumer: "/src/views/WanFailover.vue",
  },
  {
    id: "④'",
    key: "wan_quality.enabled_hint",
    consumer: "/src/views/WanQuality.vue",
  },
  {
    id: "⑤",
    key: "config.totp_desc",
    consumer: "/src/components/config/TwoFactorConfigCard.vue",
  },
  {
    id: "⑥",
    key: "safe_mode.safe_mode_rollback_body",
    consumer: "/src/components/layout/SafeModeBanner.vue",
  },
  {
    id: "⑦",
    key: "interface.zone_change_lockout_basis",
    consumer: "/src/lib/network/zoneChange.ts",
  },
];

/**
 * 把一份 i18n 模块的源码拍成 `点路径 → 字符串值`。
 * 只认 `标识符:` 后面直接跟字符串（或 `{` 起一层嵌套）的形状，够读本仓 i18n。
 */
function flatten(source: string): Map<string, string> {
  const out = new Map<string, string>();
  const stack: string[] = [];
  let i = 0;
  const skipSpace = () => {
    while (i < source.length && /\s/.test(source[i])) i++;
  };
  const readIdent = (): string | null => {
    const start = i;
    if (source[i] === '"' || source[i] === "'") {
      const quote = source[i];
      i++;
      const s = i;
      while (i < source.length && source[i] !== quote) i++;
      const text = source.slice(s, i);
      i++;
      return text;
    }
    while (i < source.length && /[A-Za-z0-9_$]/.test(source[i])) i++;
    return i > start ? source.slice(start, i) : null;
  };
  const readString = (): string | null => {
    const quote = source[i];
    i++;
    const s = i;
    while (i < source.length && source[i] !== quote) {
      if (source[i] === "\\") i++;
      i++;
    }
    const text = source.slice(s, i);
    i++;
    return text;
  };
  while (i < source.length) {
    skipSpace();
    if (i >= source.length) break;
    const ch = source[i];
    if (ch === "{") {
      stack.push("");
      i++;
      continue;
    }
    if (ch === "}") {
      stack.pop();
      i++;
      continue;
    }
    if (ch === "/" && source[i + 1] === "/") {
      while (i < source.length && source[i] !== "\n") i++;
      continue;
    }
    if (ch === "/" && source[i + 1] === "*") {
      i += 2;
      while (i < source.length && !(source[i] === "*" && source[i + 1] === "/"))
        i++;
      i += 2;
      continue;
    }
    const ident = readIdent();
    if (ident === null) {
      // 值、逗号、括号…一律跳过，路径层级只由 `{` / `}` 决定
      i++;
      continue;
    }
    skipSpace();
    if (source[i] !== ":") continue;
    i++;
    skipSpace();
    if (source[i] === "{" || source[i] === "[") {
      // 嵌套对象：把这一层记成路径段；数组不参与本判据
      stack.push(source[i] === "{" ? ident : "");
      i++;
      continue;
    }
    if (source[i] === '"' || source[i] === "'" || source[i] === "`") {
      const value = readString() ?? "";
      const path = [...stack.filter(Boolean), ident].join(".");
      out.set(path, value);
      continue;
    }
    // 函数 / 三元 / spread 等形态：跳过，视作缺键
  }
  return out;
}

/**
 * 一个 namespace 在某一侧可能摊成多个文件：`zh/config/` 下按主题分 dns.ts / totp.ts，
 * 每个文件默认导出的一层对象都并到 `config` 命名空间下；也可能只有单文件 `zh/safe_mode.ts`。
 * 所以这里按「整棵 namespace 子树合并」取值，路径不带 namespace 前缀。
 */
function moduleOf(lang: "zh" | "en", namespace: string): Map<string, string> {
  const merged = new Map<string, string>();
  const prefix = `/src/i18n/${lang}/${namespace}/`;
  const flat = `/src/i18n/${lang}/${namespace}.ts`;
  const files = Object.keys(SOURCES).filter(
    (p) => p === flat || (p.startsWith(prefix) && p.endsWith(".ts")),
  );
  expect(
    files.length,
    `找不到 ${namespace} 的 ${lang} 侧模块（既没有 ${flat}，也没有 ${prefix}**.ts）`,
  ).toBeGreaterThan(0);
  for (const path of files.sort()) {
    for (const [key, value] of flatten(SOURCES[path])) {
      const seen = merged.get(key);
      // 同一 namespace 下两个文件给出同路径但不同值 = 真歧义，直接红，别让后读的静默覆盖
      expect(
        seen === undefined || seen === value,
        `${lang}/${namespace} 里 ${key} 被两个文件定义成不同值`,
      ).toBe(true);
      merged.set(key, value);
    }
  }
  return merged;
}

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{([A-Za-z0-9_]+)\}/g)].map((m) => m[1]).sort();
}

function consumersOf(key: string): string[] {
  const hits: string[] = [];
  for (const [path, source] of Object.entries(SOURCES)) {
    if (path.includes("/i18n/")) continue;
    if (
      source.includes(`"${key}"`) ||
      source.includes(`'${key}'`) ||
      source.includes(`\`${key}\``)
    ) {
      hits.push(path);
    }
  }
  return hits.sort();
}

describe("L4 页面可见口径：表里每一条都得真在页面上", () => {
  for (const entry of ENTRIES) {
    const parts = entry.key.split(".");
    const namespace = parts[0];
    const path = parts.slice(1).join(".");

    it(`${entry.id} ${entry.key}：zh/en 都有且非空`, () => {
      for (const lang of ["zh", "en"] as const) {
        const value = moduleOf(lang, namespace).get(path);
        expect(value, `${lang} 侧缺 ${entry.key}`).toBeTypeOf("string");
        expect(
          value!.trim().length,
          `${lang} 侧 ${entry.key} 是空串`,
        ).toBeGreaterThan(0);
      }
    });

    it(`${entry.id} ${entry.key}：两侧占位符一致`, () => {
      const zh = moduleOf("zh", namespace).get(path) ?? "";
      const en = moduleOf("en", namespace).get(path) ?? "";
      expect(placeholders(zh), `${entry.key} 的占位符中英不一致`).toEqual(
        placeholders(en),
      );
    });

    it(`${entry.id} ${entry.key}：落点文件就是表里那一个`, () => {
      expect(consumersOf(entry.key)).toEqual([entry.consumer]);
    });
  }
});
