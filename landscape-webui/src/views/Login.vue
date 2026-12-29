<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import { do_login } from "@/api/auth";
import type { LoginInfo } from "@landscape-router/types/api/schemas";
import { useRouter } from "vue-router";
import { useMessage } from "naive-ui";
import CopyRight from "@/components/CopyRight.vue";
import OstiumMark from "@/components/brand/OstiumMark.vue";
import wordmarkRaw from "@/assets/brand/ostium-wordmark.svg?raw";
import { LANDSCAPE_TOKEN_KEY } from "@/lib/common";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useI18n } from "vue-i18n";
import { api_error_text } from "@/lib/error_text";
import { useLoginBgStore } from "@/stores/login_bg";
import { brandBackdrop } from "@/lib/brandBackdrops";
import { drawLoginBackdrop, stopLoginBackdrop } from "@/lib/loginBackdrop";

const { t } = useI18n();
const login_info = ref<LoginInfo>({ username: "", password: "" });

// 副行只写「你在哪台设备上登录」：面板自己的地址，取当前站点 host，不调接口。
const panelHost = window.location.host;
const version = __APP_VERSION__;

// 内联字标：原先是 <img src="*.svg">，生产环境按需请求时偶发破图（alt 变成
// 一个小方块 + 「Ostium」）。字体字标直接随组件进来，不依赖运行时资源路径，
// 也让深色主题能跟着 currentColor 走，不再用 filter 反色。
const wordmarkSvg = wordmarkRaw.replace(
  /fill="#[0-9A-Fa-f]{6}"/g,
  'fill="currentColor"',
);

// 两步验证：密码通过后如果开了 2FA，后端只给一个 5 分钟有效的 challenge，不带 token。
const step = ref<"password" | "totp">("password");
const challenge = ref("");
const code = ref("");
const pending = ref(false);
const showPassword = ref(false);
const showLostHelp = ref(false);

// ---- 登录背景：动态样式走 canvas，品牌图走位图 ---------------------------
const loginBg = useLoginBgStore();
const bgCfg = computed(() => loginBg.cfg);
const bgCanvas = ref<HTMLCanvasElement | null>(null);
const brandBg = computed(() => brandBackdrop(bgCfg.value.image));
const useBrandBg = computed(() => bgCfg.value.mode === "brand");
const useCanvas = computed(
  () => bgCfg.value.mode !== "brand" && bgCfg.value.mode !== "off",
);
const loginPageStyle = computed(() =>
  bgCfg.value.mode === "off" ? { background: bgCfg.value.color } : undefined,
);

function paintBackdrop() {
  if (!useCanvas.value || !bgCanvas.value) return;
  drawLoginBackdrop(bgCanvas.value, bgCfg.value);
}

onMounted(async () => {
  await loginBg.load();
  await nextTick();
  paintBackdrop();
});

watch(
  () => [
    bgCfg.value.mode,
    bgCfg.value.density,
    bgCfg.value.speed,
    bgCfg.value.lines,
    bgCfg.value.glow,
    bgCfg.value.image,
  ],
  async () => {
    await nextTick();
    paintBackdrop();
  },
);

onBeforeUnmount(() => stopLoginBackdrop());

const router = useRouter();
const frontEndStore = useFrontEndStore();
const message = useMessage();

const codeRef = ref<HTMLInputElement | null>(null);

watch(step, async (value) => {
  if (value === "totp") {
    await nextTick();
    codeRef.value?.focus();
  }
});

function error_text(e: any): string {
  return api_error_text(e, t("config.totp_login_failed"));
}

async function enter(token: string) {
  localStorage.setItem(LANDSCAPE_TOKEN_KEY, token);
  frontEndStore.INSERT_USERNAME(login_info.value.username);
  let redirect = (history.state?.redirect as string) || "/";
  if (redirect === "/login") {
    redirect = "/";
  }
  router.push({
    path: redirect,
  });
  message.success(t("config.welcome", { username: login_info.value.username }));
}

/** 第一步：账号密码。开了 2FA 时后端不回 token，只回一个 5 分钟的 challenge。 */
async function login() {
  if (pending.value) return;
  pending.value = true;
  localStorage.removeItem(LANDSCAPE_TOKEN_KEY);
  try {
    const result = await do_login({
      username: login_info.value.username,
      password: login_info.value.password,
    });
    if (result?.need_totp) {
      step.value = "totp";
      challenge.value = result.challenge ?? "";
      code.value = "";
      return;
    }
    if (result?.success && result.token) {
      await enter(result.token);
    } else {
      message.error(t("config.totp_login_failed"));
    }
  } catch (e: any) {
    message.error(error_text(e));
  } finally {
    pending.value = false;
  }
}

/** 第二步：challenge + 动态码（或一张恢复码）。 */
async function verify() {
  const value = code.value.trim();
  if (!value || pending.value) return;
  pending.value = true;
  try {
    const result = await do_login({
      username: login_info.value.username,
      password: "",
      challenge: challenge.value,
      code: value,
    });
    if (result?.success && result.token) {
      await enter(result.token);
    } else {
      message.error(t("config.totp_login_failed"));
      code.value = "";
    }
  } catch (e: any) {
    message.error(error_text(e));
    code.value = "";
    // challenge 过期就只能从密码重新来一遍
    if (e?.error_id === "auth.invalid_token") {
      step.value = "password";
      challenge.value = "";
    }
  } finally {
    pending.value = false;
  }
}

function back_to_password() {
  step.value = "password";
  challenge.value = "";
  code.value = "";
  showLostHelp.value = false;
}
</script>

<template>
  <div
    class="login-page"
    :class="{ 'login-page--brand-dark': useBrandBg && brandBg.tone === 'dark' }"
    :style="loginPageStyle"
  >
    <div
      v-if="bgCfg.mode !== 'off'"
      class="login-bg"
      :class="{ 'login-bg--brand': useBrandBg }"
      aria-hidden="true"
    >
      <canvas v-if="useCanvas" ref="bgCanvas" class="login-bg__canvas" />
      <img
        v-else-if="useBrandBg"
        class="login-bg__img"
        :src="brandBg.src"
        alt=""
      />
    </div>

    <div class="login-shell">
      <div class="ax-card" :data-step="step">
        <div class="ax-brand">
          <div class="ax-mark"><OstiumMark /></div>
          <div class="ax-brandtext">
            <div class="ax-wordmark" aria-hidden="true" v-html="wordmarkSvg" />
            <span class="ax-sub"
              >{{ panelHost }} · {{ t("common.login_gateway_tag") }}</span
            >
          </div>
        </div>

        <div class="ax-head">
          <h1 class="ax-title-sr">
            {{
              step === "password"
                ? t("common.login")
                : t("config.totp_login_title")
            }}
          </h1>
          <p v-if="step === 'totp'" class="ax-step">
            {{ t("config.totp_login_title") }}
          </p>
          <p v-if="step === 'totp'" class="ax-step-hint">
            {{ t("config.totp_login_hint") }}
          </p>
          <div v-if="step === 'totp'" class="ax-accountline">
            <span>{{
              t("common.login_account_verified", {
                username: login_info.username,
              })
            }}</span>
          </div>
        </div>

        <form
          v-if="step === 'password'"
          class="ax-form"
          @submit.prevent="login"
        >
          <div class="ax-field">
            <label for="login-user">{{
              t("common.login_admin_username")
            }}</label>
            <input
              id="login-user"
              v-model="login_info.username"
              class="ax-input"
              type="text"
              autocomplete="username"
              :placeholder="t('common.login_username_placeholder')"
            />
          </div>

          <div class="ax-field">
            <label for="login-pass">{{ t("common.password") }}</label>
            <div class="ax-inputwrap">
              <input
                id="login-pass"
                v-model="login_info.password"
                class="ax-input has-action"
                :type="showPassword ? 'text' : 'password'"
                autocomplete="current-password"
                :placeholder="t('common.password')"
              />
              <button
                type="button"
                class="ax-eye"
                :aria-label="
                  showPassword
                    ? t('common.hide_password')
                    : t('common.show_password')
                "
                :title="
                  showPassword
                    ? t('common.hide_password')
                    : t('common.show_password')
                "
                @click="showPassword = !showPassword"
              >
                {{
                  showPassword
                    ? t("common.hide_password")
                    : t("common.show_password")
                }}
              </button>
            </div>
          </div>

          <button class="ax-primary" type="submit" :disabled="pending">
            <span v-if="pending" class="ax-spinner" aria-hidden="true"></span>
            <span>{{ t("common.login") }}</span>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12h14M13 6l6 6-6 6" />
            </svg>
          </button>
        </form>

        <form v-else class="ax-form" @submit.prevent="verify">
          <div class="ax-field">
            <label for="login-code">{{ t("config.totp_code") }}</label>
            <input
              id="login-code"
              ref="codeRef"
              v-model="code"
              class="ax-input ax-totp"
              inputmode="numeric"
              autocomplete="one-time-code"
              maxlength="9"
              :placeholder="t('config.totp_code_placeholder')"
              :aria-label="t('config.totp_code')"
            />
            <p class="ax-hint">{{ t("common.login_code_hint") }}</p>
          </div>

          <button
            class="ax-primary"
            type="submit"
            :disabled="pending || !code.trim()"
          >
            <span v-if="pending" class="ax-spinner" aria-hidden="true"></span>
            <span>{{ t("common.login_verify_enter") }}</span>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12h14M13 6l6 6-6 6" />
            </svg>
          </button>

          <button
            type="button"
            class="ax-text"
            :disabled="pending"
            @click="back_to_password"
          >
            {{ t("common.login_back_password") }}
          </button>

          <button
            type="button"
            class="ax-lost-entry"
            :aria-expanded="showLostHelp"
            aria-controls="totp-lost-help"
            @click="showLostHelp = !showLostHelp"
          >
            {{ t("config.totp_lost_title") }}
          </button>

          <n-collapse-transition :show="showLostHelp">
            <div id="totp-lost-help" class="ax-lost">
              <p>{{ t("config.totp_lost_desc") }}</p>
              <code>rm -f /root/.ostium/totp.json</code>
              <p>{{ t("config.totp_lost_after") }}</p>
            </div>
          </n-collapse-transition>
        </form>

        <div v-if="step === 'password'" class="ax-note">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="4" y="10" width="16" height="10" rx="2" />
            <path d="M8 10V7a4 4 0 0 1 8 0v3" />
          </svg>
          <span>{{ t("common.login_secure_note") }}</span>
        </div>

        <div class="ax-foot">v{{ version }}</div>
      </div>

      <footer class="login-foot">
        <CopyRight></CopyRight>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.login-page {
  position: absolute;
  inset: 0;
  min-height: 100%;
  overflow-y: auto;
  background:
    radial-gradient(
      620px 420px at 78% 8%,
      color-mix(in srgb, var(--hig-accent) 12%, transparent),
      transparent 70%
    ),
    radial-gradient(
      560px 400px at 12% 96%,
      color-mix(in srgb, var(--hig-text) 5.5%, transparent),
      transparent 72%
    ),
    var(--hig-canvas);
  color: var(--hig-text);
}

/* 背景层固定在视口上，页面滚动时图不跟着卡片走。 */
.login-bg {
  position: fixed;
  inset: 0;
  z-index: 0;
  overflow: hidden;
  pointer-events: none;
}
.login-bg__canvas,
.login-bg__img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
/* 品牌图叠一层画布色：浅色主题把深图压成雾面，暗色主题把图压暗，
   保证居中的登录卡与品牌字在两套主题下都够对比。 */
.login-bg--brand::after {
  content: "";
  position: absolute;
  inset: 0;
  background: color-mix(in srgb, var(--hig-canvas) 58%, transparent);
}
/* 深色品牌图在浅色主题下保留更多原图，品牌字反过来用白字，
   比把深图洗成灰色更干净，也不会让白卡失焦。 */
.login-page--brand-dark .login-bg--brand::after {
  background: color-mix(in srgb, var(--hig-canvas) 30%, transparent);
}
.login-page--brand-dark .login-foot {
  color: #f4f7fb;
}
:global(html[data-theme="dark"])
  .login-page--brand-dark
  .login-bg--brand::after {
  background: color-mix(in srgb, var(--hig-canvas) 56%, transparent);
}
.login-bg--brand .login-bg__img {
  transform: scale(1.02);
}

.login-shell {
  position: relative;
  z-index: 1;
  box-sizing: border-box;
  min-height: 100vh;
  padding: 120px 20px 24px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-start;
  gap: 18px;
}

/* 品牌块进卡内：稿 `#f-t8` 的登录 460 卡头是「26px 主色方块 + Ostium 19/700 + 副行」 */
.ax-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--hig-text);
}
.ax-mark {
  width: 26px;
  height: 26px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 6px;
  background: var(--hig-accent);
  color: #fff;
}
.ax-mark :deep(.ostium-mark) {
  width: 20px;
  height: 20px;
}
.ax-brandtext {
  display: flex;
  flex-direction: column;
  gap: 2px;
  justify-content: center;
}
.ax-wordmark {
  display: block;
  width: auto;
  height: 19px;
  color: var(--hig-text);
}
.ax-wordmark :deep(svg) {
  display: block;
  width: auto;
  height: 19px;
}
.ax-sub {
  font-size: 11.5px;
  line-height: 16px;
  color: #98a1ad;
}

.ax-card {
  box-sizing: border-box;
  width: min(460px, calc(100vw - 40px));
  padding: 30px;
  border-radius: 18px;
  border: 1px solid color-mix(in srgb, var(--hig-text) 6%, transparent);
  background: var(--hig-card);
  box-shadow: 6px 6px 54px rgba(0, 0, 0, 0.05);
}
html[data-theme="dark"] .ax-card {
  border-color: var(--hig-separator);
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.32);
}

/* 密码步不印页内标题（品牌块就是标题），h1 只留给读屏 */
.ax-title-sr {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
  border: 0;
}
.ax-step {
  margin: 0;
  font-size: 17px;
  line-height: 24px;
  font-weight: 650;
  color: var(--hig-text);
}
.ax-step-hint {
  margin: 6px 0 0;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ax-head p {
  margin: 8px 0 0;
  font-size: 14px;
  line-height: 22px;
  color: var(--hig-text2);
}
.ax-head .ax-step {
  margin: 0;
}
.ax-head .ax-step-hint {
  margin: 6px 0 0;
}
.ax-accountline {
  margin-top: 10px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.ax-form {
  margin-top: 28px;
  display: flex;
  flex-direction: column;
  gap: 18px;
}
.ax-field {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.ax-field label {
  font-size: 14px;
  line-height: 18px;
  font-weight: 600;
  color: var(--hig-text);
}
.ax-hint {
  margin: 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.ax-inputwrap {
  position: relative;
  display: flex;
  align-items: center;
}
.ax-input {
  box-sizing: border-box;
  width: 100%;
  height: 46px;
  padding: 0 14px;
  border: 1px solid var(--hig-text3);
  border-radius: 10px;
  background: var(--hig-card);
  color: var(--hig-text);
  font: inherit;
  font-size: 15px;
  line-height: 20px;
  outline: none;
  transition:
    border-color 180ms cubic-bezier(0.2, 0, 0.2, 1),
    box-shadow 180ms cubic-bezier(0.2, 0, 0.2, 1);
}
.ax-input::placeholder {
  color: var(--hig-text3);
}
.ax-input:hover {
  border-color: var(--hig-text2);
}
.ax-input:focus {
  border-color: var(--hig-accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--hig-accent) 36%, transparent);
}
.ax-input.has-action {
  padding-right: 64px;
}
/* 稿 `#f-t8`：密码框右侧是「显示」文字链，不是眼睛图标按钮 */
.ax-eye {
  position: absolute;
  right: 10px;
  top: 0;
  bottom: 0;
  display: inline-flex;
  align-items: center;
  border: 0;
  border-radius: 6px;
  padding: 0 2px;
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 11.5px;
  line-height: 16px;
  cursor: pointer;
}
.ax-eye:hover {
  color: var(--hig-text);
}
.ax-eye:focus-visible {
  outline: 2px solid var(--hig-accent);
  outline-offset: 1px;
}

.ax-totp {
  height: 54px;
  text-align: center;
  font-size: 22px;
  line-height: 26px;
  font-weight: 600;
  letter-spacing: 0.28em;
  padding: 0 18px 0 calc(18px + 0.28em);
  font-variant-numeric: tabular-nums;
}

.ax-primary {
  box-sizing: border-box;
  width: 100%;
  height: 46px;
  border: 0;
  border-radius: 10px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  background: var(--hig-accent);
  color: var(--hig-on-accent, #fff);
  font: inherit;
  font-size: 15px;
  line-height: 20px;
  font-weight: 700;
  letter-spacing: 0.1px;
  cursor: pointer;
  transition:
    background 180ms cubic-bezier(0.2, 0, 0.2, 1),
    transform 80ms ease,
    box-shadow 180ms cubic-bezier(0.2, 0, 0.2, 1);
  box-shadow: 0 6px 18px color-mix(in srgb, var(--hig-accent) 18%, transparent);
}
.ax-primary:hover:not(:disabled) {
  background: var(--hig-accent-hover);
}
.ax-primary:active:not(:disabled) {
  background: var(--hig-accent-pressed);
  transform: translateY(1px);
}
.ax-primary:focus-visible {
  outline: 0;
  box-shadow:
    0 0 0 3px color-mix(in srgb, var(--hig-accent) 36%, transparent),
    0 6px 18px color-mix(in srgb, var(--hig-accent) 18%, transparent);
}
.ax-primary:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}
.ax-primary svg {
  width: 16px;
  height: 16px;
  stroke: currentColor;
  fill: none;
  stroke-width: 1.8;
}

.ax-spinner {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  border: 2px solid color-mix(in srgb, currentColor 40%, transparent);
  border-top-color: currentColor;
  animation: ax-spin 700ms linear infinite;
}
@keyframes ax-spin {
  to {
    transform: rotate(360deg);
  }
}

.ax-text {
  align-self: center;
  border: 0;
  border-radius: 6px;
  padding: 6px 2px;
  background: none;
  color: var(--hig-text2);
  font: inherit;
  font-size: 13px;
  line-height: 18px;
  font-weight: 600;
  cursor: pointer;
}
.ax-text:hover {
  color: var(--hig-accent);
}
.ax-text:focus-visible {
  outline: 2px solid var(--hig-accent);
  outline-offset: 2px;
}

.ax-lost-entry {
  align-self: flex-start;
  border: 0;
  padding: 0;
  background: none;
  color: var(--hig-text3);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  font-weight: 600;
  text-decoration: underline;
  text-underline-offset: 3px;
  cursor: pointer;
}
.ax-lost-entry:hover {
  color: var(--hig-text2);
}

.ax-lost {
  margin-top: 2px;
  padding: 12px 13px;
  border-radius: 10px;
  border: 1px solid var(--hig-separator);
  background: var(--hig-subtle);
}
.ax-lost p {
  margin: 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
}
.ax-lost p + p {
  margin-top: 6px;
}
.ax-lost code {
  display: block;
  margin: 7px 0;
  padding: 8px 9px;
  border: 1px solid var(--hig-separator);
  border-radius: 7px;
  background: var(--hig-card);
  color: var(--hig-text);
  font-family: var(--m3-font-mono, ui-monospace, monospace);
  font-size: 11px;
  line-height: 16px;
  white-space: nowrap;
  overflow: auto;
  user-select: all;
}

.ax-note {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 14px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}
.ax-note svg {
  width: 13px;
  height: 13px;
  flex: none;
  stroke: currentColor;
  fill: none;
  stroke-width: 1.8;
}

/* 稿 `#f-t8` 卡底页脚只留版本：设备名/在线天数要登录态接口，未登录取不到，判死不接假件 */
.ax-foot {
  margin-top: 18px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
  font-family: var(--m3-font-mono, ui-monospace, monospace);
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

.login-foot {
  font-size: 11px;
  color: var(--hig-text3);
}
.login-foot :deep(.n-button) {
  color: var(--hig-text3) !important;
  font-size: 11px !important;
}
.login-foot :deep(.n-button:hover) {
  color: var(--hig-accent) !important;
}

@media (max-width: 560px) {
  .login-shell {
    gap: 14px;
    padding: 40px 16px 20px;
  }
  .ax-card {
    width: calc(100vw - 32px);
    padding: 24px 20px 22px;
  }
  .ax-head p {
    font-size: 13px;
  }
}
</style>
