import { chromium, request } from "@playwright/test";
import fs from "node:fs";

const BASE = "https://10.0.0.220";
const OUT =
  "/mnt/c/Users/Tyler Zhang/Doubao/chats/38457613220875522/landscape/docs/design/audit-2026-12-20-flow-target-ui";
const SIZES = [
  { width: 1440, height: 900, tag: "1440" },
  { width: 760, height: 900, tag: "760" },
  { width: 390, height: 844, tag: "390" },
];
const FAKE_TUN = {
  id: "6d3f0e2a-9b41-4c07-8a55-1f2d6c0b7e91",
  name: "mihomo TUN",
  attach_iface_name: "mihomo-tun",
};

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

async function attachRoutes(page) {
  const handler = async (route) => {
    const resp = await route.fetch();
    const json = await resp.json();
    const rows = Array.isArray(json) ? json : (json.data ?? []);
    if (!rows.some((r) => r.id === FAKE_TUN.id)) rows.push(FAKE_TUN);
    if (Array.isArray(json)) {
      await route.fulfill({ status: 200, json: rows });
    } else {
      await route.fulfill({ status: 200, json: { ...json, data: rows } });
    }
  };
  await page.route("**/api/v1/services/wan-links*", handler);
  return handler;
}

async function openModal(page) {
  await page.getByRole("button", { name: "新建 Flow" }).click();
  await page.waitForSelector(".n-modal", { timeout: 10000 });
  await page.waitForTimeout(600);
}

async function addTarget(page) {
  await page.getByText("增加一条出口规则", { exact: true }).click();
  await page.waitForTimeout(300);
}

async function linkSelect(page) {
  const row = page.locator(".n-dynamic-input-item").last();
  return row.locator(".n-select").nth(1);
}

async function pickOption(page, label) {
  const select = await linkSelect(page);
  await select.click();
  await page.waitForTimeout(350);
  await page
    .locator(".n-base-select-option")
    .filter({ hasText: label })
    .first()
    .click();
  await page.waitForTimeout(250);
}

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
  page.on("response", (resp) => {
    if (resp.status() === 400) badResponses.push(resp.url());
  });
  const routePattern = "**/api/v1/services/wan-links*";
  const handler = await attachRoutes(page);

  await page.goto(`${BASE}/flow`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".flow-page", { timeout: 20000 });
  await page.waitForTimeout(1200);
  await openModal(page);
  await page.locator(".n-modal .n-input-number input").first().fill("9");
  await addTarget(page);
  await pickOption(page, "mihomo TUN");

  const before = await api.get(`${BASE}/api/v1/flow/rules`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  const beforeCount = (await before.json()).data.length;

  await page.getByRole("button", { name: "保存" }).click();
  const toast = page
    .locator(".n-message")
    .filter({ hasText: "出口链路" })
    .last();
  await toast.waitFor({ timeout: 10000 });
  const toastText = (await toast.innerText()).trim();
  await page.waitForTimeout(500);

  const after = await api.get(`${BASE}/api/v1/flow/rules`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  const afterCount = (await after.json()).data.length;
  const modalStillOpen = await page.locator(".n-modal").isVisible();
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );

  await page.screenshot({
    path: `${OUT}/flow-target-${size.tag}-invalid.png`,
    fullPage: false,
  });

  await page.unroute(routePattern, handler);
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.waitForSelector(".flow-page", { timeout: 20000 });
  await page.waitForTimeout(1200);
  await openModal(page);
  await addTarget(page);
  const select = await linkSelect(page);
  await select.click();
  await page.waitForTimeout(350);
  const optionTexts = await page
    .locator(".n-base-select-option")
    .allInnerTexts();
  const menuShot = `${OUT}/flow-target-${size.tag}-options.png`;
  await page.screenshot({ path: menuShot, fullPage: false });
  await page.keyboard.press("Escape");

  results.push({
    viewport: size.tag,
    toast_text: toastText,
    toast_is_zh: toastText.includes("未配置为 WAN 链路"),
    modal_still_open: modalStillOpen,
    rules_before: beforeCount,
    rules_after: afterCount,
    rule_created: afterCount !== beforeCount,
    options: optionTexts.map((s) => s.trim()),
    options_have_tun: optionTexts.some((s) => s.includes("mihomo TUN")),
    options_have_wan: optionTexts.some((s) => s.includes("ens18")),
    page_overflow_px: overflow,
    console_errors: errors,
    bad_response_400: badResponses,
    shots: [
      `flow-target-${size.tag}-invalid.png`,
      `flow-target-${size.tag}-options.png`,
    ],
  });
  await context.close();
}

fs.writeFileSync(`${OUT}/ui-results.json`, JSON.stringify(results, null, 2));
await browser.close();
console.log(JSON.stringify(results, null, 2));
