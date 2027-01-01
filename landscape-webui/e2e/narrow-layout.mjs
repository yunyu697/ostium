#!/usr/bin/env node
/**
 * 窄窗口侧栏真机量测闸（R-42ced2d9 / AGENTS.md §8.5）。
 *
 * 原文：「窄窗口不得出现横向滚动、按钮被裁切、图标与文字错位。」
 * 这一条在 AGENTS.md §8「窄窗口侧栏」里，判对象是窄窗口下的左侧栏
 * `nav#primary-navigation`（OstiumSiderBar.vue）：
 *   - 1100×900：901–1199 档的折叠图标轨道（is-compact，只露徽标）；
 *   - 760×900、390×844：≤900 档的抽屉（is-mobile），开抽屉后量「对象树」与「全部页面」两视图。
 * 页面正文不在本条口径内（页面级横溢是别的条目）。三句判据全靠渲染后被撑开才知道，必须真浏览器量：
 *
 *   A 横向滚动：nav 或 .rt-scroll 的 scrollWidth - clientWidth > 1；
 *     或任一可见按钮的 rect 超出 nav 左右边界 > 1px（nav overflow hidden，超出即被裁）。
 *   B 按钮被裁切：按钮自身 overflow hidden/clip 裁了内容（scrollWidth/clientHeight 超 clientWidth/clientHeight + 1），
 *     或被 nav 内某个 overflow hidden/clip 的祖先裁掉 > 1.5px；遇到 overflow auto/scroll 的祖先该轴不再往上判。
 *   C 图标与文字错位：.rt-obj 行里徽标（.rt-badge）与名称（.rt-nm）、读数（.rt-val）竖直中心差 > 1.5px，
 *     或两者横向重叠；折叠轨道只有徽标无文字，不判 C。
 *
 * 量的是「仓库当前源码」而不是 220 上现役的那份构建：脚本自己起 vite dev（cwd=landscape-webui，
 * 端口 NARROW_PORT 默认 5173，strictPort），把 /api、/ws 代理到 OSTIUM_BASE（默认 220）取真数据，
 * 量完就关。这样改了前端还没部署时闸也能先红；220 只当数据源。NARROW_SERVE=0 则不自己起站，
 * 直接量 OSTIUM_BASE 指向的那份（例：已在 WSL 手动起了 vite dev，指 127.0.0.1:5173）。
 *
 * 用法（220 可达、装了 @playwright/test 与 chromium、landscape-webui 装了依赖的机器上）：
 *   node landscape-webui/e2e/narrow-layout.mjs
 *   OSTIUM_BASE=https://10.0.0.220:8443 NARROW_REPORT=/tmp/narrow.json node landscape-webui/e2e/narrow-layout.mjs
 * 退出码：0 全过；1 有违规或起站/登录失败。报告 JSON 默认写系统临时目录。
 */
import { chromium, request } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawn } from "node:child_process";
import https from "node:https";

const BASE = (process.env.OSTIUM_BASE || "https://10.0.0.220:8443").replace(
  /\/$/,
  "",
);
const USER = process.env.OSTIUM_USER || "root";
const PASS = process.env.OSTIUM_PASS || "root";
const SETTLE = Number(process.env.NARROW_SETTLE_MS || 2200);
const OUT =
  process.env.NARROW_REPORT || join(tmpdir(), "ostium-narrow-layout.json");
const SERVE = process.env.NARROW_SERVE !== "0";
const PORT = Number(process.env.NARROW_PORT || 5173);
const WEBUI = resolve(dirname(fileURLToPath(import.meta.url)), "..");

let vite = null;
/** 起 vite dev 代理到 BASE；返回可量测的页面基址。 */
async function startVite() {
  const u = new URL(BASE);
  const env = {
    ...process.env,
    VITE_PROXY_ADDRESS: u.hostname,
    VITE_PROXY_PORT: u.port || (u.protocol === "https:" ? "443" : "80"),
    VITE_DEV_HOST: "127.0.0.1",
  };
  vite = spawn(
    "pnpm",
    ["exec", "vite", "--port", String(PORT), "--strictPort"],
    {
      cwd: WEBUI,
      env,
      stdio: "ignore",
      detached: true,
    },
  );
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    if (await probeUp()) return `https://127.0.0.1:${PORT}`;
    if (vite.exitCode !== null) break;
  }
  throw new Error(
    `vite dev 在 127.0.0.1:${PORT} 没起来（pnpm exec vite，cwd=${WEBUI}）`,
  );
}
/** 127.0.0.1:PORT 上是不是已经有 vite 的 200 响应。 */
function probeUp() {
  return new Promise((ok) => {
    const req = https.get(
      {
        host: "127.0.0.1",
        port: PORT,
        path: "/",
        rejectUnauthorized: false,
        timeout: 1500,
      },
      (res) => {
        res.resume();
        ok(res.statusCode === 200);
      },
    );
    req.on("error", () => ok(false));
    req.on("timeout", () => {
      req.destroy();
      ok(false);
    });
  });
}
/** 关 vite：先 SIGTERM 整组，等端口真的释放（最多 3 秒），再 SIGKILL 兜底。 */
async function stopVite() {
  if (!vite) return;
  const pid = vite.pid;
  try {
    process.kill(-pid, "SIGTERM");
  } catch {}
  for (let i = 0; i < 30 && (await probeUp()); i++)
    await new Promise((r) => setTimeout(r, 100));
  try {
    process.kill(-pid, "SIGKILL");
  } catch {}
  try {
    vite.kill("SIGKILL");
  } catch {}
  vite = null;
}

/** 量侧栏（nav#primary-navigation）当前状态；会被序列化进浏览器，不能引用外部变量。 */
function measureSidebar() {
  const nav = document.querySelector("nav#primary-navigation");
  if (!nav) return { err: "没有 nav#primary-navigation" };
  const vw = window.innerWidth;
  const r1 = (n) => Math.round(n * 10) / 10;
  const box = (el) => {
    const r = el.getBoundingClientRect();
    return {
      l: r.left,
      t: r.top,
      r: r.right,
      b: r.bottom,
      w: r.width,
      h: r.height,
    };
  };
  const sel = (el) => {
    let s = el.tagName.toLowerCase();
    const c = String(el.className || "")
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .join(".");
    return c ? `${s}.${c}` : s;
  };
  const txt = (el) =>
    (el.innerText || el.textContent || "")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 32);
  const visible = (el) => {
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden") return false;
    if (parseFloat(cs.opacity) === 0) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    if (r.right <= 0 || r.left >= vw) return false;
    return true;
  };

  const nr = box(nav);
  const scroller = nav.querySelector(".rt-scroll");
  const overflow = {
    nav: nav.scrollWidth - nav.clientWidth,
    scroll: scroller ? scroller.scrollWidth - scroller.clientWidth : 0,
    navBox: {
      w: r1(nr.w),
      l: r1(nr.l),
      r: r1(nr.r),
      sw: nav.scrollWidth,
      cw: nav.clientWidth,
    },
  };

  const buttons = Array.from(nav.querySelectorAll("button")).filter(visible);
  const clipped = [];
  for (const b of buttons) {
    const cs = getComputedStyle(b);
    const br = box(b);
    const overNav = Math.max(br.r - nr.r, nr.l - br.l);
    if (overNav > 1) {
      clipped.push({
        reason: "out-of-nav",
        el: sel(b),
        text: txt(b),
        over: r1(overNav),
      });
      continue;
    }
    if (/hidden|clip/.test(cs.overflowX) && b.scrollWidth > b.clientWidth + 1) {
      clipped.push({
        reason: "self-x",
        el: sel(b),
        text: txt(b),
        over: b.scrollWidth - b.clientWidth,
      });
      continue;
    }
    if (
      /hidden|clip/.test(cs.overflowY) &&
      b.scrollHeight > b.clientHeight + 1
    ) {
      clipped.push({
        reason: "self-y",
        el: sel(b),
        text: txt(b),
        over: b.scrollHeight - b.clientHeight,
      });
      continue;
    }
    let xDone = false;
    let yDone = false;
    let hit = null;
    let p = b.parentElement;
    while (p && p !== nav.parentElement && !(xDone && yDone)) {
      const pcs = getComputedStyle(p);
      const pr = box(p);
      if (!xDone) {
        if (/auto|scroll/.test(pcs.overflowX)) xDone = true;
        else if (/hidden|clip/.test(pcs.overflowX)) {
          xDone = true;
          const over = Math.max(br.r - pr.r, pr.l - br.l);
          if (over > 1.5)
            hit = { reason: "anc-x", anc: sel(p), over: r1(over) };
        }
      }
      if (!yDone && !hit) {
        if (/auto|scroll/.test(pcs.overflowY)) yDone = true;
        else if (/hidden|clip/.test(pcs.overflowY)) {
          yDone = true;
          const over = Math.max(br.b - pr.b, pr.t - br.t);
          if (over > 1.5)
            hit = { reason: "anc-y", anc: sel(p), over: r1(over) };
        }
      }
      p = p.parentElement;
    }
    if (hit) clipped.push({ ...hit, el: sel(b), text: txt(b) });
  }

  // C 图标与文字错位：对象树行（徽标 + 名称 + 读数）
  const misalign = [];
  const rows = Array.from(nav.querySelectorAll(".rt-obj")).filter(visible);
  for (const row of rows) {
    const badge = row.querySelector(".rt-badge");
    const nm = row.querySelector(".rt-nm");
    if (!badge || !nm || !visible(badge) || !visible(nm)) continue;
    const bb = box(badge);
    const nb = box(nm);
    const dy = r1(Math.abs((bb.t + bb.b) / 2 - (nb.t + nb.b) / 2));
    const overlapX = bb.r > nb.l + 0.5 && bb.l < nb.r - 0.5;
    if (dy > 1.5 || overlapX) {
      misalign.push({ el: "rt-obj", text: txt(nm), dy, overlapX });
      continue;
    }
    const val = row.querySelector(".rt-val");
    if (val && visible(val)) {
      const vb = box(val);
      const dyv = r1(Math.abs((vb.t + vb.b) / 2 - (nb.t + nb.b) / 2));
      if (dyv > 1.5 || vb.l < nb.l) {
        misalign.push({ el: "rt-val", text: txt(row), dy: dyv });
      }
    }
  }
  return {
    overflow,
    buttons: buttons.length,
    rows: rows.length,
    clipped,
    misalign,
  };
}

const report = [];
let token = "";
try {
  const api = await request.newContext({ ignoreHTTPSErrors: true });
  const login = await api.post(`${BASE}/api/auth/login`, {
    data: { username: USER, password: PASS },
  });
  token = (await login.json()).data?.token || "";
  if (!token) throw new Error(`登录 ${BASE} 没拿到 token`);
} catch (e) {
  console.error(`[narrow-layout] 真机 ${BASE} 登录失败：${e}`);
  process.exit(1);
}

const STATES = [
  { tag: "1100/rail", w: 1100, h: 900, kind: "rail" },
  { tag: "760/drawer", w: 760, h: 900, kind: "drawer" },
  { tag: "390/drawer", w: 390, h: 844, kind: "drawer" },
];

let PAGE_BASE = BASE;
if (SERVE) {
  try {
    PAGE_BASE = await startVite();
  } catch (e) {
    console.error(`[narrow-layout] ${e}`);
    process.exit(1);
  }
}
console.log(
  `[narrow-layout] 页面 ${PAGE_BASE}（${SERVE ? "vite dev，仓库当前源码" : "外部站点"}），数据 ${BASE}`,
);

const browser = await chromium.launch({
  headless: true,
  args: ["--ignore-certificate-errors"],
});
try {
  for (const st of STATES) {
    const ctx = await browser.newContext({
      viewport: { width: st.w, height: st.h },
      ignoreHTTPSErrors: true,
      deviceScaleFactor: 1,
    });
    await ctx.addInitScript(
      (v) => window.localStorage.setItem("LANDSCAPE_TOKEN", v),
      token,
    );
    const page = await ctx.newPage();
    const record = async (path, extra = {}) => {
      try {
        const m = await page.evaluate(measureSidebar);
        report.push({ tag: st.tag, path, ...extra, ...m });
      } catch (e) {
        report.push({
          tag: st.tag,
          path,
          ...extra,
          error: String(e).slice(0, 200),
        });
      }
    };
    try {
      await page.goto(`${PAGE_BASE}/`, { waitUntil: "domcontentloaded" });
      await page.waitForTimeout(SETTLE);
      if (st.kind === "rail") {
        await record("/#rail");
      } else {
        const toggle = page
          .locator(".app-header button[aria-expanded]")
          .first();
        if (!(await toggle.count())) {
          report.push({
            tag: st.tag,
            path: "/#drawer",
            error: "没找到侧栏抽屉按钮",
          });
        } else {
          await toggle.click();
          await page.waitForTimeout(600);
          await record("/#drawer-tree");
          const allbtn = page
            .locator("nav#primary-navigation .rt-allbtn")
            .first();
          if (await allbtn.count()) {
            await allbtn.click();
            await page.waitForTimeout(500);
            await record("/#drawer-all");
          } else {
            report.push({
              tag: st.tag,
              path: "/#drawer-all",
              error: "没找到「全部页面」入口",
            });
          }
        }
      }
    } catch (e) {
      report.push({ tag: st.tag, path: "/", error: String(e).slice(0, 200) });
    }
    await ctx.close();
  }
} finally {
  await browser.close();
  await stopVite();
}

const bad = report.filter(
  (r) =>
    r.error ||
    (r.overflow && (r.overflow.nav > 1 || r.overflow.scroll > 1)) ||
    (r.clipped && r.clipped.length) ||
    (r.misalign && r.misalign.length),
);
writeFileSync(OUT, JSON.stringify(report, null, 1));
console.log(
  `[narrow-layout] 量 ${report.length} 个侧栏状态（${STATES.map((s) => s.tag).join(" / ")}）→ 违规 ${bad.length} 处；报告 ${OUT}`,
);
for (const r of bad) {
  const bits = [];
  if (r.error) bits.push(`err ${r.error}`);
  if (r.overflow && (r.overflow.nav > 1 || r.overflow.scroll > 1))
    bits.push(`overflow nav=${r.overflow.nav} scroll=${r.overflow.scroll}`);
  for (const c of r.clipped || [])
    bits.push(
      `clipped ${c.reason} ${c.el} "${c.text}"${c.anc ? " by " + c.anc : ""} over=${c.over ?? ""}`,
    );
  for (const m of r.misalign || [])
    bits.push(
      `misalign ${m.el} "${m.text}" dy=${m.dy}${m.overlapX ? " overlapX" : ""}`,
    );
  console.log(`  ✗ ${r.tag} ${r.path} · ${bits.join(" | ")}`);
}
for (const r of report.filter((x) => !bad.includes(x))) {
  console.log(
    `  ✓ ${r.tag} ${r.path} · 按钮 ${r.buttons} 行 ${r.rows} · nav 溢出 ${r.overflow.nav} scroll 溢出 ${r.overflow.scroll}`,
  );
}
process.exit(bad.length ? 1 : 0);
