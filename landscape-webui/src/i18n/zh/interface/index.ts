export default {
  title: "网卡 IPV4 获取方式配置",
  mode_none: "无",
  mode_static: "静态IP",
  mode_pppoe_native: "PPPoE 原生拨号",
  mode_dhcp_client: "DHCP 客户端",
  pppoe_native_warn_1: "请先确认当前网卡是否支持 native XDP,",
  pppoe_native_warn_2: "如不支持请使用 pppd 模式, 以获得更高性能",
  static_ip: "静态 IP",
  set_default_route: "是否设置默认路由",
  yes: "是",
  no: "否",
  route_ip: "路由 IP",
  username: "用户名",
  password: "密码",
  mtu: "MTU (仅为协商, 需要额外开启 MSS 服务)",
  ac_name: "请求连接的 AC 名称 (没有特殊需求的话请留空, 否则可能导致拨号异常)",
  ac_name_tip: "设置后只会与 AC 名称一致的服务端进行连接",
  dhcp_warn: "本端口如果有开启防火墙, 那么需要配置规则将 68 端口开放",
  dhcp_hostname: "DHCP 时填充的主机名称",
  update: "更新",
  change_zone_title: "切换网卡区域",
  change_zone_warning_1:
    "切换区域会导致在该网卡上运行的服务全部重置，并删除该网卡上的 PPPoE 拨号配置",
  change_zone_warning_2:
    "且建议将当前网卡在 `/etc/network/interfaces` 中的 IP 配置方式设置为 manual",
  zone_undefined: "未分区",
  zone_change_lockout_title: "这个接口正承载你当前的面板连接",
  zone_change_lockout_body:
    "{iface} 的地址 {addresses} 覆盖了你现在的来源地址 {source}。改成 {zone} 会立刻拆掉它的 L3 地址，当前页面当场断线，改完只能到设备所在网段重连。",
  zone_change_lockout_basis:
    "判定依据：拿你当前这个浏览器的来源地址 {source}，和该接口的内核地址前缀比。产品里没有「管理口」这个概念，所以不按管理口判——从别的网段或另一块网卡打开面板时这里不会提示，但改区照样会断；SSH 等其他会话也不参与判定，它们会跟着一起断。",
  zone_change_lockout_continue: "我明白，继续改区",
  zone_change_lockout_inline:
    "该接口地址 {addresses} 覆盖你当前来源 {source}，确认改区后本页面会立即断线。",
  console_parse_bitmask_failed: "解析位掩码失败:",
  console_get_config_failed: "获取配置失败:",
  console_save_config_failed: "保存配置失败:",
};
