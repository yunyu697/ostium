import { describe, expect, it } from "vitest";

import {
  DEFAULT_QUALITY_THRESHOLDS,
  qualityNowKind,
  qualityTone,
  type QualitySampleView,
} from "./quality";

const THR = DEFAULT_QUALITY_THRESHOLDS; // rtt 20ms / loss 1%

describe("qualityTone 三态", () => {
  it("没有样本就是未探测，不落 ok", () => {
    expect(qualityTone(null, THR)).toBe("idle");
    expect(qualityTone(undefined, THR)).toBe("idle");
  });

  it("缺丢包不许当 0 判成正常（V2 的正题）", () => {
    expect(qualityTone({ rtt: 8, loss: null }, THR)).toBe("idle");
  });

  it("缺 RTT 也不判", () => {
    expect(qualityTone({ rtt: null, loss: 0 }, THR)).toBe("idle");
  });

  it("非有限数一律未知", () => {
    expect(qualityTone({ rtt: Number.NaN, loss: 0 }, THR)).toBe("idle");
    expect(qualityTone({ rtt: 8, loss: Number.POSITIVE_INFINITY }, THR)).toBe(
      "idle",
    );
  });

  it("两项都在才判得出好与坏", () => {
    expect(qualityTone({ rtt: 8, loss: 0 }, THR)).toBe("ok");
    expect(qualityTone({ rtt: 30, loss: 0 }, THR)).toBe("warn");
    expect(qualityTone({ rtt: 8, loss: 2 }, THR)).toBe("bad");
  });

  it("阈值取「大于等于」：正好撞线算超", () => {
    expect(qualityTone({ rtt: 20, loss: 0 }, THR)).toBe("warn");
    expect(qualityTone({ rtt: 8, loss: 1 }, THR)).toBe("bad");
  });

  it("缺一项的任意组合都不会是 ok", () => {
    const samples: QualitySampleView[] = [
      { rtt: 1, loss: null },
      { rtt: null, loss: 0 },
      { rtt: null, loss: null },
    ];
    for (const s of samples) {
      expect(qualityTone(s, THR)).not.toBe("ok");
    }
  });
});

describe("qualityNowKind", () => {
  it("顶条文案按「缺哪项」选键", () => {
    expect(qualityNowKind(null)).toBe("none");
    expect(qualityNowKind({ rtt: null, loss: 0 })).toBe("none");
    expect(qualityNowKind({ rtt: 8, loss: null })).toBe("partial");
    expect(qualityNowKind({ rtt: 8, loss: 0 })).toBe("ok");
  });
});
