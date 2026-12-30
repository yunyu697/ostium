export default {
  title: "Network Speed Test",
  lede: "Measure the WAN egress download, upload and connection latency from this host; only the latest 5 runs are kept. LAN links are measured separately with iperf3.",
  btn_params: "Test parameters",
  btn_run: "Start test",
  running: "Testing…",
  unsupported:
    "This host is not Linux, so the WAN speed test and iperf3 are unavailable.",

  sec_last: "Latest run",
  sec_last_note: "Initiated here · through the WAN egress · Mbps",
  kv_down: "Down",
  kv_up: "Up",
  kv_latency: "Latency",
  kv_at: "Tested at",
  kv_mbps: "Throughput",
  last_empty:
    "Nothing measured yet. Use “Start test” in the page header; the result stays in the history below.",
  last_busy: "Testing now — the readings show up here once it finishes.",
  last_err: "Last failure: {err}",

  sec_hist: "History",
  sec_hist_note:
    "Only the latest {n} runs are kept in memory; a panel restart clears them",
  hist_meta: "Newest first · showing {shown} / {cap}",
  hist_empty_title: "No test records yet",
  hist_empty_hint:
    "One WAN test run shows up here; at most {n} entries are kept.",
  col_time: "Time",
  col_down: "Down Mbps",
  col_up: "Up Mbps",
  col_latency: "Latency ms",
  col_down_size: "Downloaded",
  col_up_size: "Uploaded",

  sec_iperf: "iperf3 on LAN",
  iperf3_not_installed: "iperf3 is not installed",
  iperf3_stopped_note: "Not running · {unit} · port {port}",
  iperf3_running_note: "Running {where}:{port} · PID {pid}",
  act_server: "Server",
  act_client: "Client",
  retransmits: "Retransmits",
  bytes: "Transferred",
  iperf_empty:
    "No iperf3 result yet. Use “Client” to run one pass against a server that is already running.",
  iperf_last: "{host} · {direction} · {streams} streams · {secs} s",

  p_title: "Test parameters",
  p_down_bytes: "Download size (bytes)",
  p_up_bytes: "Upload size (bytes)",
  p_down_url: "Download URL",
  p_up_url: "Upload URL",
  p_latency_url: "Latency URL",
  p_hint:
    "Defaults point at the Cloudflare speed endpoints. After changing them, save first, then use “Start test” on the page.",
  p_save: "Save",
  config_incomplete:
    "All three URLs are required; sizes must be between 1 MB and 100 MB.",
  config_saved: "Test parameters saved",
  close: "Close",

  s_title: "iperf3 server",
  s_bind: "{iface} · {ip}:{port}",
  field_iface: "Interface",
  iface_ph: "Pick the interface the server listens on",
  field_port: "Port",
  autostart: "Start on boot",
  autostart_hint:
    "Ostium restores it 8 seconds after boot, so it never blocks the panel restart.",
  no_iface:
    "No IPv4 interface available; check that a network interface is enabled first.",
  server_not_installed: "iperf3 is not installed",
  server_running: "Server running",
  server_stopped: "Server stopped",
  server_form_incomplete:
    "Interface and port are required; the port cannot be below 1024.",
  server_started: "iperf3 server started",
  server_stopped_ok: "iperf3 server stopped",
  install: "Install iperf3",
  install_ok: "iperf3 installed",
  start_server: "Start server",
  stop_server: "Stop server",

  c_title: "iperf3 client",
  field_host: "Server address",
  host_ph: "e.g. 192.168.5.1",
  field_duration: "Duration (s)",
  field_streams: "Streams",
  field_direction: "Direction",
  field_bind: "Bind interface",
  bind_none: "Not bound",
  direction_upload: "Upload (client → server)",
  direction_download: "Download (server → client)",
  client_desc:
    "Run one pass against the running server; the result lands in the “iperf3 on LAN” section below.",
  run_client: "Start test",
  client_form_incomplete:
    "Server address, port, duration and streams are all required.",
  client_ok: "iperf3 test finished",

  wan_ok: "WAN speed test finished",
};
