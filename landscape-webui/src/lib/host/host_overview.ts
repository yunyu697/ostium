/**
 * 主机对象页（`/host`）与系统诊断页（`/system/diagnostics`）的读数模型。
 *
 * 口径：接口没给或读不到一律留 `null`，由页面写「未接入 / 尚未采集」；
 * 绝不把缺失值补成 0（否则「0% / 0 天 / 0 条」会伪装成真实读数）。
 * 只做数据归一，不发请求、不做 i18n，页面与单测共用同一份判据。
 */

export const HOST_DASH = "—";

export interface HostOverviewInput {
  sysinfo?: {
    host_name?: string | null;
    system_name?: string | null;
    os_version?: string | null;
    kernel_version?: string | null;
    landscape_version?: string | null;
    start_at?: number | null;
  } | null;
  status?: {
    global_cpu_info?: number | null;
    global_cpu_temp?: number | null;
    mem?: {
      total_mem?: number | null;
      used_mem?: number | null;
    } | null;
    uptime?: number | null;
    load_avg?: { one?: number | null } | null;
  } | null;
  power?: {
    disk?: {
      state?: string | null;
      temperature_c?: number | null;
    } | null;
  } | null;
  kernel_versions?: Partial<Record<string, string>> | null;
  version?: string | null;
  revision_sha256?: string | null;
  revision_prev_sha256?: string | null;
  backup_count?: number | null;
  backup_latest?: number | null;
}

export interface HostOverviewModel {
  readings: {
    cpu_pct: number | null;
    mem_used_bytes: number | null;
    mem_total_bytes: number | null;
    mem_pct: number | null;
    cpu_temp_c: number | null;
    uptime_secs: number | null;
    load_one: number | null;
    disk_state: "ok" | "warn" | "unknown";
  };
  profile: {
    device: string | null;
    system: string | null;
    kernel: string | null;
    version: string | null;
    fingerprint: string | null;
    fingerprint_rel: "same" | "changed" | "single" | "unknown";
    backup_count: number | null;
    backup_latest: number | null;
  };
}

function num(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

function text(v: unknown): string | null {
  return typeof v === "string" && v.trim() ? v.trim() : null;
}

export function host_overview_model(
  input: HostOverviewInput,
): HostOverviewModel {
  const status = input.status ?? null;
  const mem = status?.mem ?? null;
  const mem_used = num(mem?.used_mem);
  const mem_total = num(mem?.total_mem);
  const mem_pct =
    mem_used !== null && mem_total !== null && mem_total > 0
      ? (mem_used / mem_total) * 100
      : null;

  const sys = input.sysinfo ?? null;
  const kernelEntries = Object.entries(input.kernel_versions ?? {}).filter(
    ([, v]) => typeof v === "string" && v.trim(),
  );
  const kernel = kernelEntries.length
    ? kernelEntries.map(([k, v]) => `${k} ${v}`).join(" · ")
    : null;

  const systemParts = [text(sys?.system_name), text(sys?.os_version)].filter(
    Boolean,
  ) as string[];

  const sha = text(input.revision_sha256);
  const prev = text(input.revision_prev_sha256);
  let fingerprint_rel: HostOverviewModel["profile"]["fingerprint_rel"] =
    "unknown";
  if (sha) {
    if (!prev) fingerprint_rel = "single";
    else if (prev === sha) fingerprint_rel = "same";
    else fingerprint_rel = "changed";
  }

  const disk_state_raw = text(input.power?.disk?.state);
  const disk_state: HostOverviewModel["readings"]["disk_state"] =
    disk_state_raw === "healthy"
      ? "ok"
      : disk_state_raw === "warn"
        ? "warn"
        : "unknown";

  return {
    readings: {
      cpu_pct: num(status?.global_cpu_info),
      mem_used_bytes: mem_used,
      mem_total_bytes: mem_total,
      mem_pct,
      cpu_temp_c: num(status?.global_cpu_temp),
      uptime_secs: num(status?.uptime),
      load_one: num(status?.load_avg?.one),
      disk_state,
    },
    profile: {
      device: text(sys?.host_name),
      system: systemParts.length ? systemParts.join(" ") : null,
      kernel,
      version: text(input.version) ?? text(sys?.landscape_version),
      fingerprint: sha ? sha.slice(0, 4) : null,
      fingerprint_rel,
      backup_count: num(input.backup_count),
      backup_latest: num(input.backup_latest),
    },
  };
}

export function format_bytes(n: number | null | undefined): string {
  const v = num(n);
  if (v === null) return HOST_DASH;
  if (v < 1024) return `${Math.round(v)} B`;
  const units = ["K", "M", "G", "T"];
  let value = v / 1024;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i += 1;
  }
  return `${value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[i]}`;
}

export function format_uptime_secs(secs: number | null | undefined): {
  value: string;
  unit: "day" | "hour" | null;
} {
  const v = num(secs);
  if (v === null) return { value: HOST_DASH, unit: null };
  if (v >= 86400) {
    return { value: String(Math.floor(v / 86400)), unit: "day" };
  }
  return { value: String(Math.floor(v / 3600)), unit: "hour" };
}

/** Unix 秒 / 毫秒都可能出现（告警与版本信息是秒，电源快照是毫秒），统一到毫秒。 */
export function to_ms_ts(ts: number | null | undefined): number | null {
  const v = num(ts);
  if (v === null || v <= 0) return null;
  return v > 1e11 ? v : v * 1000;
}

export function format_hhmm(ts: number | null | undefined): string {
  const ms = to_ms_ts(ts);
  if (ms === null) return HOST_DASH;
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}`;
}

export function format_mmdd(ts: number | null | undefined): string {
  const ms = to_ms_ts(ts);
  if (ms === null) return HOST_DASH;
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export interface AlertLike {
  id?: string;
  first_at?: number;
  last_at?: number;
  severity?: string;
  source?: string;
  kind?: string;
  title?: string;
  detail?: string;
  resolved?: boolean;
  acknowledged?: boolean;
  count?: number;
}

export interface DiagnosticRow {
  id: string;
  time: string;
  source: string;
  severity: "critical" | "warning" | "info";
  summary: string;
}

export interface DiagnosticsInput {
  version?: string | null;
  sysinfo?: HostOverviewInput["sysinfo"];
  revision_sha256?: string | null;
  revision_created_at?: number | null;
  alerts?: AlertLike[] | null;
  alerts_total?: number | null;
  now_ms?: number;
}

export interface DiagnosticsModel {
  recent: DiagnosticRow[];
  recent_total: number | null;
  stored_days: number | null;
  fingerprint: string | null;
  summary: string;
}

export function sanitize_diagnostic(input: string): string {
  return input
    .replace(/https?:\/\/\S+/gi, "[url]")
    .replace(
      /((?:password|passwd|secret|token|key)\s*[:=]\s*)\S+/gi,
      "$1[redacted]",
    );
}

function severityOf(v: unknown): "critical" | "warning" | "info" {
  return v === "critical" || v === "warning" ? v : "info";
}

export function diagnostics_model(input: DiagnosticsInput): DiagnosticsModel {
  const alerts = input.alerts ?? null;
  const recent: DiagnosticRow[] = (alerts ?? []).slice(0, 8).map((a, i) => {
    const title = text(a.title) ?? text(a.kind) ?? HOST_DASH;
    const detail = text(a.detail);
    return {
      id: text(a.id) ?? `row-${i}`,
      time: format_hhmm(a.last_at ?? a.first_at),
      source: text(a.source) ?? HOST_DASH,
      severity: severityOf(a.severity),
      summary: sanitize_diagnostic(detail ? `${title} · ${detail}` : title),
    };
  });

  const recent_total =
    num(input.alerts_total) ?? (alerts ? alerts.length : null);

  let stored_days: number | null = null;
  if (alerts && alerts.length > 0) {
    const times = alerts
      .map((a) => to_ms_ts(a.first_at))
      .filter((t): t is number => t !== null);
    if (times.length > 0) {
      const oldest = Math.min(...times);
      const now = num(input.now_ms) ?? Date.now();
      stored_days = Math.max(0, Math.floor((now - oldest) / 86400000));
    }
  }

  const sys = input.sysinfo ?? null;
  const sha = text(input.revision_sha256);
  const fingerprint = sha ? sha.slice(0, 4) : null;
  const lines: string[] = [];
  lines.push(
    `Ostium ${text(input.version) ?? text(sys?.landscape_version) ?? HOST_DASH}`,
  );
  if (text(sys?.host_name)) lines.push(`host: ${text(sys?.host_name)}`);
  if (text(sys?.system_name) || text(sys?.os_version)) {
    lines.push(
      `system: ${[text(sys?.system_name), text(sys?.os_version)].filter(Boolean).join(" ")}`,
    );
  }
  if (text(sys?.kernel_version))
    lines.push(`kernel: ${text(sys?.kernel_version)}`);
  lines.push(`config.fingerprint: ${fingerprint ?? HOST_DASH}`);
  lines.push(`recent_events: ${recent_total ?? HOST_DASH}`);
  for (const row of recent.slice(0, 12)) {
    lines.push(`${row.time} [${row.severity}] ${row.source}: ${row.summary}`);
  }
  return {
    recent,
    recent_total,
    stored_days,
    fingerprint,
    summary: sanitize_diagnostic(lines.join("\n")),
  };
}
