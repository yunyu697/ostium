/**
 * 左栏对象树（N2）：结构照唯一视觉基线 `docs/design/v0/screens.html` 的 `.tree` 段。
 *
 * 帧口径（screens.html L12–43；样式 v0.css L14–26）：
 *   brand → 4 枚筛选 chip（全部 / 链路 / 设备 / 应用）→ 6 组
 *   （链路·WAN / LAN、接口·物理、应用·运行、规则、系统、快捷）→ 对象行（IC 徽标 + 名称 + 右缘读数）
 *   → 底注「对象就是目录：点谁，进谁的家页。」（L42）
 *
 * 这里只放「结构」与「归属」，不放数据：行里的对象实例（哪个 WAN、哪张网卡、哪个应用）
 * 由 OstiumSiderBar 从后端读出来再套结构。每一行带 `frame`：指回帧行号，
 * 便于逐件核对（LANDING §6.33「帧里没有的元素一律标为新增并论证」）。
 *
 * 与帧不同的两处，都写在下面并附理由：
 *   1) chip 的计数取「该类行数」，不取帧里的对象总数（帧的「设备 34」含终端设备，
 *      而树里只列接口级对象——计数与行数不一致会让筛选看起来失灵）。
 *   2) 规则组三行（L31–33）不出读数：帧给的是规则条数，要出这个数必须新增后端只读
 *      接口去读内核控制器的 `/rules`（前端不能直连控制器），而本机唯一能编译后端的
 *      副本落后三十多批，全量重同步 + 编译的代价远超三行导航装饰；帧里也没有「未知」
 *      两个字，所以不写占位，直接不出读数（LANDING §6.41）。
 */
import type { AppKind } from "@/api/apps";

export type RailFilter = "link" | "device" | "app";

export type RailReading =
  | "iface-rate" // 该接口当前上下行速率（iface_stats）
  | "iface-port" // 硬件口读数：协商速率+双工（帧 L21）→ sysfs 差分吞吐（帧 L22）
  | "wan-link" // WAN 链路行读数：吞吐（帧 L16）→ 待机（帧 L17）
  | "lan-hosts" // LAN 在网设备数
  | "bridge-ports" // 桥接口数（帧 L19）
  | "app-run" // 应用是否在跑
  | "rules" // 规则条数（判死、不出读数：要新增后端接口读内核 /rules，见 LANDING §6.41）
  | "alerts" // 未处理告警数
  | "backups" // 配置备份份数
  | "update" // 可升级版本数
  | "uptime" // 已运行天数
  | "nodes"; // 拓扑节点数

export interface RailRow {
  key: string;
  /** i18n 键（静态行） */
  labelKey?: string;
  /** 动态行名字（对象实例） */
  label?: string;
  /** 行内 IC 徽标（帧 .obj .ic：28×22、10 号、600） */
  badge: string;
  /** 点击去哪；`action` 是动作行（帧「导出配置」不是页面） */
  name?: string;
  action?: "export-config";
  reading?: RailReading;
  /** 该行归属哪枚 chip；没有 filter 的行只在「全部」下出现（规则 / 系统 / 快捷） */
  filter?: RailFilter;
  /** 帧出处（screens.html 行号） */
  frame: string;
  /** 应用标记：有值就走 AppMark，与帧的 IC 徽标同尺寸 */
  appKind?: AppKind;
  /** 只在应用启用时出现 */
  needsData?: boolean;
  /** 这一行背后是哪个网口。同一 ifindex 在左栏只许出现一次（lib/rail/iface_rows 的闸）。 */
  ifindex?: number | null;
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

/** 6 组与顺序（帧 L15 / L20 / L24 / L30 / L34 / L39） */
export const RAIL_GROUPS: RailGroup[] = [
  {
    key: "link",
    labelKey: "routes.group_link",
    frame: "L15–19 链路 · WAN / LAN（WAN 行 + LAN 桥接行同组）",
    dynamic: "link",
  },
  {
    key: "iface",
    labelKey: "routes.group_iface",
    frame: "L20–23 接口 · 物理",
    dynamic: "iface",
  },
  {
    key: "apps",
    labelKey: "routes.group_apps_run",
    frame: "L24–29 应用 · 运行",
    dynamic: "app",
  },
  {
    key: "rules",
    labelKey: "routes.group_rules",
    frame: "L30–33 规则 · 3 组",
    rows: [
      {
        key: "rule-direct",
        labelKey: "routes.rail_rule_direct",
        badge: "DR",
        name: "routes.flow",
        reading: "rules",
        frame: "L31 直连规则",
      },
      {
        key: "rule-proxy",
        labelKey: "routes.rail_rule_proxy",
        badge: "PX",
        name: "routes.flow",
        reading: "rules",
        frame: "L32 代理规则",
      },
      {
        key: "rule-block",
        labelKey: "routes.rail_rule_block",
        badge: "BL",
        name: "routes.flow",
        reading: "rules",
        frame: "L33 阻断规则",
      },
    ],
  },
  {
    key: "system",
    labelKey: "routes.group_system",
    frame: "L34–38 系统",
    rows: [
      {
        key: "sys-log",
        labelKey: "routes.rail_sys_log",
        badge: "LG",
        name: "routes.alerts",
        reading: "alerts",
        frame: "L35 事件日志",
      },
      {
        key: "sys-backup",
        labelKey: "routes.rail_sys_backup",
        badge: "BK",
        name: "routes.config",
        reading: "backups",
        frame: "L36 配置备份",
      },
      {
        key: "sys-update",
        labelKey: "routes.rail_sys_update",
        badge: "UP",
        name: "routes.about",
        reading: "update",
        frame: "L37 固件更新",
      },
      {
        key: "sys-about",
        labelKey: "routes.rail_sys_about",
        badge: "AB",
        name: "routes.about",
        reading: "uptime",
        frame: "L38 关于 / 诊断",
      },
    ],
  },
  {
    key: "quick",
    labelKey: "routes.group_quick",
    frame: "L39–41 快捷",
    rows: [
      {
        key: "q-topology",
        labelKey: "routes.rail_q_topology",
        badge: "TR",
        name: "routes.topology",
        reading: "nodes",
        frame: "L40 拓扑全图",
      },
      {
        key: "q-export",
        labelKey: "routes.rail_q_export",
        badge: "EX",
        action: "export-config",
        frame: "L41 导出配置",
      },
    ],
  },
];

/** 应用实例 → 路由名。mihomo / sing-box / tailscale / zerotier 走 APP_ROUTE（详情页）；
 *  AdGuard / Mosquitto / Docker 各自有独立页。没有落点的应用不列，不编假入口。 */
export const APP_ROUTE_ALL: Record<string, string> = {
  mihomo: "routes.app-mihomo",
  "sing-box": "routes.app-singbox",
  tailscale: "routes.app-tailscale",
  zerotier: "routes.app-zerotier",
  adguard: "routes.adguard",
  mosquitto: "routes.mosquitto",
  docker: "routes.docker",
};

/** 应用 IC 徽标（帧 L25–29 的两字样式） */
export const APP_BADGE: Record<string, string> = {
  mihomo: "mi",
  "sing-box": "sb",
  adguard: "ag",
  mosquitto: "mo",
  docker: "do",
  tailscale: "ts",
  zerotier: "zt",
};

/** 接口 → IC 徽标：帧里 WAN 用 W1/W2、网卡用 et/wf、桥用 BR（L16–23） */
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

/** 帧 L42 的底注，一字不改 */
export const RAIL_NOTE_KEY = "routes.rail_note";
