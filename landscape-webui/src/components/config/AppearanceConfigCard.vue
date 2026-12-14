<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { usePreferenceStore } from "@/stores/preference";
import { ACCENT_PRESETS } from "@/theme/hig";
import type { HigThemeMode } from "@/stores/preference";

const { t } = useI18n();
const prefStore = usePreferenceStore();
const pref = prefStore as any;

const themeMode = computed<HigThemeMode>(() => pref.themeMode);
const accentId = computed<string>(() => pref.accentId);

const modes = computed<{ id: HigThemeMode; label: string }[]>(() => [
  { id: "light", label: t("common.theme.light") },
  { id: "dark", label: t("common.theme.dark") },
  { id: "system", label: t("common.theme.system") },
]);

const accents = computed(() =>
  ACCENT_PRESETS.map((p) => ({ ...p, label: t(p.labelKey) })),
);
</script>

<template>
  <n-card :title="t('config.appearance_title')">
    <p class="ap-desc">{{ t("config.appearance_desc") }}</p>

    <div class="ap-block">
      <p class="ap-label">{{ t("config.appearance_mode") }}</p>
      <div class="ap-seg" role="group">
        <button
          v-for="m in modes"
          :key="m.id"
          type="button"
          :class="{ on: themeMode === m.id }"
          @click="pref.setThemeMode(m.id)"
        >
          {{ m.label }}
        </button>
      </div>
    </div>

    <div class="ap-block">
      <p class="ap-label">{{ t("config.appearance_accent") }}</p>
      <div class="ap-swatches" role="group">
        <button
          v-for="a in accents"
          :key="a.id"
          type="button"
          class="ap-swatch"
          :class="{ on: accentId === a.id }"
          :aria-label="a.label"
          @click="pref.setAccentId(a.id)"
        >
          <span class="ap-dot" :style="{ background: a.swatch }" />
          <span class="ap-name">{{ a.label }}</span>
        </button>
      </div>
      <p class="ap-hint">{{ t("config.appearance_accent_hint") }}</p>
    </div>
  </n-card>
</template>

<style scoped>
.ap-desc {
  margin: 0 0 4px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
.ap-block {
  margin-top: 14px;
}
.ap-label {
  margin: 0 0 8px;
  font-size: 11px;
  line-height: 13px;
  font-weight: 500;
  color: var(--hig-text2);
}
/* 与顶栏主题面板同一套：24 高、2px 内距、选中铺 tint */
.ap-seg {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 2px;
  padding: 2px;
  border-radius: 8px;
  background: var(--hig-subtle);
  border: 0.5px solid var(--hig-separator);
}
.ap-seg button {
  height: 26px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition:
    background-color 0.15s ease,
    color 0.15s ease;
}
.ap-seg button:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.ap-seg button.on {
  background: var(--hig-card);
  color: var(--hig-accent);
  box-shadow: 0 1px 2px rgba(15, 20, 30, 0.08);
}

.ap-swatches {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
}
.ap-swatch {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 32px;
  padding: 0 9px;
  border: 1px solid var(--hig-separator);
  border-radius: 9px;
  background: var(--hig-card);
  color: var(--hig-text2);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
  transition:
    border-color 0.15s ease,
    background-color 0.15s ease;
}
.ap-swatch:hover {
  background: var(--hig-hover);
  color: var(--hig-text);
}
.ap-swatch.on {
  border-color: var(--hig-accent);
  background: var(--hig-selected);
  color: var(--hig-accent-on-tint);
  font-weight: 600;
}
.ap-dot {
  width: 12px;
  height: 12px;
  flex: none;
  border-radius: 50%;
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.28);
}
.ap-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ap-hint {
  margin: 9px 0 0;
  font-size: 11px;
  line-height: 17px;
  color: var(--hig-text3);
}

@media (max-width: 720px) {
  .ap-swatches {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
