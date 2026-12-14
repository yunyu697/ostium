<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useLoginBgStore } from "@/stores/login_bg";
import { LOGIN_BG_MODES, type LoginBgMode } from "@/lib/loginBgPrefs";
import { BRAND_BACKDROPS } from "@/lib/brandBackdrops";

const { t } = useI18n();
const bg = useLoginBgStore();
const cfg = computed(() => bg.cfg);

const modeHint = computed(() => {
  const key = LOGIN_BG_MODES.find((m) => m.id === cfg.value.mode)?.hintKey;
  return key ? t(key) : "";
});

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

    <p class="bd-desc">{{ t("config.background_desc") }}</p>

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

    <template v-if="cfg.mode === 'brand'">
      <div class="bd-grid" role="group">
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
      <p class="bd-hint">{{ t("config.background_static_hint") }}</p>
    </template>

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

    <p v-if="modeHint && cfg.mode !== 'brand'" class="bd-hint">
      {{ modeHint }}
    </p>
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
  color: var(--hig-accent);
  text-decoration: none;
}
.bd-preview:hover {
  text-decoration: underline;
}
.bd-desc {
  margin: 0 0 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.bd-modes {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border-radius: 8px;
  background: var(--hig-subtle);
  border: 0.5px solid var(--hig-separator);
}
.bd-modes button {
  height: 26px;
  padding: 0 14px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 12px;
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
  gap: 10px;
  margin-top: 12px;
}
.bd-tile {
  position: relative;
  display: block;
  padding: 0;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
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
  bottom: 7px;
  padding: 2px 7px;
  border-radius: 6px;
  background: rgba(7, 14, 22, 0.56);
  color: #fff;
  font-size: 11px;
  line-height: 15px;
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
  gap: 6px;
  margin-top: 12px;
}
.bd-chips button {
  height: 26px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: 7px;
  background: var(--hig-card);
  color: var(--hig-text2);
  font: inherit;
  font-size: 11px;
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
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 4px 24px;
  margin-top: 12px;
  max-width: 560px;
}
.bd-slider {
  display: grid;
  grid-template-columns: 44px minmax(0, 1fr) 44px;
  align-items: center;
  gap: 8px;
  height: 26px;
  font-size: 11px;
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
.bd-hint {
  margin: 10px 0 0;
  font-size: 11px;
  line-height: 17px;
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
