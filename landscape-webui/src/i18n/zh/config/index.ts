import backup from "./backup";
import bonding from "./bonding";
import ha from "./ha";
import dns from "./dns";
import history from "./history";
import lanHostname from "./lan_hostname";
import mdnsReflect from "./mdns_reflect";
import metric from "./metric/index";
import observability from "./observability";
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
  group_appearance_contains: "主题 · 强调色 · 登录背景 · 语言与时区",
  group_appearance_scope: "仅本机浏览器",
  appearance_title: "主题与强调色",
  appearance_desc: "明暗只影响本机浏览器；强调色用于按钮、选中态与关键数值。",
  appearance_mode: "主题模式",
  appearance_accent: "强调色",
  appearance_accent_hint:
    "五套预设都按深底白字 / 浅底深字校验过对比度，不用灰色代替主色。",
  accent_blue: "海湾蓝",
  accent_teal: "青碧",
  accent_green: "林绿",
  accent_amber: "琥珀",
  accent_rose: "胭红",
  background_title: "登录背景",
  background_brand_title: "品牌背景图",
  background_desc:
    "只作用于登录页。动态背景会持续绘制，品牌图为静态位图、几乎不耗电。",
  background_brand: "品牌图",
  background_motion: "动态",
  background_off: "纯色",
  background_preview: "在新窗口预览登录页",
  background_color: "纯色颜色",
  background_static_hint:
    "品牌图中央已留空，登录卡不会压在主体上；浅色图适合浅色主题，深色图两套主题都能用。",
  group_access: "访问",
  group_access_contains: "密码 · 两步验证 · 登录会话",
  group_access_scope: "面板登录与接口调用",
  group_data: "数据",
  group_data_contains: "备份与恢复 · 配置版本 · 时间同步 · 主机名",
  group_data_scope: "路由配置与运行数据",
  group_network: "网络",
  group_network_contains:
    "面板端口 · 运行诊断 · DNS 缓存与 DoH · 监听与指标 · 自监控",
  group_network_scope: "面板自身的可达性",
  web_access_title: "面板端口",
  web_access_desc:
    "面板同时监听 HTTP 与 HTTPS；默认 HTTP 80、HTTPS 443。端口只在面板启动时绑定。",
  web_access_http: "HTTP 端口",
  web_access_https: "HTTPS 端口",
  web_access_http_desc: "只用于跳转到 HTTPS",
  web_access_https_desc: "面板实际访问入口",
  web_access_save: "保存端口",
  web_access_restart:
    "端口已保存。重启面板服务后才会切换到新端口；重启前仍使用当前端口。",
  web_access_current: "当前生效",
  web_access_next: "重启后访问",
  web_access_invalid: "端口需为 1-65535 之间的整数",
  web_access_same: "HTTP 与 HTTPS 不能使用同一个端口",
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
  ...bonding,
  ...ha,
  ...dns,
  ...history,
  ...lanHostname,
  ...mdnsReflect,
  ...metric,
  ...observability,
  ...password,
  ...selfMonitor,
  ...time,
  ...totp,
  ...ui,
};
