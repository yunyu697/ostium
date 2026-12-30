import type { IfaceZoneType } from "@landscape-router/types/api/schemas";

/**
 * 改区域断线判据的纯函数层。
 *
 * 放这里而不是和 `useZoneChange` 同文件，是为了让单测只碰纯函数：
 * 同文件会连带把 naive-ui、axios、pinia store 全拉进测试进程（`localStorage` 直接炸）。
 */

export interface ZoneChangeRequest {
  ifaceName: string;
  zone: IfaceZoneType;
}

/** 是否需要为「会断线」单独征得确认。 */
export function needsLockoutConfirm(impact: {
  carries_current_session: boolean;
}): boolean {
  return impact.carries_current_session === true;
}

/**
 * 组装请求体。`confirm_lockout` 只在这里产生：它表达的是「操作员已经看过断线说明」，
 * 不是「前端认为没事」，所以只跟着预演结论走，调用方无权自己置 true。
 */
export function zoneChangeBody(
  request: ZoneChangeRequest,
  impact: { carries_current_session: boolean },
): { iface_name: string; zone: IfaceZoneType; confirm_lockout: boolean } {
  return {
    iface_name: request.ifaceName,
    zone: request.zone,
    confirm_lockout: needsLockoutConfirm(impact),
  };
}

/** 一句话摘要：哪个口、当前地址、来源地址。缺字段就没法解释判定。 */
export function lockoutSummary(impact: {
  iface_name: string;
  source: string;
  addresses: string[];
}): string {
  const addresses = impact.addresses.length ? impact.addresses.join(", ") : "—";
  return `${impact.iface_name} ${addresses} ↔ ${impact.source}`;
}
