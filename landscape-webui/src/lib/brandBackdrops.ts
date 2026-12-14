// 品牌背景图：登录页用的离线位图，随前端一起打包，不依赖外链。
// 选图口径：无文字、无人物、主体不压在中央（登录卡要盖在中间），暗色两张、浅色两张。
import contour from "@/assets/brand/backdrops/bg-contour.webp";
import aurora from "@/assets/brand/backdrops/bg-aurora.webp";
import rings from "@/assets/brand/backdrops/bg-rings.webp";
import wave from "@/assets/brand/backdrops/bg-wave.webp";

export type BrandBackdropId = "contour" | "aurora" | "rings" | "wave";

export interface BrandBackdrop {
  id: BrandBackdropId;
  src: string;
  nameKey: string;
  /** 底图明度：浅色图配浅色登录卡，深色图配浅色卡 + 压暗蒙层 */
  tone: "dark" | "light";
}

export const BRAND_BACKDROPS: BrandBackdrop[] = [
  {
    id: "contour",
    src: contour,
    nameKey: "common.login_bg_brand.contour",
    tone: "dark",
  },
  {
    id: "aurora",
    src: aurora,
    nameKey: "common.login_bg_brand.aurora",
    tone: "dark",
  },
  {
    id: "rings",
    src: rings,
    nameKey: "common.login_bg_brand.rings",
    tone: "dark",
  },
  {
    id: "wave",
    src: wave,
    nameKey: "common.login_bg_brand.wave",
    tone: "light",
  },
];

export function brandBackdrop(id: unknown): BrandBackdrop {
  return BRAND_BACKDROPS.find((x) => x.id === id) ?? BRAND_BACKDROPS[0];
}
