import { change_zone, preview_zone_change } from "@/api/network";
import { unwrap_body } from "@/lib/http/body";
import type { ZoneChangePreview } from "@landscape-router/types/api/schemas";
import type { IfaceZoneType } from "@landscape-router/types/api/schemas";
import { useDialog } from "naive-ui";
import { h } from "vue";
import { useI18n } from "vue-i18n";
import {
  lockoutSummary,
  needsLockoutConfirm,
  zoneChangeBody,
  type ZoneChangeRequest,
} from "./zoneChangePolicy";

export { lockoutSummary, needsLockoutConfirm, zoneChangeBody };
export type { ZoneChangeRequest };

/**
 * 「改区域」的唯一写出口。
 *
 * 冲突本身在 L3 就已判定（R2-b 的 C7）：改区会把该口的 L3 地址拆掉，
 * 所以**承载当前面板会话的那个口**改区 = 当场把自己切掉，而仓库里没有任何一处
 * 守卫知道「管理面」这回事（三目录 grep `management_iface` 零命中）。
 *
 * 判据放在后端（按内核地址前缀套请求源地址），前端这里只做两件事：
 *   1. 写之前拿 `POST /interfaces/zone/preview` 问一句「这个口承载我这个会话吗」；
 *   2. 承载时把「会立刻断线」摆到操作员眼前，看过才置 `confirm_lockout`。
 *
 * 四个调用点（区域弹窗、接口设置表单、拓扑连线草稿、PPPoE 建链）都只走这里，
 * 不许再直接调 `change_zone` —— 绕过去的那条路后端会 409，但界面就少了一次说明。
 */

export function useZoneChange() {
  const dialog = useDialog();
  const { t } = useI18n();

  function zoneLabel(zone: IfaceZoneType): string {
    if (zone === "undefined") return t("interface.zone_undefined");
    return String(zone).toUpperCase();
  }

  async function preview(
    request: ZoneChangeRequest,
  ): Promise<ZoneChangePreview> {
    const raw = await preview_zone_change({
      iface_name: request.ifaceName,
      zone: request.zone,
    });
    return unwrap_body<ZoneChangePreview>(raw);
  }

  function askLockout(
    request: ZoneChangeRequest,
    impact: ZoneChangePreview,
  ): Promise<boolean> {
    return new Promise((resolve) => {
      let settled = false;
      const finish = (value: boolean) => {
        if (settled) return;
        settled = true;
        resolve(value);
      };
      dialog.warning({
        title: t("interface.zone_change_lockout_title"),
        content: () =>
          h("div", { style: "line-height: 1.7" }, [
            h(
              "p",
              t("interface.zone_change_lockout_body", {
                iface: impact.iface_name,
                zone: zoneLabel(request.zone),
                source: impact.source,
                addresses: impact.addresses.length
                  ? impact.addresses.join(", ")
                  : "—",
              }),
            ),
            h(
              "p",
              { style: "color: var(--ostium-text-secondary)" },
              lockoutSummary(impact),
            ),
            h(
              "p",
              { style: "color: var(--ostium-text-secondary); font-size: 12px" },
              t("interface.zone_change_lockout_basis", {
                source: impact.source,
              }),
            ),
          ]),
        positiveText: t("interface.zone_change_lockout_continue"),
        negativeText: t("common.cancel"),
        onPositiveClick: () => finish(true),
        onNegativeClick: () => finish(false),
        onClose: () => finish(false),
        onMaskClick: () => finish(false),
      });
    });
  }

  /**
   * 写一次改区。返回 `true` = 已写入；`false` = 操作员在断线确认框上取消（未发请求）。
   * 后端 409、网络错误等照旧抛出去，由拦截器按 error_id 弹一次。
   */
  async function submitZoneChange(
    request: ZoneChangeRequest,
    options: { alreadyConfirmed?: boolean } = {},
  ): Promise<boolean> {
    const impact = await preview(request);
    if (needsLockoutConfirm(impact) && !options.alreadyConfirmed) {
      const confirmed = await askLockout(request, impact);
      if (!confirmed) return false;
    }
    await change_zone(zoneChangeBody(request, impact));
    return true;
  }

  return { preview, submitZoneChange, zoneLabel };
}
