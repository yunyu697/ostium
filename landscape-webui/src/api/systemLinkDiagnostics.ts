import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({
    baseURL: "/api/v1/system/link-diagnostics",
    timeout: 15000,
  }),
);

export interface LinkCounters {
  rx_bytes: number | null;
  tx_bytes: number | null;
  rx_packets: number | null;
  tx_packets: number | null;
  rx_errors: number | null;
  tx_errors: number | null;
  rx_dropped: number | null;
  tx_dropped: number | null;
  collisions: number | null;
  carrier_changes: number | null;
}

export interface LinkStatEntry {
  name: string;
  value: number;
}

export interface LinkInterface {
  name: string;
  kind: string;
  physical: boolean;
  ifindex: number | null;
  iface_type: number | null;
  mac: string | null;
  operstate: string | null;
  carrier: boolean | null;
  mtu: number | null;
  driver: string | null;
  bus_address: string | null;
  speed_mbps: number | null;
  duplex: string | null;
  auto_negotiation: boolean | null;
  link_detected: boolean | null;
  /** sysfs 差分速率（bps）：所有网口都有，不依赖 eBPF 是否挂在那个口上。 */
  rx_bps: number | null;
  tx_bps: number | null;
  /** 差分窗口（秒）；首轮采样前为 null。 */
  rate_window_secs: number | null;
  speed_source: string | null;
  duplex_source: string | null;
  link_detected_source: string | null;
  crc_errors: number | null;
  crc_source: string | null;
  stats: LinkCounters;
  ethtool_stats: LinkStatEntry[];
  notes: string[];
}

export interface LinkCarrierEvent {
  at: number;
  iface: string;
  transition: string;
  carrier: boolean | null;
  carrier_changes: number | null;
  speed_mbps: number | null;
  duplex: string | null;
  rx_errors: number | null;
  tx_errors: number | null;
  rx_dropped: number | null;
  tx_dropped: number | null;
}

export interface LinkMonitorStatus {
  last_poll_at: number | null;
  last_error: string | null;
}

export interface EthtoolStatus {
  available: boolean;
  version: string | null;
  reason: string | null;
}

export interface LinkDiagnosticsSnapshot {
  available: boolean;
  collected_at: number;
  ethtool: EthtoolStatus;
  interfaces: LinkInterface[];
  history: LinkCarrierEvent[];
  monitor: LinkMonitorStatus;
  history_path: string;
  read_error: string | null;
}

export async function get_link_diagnostics(
  /** `ethtool: false` 只读 sysfs，给常驻的左栏刷新用；诊断页保持默认（带 ethtool）。 */
  options: { ethtool?: boolean } = {},
): Promise<LinkDiagnosticsSnapshot> {
  // Background polling must not stack stale error toasts on every tick.
  const body: any = await api.get("", {
    silent: true,
    params: options.ethtool === undefined ? {} : { ethtool: options.ethtool },
  } as never);
  return body?.data ?? body;
}
