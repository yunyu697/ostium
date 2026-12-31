import type { LinkInterface } from "@/api/systemLinkDiagnostics";

export type LinkIssue =
  "missing" | "virtual" | "unknown" | "down" | "mismatch" | "errors" | "ok";

export type LinkTone = "ok" | "warn" | "err" | "unknown" | "virtual";

export interface LinkVerdict {
  tone: LinkTone;
  issue: LinkIssue;
  error_count: number;
}

function value(value: number | null | undefined): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

/**
 * Counter rollups are null-safe: a missing counter never becomes a fake zero error.
 * Drops are shown in the detail table but excluded here: bridge and virtual
 * counters routinely report drops that are not cable or CRC faults.
 */
export function link_error_count(link: LinkInterface): number {
  const stats = link.stats;
  return (
    value(stats.rx_errors) +
    value(stats.tx_errors) +
    value(stats.collisions) +
    value(link.crc_errors)
  );
}

/**
 * Physical carrier is the only link fact that can say "the cable is out".
 * An administratively down port also reports carrier=null + operstate=down;
 * that is still a down physical link, not an unreadable value.
 */
export function link_is_down(link: LinkInterface | undefined): boolean {
  if (link === undefined || !link.physical) {
    return false;
  }
  if (link.carrier === false) {
    return true;
  }
  return link.carrier === null && link.operstate === "down";
}

/**
 * Missing speed/duplex (for example a host without ethtool) is unknown data,
 * not an anomaly, so it must not turn every interface red.
 */
export function link_verdict(link: LinkInterface | undefined): LinkVerdict {
  if (link === undefined) {
    return { tone: "unknown", issue: "missing", error_count: 0 };
  }
  if (!link.physical) {
    return { tone: "virtual", issue: "virtual", error_count: 0 };
  }
  if (link_is_down(link)) {
    return {
      tone: "err",
      issue: "down",
      error_count: link_error_count(link),
    };
  }

  const error_count = link_error_count(link);
  if (link.carrier === true && link.link_detected === false) {
    return { tone: "warn", issue: "mismatch", error_count };
  }
  if (error_count > 0) {
    return { tone: "warn", issue: "errors", error_count };
  }

  if (link.carrier === null) {
    return { tone: "unknown", issue: "unknown", error_count: 0 };
  }

  return { tone: "ok", issue: "ok", error_count: 0 };
}

/** Null means "not read", never "0 Mbps". */
export function format_link_speed(mbps: number | null | undefined): string {
  if (mbps === null || mbps === undefined || !Number.isFinite(mbps)) {
    return "—";
  }
  if (mbps >= 1000) {
    const gbps = mbps / 1000;
    return `${Number.isInteger(gbps) ? gbps : gbps.toFixed(1)} Gbps`;
  }
  return `${mbps} Mbps`;
}

/** Only physical interfaces get a node-level carrier badge. */
export function show_link_badge(link: LinkInterface | undefined): boolean {
  return link !== undefined && link.physical;
}

/** Missing or non-finite counters render as a dash, never as an invented number. */
export function format_link_counter(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "—";
  }
  return String(value);
}

export type LinkDuplexKind = "full" | "half" | "unknown";

export function link_duplex_kind(
  value: string | null | undefined,
): LinkDuplexKind {
  if (value === null || value === undefined) return "unknown";
  const normalized = value.toLowerCase();
  if (normalized.includes("full")) return "full";
  if (normalized.includes("half")) return "half";
  return "unknown";
}

/** Returns "full"/"half" for i18n mapping, a dash for missing, or the raw value. */
export function link_duplex_text(value: string | null | undefined): string {
  const kind = link_duplex_kind(value);
  if (kind === "full") return "full";
  if (kind === "half") return "half";
  if (value === null || value === undefined || value.trim() === "") return "—";
  return value;
}

/** Empty string means no notice; ethtool unknown (null) must not claim it is missing. */
export function link_ethtool_notice_key(
  available: boolean | null | undefined,
): string {
  return available === false ? "topology.link_diag.no_ethtool" : "";
}
