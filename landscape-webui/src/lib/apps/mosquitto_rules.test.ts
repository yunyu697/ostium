import { describe, expect, it } from "vitest";
import mosquitto from "@/views/Mosquitto.vue?raw";

function between(source: string, start: string, end: string): string {
  const a = source.indexOf(start);
  expect(a, `missing start: ${start}`).toBeGreaterThanOrEqual(0);
  const b = source.indexOf(end, a + start.length);
  expect(b, `missing end: ${end}`).toBeGreaterThan(a);
  return source.slice(a, b);
}

describe("mosquitto page rules", () => {
  it("header order and update panel fields", () => {
    const head = between(
      mosquitto,
      '<div class="mq-head">',
      '<div class="save-line"',
    );
    const fresh = head.indexOf("<PageFresh");
    const check = head.indexOf("{{ checkUpdateText }}");
    const toggle = head.indexOf('@click="toggleRunning"');
    expect(fresh).toBeGreaterThan(-1);
    expect(check).toBeGreaterThan(fresh);
    expect(toggle).toBeGreaterThan(check);
    expect(head).not.toContain("openLogs");
    expect(head).not.toContain("uninstall");

    for (const key of [
      "mosquitto.panel_current",
      "mosquitto.panel_latest",
      "mosquitto.panel_source",
      "mosquitto.panel_target",
      "mosquitto.panel_notify",
    ]) {
      expect(mosquitto, `panel missing ${key}`).toContain(key);
    }
    expect(mosquitto).toContain(
      'const latest = (releaseInfo.value?.latest ?? "").trim().replace(/^v/, "");',
    );
    expect(mosquitto).toContain(
      'const target = raw.trim().replace(/^v/, "") || latest;',
    );
    expect(mosquitto).not.toContain(':disabled="!targetVersion.trim()"');
  });
});
