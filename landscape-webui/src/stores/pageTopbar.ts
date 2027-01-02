import { reactive } from "vue";

export type PageTopbarTone = "ok" | "warn" | "bad" | "idle";

export interface PageTopbarAction {
  key: string;
  label: string;
  primary?: boolean;
  disabled?: boolean;
  loading?: boolean;
  onClick: () => void;
}

export interface PageTopbarMetric {
  key: string;
  label: string;
  value: string;
}

interface PageTopbarState {
  statusText: string;
  statusTone: PageTopbarTone;
  meta: string[];
  metrics: PageTopbarMetric[];
  note: string;
  actions: PageTopbarAction[];
  refresh: (() => void) | null;
}

export const page_topbar = reactive<PageTopbarState>({
  statusText: "",
  statusTone: "idle",
  meta: [],
  metrics: [],
  note: "",
  actions: [],
  refresh: null,
});

/** 页面把状态行与页头动作登记到全局顶条；离开页面时由页面清空。 */
export function set_page_topbar(patch: Partial<PageTopbarState>) {
  Object.assign(page_topbar, patch);
}

export function clear_page_topbar() {
  Object.assign(page_topbar, {
    statusText: "",
    statusTone: "idle",
    meta: [],
    metrics: [],
    note: "",
    actions: [],
    refresh: null,
  });
}
