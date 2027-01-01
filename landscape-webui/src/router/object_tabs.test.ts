import { describe, expect, it } from "vitest";
import layout from "@/layouts/MainLayout.vue?raw";
import tabbar from "@/components/layout/ObjTabBar.vue?raw";
import topnav from "@/components/layout/GlobalTopNav.vue?raw";
import {
  OBJECT_TAB_GROUPS,
  activeGlobalNav,
  activeObjectTab,
  objectTabRouteOwners,
  objectTabTargets,
} from "./object_tabs";

const expectedTabs: Record<string, string[]> = {
  WAN: [
    "routes.tab_wan_overview",
    "routes.tab_wan_settings",
    "routes.tab_wan_quality",
    "routes.tab_wan_routing",
    "routes.tab_wan_failover",
    "routes.tab_wan_speedtest",
    "routes.tab_wan_capture",
    "routes.tab_wan_manage",
  ],
  DNS: [
    "routes.tab_dns_upstream",
    "routes.tab_dns_redirect",
    "routes.tab_dns_providers",
    "routes.tab_dns_ddns",
    "routes.tab_dns_acme",
    "routes.tab_dns_certs",
  ],
  NAT: ["routes.tab_nat_v4", "routes.tab_nat_v6", "routes.tab_nat_upnp"],
  LAN: ["routes.tab_lan_devices", "routes.tab_lan_wol", "routes.tab_lan_mac"],
  HOST: [
    "routes.tab_host_overview",
    "routes.tab_host_gateway",
    "routes.tab_host_memory",
    "routes.tab_host_power",
  ],
  SYS: [
    "routes.tab_sys_backup",
    "routes.tab_sys_firmware",
    "routes.tab_sys_guard",
    "routes.tab_sys_diagnostics",
  ],
};

describe("六组页签与基线同组同名同序（N75）", () => {
  it("组顺序固定：WAN / DNS / NAT / LAN / HOST / SYS", () => {
    expect(OBJECT_TAB_GROUPS.map((g) => g.key)).toEqual([
      "WAN",
      "DNS",
      "NAT",
      "LAN",
      "HOST",
      "SYS",
    ]);
  });

  it("每组页签数量、键顺序与名称照 screens.html", () => {
    for (const group of OBJECT_TAB_GROUPS) {
      expect(group.tabs.map((t) => t.labelKey)).toEqual(
        expectedTabs[group.key],
      );
      expect(new Set(group.tabs.map((t) => t.key)).size).toBe(
        group.tabs.length,
      );
    }
    expect(OBJECT_TAB_GROUPS.map((g) => g.tabs.length)).toEqual([
      8, 6, 3, 3, 4, 4,
    ]);
  });

  it("系统设置不显示对象页提示，其余五组显示", () => {
    for (const group of OBJECT_TAB_GROUPS) {
      expect(group.objectHint).toBe(group.key !== "SYS");
    }
  });
});

describe("页签激活高亮（N75）", () => {
  it.each([
    ["routes.link", "WAN", "overview"],
    ["routes.link-settings", "WAN", "settings"],
    ["routes.link-quality", "WAN", "quality"],
    ["routes.wan-quality", "WAN", "quality"],
    ["routes.routes", "WAN", "routing"],
    ["routes.ipv6-pd", "WAN", "routing"],
    ["routes.wan-failover", "WAN", "failover"],
    ["routes.speedtest", "WAN", "speedtest"],
    ["routes.capture", "WAN", "capture"],
    ["routes.links", "WAN", "manage"],
    ["routes.dns-upstream", "DNS", "upstream"],
    ["routes.dns-redirect", "DNS", "redirect"],
    ["routes.dns-provider-profiles", "DNS", "providers"],
    ["routes.ddns", "DNS", "ddns"],
    ["routes.cert-accounts", "DNS", "acme"],
    ["routes.certs", "DNS", "certs"],
    ["routes.nat-v4", "NAT", "v4"],
    ["routes.nat-v6", "NAT", "v6"],
    ["routes.upnp", "NAT", "upnp"],
    ["routes.lan-devices", "LAN", "devices"],
    ["routes.wol", "LAN", "wol"],
    ["routes.mac-binding", "LAN", "mac"],
    ["routes.host", "HOST", "overview"],
    ["routes.gateway", "HOST", "gateway"],
    ["routes.self-monitor-memory", "HOST", "memory"],
    ["routes.power-health", "HOST", "power"],
    ["routes.config", "SYS", "backup"],
    ["routes.about", "SYS", "firmware"],
    ["routes.guard", "SYS", "guard"],
    ["routes.diagnostics", "SYS", "diagnostics"],
  ])("%s → %s/%s", (routeName, groupKey, tabKey) => {
    const hit = activeObjectTab(routeName);
    expect(hit?.group.key).toBe(groupKey);
    expect(hit?.tab.key).toBe(tabKey);
  });

  it("非页签组页面不显示页签条", () => {
    for (const name of [
      "routes.dashboard",
      "routes.alerts",
      "routes.topology",
      "routes.flow",
      "routes.firewall",
      "routes.dns-metric",
    ]) {
      expect(activeObjectTab(name)).toBeNull();
    }
  });
});

describe("路由唯一与点击落点（N75）", () => {
  it("同一路由名只被一个页签认领，点击目标不重复", () => {
    const owners = new Map<string, string>();
    const targets = new Map<string, string>();
    for (const group of OBJECT_TAB_GROUPS) {
      for (const tab of group.tabs) {
        const owner = `${group.key}/${tab.key}`;
        for (const name of tab.activeNames) {
          expect(owners.has(name), `${name} 被重复认领`).toBe(false);
          owners.set(name, owner);
        }
        for (const name of [tab.targetName, tab.paramTargetName].filter(
          Boolean,
        ) as string[]) {
          const prev = targets.get(name);
          expect(
            prev === undefined || prev === owner,
            `${name} 目标冲突：${prev} vs ${owner}`,
          ).toBe(true);
          targets.set(name, owner);
        }
      }
    }
    expect(objectTabRouteOwners().size).toBe(owners.size);
    expect(objectTabTargets().get("routes.wan-quality")).toBe("WAN/quality");
    expect(objectTabTargets().get("routes.link-quality")).toBe("WAN/quality");
    expect(objectTabTargets().get("routes.link")).toBe("WAN/overview");
    expect(objectTabTargets().get("routes.host")).toBe("HOST/overview");
    expect(objectTabTargets().get("routes.diagnostics")).toBe(
      "SYS/diagnostics",
    );
  });

  it("页签条在布局层内、由共享组件渲染；对象提示不进系统设置", () => {
    expect(layout).toContain("<ObjTabBar");
    expect(layout).toContain("<GlobalTopNav");
    expect(tabbar).toContain('class="objtabbar"');
    expect(tabbar).toContain('v-if="group.objectHint"');
    expect(tabbar).toContain("routes.objtab_hint");
    expect(tabbar).toContain(":aria-selected");
    expect(topnav).toContain('class="topnav"');
  });
});

describe("顶栏全局入口高亮（N75）", () => {
  it.each([
    ["routes.dashboard", "overview"],
    ["routes.topology", "overview"],
    ["routes.apps-manage", "overview"],
    ["routes.portal", "overview"],
    ["routes.connect-live", "overview"],
    ["routes.connect-history", "overview"],
    ["routes.connect-history-src", "overview"],
    ["routes.connect-history-dst", "overview"],
    ["routes.connect-iface", "overview"],
    ["routes.connect-src", "overview"],
    ["routes.connect-dst", "overview"],
    ["routes.dns-metric", "overview"],
    ["routes.alerts", "events"],
    ["routes.alert-settings", "events"],
    ["routes.config", "system"],
    ["routes.about", "system"],
    ["routes.guard", "system"],
    ["routes.diagnostics", "system"],
  ])("%s → %s", (routeName, expected) => {
    expect(activeGlobalNav(routeName)).toBe(expected);
  });

  it("页签组页面不会误亮顶栏入口", () => {
    expect(activeGlobalNav("routes.dns-upstream")).toBeNull();
    expect(activeGlobalNav("routes.nat-v4")).toBeNull();
    expect(activeGlobalNav("routes.links")).toBeNull();
    expect(activeGlobalNav("routes.host")).toBeNull();
  });
});
