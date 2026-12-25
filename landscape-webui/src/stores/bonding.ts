import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  create_bonding,
  delete_bonding,
  get_bonding,
  type BondCreateInput,
  type BondView,
  type BondingSnapshot,
} from "@/api/systemBonding";

export const useBondingStore = defineStore("bonding", () => {
  const view = ref<BondingSnapshot | null>(null);
  const loading = ref(false);
  const saving = ref(false);
  const error = ref<string | null>(null);

  const available = computed(() => view.value !== null);
  const bond = computed<BondView | null>(() => view.value?.bond ?? null);

  async function load() {
    loading.value = true;
    error.value = null;
    try {
      view.value = await get_bonding();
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
      view.value = await get_bonding();
    } catch (e: any) {
      error.value = e?.message ?? String(e);
    }
  }

  async function create(input: BondCreateInput): Promise<boolean> {
    saving.value = true;
    error.value = null;
    try {
      await create_bonding(input);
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
      await delete_bonding();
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
    bond,
    load,
    refresh,
    create,
    remove,
  };
});
