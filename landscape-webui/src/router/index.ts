import { createRouter, createWebHistory, RouteRecordRaw } from "vue-router";

import { record_place } from "@/lib/recent_places";

import Overview from "@/views/Overview.vue";
import Topology from "@/views/Topology.vue";
import NetSettings from "@/views/NetSettings.vue";
import Links from "@/views/Links.vue";
import LinkDetail from "@/views/LinkDetail.vue";
import LinkSettings from "@/views/LinkSettings.vue";
import LinkQuality from "@/views/LinkQuality.vue";
import WakeOnLan from "@/views/WakeOnLan.vue";
import Speedtest from "@/views/Speedtest.vue";
import WireGuard from "@/views/WireGuard.vue";
import Frp from "@/views/Frp.vue";
import Adguard from "@/views/Adguard.vue";
import Mosquitto from "@/views/Mosquitto.vue";
import Guard from "@/views/Guard.vue";
import Capture from "@/views/Capture.vue";
import Alerts from "@/views/Alerts.vue";
import EventLog from "@/views/EventLog.vue";
import Portal from "@/views/Portal.vue";
import MainLayout from "@/layouts/MainLayout.vue";
import Flow from "@/views/Flow.vue";
import Rules from "@/views/Rules.vue";
import FlowDetail from "@/views/FlowDetail.vue";
import RuleChain from "@/views/RuleChain.vue";
import EgressScopes from "@/views/status/EgressScopes.vue";
import Wiring from "@/views/Wiring.vue";
import SwitchLog from "@/views/SwitchLog.vue";
import Docker from "@/views/Docker.vue";
import Apps from "@/views/Apps.vue";
import AppDetail from "@/views/apps/AppDetail.vue";
import Firewall from "@/views/firewall/Firewall.vue";
import GeoDatabase from "@/views/geo/GeoDatabase.vue";
import Config from "@/views/Config.vue";
import About from "@/views/About.vue";

import Login from "@/views/Login.vue";
import StaticNatMappingV4 from "@/views/firewall/StaticNatMappingV4.vue";
import UpnpDmz from "@/views/firewall/UpnpDmz.vue";
import StaticNatMappingV6 from "@/views/firewall/StaticNatMappingV6.vue";
import DeviceManagement from "@/views/DeviceManagement.vue";
import { LANDSCAPE_TOKEN_KEY } from "@/lib/common";

import DnsRedirect from "@/views/dns/DnsRedirect.vue";
import DnsUpstream from "@/views/dns/DnsUpstream.vue";
import CertAccounts from "@/views/cert/CertAccounts.vue";
import CertOrders from "@/views/cert/CertOrders.vue";
import DdnsJobs from "@/views/domain/DdnsJobs.vue";
import DnsProviderProfiles from "@/views/domain/DnsProviderProfiles.vue";
import Gateway from "@/views/Gateway.vue";
import NotFound from "@/views/error/NotFound.vue";
import Unavailable from "@/views/error/Unavailable.vue";
import { useCapabilityStore } from "@/stores/capability";

import PowerHealth from "@/views/PowerHealth.vue";
import Host from "@/views/Host.vue";
import Diagnostics from "@/views/Diagnostics.vue";
import service_status_route from "./service_status";
import metric_route from "./metric";
import self_monitor_route from "./self_monitor";

const inner_zone: Array<RouteRecordRaw> = [
  {
    path: "/system/power-health",
    name: "routes.power-health",
    component: PowerHealth,
  },
  {
    path: "/host",
    name: "routes.host",
    component: Host,
  },
  {
    path: "/system/diagnostics",
    name: "routes.diagnostics",
    component: Diagnostics,
  },
  {
    path: "/",
    name: "routes.dashboard",
    component: Overview,
  },
  {
    path: "/net-settings",
    name: "routes.net-settings",
    component: NetSettings,
  },
  {
    // T2 对象家页「链路 · 全部链路」（帧 f-t2）
    path: "/links",
    name: "routes.links",
    component: Links,
  },
  {
    // T3 对象家页「链路 · WAN1 电信 1000M」（帧 f-t3）：点清单行进来的单条链路家页
    path: "/links/:id",
    name: "routes.link",
    component: LinkDetail,
    meta: { activeMenu: "routes.links" },
  },
  {
    // T4 设置页「链路 · WAN1 设置」（帧 f-t4）：一个对象一页，字段全在同一屏
    path: "/links/:id/settings",
    name: "routes.link-settings",
    component: LinkSettings,
    meta: { activeMenu: "routes.links" },
  },
  {
    // T5 单功能页「链路 · WAN1 质量」（帧 f-t5）：一个指标一屏读完
    path: "/links/:id/quality",
    name: "routes.link-quality",
    component: LinkQuality,
    meta: { activeMenu: "routes.links" },
  },
  {
    path: "/topology",
    name: "routes.topology",
    component: Topology,
  },
  {
    path: "/wol",
    name: "routes.wol",
    component: WakeOnLan,
  },
  {
    path: "/speedtest",
    name: "routes.speedtest",
    component: Speedtest,
  },
  {
    path: "/wireguard",
    name: "routes.wireguard",
    component: WireGuard,
  },
  {
    path: "/frp",
    name: "routes.frp",
    component: Frp,
  },
  {
    path: "/adguard",
    name: "routes.adguard",
    component: Adguard,
  },
  {
    path: "/mosquitto",
    name: "routes.mosquitto",
    component: Mosquitto,
  },
  {
    path: "/guard",
    name: "routes.guard",
    component: Guard,
  },
  {
    path: "/capture",
    name: "routes.capture",
    component: Capture,
  },
  {
    path: "/dns/redirect",
    name: "routes.dns-redirect",
    component: DnsRedirect,
    meta: { activeMenu: "routes.dns-upstream" },
  },
  ...service_status_route,
  {
    path: "/dns/upstream",
    name: "routes.dns-upstream",
    component: DnsUpstream,
  },
  {
    path: "/firewall-nat/nat/v4",
    name: "routes.nat-v4",
    component: StaticNatMappingV4,
  },
  {
    path: "/firewall-nat/nat/v6",
    name: "routes.nat-v6",
    component: StaticNatMappingV6,
    meta: { activeMenu: "routes.nat-v4" },
  },
  {
    path: "/firewall-nat/upnp",
    name: "routes.upnp",
    component: UpnpDmz,
  },
  {
    path: "/flow",
    name: "routes.flow",
    component: Flow,
  },
  {
    path: "/rules/:scope",
    name: "routes.rules",
    component: Rules,
  },
  {
    path: "/flow/rule-chain",
    name: "routes.rule-chain",
    component: RuleChain,
  },
  {
    path: "/flow/:flow_id",
    name: "routes.flow-detail",
    component: FlowDetail,
    meta: { activeMenu: "routes.flow" },
  },
  {
    path: "/egress",
    alias: "/network/egress",
    name: "routes.egress-scopes",
    component: EgressScopes,
  },
  {
    path: "/wiring",
    name: "routes.wiring",
    component: Wiring,
  },
  {
    path: "/switch-log",
    name: "routes.failover-events",
    component: SwitchLog,
  },
  {
    path: "/docker",
    name: "routes.docker",
    component: Docker,
  },
  {
    path: "/apps",
    name: "routes.apps",
    redirect: "/apps/manage",
  },
  {
    path: "/apps/manage",
    name: "routes.apps-manage",
    component: Apps,
  },
  {
    path: "/portal",
    name: "routes.portal",
    component: Portal,
  },
  {
    path: "/apps/mihomo",
    name: "routes.app-mihomo",
    component: AppDetail,
    props: { kind: "mihomo" },
  },
  {
    path: "/apps/sing-box",
    name: "routes.app-singbox",
    component: AppDetail,
    props: { kind: "sing-box" },
  },
  {
    path: "/apps/tailscale",
    name: "routes.app-tailscale",
    component: AppDetail,
    props: { kind: "tailscale" },
  },
  {
    path: "/apps/zerotier",
    name: "routes.app-zerotier",
    component: AppDetail,
    props: { kind: "zerotier" },
  },
  {
    path: "/firewall-nat/firewall",
    name: "routes.firewall",
    component: Firewall,
  },
  ...metric_route,
  ...self_monitor_route,
  {
    path: "/geo/domain",
    name: "routes.geo-domain",
    component: GeoDatabase,
    props: { kind: "site" },
    // GeoIP / GeoSite 合并为一页「Geo 数据」，页内用 PageSubnav 切两库；
    // 旧路由保留以兼容既有链接，侧栏与面包屑统一归到 geo-ip 入口。
    meta: { activeMenu: "routes.geo-ip" },
  },
  {
    path: "/geo/ip",
    name: "routes.geo-ip",
    component: GeoDatabase,
    props: { kind: "ip" },
  },
  {
    path: "/alerts",
    name: "routes.alerts",
    component: EventLog,
  },
  {
    path: "/alerts/settings",
    name: "routes.alert-settings",
    component: Alerts,
  },
  {
    path: "/config",
    name: "routes.config",
    component: Config,
  },
  {
    path: "/mac-binding",
    name: "routes.mac-binding",
    component: DeviceManagement,
  },
  {
    path: "/domains/dns-providers",
    name: "routes.dns-provider-profiles",
    component: DnsProviderProfiles,
  },
  {
    path: "/domains/ddns",
    name: "routes.ddns",
    component: DdnsJobs,
  },
  {
    path: "/domains/cert-accounts",
    name: "routes.cert-accounts",
    component: CertAccounts,
  },
  {
    path: "/domains/certs",
    name: "routes.certs",
    component: CertOrders,
  },
  {
    path: "/gateway",
    name: "routes.gateway",
    component: Gateway,
    meta: { capability: "gateway" },
  },
  {
    path: "/about",
    name: "routes.about",
    component: About,
    // 新基线：/about 是系统设置「固件与关于」页签，挂左栏对象树与系统设置页签条。
  },
  // T8 系统页不带左侧对象树：这两页没有对象可导航，`meta.bare` 让布局层收起
  // 侧栏与页头，页面自己给出口（404 回总览 / 不可用重试或回总览）。
  {
    path: "/unavailable",
    name: "routes.unavailable",
    component: Unavailable,
    meta: { bare: true },
  },
  {
    path: "/:pathMatch(.*)*",
    name: "routes.not-found",
    component: NotFound,
    meta: { bare: true },
  },
];

const routes: Array<RouteRecordRaw> = [
  {
    path: "/",
    name: "MainLayout",
    component: MainLayout,
    children: [...inner_zone],
  },
  {
    path: "/login",
    name: "Login",
    component: Login,
  },
];

const router = createRouter({ history: createWebHistory(), routes });

/** 同一 token 只验一次；登录后换 token 会自然重新验。 */
let verifiedToken: string | null = null;

router.beforeEach(async (to, from) => {
  // 先验 token 再挂任何页面。以前没有这一步：首屏 `/` 会先把系统概览挂出来，
  // 概览的接口 401 后才被拦截器踢到登录页，肉眼就是「先闪一下概览」。
  if (to.path !== "/login") {
    const token = localStorage.getItem(LANDSCAPE_TOKEN_KEY);
    if (!token) {
      return { path: "/login", state: { redirect: to.fullPath } };
    }
    if (token !== verifiedToken) {
      try {
        const resp = await fetch("/api/auth/session", {
          headers: { Authorization: `Bearer ${token}` },
        });
        if (!resp.ok) throw new Error("session invalid");
        verifiedToken = token;
      } catch {
        localStorage.removeItem(LANDSCAPE_TOKEN_KEY);
        verifiedToken = null;
        return { path: "/login", state: { redirect: to.fullPath } };
      }
    }
  } else {
    const token = localStorage.getItem(LANDSCAPE_TOKEN_KEY);
    if (token && token === verifiedToken) {
      return { path: "/" };
    }
  }

  const capability = to.meta.capability as string | undefined;
  if (!capability) {
    return true;
  }

  const capabilityStore = useCapabilityStore();
  await capabilityStore.LOAD();

  if (capabilityStore.HAS(capability)) {
    return true;
  }

  // Remember where the user came from so the unavailable page can offer a
  // back action. Avoid bouncing back to another unavailable route.
  const fromCapability = from.meta.capability as string | undefined;
  const origin =
    from.path !== "/unavailable" &&
    !(fromCapability && !capabilityStore.HAS(fromCapability))
      ? from.fullPath
      : "/";

  return { path: "/unavailable", state: { redirect: origin } };
});

/**
 * f-t8 的 404 卡里有「你可能要找的是这些（按最近访问排）」四行。
 * 前端没有访问审计表也不需要一张：谁刚看过哪几页是浏览器自己的事实，
 * 进路由成功就记一条本地记录，`read_places()` 读回前 4 条即为那四行。
 * 只记 `routes.*`（对象页与系统页），登录页 / 不可用页 / 404 本身不进记录。
 */
router.afterEach((to) => {
  record_place(to.path, String(to.name ?? ""));
});

export default router;
