import { chromium, request } from "@playwright/test";
import fs from "node:fs";

const BASE = "https://10.0.0.220";
const OUT =
  "/mnt/c/Users/Tyler Zhang/Doubao/chats/38457613220875522/landscape/docs/design/audit-2026-12-20-apps-density";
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

const appsResp = await api.get(`${BASE}/api/v1/apps`, {
  headers: { Authorization: `Bearer ${token}` },
});
const appsJson = await appsResp.json();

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
    if (resp.status() >= 400) badResponses.push(`${resp.status()} ${resp.url()}`);
  });

  await page.goto(`${BASE}/apps/manage`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".app-card", { timeout: 20000 });
  await page.waitForTimeout(1500);

  const cards = await page.locator(".app-card").evaluateAll((nodes) =>
    nodes.map((card) => {
      const text = (sel) => card.querySelector(sel)?.textContent?.trim() ?? "";
      return {
        name: text(".app-title strong"),
        summary: text(".app-description"),
        chips: [...card.querySelectorAll(".app-chip")].map((x) =>
          x.textContent.trim(),
        ),
        facts: [...card.querySelectorAll(".app-fact-val")].map((x) =>
          x.textContent.trim(),
        ),
        scroll_overflow: card.scrollWidth - card.clientWidth,
        height: Math.round(card.getBoundingClientRect().height),
      };
    }),
  );
  const pageOverflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );

  const shot = `${OUT}/apps-${size.tag}.png`;
  await page.screenshot({ path: shot, fullPage: true });

  results.push({
    viewport: size.tag,
    card_count: cards.length,
    cards,
    page_overflow_px: pageOverflow,
    page_errors: errors,
    bad_responses: badResponses,
  });
  await context.close();
}

const out = {
  base: BASE,
  captured_at: new Date().toISOString(),
  api_apps: appsJson.apps.map((a) => ({
    kind: a.kind,
    running: a.running,
    resource: a.resource ?? null,
  })),
  sizes: results,
};
fs.writeFileSync(`${OUT}/ui-results.json`, JSON.stringify(out, null, 2));
console.log(JSON.stringify(out, null, 2));
await browser.close();
