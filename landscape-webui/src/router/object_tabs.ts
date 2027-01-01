/**
 * 对象页 / 系统设置页签条（N75）与顶栏全局入口的同源清单。
 *
 * 页签名称与顺序照唯一视觉基线 `docs/design/v0/screens.html` 的 `.objtabbar`：
 *   WAN 8 / LAN 3 / DNS 6 / NAT 3 / HOST 4 / SYS 4。
 * 页类与页签组归属见 `docs/design/v0/screen-inventory.json`（audit-screens.mjs 校验）。
 * 这里只放「组 / 顺序 / 激活判据 / 目标路由」，数据由页面自己读。
 */
export type ObjectTabGroupKey = "WAN" | "DNS" | "NAT" | "LAN" | "HOST" | "SYS";

export interface ObjectTabDef {
  key: string;
  labelKey: string;
  /** 无动态参数时的点击落点路由名 */
  targetName: string;
  /** 带 `:id` 的链路页签：当前路由有 id 时优先落这里（WAN 质量/概览/设置） */
  paramTargetName?: string;
  /** 目标路由依赖 `/links/:id` 的 id；没有 id 时由组件先取第一条链路，取不到则禁用 */
  needsLinkId?: boolean;
  /** 命中这些路由名时该页签高亮 */
  activeNames: string[];
}

export interface ObjectTabGroupDef {
  key: ObjectTabGroupKey;
  labelKey: string;
  /** 对象页签条底提示；系统设置页不显示「页签只属于这个对象」 */
  objectHint: boolean;
  tabs: ObjectTabDef[];
}

export const OBJECT_TAB_GROUPS: ObjectTabGroupDef[] = [
  {
    key: "WAN",
    labelKey: "routes.objtab_group_wan",
    objectHint: true,
    tabs: [
      {
        key: "overview",
        labelKey: "routes.tab_wan_overview",
        targetName: "routes.link",
        paramTargetName: "routes.link",
        needsLinkId: true,
        activeNames: ["routes.link"],
      },
      {
        key: "settings",
        labelKey: "routes.tab_wan_settings",
        targetName: "routes.link-settings",
        paramTargetName: "routes.link-settings",
        needsLinkId: true,
        activeNames: ["routes.link-settings"],
      },
      {
        key: "quality",
        labelKey: "routes.tab_wan_quality",
        targetName: "routes.wan-quality",
        paramTargetName: "routes.link-quality",
        activeNames: ["routes.link-quality", "routes.wan-quality"],
      },
      {
        key: "routing",
        labelKey: "routes.tab_wan_routing",
        targetName: "routes.routes",
        activeNames: ["routes.routes", "routes.ipv6-pd"],
      },
      {
        key: "failover",
        labelKey: "routes.tab_wan_failover",
        targetName: "routes.wan-failover",
        activeNames: ["routes.wan-failover"],
      },
      {
        key: "speedtest",
        labelKey: "routes.tab_wan_speedtest",
        targetName: "routes.speedtest",
        activeNames: ["routes.speedtest"],
      },
      {
        key: "capture",
        labelKey: "routes.tab_wan_capture",
        targetName: "routes.capture",
        activeNames: ["routes.capture"],
      },
      {
        key: "manage",
        labelKey: "routes.tab_wan_manage",
        targetName: "routes.links",
        activeNames: ["routes.links"],
      },
    ],
  },
  {
    key: "DNS",
    labelKey: "routes.objtab_group_dns",
    objectHint: true,
    tabs: [
      {
        key: "upstream",
        labelKey: "routes.tab_dns_upstream",
        targetName: "routes.dns-upstream",
        activeNames: ["routes.dns-upstream"],
      },
      {
        key: "redirect",
        labelKey: "routes.tab_dns_redirect",
        targetName: "routes.dns-redirect",
        activeNames: ["routes.dns-redirect"],
      },
      {
        key: "providers",
        labelKey: "routes.tab_dns_providers",
        targetName: "routes.dns-provider-profiles",
        activeNames: ["routes.dns-provider-profiles"],
      },
      {
        key: "ddns",
        labelKey: "routes.tab_dns_ddns",
        targetName: "routes.ddns",
        activeNames: ["routes.ddns"],
      },
      {
        key: "acme",
        labelKey: "routes.tab_dns_acme",
        targetName: "routes.cert-accounts",
        activeNames: ["routes.cert-accounts"],
      },
      {
        key: "certs",
        labelKey: "routes.tab_dns_certs",
        targetName: "routes.certs",
        activeNames: ["routes.certs"],
      },
    ],
  },
  {
    key: "NAT",
    labelKey: "routes.objtab_group_nat",
    objectHint: true,
    tabs: [
      {
        key: "v4",
        labelKey: "routes.tab_nat_v4",
        targetName: "routes.nat-v4",
        activeNames: ["routes.nat-v4"],
      },
      {
        key: "v6",
        labelKey: "routes.tab_nat_v6",
        targetName: "routes.nat-v6",
        activeNames: ["routes.nat-v6"],
      },
      {
        key: "upnp",
        labelKey: "routes.tab_nat_upnp",
        targetName: "routes.upnp",
        activeNames: ["routes.upnp"],
      },
    ],
  },
  {
    key: "LAN",
    labelKey: "routes.objtab_group_lan",
    objectHint: true,
    tabs: [
      {
        key: "devices",
        labelKey: "routes.tab_lan_devices",
        targetName: "routes.lan-devices",
        activeNames: ["routes.lan-devices"],
      },
      {
        key: "wol",
        labelKey: "routes.tab_lan_wol",
        targetName: "routes.wol",
        activeNames: ["routes.wol"],
      },
      {
        key: "mac",
        labelKey: "routes.tab_lan_mac",
        targetName: "routes.mac-binding",
        activeNames: ["routes.mac-binding"],
      },
    ],
  },
  {
    key: "HOST",
    labelKey: "routes.objtab_group_host",
    objectHint: true,
    tabs: [
      {
        key: "overview",
        labelKey: "routes.tab_host_overview",
        targetName: "routes.host",
        activeNames: ["routes.host"],
      },
      {
        key: "gateway",
        labelKey: "routes.tab_host_gateway",
        targetName: "routes.gateway",
        activeNames: ["routes.gateway"],
      },
      {
        key: "memory",
        labelKey: "routes.tab_host_memory",
        targetName: "routes.self-monitor-memory",
        activeNames: ["routes.self-monitor-memory"],
      },
      {
        key: "power",
        labelKey: "routes.tab_host_power",
        targetName: "routes.power-health",
        activeNames: ["routes.power-health"],
      },
    ],
  },
  {
    key: "SYS",
    labelKey: "routes.objtab_group_sys",
    objectHint: false,
    tabs: [
      {
        key: "backup",
        labelKey: "routes.tab_sys_backup",
        targetName: "routes.config",
        activeNames: ["routes.config"],
      },
      {
        key: "firmware",
        labelKey: "routes.tab_sys_firmware",
        targetName: "routes.about",
        activeNames: ["routes.about"],
      },
      {
        key: "guard",
        labelKey: "routes.tab_sys_guard",
        targetName: "routes.guard",
        activeNames: ["routes.guard"],
      },
      {
        key: "diagnostics",
        labelKey: "routes.tab_sys_diagnostics",
        targetName: "routes.diagnostics",
        activeNames: ["routes.diagnostics"],
      },
    ],
  },
];

export interface ActiveObjectTab {
  group: ObjectTabGroupDef;
  tab: ObjectTabDef;
}

/** 路由名 → 命中的页签组与页签；不在清单里的页面不挂页签条。 */
export function activeObjectTab(
  routeName: string | symbol | null | undefined,
): ActiveObjectTab | null {
  if (typeof routeName !== "string" || !routeName) return null;
  for (const group of OBJECT_TAB_GROUPS) {
    for (const tab of group.tabs) {
      if (tab.activeNames.includes(routeName)) return { group, tab };
    }
  }
  return null;
}

/** 同一路由名只允许被一个页签声明，防两组各认一页造成双高亮。 */
export function objectTabRouteOwners(): Map<string, string> {
  const owners = new Map<string, string>();
  for (const group of OBJECT_TAB_GROUPS) {
    for (const tab of group.tabs) {
      for (const name of tab.activeNames) {
        owners.set(name, `${group.key}/${tab.key}`);
      }
    }
  }
  return owners;
}

/** 路由名 → 页签点击目标（无动态参数时的默认落点），用于核对目标唯一。 */
export function objectTabTargets(): Map<string, string> {
  const targets = new Map<string, string>();
  for (const group of OBJECT_TAB_GROUPS) {
    for (const tab of group.tabs) {
      const key = `${group.key}/${tab.key}`;
      targets.set(tab.targetName, key);
      if (tab.paramTargetName) targets.set(tab.paramTargetName, key);
    }
  }
  return targets;
}

/* ─────────────── 顶栏全局入口（总览 / 事件日志 / 系统设置） ─────────────── */

export type GlobalNavKey = "overview" | "events" | "system";

export interface GlobalNavDef {
  key: GlobalNavKey;
  labelKey: string;
  targetName: string;
}

export const GLOBAL_NAV: GlobalNavDef[] = [
  {
    key: "overview",
    labelKey: "routes.nav_overview",
    targetName: "routes.dashboard",
  },
  { key: "events", labelKey: "routes.nav_events", targetName: "routes.alerts" },
  { key: "system", labelKey: "routes.nav_system", targetName: "routes.config" },
];

/**
 * 顶栏当前高亮：系统设置四页只亮「系统设置」，事件日志与其设置页都亮「事件日志」。
 * 其余全局页（拓扑、应用管理、应用门户、连接/DNS 指标）都属于「总览」这一组入口
 * （帧 f-t6、p-apps-manage、p-portal、p-connect-*、p-dns-metric）。
 */
const OVERVIEW_GLOBAL_ROUTES = new Set([
  "routes.dashboard",
  "routes.topology",
  "routes.apps-manage",
  "routes.portal",
  "routes.connect-live",
  "routes.connect-history",
  "routes.connect-history-src",
  "routes.connect-history-dst",
  "routes.connect-iface",
  "routes.connect-src",
  "routes.connect-dst",
  "routes.dns-metric",
]);

export function activeGlobalNav(
  routeName: string | symbol | null | undefined,
): GlobalNavKey | null {
  if (typeof routeName !== "string" || !routeName) return null;
  if (OVERVIEW_GLOBAL_ROUTES.has(routeName)) return "overview";
  if (routeName === "routes.alerts" || routeName === "routes.alert-settings")
    return "events";
  if (activeObjectTab(routeName)?.group.key === "SYS") return "system";
  return null;
}
