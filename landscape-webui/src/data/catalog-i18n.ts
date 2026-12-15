/**
 * 后端 catalog 的业务文案翻译层（LS-25）。
 *
 * 应用简介、场景名与说明、规则集/修复项名称与描述、探测项 label、字段说明都由后端
 * 以单语（中文）返回，前端没有翻译入口。这里按「稳定 id / key」建一张英文映射表：
 * 命中且当前语言为英文时输出英文，否则原样回退后端文本。
 *
 * 为什么不按中文字符串做键：后端改一个字就失配，且中英混排时无法定位。
 * 键统一用 `域:主体[:限定]`，见各函数注释；新增场景/规则集时漏翻会自然回落中文，
 * 不会崩，也不会显示 key。
 */
import i18n from "@/i18n";

type Field =
  "name" | "desc" | "note" | "symptom" | "label" | "help" | "summary";

const EN: Record<string, Partial<Record<Field, string>>> = {
  // ---- 应用简介（列表卡与详情页共用）----
  "summary:mihomo": {
    summary:
      "Takes over the traffic that needs a proxy. Ostium feeds it in; you only supply an exit.",
  },
  "summary:sing-box": {
    summary:
      "Takes over the traffic that needs a proxy. Ostium feeds it in; you only supply an exit.",
  },
  "summary:tailscale": {
    summary:
      "Connects your devices into one private network — no public IP, no port forwarding.",
  },
  "summary:zerotier": {
    summary:
      "Builds a virtual Layer 2 network across the internet, as if every device sat on the same switch.",
  },

  // ---- 探测项 label（egress 端口随内核不同，按 kind 分开）----
  "probe:egress:mihomo": { label: "Exit reachable (127.0.0.1:7891)" },
  "probe:egress:sing-box": { label: "Exit reachable (127.0.0.1:7892)" },
  "probe:location": { label: "Exit location" },
  "probe:split_cn": { label: "Domestic domains direct" },
  "probe:split_global": { label: "Overseas domains proxied" },
  "probe:login": { label: "Signed in" },
  "probe:peers": { label: "Devices online" },
  "probe:ping": { label: "Reachable peer" },

  // ---- 场景 ----
  "scene:smart": {
    name: "Smart split",
    desc: "Domestic sites and apps connect directly, everything else goes through the proxy. The right pick for most homes.",
  },
  "scene:global": {
    name: "Global proxy",
    desc: "Everything outside your LAN goes through the proxy; only the local network and this device stay direct.",
  },
  "scene:direct": {
    name: "All direct",
    desc: "Nothing is proxied by default — only the rule sets or custom rules you tick will use the proxy.",
  },
  "scene:media": {
    name: "Streaming first",
    desc: "Builds on smart split: Netflix, Disney+, YouTube and similar use a dedicated streaming exit.",
  },
  "scene:ai": {
    name: "AI services first",
    desc: "Builds on smart split: OpenAI, Claude, Gemini and similar always use a dedicated AI exit.",
  },
  "scene:gaming": {
    name: "Low-latency gaming",
    desc: "Builds on smart split: game platforms and voice traffic connect directly to avoid extra hops.",
  },
  "scene:private_access": {
    name: "Reach my own devices",
    desc: "Changes no routes on this machine — it only lets other devices reach it.",
  },
  "scene:allow_global": {
    name: "Use public addresses",
    desc: "Allows public IPv6 addresses and routes from the network; useful for targeted access inside one private network.",
  },
  "scene:allow_default": {
    name: "Route through it",
    desc: "Allows rewriting the default route so all traffic detours — mind bandwidth and loop risks.",
  },
  "scene:share_lan": {
    name: "Share my LAN",
    desc: "Advertises the chosen subnet into your Tailscale network, so you can reach home devices from anywhere.",
  },
  "scene:use_exit": {
    name: "Route through an exit node",
    desc: "Switches this machine's exit to a peer node so all traffic detours — mind the bandwidth.",
  },

  // ---- 能力区块（同名区块在 mihomo / sing-box 共用）----
  "slot:modules": {
    label: "Rule sets",
    desc: "Tick to enable. The default target can be changed.",
  },
  "slot:import": {
    label: "Import config",
    desc: "Upload your own config. System-level settings are overwritten and every change is reported.",
  },
  "slot:fixes": {
    label: "Troubleshooting",
    desc: "Pick a symptom and the rules are added for you — no need to write rules yourself.",
  },
  "slot:custom": {
    label: "Custom rules",
    desc: "Save under a name; tick to enable or disable.",
  },
  "slot:network": {
    label: "Network",
    desc: "Advertise subnets, pick an exit node, SSH login.",
  },
  "probe:daemon": { label: "Daemon running" },
  "probe:networks": { label: "Joined networks" },

  // ---- 必填字段 ----
  "field:subscription": {
    label: "Subscription or node",
    help: "One per line: a subscription URL, or an ss / trojan / vless / hysteria2 node link.",
  },
  "field:auth_key": {
    label: "Auth key",
    help: "Leave it blank and the first enable gives you a login link — open it and confirm.",
  },
  "field:accept_routes": {
    label: "Accept peer subnet routes",
    help: "When on, peer subnets enter this machine's routing table and may clash with your LAN.",
  },
  "field:networks": {
    label: "Network ID",
    help: "One 16-digit hex network ID per line; leave it empty to start the daemon and join later.",
  },

  // ---- 规则集 ----
  "ruleset:ads": {
    name: "Ads & tracking",
    note: "Blocks common ad, analytics and tracking domains. A few apps may show broken images.",
  },
  "ruleset:google": {
    name: "Google services",
    note: "Search, Gmail, Drive and Maps all go through the proxy.",
  },
  "ruleset:telegram": {
    name: "Telegram",
    note: "Messages and media go through the proxy.",
  },
  "ruleset:github": {
    name: "GitHub",
    note: "Code hosting, release downloads and raw content go through the proxy.",
  },
  "ruleset:netflix": {
    name: "Netflix",
    note: "Gets its own exit so it does not compete with normal traffic.",
  },
  "ruleset:disney": {
    name: "Disney+",
    note: "Gets its own exit; pair it with a regional node.",
  },
  "ruleset:youtube": {
    name: "YouTube",
    note: "Video traffic uses the streaming exit.",
  },
  "ruleset:spotify": {
    name: "Spotify",
    note: "Music streaming uses the media exit.",
  },
  "ruleset:openai": {
    name: "OpenAI / ChatGPT",
    note: "Always uses the AI exit, so a mid-session IP change does not sign you out.",
  },
  "ruleset:claude": {
    name: "Claude",
    note: "Always uses the AI exit.",
  },
  "ruleset:apple": {
    name: "Apple services direct",
    note: "App Store, iCloud and system updates connect directly — faster and steadier.",
  },
  "ruleset:microsoft": {
    name: "Microsoft services direct",
    note: "Office and Windows Update connect directly.",
  },
  "ruleset:games": {
    name: "Game platforms direct",
    note: "Steam, Epic and console stores connect directly to cut detour latency.",
  },

  // ---- 问题修复 ----
  "fix:onedrive_sync": {
    name: "OneDrive won't sync",
    symptom: "Stuck on “syncing”, and files keep showing a cloud icon.",
  },
  "fix:apple_update": {
    name: "iOS won't update / App Store spins",
    symptom:
      "The system update hangs at preparing and the store keeps spinning.",
  },
  "fix:wechat_call": {
    name: "WeChat / QQ calls fail",
    symptom:
      "Messages send fine, but voice or video calls won't connect or have no sound.",
  },
  "fix:lan_access": {
    name: "LAN devices unreachable",
    symptom: "NAS, printer or cameras become unreachable once the proxy is on.",
  },
  "fix:game_voice": {
    name: "Game voice drops",
    symptom:
      "The game connects, but voice chat cuts in and out or nobody can be heard.",
  },
  "fix:chatgpt_login": {
    name: "ChatGPT won't sign in",
    symptom:
      "The login page loops on human verification, or says your region is unavailable.",
  },

  // ---- 运行态 ----
  "note:dns": {
    note: "Ostium resolves and logs all DNS traffic; the kernel's built-in DNS is turned off.",
  },
};

function isEn(): boolean {
  return String(i18n.global.locale.value).startsWith("en");
}

function pick(key: string, field: Field, fallback: string): string {
  if (!isEn()) return fallback;
  return EN[key]?.[field] ?? fallback;
}

/** 应用简介：`summary:<kind>` */
export function catSummary(kind: string, fallback: string): string {
  return pick(`summary:${kind}`, "summary", fallback);
}

/** 探测项 label：`probe:<key>`，`egress` 因端口随内核不同另加 kind。 */
export function catProbe(kind: string, key: string, fallback: string): string {
  const keyed = `probe:${key}:${kind}`;
  if (EN[keyed]) return pick(keyed, "label", fallback);
  return pick(`probe:${key}`, "label", fallback);
}

/** 场景名与说明：`scene:<id>` */
export function catScene(
  id: string,
  field: "name" | "desc",
  fallback: string,
): string {
  return pick(`scene:${id}`, field, fallback);
}

/** 能力区块：`slot:<key>` */
export function catSlot(
  key: string,
  field: "label" | "desc",
  fallback: string,
): string {
  return pick(`slot:${key}`, field, fallback);
}

/** 必填字段：`field:<key>` */
export function catField(
  key: string,
  field: "label" | "help",
  fallback: string,
): string {
  return pick(`field:${key}`, field, fallback);
}

/** 规则集：`ruleset:<id>` */
export function catRuleSet(
  id: string,
  field: "name" | "note",
  fallback: string,
): string {
  return pick(`ruleset:${id}`, field, fallback);
}

/** 问题修复：`fix:<id>` */
export function catFix(
  id: string,
  field: "name" | "symptom",
  fallback: string,
): string {
  return pick(`fix:${id}`, field, fallback);
}

/** 运行态里的 DNS 说明 */
export function catDnsNote(fallback: string): string {
  return pick("note:dns", "note", fallback);
}
