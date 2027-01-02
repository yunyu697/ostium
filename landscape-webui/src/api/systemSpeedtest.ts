import axios from "axios";
import { applyInterceptors } from "@/api";

const api = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system/speedtest", timeout: 30000 }),
);

export interface SpeedtestConfig {
  iperf3_port: number;
  iperf3_iface: string;
  iperf3_autostart: boolean;
  wan_download_url: string;
  wan_upload_url: string;
  wan_latency_url: string;
  wan_download_bytes: number;
  wan_upload_bytes: number;
  updated_at: number;
}

export interface Iperf3Iface {
  name: string;
  ipv4: string;
}

export interface Iperf3ServerStatus {
  installed: boolean;
  running: boolean;
  unit: string;
  port: number;
  iface: string;
  bind_ip: string;
  pid: number | null;
  autostart: boolean;
  last_error: string;
}

export interface Iperf3Result {
  host: string;
  port: number;
  direction: string;
  streams: number;
  mbps: number;
  bytes: number;
  seconds: number;
  retransmits: number;
  tested_at: number;
}

export interface WanResult {
  ok?: boolean;
  error?: string | null;
  link_id?: string | null;
  link_name?: string;
  download_mbps: number;
  upload_mbps: number;
  latency_ms: number;
  download_bytes: number;
  upload_bytes: number;
  download_secs: number;
  upload_secs: number;
  duration_secs?: number;
  streams?: number;
  tested_at: number;
  download_url: string;
  upload_url: string;
}

export interface WanRunInput {
  link_id?: string | null;
  duration_secs?: number;
  streams?: number;
}

export interface SpeedtestSnapshot {
  supported: boolean;
  installed: boolean;
  config: SpeedtestConfig;
  ifaces: Iperf3Iface[];
  server: Iperf3ServerStatus;
  last_iperf3: Iperf3Result | null;
  wan: WanResult | null;
  wan_history: WanResult[];
  iperf3_running: boolean;
  wan_running: boolean;
  now: number;
}

export interface Iperf3ServerInput {
  port: number;
  iface: string;
  autostart: boolean;
}

export interface Iperf3RunInput {
  host: string;
  port: number;
  duration_secs: number;
  streams: number;
  direction: "upload" | "download";
  bind_iface: string;
}

export async function get_speedtest(): Promise<SpeedtestSnapshot> {
  const body: any = await api.get("");
  return body?.data ?? body;
}

export async function save_speedtest_config(
  payload: SpeedtestConfig,
): Promise<SpeedtestSnapshot> {
  const body: any = await api.put("/config", payload);
  return body?.data ?? body;
}

export async function install_iperf3(): Promise<SpeedtestSnapshot> {
  const body: any = await api.post("/iperf3/install");
  return body?.data ?? body;
}

export async function start_iperf3_server(
  payload: Iperf3ServerInput,
): Promise<SpeedtestSnapshot> {
  const body: any = await api.post("/iperf3/server/start", payload);
  return body?.data ?? body;
}

export async function stop_iperf3_server(): Promise<SpeedtestSnapshot> {
  const body: any = await api.post("/iperf3/server/stop");
  return body?.data ?? body;
}

export async function run_iperf3_client(
  payload: Iperf3RunInput,
): Promise<Iperf3Result> {
  const body: any = await api.post("/iperf3/run", payload);
  return body?.data ?? body;
}

export async function run_wan_speed(
  input: WanRunInput = {},
): Promise<WanResult> {
  const body: any = await api.post("/wan/run", input, { timeout: 300_000 });
  return body?.data ?? body;
}
