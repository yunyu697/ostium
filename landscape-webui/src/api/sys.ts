import type {
  LandscapeStatus,
  LandscapeSystemInfo,
  Capability,
  HostMetricHistory,
} from "@landscape-router/types/api/schemas";
import axios from "axios";
import { applyInterceptors } from "@/api";
import { createLandscapeStatus } from "@/lib/sys";

import {
  getBasicSysInfo,
  getIntervalFetchInfo,
  getCpuCount,
  getCapabilities,
  getHostMetricHistory,
} from "@landscape-router/types/api/system-info/system-info";

const sysAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system", timeout: 15000 }),
);
const versionAxios = applyInterceptors(
  axios.create({ baseURL: "/api", timeout: 10000 }),
);

/** 面板自己的 systemd 单元状态（systemctl 直读，未收录进生成类型）。 */
export interface LandscapeUnitState {
  unit: string;
  active: string;
  enabled: string;
}

/** `GET /system/ports`：安装服务前先看端口归属。 */
export interface PortBind {
  proto: string;
  addr: string;
  process: string | null;
  pid: number | null;
}

export interface PortCheckItem {
  port: number;
  reserved: string | null;
  expected: string | null;
  state: "free" | "used" | "conflict";
  binds: PortBind[];
}

export interface PortCheckResp {
  checked: number[];
  items: PortCheckItem[];
}

/** `/api/version` 是部署指纹，不在 OpenAPI 生成类型里，手工声明。
 *  `started_at` 是服务进程启动时间（秒），不是系统开机时间。 */
export interface LandscapeVersionInfo {
  version: string;
  git: string | null;
  /** 静态页自报的提交号（部署时写进 web-git.txt）；web-only 换版后它与 git 会不同 */
  web_git: string | null;
  web_index_sha256: string | null;
  started_at: number;
}

export async function get_sysinfo(): Promise<LandscapeSystemInfo> {
  return await getBasicSysInfo();
}

/** 版本面板用 git / 静态页两个 sha 判断前后端是否同一次发布。 */
export async function get_version_info(): Promise<LandscapeVersionInfo | null> {
  try {
    const data = (await versionAxios.get("/version", {
      silent: true,
    } as never)) as unknown as LandscapeVersionInfo;
    return data;
  } catch {
    return null;
  }
}

/** 服务被 systemd 停掉/崩溃时，采样仍在跑，概览需要单独问一次 systemctl。 */
export async function get_service_state(): Promise<LandscapeUnitState> {
  const res: any = await sysAxios.get("/info/service");
  return (
    res?.data ?? {
      unit: "ostium.service",
      active: "unknown",
      enabled: "unknown",
    }
  );
}

export async function get_capabilities(): Promise<Capability[]> {
  return await getCapabilities({ silent: true });
}

/** 端口占用只读；不传 ports 时后端检查 53/80/443/1883/8123/3000/8086/9993/41641。 */
export async function get_port_owners(
  ports?: number[],
): Promise<PortCheckResp> {
  const res: any = await sysAxios.get("/ports", {
    params: ports && ports.length ? { ports: ports.join(",") } : {},
    silent: true,
  } as never);
  return res?.data ?? res ?? { checked: [], items: [] };
}

export async function interval_fetch_info(): Promise<LandscapeStatus> {
  const data = await getIntervalFetchInfo();
  return createLandscapeStatus(data);
}

/** CPU / 内存常驻历史；后端 3 s 一点、20 点窗口，刷新也不归零。 */
export async function get_host_metric_history(): Promise<HostMetricHistory> {
  return getHostMetricHistory({ silent: true });
}

export async function get_cpu_count(): Promise<number> {
  return await getCpuCount();
}
