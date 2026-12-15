import type { AppKind } from "@/api/apps";

/**
 * 应用能力表：界面按「能力」分叉，不按 kind 写 if。
 *
 * mihomo 与 sing-box 共用同一份 profile 模型（`landscape-apps/src/singbox.rs`
 * 头注释），所以设置/规则/配置文件三页是同一套交互；差异只体现在这里列出的
 * 能力位上，新增差异先加字段再改 UI。
 */
export type AppCapabilities = {
  /** 代理类应用：有接入源、规则、配置产物的概念 */
  proxy: boolean;
  /** 组网类应用：页签是「连接 / 网络 / 对端」，不是代理那五页 */
  mesh: "tailscale" | "zerotier" | null;
  /** 有真正的 TUN 网卡开关（sing-box 可选 landscape-tun2 作为备出口） */
  tun: boolean;
  /** 支持 Clash 订阅链接直读（sing-box 只收节点链接或导入 JSON） */
  clashSubscription: boolean;
  /** 有运行态观测页（mihomo 走 external-controller；sing-box 走 clash_api） */
  insight: boolean;
  /** 配置产物扩展名 */
  configExt: "yaml" | "json";
};

const MIHOMO: AppCapabilities = {
  proxy: true,
  mesh: null,
  tun: true,
  clashSubscription: true,
  insight: true,
  configExt: "yaml",
};

const SING_BOX: AppCapabilities = {
  proxy: true,
  mesh: null,
  tun: true,
  clashSubscription: false,
  insight: true,
  configExt: "json",
};

const TAILSCALE: AppCapabilities = {
  proxy: false,
  mesh: "tailscale",
  tun: false,
  clashSubscription: false,
  insight: false,
  configExt: "json",
};

const ZEROTIER: AppCapabilities = {
  proxy: false,
  mesh: "zerotier",
  tun: false,
  clashSubscription: false,
  insight: false,
  configExt: "json",
};

/** 未知 kind 不给任何能力，避免被当成 mihomo 渲染出错误页面。 */
const UNKNOWN: AppCapabilities = {
  proxy: false,
  mesh: null,
  tun: false,
  clashSubscription: false,
  insight: false,
  configExt: "json",
};

export function capabilitiesOf(kind: AppKind | string): AppCapabilities {
  if (kind === "mihomo") return MIHOMO;
  if (kind === "sing-box") return SING_BOX;
  if (kind === "tailscale") return TAILSCALE;
  if (kind === "zerotier") return ZEROTIER;
  return UNKNOWN;
}
