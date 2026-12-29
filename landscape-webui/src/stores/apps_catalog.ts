import { defineStore } from "pinia";

import { list_apps, type AppSummary } from "@/api/apps";
import { orderApps } from "@/lib/apps/order";

/**
 * 应用目录：侧边栏的子菜单和「应用管理」页读的是同一份。
 *
 * 侧边栏只关心「哪些应用启用了」，但顺序要跟卡片一致，
 * 所以这里存整份 summary，排序统一交给 orderApps，别在两处各排一次。
 */

// 侧边栏挂载和页面挂载几乎同时触发 LOAD，不能让后到的那次空手而归：
// 复用在途请求，谁先来谁发，其余都等同一个结果。
let inflight: Promise<void> | null = null;

/** 首屏那次读取失败时，隔多久重试一次（毫秒）。见 LOAD 里的说明。 */
const RETRY_DELAY_MS = 400;

export const useAppsCatalog = defineStore("apps-catalog", {
  state: () => ({
    apps: [] as AppSummary[],
    loaded: false,
    loading: false,
    /** 最近一次读取失败的原因；空串表示没有失败。不许在这里静默：读不到要能被看见。 */
    error: "",
  }),
  getters: {
    ordered: (state): AppSummary[] => orderApps(state.apps),
    /** 侧边栏要挂的应用，顺序与卡片一致 */
    enabledKinds(): string[] {
      return this.ordered.filter((a) => a.enabled).map((a) => a.kind as string);
    },
    runningCount: (state) => state.apps.filter((a) => a.running).length,
  },
  actions: {
    async LOAD(force = false) {
      if (inflight) return inflight;
      if (this.loaded && !force) return;
      this.loading = true;
      inflight = (async () => {
        try {
          this.apps = await this.fetchOnce();
          this.loaded = true;
          this.error = "";
        } catch (e) {
          // 首屏有一次已知竞态：面板刚启动 / 刚切 token 时，这个读请求可能比
          // 会话查询更早落地，被 401 拒掉。以前这里静默留空，结果整组应用行
          // 从侧栏永久消失，界面还剩一个「应用 0」冒充真实读数。
          // 现在记下原因并重试一次；两次都失败才算真失败，且在左栏显示「未取到」。
          this.error = describe(e);
          try {
            await sleep(RETRY_DELAY_MS);
            this.apps = await this.fetchOnce();
            this.loaded = true;
            this.error = "";
          } catch (e2) {
            this.error = describe(e2);
          }
        } finally {
          this.loading = false;
        }
      })();
      try {
        await inflight;
      } finally {
        inflight = null;
      }
    },
    async fetchOnce(): Promise<AppSummary[]> {
      const list = await list_apps();
      // 空列表也要落下来：用户把所有应用都停用时，侧边栏应当回到只剩「应用管理」
      return Array.isArray(list) ? list : [];
    },
  },
});

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function describe(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  try {
    return JSON.stringify(e).slice(0, 200);
  } catch {
    return String(e);
  }
}
