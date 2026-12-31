import { describe, expect, it } from "vitest";
import updatePanel from "@/components/layout/header/UpdatePanel.vue?raw";
import updateBadge from "@/components/layout/header/UpdateBadge.vue?raw";
import about from "@/views/About.vue?raw";
import appDetail from "@/views/apps/AppDetail.vue?raw";
import adguard from "@/views/Adguard.vue?raw";
import guard from "@/views/Guard.vue?raw";
import mosquitto from "@/views/Mosquitto.vue?raw";
import frp from "@/views/Frp.vue?raw";
import updateStore from "@/stores/systemUpdate.ts?raw";
import zhAbout from "@/i18n/zh/about/index.ts?raw";
import enAbout from "@/i18n/en/about/index.ts?raw";
import zhAdguard from "@/i18n/zh/adguard.ts?raw";
import enAdguard from "@/i18n/en/adguard.ts?raw";
import zhFrp from "@/i18n/zh/frp/index.ts?raw";
import enFrp from "@/i18n/en/frp/index.ts?raw";
import systemUpdateApi from "@/api/systemUpdate.ts?raw";

function between(source: string, start: string, end: string): string {
  const a = source.indexOf(start);
  expect(a, `missing start: ${start}`).toBeGreaterThanOrEqual(0);
  const b = source.indexOf(end, a + start.length);
  expect(b, `missing end: ${end}`).toBeGreaterThan(a);
  return source.slice(a, b);
}

function checkUpdateBody(source: string): string {
  return between(
    source,
    "async function checkUpdate(",
    "async function autoCheckUpdate(",
  );
}

describe("update panels", () => {
  it("manual check always opens update panel", () => {
    expect(updateBadge).toContain("store.openPanel()");

    const aboutBody = between(
      about,
      "async function check_now()",
      "/************ 载入",
    );
    expect(aboutBody).toContain("update.openPanel(false);");
    expect(aboutBody).toContain("await update.check(true);");

    const appBody = checkUpdateBody(appDetail);
    const meshOpen = appBody.indexOf("meshUpdateOpen.value = true;");
    const kernelOpen = appBody.indexOf("openKernel();");
    const awaitCheck = appBody.indexOf("const info = await check_app_update");
    expect(meshOpen).toBeGreaterThan(-1);
    expect(kernelOpen).toBeGreaterThan(-1);
    expect(awaitCheck).toBeGreaterThan(meshOpen);
    expect(awaitCheck).toBeGreaterThan(kernelOpen);

    for (const source of [adguard, guard, mosquitto, frp]) {
      expect(source).toMatch(/updateOpen\.value = true;\s*await checkReleases/);
    }
  });

  it("every update panel shows the five fields", () => {
    const panels: Array<[string, string[]]> = [
      [
        updatePanel,
        [
          "about.update.current",
          "about.update.latest",
          "about.update.source",
          "about.update.version",
          "about.update.notify",
        ],
      ],
      [
        appDetail,
        [
          "apps.update.current",
          "apps.update.latest",
          "apps.update.source",
          "apps.update.version",
          "apps.update.notify",
          "apps.kernel.current",
          "apps.kernel.ch_stable",
          "kernelSource",
        ],
      ],
      [
        adguard,
        [
          "adguard.panel_current",
          "adguard.panel_latest",
          "adguard.panel_source",
          "adguard.panel_target",
          "adguard.panel_notify",
          'releaseInfo?.source || "—"',
        ],
      ],
      [
        guard,
        [
          "guard.panel_current",
          "guard.panel_latest",
          "guard.panel_source",
          "guard.panel_target",
          "guard.panel_notify",
        ],
      ],
      [
        mosquitto,
        [
          "mosquitto.panel_current",
          "mosquitto.panel_latest",
          "mosquitto.panel_source",
          "mosquitto.panel_target",
          "mosquitto.panel_notify",
        ],
      ],
      [
        frp,
        [
          "frp.panel_current",
          "frp.panel_latest",
          "frp.panel_source",
          "frp.panel_target",
          "frp.panel_notify",
          'releaseInfo?.source || "—"',
        ],
      ],
    ];
    for (const [source, keys] of panels) {
      for (const key of keys) {
        expect(source, `panel missing ${key}`).toContain(key);
      }
    }
    for (const i18n of [zhAdguard, enAdguard, zhFrp, enFrp]) {
      expect(i18n).toContain("panel_source:");
    }
  });

  it("checking locks button and blocks duplicate clicks", () => {
    expect(updateStore).toContain("if (checking.value) return;");
    expect(updatePanel).toContain(':loading="store.checking"');
    expect(updatePanel).toContain(':disabled="store.busy || store.checking"');
    expect(about).toContain(':loading="update.checking"');
    expect(about).toContain(':disabled="update.checking"');

    expect(checkUpdateBody(appDetail)).toContain(
      "if (updateBusy.value) return;",
    );
    expect(appDetail).toContain(':loading="updateBusy"');
    expect(appDetail).toContain(':disabled="updateBusy"');

    for (const source of [adguard, guard, mosquitto, frp]) {
      expect(source).toContain("if (updateBusy.value) return;");
      expect(source).toContain(':loading="updateBusy"');
      expect(source).toContain(':disabled="updateBusy"');
    }
  });

  it("loading states show text and spinner or skeleton", () => {
    expect(updatePanel).toContain('<n-spin size="small" />');
    expect(updatePanel).toContain("about.update.loading");
    expect(zhAbout).toContain("loading:");
    expect(enAbout).toContain("loading:");

    expect(appDetail).toContain('class="kh-skel"');
    expect(appDetail).toContain('class="kh-checking"');
    expect(appDetail).toContain("apps.update.checking");
    expect(appDetail).toContain("apps.kernel.checking");
  });

  it("update check reads server cache and panel opens without update", () => {
    expect(systemUpdateApi).toContain("refresh = false");
    expect(systemUpdateApi).toContain(
      'api.post("/check", { channel, refresh }',
    );
    expect(updateStore).toContain("function openPanel(checkNow = true)");
    expect(updateStore).toContain("panelOpen.value = true;");
    expect(updateStore).toContain(
      "if (checkNow && notify.value) void check(false);",
    );

    for (const key of [
      "about.update.channel",
      "about.update.source",
      "about.update.version",
      "about.update.notify",
      "store.job",
      "up-job",
    ]) {
      expect(updatePanel, `update panel missing ${key}`).toContain(key);
    }
    expect(updatePanel).not.toMatch(
      /v-if="[^"]*update_available[^"]*"[^>]*class="update-panel"/,
    );
    expect(updatePanel).toContain('v-model:show="store.panelOpen"');
  });
});
