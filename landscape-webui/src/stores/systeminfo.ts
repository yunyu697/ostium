import type {
  HostMetricHistory,
  LandscapeStatus,
} from "@landscape-router/types/api/schemas";
import { interval_fetch_info, get_host_metric_history } from "@/api/sys";
import { createLandscapeStatus } from "@/lib/sys";
import { defineStore } from "pinia";
import { ref } from "vue";

const EMPTY_HISTORY: HostMetricHistory = {
  interval_ms: 3_000,
  capacity: 20,
  samples: [],
};

export const useSysInfo = defineStore("sysinfo", () => {
  const router_status = ref<LandscapeStatus>(createLandscapeStatus());

  const lastSampleAt = ref<number>();
  const sampleFailed = ref(false);
  /** 后端常驻的 CPU / 内存历史；刷新、切页都读这一份。 */
  const hostHistory = ref<HostMetricHistory>(EMPTY_HISTORY);

  async function UPDATE_INFO() {
    try {
      const [status, history] = await Promise.all([
        interval_fetch_info(),
        get_host_metric_history().catch(() => null),
      ]);
      router_status.value = status;
      if (history) hostHistory.value = history;
      lastSampleAt.value = Date.now();
      sampleFailed.value = false;
    } catch (error) {
      sampleFailed.value = true;
      throw error;
    }
  }

  return {
    router_status,
    lastSampleAt,
    sampleFailed,
    hostHistory,
    UPDATE_INFO,
  };
});
