import { describe, expect, it } from "vitest";
import configHistoryCard from "@/components/config/ConfigHistoryCard.vue?raw";
import configView from "@/views/Config.vue?raw";
import zhHistory from "@/i18n/zh/config/history.ts?raw";
import enHistory from "@/i18n/en/config/history.ts?raw";

function between(source: string, start: string, end: string): string {
  const a = source.indexOf(start);
  expect(a, `missing start: ${start}`).toBeGreaterThanOrEqual(0);
  const b = source.indexOf(end, a + start.length);
  expect(b, `missing end: ${end}`).toBeGreaterThan(a);
  return source.slice(a, b);
}

describe("config history card rules", () => {
  it("entry stays in the data group and actions follow view > diff > download > restore", () => {
    const template = between(configView, "<template>", "</template>");
    const dataStart = template.indexOf("active_group === 'data'");
    expect(dataStart).toBeGreaterThanOrEqual(0);
    const dataOpen = template.lastIndexOf("<div", dataStart);
    const dataClose = template.indexOf("</div>", dataStart);
    expect(dataOpen).toBeGreaterThanOrEqual(0);
    expect(dataClose).toBeGreaterThan(dataStart);
    const dataBlock = template.slice(dataOpen, dataClose);
    expect(dataBlock).toContain("<ConfigHistoryCard");
    expect(template.match(/<ConfigHistoryCard\b/g)?.length).toBe(1);

    const actionsStart = configHistoryCard.indexOf('<div class="cfh-actions">');
    expect(actionsStart).toBeGreaterThanOrEqual(0);
    const actions = between(
      configHistoryCard.slice(actionsStart),
      "",
      "</div>",
    );
    const clicks = Array.from(actions.matchAll(/@click="([^"]+)"/g)).map(
      (m) => m[1],
    );
    expect(clicks).toEqual([
      "open_view(meta)",
      "open_diff(meta)",
      "download(meta)",
      "confirm_restore(meta)",
      "confirm_safe_apply(meta)",
    ]);
  });

  it("restore requires a second confirmation that says it takes effect after restart", () => {
    const restore = between(
      configHistoryCard,
      "function confirm_restore",
      "function confirm_safe_apply",
    );
    expect(restore).toContain("dialog.warning({");
    expect(restore).toContain('title: t("config.history_restore_title")');
    expect(restore).toContain('content: t("config.history_restore_confirm")');
    expect(restore).toContain(
      'positiveText: t("config.history_restore_confirm_btn")',
    );
    expect(restore).toContain('negativeText: t("common.cancel")');
    expect(restore).toContain("onPositiveClick:");
    expect(restore).toContain("restore_config_revision(meta.id)");
    expect(configHistoryCard).toContain('@click="confirm_restore(meta)"');
    expect(configHistoryCard).not.toContain('@click="restore_config_revision');

    const zhConfirm = between(
      zhHistory,
      "history_restore_confirm:",
      "history_restore_confirm_btn:",
    );
    const enConfirm = between(
      enHistory,
      "history_restore_confirm:",
      "history_restore_confirm_btn:",
    );
    expect(zhConfirm).toContain("重启后生效");
    expect(enConfirm).toContain("takes effect after restart");
  });
});
