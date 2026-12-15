<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useLoginBgStore } from "@/stores/login_bg";
import {
  LOGIN_BG_COLORS,
  LOGIN_BG_MODES,
  type LoginBgMode,
} from "@/lib/loginBgPrefs";
import { BRAND_BACKDROPS } from "@/lib/brandBackdrops";

const { t } = useI18n();
const bg = useLoginBgStore();
const cfg = computed(() => bg.cfg);

const motionModes = computed(() =>
  LOGIN_BG_MODES.filter((m) => m.id !== "off" && m.id !== "brand").map((m) => ({
    ...m,
    label: t(m.nameKey),
  })),
);

const brands = computed(() =>
  BRAND_BACKDROPS.map((b) => ({ ...b, label: t(b.nameKey) })),
);

function setMode(mode: LoginBgMode) {
  bg.save({ ...cfg.value, mode });
}

function pickBrand(id: (typeof BRAND_BACKDROPS)[number]["id"]) {
  bg.save({ ...cfg.value, mode: "brand", image: id });
}

function setColor(color: string) {
  bg.save({ ...cfg.value, mode: "off", color: color.toLowerCase() });
}

function onCustomColor(event: Event) {
  setColor((event.target as HTMLInputElement).value);
}

// 拖动只改本地值，松手（change）再写后端，避免一拖几十次请求
function commit() {
  bg.save({ ...cfg.value });
}
</script>

<template>
  <n-card :title="t('config.background_title')">
    <template #header-extra>
      <span v-if="bg.saving" class="bd-saving">{{
        t("common.theme.saving")
      }}</span>
      <a class="bd-preview" href="/login" target="_blank" rel="noopener">
        {{ t("config.background_preview") }}
      </a>
    </template>

    <div class="bd-modes" role="group">
      <button
        type="button"
        :class="{ on: cfg.mode === 'brand' }"
        @click="setMode('brand')"
      >
        {{ t("config.background_brand") }}
      </button>
      <button
        type="button"
        :class="{ on: cfg.mode !== 'brand' && cfg.mode !== 'off' }"
        @click="setMode('network')"
      >
        {{ t("config.background_motion") }}
      </button>
      <button
        type="button"
        :class="{ on: cfg.mode === 'off' }"
        @click="setMode('off')"
      >
        {{ t("config.background_off") }}
      </button>
    </div>

    <div v-if="cfg.mode === 'brand'" class="bd-grid" role="group">
      <button
        v-for="b in brands"
        :key="b.id"
        type="button"
        class="bd-tile"
        :class="{ on: cfg.image === b.id }"
        :aria-label="b.label"
        @click="pickBrand(b.id)"
      >
        <img :src="b.src" alt="" />
        <span class="bd-tile__name">{{ b.label }}</span>
      </button>
    </div>

    <template v-else-if="cfg.mode !== 'off'">
      <div class="bd-chips" role="group">
        <button
          v-for="m in motionModes"
          :key="m.id"
          type="button"
          :class="{ on: cfg.mode === m.id }"
          @click="setMode(m.id)"
        >
          {{ m.label }}
        </button>
      </div>

      <div class="bd-sliders">
        <label class="bd-slider">
          <span>{{ t("common.theme.density") }}</span>
          <input
            v-model.number="bg.cfg.density"
            type="range"
            min="0.3"
            max="2"
            step="0.1"
            @change="commit"
          />
          <em>{{ cfg.density.toFixed(1) }}×</em>
        </label>
        <label class="bd-slider">
          <span>{{ t("common.theme.speed") }}</span>
          <input
            v-model.number="bg.cfg.speed"
            type="range"
            min="0"
            max="2"
            step="0.1"
            @change="commit"
          />
          <em>{{
            cfg.speed === 0
              ? t("common.theme.still")
              : cfg.speed.toFixed(1) + "×"
          }}</em>
        </label>
        <label class="bd-slider">
          <span>{{ t("common.theme.lines") }}</span>
          <input
            v-model.number="bg.cfg.lines"
            type="range"
            min="0"
            max="1.6"
            step="0.1"
            @change="commit"
          />
          <em>{{ cfg.lines.toFixed(1) }}</em>
        </label>
        <label class="bd-slider">
          <span>{{ t("common.theme.glow") }}</span>
          <input
            v-model.number="bg.cfg.glow"
            type="range"
            min="0"
            max="2"
            step="0.1"
            @change="commit"
          />
          <em>{{ cfg.glow.toFixed(1) }}</em>
        </label>
      </div>
    </template>

    <div v-else class="bd-solid">
      <div class="bd-colors" role="group">
        <button
          v-for="c in LOGIN_BG_COLORS"
          :key="c"
          type="button"
          class="bd-color"
          :class="{ on: cfg.color === c }"
          :style="{ background: c }"
          :aria-label="c"
          :title="c"
          @click="setColor(c)"
        />
      </div>
      <label class="bd-custom">
        <span>{{ t("config.background_color") }}</span>
        <input
          type="color"
          :value="cfg.color"
          :aria-label="t('config.background_color')"
          @change="onCustomColor"
        />
        <code>{{ cfg.color }}</code>
      </label>
    </div>
  </n-card>
</template>

<style scoped>
.bd-saving {
  margin-right: 12px;
  font-size: 11px;
  color: var(--hig-text3);
}
.bd-preview {
  font-size: 12px;
  line-height: 32px;
  color: var(--hig-accent);
  text-decoration: none;
}
.bd-preview:hover {
  text-decoration: underline;
}

/* 外壳与页面页签、主题模式完全同档：26 内项、8 圆角、10 外壳。 */
.bd-modes {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border-radius: var(--hig-r-ctl);
  background: var(--hig-subtle);
  border: 1px solid var(--hig-separator);
}
.bd-modes button {
  height: 28px;
  padding: 0 12px;
  border: 0;
  border-radius: var(--hig-r-8);
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
}
.bd-modes button:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.bd-modes button.on {
  background: var(--hig-card);
  color: var(--hig-accent);
  box-shadow: 0 1px 2px rgba(15, 20, 30, 0.08);
}

.bd-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
  margin-top: 16px;
}
.bd-tile {
  position: relative;
  display: block;
  padding: 0;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  overflow: hidden;
  background: var(--hig-subtle);
  cursor: pointer;
}
.bd-tile img {
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  object-fit: cover;
}
.bd-tile__name {
  position: absolute;
  left: 8px;
  bottom: 8px;
  padding: 2px 8px;
  border-radius: 6px;
  background: rgba(7, 14, 22, 0.56);
  color: #fff;
  font-size: 11px;
  line-height: 16px;
  backdrop-filter: blur(6px);
}
.bd-tile.on {
  border-color: var(--hig-accent);
  box-shadow: 0 0 0 2px var(--hig-selected);
}
.bd-tile:hover {
  border-color: var(--hig-accent);
}

.bd-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 16px;
}
.bd-chips button {
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-8);
  background: var(--hig-card);
  color: var(--hig-text2);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}
.bd-chips button:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.bd-chips button.on {
  border-color: transparent;
  background: var(--hig-selected);
  color: var(--hig-accent-on-tint);
  font-weight: 600;
}

.bd-sliders {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 8px 24px;
  margin-top: 16px;
}
.bd-slider {
  display: grid;
  grid-template-columns: 44px minmax(0, 1fr) 44px;
  align-items: center;
  gap: 8px;
  height: 32px;
  font-size: 12px;
  color: var(--hig-text2);
}
.bd-slider em {
  font-style: normal;
  text-align: right;
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
}
.bd-slider input[type="range"] {
  -webkit-appearance: none;
  appearance: none;
  width: 100%;
  height: 3px;
  border-radius: 999px;
  background: var(--hig-separator);
  outline: none;
}
.bd-slider input[type="range"]::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  width: 14px;
  height: 14px;
  border: 0;
  border-radius: 50%;
  background: var(--hig-accent);
  cursor: pointer;
}
.bd-slider input[type="range"]::-moz-range-thumb {
  width: 14px;
  height: 14px;
  border: 0;
  border-radius: 50%;
  background: var(--hig-accent);
  cursor: pointer;
}

.bd-solid {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 16px 24px;
  margin-top: 16px;
}
.bd-colors {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}
.bd-color {
  width: 32px;
  height: 32px;
  padding: 0;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  cursor: pointer;
}
.bd-color:hover {
  border-color: var(--hig-accent);
}
.bd-color.on {
  border-color: var(--hig-accent);
  box-shadow: 0 0 0 2px var(--hig-selected);
}
.bd-custom {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  font-size: 12px;
  color: var(--hig-text2);
}
.bd-custom input[type="color"] {
  width: 32px;
  height: 32px;
  padding: 0;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  cursor: pointer;
}
.bd-custom code {
  font-family: var(--hig-font-mono);
  font-size: 12px;
  color: var(--hig-text3);
}

@media (max-width: 900px) {
  .bd-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .bd-sliders {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
