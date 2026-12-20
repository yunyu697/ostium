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
