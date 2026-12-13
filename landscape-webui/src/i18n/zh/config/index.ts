import backup from "./backup";
import dns from "./dns";
import lanHostname from "./lan_hostname";
import metric from "./metric/index";
import password from "./password";
import selfMonitor from "./self_monitor";
import time from "./time";
import totp from "./totp";
import ui from "./ui";

export default {
  directory: "配置目录",
  lede: "面板自身的设置入口：外观、访问、数据与网络。",
  groups_title: "设置分组",
  groups_hint: "按能力分组，逐组进入 · 只影响面板自身",
  col_group: "分组",
  col_contains: "包含",
  col_scope: "影响面",
  group_appearance: "外观",
  group_appearance_contains: "主题模式 · 强调色 · 密度",
  group_appearance_scope: "仅本机浏览器",
  group_access: "访问",
  group_access_contains: "密码 · 两步验证 · 登录会话",
  group_access_scope: "面板登录与接口调用",
  group_data: "数据",
  group_data_contains: "备份与恢复 · 时间与 DNS · 主机名",
  group_data_scope: "路由配置与运行数据",
  group_network: "网络",
  group_network_contains: "监听与指标 · 自监控 · 运行诊断",
  group_network_scope: "面板自身的可达性",
  settings_all: "具体设置",
  welcome: "欢迎, {username}",
  diagnostics_title: "运行诊断",
  diagnostics_desc:
    "面板进程的内存、各子系统占用与历史曲线，只读；主机 CPU / 内存仍在系统概览。",
  diagnostics_open: "查看面板内存",

  default_enabled: "默认（启用）",
  default_disabled: "默认（禁用）",
  option_enabled: "启用",
  option_disabled: "禁用",
  empty_uses_default: "留空使用默认值，保存后立即生效。",

  save_ui: "保存设置",
  load_failed: "加载配置失败",
  save_success: "保存成功",
  save_failed: "保存失败",
  conflict: "配置冲突，请刷新后重试",

  ...backup,
  ...dns,
  ...lanHostname,
  ...metric,
  ...password,
  ...selfMonitor,
  ...time,
  ...totp,
  ...ui,
};
