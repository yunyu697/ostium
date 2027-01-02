import { createPinia, setActivePinia } from "pinia";
import { expect, it, vi } from "vitest";
import { get_iface_stats } from "@/api/metric";
import { useTopologyMetricsStore } from "./topologyMetrics";

vi.mock("@/api/metric", () => ({ get_iface_stats: vi.fn() }));

const SOURCES = import.meta.glob("/src/components/topology/NetFlow.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

it("swallows topology metric polling failures", async () => {
  setActivePinia(createPinia());
  const store = useTopologyMetricsStore();
  store.active = true;
  vi.mocked(get_iface_stats).mockRejectedValueOnce(new Error("offline"));
  await expect(store.UPDATE_INFO()).resolves.toBeUndefined();
});

it("NetFlow catches both mount-time fetches", () => {
  const source = SOURCES["/src/components/topology/NetFlow.vue"];
  expect(source).toBeTruthy();
  expect(source).not.toMatch(/^\s*ifaceNodeStore\.UPDATE_INFO\(\);\s*$/m);
  expect(source).toContain("ifaceNodeStore.UPDATE_INFO().catch(() => {})");
  expect(source).toContain("topologyMetrics.UPDATE_INFO()?.catch(() => {})");
});
