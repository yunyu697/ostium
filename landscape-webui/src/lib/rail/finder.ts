import type { RailFilter, RailRow } from "@/router/object_tree";

export type RailFinderStatus = "active" | "standby" | "error" | "stopped";

export interface RailFinderItem {
  key: string;
  groupKey: string;
  groupLabelKey: string;
  row: RailRow;
  status: RailFinderStatus;
  searchText: string;
}

/** 对象状态只按行上已有事实推断，不给没有数据的行编状态。 */
export function finderStatusOf(
  row: RailRow,
  appRunning: boolean,
  appLoadFailed = false,
): RailFinderStatus {
  if (appLoadFailed) return "error";
  if (row.standby === true) return "standby";
  if (row.filter === "app" && !appRunning) return "stopped";
  return "active";
}

export function finderItemMatches(
  item: RailFinderItem,
  type: "all" | RailFilter,
  status: "all" | RailFinderStatus,
  query: string,
): boolean {
  if (type !== "all" && item.row.filter !== type) return false;
  if (status !== "all" && item.status !== status) return false;
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return item.searchText.includes(q);
}
