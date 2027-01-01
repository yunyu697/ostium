#!/usr/bin/env node
/*
 * 视觉基线页类闸：docs/design/v0/screens.html 的每一帧必须与
 * docs/design/v0/screen-inventory.json 登记的页类和页签组一致。
 *
 * 为什么要有这条闸：帧画得出来不等于语义对。对象页必须选中唯一对象、
 * 全局页不得选中对象、系统设置不得写对象页的提示语、同一页签组的页签
 * 名称与顺序必须一致。以前这些靠人眼逐轮发现，漏一次就返工一次。
 *
 * 纯 node，不碰浏览器；提交钩子在 frame-metrics.mjs 之后跑同一条命令。
 * 新增/删除帧或改页类：先改 screen-inventory.json，再改 screens.html。
 */
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../..");
const HTML =
  process.env.AUDIT_SCREENS_HTML ||
  resolve(repo, "docs/design/v0/screens.html");
const INVENTORY =
  process.env.AUDIT_SCREENS_INVENTORY ||
  resolve(repo, "docs/design/v0/screen-inventory.json");

const KINDS = [
  "object",
  "global",
  "system-settings",
  "app-unlisted",
  "overlay-state",
  "standalone",
];

// 截取某个 <span ...> 内的完整内容（按 span 深度配对，不能靠非贪婪正则：
// 最后一个按钮的 </span> 会和外层 </span> 连成 </span></span>，导致标签被截断）。
function spanBlock(chunk, startToken) {
  const i = chunk.indexOf(startToken);
  if (i < 0) return null;
  const openEnd = chunk.indexOf(">", i);
  if (openEnd < 0) return null;
  let depth = 1;
  let pos = openEnd + 1;
  const re = /<span\b[^>]*>|<\/span>/g;
  re.lastIndex = pos;
  let m;
  while ((m = re.exec(chunk))) {
    if (m[0].startsWith("</")) depth--;
    else depth++;
    if (depth === 0) return chunk.slice(pos, m.index);
  }
  return null;
}

function fail(msg) {
  console.error("✗ 视觉基线页类闸：" + msg);
  process.exit(1);
}

if (!existsSync(HTML)) fail("找不到 screens.html：" + HTML);
if (!existsSync(INVENTORY)) fail("找不到 screen-inventory.json：" + INVENTORY);

let inv;
try {
  inv = JSON.parse(readFileSync(INVENTORY, "utf8"));
} catch (e) {
  fail("screen-inventory.json 不是合法 JSON：" + e.message);
}
if (!Array.isArray(inv.frames) || inv.frames.length === 0)
  fail("screen-inventory.json 没有 frames");
const ids = new Set();
for (const f of inv.frames) {
  if (!f.id || !KINDS.includes(f.kind))
    fail("清单条目页类无效：" + JSON.stringify(f));
  if (ids.has(f.id)) fail("清单帧 id 重复：" + f.id);
  ids.add(f.id);
}

const html = readFileSync(HTML, "utf8");
const parts = html.split(/(?=<section class="screen")/).slice(1);
const seen = new Map();
const tabsByGroup = new Map();
const routes = new Map();
const errors = [];

for (const part of parts) {
  const m = part.match(/^<section class="screen" id="([^"]+)"/);
  if (!m) {
    errors.push("存在无法识别 id 的 section.screen");
    continue;
  }
  const id = m[1];
  const end = part.indexOf("</section>");
  const chunk = end >= 0 ? part.slice(0, end) : part;
  if (seen.has(id)) {
    errors.push(`帧 id 重复：${id}`);
    continue;
  }
  const routeMatch = chunk.match(/data-route="([^"]*)"/);
  const route = routeMatch ? routeMatch[1] : "";
  const hasTree = chunk.includes('<aside class="tree">');
  const objOn = (chunk.match(/class="obj on"/g) || []).length;

  // 顶栏只认 .topnav 内部，页面其他按钮（如「全部展开」）也带 btn pd。
  const topBlock = spanBlock(chunk, '<span class="topnav"');
  const topActive = topBlock
    ? [...topBlock.matchAll(/<span class="btn pd">([^<]*)<\/span>/g)].map((x) =>
        x[1].trim(),
      )
    : [];

  const barMatch = chunk.match(/<div class="objtabbar">([\s\S]*?)<\/div>/);
  const hasBar = !!barMatch;
  const bar = barMatch ? barMatch[1] : "";
  const tabLabels = hasBar
    ? [...bar.matchAll(/<span class="chip(?: on)?">([^<]*)<\/span>/g)].map(
        (x) => x[1].trim(),
      )
    : [];
  const activeTabs = hasBar
    ? [...bar.matchAll(/<span class="chip on">([^<]*)<\/span>/g)].map((x) =>
        x[1].trim(),
      )
    : [];
  const objectOnlyHint = bar.includes("页签只属于这个对象");

  seen.set(id, true);
  if (activeTabs.length > 1)
    errors.push(`${id}：页签条有 ${activeTabs.length} 个激活页签`);

  const entry = inv.frames.find((f) => f.id === id);
  if (!entry) {
    errors.push(`${id}：未在 screen-inventory.json 登记页类`);
    continue;
  }
  if ((entry.route || "") !== route) {
    errors.push(
      `${id}：清单路由「${entry.route || ""}」≠ 帧 data-route「${route}」`,
    );
  }
  if (route) {
    if (routes.has(route))
      errors.push(`${id}：路由「${route}」与 ${routes.get(route)} 重复`);
    else routes.set(route, id);
  }

  if (entry.kind === "object") {
    if (!hasTree) errors.push(`${id}：对象页缺左栏对象树`);
    if (objOn !== 1)
      errors.push(`${id}：对象页应恰选中 1 个对象，实际 ${objOn}`);
    if (topActive.length !== 0)
      errors.push(
        `${id}：对象页不应高亮顶栏全局按钮（${topActive.join("/")}）`,
      );
    if (hasBar && activeTabs.length !== 1)
      errors.push(`${id}：对象页页签条应恰有 1 个激活页签`);
  } else if (entry.kind === "global") {
    if (!hasTree) errors.push(`${id}：全局页缺左栏对象树`);
    if (objOn !== 0) errors.push(`${id}：全局页不应选中对象（实际 ${objOn}）`);
    if (topActive.length !== 1)
      errors.push(
        `${id}：全局页应恰高亮 1 个顶栏按钮，实际 ${topActive.join("/") || "0"}`,
      );
    if (hasBar)
      errors.push(`${id}：global 页不应带对象页签条，页签页另登记页类`);
  } else if (entry.kind === "system-settings") {
    if (!hasTree) errors.push(`${id}：系统设置页缺左栏对象树`);
    if (objOn !== 0)
      errors.push(`${id}：系统设置是全局页，不应选中对象（实际 ${objOn}）`);
    if (topActive.join("/") !== "系统设置")
      errors.push(
        `${id}：系统设置页应只高亮顶栏「系统设置」，实际 ${topActive.join("/") || "0"}`,
      );
    if (!hasBar) errors.push(`${id}：系统设置页缺页签条`);
    if (activeTabs.length !== 1)
      errors.push(`${id}：系统设置页签条应恰有 1 个激活页签`);
    if (objectOnlyHint)
      errors.push(`${id}：系统设置页不得出现「页签只属于这个对象」`);
  } else if (entry.kind === "app-unlisted") {
    if (!hasTree) errors.push(`${id}：应用页缺左栏对象树`);
    if (objOn !== 0) errors.push(`${id}：未入栏应用页不应选中对象`);
    if (topActive.length !== 0)
      errors.push(`${id}：未入栏应用页不应高亮顶栏全局按钮`);
    if (hasBar) errors.push(`${id}：未入栏应用页不应带对象页签条`);
  } else if (entry.kind === "overlay-state") {
    if (!hasTree) errors.push(`${id}：状态帧缺左栏对象树`);
    if (objOn !== 0) errors.push(`${id}：筛选/查找状态帧不应选中对象`);
    if (topActive.join("/") !== "总览")
      errors.push(`${id}：筛选/查找状态帧应只高亮顶栏「总览」`);
    if (hasBar) errors.push(`${id}：状态帧不应带对象页签条`);
  } else if (entry.kind === "standalone") {
    if (hasTree) errors.push(`${id}：独立页不应有左栏对象树`);
    if (objOn !== 0) errors.push(`${id}：独立页不应选中对象`);
    if (topActive.length !== 0)
      errors.push(`${id}：独立页不应高亮顶栏全局按钮`);
    if (hasBar) errors.push(`${id}：独立页不应带对象页签条`);
  }

  if (entry.tabGroup) {
    if (!hasBar) {
      errors.push(`${id}：登记在页签组 ${entry.tabGroup} 但帧内没有页签条`);
    } else {
      const sig = tabLabels.join("|");
      if (
        tabsByGroup.has(entry.tabGroup) &&
        tabsByGroup.get(entry.tabGroup).sig !== sig
      ) {
        errors.push(
          `${id}：页签组 ${entry.tabGroup} 的页签与同组不一致（${sig} ≠ ${tabsByGroup.get(entry.tabGroup).sig}）`,
        );
      } else if (!tabsByGroup.has(entry.tabGroup)) {
        tabsByGroup.set(entry.tabGroup, { sig, id });
      }
    }
  } else if (hasBar) {
    errors.push(`${id}：有页签条但未登记 tabGroup`);
  }
}

for (const id of ids) {
  if (!seen.has(id)) errors.push(`${id}：清单有登记但 screens.html 没有这一帧`);
}

if (errors.length) {
  console.error(`✗ 视觉基线页类闸：${errors.length} 处红`);
  for (const e of errors) console.error("  - " + e);
  process.exit(1);
}

const counts = Object.fromEntries(
  KINDS.map((k) => [k, inv.frames.filter((f) => f.kind === k).length]),
);
console.log(
  `✓ 视觉基线页类闸通过：${inv.frames.length} 帧登记一致（${KINDS.map((k) => `${k} ${counts[k]}`).join(" / ")}），` +
    `${tabsByGroup.size} 个页签组同组同名同序`,
);
