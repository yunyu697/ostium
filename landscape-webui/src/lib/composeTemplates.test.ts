import { describe, expect, it } from "vitest";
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
});
