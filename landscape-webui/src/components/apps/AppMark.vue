<script setup lang="ts">
import { useId } from "vue";
import type { AppKind } from "@/api/apps";

/**
 * 应用标记：按各项目官方识别形状重绘的单色 SVG。
 * 只用 currentColor 取主题主色，不贴彩色品牌位图；
 * 底座仍由外层 34px primary-container 圆底提供，亮/暗与 M3/HIG 都能跟皮肤走。
 */
defineProps<{ kind: AppKind }>();
const maskId = `app-mark-${useId().replace(/:/g, "")}`;
</script>

<template>
  <svg
    v-if="kind === 'mihomo'"
    class="app-mark"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <!-- 官方仓库标识：猫脸 M（双耳、中央下凹，下方保留胡须与鼻尖） -->
    <path fill="currentColor" d="M2.2 5.1 4.7 2.1 7.8 4.4Z" />
    <path fill="currentColor" d="M21.8 5.1 19.3 2.1 16.2 4.4Z" />
    <path
      fill="currentColor"
      d="M2.2 5.1 7.8 4.4 12 9.3 16.2 4.4 21.8 5.1v10.6h-4.2v-5l-2.6 3q-2.9 3-5.8 0l-2.6-3v5H2.2Z"
    />
    <path
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
      d="M1.8 18.1h6M2.7 21l5-1M22.2 18.1h-6M21.3 21l-5-1"
    />
    <path fill="currentColor" d="m10.8 17.3h2.4l-1.2 1.8Z" />
  </svg>

  <svg
    v-else-if="kind === 'sing-box'"
    class="app-mark"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <!-- 官方仓库标识：等距立方体，正/侧/顶三面用一条包装带切口：遮罩保证带子只切在立方体内 -->
    <defs>
      <mask :id="maskId">
        <path fill="#fff" d="M3 7.2 12 2.6l9 4.6-9 4.6Z" />
        <path fill="#fff" d="M3 7.2 12 11.8V21L3 16.4Z" />
        <path fill="#fff" d="M21 7.2 12 11.8V21l9-4.6Z" />
        <path fill="#000" d="M1.8 4.6 20.6 14.5l-1.5 2.9L.3 7.5Z" />
      </mask>
    </defs>
    <g :mask="`url(#${maskId})`" fill="currentColor">
      <path d="M3 7.2 12 2.6l9 4.6-9 4.6Z" />
      <path d="M3 7.2 12 11.8V21L3 16.4Z" />
      <path d="M21 7.2 12 11.8V21l9-4.6Z" />
    </g>
  </svg>

  <svg
    v-else-if="kind === 'zerotier'"
    class="app-mark"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <!-- ZeroTier 官方图标（Media Kit 默认款）的红绘：顶部横杆 + 圆环 + 下伸支杆 -->
    <g transform="translate(-9.317 -9.315) scale(0.23684)">
      <rect x="54" y="52" width="72" height="8" fill="currentColor" />
      <rect x="86" y="52" width="8" height="76" fill="currentColor" />
      <circle
        cx="90"
        cy="92"
        r="16"
        fill="none"
        stroke="currentColor"
        stroke-width="8"
      />
    </g>
  </svg>

  <svg
    v-else-if="kind === 'tailscale'"
    class="app-mark"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <!-- Tailscale 官方品牌资源：九点阵，中行与底中点提亮，组成 T -->
    <g fill="currentColor">
      <circle cx="6" cy="6" r="1.55" opacity=".52" />
      <circle cx="12" cy="6" r="1.55" opacity=".52" />
      <circle cx="18" cy="6" r="1.55" opacity=".52" />
      <circle cx="6" cy="12" r="1.55" />
      <circle cx="12" cy="12" r="1.55" />
      <circle cx="18" cy="12" r="1.55" />
      <circle cx="6" cy="18" r="1.55" opacity=".52" />
      <circle cx="12" cy="18" r="1.55" />
      <circle cx="18" cy="18" r="1.55" opacity=".52" />
    </g>
  </svg>

  <svg v-else class="app-mark" viewBox="0 0 24 24" aria-hidden="true">
    <!-- 未知应用：一个中性的圆点方阵，避免落到某个具体产品的图标上 -->
    <g fill="currentColor">
      <circle cx="6" cy="6" r="1.4" opacity=".4" />
      <circle cx="12" cy="6" r="1.4" opacity=".4" />
      <circle cx="18" cy="6" r="1.4" opacity=".4" />
      <circle cx="6" cy="12" r="1.4" opacity=".4" />
      <circle cx="12" cy="12" r="1.4" />
      <circle cx="18" cy="12" r="1.4" opacity=".4" />
      <circle cx="6" cy="18" r="1.4" opacity=".4" />
      <circle cx="12" cy="18" r="1.4" opacity=".4" />
      <circle cx="18" cy="18" r="1.4" opacity=".4" />
    </g>
  </svg>
</template>

<style scoped>
.app-mark {
  width: 21px;
  height: 21px;
  display: block;
}
</style>
