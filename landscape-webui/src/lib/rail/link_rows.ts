/**
 * 链路组（帧 L16–19）四行的行名与读数口径。
 *
 * 帧里这一组是四个**链路对象**，不是四个网口：
 *   WAN1 电信 1000M   / 862↓      ← WAN 链路
 *   WAN2 联通 300M    / 待机       ← 备用 WAN 链路
 *   LAN 192.168.10.1 / 34 台      ← 局域网（地址即网关地址）
 *   br-lan 桥接       / 4 口       ← 桥接（口数 = 挂在它下面的接口数）
 *
 * 每个值都有唯一来源，前端不再另造判据：
 *   - WAN 行名：`WAN{link_chain_id}`（后端分配的不可变槽号）+ 运营商 + 额定带宽；
 *   - WAN 读数：链路在跑 → 吞吐（`link-diagnostics` 的 sysfs 差分）；不在跑 → `待机`；
 *   - LAN 地址：`/services/ip/runtime-addresses/{iface}` 的运行时 IPv4；
 *   - LAN 读数：设备目录条数（与设备页同一个 store）；
 *   - 桥接口数：`controller_id === 桥 index` 的接口数（与接口页同一个来源）。
 */

/** 链路行需要的 WanLink 字段（`GET /services/wan-links` 的子集）。 */
export interface RailLinkFacts {
  id: string;
  name: string;
  isp?: string;
  rated_mbps?: number;
  link_chain_id?: number;
  attach_iface_name: string;
  /** 链路是否启用（见 `wan_link_active`）；缺省按启用看待。 */
  active?: boolean;
}

/**
 * 后端 `WanLinkConfig::active()` 的前端镜像：PPPoE 只认 v4 开关，
 * 以太网口 v4 或 PD 任一启用即算启用。这里不另加第三套判据。
 */
export function wan_link_active(link: {
  kind?: { t?: string } | null;
  v4?: { enable?: boolean } | null;
  pd?: { enable?: boolean } | null;
}): boolean {
  const kind = link.kind?.t ?? "ethernet";
  if (kind === "pppd" || kind === "pppoe_native") return !!link.v4?.enable;
  return !!link.v4?.enable || !!link.pd?.enable;
}

/** 额定带宽的写法：帧里是 `1000M` / `300M`，不与端口行的 `1G` 混用。 */
export function format_rated(mbps: number | null | undefined): string | null {
  if (mbps === null || mbps === undefined) return null;
  if (!Number.isFinite(mbps) || mbps <= 0) return null;
  return `${Math.round(mbps)}M`;
}

/**
 * WAN 链路行名：`WAN1 电信 1000M`。
 *
 * 优先级：用户显式命名的备注名 → 「WAN{槽号} + 运营商 + 额定带宽」三段组合
 * （缺哪段不出哪段）→ 端口名兜底。槽号是后端分配的不可变 `link_chain_id`，
 * 买来的套餐信息（运营商 / 额定带宽）只组装在没起名字的链路上。
 */
export function wan_link_label(link: RailLinkFacts): string {
  const named = (link.name ?? "").trim();
  if (named) return named;

  const parts: string[] = [];
  const chain = link.link_chain_id ?? 0;
  if (chain > 0) parts.push(`WAN${chain}`);
  const isp = (link.isp ?? "").trim();
  if (isp) parts.push(isp);
  const rated = format_rated(link.rated_mbps);
  if (rated) parts.push(rated);
  if (parts.length === 0) {
    // 槽号都还没分配（新建但未落库）：退回端口名，绝不空行。
    return link.attach_iface_name.toUpperCase() || "WAN";
  }
  return parts.join(" ");
}

/** WAN 链路行读数：在跑给吞吐，没在跑给「待机」，读不到吞吐时不出数。 */
export type WanReading =
  { kind: "rate"; bps: number } | { kind: "standby" } | { kind: "none" };

export function wan_reading(active: boolean, bps: number | null): WanReading {
  if (!active) return { kind: "standby" };
  if (bps === null || !Number.isFinite(bps)) return { kind: "none" };
  return { kind: "rate", bps };
}

/** 局域网行名：`LAN 192.168.5.1`；地址还没读到（或该接口没有 IPv4）就是 `LAN`。 */
export function lan_label(ipv4: string | null | undefined): string {
  const ip = (ipv4 ?? "").trim();
  return ip ? `LAN ${ip}` : "LAN";
}

/** 桥接行名：`br-lan 桥接`。 */
export function bridge_label(name: string): string {
  return `${name} 桥接`;
}

/**
 * 桥接口数：挂在 `bridge.index` 下面的接口个数。
 * 与接口页同一个字段（`controller_id`），不读 `/sys/class/net/<br>/brif` 另算一份。
 */
export function bridge_port_count(
  bridgeIndex: number,
  ifaces: { index: number; controller_id?: number | null }[],
): number {
  return ifaces.filter((i) => i.controller_id === bridgeIndex).length;
}

/**
 * 链路组的行徽标，帧 L16–19 逐行原文是 `W1` / `W2` / `LA` / `BR`。
 *
 * WAN 行是链路对象，徽标取后端分配的槽号（`W{link_chain_id}`），
 * 不取承载它的端口名——`ens18` 截成 `en` 是接口行的写法，不是链路行的。
 */
export const LAN_BADGE = "LA";
export const BRIDGE_BADGE = "BR";

export function wan_badge(
  link_chain_id: number | null | undefined,
  fallback: number,
): string {
  const chain = link_chain_id ?? 0;
  return "W" + (chain > 0 ? chain : fallback);
}

/** 运行时地址里挑一个 IPv4：只认 IPv4（帧里的 LAN 行是 v4 地址）。 */
export function pick_ipv4(
  addresses: { address: string; prefix_length?: number }[] | null | undefined,
): string | null {
  for (const item of addresses ?? []) {
    const addr = String(item.address ?? "").trim();
    // 只要点分四段的 IPv4；IPv6（含链路本地）在这里不是 LAN 行要的地址。
    if (addr.split(".").length === 4 && /^[0-9.]+$/.test(addr)) return addr;
  }
  return null;
}
