import type { IconRole } from "@/icons/lucide.gen";
import type { AppKind } from "@/api/apps";

export interface NavigationItem {
  name: string;
  /** 图标角色，取值见 design/icons/ICON-SPEC.md；渲染由 AppIcon 负责 */
  iconRole?: IconRole;
  /** 已启用应用的快捷入口：用应用自己的标记代替通用图标 */
  appKind?: AppKind;
  children?: NavigationItem[];
  hideWhenUnavailable?: boolean;
  /** 占位入口：页面还没做，只列在侧栏里，灰色不可点击（不绑路由） */
  disabled?: boolean;
}

/**
 * kind → 该应用「设置」落在哪一页。卡片上的设置按钮、侧栏应用行都读这一份，
 * 全站只有这一张表（原先还有一份 `APP_ROUTE_ALL`，两份表必然漂移）。
 *
 * 四个核心应用（mihomo / sing-box / tailscale / zerotier）的设置是
 * `AppDetail`（`/apps/<kind>`，同一个组件按 props 分 kind）；AdGuard /
 * Mosquitto / Docker 不另造设置页，落它们各自的功能页——页面里就是那份配置，
 * 再复制一份设置表单只会出现两处可改的地方。
 */
export const APP_ROUTE: Record<string, string> = {
  mihomo: "routes.app-mihomo",
  "sing-box": "routes.app-singbox",
  tailscale: "routes.app-tailscale",
  zerotier: "routes.app-zerotier",
  adguard: "routes.adguard",
  mosquitto: "routes.mosquitto",
  docker: "routes.docker",
};

/** 某类应用的设置落点；没有落点返回 undefined（调用方据此不出按钮，而非点了不动）。 */
export function appRouteOf(kind: string): string | undefined {
  return APP_ROUTE[kind];
}

/**
 * 侧栏结构按 `docs/design/proposals/ostium-ia.html` 的 NAV 逐组对齐：
 * 概览 / 分流与出口 / 网络 / 防火墙与 NAT / 解析 / 域名与证书 / 数据与平台。
 * 分组只负责层级，子项才带图标（16px 线性），行为和原型一致：
 * 点组头展开收起，点子项导航。
 *
 * 与原型的两处差异都是「本仓库没有对应页面」，不编假入口：
 * - 原型「分流与出口」下的应用接线 / 切换记录没有独立页，按占位入口列在组里
 *   （灰色不可点击），页面做出来再把 disabled 摘掉；
 * - 原型「网络」下的 IP 分配情况用局域网设备承接（同一份 LAN 设备数据）。
 * 系统设置、关于是原型没列的工具页，保留在组之后，避免无处可达。
 */
export const navigation: NavigationItem[] = [
  {
    name: "routes.group_overview",
    iconRole: "dashboard",
    children: [
      { name: "routes.dashboard", iconRole: "dashboard" },
      { name: "routes.alerts", iconRole: "warning" },
      // 连接指标承接连接与流量明细；DNS 指标同属指标域，挂在同一组里才可达
      { name: "routes.connect-live", iconRole: "metrics" },
      { name: "routes.dns-metric", iconRole: "dns" },
    ],
  },
  {
    name: "routes.group_exit",
    iconRole: "exit",
    children: [
      { name: "routes.flow", iconRole: "split" },
      { name: "routes.rule-chain", iconRole: "flow" },
      { name: "routes.egress-scopes", iconRole: "exit" },
      // 与原型 NAV 对齐的占位入口全部落地，灰色禁用态清零
      { name: "routes.wiring", iconRole: "plug" },
      { name: "routes.failover-events", iconRole: "clock" },
    ],
  },
  {
    name: "routes.group_network",
    iconRole: "network",
    children: [
      { name: "routes.net-settings", iconRole: "plug" },
      { name: "routes.links", iconRole: "network" },
      { name: "routes.topology", iconRole: "network" },
      { name: "routes.mac-binding", iconRole: "devices" },
      { name: "routes.lan-devices", iconRole: "ip" },
      { name: "routes.guest-networks", iconRole: "devices" },
      { name: "routes.wifi-guest-ap", iconRole: "network" },
      { name: "routes.wan-quality", iconRole: "metrics" },
      { name: "routes.wan-failover", iconRole: "flow" },
      { name: "routes.wol", iconRole: "monitor" },
      { name: "routes.speedtest", iconRole: "metrics" },
      { name: "routes.wireguard", iconRole: "network" },
      { name: "routes.frp", iconRole: "exit" },
      { name: "routes.capture", iconRole: "monitor" },
      { name: "routes.routes", iconRole: "flow" },
      { name: "routes.ipv6-pd", iconRole: "prefix" },
    ],
  },
  {
    name: "routes.group_firewall",
    iconRole: "firewall",
    children: [
      { name: "routes.firewall", iconRole: "firewall" },
      // NAT 的 IPv4 / IPv6 是同一页的两个视图，侧栏只留一个「NAT 与映射」，
      // 页内用 PageSubnav 切 IPv4 / IPv6；v6 路由 meta.activeMenu 指回这里。
      { name: "routes.nat-v4", iconRole: "nat" },
      // UPnP / NAT-PMP 与一键 DMZ：入向转发走的是同一张静态 NAT4 表，
      // 但「谁在自动开口」「整机是否全端口开放」是安全口径，单独成页。
      { name: "routes.upnp", iconRole: "plug" },
    ],
  },
  {
    name: "routes.group_resolve",
    iconRole: "dns",
    children: [
      // 上游与拦截同理：侧栏一个「DNS 与拦截」，页内切上游 / 重定向。
      { name: "routes.dns-upstream", iconRole: "dns" },
      { name: "routes.adguard", iconRole: "firewall" },
    ],
  },
  {
    name: "routes.group_domains",
    iconRole: "domains",
    children: [
      { name: "routes.dns-provider-profiles", iconRole: "server" },
      { name: "routes.ddns", iconRole: "refresh" },
      { name: "routes.cert-accounts", iconRole: "acme" },
      { name: "routes.certs", iconRole: "domains" },
    ],
  },
  {
    // 应用从「数据与平台」拆成独立组：已启用的应用直接挂在组里做快捷入口，
    // 不再需要先进应用管理再点卡片，详情路径从三级降到两级。
    name: "routes.group_apps",
    iconRole: "apps",
    children: [
      { name: "routes.apps-manage", iconRole: "apps" },
      { name: "routes.portal", iconRole: "apps" },
      { name: "routes.mosquitto", iconRole: "server" },
      { name: "routes.guard", iconRole: "firewall" },
    ],
  },
  {
    name: "routes.group_platform",
    iconRole: "layers",
    children: [
      { name: "routes.docker", iconRole: "docker" },
      { name: "routes.gateway", iconRole: "gateway" },
      { name: "routes.geo-ip", iconRole: "layers" },
      { name: "routes.power-health", iconRole: "monitor" },
    ],
  },
  {
    name: "routes.config",
    iconRole: "settings",
  },
  {
    name: "routes.about",
    iconRole: "about",
  },
];

/** 递归找某个路由所属的顶层分组，标题栏的「父级 › 页面」靠它。 */
export function groupOf(name: string): NavigationItem | undefined {
  const hit = (item: NavigationItem): boolean =>
    item.name === name || !!item.children?.some(hit);
  return navigation.find((group) => group.children?.some(hit));
}

/** 某个路由在侧栏里的直接父项（子项自身没有 children 时就是路由名）。 */
export function parentOf(name: string): NavigationItem | undefined {
  for (const group of navigation) {
    const child = group.children?.find((c) => c.name === name);
    if (child) return group;
  }
  return undefined;
}
