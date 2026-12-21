// envelope: bare —— 对应 `landscape-webserver/src/prefs.rs`，全部 `Json(...)` 直返裸体
// （`{cards}` / `{login_bg}`）。后端若改回 `LandscapeApiResp::success`，删掉本行并解包。
import axios from "axios";
import { applyInterceptors } from "@/api";
import type { LoginBgConfig } from "@/lib/loginBgPrefs";

const prefsAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/prefs", timeout: 15000 }),
);

/**
 * 概览卡片的摆法。后端没存过时 `cards` 为 null，前端保留自己的默认值；
 * 存过就以后端为准，换浏览器、换机器都一致。
 */
export async function get_overview_cards(): Promise<{
  cards: string[] | null;
}> {
  return prefsAxios.get("/overview");
}

export async function save_overview_cards(
  cards: string[],
): Promise<{ cards: string[] }> {
  return prefsAxios.put("/overview", { cards });
}

/**
 * 登录背景配置。读取走公开路由 `/api/login-bg`——登录页还没有 token，
 * 走带拦截器的实例会在 401 时被踢走，反而拿不到。写入仍然要鉴权。
 */
export async function get_login_bg(): Promise<{ login_bg: LoginBgConfig }> {
  const { data } = await axios.get("/api/login-bg", { timeout: 8000 });
  return data;
}

export async function save_login_bg(
  login_bg: LoginBgConfig,
): Promise<{ login_bg: LoginBgConfig; saved: boolean }> {
  return prefsAxios.put("/login-bg", { login_bg });
}
