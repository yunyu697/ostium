/**
 * 设计一致性审计（DPP：期望值取自设计稿实测，不手写尺寸）。
 *
 * 流程：同一浏览器 → 打开 design-baseline 对应视口的设计 HTML，量每个映射的 design 选择器
 *      → 打开应用对应路由，量 app 选择器 → 按 gate.geometryTolerancePx 比对 → 出报告。
 *
 * 用法：
 *   DESIGN_AUDIT_URL=https://10.0.0.220:443 DESIGN_AUDIT_TOKEN=<jwt> node e2e/design-audit.mjs
 *   node e2e/design-audit.mjs --local      # 量 dist/index.html（无后端数据时的退化形态）
 *
 * 退出码：0 全通过；1 有差异或运行失败。报告写 design/render-audit/audit.{md,json}。
 */
import { spawn } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { tmpdir } from "node:os";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const cfg = JSON.parse(
  readFileSync(join(root, "design/parity.config.json"), "utf8"),
);
const targets = JSON.parse(
  readFileSync(join(root, "design/audit-targets.json"), "utf8"),
);
const contract = JSON.parse(
  readFileSync(join(root, "design/design-contract.json"), "utf8"),
);
const CONTRACT_TOKENS = Object.fromEntries(
  (contract.themes?.hig?.light?.tokens || []).map((t) => [t.name, t.value]),
);
const tol = cfg.gate?.geometryTolerancePx ?? 2;

const LOCAL = process.argv.includes("--local");
const BASE = (process.env.DESIGN_AUDIT_URL || "http://127.0.0.1:443").replace(
  /\/$/,
  "",
);
const TOKEN = process.env.DESIGN_AUDIT_TOKEN || "";
const PORT = Number(process.env.DESIGN_AUDIT_PORT || 9444);
const PROFILE = join(tmpdir(), `design-audit-${Date.now()}`);
const CHROME =
  process.env.CHROME_PATH ||
  [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ].find((p) => existsSync(p)) ||
  "google-chrome";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const chrome = spawn(
  CHROME,
  [
    "--headless=new",
    `--remote-debugging-port=${PORT}`,
    "--ignore-certificate-errors",
    "--hide-scrollbars",
    "--no-first-run",
    "--disable-extensions",
    `--user-data-dir=${PROFILE}`,
    "about:blank",
  ],
  { stdio: "ignore" },
);

async function targetWs() {
  for (let i = 0; i < 40; i++) {
    try {
      const list = await (
        await fetch(`http://127.0.0.1:${PORT}/json/list`)
      ).json();
      const page = list.find((t) => t.type === "page");
      if (page) return page.webSocketDebuggerUrl;
    } catch {
      /* 等 Chrome 起来 */
    }
    await sleep(250);
  }
  throw new Error("Chrome CDP 未就绪");
}

let id = 0;
const pending = new Map();
function rpc(ws, method, params = {}) {
  const mid = ++id;
  ws.send(JSON.stringify({ id: mid, method, params }));
  return new Promise((res, rej) => {
    pending.set(mid, { res, rej });
    setTimeout(() => {
      if (pending.has(mid)) {
        pending.delete(mid);
        rej(new Error(`${method} 超时`));
      }
    }, 20000);
  });
}

const PROPS = targets.props;
const PROBE = `(pairs) => pairs.map(p => {
  const el = document.querySelector(p.sel);
  if (!el) return { key: p.key, found: false };
  const cs = getComputedStyle(el);
  const box = el.getBoundingClientRect();
  const v = {};
  for (const prop of p.props) {
    v[prop] = prop === "width" ? Math.round(box.width * 100) / 100
      : prop === "height" ? Math.round(box.height * 100) / 100
      : cs[prop];
  }
  return { key: p.key, found: true, v };
})`;

const near = (a, b) => {
  const na = parseFloat(a);
  const nb = parseFloat(b);
  if (Number.isFinite(na) && Number.isFinite(nb)) {
    // 胶囊圆角：999 / 9999 都等同「≥ 半高」，不做数值差比较
    if (na >= 100 && nb >= 100) return true;
    return Math.abs(na - nb) <= tol;
  }
  return String(a).trim() === String(b).trim();
};

const rows = [];

try {
  const ws = new WebSocket(await targetWs());
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = rej;
  });
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { res, rej } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
    }
  };
  await rpc(ws, "Page.enable");
  await rpc(ws, "Runtime.enable");

  const measure = async (url, pairs, waitMs, side) => {
    await rpc(ws, "Page.navigate", { url });
    await sleep(waitMs);
    const probe = pairs.map((m) => ({
      key: m.key,
      sel: m[side],
      props: m.props || PROPS,
    }));
    const raw = await rpc(ws, "Runtime.evaluate", {
      expression: `(${PROBE})(${JSON.stringify(probe)})`,
      returnByValue: true,
    });
    const result = raw.result;
    return Object.fromEntries((result.value || []).map((r) => [r.key, r]));
  };

  for (const c of targets.cases) {
    await rpc(ws, "Emulation.setDeviceMetricsOverride", {
      width: c.width,
      height: c.height,
      deviceScaleFactor: 1,
      mobile: false,
    });

    const designFile = c.design;
    if (!existsSync(join(root, designFile))) {
      rows.push({
        case: c.name,
        key: "-",
        prop: "-",
        design: "缺失",
        app: designFile,
        pass: false,
      });
      continue;
    }
    const design = await measure(
      pathToFileURL(join(root, designFile)).href,
      c.maps,
      1200,
      "design",
    );

    let app;
    if (LOCAL) {
      app = await measure(
        pathToFileURL(join(root, cfg.app.dist, cfg.app.url.replace(/^\//, "")))
          .href,
        c.maps,
        2500,
        "app",
      );
    } else {
      if (TOKEN) {
        await rpc(ws, "Page.navigate", { url: `${BASE}/login` });
        await sleep(2500);
        await rpc(ws, "Runtime.evaluate", {
          expression: `localStorage.setItem("LANDSCAPE_TOKEN", ${JSON.stringify(TOKEN)})`,
        });
      }
      if (c.storage) {
        for (const [k, v] of Object.entries(c.storage)) {
          await rpc(ws, "Runtime.evaluate", {
            expression: `localStorage.setItem(${JSON.stringify(k)}, ${JSON.stringify(v)})`,
          });
        }
      }
      app = await measure(`${BASE}${c.path}`, c.maps, c.waitMs ?? 6000, "app");
    }
    if (c.storage) {
      // 清掉用例注入的偏好，避免影响后续用例
      for (const k of Object.keys(c.storage)) {
        await rpc(ws, "Runtime.evaluate", {
          expression: `localStorage.removeItem(${JSON.stringify(k)})`,
        });
      }
    }

    // 合同令牌用例：期望值取自 design-contract.json（源自官方 kit），不手写。
    if (c.contract?.length) {
      const pairs = c.contract.map((x) => ({
        key: `${x.key}|${x.prop}|${x.token}`,
        sel: x.sel,
        props: [x.prop],
      }));
      const raw = await rpc(ws, "Runtime.evaluate", {
        expression: `(${PROBE})(${JSON.stringify(pairs)})`,
        returnByValue: true,
      });
      const got = Object.fromEntries(
        (raw.result?.value || []).map((r) => [r.key, r]),
      );
      for (const x of c.contract) {
        const k = `${x.key}|${x.prop}|${x.token}`;
        const expected = CONTRACT_TOKENS[x.token];
        const a = got[k]?.found ? got[k].v[x.prop] : "(应用无此元素)";
        rows.push({
          case: c.name,
          key: x.key,
          prop: x.prop,
          design:
            expected === undefined
              ? `(合同无 ${x.token})`
              : `${expected} · ${x.token}`,
          app: a,
          pass: expected !== undefined && got[k]?.found && near(expected, a),
        });
      }
    }

    // 行为/结构断言：数值 token 覆盖不到的地方（选中态归属、分区线、文案），用固定判据兜回归。
    if (c.styles?.length) {
      const evalJS = async (expr) =>
        (
          await rpc(ws, "Runtime.evaluate", {
            expression: expr,
            returnByValue: true,
          })
        ).result?.value;
      if (c.click) {
        await evalJS(
          `document.querySelector(${JSON.stringify(c.click)})?.click(); true`,
        );
        await sleep(c.clickWaitMs ?? 600);
      }
      for (const s of c.styles) {
        const sel = JSON.stringify(s.sel);
        let got = "(无元素)";
        let want = "";
        let pass = false;
        if (s.absentAttr) {
          // 必须区分「元素不存在」与「属性不存在」，否则选择器写错也会判绿。
          const v = await evalJS(
            `(() => { const el = document.querySelector(${sel}); if (!el) return "(无元素)"; return el.getAttribute(${JSON.stringify(s.absentAttr)}) ?? null; })()`,
          );
          got = v === null || v === undefined ? "null" : String(v);
          want = "属性不存在";
          pass = got === "null";
        } else if (s.attr) {
          const v = await evalJS(
            `(() => { const el = document.querySelector(${sel}); if (!el) return "(无元素)"; return el.getAttribute(${JSON.stringify(s.attr)}) ?? null; })()`,
          );
          got = v === null || v === undefined ? "null" : String(v);
          want = String(s.equals);
          pass = got === want;
        } else if (s.text !== undefined) {
          const v = await evalJS(
            `document.querySelector(${sel})?.textContent.trim() ?? "(无元素)"`,
          );
          got = String(v);
          const options = Array.isArray(s.text) ? s.text : [s.text];
          want = options.join(" | ");
          pass = options.includes(got);
        } else {
          const v = await evalJS(
            `(() => { const el = document.querySelector(${sel}); return el ? getComputedStyle(el)[${JSON.stringify(s.prop)}] : "(无元素)"; })()`,
          );
          got = String(v);
          if (s.notEquals !== undefined) {
            want = `≠ ${s.notEquals}`;
            pass = got !== String(s.notEquals) && got !== "(无元素)";
          } else {
            want = String(s.equals);
            pass = got === want;
          }
        }
        rows.push({
          case: c.name,
          key: s.key,
          prop: s.prop || s.attr || (s.absentAttr ? s.absentAttr : "text"),
          design: want,
          app: got,
          pass,
        });
      }
    }

    for (const m of c.maps) {
      for (const prop of m.props || PROPS) {
        const d = design[m.key]?.found
          ? design[m.key].v[prop]
          : "(设计稿无此元素)";
        const a = app[m.key]?.found ? app[m.key].v[prop] : "(应用无此元素)";
        rows.push({
          case: c.name,
          key: m.key,
          prop,
          design: d,
          app: a,
          pass: design[m.key]?.found && app[m.key]?.found && near(d, a),
        });
      }
    }
  }
  ws.close();
} catch (err) {
  rows.push({
    case: "harness",
    key: "-",
    prop: "-",
    design: "-",
    app: String(err?.message || err),
    pass: false,
  });
} finally {
  chrome.kill();
  try {
    rmSync(PROFILE, { recursive: true, force: true });
  } catch {
    /* 删不掉不影响结果 */
  }
}

const failed = rows.filter((r) => !r.pass);
const md = [
  "# 渲染审计",
  "",
  `- 目标：${LOCAL ? "dist/index.html（本地）" : BASE}`,
  `- 设计基准：${[...new Set(targets.cases.map((c) => c.design))].join("、")}`,
  `- 容差：±${tol}px（几何）/ 其余精确匹配`,
  `- 时间：${new Date().toISOString()}`,
  `- 结果：${rows.length - failed.length}/${rows.length} 通过`,
  "",
  "| 用例 | 映射 | 属性 | 设计稿 | 应用 | 结论 |",
  "| --- | --- | --- | --- | --- | --- |",
  ...rows.map(
    (r) =>
      `| ${r.case} | ${r.key} | ${r.prop} | ${r.design} | ${r.app} | ${r.pass ? "通过" : "**不符**"} |`,
  ),
  "",
  failed.length
    ? "## 未达标项\n\n" +
      failed
        .map(
          (r) =>
            `- ${r.case} / ${r.key} / ${r.prop}：设计 ${r.design}，实测 ${r.app}`,
        )
        .join("\n") +
      "\n"
    : "0 项未达标。\n",
].join("\n");

const outDir = join(root, "design/render-audit");
mkdirSync(outDir, { recursive: true });
writeFileSync(join(outDir, "audit.md"), md, "utf8");
writeFileSync(
  join(outDir, "audit.json"),
  JSON.stringify(
    {
      base: LOCAL ? "local" : BASE,
      at: new Date().toISOString(),
      tolerance: tol,
      rows,
    },
    null,
    2,
  ),
  "utf8",
);
console.log(md);
console.log(failed.length ? `[fail] ${failed.length} 项不符` : "[ok] 全部通过");
process.exit(failed.length ? 1 : 0);
