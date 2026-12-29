import type { LinkInterface } from "@/api/systemLinkDiagnostics";

import { wan_link_label } from "./link_rows";

/** 只取侧栏真正会用到的网口字段，好让成员/读数判据能在单测里直接构造。 */
export interface IfaceLike {
  name: string;
  index: number;
  is_wireless?: boolean;
  wifi_info?: { name?: string | null } | undefined;
}

/** 一个网口在侧栏里的既有事实（成员判据 + 读数原料）。 */
export interface IfaceFacts {
  name: string;
  index: number;
  label: string;
  /** 是否硬件口。来源只有一个：`link-diagnostics` 的 `physical`。 */
  physical: boolean;
  speed_mbps: number | null;
  duplex: "full" | "half" | null;
  rx_bps: number | null;
  tx_bps: number | null;
}

/** 读数三档：协商速率+双工（帧 L21 的形态）→ 差吞吐（帧 L22 的形态）→ 不出数。 */
export type PortReading =
  | { kind: "link"; speed: string; duplex: "full" | "half" | null }
  | { kind: "rate"; bps: number }
  | { kind: "none" };

/**
 * 帧 L21–23 的「接口 · 物理」只列硬件网口。
 *
 * 成员判据不许在这里另造一套：后端 `link-diagnostics` 的 `physical`
 * （`/sys/class/net/<n>/device` 是否存在）就是唯一来源。早先那套
 * 「dev_kind 不是 bridge/vlan、名字不是 ppp」的猜法，会把 mihomo-tun、
 * tailscale0、ztad7qb777、veth1544457 四个虚拟口当成物理口列进这一组，
 * 它们当然也没有速率读数，于是整组四行都写「未知」。
 *
 * 诊断接口没拿到（`diag` 为空）时这一组就是空的：宁可不显示，也不退回猜法。
 */
export function iface_facts(
  ifaces: IfaceLike[],
  diag: LinkInterface[],
): IfaceFacts[] {
  const by_name = new Map<string, LinkInterface>();
  for (const link of diag) by_name.set(link.name, link);

  return ifaces.map((iface) => {
    const link = by_name.get(iface.name);
    const duplex =
      link?.duplex === "full" || link?.duplex === "half" ? link.duplex : null;
    return {
      name: iface.name,
      index: iface.index,
      label: iface.wifi_info?.name || iface.name,
      physical: link?.physical === true,
      speed_mbps: link?.speed_mbps ?? null,
      duplex,
      rx_bps: link?.rx_bps ?? null,
      tx_bps: link?.tx_bps ?? null,
    };
  });
}

/**
 * 「接口 · 物理」的成员 = 硬件口 − 已被链路行占用的口。
 *
 * 帧里链路行是链路对象（WAN1 电信 1000M），端口行是 eth0/eth1，两者可以
 * 同时出现；本项目的链路行在 WanLink 没有名字时退回端口名，这时再把同一个
 * 端口列进物理组就是同一对象两行（N63 在概览应用砖上踩过的缺陷类型）。
 * 所以定死一条：**一个 ifindex 在左栏只出现一次，链路行优先。**
 */
export function select_port_facts(
  facts: IfaceFacts[],
  occupied_ifindex: number[],
): IfaceFacts[] {
  const occupied = new Set(occupied_ifindex);
  return facts.filter((f) => f.physical && !occupied.has(f.index));
}

/** 「1G」「2.5G」「100M」：帧 L21 的读数前缀，与 L20 行名里的 `· 2.5G` 同一套写法。 */
export function format_link_speed(mbps: number | null): string | null {
  if (mbps === null || !Number.isFinite(mbps) || mbps <= 0) return null;
  if (mbps >= 1000) {
    const g = mbps / 1000;
    return `${Number.isInteger(g) ? g : g.toFixed(1)}G`;
  }
  return `${mbps}M`;
}

/** 帧 L22 的端口吞吐写法：不带箭头（箭头是 WAN 链路行 `862↓` 的写法）。 */
export function format_port_rate(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "0";
  if (bps >= 1e9) {
    const g = bps / 1e9;
    return `${g >= 10 ? Math.round(g) : g.toFixed(1)}G`;
  }
  if (bps >= 1e6) {
    const m = bps / 1e6;
    return `${m >= 100 ? Math.round(m) : m.toFixed(1)}M`;
  }
  if (bps >= 1e3) return `${Math.round(bps / 1e3)}K`;
  return String(Math.round(bps));
}

/**
 * 端口读数，按帧里出现过的两种形态依次取：
 * 1. 协商速率（+双工）——`1G 全双工`；
 * 2. sysfs 差分吞吐——`807M`；
 * 3. 都没有就不写读数，不写「未知」：帧里没有这个值形态，写上去只是占位。
 *
 * 双工只在速率也在的时候出：单独一个「全双工」不是帧里的读数。
 */
export function port_reading(facts: IfaceFacts): PortReading {
  const speed = format_link_speed(facts.speed_mbps);
  if (speed !== null) return { kind: "link", speed, duplex: facts.duplex };

  const rx = facts.rx_bps;
  const tx = facts.tx_bps;
  if (rx !== null && tx !== null) return { kind: "rate", bps: rx + tx };
  if (rx !== null) return { kind: "rate", bps: rx };
  if (tx !== null) return { kind: "rate", bps: tx };
  return { kind: "none" };
}

/** WAN 链路行要的字段（`GET /services/wan-links` 的子集）。 */
export interface RailWanLink {
  id: string;
  name: string;
  /** 运营商（电信 / 联通 …）；空串 = 未填。 */
  isp?: string;
  /** 额定带宽（Mbps）；`0` = 未填。 */
  rated_mbps?: number;
  /** 后端分配的链路槽号（帧行名里的 `WAN{1}`）。 */
  link_chain_id?: number;
  attach_iface_name: string;
  /** 链路是否启用；缺省按启用看待。 */
  active?: boolean;
}

export interface IfaceSlot {
  key: string;
  /** 这一行背后是哪个网口；没有对应网口（比如 ppp 会话）时为 null。 */
  ifindex: number | null;
  label: string;
  facts: IfaceFacts | null;
  /** 只有 WAN 行带：这一行对应的链路对象（读数要判「在跑 / 待机」）。 */
  link?: RailWanLink;
}

/**
 * 左栏两组的切分：链路行来自链路对象（WanLink），物理口行来自硬件口。
 *
 * 帧里链路行写的是链路名（`WAN1 电信 1000M`），不是端口名；本项目的 WanLink
 * 常常没有名字，这一行就退回端口名——所以物理口必须让开已被链路行占用的
 * ifindex，否则同一个端口会在两组各出一行。
 */
export function split_iface_rows(
  wanLinks: RailWanLink[],
  facts: IfaceFacts[],
): { wan: IfaceSlot[]; port: IfaceSlot[] } {
  const by_name = new Map<string, IfaceFacts>();
  for (const f of facts) by_name.set(f.name, f);

  const wan = wanLinks.map((link) => {
    const f = by_name.get(link.attach_iface_name) ?? null;
    return {
      key: f ? `wan${f.index}` : `wan-${link.id}`,
      ifindex: f?.index ?? null,
      // 行名只在这里算一次（`wan_link_label`），别处不许再拼一套。
      label: wan_link_label(link),
      facts: f,
      link,
    };
  });

  const occupied = wan
    .map((w) => w.ifindex)
    .filter((v): v is number => typeof v === "number");

  const port = select_port_facts(facts, occupied).map((f) => ({
    key: `ifc${f.index}`,
    ifindex: f.index,
    label: f.label,
    facts: f,
  }));

  return { wan, port };
}

/**
 * 闸：左栏任意两行的 `ifindex` 不许相同。返回重复的 ifindex 列表，空数组即通过。
 * 这条闸管的是「同一对象被两处各补一行」——值闸和类型闸都看不见它。
 */
export function duplicate_ifindex(
  rows: { ifindex?: number | null }[],
): number[] {
  const seen = new Set<number>();
  const dup: number[] = [];
  for (const row of rows) {
    if (row.ifindex === null || row.ifindex === undefined) continue;
    if (seen.has(row.ifindex) && !dup.includes(row.ifindex))
      dup.push(row.ifindex);
    seen.add(row.ifindex);
  }
  return dup;
}
