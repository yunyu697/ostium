import { chromium, request } from "playwright";
import fs from "node:fs";
import path from "node:path";

const BASE = "https://10.0.0.220";
const OUT = "/mnt/c/Users/Tyler Zhang/Doubao/chats/38457613220875522/landscape/docs/design/audit-2026-12-20-g2";
const SIZES = [
  { width: 1440, height: 900 },
  { width: 760, height: 900 },
  { width: 390, height: 844 },
];

fs.mkdirSync(OUT, { recursive: true });

const api = await request.newContext({ ignoreHTTPSErrors: true });
const login = await api.post(`${BASE}/api/auth/login`, {
  data: { username: "root", password: "root" },
});
const token = (await login.json()).data.token;
if (!token) throw new Error("login failed");

const browser = await chromium.launch({
  headless: true,
  args: ["--ignore-certificate-errors"],
});
const context = await browser.newContext({
  viewport: SIZES[0],
  ignoreHTTPSErrors: true,
  deviceScaleFactor: 1,
});
await context.addInitScript(
  (value) => window.localStorage.setItem("LANDSCAPE_TOKEN", value),
  token,
);
const page = await context.newPage();
const errors = [];
page.on("console", (msg) => {
  if (msg.type() === "error") errors.push(msg.text());
});

const metrics = {};

for (const size of SIZES) {
  await page.setViewportSize(size);
  await page.goto(`${BASE}/network/wan-failover`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".wf-page", { timeout: 20000 });
  await page.waitForTimeout(2500);

  const shot = async (name, selector) => {
    if (selector) {
      await page.evaluate((sel) => {
        const target = document.querySelector(sel);
        if (!target) return;
        let scroller = null;
        let node = target.parentElement;
        while (node) {
          const style = getComputedStyle(node);
          if (
            (style.overflowY === "auto" || style.overflowY === "scroll") &&
            node.scrollHeight > node.clientHeight + 10
          ) {
            scroller = node;
            break;
          }
          node = node.parentElement;
        }
        const top =
          target.getBoundingClientRect().top + (scroller?.scrollTop ?? window.scrollY);
        if (scroller) {
          scroller.scrollTop = Math.max(
            0,
            top - scroller.getBoundingClientRect().top - 12,
          );
        } else {
          window.scrollTo(0, Math.max(0, top - 12));
        }
      }, selector);
      await page.waitForTimeout(350);
    } else {
      await page.evaluate(() => {
        const pageRoot = document.querySelector(".wf-page");
        let node = pageRoot?.parentElement;
        while (node) {
          const style = getComputedStyle(node);
          if (
            (style.overflowY === "auto" || style.overflowY === "scroll") &&
            node.scrollHeight > node.clientHeight + 10
          ) {
            node.scrollTop = 0;
            break;
          }
          node = node.parentElement;
        }
        window.scrollTo(0, 0);
      });
      await page.waitForTimeout(200);
    }
    await page.screenshot({
      path: path.join(OUT, `g2-${size.width}-${name}.png`),
      fullPage: false,
      animations: "disabled",
    });
  };

  await shot("top");
  await shot("policy", ".wf-card");
  await shot("links", ".wf-link-card");
  await shot("events", size.width > 900 ? ".wf-table" : ".wf-event-list");

  metrics[size.width] = await page.evaluate(() => {
    const rect = (sel) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { width: Math.round(r.width), height: Math.round(r.height) };
    };
    const pageRoot = document.querySelector(".wf-page");
    let scroller = null;
    let node = pageRoot?.parentElement;
    while (node) {
      const style = getComputedStyle(node);
      if (
        (style.overflowY === "auto" || style.overflowY === "scroll") &&
        node.scrollHeight > node.clientHeight + 10
      ) {
        scroller = node;
        break;
      }
      node = node.parentElement;
    }
    const tableWrap = document.querySelector(".wf-table-wrap");
    const eventList = document.querySelector(".wf-event-list");
    const switchEl = document.querySelector(".wf-switch-row .n-switch");
    const inputs = [...document.querySelectorAll(".wf-field .n-input")].slice(0, 3);
    const overflowBoxes = [...document.querySelectorAll(".wf-page *")]
      .filter((el) => el.scrollWidth > el.clientWidth + 1)
      .filter((el) => {
        const style = getComputedStyle(el);
        return style.overflowX !== "auto" && style.overflowX !== "scroll";
      })
      .slice(0, 20)
      .map((el) => ({
        tag: el.tagName.toLowerCase(),
        cls: String(el.className).slice(0, 80),
        clientWidth: el.clientWidth,
        scrollWidth: el.scrollWidth,
      }));
    return {
      viewport: { width: window.innerWidth, height: window.innerHeight },
      page: rect(".wf-page"),
      scroller: scroller
        ? {
            clientWidth: scroller.clientWidth,
            scrollWidth: scroller.scrollWidth,
            clientHeight: scroller.clientHeight,
            scrollHeight: scroller.scrollHeight,
          }
        : null,
      body: {
        clientWidth: document.documentElement.clientWidth,
        scrollWidth: document.documentElement.scrollWidth,
      },
      tableWrap: tableWrap
        ? {
            display: getComputedStyle(tableWrap).display,
            clientWidth: tableWrap.clientWidth,
            scrollWidth: tableWrap.scrollWidth,
          }
        : null,
      eventList: eventList ? getComputedStyle(eventList).display : null,
      switch: switchEl
        ? { width: Math.round(switchEl.getBoundingClientRect().width) }
        : null,
      inputs: inputs.map((el) => Math.round(el.getBoundingClientRect().height)),
      summary: rect(".wf-summary"),
      policyCard: rect(".wf-card"),
      linkCard: rect(".wf-link-card"),
      overflowBoxes,
    };
  });
  metrics[size.width].consoleErrors = errors.length;
  metrics[size.width].consoleSamples = errors.slice(0, 3);
}

fs.writeFileSync(path.join(OUT, "g2-metrics.json"), JSON.stringify(metrics, null, 2));
console.log(JSON.stringify(metrics, null, 2));
process.exit(0);
