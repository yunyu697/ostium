import { chromium, request } from "@playwright/test";
import fs from "node:fs";

const BASE = "https://10.0.0.220";
const OUT =
  "/mnt/c/Users/Tyler Zhang/Doubao/chats/38457613220875522/landscape/docs/design/audit-2026-12-21-wiring-entry-egress";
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

const kinds = ["mihomo", "sing-box", "tailscale", "zerotier"];
const connections = {};
for (const kind of kinds) {
  const r = await api.get(`${BASE}/api/v1/apps/${kind}/connection`, {
    headers: auth,
  });
  connections[kind] = { status: r.status(), body: await r.json() };
}

const auditResp = await api.get(`${BASE}/api/v1/flow/rules/audit`, {
  headers: auth,
});
const audit = { status: auditResp.status(), body: await auditResp.json() };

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
    nodes.map((card) => ({
      name: card.querySelector(".app-title strong")?.textContent?.trim() ?? "",
      facts: [...card.querySelectorAll(".app-fact")].map((row) => ({
        label: row.querySelector(".app-fact-key")?.textContent?.trim() ?? "",
        value: row.querySelector(".app-fact-val")?.textContent?.trim() ?? "",
        warn: row.classList.contains("app-fact--warn"),
      })),
      scroll_overflow: card.scrollWidth - card.clientWidth,
      height: Math.round(card.getBoundingClientRect().height),
    })),
  );
  const appsOverflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  await page.screenshot({ path: `${OUT}/apps-${size.tag}.png`, fullPage: true });

  errors.length = 0;
  badResponses.length = 0;
  await page.goto(`${BASE}/flow`, { waitUntil: "domcontentloaded" });
  await page.waitForTimeout(2500);
  const banner = await page.evaluate(() => {
    const el = document.querySelector(".flow-audit");
    if (!el) return null;
    return {
      text: el.textContent.trim().replace(/\s+/g, " ").slice(0, 300),
      items: [...el.querySelectorAll(".flow-audit-item")].map((x) =>
        x.textContent.trim().replace(/\s+/g, " "),
      ),
      height: Math.round(el.getBoundingClientRect().height),
    };
  });
  const flowOverflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  await page.screenshot({ path: `${OUT}/flow-${size.tag}.png`, fullPage: true });

  results.push({
    viewport: size.tag,
    apps: { cards, page_overflow_px: appsOverflow },
    flow: { banner, page_overflow_px: flowOverflow },
    page_errors: errors,
    bad_responses: badResponses,
  });
  await context.close();
}

const out = {
  base: BASE,
  captured_at: new Date().toISOString(),
  version,
  connections,
  audit,
  sizes: results,
};
fs.writeFileSync(`${OUT}/ui-results.json`, JSON.stringify(out, null, 2));
console.log(
  JSON.stringify(
    {
      version: out.version,
      connections: Object.fromEntries(
        kinds.map((k) => [
          k,
          {
            status: connections[k].status,
            entry: connections[k].body?.entry?.length ?? 0,
            egress_supported: connections[k].body?.egress?.supported,
            egress_state: connections[k].body?.egress?.state,
          },
        ]),
      ),
      audit: {
        status: audit.status,
        dangling: audit.body?.dangling?.length ?? 0,
        unchecked: audit.body?.unchecked_targets ?? null,
      },
      sizes: results.map((r) => ({
        viewport: r.viewport,
        apps_overflow: r.apps.page_overflow_px,
        flow_overflow: r.flow.page_overflow_px,
        banner: r.flow.banner ? r.flow.banner.height : null,
        warns: r.apps.cards.reduce(
          (n, c) => n + c.facts.filter((f) => f.warn).length,
          0,
        ),
        errors: r.page_errors,
        bad: r.bad_responses,
      })),
    },
    null,
    2,
  ),
);
await browser.close();
