import { describe, expect, it } from "vitest";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import {
  lockoutSummary,
  needsLockoutConfirm,
  zoneChangeBody,
} from "./zoneChangePolicy";

describe("改区域断线判据", () => {
  it("接口承载当前会话时必须先确认", () => {
    expect(needsLockoutConfirm({ carries_current_session: true })).toBe(true);
  });

  it("接口不承载当前会话时不打扰操作员", () => {
    expect(needsLockoutConfirm({ carries_current_session: false })).toBe(false);
  });

  it("confirm_lockout 只跟预演结论走，调用方传什么都不影响", () => {
    const carrying = zoneChangeBody(
      { ifaceName: "br-lan", zone: IfaceZoneType.lan },
      { carries_current_session: true },
    );
    expect(carrying).toEqual({
      iface_name: "br-lan",
      zone: IfaceZoneType.lan,
      confirm_lockout: true,
    });

    const free = zoneChangeBody(
      { ifaceName: "ens19", zone: IfaceZoneType.wan },
      { carries_current_session: false },
    );
    expect(free.confirm_lockout).toBe(false);
  });

  it("摘要必须同时带出接口、地址与来源，缺一个就没法解释判定", () => {
    expect(
      lockoutSummary({
        iface_name: "br-lan",
        addresses: ["10.0.0.1/24", "fd00:1::1/64"],
        source: "10.0.0.23",
      }),
    ).toBe("br-lan 10.0.0.1/24, fd00:1::1/64 ↔ 10.0.0.23");
  });

  it("接口一个地址都没有时用占位符，不能渲染出空串", () => {
    expect(
      lockoutSummary({
        iface_name: "br-lan",
        addresses: [],
        source: "10.0.0.23",
      }),
    ).toBe("br-lan — ↔ 10.0.0.23");
  });
});
