import { describe, expect, it } from "vitest";

import {
  countUnknown,
  maxOrNull,
  meanOrNull,
  numOrNull,
  sumOrNull,
} from "./aggregate";

describe("numOrNull", () => {
  it("数字与数字串照收", () => {
    expect(numOrNull(0)).toBe(0);
    expect(numOrNull(2048)).toBe(2048);
    expect(numOrNull("1234")).toBe(1234);
  });

  it("缺字段、空串、非数字、非有限数都算未知", () => {
    expect(numOrNull(null)).toBe(null);
    expect(numOrNull(undefined)).toBe(null);
    expect(numOrNull("")).toBe(null);
    expect(numOrNull("  ")).toBe(null);
    expect(numOrNull("abc")).toBe(null);
    expect(numOrNull(Number.NaN)).toBe(null);
    expect(numOrNull(Number.POSITIVE_INFINITY)).toBe(null);
  });
});

describe("sumOrNull", () => {
  it("都在就加，0 也算有值", () => {
    expect(sumOrNull([1, 2, 3])).toBe(6);
    expect(sumOrNull([0, 0])).toBe(0);
  });

  it("任一项未知，合计就未知（V4 的正题）", () => {
    expect(sumOrNull([1, null])).toBe(null);
    expect(sumOrNull([1, undefined, 2])).toBe(null);
    expect(sumOrNull([1, Number.NaN])).toBe(null);
  });

  it("空数组没有合计", () => {
    expect(sumOrNull([])).toBe(null);
  });
});

describe("maxOrNull", () => {
  it("取已知项里的最大，缺项不参与", () => {
    expect(maxOrNull([0, 5, null])).toBe(5);
    expect(maxOrNull([null, undefined])).toBe(null);
    expect(maxOrNull([])).toBe(null);
  });
});

describe("countUnknown", () => {
  it("只数未知项，不做别的", () => {
    expect(countUnknown([1, null, 2, undefined])).toBe(2);
    expect(countUnknown([0, 0])).toBe(0);
  });
});

describe("meanOrNull", () => {
  it("只除读到的样本，0 也算读到了", () => {
    expect(meanOrNull([10, 20])).toBe(15);
    expect(meanOrNull([0, 0, 0])).toBe(0);
  });

  it("缺样本不进分母——读不到不等于 0，不能把均值拽低", () => {
    expect(meanOrNull([10, null, 20])).toBe(15);
    expect(meanOrNull([10, undefined])).toBe(10);
    expect(meanOrNull([null, Number.NaN, 40])).toBe(40);
  });

  it("一个都没读到就没有均值", () => {
    expect(meanOrNull([])).toBe(null);
    expect(meanOrNull([null, undefined])).toBe(null);
  });
});
