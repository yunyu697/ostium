#!/usr/bin/env node
/*
 * 唯一视觉基线（docs/design/v0/screens.html 八帧）的数值源与一致性闸。
 *
 *   node scripts/frame-metrics.mjs dump   # 重抽帧的 computed 量，写 ../docs/design/v0/frame-metrics.json
 *   node scripts/frame-metrics.mjs lint   # 纯 node，拿 json 对令牌与 /flow 段用法，红了退出 1
 *
 * 为什么放在 landscape-webui/scripts：dump 要用 playwright（本包 devDependencies 里就有），
 * 仓库根没有该依赖。lint 不碰浏览器，提交钩子直接跑同一条命令。
 *
 * 判据三条（红了就不许提交）：
 *   1) 帧存在且八帧齐全；json 与帧同轮可重抽（`_sha256` 记帧文件指纹）。
 *   2) 令牌值 == 帧值：--v0-cell-pad / --v0-table-gap / --v0-thead / --v0-row-list /
 *      --v0-chip-h / --v0-tools-bar-h / --v0-tree-w。
 *   3) 令牌不得重复定义（同文件同名两次、后者静默胜出——DT-2708 就是这么把 58 变 8 的）；
 *      /flow 的表格段不许把 `--v0-cell-pad` / `--v0-table-gap` / `--v0-col-ops` 写成字面 px。
 */
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const webui = resolve(here, "..");
const repo = resolve(webui, "..");
const FRAME = resolve(repo, "docs/design/v0/screens.html");
const JSON_OUT = resolve(repo, "docs/design/v0/frame-metrics.json");
const METRICS_CSS = resolve(webui, "src/styles/v0-metrics.css");
const SHELL_CSS = resolve(webui, "src/styles/v0-shell.css");

const FRAMES = ["f-t1", "f-t2", "f-t3", "f-t4", "f-t5", "f-t6", "f-t7", "f-t8"];

/** 令牌 → [帧, json 取值路径]；值一律按 px 比较（帧里 0 读成 0px 也认） */
/*
 * 行高读 declaredH 而不是 rect.h：帧的砖是定高 flex 列，行数与砖高不匹配时
 * 行会被 flex-shrink 等比压扁（f-t2 声明 118、实测 114.1 = 0.967 倍），
 * 那是稿的渲染副作用，不是规格；规格是作者写的 height。
 */
const TOKEN_MAP = [
  ["--v0-cell-pad", "f-t2", "tblh.first.paddingLeft"],
  ["--v0-cell-pad", "f-t2", "trow.first.paddingLeft"],
  ["--v0-table-gap", "f-t2", "tblh.gapPx"],
  ["--v0-thead", "f-t2", "tblh.declaredH"],
  ["--v0-row-list", "f-t2", "trow.declaredH"],
  ["--v0-chip-h", "f-t2", "chip.height"],
  ["--v0-tools-bar-h", "f-t2", "brick.bar.declaredH"],
  ["--v0-rail-w", "f-t2", "tree.w"],
  // 左栏对象树（N2）：帧 f-t1 的 .tree 段（screens.html L12–43、v0.css L14–26）。
  // 这一组是「侧栏不是菜单，是对象树」的可执行判据：组头 11 号、对象行 44、IC 28×22、
  // 名称 13、读数 11.5、选中左 3px 条 + #f1f6ff —— 值只能从帧读，不许按印象写。
  ["--v0-rail-brand-h", "f-t1", "tree.brand.h"],
  ["--v0-rail-brand-fs", "f-t1", "tree.brand.fontSize"],
  ["--v0-rail-brand-pad-x", "f-t1", "tree.brand.paddingLeft"],
  ["--v0-rail-chips-pad", "f-t1", "tree.chips.padding"],
  ["--v0-rail-chips-gap", "f-t1", "tree.chips.gap"],
  ["--v0-rail-chip-fs", "f-t1", "tree.chip.fontSize"],
  ["--v0-rail-chip-pad-x", "f-t1", "tree.chip.paddingLeft"],
  ["--v0-rail-grp-fs", "f-t1", "tree.grp.fontSize"],
  ["--v0-rail-grp-pad", "f-t1", "tree.grp.padding"],
  ["--v0-row-tree", "f-t1", "tree.obj.h"],
  ["--v0-rail-obj-pad-x", "f-t1", "tree.obj.paddingLeft"],
  ["--v0-rail-obj-fs", "f-t1", "tree.obj.fontSize"],
  ["--v0-rail-obj-gap", "f-t1", "tree.obj.gap"],
  ["--v0-rail-val-fs", "f-t1", "tree.obj.v.fontSize"],
  ["--v0-rail-ic-w", "f-t1", "tree.obj.ic.w"],
  ["--v0-rail-ic-h", "f-t1", "tree.obj.ic.h"],
  ["--v0-rail-ic-r", "f-t1", "tree.obj.ic.borderRadius"],
  ["--v0-rail-ic-fs", "f-t1", "tree.obj.ic.fontSize"],
  ["--v0-rail-on-bg", "f-t2", "tree.obj.on.backgroundColor"],
  ["--v0-rail-on-bar", "f-t2", "tree.obj.on.insetPx"],
  ["--v0-rail-foot-pad", "f-t1", "tree.foot.padding"],
  ["--v0-rail-foot-fs", "f-t1", "tree.foot.fontSize"],
];

/* ───────────────────────── dump ───────────────────────── */

async function dump() {
  const { chromium } = await import("playwright").catch(() => {
    throw new Error(
      "找不到 playwright：请在 landscape-webui 下 `npm i` 后再跑 dump",
    );
  });
  const browser = await chromium.launch({
    args: ["--allow-file-access-from-files"],
  });
  const page = await browser.newPage({
    viewport: { width: 2560, height: 1440 },
    deviceScaleFactor: 1,
  });
  await page.goto("file:///" + FRAME.replace(/\\/g, "/"), {
    waitUntil: "load",
  });
  await page.waitForTimeout(300);

  const frames = await page.evaluate(
    ({ ids }) => {
      const nums = (el, prop) => {
        const v = getComputedStyle(el)[prop];
        const n = parseFloat(v);
        return Number.isFinite(n) && /^-?[\d.]+px$/.test(v.trim())
          ? Math.round(n * 10) / 10
          : v.trim();
      };
      const out = {};
      for (const id of ids) {
        const fr = document.getElementById(id);
        if (!fr) continue;
        const m = {};
        const put = (key, el, props) => {
          if (!el) return null;
          const box = el.getBoundingClientRect();
          m[key + ".w"] = Math.round(box.width * 10) / 10;
          m[key + ".h"] = Math.round(box.height * 10) / 10;
          const declared = el.style.height;
          if (/^[-\d.]+px$/.test(declared))
            m[key + ".declaredH"] = parseFloat(declared);
          for (const p of props) m[key + "." + p] = nums(el, p);
          return el;
        };
        put("tree", fr.querySelector(".tree"), ["paddingLeft", "fontSize"]);
        // 左栏对象树逐件（N2）：牌 / 筛选行 / 筛选 chip / 组头 / 对象行 / 行内 IC、名称、读数 / 选中态 / 底注
        put("tree.brand", fr.querySelector(".tree .brand"), [
          "height",
          "paddingLeft",
          "fontSize",
          "fontWeight",
        ]);
        put("tree.chips", fr.querySelector(".tree .chips"), ["padding", "gap"]);
        put("tree.chip", fr.querySelector(".tree .chip"), [
          "height",
          "paddingLeft",
          "fontSize",
        ]);
        put("tree.grp", fr.querySelector(".tree .grp"), [
          "fontSize",
          "padding",
          "letterSpacing",
        ]);
        const obj = fr.querySelector(".tree .obj");
        put("tree.obj", obj, ["height", "paddingLeft", "fontSize", "gap"]);
        put("tree.obj.ic", obj && obj.querySelector(".ic"), [
          "width",
          "height",
          "borderRadius",
          "fontSize",
        ]);
        put("tree.obj.nm", obj && obj.querySelector(".nm"), ["fontSize"]);
        put("tree.obj.v", obj && obj.querySelector(".v"), ["fontSize"]);
        const objOn = fr.querySelector(".tree .obj.on");
        put("tree.obj.on", objOn, ["backgroundColor", "boxShadow"]);
        if (objOn) {
          // 选中态是一条 inset 左色条：只认第一个 px 值（3px），别把整串 box-shadow 拿去比
          const shadow = getComputedStyle(objOn).boxShadow || "";
          const px = shadow.match(/(\d+(?:\.\d+)?)px/);
          m["tree.obj.on.insetPx"] = px ? parseFloat(px[1]) : shadow;
        }
        put("tree.foot", fr.querySelector(".tree .tree-foot"), [
          "padding",
          "fontSize",
        ]);
        const brick =
          fr.querySelector(".brick.flat") || fr.querySelector(".brick");
        put("brick", brick, ["padding", "margin", "borderRadius"]);
        if (brick && brick.firstElementChild) {
          put("brick.bar", brick.firstElementChild, [
            "height",
            "padding",
            "paddingLeft",
            "borderBottomWidth",
            "gap",
          ]);
        }
        const th = fr.querySelector(".tblh");
        const tr = fr.querySelector(".trow");
        put("tblh", th, ["height", "paddingLeft", "borderRadius", "fontSize"]);
        // gap 的 computed 值在「没写 gap」时是 `normal` 而不是 0：牌面上 `gap: 0`
        // 与 `normal` 是同一件事，所以单独抽成数值，别拿字符串硬比（首轮假红就出在这）。
        if (th) {
          const g = getComputedStyle(th).gap;
          m["tblh.gapPx"] = /^-?[\d.]+px$/.test(g.trim()) ? parseFloat(g) : 0;
        }
        put("tblh.first", th && th.firstElementChild, [
          "paddingLeft",
          "paddingTop",
          "width",
        ]);
        put("trow", tr, ["height", "paddingLeft", "gap", "fontSize"]);
        put("trow.first", tr && tr.firstElementChild, [
          "paddingLeft",
          "paddingTop",
          "width",
        ]);
        const chip = fr.querySelector(".chip");
        const chipOn = fr.querySelector(".chip.on");
        put("chip", chip, [
          "height",
          "padding",
          "paddingLeft",
          "borderRadius",
          "fontSize",
          "fontWeight",
        ]);
        put("chip.on", chipOn, [
          "height",
          "backgroundColor",
          "color",
          "fontWeight",
        ]);
        put("panel", fr.querySelector(".panel"), ["width", "padding"]);
        put("drawer", fr.querySelector(".drawer"), ["width"]);
        put("btn", fr.querySelector(".btn"), [
          "height",
          "padding",
          "borderRadius",
          "fontSize",
        ]);
        out[id] = m;
      }
      return out;
    },
    { ids: FRAMES },
  );

  await browser.close();

  const frameBytes = readFileSync(FRAME);
  const doc = {
    _source:
      "docs/design/v0/screens.html（唯一视觉基线；本文件由 scripts/frame-metrics.mjs dump 生成，别手改）",
    _generatedBy: "landscape-webui/scripts/frame-metrics.mjs",
    _frameSha256: createHash("sha256").update(frameBytes).digest("hex"),
    _viewport: "2560×1440 content，deviceScaleFactor 1",
    frames,
  };
  writeFileSync(JSON_OUT, JSON.stringify(doc, null, 2) + "\n", "utf8");
  const count = Object.values(frames).reduce(
    (a, f) => a + Object.keys(f).length,
    0,
  );
  console.log(
    `✓ frame-metrics.json 已写：${Object.keys(frames).length} 帧 / ${count} 项读数`,
  );
  for (const id of FRAMES) if (!frames[id]) console.log(`! 帧 ${id} 缺失`);
}

/* ───────────────────────── lint ───────────────────────── */

function tokenDefs(css) {
  // 只认真定义行 `--x: 值;`：先剥掉 /* */ 注释，否则注释里写的示例
  // （`* --v0-accent-live: var(...)`）会被当成重复定义（本闸首轮就吃过这个假红）。
  // 重号只在「同一选择器 + 同一 @media 上下文」里算——`--v0-rail-w-live` 在 :root 和
  // @media(max-width:1919.98px) 的 :root 里各一次是有意的断点覆盖，不是静默覆盖（DT-2708）。
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const map = new Map();
  const dupes = [];
  const seen = new Map();
  const stack = [];
  let media = "";
  for (const raw of clean.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;
    const mediaOpen = line.match(/^@media[^{]*\{/);
    if (mediaOpen) {
      stack.push("@media");
      media = line.replace(/\{.*$/, "").trim();
      if (line.endsWith("}")) stack.pop();
      continue;
    }
    if (line.endsWith("{")) {
      stack.push(line.replace(/\{.*$/, "").trim());
      continue;
    }
    if (line.startsWith("}")) {
      const closed = stack.pop();
      if (closed === "@media" || stack.length === 0)
        media = stack.some((s) => s === "@media") ? media : "";
      continue;
    }
    const m = line.match(/(--v0-[a-z0-9-]+)\s*:\s*([^;]+);/);
    if (!m) continue;
    const [, name, rawVal] = m;
    const value = rawVal.trim();
    const px = parseFloat(value);
    const val = /^-?[\d.]+px$/.test(value) ? Math.round(px * 10) / 10 : value;
    const scope = (stack[stack.length - 1] || "") + "|" + media;
    const key = name + "@" + scope;
    if (seen.has(key)) {
      dupes.push({ name, first: seen.get(key), second: val, line: line });
    } else {
      seen.set(key, val);
    }
    if (!map.has(name)) map.set(name, val);
  }
  return { map, dupes };
}

function lint() {
  const red = [];
  const warn = [];
  if (!existsSync(JSON_OUT)) {
    red.push(
      "frame-metrics.json 不存在：先跑 `node scripts/frame-metrics.mjs dump`",
    );
    return report(red, warn);
  }
  const doc = JSON.parse(readFileSync(JSON_OUT, "utf8"));
  const sha = createHash("sha256").update(readFileSync(FRAME)).digest("hex");
  if (doc._frameSha256 !== sha) {
    red.push(
      "screens.html 改了但 frame-metrics.json 没重抽：跑 `node scripts/frame-metrics.mjs dump`",
    );
  }
  for (const id of FRAMES)
    if (!doc.frames?.[id]) red.push(`帧 ${id} 不在 json 里`);

  const { map: tokens, dupes } = tokenDefs(readFileSync(METRICS_CSS, "utf8"));
  for (const d of dupes) {
    red.push(
      `令牌重复定义：${d.name}（先 ${d.first} 后被 ${d.second} 盖掉）· ${d.line}`,
    );
  }

  for (const [token, frame, path] of TOKEN_MAP) {
    const frameVal = doc.frames?.[frame]?.[path];
    const tokenVal = tokens.get(token);
    if (tokenVal === undefined) {
      red.push(`令牌缺失：${token}（帧 ${frame}.${path} = ${frameVal}）`);
    } else if (frameVal === undefined) {
      red.push(`帧里没有 ${frame}.${path}（${token} 无从对照）`);
    } else if (isPx(tokenVal) && isPx(frameVal)) {
      if (Math.abs(parseFloat(tokenVal) - parseFloat(frameVal)) > 0.5) {
        red.push(`${token} = ${tokenVal}，帧 ${frame}.${path} = ${frameVal}`);
      }
    } else if (norm(tokenVal) !== norm(frameVal)) {
      // 非长度值（颜色 / padding 简写 / 字号串）按原样比：`15px 20px 5px` 与帧的
      // computed `15px 20px 5px` 必须一致，写成 `15px 20px 5px 0` 也会红。
      red.push(`${token} = ${tokenVal}，帧 ${frame}.${path} = ${frameVal}`);
    }
  }

  const shell = readFileSync(SHELL_CSS, "utf8");
  const block = shell.match(
    /\.pg-page\.flow-page[\s\S]*?\.pg-page\.flow-page \.fl-targets \{/,
  );
  const flowSeg = block ? block[0] : "";
  if (!flowSeg)
    red.push("v0-shell.css 里找不到 /flow 段（.pg-page.flow-page）");
  else {
    const mustVar = [
      [
        "fl-table",
        /\.fl-table\s*\{[^}]*padding:\s*0;/,
        "表格容器 padding 必须是 0（帧无内距）",
      ],
      [
        "fl-cell",
        /\.fl-cell[^}]*padding:\s*0 var\(--v0-cell-pad\)/,
        "单元格内距走 --v0-cell-pad",
      ],
      [
        "fl-head span",
        /\.fl-head > span[^}]*padding:\s*0 var\(--v0-cell-pad\)/,
        "表头单元格与行同一内距",
      ],
      ["fl-ops", /var\(--v0-col-ops\)/, "操作列走 --v0-col-ops"],
    ];
    for (const [, re, msg] of mustVar)
      if (!re.test(flowSeg)) red.push(`${msg}（/flow 段没绑上）`);
    for (const line of flowSeg.split(/\r?\n/)) {
      if (
        /\.fl-(table|head|row|cell)/.test(line) &&
        /\b(padding|gap):\s*[^\s;]*\d+px/.test(line)
      ) {
        warn.push(`字面量仍在：${line.trim()}`);
      }
    }
  }
  return report(red, warn);
}

function isPx(v) {
  return typeof v === "string" && /^-?[\d.]+px$/.test(v.trim());
}

/** 非长度值的比较口径：空白归一，颜色统一折算成 `rgb(r, g, b)`（#f1f6ff ↔ rgb(241, 246, 255) 是同一个色）。 */
function norm(v) {
  const s = String(v).trim().replace(/\s+/g, " ");
  const hex = s.match(/^#([0-9a-fA-F]{6})$/);
  if (hex) {
    const n = parseInt(hex[1], 16);
    return `rgb(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255})`;
  }
  const rgb = s.match(/^rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  if (rgb) return `rgb(${+rgb[1]}, ${+rgb[2]}, ${+rgb[3]})`;
  return s;
}

function report(red, warn) {
  if (warn.length) {
    console.log(`· 提醒（不拦提交，进报红清单分批消）：${warn.length} 条`);
    for (const w of warn) console.log("  - " + w);
  }
  if (red.length) {
    console.log(`✗ 帧一致性闸：${red.length} 处红`);
    for (const r of red) console.log("  - " + r);
    process.exit(1);
  }
  console.log(
    "✓ 帧一致性闸通过：令牌值 = 帧值、无重复令牌、/flow 表格段无字面量",
  );
}

const cmd = process.argv[2] || "lint";
if (cmd === "dump") await dump();
else if (cmd === "lint") lint();
else {
  console.log("用法：node scripts/frame-metrics.mjs [dump|lint]");
  process.exit(2);
}
