import { describe, expect, it } from "vitest";
import wireguard from "@/views/WireGuard.vue?raw";
import wanFailover from "@/views/WanFailover.vue?raw";
import adguard from "@/views/Adguard.vue?raw";
import zhWireguard from "@/i18n/zh/wireguard/index.ts?raw";
import enWireguard from "@/i18n/en/wireguard/index.ts?raw";
import zhFailover from "@/i18n/zh/wan_failover/index.ts?raw";
import enFailover from "@/i18n/en/wan_failover/index.ts?raw";
import zhAdguard from "@/i18n/zh/adguard.ts?raw";
import enAdguard from "@/i18n/en/adguard.ts?raw";

function between(source: string, start: string, end: string): string {
  const a = source.indexOf(start);
  expect(a, `missing start: ${start}`).toBeGreaterThanOrEqual(0);
  const b = source.indexOf(end, a + start.length);
  expect(b, `missing end: ${end}`).toBeGreaterThan(a);
  return source.slice(a, b);
}

function expectOrder(source: string, steps: string[]) {
  let cursor = 0;
  for (const step of steps) {
    const found = source.indexOf(step, cursor);
    expect(found, `missing ordered step: ${step}`).toBeGreaterThanOrEqual(0);
    cursor = found + step.length;
  }
}

describe("batch 18 rule gates", () => {
  it("wireguard peer creation immediately exports client config once and allows copying it", () => {
    const create = between(
      wireguard,
      "async function createPeer()",
      "function openPeerDetail",
    );
    expectOrder(create, [
      "new Set(snapshot.value.peers.map",
      "const next = await add_wireguard_peer(",
      "applySnapshot(next)",
      "next.peers.find((peer) => !beforeIds.has(peer.id))",
      "await get_wireguard_peer_config(created.id)",
      "inView.exportable = false",
      "showClient.value = true",
    ]);
    const copy = between(
      wireguard,
      "async function copyClientConfig()",
      "async function removeSelectedPeer",
    );
    expect(copy).toContain(
      "navigator.clipboard.writeText(clientConfig.value.content)",
    );
    const exportPeer = between(
      wireguard,
      "async function exportSelectedPeer()",
      "async function copyClientConfig()",
    );
    expect(exportPeer).toContain("if (!peer.exportable)");
    expect(exportPeer).toContain(
      'message.warning(t("wireguard.peer_not_exportable"))',
    );
    expect(wireguard).toContain('@click="exportSelectedPeer"');
    const modal = between(
      wireguard,
      'v-model:show="showClient"',
      "</n-drawer>",
    );
    expect(modal).toContain("{{ clientConfig?.content }}");
    expect(modal).toContain('@click="copyClientConfig"');
    expect(zhWireguard).toContain("只显示这一次");
    expect(enWireguard).toContain("shown only now");
  });

  it("wan failover waiting idle holds sessions and manual force failback asks confirmation", () => {
    const canForce = between(
      wanFailover,
      "const can_force_failback = computed(",
      "const state_type = computed",
    );
    expect(canForce).toContain("snapshot.value.enabled");
    expect(canForce).toContain('snapshot.value.sticky_state === "busy"');
    expect(canForce).toContain('snapshot.value.state === "waiting_idle"');
    const force = between(
      wanFailover,
      "function force_failback()",
      "function state_label",
    );
    expectOrder(force, [
      "dialog.warning({",
      'content: t("wan_failover.force_failback_confirm")',
      "onPositiveClick: async () => {",
      "await force_failback_wan_failover()",
    ]);
    expect(force.match(/force_failback_wan_failover\(/g)?.length).toBe(1);
    expect(zhFailover).toContain("备用链路上的活动连接将被重置");
    expect(enFailover).toContain("resets active sessions on the standby");
    const buttonAt = wanFailover.indexOf('v-if="can_force_failback"');
    expect(buttonAt).toBeGreaterThanOrEqual(0);
    const button = wanFailover.slice(buttonAt, buttonAt + 300);
    expect(button).toContain('@click="force_failback"');
  });

  it("adguard update panel keeps explicit target version while offering latest", () => {
    const install = between(
      adguard,
      "async function installVersion(version?: string)",
      "async function toggleRunning",
    );
    expect(install).toContain(
      '(version ?? targetVersion.value).trim().replace(/^v/, "")',
    );
    expect(install).toContain(
      "install_adguard(target, snapshot.value.upstream)",
    );
    const panel = between(
      adguard,
      '<div class="ad-panel-row ad-panel-stack">',
      "</NModal>",
    );
    expect(panel).toContain('v-model:value="targetVersion"');
    expectOrder(panel, [
      't("adguard.panel_target")',
      'v-model:value="targetVersion"',
      '@click="installVersion(releaseInfo.latest)"',
      '@click="installVersion()"',
      't("adguard.install_target")',
    ]);
    expect(zhAdguard).toContain('panel_target: "指定版本"');
    expect(enAdguard).toContain('panel_target: "Target version"');
    expect(zhAdguard).toContain('install_target: "安装指定版本"');
    expect(enAdguard).toContain('install_target: "Install this version"');
  });
});
