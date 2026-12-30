import { describe, expect, it, vi } from "vitest";
import { errorText, notifyError } from "@/lib/http/error";

describe("errorText", () => {
  it("Error 取 message", () => {
    expect(errorText(new Error("boom"))).toBe("boom");
  });

  it("后端错误体取 message，不再出 [object Object]", () => {
    expect(
      errorText({
        error_id: "system.speedtest.failed",
        message: "下载测速失败：curl: (7) 连接被拒",
        displayed: true,
      }),
    ).toBe("下载测速失败：curl: (7) 连接被拒");
  });

  it("没有 message 的裸值退回 String()", () => {
    expect(errorText("timeout")).toBe("timeout");
  });
});

describe("notifyError", () => {
  it("拦截器已弹过的失败不再补弹第二条", () => {
    const api = { error: vi.fn() };
    notifyError(api, { message: "端口被占用", displayed: true });
    expect(api.error).not.toHaveBeenCalled();
  });

  it("没有 response 的失败（断网/超时）补弹一条", () => {
    const api = { error: vi.fn() };
    notifyError(api, new Error("Network Error"));
    expect(api.error).toHaveBeenCalledWith("Network Error");
  });
});
