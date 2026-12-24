export default {
  group_monitor: "导出与监控",
  group_monitor_contains: "SNMP 只读 · 远程 syslog · NetFlow",
  group_monitor_scope: "对内对外被采集",

  obs_snmp_title: "SNMP 只读",
  obs_snmp_desc: "只读 agent，拒绝一切 SET；v2c 与 v3 USM 可同时开。",
  obs_syslog_title: "远程 syslog",
  obs_syslog_desc: "把设备日志实时转发到远端接收端，不改本机日志。",
  obs_flow_title: "NetFlow 导出",
  obs_flow_desc: "按固定间隔把连接增量打成 NetFlow v5 报文发往收集器。",

  obs_save: "保存导出设置",
  obs_probe: "测试目标",
  obs_probe_ok: "已确认可达",
  obs_probe_unconfirmed: "已发出，未确认",
  obs_probe_failed: "不可达",
  obs_probe_done: "测试完成",
  obs_probe_error: "测试失败",

  obs_enabled: "启用",
  obs_port: "端口",
  obs_listening: "监听中",
  obs_not_listening: "未监听",

  obs_snmp_port_hint: "端口只在 agent 启动时绑定；改端口需保存后重启面板服务。",
  obs_snmp_listening: "本机 {port} · {listening}",
  obs_snmp_v2c: "v2c",
  obs_snmp_v3: "v3 USM",
  obs_snmp_access: "白名单与身份",
  obs_community: "Community",
  obs_community_hint: "空串等于关闭 v2c。只读，SET 一律拒绝。",
  obs_username: "v3 用户名",
  obs_auth_protocol: "认证协议",
  obs_auth_secret: "认证口令",
  obs_priv_protocol: "加密协议",
  obs_priv_secret: "加密口令",
  obs_secret_keep: "已配置，留空不修改",
  obs_secret_empty: "尚未配置",
  obs_engine_id: "引擎 ID",
  obs_engine_hint: "首次保存自动生成，之后不再变化；对端靠它识别引擎重启。",
  obs_engine_pending: "启用 v3 并保存后生成",
  obs_allowed_sources: "允许来源",
  obs_allowed_hint: "CIDR 或单地址；空列表等于拒绝所有来源。",
  obs_sys_contact: "sysContact",
  obs_sys_location: "sysLocation",
  obs_snmp_runtime:
    "MIB {mib} 项 · 累计请求 {total}（v2c {v2c} / v3 {v3}）· 拒绝 SET {sets} 次",

  obs_target: "接收端",
  obs_transport: "传输",
  obs_transport_hint:
    "TCP 能拿到确定的连接结果；UDP 只在 ICMP 端口不可达时才算失败。",
  obs_facility: "Facility",
  obs_facility_hint:
    "默认 16 = local0，对应日志里的 PRI 低 3 位之外的 facility 字段。",
  obs_facility_kern: "kern",
  obs_facility_user: "user",
  obs_min_level: "最低级别",
  obs_min_level_hint: "低于该级别的日志不进队列，直接丢弃。",
  obs_syslog_runtime:
    "已发 {sent} 条 · 失败 {failed} 条（重试 {retried} 次）· 连续失败 {streak} 条 · 队列 {queued}",

  obs_collector: "收集器",
  obs_interval: "导出间隔",
  obs_interval_hint:
    "10–300 秒；每个间隔把增量账本打成报文，未变化的连接不发。",
  obs_engine_id_flow: "engine_id",
  obs_flow_engine_hint: "写进 v5 报文头，用来区分不同导出实例。",
  obs_flow_runtime:
    "已发 {packets} 包 / {records} 条记录 · 跟踪 {tracked} 条连接 · 跳过 IPv6 {ipv6} 条 · 连续失败 {streak} 轮",
  obs_last_error_stale: "上次失败：",
};
