import { chromium, request } from "@playwright/test";
import fs from "node:fs";

const BASE = "https://10.0.0.220";
const OUT =
  "/mnt/c/Users/Tyler Zhang/Doubao/chats/38457613220875522/landscape/docs/design/audit-2026-12-22-h2";
const SIZES = [
  { width: 1440, height: 900, tag: "1440" },
  { width: 760, height: 900, tag: "760" },
  { width: 390, height: 844, tag: "390" },
];

fs.mkdirSync(OUT, { recursive: true });

const api = await request.newContext({ ignoreHTTPSErrors: true });
const login = await api.post(`${BASE}/api/auth/login`, {
  data: { username: "root", password: "root" },
});
const token = (await login.json()).data.token;
if (!token) throw new Error("login failed");

const auth = { Authorization: `Bearer ${token}` };
const version = await (await api.get(`${BASE}/api/version`)).json();
const powerHealth = await (
  await api.get(`${BASE}/api/v1/system/power-health`, { headers: auth })
).json();
const powerAlerts = await (
  await api.get(`${BASE}/api/v1/system/alerts?source=power&limit=20`, {
    headers: auth,
  })
).json();
const allStatus = await (
  await api.get(`${BASE}/api/v1/system/alerts/status`, { headers: auth })
).json();

const facts = {
  version,
  power: {
    ups_state: powerHealth.data.ups.state,
    ups_reason: powerHealth.data.ups.reason,
    disk_state: powerHealth.data.disk.state,
    disk_reason: powerHealth.data.disk.reason,
    events_tail: powerHealth.data.events.slice(0, 4),
  },
  alerts: {
    total: powerAlerts.data.total,
    unacked: powerAlerts.data.unacked,
    items: powerAlerts.data.events.map((e) => ({
      id: e.id,
      severity: e.severity,
      kind: e.kind,
      title: e.title,
      detail: e.detail,
      dedupe_key: e.dedupe_key,
      acknowledged: e.acknowledged,
      count: e.count,
      delivery: e.delivery.status,
    })),
  },
  status: allStatus.data,
};
fs.writeFileSync(`${OUT}/h2-api.json`, JSON.stringify(facts, null, 2));

const browser = await chromium.launch({
  headless: true,
  args: ["--ignore-certificate-errors"],
});

const results = [];
for (const size of SIZES) {
  const context = await browser.newContext({
    viewport: { width: size.width, height: size.height },
    ignoreHTTPSErrors: true,
    deviceScaleFactor: 1,
  });
  await context.addInitScript(
    (value) => window.localStorage.setItem("LANDSCAPE_TOKEN", value),
    token,
  );
  const page = await context.newPage();
  const errors = [];
  const badResponses = [];
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(msg.text());
  });
  page.on("pageerror", (err) => errors.push(String(err)));
  page.on("response", (resp) => {
    if (resp.status() >= 400)
      badResponses.push(`${resp.status()} ${resp.url()}`);
  });

  await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".ov-ph-grid", { timeout: 25000 });
  await page.waitForTimeout(2000);

  const card = page.locator("section.ov-card", { has: page.locator(".ov-ph-grid") });
  await card.scrollIntoViewIfNeeded();
  await page.waitForTimeout(400);

  const measured = await card.evaluate((el) => {
    const text = (sel) => el.querySelector(sel)?.textContent?.trim() ?? "";
    const box = (node) => {
      if (!node) return null;
      const r = node.getBoundingClientRect();
      return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
    };
    const segs = Array.from(el.querySelectorAll(".ov-ph-seg"));
    const chips = Array.from(el.querySelectorAll(".ov-ph-h .ov-chip")).map((c) => ({
      text: c.textContent.trim(),
      tone: c.getAttribute("data-tone"),
    }));
    const alertChip = el.querySelector(".ov-card-h .ov-chip");
    const caps = Array.from(el.querySelectorAll(".ov-cap")).map((c) =>
      c.textContent.trim(),
    );
    return {
      head_title: text(".ov-card-h .t"),
      head_note: text(".ov-card-h .n"),
      head_alert_chip: alertChip
        ? { text: alertChip.textContent.trim(), tone: alertChip.getAttribute("data-tone") }
        : null,
      seg_count: segs.length,
      seg_boxes: segs.map(box),
      seg_same_row: segs.length === 2 ? Math.abs(segs[0].getBoundingClientRect().top - segs[1].getBoundingClientRect().top) < 4 : null,
      seg_titles: Array.from(el.querySelectorAll(".ov-ph-t")).map((t) => t.textContent.trim()),
      chips,
      caps,
      metrics: Array.from(el.querySelectorAll(".ov-ph-grid .ov-metric")).map((m) => ({
        k: m.querySelector(".k")?.textContent?.trim() ?? "",
        v: m.querySelector(".v")?.textContent?.replace(/\s+/g, " ").trim() ?? "",
        empty: m.querySelector(".v")?.classList.contains("empty") ?? null,
      })),
      sub: text(".ov-sub"),
      card_box: box(el),
    };
  });

  const layout = await page.evaluate(() => {
    const de = document.documentElement;
    const main = document.querySelector(".pg-main") || document.body;
    const metrics = Array.from(document.querySelectorAll(".ov-ph-grid .ov-metric"));
    const minMetric = metrics.reduce(
      (acc, m) => Math.min(acc, m.getBoundingClientRect().width),
      Number.POSITIVE_INFINITY,
    );
    return {
      page_scroll_width: de.scrollWidth,
      page_client_width: de.clientWidth,
      page_overflow_px: de.scrollWidth - de.clientWidth,
      main_overflow_px: main.scrollWidth - main.clientWidth,
      min_metric_width: Number.isFinite(minMetric) ? Math.round(minMetric) : null,
    };
  });

  const file = `${OUT}/h2-overview-${size.tag}.png`;
  await page.screenshot({ path: file, fullPage: true });

  results.push({
    viewport: size,
    measured,
    layout,
    console_errors: errors,
    bad_responses: badResponses,
    screenshot: file.split("/").pop(),
  });
  await context.close();
}

await browser.close();
fs.writeFileSync(`${OUT}/h2-ui-results.json`, JSON.stringify(results, null, 2));
console.log(JSON.stringify(results.map((r) => ({
  tag: r.viewport.tag,
  alert_chip: r.measured.head_alert_chip,
  chips: r.measured.chips,
  same_row: r.measured.seg_same_row,
  overflow: r.layout.page_overflow_px,
  errors: r.console_errors.length,
  bad: r.bad_responses.length,
})), null, 2));
