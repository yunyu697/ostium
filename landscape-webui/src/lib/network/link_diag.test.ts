import { describe, expect, it } from "vitest";

import type { LinkCounters, LinkInterface } from "@/api/systemLinkDiagnostics";
import {
  format_link_speed,
  link_error_count,
  link_is_down,
  link_verdict,
  show_link_badge,
} from "./link_diag";

function counters(overrides: Partial<LinkCounters> = {}): LinkCounters {
  return {
    rx_bytes: 0,
    tx_bytes: 0,
    rx_packets: 0,
    tx_packets: 0,
    rx_errors: 0,
    tx_errors: 0,
    rx_dropped: 0,
    tx_dropped: 0,
    collisions: 0,
    carrier_changes: 2,
    ...overrides,
  };
}

function iface(overrides: Partial<LinkInterface> = {}): LinkInterface {
  return {
    name: "ens18",
    kind: "physical",
    physical: true,
    ifindex: 2,
    iface_type: 1,
    mac: "00:11:22:33:44:55",
    operstate: "up",
    carrier: true,
    mtu: 1500,
    driver: "e1000e",
    bus_address: "0000:00:1f.6",
    speed_mbps: 1000,
    duplex: "full",
    auto_negotiation: true,
    link_detected: true,
    speed_source: "ethtool",
    duplex_source: "ethtool",
    link_detected_source: "ethtool",
    crc_errors: 0,
    crc_source: "ethtool",
    rx_bps: null,
    tx_bps: null,
    rate_window_secs: null,
    stats: counters(),
    ethtool_stats: [],
    notes: [],
    ...overrides,
  };
}

describe("link_verdict", () => {
  it("marks a connected physical link with clean counters as ok", () => {
    expect(link_verdict(iface())).toEqual({
      tone: "ok",
      issue: "ok",
      error_count: 0,
    });
  });

  it("marks carrier=false as an error even when speed is unreadable", () => {
    expect(
      link_verdict(iface({ carrier: false, speed_mbps: null, duplex: null })),
    ).toMatchObject({ tone: "err", issue: "down" });
  });

  it("treats an administratively down port as down, not unknown", () => {
    const link = iface({
      carrier: null,
      operstate: "down",
      speed_mbps: null,
      duplex: null,
    });
    expect(link_is_down(link)).toBe(true);
    expect(link_verdict(link)).toMatchObject({ tone: "err", issue: "down" });
  });

  it("keeps carrier unreadable with operstate up as unknown", () => {
    const link = iface({ carrier: null, operstate: "up" });
    expect(link_is_down(link)).toBe(false);
    expect(link_verdict(link)).toMatchObject({
      tone: "unknown",
      issue: "unknown",
    });
  });

  it("keeps unreadable speed as unknown rather than an anomaly", () => {
    // 220 has no ethtool: carrier is up, but negotiated speed/duplex are null.
    expect(
      link_verdict(iface({ speed_mbps: null, duplex: null })),
    ).toMatchObject({ tone: "ok", issue: "ok" });
  });

  it("counts null error counters as missing, not as zero or one", () => {
    const link = iface({
      stats: counters({
        rx_errors: 3,
        tx_errors: null,
        rx_dropped: null,
        collisions: null,
      }),
    });
    expect(link_error_count(link)).toBe(3);
    expect(link_verdict(link)).toMatchObject({
      tone: "warn",
      issue: "errors",
      error_count: 3,
    });
  });

  it("does not turn dropped packets into cable errors", () => {
    // Bridge/virtual counters report drops without a physical fault; the
    // detail table still shows them, but they must not mark the link red.
    const link = iface({ stats: counters({ tx_dropped: 258 }) });
    expect(link_error_count(link)).toBe(0);
    expect(link_verdict(link)).toMatchObject({
      tone: "ok",
      issue: "ok",
    });
  });

  it("adds up exactly the four error counters and leaves drops out", () => {
    const link = iface({
      crc_errors: 4,
      stats: counters({
        rx_errors: 1,
        tx_errors: 2,
        collisions: 8,
        rx_dropped: 100,
        tx_dropped: 200,
      }),
    });
    expect(link_error_count(link)).toBe(15);
    expect(link_verdict(link)).toMatchObject({
      tone: "warn",
      issue: "errors",
      error_count: 15,
    });
  });

  it("flags carrier/link-detection disagreement as an anomaly", () => {
    expect(
      link_verdict(iface({ carrier: true, link_detected: false })),
    ).toMatchObject({ tone: "warn", issue: "mismatch" });
  });

  it("does not badge virtual or loopback interfaces as physical links", () => {
    const virtual = iface({ kind: "virtual", physical: false });
    expect(link_verdict(virtual)).toMatchObject({
      tone: "virtual",
      issue: "virtual",
    });
    expect(show_link_badge(virtual)).toBe(false);
    expect(show_link_badge(undefined)).toBe(false);
  });
});

describe("format_link_speed", () => {
  it("formats Mbps and Gbps without inventing a zero", () => {
    expect(format_link_speed(1000)).toBe("1 Gbps");
    expect(format_link_speed(2500)).toBe("2.5 Gbps");
    expect(format_link_speed(100)).toBe("100 Mbps");
    expect(format_link_speed(null)).toBe("—");
  });
});
