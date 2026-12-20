import { describe, expect, it } from "vitest";
import { formatBytes, formatCpu, formatUptime } from "./format";

describe("应用资源格式", () => {
  it("内存按 1024 进制缩写", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1.5 KiB");
    expect(formatBytes(48 * 1024 * 1024)).toBe("48.0 MiB");
  });

  it("CPU 按累计秒数显示", () => {
    expect(formatCpu(null)).toBe("—");
    expect(formatCpu(1_250_000_000)).toBe("1.3 s");
    expect(formatCpu(42_000_000_000)).toBe("42 s");
    expect(formatCpu(7_200_000_000_000)).toBe("2.0 h");
  });

  it("运行时长按人类可读单位显示", () => {
    expect(formatUptime(null)).toBe("—");
    expect(formatUptime(45)).toBe("45 秒");
    expect(formatUptime(125)).toBe("2 分钟");
    expect(formatUptime(3 * 3600 + 12 * 60)).toBe("3 小时 12 分");
    expect(formatUptime(2 * 86400)).toBe("2 天");
  });
});
