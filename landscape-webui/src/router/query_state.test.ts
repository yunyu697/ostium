import { describe, expect, it } from "vitest";
import {
  read_query_value,
  with_query_value,
} from "@/composables/useQueryState";
import dnsRedirect from "@/views/dns/DnsRedirect.vue?raw";
import dnsUpstream from "@/views/dns/DnsUpstream.vue?raw";
import portal from "@/views/Portal.vue?raw";
import netSettings from "@/views/NetSettings.vue?raw";
import docker from "@/views/Docker.vue?raw";
import certOrders from "@/views/cert/CertOrders.vue?raw";
import dnsProviderProfiles from "@/views/domain/DnsProviderProfiles.vue?raw";
import config from "@/views/Config.vue?raw";
import dnsMetric from "@/views/metric/DNSMetric.vue?raw";
import memSelfMonitor from "@/views/self_monitor/MemSelfMonitor.vue?raw";
import appDetail from "@/views/apps/AppDetail.vue?raw";

describe("query-backed UI selection state", () => {
  it("reads filter values from route query and drops unknown or missing values", () => {
    expect(
      read_query_value({ status: "on" }, "status", "all", ["all", "on", "off"]),
    ).toBe("on");
    expect(read_query_value({}, "status", "all", ["all", "on", "off"])).toBe(
      "all",
    );
    expect(
      read_query_value({ status: "bogus" }, "status", "all", [
        "all",
        "on",
        "off",
      ]),
    ).toBe("all");
    expect(
      read_query_value({ status: ["off", "on"] }, "status", "all", [
        "all",
        "on",
        "off",
      ]),
    ).toBe("off");
    expect(read_query_value({ tab: "nodes" }, "tab", "overview")).toBe("nodes");
  });

  it("writes the selected value while preserving other query params and clearing defaults", () => {
    expect(with_query_value({ iface: "eth0" }, "filter", "on", "all")).toEqual({
      iface: "eth0",
      filter: "on",
    });
    expect(
      with_query_value({ iface: "eth0", filter: "on" }, "filter", "all", "all"),
    ).toEqual({
      iface: "eth0",
    });
    expect(
      with_query_value({ filter: "on" }, "filter", "bad", "all", ["all", "on"]),
    ).toEqual({});
  });

  it("page filters and tabs bind their selection to route query instead of a local ref", () => {
    const pages: Array<[string, string, string, string[]]> = [
      [
        "DnsRedirect.vue",
        dnsRedirect,
        'useQueryState<RuleFilter>("filter", "all", ["all", "on", "off"])',
        ['const filter = ref<RuleFilter>("all");'],
      ],
      [
        "DnsUpstream.vue",
        dnsUpstream,
        'useQueryState<StatusKey>("status", "all", ["all", "check", "bind"])',
        ['const status_filter = ref<StatusKey>("all");'],
      ],
      [
        "Portal.vue",
        portal,
        'useQueryState<StatusKey>("status", "all", ["all", "proxy", "direct", "down"])',
        ['const status_filter = ref<StatusKey>("all");'],
      ],
      [
        "NetSettings.vue",
        netSettings,
        'useQueryState<string>("zone", "all")',
        ['const zone_filter = ref<string>("all");'],
      ],
      [
        "Docker.vue",
        docker,
        'useQueryState<DkGroup>("state", "all", ["all", "running", "stopped", "attention"])',
        ['const filter_state = ref<DkGroup>("all");'],
      ],
      [
        "CertOrders.vue",
        certOrders,
        'useQueryState<string>("status", "all", ["all", "valid", "processing", "pending", "expired", "invalid"])',
        ['const status_filter = ref("all");'],
      ],
      [
        "DnsProviderProfiles.vue",
        dnsProviderProfiles,
        'useQueryState<ProvGroup>("status", "all", ["all", "ok", "warn", "manual"])',
        ['const filter_status = ref<ProvGroup>("all");'],
      ],
      [
        "Config.vue",
        config,
        'useQueryState<GroupKey>("tab", "appearance", ["appearance", "access", "data", "network", "monitor"])',
        ['const active_group = ref<GroupKey>("appearance");'],
      ],
      [
        "DNSMetric.vue",
        dnsMetric,
        'useQueryState("tab", "history", ["history", "dashboard"])',
        ['const activeTab = ref("history");'],
      ],
      [
        "MemSelfMonitor.vue",
        memSelfMonitor,
        'useQueryState("tab", "live", ["live", "history"])',
        ['const activeTab = ref("live");'],
      ],
    ];
    const norm = (s: string) =>
      s
        .replace(/\s+/g, " ")
        .replace(/\[ /g, "[")
        .replace(/ \]/g, "]")
        .replace(/\( /g, "(")
        .replace(/ \)/g, ")")
        .replace(/,?\]/g, "]");
    for (const [name, source, expected, locals] of pages) {
      const flat = norm(source);
      expect(source, `${name} missing useQueryState import`).toContain(
        'from "@/composables/useQueryState"',
      );
      expect(flat, `${name} missing ${expected}`).toContain(norm(expected));
      for (const local of locals) {
        expect(source, `${name} still has local selection ref`).not.toContain(
          local,
        );
      }
    }
    // AppDetail 的页签早已写回 ?tab=；其余页签沿用同一个 query key。
    expect(appDetail).toContain(
      "router.replace({ query: { ...route.query, tab: id } });",
    );
    expect(appDetail).toContain("() => route.query.tab");
  });
});
