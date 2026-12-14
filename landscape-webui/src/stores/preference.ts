import { defineStore } from "pinia";
import { ref, watch } from "vue";
import type { LandscapeUiConfig } from "@landscape-router/types/api/schemas";
import {
  get_ui_config,
  get_ui_config_edit,
  update_ui_config,
} from "@/api/sys/config";
import i18n from "@/i18n";
import type { AccentId } from "@/theme/hig";

export type HigThemeMode = "light" | "dark" | "system";
export type { AccentId } from "@/theme/hig";

/** 只存明暗；M3 时代的 scheme 字段读出来直接丢弃（M3 皮肤已下线） */
const THEME_PREF_KEY = "landscape.theme";
const ACCENT_PREF_KEY = "landscape.accent";
const LEGACY_M3_PREF_KEY = "landscape.m3.theme";

function readAccent(): AccentId {
  try {
    const raw = localStorage.getItem(ACCENT_PREF_KEY);
    if (
      raw === "blue" ||
      raw === "teal" ||
      raw === "green" ||
      raw === "amber" ||
      raw === "rose"
    ) {
      return raw;
    }
  } catch {
    /* storage may be unavailable */
  }
  return "blue";
}

function readThemeMode(): HigThemeMode {
  try {
    const raw = JSON.parse(localStorage.getItem(THEME_PREF_KEY) || "{}");
    if (["light", "dark", "system"].includes(raw.mode)) return raw.mode;
    const legacy = JSON.parse(localStorage.getItem(LEGACY_M3_PREF_KEY) || "{}");
    return ["light", "dark", "system"].includes(legacy.mode)
      ? legacy.mode
      : "light";
  } catch {
    return "light";
  }
}

function normalizeLanguage(lang?: string, fallback: string = "zh"): string {
  if (!lang) return fallback;
  if (lang === "zh-CN" || lang.startsWith("zh")) return "zh";
  if (lang === "en-US" || lang.startsWith("en")) return "en";
  return fallback;
}

export const usePreferenceStore = defineStore("preference", () => {
  const language = ref<string | undefined>(undefined);
  const timezone = ref<string | undefined>(undefined);
  const theme = ref<string | undefined>(undefined);
  const expectedHash = ref<string>("");
  const themeMode = ref<HigThemeMode>(readThemeMode());
  const accentId = ref<AccentId>(readAccent());

  async function loadPreference() {
    try {
      const config = await get_ui_config();
      // 使用 i18n 当前语言作为默认值，正规化后不覆盖浏览器设置
      const currentLocale = normalizeLanguage(
        i18n.global.locale.value as string,
      );
      language.value = normalizeLanguage(config.language, currentLocale);
      timezone.value = config.timezone || "Asia/Shanghai";
      theme.value = config.theme || "dark";

      applyPreference();
    } catch (error) {
      console.error("Failed to load generic UI config", error);
    }
  }

  async function loadPreferenceForEdit() {
    const { ui, hash } = await get_ui_config_edit();
    // 使用 i18n 当前语言作为默认值，正规化后不覆盖浏览器设置
    const currentLocale = normalizeLanguage(i18n.global.locale.value as string);
    language.value = normalizeLanguage(ui.language, currentLocale);
    timezone.value = ui.timezone || "Asia/Shanghai";
    theme.value = ui.theme || "dark";
    expectedHash.value = hash;
  }

  function applyPreference() {
    if (language.value) {
      i18n.global.locale.value = language.value as any;
    }
  }

  async function savePreference() {
    const new_ui: LandscapeUiConfig = {
      language: language.value === "zh" ? undefined : language.value,
      timezone: timezone.value === "Asia/Shanghai" ? undefined : timezone.value,
      theme: theme.value === "dark" ? undefined : theme.value,
    };
    await update_ui_config({
      new_ui,
      expected_hash: expectedHash.value,
    });

    // Refresh hash
    const { hash } = await get_ui_config_edit();
    expectedHash.value = hash;
  }

  // Watchers for immediate effect if needed
  watch(language, (newLang) => {
    if (newLang) {
      i18n.global.locale.value = newLang as any;
    }
  });

  function setThemeMode(mode: HigThemeMode) {
    themeMode.value = mode;
    saveThemePref();
  }

  function saveThemePref() {
    try {
      localStorage.setItem(
        THEME_PREF_KEY,
        JSON.stringify({ mode: themeMode.value }),
      );
    } catch {
      /* storage may be unavailable */
    }
  }

  watch(themeMode, saveThemePref);

  function setAccentId(id: AccentId) {
    accentId.value = id;
    try {
      localStorage.setItem(ACCENT_PREF_KEY, id);
    } catch {
      /* storage may be unavailable */
    }
  }

  return {
    language,
    timezone,
    theme,
    themeMode,
    accentId,
    setThemeMode,
    setAccentId,
    expectedHash,
    loadPreference,
    loadPreferenceForEdit,
    savePreference,
  };
});
