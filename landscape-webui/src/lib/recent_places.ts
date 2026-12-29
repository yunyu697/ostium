/**
 * 最近访问过的页面（客户端本地记录）。
 *
 * 帧 `docs/design/v0/screens.html` f-t8 的 404 卡有一段「你可能要找的是这些（按最近访问排）」四行。
 * 后端没有访问审计表（`landscape-webserver` 里没有 access log 路由），但这四行不需要后端：
 * 「我最近看过哪几页」是浏览器自己的事实，用 localStorage 记就够，且比后端审计更准（它只记这个人）。
 *
 * 记录规则：
 *   - 只记带 `routes.*` 名字的页面（对象页与系统页），不记 `/login`、`/unavailable`、404 本身；
 *   - 同一 path 只留最新一次（不堆重复行）；
 *   - 最多 8 条，读的时候取前 4 条就是帧里的四行。
 */
const KEY = "ostium.recent_places";
const MAX = 8;

export interface RecentPlace {
  path: string;
  /** 路由名（`routes.*`），文案在渲染时按当前语言取，不在记录里存中文 */
  name: string;
  /** 访问时刻（毫秒） */
  at: number;
}

function storage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/**
 * 是否该记这一条：只记带 `routes.*` 名字的对象页 / 系统页。
 * 404 自己也是 `routes.*`（`routes.not-found`），不排除会出现「最近访问：页面不存在」这种自指行。
 */
export function is_recordable(path: string, name: string): boolean {
  if (!path || !name || !name.startsWith("routes.")) return false;
  if (name === "routes.not-found") return false;
  return path !== "/login" && path !== "/unavailable";
}

/** 合并一条访问记录：同 path 只留最新一次，最多 `max` 条（纯函数，单测直接判） */
export function merge_places(
  list: RecentPlace[],
  path: string,
  name: string,
  at: number,
  max = MAX,
): RecentPlace[] {
  const next = list.filter((p) => p.path !== path);
  next.unshift({ path, name, at });
  return next.slice(0, max);
}

export function record_place(path: string, name: string): void {
  if (!is_recordable(path, name)) return;
  const s = storage();
  if (!s) return;
  let list: RecentPlace[] = [];
  try {
    const raw = s.getItem(KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as RecentPlace[];
      if (Array.isArray(parsed))
        list = parsed.filter((p) => p && p.path && p.name);
    }
  } catch {
    list = [];
  }
  try {
    s.setItem(KEY, JSON.stringify(merge_places(list, path, name, Date.now())));
  } catch {
    /* 存满或被禁用就不记，页面照常 */
  }
}

export function read_places(limit = 4): RecentPlace[] {
  const s = storage();
  if (!s) return [];
  try {
    const raw = s.getItem(KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as RecentPlace[];
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((p) => p && p.path && p.name).slice(0, limit);
  } catch {
    return [];
  }
}

/**
 * 帧里的时间写法：今天 14:18 / 昨夜 03:31 / 12-25。
 * 只返回结构（kind + 时间串），「今天 / 昨夜 / 看过」这些词交给 i18n，
 * 不把语序写死在工具里 —— 换语言时不至于留下半句中文。
 */
export type StampKind = "today" | "lastnight" | "yesterday" | "date";

export interface Stamp {
  kind: StampKind;
  /** `HH:MM`（kind=date 时是 `MM-DD`） */
  text: string;
}

export function rel_stamp(at: number, now = Date.now()): Stamp {
  const p = (n: number) => String(n).padStart(2, "0");
  const d = new Date(at);
  const nd = new Date(now);
  const day0 = new Date(
    nd.getFullYear(),
    nd.getMonth(),
    nd.getDate(),
  ).getTime();
  const day1 = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diff = Math.round((day0 - day1) / 86_400_000);
  const hm = `${p(d.getHours())}:${p(d.getMinutes())}`;
  if (diff <= 0) return { kind: "today", text: hm };
  if (diff === 1 && d.getHours() < 6) return { kind: "lastnight", text: hm };
  if (diff === 1) return { kind: "yesterday", text: hm };
  return { kind: "date", text: `${p(d.getMonth() + 1)}-${p(d.getDate())}` };
}
