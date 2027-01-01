import { describe, expect, it } from "vitest";
import appMark from "@/components/apps/AppMark.vue?raw";
import composeCard from "@/components/platform/ComposeWorkloadsCard.vue?raw";
import { COMPOSE_TEMPLATES } from "./composeTemplates";

function between(text: string, start: string, end: string): string {
  const from = text.indexOf(start);
  const to = text.indexOf(end, from + start.length);
  expect(from, `missing start marker: ${start}`).toBeGreaterThanOrEqual(0);
  expect(to, `missing end marker: ${end}`).toBeGreaterThan(from + start.length);
  return text.slice(from, to);
}

describe("batch 37 rule gates", () => {
  it("compose templates stay user-starting points and only open a running project", () => {
    for (const item of COMPOSE_TEMPLATES) {
      expect(item.yaml.startsWith("services:\n")).toBe(true);
      expect(item.yaml).not.toContain("\t");
      // 模板只是 YAML 起点，不替用户编集成配置或凭据
      expect(item.yaml).not.toMatch(
        /(?:^|\n)\s*(?:password|passwd|secret|api_key|apikey|token)\s*[:=]/i,
      );
      expect(item.yaml).not.toContain("configuration.yaml");
      expect(item.yaml).not.toMatch(/(?:^|\n)\s*mqtt\s*:/);
      expect(item.yaml).not.toMatch(/(?:^|\n)\s*wifi\s*:/);
      expect(item.yaml).not.toMatch(/(?:^|\n)\s*api\s*:/);
    }
    const zigbee = COMPOSE_TEMPLATES.find((item) => item.id === "zigbee2mqtt");
    expect(zigbee?.warning).toContain("configuration.yaml");
    expect(zigbee?.warning).toContain("MQTT");

    // 模板可写 open_port 到项目旁 ostium.json（保存时随 open_port 提交）
    expect(composeCard).toContain("openPort.value = tpl.open_port;");
    expect(composeCard).toContain("open_port: openPort.value,");
    // 只有 state=running 才渲染“打开”，不用前端常量伪造运行态
    expect(composeCard).toContain(
      "v-if=\"item.open_port && item.state === 'running'\"",
    );
    expect(composeCard).toContain('@click="openPanel(item)"');
    expect(composeCard).toContain(
      'item.state === "running"\n                    ? t("platform.services.running")',
    );
    const openPanel = between(
      composeCard,
      "function openPanel(item: ComposeProject) {",
      "async function act(",
    );
    expect(openPanel).toContain("const url = panelUrl(item);");
    expect(openPanel).toContain("if (url) window.open(url");
  });

  it("zerotier app mark uses official media kit shape without hexagon or letter placeholder", () => {
    const zt = between(
      appMark,
      "v-else-if=\"kind === 'zerotier'\"",
      "v-else-if=\"kind === 'tailscale'\"",
    );
    expect(zt).toContain("Media Kit");
    expect(zt).toContain("<rect");
    expect(zt).toContain("<circle");
    expect((zt.match(/<rect\b/g) || []).length).toBe(2);
    expect((zt.match(/<circle\b/g) || []).length).toBe(1);
    expect(zt).not.toContain("<text");
    expect(zt).not.toContain("polygon");
    expect(zt).not.toContain("六边形");
    expect(zt).not.toMatch(/>\s*Z\s*</);
  });
});
