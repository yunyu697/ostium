import { describe, expect, it } from "vitest";
import type { ApiFlowConfig } from "@landscape-router/types/api/schemas";
import { flow_app_owners } from "./owner";

function flow(
  targets: ApiFlowConfig["flow_targets"],
  extra: Partial<ApiFlowConfig> = {},
): ApiFlowConfig {
  return {
    enable: true,
    flow_id: 7,
    flow_match_rules: [],
    flow_targets: targets,
    name: "test",
    remark: "",
    update_at: 0,
    ...extra,
  };
}

describe("flow_app_owners", () => {
  it("命中应用接线的 link_id", () => {
    const owners = flow_app_owners(
      flow([{ target: { t: "interface", link_id: "app-link" }, weight: 1 }]),
      [{ app_id: "mihomo", link_id: "app-link", iface_name: "mihomo-tun" }],
    );
    expect(owners.map((o) => o.app_id)).toEqual(["mihomo"]);
  });

  it("普通 WAN / netns 出口不算应用托管", () => {
    const owners = flow_app_owners(
      flow([
        { target: { t: "interface", link_id: "wan-link" }, weight: 1 },
        { target: { t: "netns", container_name: "sidecar" }, weight: 1 },
      ]),
      [{ app_id: "mihomo", link_id: "app-link", iface_name: "mihomo-tun" }],
    );
    expect(owners).toEqual([]);
  });

  it("多个出口命中同一应用时只记一次", () => {
    const owners = flow_app_owners(
      flow([
        { target: { t: "interface", link_id: "app-link" }, weight: 2 },
        { target: { t: "interface", link_id: "app-link" }, weight: 1 },
      ]),
      [
        { app_id: "mihomo", link_id: "app-link", iface_name: "mihomo-tun" },
        { app_id: "mihomo", link_id: "app-link", iface_name: "mihomo-tun" },
      ],
    );
    expect(owners.map((o) => o.app_id)).toEqual(["mihomo"]);
  });
});
