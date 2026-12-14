<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { usePreferenceStore } from "@/stores/preference";
import type { HigThemeMode } from "@/stores/preference";
import { useLoginBgStore } from "@/stores/login_bg";
import { LOGIN_BG_MODES, type LoginBgMode } from "@/lib/loginBgPrefs";
import { drawLoginBackdrop, stopLoginBackdrop } from "@/lib/loginBackdrop";
import { brandBackdrop } from "@/lib/brandBackdrops";
import type { IconRole } from "@/icons/lucide.gen";
import AppIcon from "@/components/icons/AppIcon.vue";

const { t } = useI18n();
const pref = usePreferenceStore();
const store = pref as any;
const themeMode = computed<HigThemeMode>(() => store.themeMode);

const bg = useLoginBgStore();
const bgCfg = computed(() => bg.cfg);
const brandPreview = computed(() => brandBackdrop(bgCfg.value.image));
const bgHint = computed(() => {
  const hintKey = LOGIN_BG_MODES.find(
    (m) => m.id === bgCfg.value.mode,
  )?.hintKey;
  return hintKey ? t(hintKey) : "";
});

const modes: { id: HigThemeMode; labelKey: string }[] = [
  { id: "light", labelKey: "common.theme.light" },
  { id: "dark", labelKey: "common.theme.dark" },
  { id: "system", labelKey: "common.theme.system" },
];

/** 触发器显示的是「点下去会切到哪」：暗色给太阳，跟随系统给显示器，其余给月亮。 */
const triggerIcon = computed<IconRole>(() => {
  if (themeMode.value === "dark") return "sun";
  if (themeMode.value === "system") return "monitor";
  return "moon";
});

function setBgMode(id: LoginBgMode) {
  bg.save({ ...bgCfg.value, mode: id });
}

// 拖动时只改本地值，松手（change）才写后端，避免一拖几十次请求
function commitBg() {
  bg.save({ ...bgCfg.value });
}

// ---- 面板里的实时预览 ----------------------------------------------------
// 只在面板打开时跑；打开状态由 popover 的 v-model:show 驱动。
const showPanel = ref(false);
const preview = ref<HTMLCanvasElement | null>(null);

function paintPreview() {
  if (!showPanel.value || !preview.value) return;
  drawLoginBackdrop(preview.value, bgCfg.value);
}

watch(
  () => [
    showPanel.value,
    bgCfg.value.mode,
    bgCfg.value.density,
    bgCfg.value.speed,
    bgCfg.value.lines,
    bgCfg.value.glow,
  ],
  () => {
    if (showPanel.value) requestAnimationFrame(paintPreview);
  },
);

watch(showPanel, (on) => {
  if (!on) stopLoginBackdrop();
});

onBeforeUnmount(() => stopLoginBackdrop());
</script>

<template>
  <n-popover
    v-model:show="showPanel"
    trigger="click"
    placement="bottom-end"
    :show-arrow="false"
    style="padding: 0"
  >
    <template #trigger>
      <n-button
        quaternary
        circle
        class="header-action"
        :title="t('common.theme.title')"
        :aria-label="t('common.theme.title')"
      >
        <template #icon>
          <AppIcon :role="triggerIcon" :size="18" />
        </template>
      </n-button>
    </template>
    <div class="hig-theme-panel">
      <h3>{{ t("common.theme.title") }}</h3>
      <p class="label">{{ t("common.theme.appearance") }}</p>
      <div class="mode-seg">
        <button
          v-for="mode in modes"
          :key="mode.id"
          :class="{ on: themeMode === mode.id }"
          @click="pref.setThemeMode(mode.id)"
        >
          {{ t(mode.labelKey) }}
        </button>
      </div>

      <section class="panel-section">
        <p class="label label-row">
          <span>{{ t("common.theme.login_bg") }}</span>
          <span class="saving" v-if="bg.saving">{{
            t("common.theme.saving")
          }}</span>
        </p>
        <div class="bg-modes">
          <button
            v-for="m in LOGIN_BG_MODES"
            :key="m.id"
            :class="{ on: bgCfg.mode === m.id }"
            @click="setBgMode(m.id)"
          >
            {{ t(m.nameKey) }}
          </button>
        </div>
        <p class="hint">{{ bgHint }}</p>
        <canvas
          v-if="bgCfg.mode !== 'brand'"
          ref="preview"
          class="preview"
          aria-hidden="true"
        ></canvas>
        <img
          v-else
          class="preview"
          :src="brandPreview.src"
          alt=""
          aria-hidden="true"
        />

        <template v-if="bgCfg.mode !== 'off' && bgCfg.mode !== 'brand'">
          <label class="slider-row">
            <span>{{ t("common.theme.density") }}</span>
            <input
              v-model.number="bg.cfg.density"
              type="range"
              min="0.3"
              max="2"
              step="0.1"
              @change="commitBg"
            />
            <em>{{ bgCfg.density.toFixed(1) }}×</em>
          </label>
          <label class="slider-row">
            <span>{{ t("common.theme.speed") }}</span>
            <input
              v-model.number="bg.cfg.speed"
              type="range"
              min="0"
              max="2"
              step="0.1"
              @change="commitBg"
            />
            <em>{{
              bgCfg.speed === 0
                ? t("common.theme.still")
                : bgCfg.speed.toFixed(1) + "×"
            }}</em>
          </label>
          <label class="slider-row">
            <span>{{ t("common.theme.lines") }}</span>
            <input
              v-model.number="bg.cfg.lines"
              type="range"
              min="0"
              max="1.6"
              step="0.1"
              @change="commitBg"
            />
            <em>{{ bgCfg.lines.toFixed(1) }}</em>
          </label>
          <label class="slider-row">
            <span>{{ t("common.theme.glow") }}</span>
            <input
              v-model.number="bg.cfg.glow"
              type="range"
              min="0"
              max="2"
              step="0.1"
              @change="commitBg"
            />
            <em>{{ bgCfg.glow.toFixed(1) }}</em>
          </label>
        </template>
      </section>
    </div>
  </n-popover>
</template>

<style scoped>
/* 数值依据：DPP-1.0 / HIG 合同（面板内控件 24 高、圆角 6、字号 11/13/17、胶囊只用于状态） */
.hig-theme-panel {
  width: 320px;
  padding: 16px;
  color: var(--hig-text);
}
.hig-theme-panel h3 {
  margin: 0 0 12px;
  font-size: 17px;
  line-height: 22px;
  font-weight: 600;
}
/* 两段之间用分隔线断开：外观 ≠ 登录页背景，避免「关闭」被读成关掉面板（AUD-13）。 */
.panel-section {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 0.5px solid var(--hig-separator);
}
.hig-theme-panel .label {
  margin: 14px 0 6px;
  font-size: 11px;
  line-height: 13px;
  font-weight: 500;
  color: var(--hig-text2);
}
.label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.saving {
  font-size: 11px;
  color: var(--hig-text3);
}

.mode-seg {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 2px;
  padding: 2px;
  border-radius: 6px;
  background: var(--hig-subtle);
  border: 0.5px solid var(--hig-separator);
}
.mode-seg button {
  height: 24px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--hig-text2);
  cursor: pointer;
  font-size: 13px;
  font-weight: 500;
  transition:
    background-color 0.15s ease,
    color 0.15s ease;
}
.mode-seg button:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.mode-seg button.on {
  background: var(--hig-selected);
  color: var(--hig-accent);
}

.bg-modes {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.bg-modes button {
  height: 24px;
  padding: 0 8px;
  border: 0.5px solid var(--hig-separator);
  border-radius: 6px;
  background: var(--hig-card);
  color: var(--hig-text2);
  font-size: 11px;
  cursor: pointer;
  transition:
    background-color 0.15s ease,
    color 0.15s ease;
}
.bg-modes button:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.bg-modes button.on {
  background: var(--hig-selected);
  border-color: transparent;
  color: var(--hig-accent);
  font-weight: 500;
}
.hint {
  margin: 8px 0 4px;
  font-size: 11px;
  line-height: 1.45;
  color: var(--hig-text3);
}

.preview {
  display: block;
  width: 100%;
  height: 96px;
  margin: 6px 0 4px;
  border-radius: 7px;
  border: 0.5px solid var(--hig-separator);
  background: var(--hig-subtle);
  object-fit: cover;
}

.slider-row {
  display: grid;
  grid-template-columns: 34px 1fr 44px;
  align-items: center;
  gap: 8px;
  height: 24px;
  font-size: 11px;
  color: var(--hig-text2);
}
.slider-row em {
  font-style: normal;
  text-align: right;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}
.slider-row input[type="range"] {
  -webkit-appearance: none;
  appearance: none;
  width: 100%;
  height: 3px;
  border-radius: 999px;
  background: var(--hig-separator);
  outline: none;
}
.slider-row input[type="range"]::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--hig-accent);
  cursor: pointer;
  border: 0;
}
.slider-row input[type="range"]::-moz-range-thumb {
  width: 14px;
  height: 14px;
  border: 0;
  border-radius: 50%;
  background: var(--hig-accent);
  cursor: pointer;
}
</style>
