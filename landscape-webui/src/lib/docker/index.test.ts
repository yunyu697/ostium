import { describe, expect, it } from "vitest";

import {
  DockerContainerSummary,
  dockerPortConflicts,
  dockerPortText,
} from "@/lib/docker";

function container(name: string, ports: DockerContainerSummary["Ports"]) {
  return new DockerContainerSummary({ Names: [`/${name}`], Ports: ports });
}

describe("docker ports", () => {
  it("formats published ports and skips private-only mappings", () => {
    const text = dockerPortText([
      { IP: "0.0.0.0", PublicPort: 8080, PrivatePort: 80, Type: "tcp" },
      { PrivatePort: 53, Type: "udp" },
    ]);
    expect(text).toBe("0.0.0.0:8080 → 80/tcp");
  });

  it("skips mappings whose PublicPort comes back null", () => {
    const text = dockerPortText([
      { IP: "0.0.0.0", PublicPort: 9000, PrivatePort: 9000, Type: "tcp" },
      { PrivatePort: 5432, PublicPort: null, Type: "tcp" },
    ] as any);
    expect(text).toBe("0.0.0.0:9000 → 9000/tcp");
  });

  it("does not count duplicate mappings inside one container", () => {
    const one = container("adguard", [
      { PublicPort: 8080, PrivatePort: 80, Type: "tcp" },
      { PublicPort: 8080, PrivatePort: 81, Type: "tcp" },
    ]);
    expect(dockerPortConflicts([one])).toBe(0);
  });

  it("counts the same host port published by two containers", () => {
    const a = container("a", [
      { PublicPort: 8080, PrivatePort: 80, Type: "tcp" },
    ]);
    const b = container("b", [
      { PublicPort: 8080, PrivatePort: 81, Type: "tcp" },
    ]);
    expect(dockerPortConflicts([a, b])).toBe(1);
  });
});
