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

/** `/api/version` 是部署指纹，不在 OpenAPI 生成类型里，手工声明。
 *  `started_at` 是服务进程启动时间（秒），不是系统开机时间。 */
export interface LandscapeVersionInfo {
  version: string;
  git: string | null;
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
      unit: "landscape.service",
      active: "unknown",
      enabled: "unknown",
    }
  );
}

export async function get_capabilities(): Promise<Capability[]> {
  return await getCapabilities({ silent: true });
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
