import { describe, expect, it } from "vitest";
import {
  docker_bridge_rows,
  subnet_text,
  tailscale_sub_parts,
} from "./extra_rows";
import type { DockerNetworkInfo } from "@/api/docker";

function net(
  patch: Partial<DockerNetworkInfo> & { iface_name: string },
): DockerNetworkInfo {
  const base = {
    name: "bridge",
    id: "x",
    driver: "bridge",
    containers: {},
    options: {},
    ip_info: null,
  };
  return { ...base, ...patch } as DockerNetworkInfo;
}

describe("subnet_text", () => {
  it("ip_info 缺失时不出这一段（不拿 0.0.0.0/16 冒充）", () => {
    expect(subnet_text(null)).toBe("");
    expect(subnet_text(undefined)).toBe("");
  });

  it("地址为空字符串时同样不出", () => {
    expect(subnet_text({ subnet_ip: "", prefix: 16 })).toBe("");
  });

  it("正常给 地址/前缀", () => {
    expect(subnet_text({ subnet_ip: "172.17.0.0", prefix: 16 })).toBe(
      "172.17.0.0/16",
    );
  });

  it("前缀缺失时只给地址，不带斜杠", () => {
    expect(
      subnet_text({
        subnet_ip: "172.17.0.0",
      } as unknown as { subnet_ip: string; prefix: number }),
    ).toBe("172.17.0.0");
  });
});

describe("docker_bridge_rows", () => {
  it("iface_name 为空的网络不出行（host / none 这类没有网桥）", () => {
    const rows = docker_bridge_rows(
      [net({ iface_name: "" }), net({ iface_name: "docker0" })],
      "Docker 网桥",
    );
    expect(rows.map((r) => r.iface)).toEqual(["docker0"]);
  });

  it("默认网桥 docker0 用帧名，自定义网络带网络名，避免同名两行", () => {
    const rows = docker_bridge_rows(
      [
        net({ iface_name: "br-mynet", name: "mynet" }),
        net({ iface_name: "docker0", name: "bridge" }),
      ],
      "Docker 网桥",
    );
    expect(rows.map((r) => r.name)).toEqual(["Docker 网桥", "Docker mynet"]);
  });

  it("顺序稳定：默认网桥在前，其余按接口名升序，不跟后端返回顺序走", () => {
    const rows = docker_bridge_rows(
      [
        net({ iface_name: "br-9e9bc0f33e57", name: "zeta" }),
        net({ iface_name: "br-13620f6862c6", name: "alpha" }),
        net({ iface_name: "docker0", name: "bridge" }),
      ],
      "Docker 网桥",
    );
    expect(rows.map((r) => r.iface)).toEqual([
      "docker0",
      "br-13620f6862c6",
      "br-9e9bc0f33e57",
    ]);
  });

  it("现场没有 docker0 时不给任何行套帧名（不拿第一个网桥顶名）", () => {
    const rows = docker_bridge_rows(
      [net({ iface_name: "br-aaa", name: "one" })],
      "Docker 网桥",
    );
    expect(rows.map((r) => r.name)).toEqual(["Docker one"]);
  });

  it("容器数取 containers 条数，0 也是真值", () => {
    const rows = docker_bridge_rows(
      [
        net({
          iface_name: "docker0",
          containers: {
            a: { name: "a", mac: null },
            b: { name: "b", mac: null },
          },
        }),
        net({ iface_name: "br-two" }),
      ],
      "Docker 网桥",
    );
    expect(rows.map((r) => r.count)).toEqual([2, 0]);
  });

  it("副行三段：网桥名 + 容器数 + 网段，网段缺失时只剩前两段", () => {
    const rows = docker_bridge_rows(
      [
        net({
          iface_name: "docker0",
          ip_info: {
            subnet_ip: "172.17.0.0",
            prefix: 16,
            gateway: "172.17.0.1",
          },
        }),
        net({ iface_name: "br-two" }),
      ],
      "Docker 网桥",
    );
    expect(rows[0].subnet).toBe("172.17.0.0/16");
    expect(rows[1].subnet).toBe("");
  });
});

describe("tailscale_sub_parts", () => {
  it("出口节点按是否选中给 0/1", () => {
    expect(tailscale_sub_parts(4, true).exit).toBe(1);
    expect(tailscale_sub_parts(4, false).exit).toBe(0);
  });

  it("节点数原样给，0 也是真值", () => {
    expect(tailscale_sub_parts(0, false).nodes).toBe(0);
  });
});
