export default {
  title: "路由与转发",
  lede: "所有接口的路由能力汇总，以及 Ostium 管理的路由目标只读视图。策略分流在「分流策略」，这里不改转发规则。",
  updated: "更新于 {time}",
  loading: "正在读取路由状态…",
  error: "路由状态读取失败",
  retry: "重试",

  stat_entries: "路由条目",
  stat_entries_foot: "IPv4 {v4} · IPv6 {v6}",
  stat_default: "默认出口",
  stat_default_foot: "{lan} 仅 LAN",
  stat_default_foot_none: "仅主机默认",
  stat_carriers: "承载接口",
  stat_carriers_foot: "{names}",
  stat_no_route: "无路由接口",
  stat_no_route_foot: "成员口与 veth 不承载三层路由",
  stat_no_route_foot_none: "全部接口都有路由",

  card_ifaces: "接口路由状态",
  card_ifaces_hint: "只读 · 默认路由与条目数",
  card_routes: "路由表",
  card_routes_hint: "只读 · 仅 Ostium 管理的目标",

  col_iface: "接口",
  col_default: "默认路由",
  col_entries: "条目",
  col_role: "策略归属",
  col_state: "状态",
  col_ops: "操作",
  col_dest: "目的",
  col_mask: "掩码",
  col_gateway: "网关",
  col_source: "来源",
  col_type: "类型",

  role_default: "默认出口",
  role_lan: "LAN 转发",
  role_app: "应用托管",
  role_app_lan: "应用托管 · 仅 LAN",
  role_member: "二层转发",
  role_none: "—",

  state_running: "运行中",
  state_connected: "已连接",
  state_degraded: "降级",
  state_down: "已断开",
  state_unknown: "未知",

  sub_wan: "WAN · 上联",
  sub_lan: "LAN · 下接",
  sub_bridge: "LAN · 网桥",
  sub_tun: "TUN",
  sub_app: "TUN · 应用托管",
  sub_member: "{br} 成员",
  sub_veth: "veth 对端",
  sub_eth: "以太网",

  dev_only: "dev-only · {gw}",
  follow: "跟随 {iface}",

  source_default: "默认出口",
  source_lan: "LAN",
  source_wan: "WAN 网段",
  source_app: "应用接线 · 仅 LAN",
  source_upstream_v6: "上游 v6",
  source_wan_v6: "WAN v6",

  type_default: "default",
  type_unicast: "unicast",

  caption_ifaces: "成员口不单独跑三层路由；它们的三层能力由 br-lan 统一承载。",
  caption_routes:
    "只显示 Ostium 管理的路由目标；系统自建路由、链路本地路由不在表内。",

  empty_ifaces: "暂无接口",
  empty_routes: "暂无路由目标",

  action_iface: "接口设置",
  action_apps: "应用管理",
  anchor_what:
    "路由表：每个目的地址该从哪个接口出去、下一跳是谁；这张表决定包走哪条路，不决定它被不被允许。",
  anchor_layer:
    "内核转发层：排在策略与防火墙之后，按最长前缀匹配选出口，默认路由就是 0.0.0.0/0 那一行。",
  anchor_impact:
    "所有经过本机转发的包：选错出口就绕远或直接不通，默认路由缺失时只有直连网段可达。",
  anchor_effective_loading: "正在读取路由表…",
  anchor_effective_unknown: "读不到路由表，先刷新或看页面顶部提示",
  anchor_effective_empty: "路由表为空 · 默认出口 0 个",
  anchor_effective_loaded:
    "IPv4 {v4} 条 · IPv6 {v6} 条 · 默认出口 {defaults} 个",
  anchor_step_dst: "目的地址",
  anchor_step_table: "路由表",
  anchor_step_iface: "出接口",
  anchor_step_default: "默认路由 / 下一跳",
};
