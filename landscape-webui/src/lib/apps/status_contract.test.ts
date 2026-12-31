import { describe, expect, it } from "vitest";
import runtimeRs from "../../../../landscape-webserver/src/apps/runtime.rs?raw";
import appDetail from "@/views/apps/AppDetail.vue?raw";

describe("app status contract", () => {
  it("backend status fields are visible in app detail", () => {
    const production = runtimeRs.split("#[cfg(test)]\nmod tests")[0];
    for (const field of [
      '"backend_state"',
      '"device"',
      '"peer_count"',
      '"online_peers"',
      '"exit_node"',
      '"node_id"',
      '"authorized_count"',
      '"network_count"',
      '"primary_port"',
      '"direct_peers"',
    ]) {
      expect(production, `backend status missing ${field}`).toContain(field);
    }

    for (const binding of [
      "ts.value?.backend_state",
      "ts.value?.device.ips?.[0]",
      "ratio_text(ts.value?.online_peers, ts.value?.peer_count)",
      "ts.value?.exit_node",
      "zt.value?.node_id",
      "ratio_text(zt.value?.authorized_count, zt.value?.network_count)",
      "zt.value?.primary_port",
      "zt.value?.direct_peers",
    ]) {
      expect(appDetail, `app detail missing ${binding}`).toContain(binding);
    }
  });
});
