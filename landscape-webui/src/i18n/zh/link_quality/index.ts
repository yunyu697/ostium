/**
 * `/links/:id/quality`（链路 · 单链路质量页，帧 `screens.html` f-t5 L957–L1132）。
 *
 * 帧里的四块按真实接口落，后端没有的一律降级并在页面写清（`LANDING §6.38`）：
 *   1) 「近 7 天」窗口：后端 `window_secs` 钳在 3600–86400 → 只做 24 小时，7 天置灰并写上限；
 *   2) 「最近 12 条记录」：后端没有「链路事件流」，取告警中心最近 12 条，按来源给出口，没有出口写「—」；
 *   3) 段内「这 3 次断开都在这一段」：断开事件在链路诊断历史里、不在质量分段的字段里 → 段行只写最差点；
 *   4) 「导出 CSV」：后端没有导出接口 → 用本页已取到的 24 小时桶在本地生成，别写「服务端导出」。
 */
export default {
  crumb_parent: "链路",
  crumb_current: "质量",

  now_ok: "现在 {rtt}ms · 丢包 {loss}%",
  now_partial: "现在 {rtt}ms · 丢包未采到",
  now_none: "现在无采样",
  win_label: "窗口",
  win_24h: "24 小时",
  win_7d: "近 7 天",
  win_7d_off: "后端窗口上限 24 小时，取不到 7 天",
  export_csv: "导出 CSV",
  act_thresholds: "调阈值",
  export_ok: "已导出 24 小时 {n} 个桶",
  export_empty: "窗口里还没有采样可导",

  notfound_title: "链路不存在",
  notfound_hint: "这条链路可能已被删除或改名；回到清单页重选。",
  notfound_action: "回链路清单",
  no_target_title: "这条链路没有质量探测目标",
  no_target_hint:
    "质量采集按探测目标走：给这条链路的接口配一个探测目标后，本页才有 24 小时数据。",
  no_target_action: "去配探测目标",
  load_fail: "质量历史读取失败",
  retry: "重试",
  loading: "读取中…",

  sum_t: "近 24 小时质量",
  sum_s: "阈值 {rtt}ms / {loss}% 丢包 · 超阈记一次事件",
  sum_peak: "峰值 {v}ms {at}",
  sum_peak_none: "窗口内无峰值",
  sum_avg: "平均延迟",
  sum_max: "最差延迟",
  sum_jitter: "平均抖动",
  sum_loss: "丢包率",
  sum_over: "超阈次数",
  unit_ms: "ms",
  unit_pct: "%",
  unit_n: "次",
  sum_none: "—",

  chart_t: "延迟 / 抖动 / 丢包",
  chart_s: "三条线同一时间轴，纵向可对齐比",
  chart_r: "悬停看逐点数值",
  chart_thr: "阈值 {v}ms",
  chart_tip: "{at} · 延迟 {rtt}ms · 抖动 {jit}ms · 丢包 {loss}%",
  chart_tip_miss: "{at} · 这 5 分钟没有采样",
  chart_now: "现在",
  chart_legend_rtt: "延迟",
  chart_legend_jit: "抖动",
  chart_legend_loss: "丢包",
  chart_cover: "覆盖 {covered}/{expected} 桶 · 缺桶不补零",

  seg_t: "分段统计",
  seg_s: "按 4 小时切段 · 最差那段排最前",
  seg_all: "全部",
  seg_over: "只看超阈",
  seg_col_span: "时段",
  seg_col_avg: "平均延迟",
  seg_col_max: "最差",
  seg_col_jit: "抖动",
  seg_col_loss: "丢包",
  seg_col_over: "超阈",
  seg_col_delta: "与 24h 均值的差",
  seg_delta: "{sign}{v}ms",
  seg_delta_none: "无样本",
  seg_worst: "最差 {at} · {v}ms",
  seg_worst_none: "无最差点",
  seg_best: "全天最好",
  seg_foot:
    "{n} 段 · 最短 {h} 小时（今日未走完）· 数据来自每 {secs} 秒一次探测",
  seg_foot_none: "窗口内没有分段",
  seg_empty_over: "窗口内没有超阈的分段",

  rec_t: "最近 12 条记录",
  rec_s: "只记异常与恢复",
  rec_src: "取告警中心（后端无链路事件流）",
  rec_all: "全部 →",
  rec_empty: "告警中心没有记录",
  rec_error: "记录读取失败",
  rec_look_curve: "看曲线",
  rec_look_set: "看设置",
  rec_look_link: "看链路",
  rec_none: "—",
  rec_time: "{at}",
  rec_count: "×{n}",
  rec_empty_action: "去告警中心",
  anchor_what:
    "单链路质量：看某条 WAN 链路在最近 24 小时内的延迟、丢包与抖动曲线，以及当前实时采样。",
  anchor_layer:
    "可观测层：数据来自 WAN 质量探测目标按间隔采集的样本，只读，不改链路配置也不触发故障转移。",
  anchor_impact:
    "这条链路的探测目标与 24 小时质量曲线；用于判断是否需要调阈值或改写线路配置。",
  anchor_step_link: "WAN 链路",
  anchor_step_target: "质量探测目标",
  anchor_step_read: "24 小时曲线 / 告警",
  anchor_effective_loading: "正在读取链路质量…",
  anchor_effective_unknown: "链路质量未读到（未知）",
  anchor_effective_missing: "链路不存在",
  anchor_effective_no_target: "没有质量探测目标 · 当前未采集",
  anchor_effective: "目标 {target} · {now}",
};
