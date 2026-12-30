export default {
  title: "Wi-Fi 访客 AP",
  lede_now: "{state} · {ssid} · {n} 台在线",
  lede_now_none: "还没配置：填完下面的字段，点页头「应用配置」",
  retry: "重试",

  stat_service: "服务",
  stat_ssid: "SSID",
  stat_channel: "信道",
  stat_stations: "在线访客",

  section_clients: "在线访客",
  note_clients: "hostapd 关联表，30 秒刷新",
  col_mac: "MAC",
  col_signal: "信号",
  col_rx: "接收",
  col_tx: "发送",
  clients_none_title: "当前没有访客接入",
  clients_none_hint: "设备连上这个访客 SSID 后出现在这里",

  section_config: "配置",
  note_config:
    "改完点「应用配置」：重建 hostapd、重配 DHCP 地址池，隔离开启时重建 nft 隔离表",
  note_config_new:
    "填完点「应用配置」：创建 hostapd 与 DHCP 地址池，隔离开启时建 nft 隔离表",
  preview_action: "预演配置",

  group_wireless: "无线",
  group_address: "地址与租期",
  group_isolation: "隔离",

  iface: "无线网卡",
  iface_ph: "选择无线网卡",
  iface_hint: "只列 802.11 网卡；非无线网卡起不了 AP",
  no_iface: "这台主机没有可用无线网卡，AP 无法启动",

  ssid: "SSID",
  ssid_ph: "例如 ostium-guest",
  ssid_hint: "最多 32 字节；访客在手机上看到的名字",
  ssid_too_long: "SSID 最多 32 字节",

  passphrase: "WPA2 口令",
  pass_ph: "8–63 个字符",
  pass_keep_ph: "留空沿用原口令",
  pass_hint: "WPA2 口令 8–63 个字符",

  band: "频段",
  band_2g: "2.4G",
  band_5g: "5G",
  band_hint: "2.4G 覆盖远，5G 速率高但距离短",

  channel: "信道",
  channel_auto: "自动",
  channel_hint: "换频段会回到「{band} 自动」",

  gateway: "网关",
  gateway_hint: "访客网段的网关，不要与 LAN 同段",
  prefix_len: "掩码位数",
  prefix_ph: "24",
  prefix_hint: "1–30；24 给 254 个地址",
  range_start: "地址池起点",
  range_end: "地址池终点",
  pool_ph: "留空自动",
  pool_hint: "留空由后端按网关网段分配",
  pool_end_hint: "留空由后端按起点分配",
  lease_time: "租期（秒）",
  lease_ph: "7200",
  lease_hint: "7200 = 2 小时",

  isolation: "隔离访客",
  isolation_hint: "开启后客户端之间、访客网段与 LAN 都不通",

  section_dispose: "拆除",
  dispose_note: "不可逆",
  dispose_cost:
    "拆除会停止 hostapd、撤销 DHCP 地址池与 nft 隔离规则，已连接的访客断开；接口分区登记退回。",
  delete: "拆除访客 AP",
  delete_title: "拆除 Wi-Fi 访客 AP",
  delete_confirm: "将停止 hostapd、撤销地址池与隔离规则，已连接的访客会断开。",
  deleted_ok: "访客 AP 已拆除",
  delete_failed: "拆除失败",

  dirty_n: "已改动 {n} 项",
  saved_none: "没有改动",
  discard: "放弃改动",
  apply: "应用配置",
  applied_ok: "访客 AP 已启动",
  applied_starting: "配置已保存，hostapd 正在启动",
  apply_failed: "应用配置失败",
  preview_title: "预演：生成的 hostapd 配置",
  preview_channel: "信道",
  preview_pool: "地址池",
  preview_failed: "预演失败",
  load_failed: "读取访客 AP 状态失败",

  state_running: "运行中",
  state_starting: "启动中",
  state_stopped: "未运行",
  state_none: "未配置",

  warn_hostapd: "主机上没有 hostapd：可以预演，但应用会被后端拒绝",
  warn_nft: "主机上没有 nft：隔离开启时应用会被后端拒绝",
  info_unconfigured: "这台主机还没有访客 AP；填完字段并应用后才有在线表",

  required: "必填",
  invalid_ip: "不是合法 IPv4",
  invalid_prefix: "掩码位数 1–30",
  invalid_pool: "地址池不是合法 IPv4",
  pool_reversed: "地址池起点大于终点",
  invalid_lease: "租期要大于 0",
  anchor_what:
    "Wi-Fi 访客 AP：在无线网卡上另起一个访客 SSID，配独立网段与 DHCP，并与主网隔离。",
  anchor_layer:
    "无线接入与隔离层：hostapd 承载访客 SSID，地址池与 nft 隔离接在独立网段上。",
  anchor_impact:
    "连接访客 SSID 的无线客户端与主网之间的互访；改 SSID 或隔离会重载 hostapd 并使客户端重连。",
  anchor_step_radio: "无线网卡",
  anchor_step_ap: "访客 SSID（hostapd）",
  anchor_step_lan: "独立网段 / nft 隔离",
  anchor_effective_loading: "正在读取访客 AP 状态…",
  anchor_effective_unknown: "访客 AP 状态未读到（未知）",
  anchor_effective_none: "未配置 · 当前未生效",
  anchor_effective: "{state} · SSID {ssid} · 在线 {n} 台",
};
