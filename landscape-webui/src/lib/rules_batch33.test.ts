import { describe, expect, it } from "vitest";
import guestNetwork from "@/views/GuestNetwork.vue?raw";
import wifiGuestAp from "@/views/WifiGuestAp.vue?raw";
import zhGuest from "@/i18n/zh/guest_network/index.ts?raw";
import enGuest from "@/i18n/en/guest_network/index.ts?raw";
import zhWifi from "@/i18n/zh/wifi_guest_ap/index.ts?raw";
import enWifi from "@/i18n/en/wifi_guest_ap/index.ts?raw";

function between(text: string, start: string, end: string): string {
  const from = text.indexOf(start);
  const to = text.indexOf(end, from + start.length);
  expect(from, `missing start marker: ${start}`).toBeGreaterThanOrEqual(0);
  expect(to, `missing end marker: ${end}`).toBeGreaterThan(from);
  return text.slice(from, to);
}

describe("batch 33 rule gates", () => {
  it("guest network wizard has three steps, confirms destructive delete and previews the real pool", () => {
    expect(guestNetwork).toContain("const step = ref(1);");
    expect(guestNetwork).toContain("step.value = Math.min(3, step.value + 1);");
    expect(guestNetwork).toContain("step.value = Math.max(1, step.value - 1);");
    expect(guestNetwork).toContain('<n-steps :current="step"');
    expect(guestNetwork).toContain(
      ":title=\"t('guest_network.step_identity')\"",
    );
    expect(guestNetwork).toContain(":title=\"t('guest_network.step_pool')\"");
    expect(guestNetwork).toContain(
      ":title=\"t('guest_network.step_confirm')\"",
    );
    expect(guestNetwork).toContain('v-if="step === 1"');
    expect(guestNetwork).toContain('v-else-if="step === 2"');
    expect(guestNetwork).toContain(
      'v-if="step < 3" type="primary" @click="next_step"',
    );
    expect(guestNetwork).toContain(
      'v-else type="primary" :loading="creating" @click="submit"',
    );

    expect(guestNetwork).toContain("const poolPreview = computed(() => {");
    expect(guestNetwork).toContain("const generated = default_pool();");
    expect(guestNetwork).toContain(
      "return `${start || generated.start} – ${end || generated.end}`;",
    );
    expect(guestNetwork).toContain(
      "const start = ip === network ? network + 1 : ip + 1;",
    );
    expect(guestNetwork).toContain("end: int_to_ip((broadcast - 1) >>> 0),");
    expect(guestNetwork).toContain("{{ poolPreview }}");

    const confirm = between(
      guestNetwork,
      "function confirm_delete(item: GuestNetwork) {",
      "async function remove(item: GuestNetwork) {",
    );
    expect(confirm).toContain("dialog.warning({");
    expect(confirm).toContain(
      'content: t("guest_network.delete_confirm", { name: item.name }),',
    );
    expect(confirm).toContain("onPositiveClick: () => remove(item),");
    expect(guestNetwork).toContain('@click="confirm_delete(item)"');
    expect(zhGuest).toContain(
      '"将删除 {name} 的 VLAN、DHCP 地址池和隔离规则，删除后不可恢复。"',
    );
    expect(enGuest).toContain(
      '"This deletes the VLAN, DHCP pool and isolation rules for {name}. It cannot be undone."',
    );
  });

  it("wifi guest ap preview shows server config and real pool while delete asks for confirmation", () => {
    const steps = between(
      wifiGuestAp,
      "const anchor_steps = computed(() => [",
      "]);",
    );
    for (const key of [
      "anchor_step_radio",
      "anchor_step_ap",
      "anchor_step_lan",
    ]) {
      expect(steps).toContain(`t("wifi_guest_ap.${key}")`);
    }
    expect(steps).toContain("active: true");
    expect(wifiGuestAp).toContain(':steps="anchor_steps"');

    expect(wifiGuestAp).toContain('@click="open_preview"');
    expect(wifiGuestAp).toContain('t("wifi_guest_ap.preview_action")');
    const openPreview = between(
      wifiGuestAp,
      "async function open_preview() {",
      "function confirm_delete() {",
    );
    expect(openPreview).toContain(
      "preview.value = await preview_wifi_guest_ap(payload());",
    );
    expect(openPreview).toContain("previewOpen.value = true;");
    expect(openPreview).not.toContain("apply_wifi_guest_ap(");
    expect(openPreview).not.toContain("delete_wifi_guest_ap(");

    expect(wifiGuestAp).toContain('v-model:show="previewOpen"');
    expect(wifiGuestAp).toContain('v-for="warning in preview?.warnings || []"');
    expect(wifiGuestAp).toContain("preview?.channel ?? dash");
    expect(wifiGuestAp).toContain("preview?.range_start");
    expect(wifiGuestAp).toContain("preview?.range_end");
    expect(wifiGuestAp).toContain(
      '<pre class="wgap-code">{{ preview?.hostapd_config }}</pre>',
    );

    const confirm = between(
      wifiGuestAp,
      "function confirm_delete() {",
      "async function remove() {",
    );
    expect(confirm).toContain("dialog.warning({");
    expect(confirm).toContain('positiveButtonProps: { type: "error" },');
    expect(confirm).toContain("onPositiveClick: () => remove(),");
    expect(wifiGuestAp).toContain('@click="confirm_delete"');
    expect(zhWifi).toContain(
      'delete_confirm: "将停止 hostapd、撤销地址池与隔离规则，已连接的访客会断开。"',
    );
    expect(enWifi).toContain(
      '"This stops hostapd and removes the DHCP pool and isolation rules; connected guests will drop."',
    );
  });
});
