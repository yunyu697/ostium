/**
 * 左栏对象树（N74）：结构照唯一视觉基线 `docs/design/v0/screens.html` 的 `.tree` 段。
 *
 * 帧口径（screens.html L5171–5201；样式 v0.css L14–26）：
 *   brand → 内联筛选（类型下拉 + 实时搜索 + 计数 + 高级筛选）→ 5 组
 *   （链路 · WAN / LAN、设备 · 接口、策略、应用 · 已启用、服务）→ 对象行
 *   （IC 徽标 + 名称 + 右缘读数）→ 底注「对象就是目录：点谁，进谁的家页。」（L5201）
 *
 * 这里只放「结构」与「归属」，不放数据：行里的对象实例（哪个 WAN、哪张网卡、哪个应用）
 * 由 OstiumSiderBar 从后端读出来再套结构。每一行带 `frame`：指回帧行号，
 * 便于逐件核对（LANDING §6.33「帧里没有的元素一律标为新增并论证」）。
 *
 * 5 组 21 个对象是 220 上的样本实例数；动态组（链路 / 设备 / 应用）行数随真实数据变化，
 * 未启用的应用不入树。帧里没有「系统 / 快捷」组，也没有「全部页面」兜底：事件日志、
 * 系统设置归顶栏全局入口，其余旧入口归对象页内的动作与分区。
 *
 * 规则三行不共落一页：三行各落 `/rules/:scope`（direct / proxy / block），
 * 页上的清单与左栏的读数出自同一个接口（`GET /apps/rules` 与 `GET /apps/readouts`
 * 共用一份解析）。三行同落 `/flow` 时左栏只能点亮第一行，用户看不出在哪一组。
 */
import type { AppKind } from "@/api/apps";
import { appRouteOf } from "@/router/navigation";

export type RailFilter = "link" | "device" | "policy" | "app" | "service";

/** 动态对象行的归属角色：一个对象页可能要落到不是自己路由名的动态行（如 `/speedtest` → WAN 行）。 */
export type RailObjectRole = "wan" | "lan" | "bridge" | "wlan";

export type RailReading =
  | "iface-rate" // 该接口当前上下行速率（iface_stats）
  | "iface-port" // 硬件口读数：协商速率+双工（帧 L5180）→ sysfs 差分吞吐（帧 L5181）
  | "wan-link" // WAN 链路行读数：吞吐（帧 L5175）→ 待机（帧 L5176）
  | "lan-hosts" // LAN 在网设备数
  | "bridge-ports" // 桥接口数（帧 L5178）
  | "app-run" // 应用是否在跑
  | "rules" // 规则条数（`GET /apps/readouts`，与 `/rules` 页同一份解析）
  | "flow-rules" // 分流策略条数（与 `/flow` 页同一份 `getFlowRules`）
  | "egress-scopes" // 出口作用域条数（与 `/egress` 页同一份 `get_scope_snapshot`）
  | "dns-upstreams" // DNS 上游条数（与 `/dns/upstream` 页同一份 `get_dns_upstreams`）
  | "firewall-rules" // 防火墙黑名单条数（与 `/firewall` 页同一份 `get_firewall_blacklists`）
  | "nat-mappings" // 静态 NAT 映射条数（v4 + v6，与 NAT 页同一份接口）
  | "uptime"; // 已运行天数（主机行）

export interface RailRow {
  key: string;
  /** i18n 键（静态行） */
  labelKey?: string;
  /** 动态行名字（对象实例） */
  label?: string;
  /** 行内 IC 徽标（帧 .obj .ic：28×22、10 号、600） */
  badge: string;
  /** 点击去哪 */
  name?: string;
  /** 同一路由的不同对象：规则三行各落 `/rules/:scope` 一页，靠这里区分。 */
  params?: Record<string, string>;
  /** 落点页里的对象选择走查询串：桥行与接口行同落 `/net-settings`，
   *  `?iface=<name>` 才是「点谁看谁」（路由没有该段参数，放 params 会被路由丢掉）。 */
  query?: Record<string, string>;
  reading?: RailReading;
  /** 该行归属哪枚类型筛选项 */
  filter?: RailFilter;
  /** 帧出处（screens.html 行号） */
  frame: string;
  /** 应用标记：有值就走 AppMark，与帧的 IC 徽标同尺寸 */
  appKind?: AppKind;
  /** 只在应用启用时出现 */
  needsData?: boolean;
  /** 这一行背后是哪个网口。同一 ifindex 在左栏只许出现一次（lib/rail/iface_rows 的闸）。 */
  ifindex?: number | null;
  /** 动态行归属角色；对象页路由按 `RAIL_OBJECT_ROUTE_ROLE` 命中它。 */
  objectRole?: RailObjectRole;
  /** `wan-link` 读数：该链路本轮吞吐（bps）；`null` = 没采到，不出数。 */
  bps?: number | null;
  /** `wan-link` 读数：链路未启用（帧「待机」）。 */
  standby?: boolean;
  /** `bridge-ports` 读数：挂在桥下面的接口数。 */
  ports?: number;
}

export interface RailGroup {
  key: string;
  labelKey: string;
  frame: string;
  /** 动态组：行由后端数据生成；静态组：rows 直接用 */
  dynamic?: "link" | "iface" | "app";
  rows?: RailRow[];
}

/** 5 组与顺序（帧 L5174 / L5179 / L5183 / L5189 / L5195） */
export const RAIL_GROUPS: RailGroup[] = [
  {
    key: "link",
    labelKey: "routes.group_link",
    frame: "L5174–5178 链路 · WAN / LAN（WAN 行 + LAN 桥接行同组）",
    dynamic: "link",
  },
  {
    key: "iface",
    labelKey: "routes.group_iface",
    frame: "L5179–5182 设备 · 接口",
    dynamic: "iface",
  },
  {
    key: "policy",
    labelKey: "routes.group_policy",
    frame: "L5183–5188 策略",
    rows: [
      {
        key: "rule-direct",
        labelKey: "routes.rail_rule_direct",
        badge: "DR",
        name: "routes.rules",
        params: { scope: "direct" },
        reading: "rules",
        filter: "policy",
        frame: "L5184 直连规则",
      },
      {
        key: "rule-proxy",
        labelKey: "routes.rail_rule_proxy",
        badge: "PX",
        name: "routes.rules",
        params: { scope: "proxy" },
        reading: "rules",
        filter: "policy",
        frame: "L5185 代理规则",
      },
      {
        key: "rule-block",
        labelKey: "routes.rail_rule_block",
        badge: "BL",
        name: "routes.rules",
        params: { scope: "block" },
        reading: "rules",
        filter: "policy",
        frame: "L5186 阻断规则",
      },
      {
        key: "flow-policy",
        labelKey: "routes.rail_flow_policy",
        badge: "FL",
        name: "routes.flow",
        reading: "flow-rules",
        filter: "policy",
        frame: "L5187 分流策略",
      },
      {
        key: "egress-ha",
        labelKey: "routes.rail_egress_ha",
        badge: "EG",
        name: "routes.egress-scopes",
        reading: "egress-scopes",
        filter: "policy",
        frame: "L5188 出口与双活",
      },
    ],
  },
  {
    key: "apps",
    labelKey: "routes.group_apps_enabled",
    frame: "L5189–5194 应用 · 已启用（未启用不入树）",
    dynamic: "app",
  },
  {
    key: "service",
    labelKey: "routes.group_service",
    frame: "L5195–5199 服务",
    rows: [
      {
        key: "dns-upstream",
        labelKey: "routes.rail_dns_upstream",
        badge: "DN",
        name: "routes.dns-upstream",
        reading: "dns-upstreams",
        filter: "service",
        frame: "L5196 DNS 上游",
      },
      {
        key: "firewall",
        labelKey: "routes.rail_firewall",
        badge: "FW",
        name: "routes.firewall",
        reading: "firewall-rules",
        filter: "service",
        frame: "L5197 防火墙",
      },
      {
        key: "nat-map",
        labelKey: "routes.rail_nat_map",
        badge: "NA",
        name: "routes.nat-v4",
        reading: "nat-mappings",
        filter: "service",
        frame: "L5198 NAT 与映射",
      },
      {
        key: "host",
        labelKey: "routes.rail_host",
        badge: "HS",
        name: "routes.host",
        reading: "uptime",
        filter: "service",
        frame: "L5199 主机（N76 落 /host）",
      },
    ],
  },
];

/** 应用 IC 徽标（帧 L5190–5194 的两字样式） */
export const APP_BADGE: Record<string, string> = {
  mihomo: "mi",
  "sing-box": "sb",
  adguard: "ag",
  mosquitto: "mo",
  docker: "do",
  tailscale: "ts",
  zerotier: "zt",
};

/** 应用组入树判据：只收已启用且有落点的应用；未启用不进对象树（帧「应用 · 已启用」）。 */
export function railAppRows(
  apps: { kind: string; enabled: boolean }[],
): RailRow[] {
  return apps
    .filter((app) => app.enabled)
    .flatMap((app) => {
      const name = appRouteOf(app.kind);
      if (!name) return [];
      return [
        {
          key: "app-" + app.kind,
          label: app.kind,
          badge: APP_BADGE[app.kind] ?? app.kind.slice(0, 2),
          name,
          reading: "app-run" as const,
          appKind: app.kind as AppKind,
          filter: "app" as const,
          frame: "L5190–5194 应用行",
        },
      ];
    });
}

/** 接口 → IC 徽标：帧里 WAN 用 W1/W2、网卡用 et/wf、桥用 BR（L5175–5182） */
export function badgeOfIface(name: string, index: number): string {
  const n = name.toLowerCase();
  if (/^wan/.test(n))
    return "W" + (/^\d+/.exec(n.replace(/^wan/, ""))?.[0] ?? index);
  if (/^ppp/.test(n)) return "pp";
  if (/^br-|bridge/.test(n)) return "BR";
  if (/^eth/.test(n)) return "et";
  if (/^wlan|^wifi/.test(n)) return "wf";
  return name.slice(0, 2);
}

/** 帧 L5201 的底注，一字不改 */
export const RAIL_NOTE_KEY = "routes.rail_note";

/** 对象页路由 → 动态对象行角色（帧里这些页都选中链路 / LAN / 桥 / 无线对象行）。 */
export const RAIL_OBJECT_ROUTE_ROLE: Record<string, RailObjectRole> = {
  "routes.links": "wan",
  "routes.link": "wan",
  "routes.link-settings": "wan",
  "routes.link-quality": "wan",
  "routes.speedtest": "wan",
  "routes.capture": "wan",
  "routes.routes": "wan",
  "routes.ipv6-pd": "wan",
  "routes.wan-quality": "wan",
  "routes.wan-failover": "wan",
  "routes.lan-devices": "lan",
  "routes.wol": "lan",
  "routes.mac-binding": "lan",
  "routes.guest-networks": "bridge",
  "routes.wifi-guest-ap": "wlan",
};

/** 对象页路由 → 左栏静态对象行 key（页不是行落点本名，但按帧仍属于这个对象）。 */
export const RAIL_OBJECT_ROUTE_ROW: Record<string, string> = {
  "routes.rule-chain": "flow-policy",
  "routes.wiring": "flow-policy",
  "routes.geo-ip": "flow-policy",
  "routes.geo-domain": "flow-policy",
  "routes.failover-events": "egress-ha",
  "routes.dns-provider-profiles": "dns-upstream",
  "routes.ddns": "dns-upstream",
  "routes.cert-accounts": "dns-upstream",
  "routes.certs": "dns-upstream",
  "routes.upnp": "nat-map",
  "routes.gateway": "host",
  "routes.self-monitor-memory": "host",
  "routes.power-health": "host",
};

/**
 * 某一「当前路由」是否命中这一行——左栏唯一 on 态由它判，组件里不再写一份。
 *
 * 判据：
 *   1. 没有落点路由的行永不 on；
 *   2. 对象页先按 `RAIL_OBJECT_ROUTE_ROW` / `RAIL_OBJECT_ROUTE_ROLE` 找到它所属的对象行
 *      （`/speedtest`、`/wol`、`/gateway` 这类页不属于行本名，但帧里都选中各自对象）；
 *   3. 否则路由名对上（`meta.activeMenu` 让详情页也能点亮它的父页面）；
 *   4. 行上带 `params` 时必须逐个相等——规则三行同名不同 scope，不比参数会三行一起亮；
 *   5. 行上带 `query` 时也必须逐个相等——桥行与接口行同落 `/net-settings`，
 *      不比 `?iface=` 会把「点 eth0」点亮成「br-lan」；路由没带该查询串时这几行都不亮
 *      （那一页是清单，不是某个对象的家页）。
 */
export function railRowMatches(
  row: RailRow,
  routeName: string | null | undefined,
  routeParams: Record<string, unknown>,
  activeMenu?: string | null,
  routeQuery: Record<string, unknown> = {},
): boolean {
  if (!row.name) return false;
  if (routeName && RAIL_OBJECT_ROUTE_ROW[routeName]) {
    return row.key === RAIL_OBJECT_ROUTE_ROW[routeName];
  }
  if (routeName && RAIL_OBJECT_ROUTE_ROLE[routeName]) {
    return row.objectRole === RAIL_OBJECT_ROUTE_ROLE[routeName];
  }
  if (!(row.name === activeMenu || row.name === routeName)) return false;
  if (row.params) {
    const ok = Object.entries(row.params).every(
      ([key, value]) => String(routeParams[key] ?? "") === value,
    );
    if (!ok) return false;
  }
  if (row.query) {
    return Object.entries(row.query).every(
      ([key, value]) => String(routeQuery[key] ?? "") === value,
    );
  }
  return true;
}
