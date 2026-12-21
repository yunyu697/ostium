// 悬空出口黄条的端到端演示：真机接口不动，用 Playwright 拦截审计响应喂夹具。
// 目的：验证「有悬空时黄条怎么显示、三档是否溢出」，以及拦截撤掉后黄条必须消失。
// 只读：全程只发 GET，不写 Flow / WAN link，也不碰数据库。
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

const FIXTURE = {
  flows: 2,
  unchecked_targets: 1,
  dangling: [
    {
      flow_id: 7,
      name: "audit-demo-absent",
      kind: "interface",
      label: "wan-ghost0",
      link_id: "00000000-0000-4000-8000-000000000007",
      reason: "iface_absent",
    },
    {
      flow_id: 8,
      name: "audit-demo-unknown",
      kind: "interface",
      label: "ens99",
      link_id: "00000000-0000-4000-8000-000000000008",
      reason: "unknown_link",
    },
  ],
};

const api = await request.newContext({ ignoreHTTPSErrors: true });
const login = await api.post(`${BASE}/api/auth/login`, {
  data: { username: "root", password: "root" },
});
const token = (await login.json()).data.token;
if (!token) throw new Error("login failed");
const auth = { Authorization: `Bearer ${token}` };

const version = await (await api.get(`${BASE}/api/version`)).json();
const realResp = await api.get(`${BASE}/api/v1/flow/rules/audit`, {
  headers: auth,
});
const realJson = await realResp.json();
// 真机响应是 `{ "data": ... }` 信封（26.8.10 前前端没解包，见 README）。夹具照真机形状喂。
const envelope = (payload) => ({ ...realJson, data: payload });

const baseline = {
  status: realResp.status(),
  envelope_style: Object.prototype.hasOwnProperty.call(realJson, "data")
    ? "wrapped"
    : "bare",
  flows: realJson?.data?.flows ?? realJson?.flows ?? null,
  dangling: (realJson?.data?.dangling ?? realJson?.dangling ?? []).length,
};

const browser = await chromium.launch({
  headless: true,
  args: ["--ignore-certificate-errors"],
});

const sizes = [];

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
  page.on("request", (req) => {
    // 面板自身的更新检查走 POST，与本次取证无关，别把它记成「脚本写了东西」。
    if (req.method() === "GET") return;
    if (req.url().includes("/api/v1/system/update/check")) return;
    errors.push(`非 GET 请求：${req.method()} ${req.url()}`);
  });

  await page.route("**/api/v1/flow/rules/audit*", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify(envelope(FIXTURE)),
    }),
  );

  await page.goto(`${BASE}/flow`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".flow-audit", { timeout: 20000 });
  await page.waitForTimeout(1200);

  const banner = await page.evaluate(() => {
    const el = document.querySelector(".flow-audit");
    if (!el) return null;
    const style = getComputedStyle(el);
    return {
      text: el.textContent.trim().replace(/\s+/g, " "),
      items: [...el.querySelectorAll(".flow-audit__item")].map((x) =>
        x.textContent.trim().replace(/\s+/g, " "),
      ),
      height: Math.round(el.getBoundingClientRect().height),
      background: style.backgroundColor,
      radius: style.borderTopLeftRadius,
    };
  });
  const overflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );
  await page.screenshot({
    path: `${OUT}/flow-dangling-${size.tag}.png`,
    fullPage: true,
  });

  // 撤掉拦截、重新加载：真机审计没有悬空项，黄条必须消失。
  await page.unroute("**/api/v1/flow/rules/audit*");
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.waitForTimeout(2500);
  const afterUnroute = await page.evaluate(
    () => document.querySelectorAll(".flow-audit").length,
  );

  sizes.push({
    viewport: size.tag,
    banner,
    page_overflow_px: overflow,
    banner_gone_after_unroute: afterUnroute === 0,
    page_errors: errors,
    bad_responses: badResponses,
  });
  await context.close();
}

await browser.close();
await api.dispose();

const out = {
  base: BASE,
  captured_at: new Date().toISOString(),
  version,
  fixture: FIXTURE,
  baseline,
  sizes,
};
fs.writeFileSync(`${OUT}/dangling-results.json`, JSON.stringify(out, null, 2));
console.log(
  JSON.stringify(
    {
      version,
      baseline,
      sizes: sizes.map((s) => ({
        viewport: s.viewport,
        height: s.banner?.height ?? null,
        items: s.banner?.items?.length ?? 0,
        overflow: s.page_overflow_px,
        gone_after_unroute: s.banner_gone_after_unroute,
        errors: s.page_errors,
        bad: s.bad_responses,
      })),
    },
    null,
    2,
  ),
);
