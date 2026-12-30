/**
 * `/links/:id`（链路 · 单条链路家页，帧 `screens.html` f-t3 L493–L742）。
 *
 * 帧里每块都有真实字段支撑的照做；后端没有的一律降级并写清（`LANDING §6.36`）：
 *   经它出去（无出口归属）/ 单包大小的「探测过」语义改成内核 MTU /
 *   端口表命中与占本链路命中两列（静态 NAT 无命中字段）/ 面板的命中、来源设备。
 */
export default {
  crumb_parent: "链路",

  state: {
    running: "在用",
    idle: "待机",
    starting: "启动中",
    degraded: "降级",
    failed: "失败",
    stop: "停用",
    down: "断开",
  },

  mini_conn: "连接 {d}",
  act_h24: "看 24 小时",
  act_edit: "编辑",

  now_title: "现在",
  now_note: "口径：近 60 秒平均",
  now_drops: "今日 {n} 次断开 →",

  k: {
    down: "下行",
    up: "上行",
    rtt: "延迟",
    loss: "丢包",
    jitter: "抖动",
    conn: "本次连接",
    mtu: "单包大小",
    hosts: "经它出去",
  },
  unit: {
    mbps: "Mbps",
    ms: "ms",
    pct: "%",
    days: "天",
    hours: "小时",
    minutes: "分钟",
    mtu: "字节",
    hosts: "台",
  },
  unprobed: "未探测",
  unknown: "—",
  no_source: "无字段",

  topo_title: "这条链路走到哪",
  topo_note: "点到哪一段就能看它、改它",
  topo_all: "全图 →",
  topo_up_small: "上游 · {iface}",
  topo_up_speed: "协商 {speed}",
  topo_up_speed_none: "协商未读到",
  topo_self_small: "本机 · 网关",
  topo_self_big: "{pct}%",
  topo_self_sub: "NAT · {n} 条规则",
  topo_lan_small: "LAN · {n} 台",
  topo_lan_sub: "{ports} 口 · 无线 {wifi} 台",
  topo_lan_sub_none: "{ports} 口",
  topo_edge_bw: "{bw} · {rtt}",
  topo_edge_inner: "内网合计 {bw}",
  topo_foot_ports: "{n} 条端口转发经此链路",
  topo_foot_off: "{n} 条停用",
  topo_foot_src: "{n} 条限来源",

  health_title: "健康 · 近 6 小时",
  health_note: "阈值 {rtt}ms / {loss}% 标虚线",
  health_right: "{n} 次断开",
  health_empty_title: "这 6 小时没有采样",
  health_empty_hint: "质量探测没开启或没产生样本；缺数据的时段不画成 0。",
  health_legend_rtt: "延迟 ms",
  health_legend_jitter: "抖动 ms",
  health_legend_thr: "{n}ms 阈值",
  health_worst: "最差 {at} · {v}ms",
  health_worst_none: "窗口内没有最差值",

  ports_title: "经此链路的 {n} 条端口转发",
  ports_note:
    "按最近改动排序 · 静态 NAT 只有入向，也没有命中字段，「命中」「占本链路」两列不出",
  ports_new: "新建转发",
  ports_chip_in: "入 {n}",
  col: {
    ext: "外部端口",
    inner: "内部地址",
    use: "用途",
    dir: "方向",
    changed: "最近改动",
    state: "状态",
  },
  dir_in: "入 · 外→内",
  port_on: "生效",
  port_off: "停用",
  ports_empty_title: "这条链路还没有端口转发",
  ports_empty_hint:
    "转发规则要绑到这条链路才出现在这里；不绑也能用，但不归属任何链路。",
  ports_empty_action: "去端口转发新建",
  use_unfilled: "用途未填",

  panel_now: "现在",
  pk: {
    ext: "外部端口",
    inner: "内部地址",
    proto: "协议",
    source: "来源限制",
    changed: "最近改动",
  },
  pk_source_any: "任意来源",
  panel_hits_note:
    "没有逐条命中记录：静态 NAT 没有命中字段，这里不给次数、也不给来源设备。",
  panel_impact_title: "停掉它会影响谁",
  panel_impact: "停用后这条转发不再生效；内网访问不经过这条规则。",
  panel_basis: "判定依据",
  panel_basis_line: "规则 {id} · {proto} · {ext} → {inner}",
  panel_open: "打开端口转发",
  panel_close: "关闭",

  notfound_title: "这条链路不存在",
  notfound_hint: "可能已被删掉或改过名字。",
  notfound_action: "回全部链路",
  health_empty_action: "看链路质量",
  anchor_what:
    "单条 WAN 链路：把一条出网线路的接口、拨号与状态聚成一个对象页，查看它现在是否在用、速率与影响范围。",
  anchor_layer:
    "WAN 出口对象层：位于物理口之上、默认出口或策略出口之下；本页只读，配置改写落在设置页。",
  anchor_impact:
    "绑定或使用这条链路的流量、静态映射与路由；链路断开时走它的连接会失败或切到其他出口。",
  anchor_step_iface: "物理口 / 拨号",
  anchor_step_link: "WAN 链路",
  anchor_step_egress: "默认出口 / 策略出口",
  anchor_effective_loading: "正在读取链路状态…",
  anchor_effective_unknown: "链路状态未读到（未知）",
  anchor_effective_missing: "链路不存在",
  anchor_effective: "{state} · 连接 {conn} · 下行 {down} / 上行 {up}",
};
