import { createApp } from "vue";
import { createPinia } from "pinia";
import piniaPluginPersistedstate from "pinia-plugin-persistedstate";
import axios from "axios";
import router from "./router";
import i18n from "./i18n";

import "vfonts/Lato.css";
import "vfonts/FiraCode.css";

import "./style.css";
import "./styles/v0-tokens.css";
import "./styles/v0-metrics.css";
import "./styles/base.css";
import "./styles/hig.css";
import "./styles/v0-shell.css";
import "./styles/v0-list.css";
import "./styles/v0-tools.css";
import "./styles/v0-form.css";
import "./styles/v0-rail.css";
import "./styles/v0-tabs.css";

import App from "./App.vue";
import { useMessage } from "naive-ui";
import { setAxiosInstance } from "@landscape-router/types/mutator";
import { applyInterceptors } from "./api";

declare global {
  interface Window {
    $message: ReturnType<typeof useMessage>;
  }
}

// Initialize orval's axios instance (no baseURL suffix — orval generates full paths)
const orvalAxios = applyInterceptors(axios.create({ timeout: 30000 }));
setAxiosInstance(orvalAxios);

const pinia = createPinia();
pinia.use(piniaPluginPersistedstate);

createApp(App).use(i18n).use(pinia).use(router).mount("#app");

// PWA：仅在生产环境的 http(s) 页面注册，避免 dev 缓存干扰。
if (
  import.meta.env.PROD &&
  "serviceWorker" in navigator &&
  location.protocol.startsWith("http")
) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {
      /* 离线能力不可用时不影响主流程 */
    });
  });
}
