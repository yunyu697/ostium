import { describe, expect, it } from "vitest";
import hostView from "@/views/Host.vue?raw";
import diagnosticsView from "@/views/Diagnostics.vue?raw";
import routerSource from "@/router/index.ts?raw";
import { RAIL_GROUPS } from "@/router/object_tree";
import {
  HOST_DASH,
  diagnostics_model,
  format_bytes,
  format_hhmm,
  format_uptime_secs,
  host_overview_model,
  sanitize_diagnostic,
} from "./host_overview";

describe("主机概览读数（N76）", () => {
  it("没有数据时全部为 null，不把未知补成 0", () => {
    const m = host_overview_model({});
    expect(m.readings).toEqual({
      cpu_pct: null,
      mem_used_bytes: null,
      mem_total_bytes: null,
      mem_pct: null,
      cpu_temp_c: null,
      uptime_secs: null,
      load_one: null,
      disk_state: "unknown",
    });
    expect(m.profile.device).toBeNull();
    expect(m.profile.system).toBeNull();
    expect(m.profile.kernel).toBeNull();
    expect(m.profile.version).toBeNull();
    expect(m.profile.fingerprint).toBeNull();
    expect(m.profile.fingerprint_rel).toBe("unknown");
    expect(m.profile.backup_count).toBeNull();
    expect(m.profile.backup_latest).toBeNull();
  });

  it("真值照接口投影：CPU / 内存 / 温度 / 运行时间 / 负载 / SMART", () => {
    const m = host_overview_model({
      sysinfo: {
        host_name: "7B18",
        system_name: "Linux",
        os_version: "6.6",
        landscape_version: "26.14.0",
      },
      status: {
        global_cpu_info: 12.5,
        global_cpu_temp: 52,
        mem: { used_mem: 4 * 1024 ** 3, total_mem: 8 * 1024 ** 3 },
        uptime: 26 * 86400 + 10,
        load_avg: { one: 0.42 },
      },
      power: { disk: { state: "healthy", temperature_c: 34 } },
      kernel_versions: { "sing-box": "1.12", mihomo: "1.19" },
      revision_sha256: "a41f0000deadbeef",
      revision_prev_sha256: "a41f0000deadbeef",
      backup_count: 3,
      backup_latest: Date.UTC(2026, 11, 22),
    });
    expect(m.readings.cpu_pct).toBe(12.5);
    expect(m.readings.mem_pct).toBe(50);
    expect(m.readings.cpu_temp_c).toBe(52);
    expect(m.readings.uptime_secs).toBe(26 * 86400 + 10);
    expect(m.readings.load_one).toBe(0.42);
    expect(m.readings.disk_state).toBe("ok");
    expect(m.profile.device).toBe("7B18");
    expect(m.profile.system).toBe("Linux 6.6");
    expect(m.profile.kernel).toBe("sing-box 1.12 · mihomo 1.19");
    expect(m.profile.version).toBe("26.14.0");
    expect(m.profile.fingerprint).toBe("a41f");
    expect(m.profile.fingerprint_rel).toBe("same");
    expect(m.profile.backup_count).toBe(3);
  });

  it("配置指纹关系：仅一版 / 变了 / 无数据", () => {
    expect(
      host_overview_model({ revision_sha256: "abcd" }).profile.fingerprint_rel,
    ).toBe("single");
    expect(
      host_overview_model({
        revision_sha256: "abcd",
        revision_prev_sha256: "1234",
      }).profile.fingerprint_rel,
    ).toBe("changed");
  });

  it("磁盘状态只认 healthy / warn，其余按未知", () => {
    expect(
      host_overview_model({ power: { disk: { state: "warn" } } }).readings
        .disk_state,
    ).toBe("warn");
    expect(
      host_overview_model({ power: { disk: { state: "unavailable" } } })
        .readings.disk_state,
    ).toBe("unknown");
    expect(
      host_overview_model({ power: { disk: { state: "healthy" } } }).readings
        .disk_state,
    ).toBe("ok");
  });

  it("格式化缺失值返回破折号，不返回 0", () => {
    expect(format_bytes(null)).toBe(HOST_DASH);
    expect(format_bytes(undefined)).toBe(HOST_DASH);
    expect(format_bytes(0)).toBe("0 B");
    expect(format_bytes(1.2 * 1024 ** 3)).toBe("1.2 G");
    expect(format_uptime_secs(null)).toEqual({ value: HOST_DASH, unit: null });
    expect(format_uptime_secs(26 * 86400 + 5)).toEqual({
      value: "26",
      unit: "day",
    });
    expect(format_hhmm(null)).toBe(HOST_DASH);
  });
});

describe("诊断读数与摘要（N76）", () => {
  it("没有事件与版本信息时保持 null / 破折号，不回退 0", () => {
    const m = diagnostics_model({});
    expect(m.recent).toEqual([]);
    expect(m.recent_total).toBeNull();
    expect(m.stored_days).toBeNull();
    expect(m.fingerprint).toBeNull();
    expect(m.summary).toContain("config.fingerprint: —");
    expect(m.summary).toContain("recent_events: —");
    expect(m.summary).not.toContain("recent_events: 0");
  });

  it("最近事件按真值映射，总数与已存天数可算才给", () => {
    const now = Date.UTC(2026, 11, 22, 12, 0, 0);
    const m = diagnostics_model({
      version: "26.14.0",
      sysinfo: {
        host_name: "7B18",
        system_name: "Linux",
        os_version: "6.6",
        kernel_version: "6.6.0",
      },
      revision_sha256: "a41f9999",
      alerts_total: 2,
      now_ms: now,
      alerts: [
        {
          id: "b",
          first_at: Math.floor((now - 3600 * 1000) / 1000),
          last_at: Math.floor((now - 600 * 1000) / 1000),
          severity: "warning",
          source: "WAN1",
          title: "探测超时",
          detail: "已自动恢复",
        },
        {
          id: "a",
          first_at: Math.floor((now - 2 * 86400 * 1000) / 1000),
          last_at: Math.floor((now - 2 * 86400 * 1000) / 1000),
          severity: "critical",
          source: "UPS",
          title: "市电中断",
          detail: "UPS 切换电池",
        },
      ],
    });
    expect(m.recent_total).toBe(2);
    expect(m.stored_days).toBe(2);
    expect(m.fingerprint).toBe("a41f");
    expect(m.recent[0]).toMatchObject({
      id: "b",
      source: "WAN1",
      severity: "warning",
      summary: "探测超时 · 已自动恢复",
    });
    expect(m.recent[0].time).toMatch(/^\d{2}:\d{2}$/);
    expect(m.recent[1].severity).toBe("critical");
    expect(m.summary).toContain("Ostium 26.14.0");
    expect(m.summary).toContain("host: 7B18");
    expect(m.summary).toContain("config.fingerprint: a41f");
    expect(m.summary).toContain("recent_events: 2");
  });

  it("摘要自动脱敏 URL 与敏感字段", () => {
    const raw = "订阅 https://example.com/sub?token=abc password=hunter2";
    const clean = sanitize_diagnostic(raw);
    expect(clean).not.toContain("https://");
    expect(clean).not.toContain("subscription");
    expect(clean).not.toContain("token=abc");
    expect(clean).not.toContain("hunter2");
    const m = diagnostics_model({
      alerts: [
        {
          id: "x",
          title: "配置拉取失败",
          detail: raw,
          severity: "warning",
          source: "系统",
        },
      ],
    });
    expect(m.summary).not.toContain("hunter2");
    expect(m.summary).not.toContain("https://");
  });
});

describe("主机与诊断路由闸（N76）", () => {
  it("/host 与 /system/diagnostics 都注册在受管路由里，页签不再落空", () => {
    expect(routerSource).toContain('path: "/host"');
    expect(routerSource).toContain('name: "routes.host"');
    expect(routerSource).toContain("component: Host");
    expect(routerSource).toContain('path: "/system/diagnostics"');
    expect(routerSource).toContain('name: "routes.diagnostics"');
    expect(routerSource).toContain("component: Diagnostics");
  });

  it("左栏服务组主机行落 /host，旧落点 /system/power-health 只归 HOST 页签", () => {
    const rows = RAIL_GROUPS.flatMap((g) => g.rows ?? []);
    const host = rows.find((r) => r.key === "host");
    expect(host?.name).toBe("routes.host");
    expect(rows.some((r) => r.name === "routes.power-health")).toBe(false);
  });

  it("主机页接真源接口且缺失态写未接入；诊断页只读真实事件并复制脱敏摘要", () => {
    expect(hostView).toContain("get_sysinfo");
    expect(hostView).toContain("interval_fetch_info");
    expect(hostView).toContain("get_power_health");
    expect(hostView).toContain("get_memory_modules");
    expect(hostView).toContain("get_gateway_status");
    expect(hostView).toContain("list_alerts");
    expect(hostView).toContain("host.unknown");
    expect(hostView).not.toContain("|| 0");

    expect(diagnosticsView).toContain("list_alerts");
    expect(diagnosticsView).toContain("list_config_revisions");
    expect(diagnosticsView).toContain("copy_with_fallback");
    expect(diagnosticsView).toContain("diagnostics.unknown");
    expect(diagnosticsView).not.toContain("|| 0");
  });

  it("两页都是纵向可滚布局并允许窄宽换行，不写死横向宽度", () => {
    for (const src of [hostView, diagnosticsView]) {
      expect(src).toContain("overflow-y: auto");
      expect(src).toContain("flex-wrap: wrap");
      expect(src).toContain("min-width: 0");
    }
  });
});
