import type { IconRole } from "@/icons/lucide.gen";

export interface NavigationItem {
  name: string;
  /** 图标角色，取值见 design/icons/ICON-SPEC.md；渲染由 AppIcon 负责 */
  iconRole?: IconRole;
  children?: NavigationItem[];
  hideWhenUnavailable?: boolean;
  /** 占位入口：页面还没做，只列在侧栏里，灰色不可点击（不绑路由） */
  disabled?: boolean;
}

/** kind → 该应用自己的路由名。应用管理页的卡片靠这个跳详情。 */
export const APP_ROUTE: Record<string, string> = {
  mihomo: "routes.app-mihomo",
  "sing-box": "routes.app-singbox",
  tailscale: "routes.app-tailscale",
};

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
      { name: "routes.egress-scopes", iconRole: "exit" },
      // 与原型 NAV 对齐的占位入口：页面尚未实现，灰色不可点击，不绑路由
      { name: "routes.wiring", iconRole: "plug", disabled: true },
      { name: "routes.failover-events", iconRole: "clock", disabled: true },
    ],
  },
  {
    name: "routes.group_network",
    iconRole: "network",
    children: [
      { name: "routes.net-settings", iconRole: "plug" },
      { name: "routes.topology", iconRole: "network" },
      { name: "routes.mac-binding", iconRole: "devices" },
      { name: "routes.lan-devices", iconRole: "ip" },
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
    ],
  },
  {
    name: "routes.group_resolve",
    iconRole: "dns",
    children: [
      // 上游与拦截同理：侧栏一个「DNS 与拦截」，页内切上游 / 重定向。
      { name: "routes.dns-upstream", iconRole: "dns" },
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
    name: "routes.group_platform",
    iconRole: "apps",
    children: [
      { name: "routes.apps", iconRole: "apps" },
      { name: "routes.docker", iconRole: "docker" },
      { name: "routes.gateway", iconRole: "gateway" },
      { name: "routes.geo-ip", iconRole: "layers" },
      { name: "routes.geo-domain", iconRole: "dns" },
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
