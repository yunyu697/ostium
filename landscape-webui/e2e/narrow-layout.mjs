#!/usr/bin/env node
/**
 * 窄窗口真机量测闸（R-42ced2d9 / AGENTS.md §8.5）：侧栏 5 状态 + 全站页面 43 路由 × 1440/760/390 三档。
 *
 * 原文：「窄窗口不得出现横向滚动、按钮被裁切、图标与文字错位。」
 * 两段口径：
 *
 * 一、侧栏（§8「窄窗口侧栏」）：对象是 `nav#primary-navigation`（OstiumSiderBar.vue）——
 *   - 1100×900：901–1199 档的折叠图标轨道（is-compact，只露徽标）；
 *   - 760×900、390×844：≤900 档的抽屉（is-mobile），开抽屉后量「对象树」与「全部页面」两视图。
 *   A 横向滚动：nav 或 .rt-scroll 的 scrollWidth - clientWidth > 1；
 *     或任一可见按钮的 rect 超出 nav 左右边界 > 1px（nav overflow hidden，超出即被裁）。
 *   B 按钮被裁切：按钮自身 overflow hidden/clip 裁了内容，或被 nav 内 hidden/clip 祖先裁掉 > 1.5px；
 *     遇到 overflow auto/scroll 的祖先该轴不再往上判。
 *   C 图标与文字错位：.rt-obj 行里徽标与名称、读数竖直中心差 > 1.5px，或两者横向重叠。
 *   D 展开态分组：.rt-grp / .rt-grp--sub / .rt-obj 各类别内左右边缘与内距一致，组与行 computed border 全 0。
 *
 * 二、页面（§8.5 页面级）：src/router/index.ts 里的静态路由（去 `/`、`/login`、`/unavailable`、参数/通配路由，
 *   共 43 条）× 1440×900、760×900、390×844 三档（NARROW_PAGE_WIDTHS 可覆盖），在 SPA 内逐条切路由量 `#main-content`：
 *   A 横向滚动：documentElement/body 或主滚动容器（.n-scrollbar-container）scrollWidth - clientWidth > 1；
 *     报告附最深的越界元素（跳过位于 overflow-x auto/scroll 祖先内的：那是组件自带的表内横滚，不算页面横溢）。
 *   B 按钮被裁切：与侧栏同判据，对象是页面内可见 button（跳过侧栏）。
 *   C 图标与文字错位：页面内 .n-button 的 .n-button__icon 与单行 .n-button__content 竖直中心差 > 2px 或横向重叠。
 *   D 左边缘：可见 .pg-page 的直接块级子项左缘两两差 > 1px；同层列表项（li、tr、item/row/entry/rule/option 类）左缘差 > 1px。
 *   D3 页边距：可见 .pg-page 相对 #main-content 左右留白各 ≥12px，不得被压缩。
 *   E 卡片网格：含 2+ 可见卡片子项的 grid，仅当存在同行卡片对时才判对齐；不得 align-items: stretch/normal，同行卡片顶差 ≤ 1px；flex-grow>0 的分栏工作区不判。
 *     卡片子项含 .n-card/.pg-card/card 类，或无 card 类名但圆角≥6、内距≥8、背景等于 --hig-card 或有阴影的自绘卡片。
 *   F 开关：可见 .n-switch__rail 统一 40×22（±1），不得被拉成长胶囊或压扁；开关轨道不得与任何可见叶子文字相交。
 *   G 设置行：Config 可见 .cfg-page .n-form-item 上下内距 16px、非末行有底分隔；
 *     全站标准 .form-row 行高 ≥70、flex gap=11、非 .form-grid 末行有底分隔（含统一分隔线与间距）。
 *
 * 四、真实运行截图（R-b011e01f）：/apps（应用列表）、/apps/mihomo（应用详情）、/config（设置页）
 *   在 1440/760/390 三档与 1100/760/390 侧栏状态各截一张真实页面 PNG（fullPage，写系统临时目录，
 *   不入库），逐张校验 PNG 签名、宽度等于视口、高度正常、字节非空并写入报告。
 *
 * 三、主题（R-22008beb）：light/dark × 5 个强调色预设，在 /geo/domain 真实渲染下读根变量与计算样式：
 *   A data-theme 与请求一致、data-skin=hig、meta theme-color=--hig-window；
 *   B --hig-accent/--hig-on-accent/--hig-accent-on-tint 与 --m3-primary/--m3-on-primary 桥接一致；
 *   C 顶栏背景=window、.n-layout 背景=canvas、可见 .n-card 背景=card；
 *   D on-accent 对 accent、accent-on-tint 对 selected 叠 card 的对比度均 ≥4.5。
 *
 * 五、物理链路三态截图（R-899dc4a8）：/topology 注入 LinkDiagnosticsSnapshot 的 normal、带历史、断链
 *   三态 × 1440/760/390 各截一张真实运行 PNG（9 张，写系统临时目录、不入库）；异常态校验节点/移动卡
 *   红边框、红色「链路断开」与详情 ld-alert[data-tone=err] 提示，normal 与带历史态校验无告警条。
 *
 * 量的是「仓库当前源码」而不是 220 上现役的那份构建：脚本自己起 vite dev（cwd=landscape-webui，
 * 端口 NARROW_PORT 默认 5173，strictPort），把 /api、/ws 代理到 OSTIUM_BASE（默认 220）取真数据，
 * 量完就关。这样改了前端还没部署时闸也能先红；220 只当数据源。NARROW_SERVE=0 则不自己起站，
 * 直接量 OSTIUM_BASE 指向的那份（例：已在 WSL 手动起了 vite dev，指 127.0.0.1:5173）。
 *
 * 用法（220 可达、装了 @playwright/test 与 chromium、landscape-webui 装了依赖的机器上）：
 *   node landscape-webui/e2e/narrow-layout.mjs
 *   OSTIUM_BASE=https://10.0.0.220:8443 NARROW_REPORT=/tmp/narrow.json node landscape-webui/e2e/narrow-layout.mjs
 *   NARROW_PAGE_WIDTHS=390x844 NARROW_PAGE_SETTLE_MS=800 node landscape-webui/e2e/narrow-layout.mjs（只跑 390 档）
 * 退出码：0 全过；1 有违规或起站/登录失败。报告 JSON 默认写系统临时目录。
 */
import { chromium, request } from "@playwright/test";
import { writeFileSync, readFileSync, mkdirSync } from "node:fs";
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
const SHOT_DIR =
  process.env.NARROW_SHOT_DIR || join(tmpdir(), "ostium-narrow-shots");
const SHOT_ROUTES = ["/apps", "/apps/mihomo", "/config"];
const LINK_DIAG_SCENARIOS = ["normal", "history", "down"];
const LINK_DIAG_IFACE = process.env.NARROW_LINK_IFACE || "ens18";

/** 截一张真实运行页面并校验 PNG 头、宽高与非空；截图只写临时目录，不入库。 */
async function captureShot(page, name, width) {
  const path = join(SHOT_DIR, `${name}.png`);
  await page.screenshot({ path, fullPage: true });
  const buf = readFileSync(path);
  if (
    buf.length < 10000 ||
    buf[0] !== 0x89 ||
    buf[1] !== 0x50 ||
    buf[2] !== 0x4e ||
    buf[3] !== 0x47
  ) {
    throw new Error(`真实运行截图无效 ${name} bytes=${buf.length}`);
  }
  const w = buf.readUInt32BE(16);
  const h = buf.readUInt32BE(20);
  if (w !== width) {
    throw new Error(`真实运行截图宽度 ${w}≠${width} ${name}`);
  }
  if (h < 300) {
    throw new Error(`真实运行截图高度 ${h} 异常 ${name}`);
  }
  return { path, width: w, height: h, bytes: buf.length };
}

/** 把 220 真实 link-diagnostics 响应改成验收三态之一；返回被注入的物理接口名。 */
function mutateLinkSnapshot(payload, scenario, ifaceName) {
  const snapshot = payload?.data ?? payload;
  if (!snapshot || !Array.isArray(snapshot.interfaces)) return "";
  const target =
    snapshot.interfaces.find(
      (item) => item.name === ifaceName && item.physical === true,
    ) || snapshot.interfaces.find((item) => item.physical === true);
  if (!target) return "";
  Object.assign(target, {
    physical: true,
    carrier: true,
    operstate: "up",
    link_detected: true,
    speed_mbps: 1000,
    duplex: "full",
    auto_negotiation: true,
    crc_errors: 0,
    notes: [],
  });
  target.stats = {
    ...(target.stats || {}),
    rx_errors: 0,
    tx_errors: 0,
    collisions: 0,
  };
  snapshot.available = true;
  snapshot.read_error = null;
  snapshot.ethtool = { available: true, version: "6.1", reason: null };
  snapshot.history = [];
  snapshot.monitor = {
    last_poll_at: Math.floor(Date.now() / 1000),
    last_error: null,
  };
  if (scenario === "history") {
    const now = Math.floor(Date.now() / 1000);
    snapshot.history = [
      {
        at: now - 120,
        iface: target.name,
        transition: "down",
        carrier: false,
        carrier_changes: 3,
        speed_mbps: null,
        duplex: null,
        rx_errors: 0,
        tx_errors: 0,
        rx_dropped: 0,
        tx_dropped: 0,
      },
      {
        at: now - 60,
        iface: target.name,
        transition: "up",
        carrier: true,
        carrier_changes: 4,
        speed_mbps: 1000,
        duplex: "full",
        rx_errors: 0,
        tx_errors: 0,
        rx_dropped: 0,
        tx_dropped: 0,
      },
    ];
  } else if (scenario === "down") {
    Object.assign(target, {
      carrier: false,
      operstate: "down",
      link_detected: false,
      speed_mbps: null,
      duplex: null,
      auto_negotiation: null,
      crc_errors: null,
    });
  }
  return target.name;
}

/** 在 /topology 打开目标接口的详情并量三态可见判据；会被序列化进浏览器。 */
function measureLinkDiagState({ scenario, target, width }) {
  const issues = [];
  const visible = (el) => {
    if (!el) return false;
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return (
      cs.display !== "none" &&
      cs.visibility !== "hidden" &&
      parseFloat(cs.opacity) !== 0 &&
      r.width > 0 &&
      r.height > 0
    );
  };
  const colorOfVar = (name) => {
    const probe = document.createElement("span");
    probe.style.color = `var(${name})`;
    probe.style.display = "none";
    document.body.appendChild(probe);
    const color = getComputedStyle(probe).color;
    probe.remove();
    return color;
  };
  const errColor = colorOfVar("--hig-err");
  const section = document.querySelector(
    '[data-testid="physical-link-section"]',
  );
  if (!visible(section)) issues.push("详情缺少可见的物理链路区");
  let card = null;
  let statusEl = null;
  let layout = "";
  const node =
    Array.from(document.querySelectorAll(".topology-node")).find(
      (item) =>
        (item.querySelector(".topology-node__nm")?.textContent || "").trim() ===
        target,
    ) || null;
  const row =
    Array.from(document.querySelectorAll(".mt-card")).find(
      (item) =>
        (item.querySelector(".mt-name")?.textContent || "").trim() === target,
    ) || null;
  if (node) {
    layout = "desktop";
    card = node.querySelector(".topology-node__card") || null;
    statusEl = node.querySelector(".topology-node__st") || null;
  } else if (row) {
    layout = "mobile";
    card = row;
    statusEl = row.querySelector(".mt-state") || null;
  } else {
    issues.push(`拓扑页找不到接口节点 ${target}`);
  }
  const tone = card?.getAttribute("data-link-tone") || "";
  const statusText = (statusEl?.textContent || "").replace(/\s+/g, " ").trim();
  const statusTone = statusEl?.getAttribute("data-tone") || "";
  const statusColor = statusEl ? getComputedStyle(statusEl).color : "";
  const cardBorder = card ? getComputedStyle(card).borderTopColor : "";
  const badge = card?.querySelector('[data-testid="topology-link-badge"]');
  const alert = section?.querySelector(".ld-alert") || null;
  const alertTone = alert?.getAttribute("data-tone") || "";
  const alertText = (alert?.textContent || "").replace(/\s+/g, " ").trim();
  const alertBorder = alert ? getComputedStyle(alert).borderTopColor : "";
  const historyCount = section
    ? section.querySelectorAll('[data-testid="link-history-event"]').length
    : 0;
  if (scenario === "down") {
    if (tone !== "err")
      issues.push(`异常态节点卡 data-link-tone=${tone || "∅"} 应为 err`);
    if (!statusText.includes("链路断开"))
      issues.push(`异常态状态徽标「${statusText}」缺「链路断开」`);
    if (statusTone !== "err")
      issues.push(`异常态状态徽标 data-tone=${statusTone || "∅"} 应为 err`);
    if (statusColor !== errColor)
      issues.push(
        `异常态状态徽标颜色 ${statusColor} 不是 --hig-err ${errColor}`,
      );
    if (!visible(alert) || alertTone !== "err")
      issues.push("异常态详情缺 ld-alert[data-tone=err]");
    if (!alertText.includes("物理载波断开") || !alertText.includes("网线"))
      issues.push(`异常态详情提示「${alertText}」缺断开/网线说明`);
  } else {
    if (tone !== "ok")
      issues.push(`${scenario} 态节点卡 data-link-tone=${tone || "∅"} 应为 ok`);
    if (!visible(badge) || badge.getAttribute("data-tone") !== "ok")
      issues.push(`${scenario} 态节点链路徽标应为可见 ok`);
    if (visible(alert))
      issues.push(`${scenario} 态不应出现告警条 ${alertText}`);
    if (scenario === "history") {
      if (historyCount < 1) issues.push("带历史态未渲染载波历史行");
    } else if (historyCount !== 0) {
      issues.push(`normal 态不应有载波历史行 count=${historyCount}`);
    }
  }
  return {
    scenario,
    target,
    width,
    layout,
    tone,
    statusText,
    statusTone,
    statusColor,
    cardBorder,
    alertTone,
    alertText,
    alertBorder,
    historyCount,
    badgeTone: badge?.getAttribute("data-tone") || "",
    violations: issues,
  };
}

/** 断链态点击前单独量节点/移动卡红边框与红色「链路断开」；会被序列化进浏览器。 */
function measureLinkDiagDownNode({ target }) {
  const issues = [];
  const visible = (el) => {
    if (!el) return false;
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return (
      cs.display !== "none" &&
      cs.visibility !== "hidden" &&
      parseFloat(cs.opacity) !== 0 &&
      r.width > 0 &&
      r.height > 0
    );
  };
  const probe = document.createElement("span");
  probe.style.color = "var(--hig-err)";
  probe.style.display = "none";
  document.body.appendChild(probe);
  const errColor = getComputedStyle(probe).color;
  probe.remove();
  const node =
    Array.from(document.querySelectorAll(".topology-node")).find(
      (item) =>
        (item.querySelector(".topology-node__nm")?.textContent || "").trim() ===
        target,
    ) || null;
  const row =
    Array.from(document.querySelectorAll(".mt-card")).find(
      (item) =>
        (item.querySelector(".mt-name")?.textContent || "").trim() === target,
    ) || null;
  let layout = "";
  let card = null;
  let statusEl = null;
  if (node) {
    layout = "desktop";
    card = node.querySelector(".topology-node__card") || null;
    statusEl = node.querySelector(".topology-node__st") || null;
  } else if (row) {
    layout = "mobile";
    card = row;
    statusEl = row.querySelector(".mt-state") || null;
  } else {
    issues.push(`拓扑页找不到接口节点 ${target}`);
  }
  const tone = card?.getAttribute("data-link-tone") || "";
  const statusText = (statusEl?.textContent || "").replace(/\s+/g, " ").trim();
  const statusTone = statusEl?.getAttribute("data-tone") || "";
  const statusColor = statusEl ? getComputedStyle(statusEl).color : "";
  const cardBorder = card ? getComputedStyle(card).borderTopColor : "";
  if (tone !== "err")
    issues.push(`异常态节点卡 data-link-tone=${tone || "∅"} 应为 err`);
  if (!statusText.includes("链路断开"))
    issues.push(`异常态状态徽标「${statusText}」缺「链路断开」`);
  if (statusTone !== "err")
    issues.push(`异常态状态徽标 data-tone=${statusTone || "∅"} 应为 err`);
  if (statusColor !== errColor)
    issues.push(`异常态状态徽标颜色 ${statusColor} 不是 --hig-err ${errColor}`);
  if (!visible(card)) issues.push("异常态节点卡不可见");
  return {
    layout,
    tone,
    statusText,
    statusTone,
    statusColor,
    cardBorder,
    violations: issues,
  };
}

/** 等拓扑节点/移动卡出现并可点；返回该 ElementHandle。 */
async function waitTopologyNode(page, target) {
  let el = null;
  for (let i = 0; i < 80; i++) {
    const handle = await page.evaluateHandle((name) => {
      const labels = Array.from(
        document.querySelectorAll(".topology-node__nm, .mt-name"),
      );
      const label = labels.find(
        (item) => (item.textContent || "").trim() === name,
      );
      return label?.closest(".topology-node, .mt-card") || null;
    }, target);
    el = handle.asElement();
    if (el && (await el.isVisible())) break;
    await page.waitForTimeout(100);
  }
  if (!el) throw new Error(`/topology 找不到接口节点 ${target}`);
  return el;
}

/** 点开 /topology 里目标接口详情；带历史/断链态把证据滚进视口再截图。 */
async function openLinkDiagState(page, target, scenario) {
  const el = await waitTopologyNode(page, target);
  await el.scrollIntoViewIfNeeded();
  await el.click();
  await page.waitForTimeout(250);
  const section = page.locator('[data-testid="physical-link-section"]').first();
  await section.waitFor({ state: "visible", timeout: 10000 });
  if (scenario === "history") {
    const row = page.locator('[data-testid="link-history-event"]').first();
    await row.waitFor({ state: "visible", timeout: 5000 });
    await row.scrollIntoViewIfNeeded();
  } else if (scenario === "down") {
    const alert = page.locator('.ld-alert[data-tone="err"]').first();
    await alert.waitFor({ state: "visible", timeout: 5000 });
    await alert.scrollIntoViewIfNeeded();
  } else {
    await section.scrollIntoViewIfNeeded();
  }
  await page.waitForTimeout(150);
}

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
  // D 展开态分组（§8.2）：标题 / 子分组 / 子项的左右边缘与内距一致，组与行不得有边框
  const groupAudit = { groups: 0, rows: rows.length, violations: [] };
  const edgeSig = (el) => {
    const cs = getComputedStyle(el);
    const b = box(el);
    return {
      l: r1(b.l),
      r: r1(b.r),
      pl: r1(parseFloat(cs.paddingLeft) || 0),
      pr: r1(parseFloat(cs.paddingRight) || 0),
      bw: [
        cs.borderTopWidth,
        cs.borderRightWidth,
        cs.borderBottomWidth,
        cs.borderLeftWidth,
      ].map((v) => r1(parseFloat(v) || 0)),
    };
  };
  const auditSet = (kind, els) => {
    if (!els.length) return;
    const first = edgeSig(els[0]);
    for (const el of els) {
      const s = edgeSig(el);
      const borders = s.bw.some((w) => w > 0);
      if (borders) groupAudit.violations.push(`${kind} 有边框`);
      if (
        Math.abs(s.l - first.l) > 0.5 ||
        Math.abs(s.r - first.r) > 0.5 ||
        Math.abs(s.pl - first.pl) > 0.5 ||
        Math.abs(s.pr - first.pr) > 0.5
      ) {
        groupAudit.violations.push(
          `${kind} 缩进不一致 ${JSON.stringify({ first, now: s })}`,
        );
      }
    }
    groupAudit.groups += els.length;
  };
  const allGrps = Array.from(nav.querySelectorAll(".rt-grp")).filter(visible);
  auditSet(
    "rt-grp",
    allGrps.filter((e) => !e.classList.contains("rt-grp--sub")),
  );
  auditSet(
    "rt-grp--sub",
    allGrps.filter((e) => e.classList.contains("rt-grp--sub")),
  );
  auditSet("rt-obj", rows);
  return {
    overflow,
    buttons: buttons.length,
    rows: rows.length,
    clipped,
    misalign,
    groupAudit,
  };
}

/** 静态路由：从 src/router/index.ts 抠 path:，跳过根/登录/不可用/动态/通配。 */
function staticRoutes() {
  const src = readFileSync(join(WEBUI, "src/router/index.ts"), "utf8");
  const out = [];
  for (const m of src.matchAll(/path:\s*["']([^"']+)["']/g)) {
    const p = m[1];
    if (p === "/" || p === "/login" || p === "/unavailable") continue;
    if (p.includes(":") || p.includes("*")) continue;
    if (!out.includes(p)) out.push(p);
  }
  return out;
}

/**
 * 量页面正文（#main-content）：A 主滚动容器横滚；B 可见按钮被裁；C n-button 图标与文字错位。
 * 会被序列化进浏览器，不能引用外部变量。内部的横向滚动小件（表格/列表 list-body overflow auto/scroll）按设计可滚，
 * 不作横滚也不把其中的按钮算成被裁（遇 auto/scroll 祖先该轴停判）。
 */
function measurePage() {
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
  const root = document.documentElement;
  const host = document.querySelector("#main-content") || document.body;
  // 主滚动容器：host 里最外层的 .n-scrollbar-container；没有就量 host 自身
  let conts = Array.from(
    host.querySelectorAll(".n-scrollbar-container"),
  ).filter((c) => !c.closest("nav#primary-navigation"));
  conts = conts.filter((c) => !conts.some((o) => o !== c && o.contains(c)));
  const hosts = conts.length ? conts : [host];
  const scrolls = [];
  let mainC = null;
  for (const c of hosts) {
    const over = c.scrollWidth - c.clientWidth;
    if (over > 1) {
      scrolls.push({
        el: sel(c),
        over,
        sw: c.scrollWidth,
        cw: c.clientWidth,
        ox: getComputedStyle(c).overflowX,
      });
      if (!mainC || over > mainC.scrollWidth - mainC.clientWidth) mainC = c;
    }
  }
  const overflow = {
    doc: Math.max(
      root.scrollWidth - root.clientWidth,
      document.body.scrollWidth - document.body.clientWidth,
    ),
    main: scrolls.reduce((m, s) => Math.max(m, s.over), 0),
  };
  // 找出把主滚动容器撑宽的元素（最深的越界者，按越出量降序前 4 个），报告里直接指出修哪里
  let offenders = [];
  if (mainC) {
    const c = mainC;
    const cr = c.getBoundingClientRect();
    const isScroller = (el) => {
      const o = getComputedStyle(el).overflowX;
      return o === "auto" || o === "scroll";
    };
    const cand = [];
    for (const el of c.querySelectorAll("*")) {
      if (!visible(el)) continue;
      let p = el.parentElement;
      let skip = false;
      while (p && p !== c) {
        if (isScroller(p)) {
          skip = true;
          break;
        }
        p = p.parentElement;
      }
      if (skip) continue;
      const over = el.getBoundingClientRect().right - cr.right;
      if (over > 1) cand.push({ el, over });
    }
    offenders = cand
      .filter((x) => !cand.some((y) => y.el !== x.el && x.el.contains(y.el)))
      .sort((a, b) => b.over - a.over)
      .slice(0, 4)
      .map((x) => ({
        el: sel(x.el),
        text: txt(x.el),
        over: Math.round(x.over),
      }));
  }

  const buttons = Array.from(host.querySelectorAll("button")).filter(
    (b) => visible(b) && !b.closest("nav#primary-navigation"),
  );
  const clipped = [];
  for (const b of buttons) {
    const cs = getComputedStyle(b);
    const br = box(b);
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
    while (p && p !== document.body && !(xDone && yDone)) {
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

  // C 只判 n-button：图标与单行文字竖直中心差 > 2px，或横向重叠
  const misalign = [];
  for (const b of buttons) {
    const ic = b.querySelector(".n-button__icon");
    const ct = b.querySelector(".n-button__content");
    if (!ic || !ct || !visible(ic) || !visible(ct)) continue;
    const ccs = getComputedStyle(ct);
    const lh =
      parseFloat(ccs.lineHeight) || parseFloat(ccs.fontSize) * 1.5 || 18;
    const cb = box(ct);
    if (cb.h > lh * 1.5 + 1) continue;
    const ib = box(ic);
    const dy = r1(Math.abs((ib.t + ib.b) / 2 - (cb.t + cb.b) / 2));
    const overlapX = ib.r > cb.l + 0.5 && ib.l < cb.r - 0.5;
    if (dy > 2 || overlapX)
      misalign.push({ el: "n-button", text: txt(b), dy, overlapX });
  }
  // D 同层级左边缘（§7.2）：.pg-page 的直接块级子项左右边缘共线
  const leftAudit = { pages: 0, blocks: 0, violations: [] };
  const pages = Array.from(host.querySelectorAll(".pg-page")).filter(visible);
  for (const pg of pages) {
    leftAudit.pages++;
    const kids = Array.from(pg.children).filter((el) => {
      if (!visible(el)) return false;
      const pos = getComputedStyle(el).position;
      return pos !== "fixed" && pos !== "absolute";
    });
    if (kids.length < 2) continue;
    const first = box(kids[0]);
    for (const kid of kids) {
      leftAudit.blocks++;
      const b = box(kid);
      if (Math.abs(b.l - first.l) > 1) {
        leftAudit.violations.push(
          `${sel(kid)} l=${r1(b.l)} vs ${sel(kids[0])} l=${r1(first.l)}`,
        );
      }
    }
  }
  // D3 页边距（§8.5）：.pg-page 相对主内容区左右留白各 ≥12px，不得被压缩
  const pageGutterAudit = { pages: 0, violations: [] };
  const hostBox = box(host);
  for (const pg of pages) {
    pageGutterAudit.pages++;
    const pb = box(pg);
    const gl = pb.l - hostBox.l;
    const gr = hostBox.r - pb.r;
    if (gl < 11.5 || gr < 11.5) {
      pageGutterAudit.violations.push(
        `${sel(pg)} 左右页边距 ${r1(gl)}/${r1(gr)} 应 ≥12px`,
      );
    }
  }
  // E 同行卡片（§7.5）：卡片网格顶对齐且按各自内容高，不得 stretch 等高
  const cardGridAudit = { grids: 0, cards: 0, violations: [] };
  const colorKey = (input) => {
    const d = document.createElement("span");
    d.style.color = input;
    d.style.position = "absolute";
    d.style.visibility = "hidden";
    document.body.appendChild(d);
    const c = getComputedStyle(d).color;
    d.remove();
    return c;
  };
  const cardColorKey = colorKey(
    getComputedStyle(document.documentElement)
      .getPropertyValue("--hig-card")
      .trim(),
  );
  const looksLikeCard = (e) => {
    if (e.matches(".n-card, .pg-card") || /card/i.test(String(e.className))) {
      return true;
    }
    const cs = getComputedStyle(e);
    const r = e.getBoundingClientRect();
    const bg = cs.backgroundColor;
    const shadow = Boolean(cs.boxShadow && cs.boxShadow !== "none");
    return (
      r.width >= 140 &&
      r.height >= 48 &&
      parseFloat(cs.borderTopLeftRadius) >= 6 &&
      parseFloat(cs.paddingTop) >= 8 &&
      (colorKey(bg) === cardColorKey || shadow)
    );
  };
  for (const g of Array.from(host.querySelectorAll("*"))) {
    if (!visible(g) || getComputedStyle(g).display !== "grid") continue;
    const gcs = getComputedStyle(g);
    // 撑满剩余高度的分栏工作区（grid 自身 flex-grow > 0）不是内容驱动的卡片墙
    if (parseFloat(gcs.flexGrow) > 0) continue;
    const kids = Array.from(g.children).filter(
      (e) => visible(e) && looksLikeCard(e),
    );
    if (kids.length < 2) continue;
    cardGridAudit.grids++;
    cardGridAudit.cards += kids.length;
    let sameRow = false;
    for (const a of kids) {
      const ab = box(a);
      for (const b of kids) {
        if (a === b) continue;
        const bb = box(b);
        const overlapY = Math.min(ab.b, bb.b) - Math.max(ab.t, bb.t);
        if (overlapY > Math.min(ab.h, bb.h) * 0.5) {
          sameRow = true;
          if (Math.abs(ab.t - bb.t) > 1) {
            cardGridAudit.violations.push(
              `${sel(a)} top=${r1(ab.t)} vs ${sel(b)} top=${r1(bb.t)}`,
            );
          }
        }
      }
    }
    if (
      sameRow &&
      (gcs.alignItems === "stretch" || gcs.alignItems === "normal")
    ) {
      cardGridAudit.violations.push(`${sel(g)} align-items=${gcs.alignItems}`);
    }
  }
  // F 开关（§8.5 开关不变形）：所有可见开关轨道统一 40×22，不得被拉成长胶囊或压扁；
  // 开关轨道也不得与任何可见叶子文字相交（说明不得挤压开关）
  const switchAudit = { switches: 0, violations: [] };
  const switchRails = Array.from(
    host.querySelectorAll(".n-switch__rail"),
  ).filter(visible);
  const switchBoxes = [];
  for (const rail of switchRails) {
    switchAudit.switches++;
    const rb = box(rail);
    switchBoxes.push({ el: rail, b: rb });
    if (Math.abs(rb.w - 40) > 1 || Math.abs(rb.h - 22) > 1) {
      switchAudit.violations.push(
        `${sel(rail)} ${r1(rb.w)}×${r1(rb.h)} 应为 40×22`,
      );
    }
  }
  const textLeaves = Array.from(host.querySelectorAll("*")).filter(
    (el) =>
      el.children.length === 0 &&
      !el.closest(".n-switch") &&
      visible(el) &&
      txt(el),
  );
  for (const el of textLeaves) {
    const tb = box(el);
    for (const sw of switchBoxes) {
      const rb = sw.b;
      if (
        tb.r > rb.l + 1 &&
        tb.l < rb.r - 1 &&
        tb.b > rb.t + 1 &&
        tb.t < rb.b - 1
      ) {
        switchAudit.violations.push(
          `${sel(el)} "${txt(el)}" 与开关 ${sel(sw.el)} 相交`,
        );
      }
    }
  }
  // G 设置行（§6.6）：Config 可见设置行上下内距 16px，非末行有底分隔
  const settingRowAudit = { rows: 0, violations: [] };
  const settingRows = Array.from(
    host.querySelectorAll(".cfg-page .n-form-item"),
  ).filter(visible);
  for (let i = 0; i < settingRows.length; i++) {
    const row = settingRows[i];
    settingRowAudit.rows++;
    const rcs = getComputedStyle(row);
    if (
      Math.abs(parseFloat(rcs.paddingTop) - 16) > 0.5 ||
      Math.abs(parseFloat(rcs.paddingBottom) - 16) > 0.5
    ) {
      settingRowAudit.violations.push(
        `${sel(row)} padding=${rcs.paddingTop}/${rcs.paddingBottom}`,
      );
    }
    if (i < settingRows.length - 1 && parseFloat(rcs.borderBottomWidth) < 1) {
      settingRowAudit.violations.push(`${sel(row)} 缺底分隔`);
    }
  }
  // G2 全站设置标准件（§6.6）：.form-row 行高 ≥70、flex gap=11、非 .form-grid 末行有底分隔
  for (const row of Array.from(host.querySelectorAll(".form-row")).filter(
    visible,
  )) {
    settingRowAudit.rows++;
    const rc = getComputedStyle(row);
    const gap = parseFloat(rc.columnGap || rc.gap);
    const minH = parseFloat(rc.minHeight);
    if (Number.isFinite(gap) && Math.abs(gap - 11) > 0.6) {
      settingRowAudit.violations.push(
        `${sel(row)} 列间距 ${rc.columnGap || rc.gap} 应为 11px`,
      );
    }
    if (Number.isFinite(minH) && minH < 69.5) {
      settingRowAudit.violations.push(
        `${sel(row)} min-height=${rc.minHeight} 应 ≥70px`,
      );
    }
    const lastGrid =
      row.parentElement?.matches(".form-grid") &&
      row === row.parentElement.lastElementChild;
    if (!lastGrid && parseFloat(rc.borderBottomWidth) < 1) {
      settingRowAudit.violations.push(`${sel(row)} 缺底分隔`);
    }
  }
  // G3 标准开关行（§6.6）：.form-switch-row 定高 70、gap 16、底分隔；开关必须落在已纳管设置行
  const switchRowAudit = { rows: 0, violations: [] };
  for (const row of Array.from(
    host.querySelectorAll(".form-switch-row"),
  ).filter(visible)) {
    switchRowAudit.rows++;
    const rc = getComputedStyle(row);
    const minH = parseFloat(rc.minHeight);
    const gap = parseFloat(rc.columnGap || rc.gap);
    if (Number.isFinite(minH) && minH < 69.5) {
      switchRowAudit.violations.push(
        `${sel(row)} min-height=${rc.minHeight} 应 ≥70px`,
      );
    }
    if (parseFloat(rc.borderBottomWidth) < 1) {
      switchRowAudit.violations.push(`${sel(row)} 缺底分隔`);
    }
    if (Number.isFinite(gap) && Math.abs(gap - 16) > 0.6) {
      switchRowAudit.violations.push(
        `${sel(row)} 列间距 ${rc.columnGap || rc.gap} 应为 16px`,
      );
    }
  }
  for (const rail of switchRails) {
    if (
      rail.closest(
        ".form-row, .form-switch-row, .mdns-switch-row, .cfg-page .n-form-item, table, .list-row",
      )
    )
      continue;
    const chain = [];
    let p = rail.parentElement;
    for (let i = 0; i < 4 && p; i++, p = p.parentElement) {
      chain.push(String(p.className || p.tagName));
    }
    switchRowAudit.violations.push(
      `${sel(rail)} 所在设置行未纳管：${chain.join(" < ")}`,
    );
  }
  // D2 列表项（§7.2）：同一父级下的同层列表项左缘共线
  const listAudit = { groups: 0, items: 0, violations: [] };
  for (const p of Array.from(host.querySelectorAll("*"))) {
    const buckets = new Map();
    for (const k of Array.from(p.children).filter(visible)) {
      const tag = k.tagName.toLowerCase();
      const cls =
        String(k.className || "")
          .trim()
          .split(/\s+/)
          .filter(Boolean)[0] || "";
      if (cls.startsWith("n-form-item")) continue; // 表单项另有 settingRowAudit，不是列表
      const isList = tag === "li" || tag === "tr";
      const isNamedRow =
        /(?:^|[-_])(item|row|entry|rule|option)(?:$|[-_])/i.test(cls);
      if (!isList && !isNamedRow) continue;
      const key = `${tag}.${cls}`;
      if (!buckets.has(key)) buckets.set(key, []);
      buckets.get(key).push(k);
    }
    for (const arr of buckets.values()) {
      if (arr.length < 2) continue;
      const boxes = arr.map(box);
      const first = boxes[0];
      // 横向并排的步骤条/页签/卡片列不是纵向列表，左缘天然不同，不按列表项判
      const inColumn = boxes.slice(1).every((b) => {
        const overlapX = Math.min(first.r, b.r) - Math.max(first.l, b.l);
        const overlapY = Math.min(first.b, b.b) - Math.max(first.t, b.t);
        return (
          overlapX > Math.min(first.w, b.w) * 0.5 &&
          overlapY < Math.min(first.h, b.h) * 0.5
        );
      });
      if (!inColumn) continue;
      listAudit.groups++;
      for (let i = 0; i < arr.length; i++) {
        listAudit.items++;
        const b = boxes[i];
        if (Math.abs(b.l - first.l) > 1) {
          listAudit.violations.push(
            `${sel(arr[i])} l=${r1(b.l)} vs ${sel(arr[0])} l=${r1(first.l)}`,
          );
        }
      }
    }
  }
  // H 窄窗文字截断（§8.5）：直接承载文字的元素不得在 overflow hidden/clip 或 ellipsis 下被裁掉。
  // 只对 760 及以下两档生效；内部横滚表格的格内文字在 max-content 列宽下应完整显示，不豁免。
  const textClipAudit = { elements: 0, violations: [] };
  if (vw <= 760) {
    for (const el of Array.from(host.querySelectorAll("*"))) {
      if (!visible(el)) continue;
      const own = Array.from(el.childNodes).some(
        (n) => n.nodeType === 3 && n.textContent.trim().length > 0,
      );
      if (!own) continue;
      textClipAudit.elements++;
      const cs = getComputedStyle(el);
      const clipX = /hidden|clip/.test(cs.overflowX);
      const clipY = /hidden|clip/.test(cs.overflowY);
      const truncX =
        (clipX || cs.textOverflow === "ellipsis") &&
        el.scrollWidth > el.clientWidth + 1;
      const truncY =
        clipY &&
        el.scrollHeight > el.clientHeight + 1 &&
        cs.whiteSpace !== "nowrap";
      if (!truncX && !truncY) continue;
      textClipAudit.violations.push(
        `${sel(el)} "${txt(el)}" w=${el.clientWidth}/${el.scrollWidth} h=${el.clientHeight}/${el.scrollHeight}`,
      );
    }
  }
  return {
    overflow,
    scrolls,
    offenders,
    buttons: buttons.length,
    clipped,
    misalign,
    leftAudit,
    pageGutterAudit,
    cardGridAudit,
    switchAudit,
    settingRowAudit,
    switchRowAudit,
    listAudit,
    textClipAudit,
  };
}

const ROUTES = staticRoutes();
const P_WIDTHS = (process.env.NARROW_PAGE_WIDTHS || "1440x900,760x900,390x844")
  .split(",")
  .map((s) => {
    const [w, h] = s.split("x").map(Number);
    return { w, h };
  });
const THEME_MODES = ["light", "dark"];
const THEME_ACCENTS = [
  { id: "blue", light: "#3568d8", dark: "#7ba0ff" },
  { id: "teal", light: "#0e7f7a", dark: "#4fc7bf" },
  { id: "green", light: "#17784a", dark: "#52d38c" },
  { id: "amber", light: "#a2570a", dark: "#f2ab5c" },
  { id: "rose", light: "#b3163f", dark: "#ff7a95" },
];

/** 量当前主题/强调色真实渲染结果；会被序列化进浏览器。 */
function measureTheme(req) {
  const root = document.documentElement;
  const cs = getComputedStyle(root);
  const v = (name) => cs.getPropertyValue(name).trim();
  const vars = {
    window: v("--hig-window"),
    canvas: v("--hig-canvas"),
    card: v("--hig-card"),
    accent: v("--hig-accent"),
    onAccent: v("--hig-on-accent"),
    accentOnTint: v("--hig-accent-on-tint"),
    selected: v("--hig-selected"),
    m3Primary: v("--m3-primary"),
    m3OnPrimary: v("--m3-on-primary"),
  };
  const out = {
    mode: root.dataset.theme || "",
    skin: root.dataset.skin || "",
    requestedAccent: req.accent,
    expectedAccent: req.expectedAccent,
    meta:
      document
        .querySelector('meta[name="theme-color"]')
        ?.getAttribute("content")
        ?.trim()
        ?.toLowerCase() || "",
    vars,
    rendered: {},
    violations: [],
  };
  const push = (msg) => out.violations.push(msg);
  if (out.mode !== req.mode) push(`data-theme=${out.mode} 应为 ${req.mode}`);
  if (out.skin !== "hig") push(`data-skin=${out.skin} 应为 hig`);
  for (const k of [
    "window",
    "canvas",
    "card",
    "accent",
    "onAccent",
    "accentOnTint",
    "selected",
  ]) {
    if (!vars[k]) push(`缺变量 ${k}`);
  }
  if (
    req.expectedAccent &&
    vars.accent.toLowerCase() !== req.expectedAccent.toLowerCase()
  ) {
    push(
      `--hig-accent=${vars.accent} 应为 ${req.expectedAccent}（${req.mode}/${req.accent}）`,
    );
  }
  if (vars.m3Primary.toLowerCase() !== vars.accent.toLowerCase()) {
    push(`--m3-primary=${vars.m3Primary} 未桥接 --hig-accent=${vars.accent}`);
  }
  if (vars.m3OnPrimary.toLowerCase() !== vars.onAccent.toLowerCase()) {
    push(
      `--m3-on-primary=${vars.m3OnPrimary} 未桥接 --hig-on-accent=${vars.onAccent}`,
    );
  }
  if (out.meta !== vars.window.toLowerCase()) {
    push(`meta theme-color=${out.meta} 应为 --hig-window=${vars.window}`);
  }
  const parse = (input) => {
    if (!input) return null;
    const d = document.createElement("div");
    d.style.color = input;
    document.body.appendChild(d);
    const c = getComputedStyle(d).color;
    d.remove();
    const m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(",").map((x) => parseFloat(x));
    return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 };
  };
  const same = (a, b) =>
    a &&
    b &&
    Math.abs(a.r - b.r) < 1.5 &&
    Math.abs(a.g - b.g) < 1.5 &&
    Math.abs(a.b - b.b) < 1.5;
  const lum = (c) => {
    const f = (x) => {
      const y = x / 255;
      return y <= 0.03928 ? y / 12.92 : Math.pow((y + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const ratio = (a, b) => {
    const la = lum(a);
    const lb = lum(b);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
  };
  const blend = (fg, bg) => ({
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
  });
  const header = document.querySelector(".app-header");
  const layout = document.querySelector(".n-layout");
  const cards = Array.from(document.querySelectorAll(".n-card")).filter((e) => {
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  });
  const card = cards[0] || null;
  out.rendered = {
    headerBg: header ? getComputedStyle(header).backgroundColor : "",
    layoutBg: layout ? getComputedStyle(layout).backgroundColor : "",
    cardBg: card ? getComputedStyle(card).backgroundColor : "",
    cards: cards.length,
  };
  if (!header) push("缺 .app-header");
  else if (!same(parse(out.rendered.headerBg), parse(vars.window))) {
    push(`顶栏背景 ${out.rendered.headerBg} 应为 window ${vars.window}`);
  }
  if (!layout) push("缺 .n-layout");
  else if (!same(parse(out.rendered.layoutBg), parse(vars.canvas))) {
    push(`.n-layout 背景 ${out.rendered.layoutBg} 应为 canvas ${vars.canvas}`);
  }
  if (!card) push("缺可见 .n-card");
  else if (!same(parse(out.rendered.cardBg), parse(vars.card))) {
    push(`.n-card 背景 ${out.rendered.cardBg} 应为 card ${vars.card}`);
  }
  const accent = parse(vars.accent);
  const onAccent = parse(vars.onAccent);
  const tint = parse(vars.accentOnTint);
  const selected = parse(vars.selected);
  const cardBg = parse(vars.card);
  if (accent && onAccent) {
    out.contrastOnAccent = Math.round(ratio(onAccent, accent) * 100) / 100;
    if (out.contrastOnAccent < 4.5) {
      push(`on-accent 对比度 ${out.contrastOnAccent} < 4.5`);
    }
  }
  if (tint && selected && cardBg) {
    out.contrastOnTint =
      Math.round(ratio(tint, blend(selected, cardBg)) * 100) / 100;
    if (out.contrastOnTint < 4.5) {
      push(`accent-on-tint 对比度 ${out.contrastOnTint} < 4.5`);
    }
  }
  return out;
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
mkdirSync(SHOT_DIR, { recursive: true });
console.log(`[narrow-layout] 真实运行截图目录 ${SHOT_DIR}`);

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
    const record = async (path, extra = {}, shotName = "") => {
      try {
        const m = await page.evaluate(measureSidebar);
        const shot = shotName
          ? await captureShot(page, shotName, st.w)
          : undefined;
        report.push({
          tag: st.tag,
          path,
          ...extra,
          ...m,
          ...(shot ? { shot } : {}),
        });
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
        await record("/#rail", {}, `sidebar-${st.w}-rail`);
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
          await record("/#drawer-tree", {}, `sidebar-${st.w}-drawer`);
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

  // 页面正文：全站静态路由 × 窄窗两档
  const PSETTLE = Number(process.env.NARROW_PAGE_SETTLE_MS || 700);
  for (const pw of P_WIDTHS) {
    const ctx = await browser.newContext({
      viewport: { width: pw.w, height: pw.h },
      ignoreHTTPSErrors: true,
      deviceScaleFactor: 1,
    });
    await ctx.addInitScript(
      (v) => window.localStorage.setItem("LANDSCAPE_TOKEN", v),
      token,
    );
    const page = await ctx.newPage();
    await page.goto(`${PAGE_BASE}${ROUTES[0]}`, {
      waitUntil: "domcontentloaded",
    });
    await page.waitForTimeout(SETTLE);
    for (const route of ROUTES) {
      try {
        // history 路由：走 SPA push（拿不到 router 就整页打开该地址）
        const pushed = await page
          .evaluate((r) => {
            const app = document.querySelector("#app")?.__vue_app__;
            const rt = app?.config?.globalProperties?.$router;
            if (!rt) return false;
            rt.push(r).catch(() => {});
            return true;
          }, route)
          .catch(() => false);
        if (!pushed) {
          await page.goto(`${PAGE_BASE}${route}`, {
            waitUntil: "domcontentloaded",
          });
        }
        await page.waitForTimeout(PSETTLE);
        const wantShot = SHOT_ROUTES.includes(route);
        if (wantShot) {
          await page.waitForTimeout(route === "/config" ? 1200 : 300);
        }
        const m = await page.evaluate(measurePage);
        if (wantShot) {
          const slug = route.replace(/^\/+/, "").replace(/\//g, "-");
          m.shot = await captureShot(page, `page-${pw.w}-${slug}`, pw.w);
        }
        report.push({ tag: `page-${pw.w}`, route, ...m });
      } catch (e) {
        report.push({
          tag: `page-${pw.w}`,
          route,
          error: String(e).slice(0, 200),
        });
      }
    }
    await ctx.close();
  }

  // 物理链路三态截图：/topology 注入 link-diagnostics 响应，normal/带历史/断链 × 三档
  for (const pw of P_WIDTHS) {
    const scenarioState = { current: "normal", target: "" };
    const ctx = await browser.newContext({
      viewport: { width: pw.w, height: pw.h },
      ignoreHTTPSErrors: true,
      deviceScaleFactor: 1,
    });
    await ctx.addInitScript(
      (v) => window.localStorage.setItem("LANDSCAPE_TOKEN", v),
      token,
    );
    await ctx.route("**/api/v1/system/link-diagnostics*", async (route) => {
      const response = await route.fetch();
      const payload = await response.json();
      const target = mutateLinkSnapshot(
        payload,
        scenarioState.current,
        LINK_DIAG_IFACE,
      );
      if (target) scenarioState.target = target;
      const headers = response.headers();
      delete headers["content-length"];
      delete headers["content-encoding"];
      await route.fulfill({
        status: response.status(),
        headers,
        json: payload,
      });
    });
    const page = await ctx.newPage();
    try {
      for (const scenario of LINK_DIAG_SCENARIOS) {
        scenarioState.current = scenario;
        scenarioState.target = "";
        const tag = `link-${scenario}-${pw.w}`;
        try {
          await page.goto(`${PAGE_BASE}/topology`, {
            waitUntil: "domcontentloaded",
          });
          await page.waitForTimeout(SETTLE);
          for (let i = 0; i < 30 && !scenarioState.target; i++) {
            await page.waitForTimeout(100);
          }
          if (!scenarioState.target) {
            throw new Error("链路诊断接口未返回可注入的物理接口");
          }
          const target = scenarioState.target;
          if (scenario === "down") {
            const nodeEl = await waitTopologyNode(page, target);
            await nodeEl.scrollIntoViewIfNeeded();
            await page.waitForTimeout(150);
            const nodeTag = `${tag}-node`;
            const nm = await page.evaluate(measureLinkDiagDownNode, { target });
            const nodeShot = await captureShot(page, nodeTag, pw.w);
            report.push({
              tag: nodeTag,
              route: "/topology",
              scenario: "down-node",
              target,
              ...nm,
              shot: nodeShot,
            });
          }
          await openLinkDiagState(page, target, scenario);
          const m = await page.evaluate(measureLinkDiagState, {
            scenario,
            target,
            width: pw.w,
          });
          const shot = await captureShot(page, tag, pw.w);
          report.push({
            tag,
            route: "/topology",
            scenario,
            ...m,
            shot,
          });
        } catch (e) {
          report.push({
            tag,
            route: "/topology",
            scenario,
            error: String(e).slice(0, 200),
          });
        }
      }
    } finally {
      await ctx.close();
    }
  }

  // 主题真实渲染：明暗 × 5 个强调色，各开一个干净上下文读 /geo/domain
  for (const mode of THEME_MODES) {
    for (const accent of THEME_ACCENTS) {
      const ctx = await browser.newContext({
        viewport: { width: 1440, height: 900 },
        ignoreHTTPSErrors: true,
        deviceScaleFactor: 1,
      });
      await ctx.addInitScript(
        ({ tk, m, a }) => {
          window.localStorage.setItem("LANDSCAPE_TOKEN", tk);
          window.localStorage.setItem(
            "landscape.theme",
            JSON.stringify({ mode: m }),
          );
          window.localStorage.setItem("landscape.accent", a);
        },
        { tk: token, m: mode, a: accent.id },
      );
      const page = await ctx.newPage();
      try {
        await page.goto(`${PAGE_BASE}/geo/domain`, {
          waitUntil: "domcontentloaded",
        });
        await page.waitForTimeout(SETTLE);
        const m = await page.evaluate(measureTheme, {
          mode,
          accent: accent.id,
          expectedAccent: mode === "dark" ? accent.dark : accent.light,
        });
        report.push({
          tag: `theme-${mode}`,
          accent: accent.id,
          themeAudit: m,
        });
      } catch (e) {
        report.push({
          tag: `theme-${mode}`,
          accent: accent.id,
          error: String(e).slice(0, 200),
        });
      }
      await ctx.close();
    }
  }
  const missingShots = [];
  for (const st of STATES) {
    if (!report.some((r) => r.tag === st.tag && r.shot)) {
      missingShots.push(`侧栏 ${st.tag}`);
    }
  }
  for (const pw of P_WIDTHS) {
    for (const route of SHOT_ROUTES) {
      if (
        !report.some(
          (r) => r.tag === `page-${pw.w}` && r.route === route && r.shot,
        )
      ) {
        missingShots.push(`页面 ${pw.w} ${route}`);
      }
    }
    for (const scenario of LINK_DIAG_SCENARIOS) {
      if (!report.some((r) => r.tag === `link-${scenario}-${pw.w}` && r.shot)) {
        missingShots.push(`物理链路 ${pw.w} ${scenario}`);
      }
    }
    if (!report.some((r) => r.tag === `link-down-${pw.w}-node` && r.shot)) {
      missingShots.push(`物理链路节点 ${pw.w} down`);
    }
  }
  if (missingShots.length) {
    report.push({
      tag: "shots",
      path: "/",
      error: `缺少真实运行截图：${missingShots.join("、")}`,
    });
  }
} finally {
  await browser.close();
  await stopVite();
}

const isPage = (r) => String(r.tag || "").startsWith("page-");
const isTheme = (r) => String(r.tag || "").startsWith("theme-");
const isLink = (r) => String(r.tag || "").startsWith("link-");
const bad = report.filter(
  (r) =>
    r.error ||
    (r.violations && r.violations.length) ||
    (r.overflow &&
      (r.overflow.nav > 1 ||
        r.overflow.scroll > 1 ||
        r.overflow.doc > 1 ||
        r.overflow.main > 1)) ||
    (r.clipped && r.clipped.length) ||
    (r.misalign && r.misalign.length) ||
    (r.groupAudit && r.groupAudit.violations.length) ||
    (r.leftAudit && r.leftAudit.violations.length) ||
    (r.pageGutterAudit && r.pageGutterAudit.violations.length) ||
    (r.cardGridAudit && r.cardGridAudit.violations.length) ||
    (r.switchAudit && r.switchAudit.violations.length) ||
    (r.settingRowAudit && r.settingRowAudit.violations.length) ||
    (r.switchRowAudit && r.switchRowAudit.violations.length) ||
    (r.listAudit && r.listAudit.violations.length) ||
    (r.textClipAudit && r.textClipAudit.violations.length) ||
    (r.themeAudit && r.themeAudit.violations.length),
);
writeFileSync(OUT, JSON.stringify(report, null, 1));
const badSide = bad.filter((r) => !isPage(r) && !isTheme(r) && !isLink(r));
const badTheme = bad.filter(isTheme);
const badPage = bad.filter(isPage);
const badLink = bad.filter(isLink);
const pageRecs = report.filter(isPage);
const themeRecs = report.filter(isTheme);
const linkRecs = report.filter(isLink);
const sideRecs = report.filter((r) => !isPage(r) && !isTheme(r) && !isLink(r));
console.log(
  `[narrow-layout] 侧栏 ${sideRecs.length} 个状态 → 违规 ${badSide.length}；主题 ${themeRecs.length} 组 → 违规 ${badTheme.length}；页面 ${pageRecs.length} 次（${ROUTES.length} 路由 × ${P_WIDTHS.map((x) => x.w).join("/")}）→ 违规 ${badPage.length}；物理链路三态 ${linkRecs.length} 次 → 违规 ${badLink.length}；报告 ${OUT}`,
);
for (const r of bad) {
  const bits = [];
  if (r.error) bits.push(`err ${r.error}`);
  if (r.overflow) {
    if (r.overflow.nav > 1 || r.overflow.scroll > 1)
      bits.push(`overflow nav=${r.overflow.nav} scroll=${r.overflow.scroll}`);
    if (r.overflow.doc > 1 || r.overflow.main > 1)
      bits.push(`overflow doc=${r.overflow.doc} main=${r.overflow.main}`);
  }
  for (const c of r.clipped || [])
    bits.push(
      `clipped ${c.reason} ${c.el} "${c.text}"${c.anc ? " by " + c.anc : ""} over=${c.over ?? ""}`,
    );
  for (const o of r.offenders || [])
    bits.push(`widest ${o.el} "${o.text}" over=${o.over}`);
  for (const m of r.misalign || [])
    bits.push(
      `misalign ${m.el} "${m.text}" dy=${m.dy}${m.overlapX ? " overlapX" : ""}`,
    );
  for (const g of r.groupAudit?.violations || []) bits.push(`group ${g}`);
  for (const l of r.leftAudit?.violations.slice(0, 4) || [])
    bits.push(`left ${l}`);
  for (const g of r.pageGutterAudit?.violations.slice(0, 4) || [])
    bits.push(`gutter ${g}`);
  for (const c of r.cardGridAudit?.violations.slice(0, 4) || [])
    bits.push(`grid ${c}`);
  for (const s of r.switchAudit?.violations.slice(0, 4) || [])
    bits.push(`switch ${s}`);
  for (const sr of r.settingRowAudit?.violations.slice(0, 4) || [])
    bits.push(`setting ${sr}`);
  for (const sw of r.switchRowAudit?.violations.slice(0, 6) || [])
    bits.push(`switchrow ${sw}`);
  for (const li of r.listAudit?.violations.slice(0, 4) || [])
    bits.push(`list ${li}`);
  for (const tc of r.textClipAudit?.violations.slice(0, 4) || [])
    bits.push(`textclip ${tc}`);
  for (const t of r.themeAudit?.violations.slice(0, 4) || [])
    bits.push(`theme ${t}`);
  for (const v of r.violations?.slice(0, 4) || []) bits.push(`link ${v}`);
  const who = r.route ?? r.path ?? (r.accent ? `accent=${r.accent}` : "");
  console.log(`  ✗ ${r.tag} ${who} · ${bits.join(" | ")}`);
}
for (const r of report.filter(
  (x) => !bad.includes(x) && !isPage(x) && !isTheme(x) && !isLink(x),
)) {
  console.log(
    `  ✓ ${r.tag} ${r.path} · 按钮 ${r.buttons} 行 ${r.rows} · nav 溢出 ${r.overflow.nav} scroll 溢出 ${r.overflow.scroll}`,
  );
}
process.exit(bad.length ? 1 : 0);
