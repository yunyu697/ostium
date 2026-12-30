export default {
  safe_mode_title: "安全模式",
  safe_mode_armed: "安全模式已开启，应用配置后需在 {seconds} 秒内确认保留。",
  safe_mode_applied:
    "配置已应用，剩余 {seconds} 秒。超时未确认将自动回滚并重启。",
  safe_mode_critical: "只剩 {seconds} 秒，请确认保留或立即回滚。",
  safe_mode_confirm: "确认保留",
  safe_mode_rollback: "立即回滚",
  safe_mode_confirm_title: "确认保留新配置",
  safe_mode_confirm_body:
    "确认后停止倒计时并保留当前配置。若新配置导致面板不可访问，将无法再点这个按钮。",
  safe_mode_rollback_title: "立即回滚",
  safe_mode_rollback_body:
    "将写回应用前的配置并重启面板服务，期间连接会短暂中断。回滚重建的是基线里的 25 类配置对象（网卡、WAN 链路、分流规则、DNS、防火墙、静态映射、证书、DDNS 等）；作用域切换状态、UPnP 租约与系统设置（故障转移、质量探测、管理访问、封禁策略）不在回滚范围内，也不会被清空。",
  safe_mode_confirmed: "已保留当前配置",
  safe_mode_rolled_back: "已回滚到应用前配置",
  safe_mode_cancelled: "已取消安全模式",
  safe_mode_outcome_rolled_back:
    "安全模式已自动回滚：心跳中断超过 60 秒，面板已恢复应用前配置。",
  safe_mode_outcome_confirmed: "安全模式已确认保留配置。",
  safe_mode_outcome_cancelled: "安全模式已取消，没有应用配置。",
  safe_mode_load_failed: "读取安全模式状态失败",
  safe_mode_heartbeat_failed: "安全模式心跳失败，倒计时可能继续",
  safe_mode_confirm_failed: "确认保留失败",
  safe_mode_rollback_failed: "回滚失败",
};
