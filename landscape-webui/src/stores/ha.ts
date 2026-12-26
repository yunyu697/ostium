import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  create_ha,
  delete_ha,
  get_ha,
  type HaCreateInput,
  type HaSnapshot,
  type HaView,
} from "@/api/systemHa";

export const useHaStore = defineStore("ha", () => {
  const view = ref<HaSnapshot | null>(null);
  const loading = ref(false);
  const saving = ref(false);
  const error = ref<string | null>(null);

  const available = computed(() => view.value !== null);
  const cluster = computed<HaView | null>(() => view.value?.ha ?? null);

  async function load() {
    loading.value = true;
    error.value = null;
    try {
      view.value = await get_ha();
    } catch (e: any) {
      error.value = e?.message ?? String(e);
      view.value = null;
    } finally {
      loading.value = false;
    }
  }

  /** 只刷现场读数：表单里用户填的东西在组件内，不经过这里回写。 */
  async function refresh() {
    try {
      view.value = await get_ha();
    } catch (e: any) {
      error.value = e?.message ?? String(e);
    }
  }

  async function create(input: HaCreateInput): Promise<boolean> {
    saving.value = true;
    error.value = null;
    try {
      await create_ha(input);
      await refresh();
      return true;
    } finally {
      saving.value = false;
    }
  }

  async function remove(): Promise<boolean> {
    saving.value = true;
    error.value = null;
    try {
      await delete_ha();
      await refresh();
      return true;
    } finally {
      saving.value = false;
    }
  }

  return {
    view,
    loading,
    saving,
    error,
    available,
    cluster,
    load,
    refresh,
    create,
    remove,
  };
});
