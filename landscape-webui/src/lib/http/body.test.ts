import { describe, expect, it } from "vitest";
import { unwrap_body } from "@/lib/http/body";

describe("unwrap_body", () => {
  it("取信封里的 data（后端统一形状）", () => {
    expect(unwrap_body({ code: 200, message: "ok", data: { a: 1 } })).toEqual({
      a: 1,
    });
  });

  it("裸体原样返回（apps / prefs 这类 Json(...) 直返）", () => {
    expect(unwrap_body({ cards: ["cpu"] })).toEqual({ cards: ["cpu"] });
  });

  it("信封里 data 为 null 时返回 null，不退化成信封本身", () => {
    const body = { code: 200, message: "ok", data: null };
    expect(unwrap_body(body)).toBeNull();
  });

  it("空响应不抛错", () => {
    expect(unwrap_body(null)).toBeNull();
    expect(unwrap_body(undefined)).toBeUndefined();
  });
});
