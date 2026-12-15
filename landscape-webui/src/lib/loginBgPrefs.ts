// 登录背景配置：类型、默认值、本地缓存、与后端的同步。
//
// 存后端而不是只放 localStorage：登录页是未鉴权页面，换浏览器、换机器打开
// 都应该看到同一套背景。localStorage 只做首屏缓存——后端万一慢一拍或离线，
// 登录页也能立刻用上次的配置画出来，不会先闪一下默认样式。

import { BRAND_BACKDROPS, type BrandBackdropId } from "@/lib/brandBackdrops";

export type LoginBgMode =
  "brand" | "network" | "constellation" | "aurora" | "grid" | "off";

export interface LoginBgConfig {
  mode: LoginBgMode;
  /** 品牌背景图 id，只在 mode === "brand" 时生效 */
  image: BrandBackdropId;
  /** 纯色背景色，只在 mode === "off" 时生效，#rrggbb */
  color: string;
  /** 元素数量倍率，0.3 ~ 2 */
  density: number;
  /** 运动速度倍率，0 ~ 2（0 = 静止） */
  speed: number;
  /** 连线强度倍率，0 ~ 1.6 */
  lines: number;
  /** 中心辉光强度倍率，0 ~ 2 */
  glow: number;
}

export const LOGIN_BG_MODES: {
  id: LoginBgMode;
  name: string;
  nameKey: string;
  hint: string;
  hintKey: string;
}[] = [
  {
    id: "brand",
    name: "品牌图",
    nameKey: "common.login_bg_mode.brand",
    hint: "使用内置品牌背景图，静止不耗电，中央已留空",
    hintKey: "common.login_bg_hint.brand",
  },
  {
    id: "network",
    name: "网络",
    nameKey: "common.login_bg_mode.network",
    hint: "稀疏的点与近邻连线，最接近原版",
    hintKey: "common.login_bg_hint.network",
  },
  {
    id: "constellation",
    name: "星座",
    nameKey: "common.login_bg_mode.constellation",
    hint: "点更小更多，连线更短，像星空",
    hintKey: "common.login_bg_hint.constellation",
  },
  {
    id: "aurora",
    name: "柔光",
    nameKey: "common.login_bg_mode.aurora",
    hint: "只有几片缓慢漂移的光晕，没有线",
    hintKey: "common.login_bg_hint.aurora",
  },
  {
    id: "grid",
    name: "网格",
    nameKey: "common.login_bg_mode.grid",
    hint: "极淡的等距点阵，缓慢平移",
    hintKey: "common.login_bg_hint.grid",
  },
  {
    id: "off",
    name: "关闭",
    nameKey: "common.login_bg_mode.off",
    hint: "只用纯色背景，不绘制任何元素",
    hintKey: "common.login_bg_hint.off",
  },
];

export const LOGIN_BG_COLORS = [
  "#0b1220",
  "#10233a",
  "#16302b",
  "#31251a",
  "#1f2937",
  "#f2f4f7",
  "#e9eff7",
  "#f4ece8",
] as const;

export const LOGIN_BG_DEFAULT: LoginBgConfig = {
  mode: "network",
  image: "contour",
  color: "#0b1220",
  density: 1,
  speed: 1,
  lines: 1,
  glow: 1,
};

const CACHE_KEY = "landscape.loginBg";

const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));

/** 后端和 localStorage 里的值都可能是旧的/手改的，进渲染前统一收一遍 */
export function normalizeLoginBg(raw: unknown): LoginBgConfig {
  const o = (raw ?? {}) as Record<string, unknown>;
  const mode = LOGIN_BG_MODES.some((m) => m.id === o.mode)
    ? (o.mode as LoginBgMode)
    : LOGIN_BG_DEFAULT.mode;
  const image = BRAND_BACKDROPS.some((x) => x.id === o.image)
    ? (o.image as BrandBackdropId)
    : LOGIN_BG_DEFAULT.image;
  const color =
    typeof o.color === "string" && /^#[0-9a-f]{6}$/i.test(o.color)
      ? o.color.toLowerCase()
      : LOGIN_BG_DEFAULT.color;
  const num = (
    k: "density" | "speed" | "lines" | "glow",
    lo: number,
    hi: number,
  ) => {
    const v = o[k];
    return typeof v === "number" && Number.isFinite(v)
      ? clamp(v, lo, hi)
      : (LOGIN_BG_DEFAULT[k] as number);
  };
  return {
    mode,
    image,
    color,
    density: num("density", 0.3, 2),
    speed: num("speed", 0, 2),
    lines: num("lines", 0, 1.6),
    glow: num("glow", 0, 2),
  };
}

/** 首屏用：同步读本地缓存，读不到就是默认值 */
export function readCachedLoginBg(): LoginBgConfig {
  try {
    return normalizeLoginBg(
      JSON.parse(localStorage.getItem(CACHE_KEY) || "null"),
    );
  } catch {
    return { ...LOGIN_BG_DEFAULT };
  }
}

export function cacheLoginBg(cfg: LoginBgConfig) {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(cfg));
  } catch {
    /* 隐私模式下写不进去，不影响本次渲染 */
  }
}
