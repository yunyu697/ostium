/** 应用卡上的资源读数。只做展示缩写，不改变后端给的原值。 */

export function formatBytes(n?: number | null): string {
  if (n == null || !Number.isFinite(n) || n < 0) return "—";
  if (n < 1024) return `${n} B`;
  const units = ["KiB", "MiB", "GiB", "TiB"];
  let value = n / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}

export function formatCpu(nsec?: number | null): string {
  if (nsec == null || !Number.isFinite(nsec) || nsec < 0) return "—";
  const secs = nsec / 1_000_000_000;
  if (secs < 10) return `${secs.toFixed(1)} s`;
  if (secs < 3600) return `${Math.round(secs)} s`;
  return `${(secs / 3600).toFixed(1)} h`;
}

export function formatUptime(secs?: number | null): string {
  if (secs == null || !Number.isFinite(secs) || secs < 0) return "—";
  const s = Math.floor(secs);
  if (s < 60) return `${s} 秒`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} 分钟`;
  const h = Math.floor(m / 60);
  if (h < 24) return m % 60 ? `${h} 小时 ${m % 60} 分` : `${h} 小时`;
  const d = Math.floor(h / 24);
  return h % 24 ? `${d} 天 ${h % 24} 小时` : `${d} 天`;
}

/** 一条真实监听。`scope` 决定它算「仅本机」还是「对全网」。 */
export interface EntryBind {
  port: number;
  proto: string;
  addr: string;
  scope: "loopback" | "all" | "ip";
}

/**
 * 入口侧结论：只按后端给的监听事实判定，不按配置里的「应该有」补。
 *
 * `unknown` 专指 `ss` 读不到——这时说「没监听」就是假话，界面必须写「读不到」。
 */
export type EntryState =
  "listening" | "exposed" | "silent" | "unknown" | "idle";

export function entryState(
  items: EntryBind[] | null | undefined,
  probe: string | null | undefined,
  running: boolean,
): EntryState {
  if (probe !== "ss") return "unknown";
  if (items && items.length > 0) {
    return items.some((i) => i.scope === "all") ? "exposed" : "listening";
  }
  // 没在跑就没监听是正常的，不报异常。
  return running ? "silent" : "idle";
}

/** 入口摘要：`127.0.0.1:9090/tcp`、`*:7890/tcp`，按「地址/协议」去重保序。 */
export function entryItems(items: EntryBind[] | null | undefined): EntryBind[] {
  if (!items?.length) return [];
  const seen = new Set<string>();
  const out: EntryBind[] = [];
  for (const i of items) {
    const key = `${i.addr}/${i.proto}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(i);
  }
  return out;
}

export interface EntryPort {
  port: number;
  protos: string[];
}

/**
 * 按端口归并入口绑定：同一端口的 tcp/udp 是多协议而非重复行，
 * 多个网卡地址也只是同一个监听口的多面绑定，界面上合成一条。
 */
export function entryPorts(
  items: EntryBind[] | null | undefined,
  limit = 3,
): { ports: EntryPort[]; hidden: number } {
  const byPort = new Map<number, Set<string>>();
  for (const i of items ?? []) {
    const set = byPort.get(i.port) ?? new Set<string>();
    set.add(i.proto);
    byPort.set(i.port, set);
  }
  const all = [...byPort.entries()]
    .map(([port, protos]) => ({ port, protos: [...protos].sort() }))
    .sort((a, b) => a.port - b.port);
  return {
    ports: all.slice(0, Math.max(1, limit)),
    hidden: Math.max(0, all.length - limit),
  };
}

/** 出口侧结论：接线行在不在、网卡在不在、载波通不通。 */
export type EgressState =
  | "none"
  | "unknown"
  | "ok"
  | "missing"
  | "down"
  | "detached"
  | "degraded"
  | "disabled";

export function egressState(
  e:
    | {
        supported?: boolean;
        error?: string | null;
        state?: string | null;
        iface_present?: boolean | null;
        carrier?: boolean | null;
        tun_enabled?: boolean | null;
      }
    | null
    | undefined,
): EgressState {
  if (!e || e.supported !== true) {
    return e?.error ? "unknown" : "none";
  }
  // 应用自己关着 TUN，网卡本来就不该存在：不报「网卡不在」。
  if (e.tun_enabled === false) return "disabled";
  if (e.iface_present === false) return "missing";
  if (e.carrier === false) return "down";
  if (e.state && e.state !== "active") {
    return e.state === "degraded" ? "degraded" : "detached";
  }
  return "ok";
}

/** 只有真正的接线缺陷才标黄：网卡不在、载波断、对外暴露。 */
export function wiringWarns(entry: EntryState, egress: EgressState): boolean {
  return (
    entry === "exposed" ||
    egress === "missing" ||
    egress === "down" ||
    egress === "degraded"
  );
}
