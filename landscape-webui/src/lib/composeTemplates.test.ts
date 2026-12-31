import { describe, expect, it } from "vitest";
import composeCard from "@/components/platform/ComposeWorkloadsCard.vue?raw";
import { COMPOSE_TEMPLATES, compose_template } from "./composeTemplates";

describe("compose templates", () => {
  it("keeps unique ids and valid project names", () => {
    const ids = COMPOSE_TEMPLATES.map((item) => item.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const item of COMPOSE_TEMPLATES) {
      expect(item.project).toMatch(/^[a-z0-9_-]{1,32}$/);
      expect(item.id).toMatch(/^[a-z0-9-]{1,32}$/);
      expect(item.open_port).toBeGreaterThan(0);
      expect(item.open_port).toBeLessThanOrEqual(65535);
    }
  });

  it("ships yaml that starts with services and never uses tabs", () => {
    for (const item of COMPOSE_TEMPLATES) {
      expect(item.yaml.startsWith("services:\n")).toBe(true);
      expect(item.yaml).not.toContain("\t");
      expect(item.yaml.trimEnd().length).toBeGreaterThan(0);
    }
  });

  it("resolves by id", () => {
    expect(compose_template("netdata")?.open_port).toBe(19999);
    expect(compose_template("missing")).toBeUndefined();
  });

  it("netdata uses fixed external link and default mirror image", () => {
    const netdata = compose_template("netdata");
    expect(netdata).toBeDefined();
    expect(netdata?.id).toBe("netdata");
    expect(netdata?.project).toBe("netdata");
    expect(netdata?.open_port).toBe(19999);
    expect(netdata?.description).toContain("外链");
    expect(netdata?.yaml).toContain(
      "image: docker.m.daocloud.io/netdata/netdata:stable",
    );
    expect(netdata?.yaml).toContain('- "0.0.0.0:19999:19999"');
    expect(composeCard).toContain(
      "return `http://${window.location.hostname}:${item.open_port}`;",
    );
    expect(composeCard).toContain('@click="openPanel(item)"');
  });
});
