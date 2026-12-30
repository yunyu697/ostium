import { describe, expect, it } from "vitest";

import {
  compareRate,
  ratePairText,
  rateReading,
  rateSortValue,
  rateText,
  rateWithUnit,
} from "./rate";

describe("rateReading 三态", () => {
  it("拿不到读数就是未知，不是 0", () => {
    for (const v of [
      null,
      undefined,
      Number.NaN,
      Number.POSITIVE_INFINITY,
      -1,
    ]) {
      expect(rateReading(v).kind).toBe("unknown");
      expect(rateReading(v).text).toBe("—");
      expect(rateReading(v).mbps).toBeNull();
    }
  });

  it("读到 0 才算 0（帧 L305 的空闲写法）", () => {
    expect(rateReading(0)).toEqual({ kind: "zero", mbps: 0, text: "0" });
    // 四舍五入后仍是 0 的极小流量，按帧口径写 0，不写 0.0
    expect(rateReading(20_000).text).toBe("0");
  });

  it("数值按帧口径写：≥1000 走 G、≥100 取整、其余一位小数", () => {
    expect(rateText(862_000_000)).toBe("862");
    expect(rateText(42_600_000)).toBe("42.6");
    expect(rateText(1_200_000_000)).toBe("1.2G");
    expect(rateText(99_400_000)).toBe("99.4");
    expect(rateText(1_000_000)).toBe("1.0");
  });
});

describe("ratePairText", () => {
  it("两侧都有读数时与帧同形", () => {
    expect(ratePairText(862_000_000, 42_600_000)).toBe("862 / 42.6");
  });

  it("只有一侧未知时不影响另一侧", () => {
    expect(ratePairText(null, 42_600_000)).toBe("— / 42.6");
    expect(ratePairText(862_000_000, undefined)).toBe("862 / —");
  });

  it("两侧都未知时不写成 0 / 0", () => {
    expect(ratePairText(null, null)).toBe("— / —");
  });
});

describe("rateWithUnit", () => {
  it("未知只给占位，不跟空单位", () => {
    expect(rateWithUnit(null)).toBe("—");
  });

  it("有读数时数值与单位之间一个空格", () => {
    expect(rateWithUnit(862_000_000)).toBe("862 Mbps");
  });
});

describe("排序", () => {
  it("未知永远最后，升降序都一样", () => {
    const rows = [
      { name: "a", bw: rateSortValue(null) },
      { name: "b", bw: rateSortValue(100_000_000) },
      { name: "c", bw: rateSortValue(862_000_000) },
      { name: "d", bw: rateSortValue(undefined) },
    ];
    const asc = [...rows].sort((x, y) => compareRate(x.bw, y.bw, false));
    expect(asc.map((r) => r.name)).toEqual(["b", "c", "a", "d"]);
    const desc = [...rows].sort((x, y) => compareRate(x.bw, y.bw, true));
    expect(desc.map((r) => r.name)).toEqual(["c", "b", "a", "d"]);
  });

  it("两个未知之间保持原序", () => {
    expect(compareRate(null, null, true)).toBe(0);
  });
});
