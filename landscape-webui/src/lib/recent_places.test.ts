import { describe, expect, it } from "vitest";
import {
  is_recordable,
  merge_places,
  rel_stamp,
  type RecentPlace,
} from "./recent_places";

const p = (path: string, at: number): RecentPlace => ({
  path,
  name: "routes.links",
  at,
});

describe("recent_places", () => {
  it("只记 routes.* 的对象页，登录页与不可用页不进记录", () => {
    expect(is_recordable("/links", "routes.links")).toBe(true);
    expect(is_recordable("/login", "routes.links")).toBe(false);
    expect(is_recordable("/unavailable", "routes.unavailable")).toBe(false);
    /* 404 自己也是 routes.*（routes.not-found），不排除会在最近访问里出现「页面不存在」自指行 */
    expect(is_recordable("/nope", "routes.not-found")).toBe(false);
    expect(is_recordable("/links", "MainLayout")).toBe(false);
    expect(is_recordable("/links", "")).toBe(false);
  });

  it("同一 path 只留最新一次，且排到最前", () => {
    const list = [p("/links", 3), p("/alerts", 2), p("/topology", 1)];
    const next = merge_places(list, "/alerts", "routes.alerts", 4);
    expect(next.map((x) => x.path)).toEqual(["/alerts", "/links", "/topology"]);
    expect(next[0].at).toBe(4);
  });

  it("超过上限时裁掉最旧的", () => {
    const list = Array.from({ length: 8 }, (_, i) => p(`/p${i}`, 8 - i));
    const next = merge_places(list, "/new", "routes.new", 9);
    expect(next).toHaveLength(8);
    expect(next[0].path).toBe("/new");
    expect(next.some((x) => x.path === "/p7")).toBe(false);
  });

  it("时间写法分四档：今天 / 昨夜 / 昨天 / 日期", () => {
    const now = new Date(2026, 11, 29, 15, 0, 0).getTime();
    const today = new Date(2026, 11, 29, 14, 18, 0).getTime();
    const lastnight = new Date(2026, 11, 28, 3, 31, 0).getTime();
    const yesterday = new Date(2026, 11, 28, 22, 5, 0).getTime();
    const older = new Date(2026, 11, 25, 9, 0, 0).getTime();
    expect(rel_stamp(today, now)).toEqual({ kind: "today", text: "14:18" });
    expect(rel_stamp(lastnight, now)).toEqual({
      kind: "lastnight",
      text: "03:31",
    });
    expect(rel_stamp(yesterday, now)).toEqual({
      kind: "yesterday",
      text: "22:05",
    });
    expect(rel_stamp(older, now)).toEqual({ kind: "date", text: "12-25" });
  });
});
