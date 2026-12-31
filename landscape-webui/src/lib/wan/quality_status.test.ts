import { describe, expect, it } from "vitest";

import { wan_quality_status } from "./quality_status";

describe("wan_quality_status", () => {
  it("maps clean and partial loss samples to healthy and degraded", () => {
    expect(wan_quality_status(true, true, 0, null)).toBe("healthy");
    expect(wan_quality_status(true, true, 0, "stale")).toBe("healthy");
    expect(wan_quality_status(true, true, 0.1, null)).toBe("degraded");
    expect(wan_quality_status(true, true, 99.9, null)).toBe("degraded");
  });

  it("maps full loss to unreachable", () => {
    expect(wan_quality_status(true, true, 100, null)).toBe("unreachable");
    expect(wan_quality_status(true, true, 100, "timeout")).toBe("unreachable");
  });

  it("maps error-only rounds to unreachable and empty rounds to wait_probe", () => {
    expect(wan_quality_status(true, true, null, "ping failed")).toBe(
      "unreachable",
    );
    expect(wan_quality_status(true, true, null, null)).toBe("wait_probe");
    expect(wan_quality_status(true, true, undefined, "")).toBe("wait_probe");
  });

  it("never turns a missing or non-finite loss into healthy", () => {
    expect(wan_quality_status(true, true, null, null)).toBe("wait_probe");
    expect(wan_quality_status(true, true, Number.NaN, null)).toBe("wait_probe");
  });

  it("lets master or target disabled win over any sample", () => {
    expect(wan_quality_status(false, true, 0, null)).toBe("disabled");
    expect(wan_quality_status(true, false, 100, "timeout")).toBe("disabled");
    expect(wan_quality_status(false, false, null, null)).toBe("disabled");
  });
});
