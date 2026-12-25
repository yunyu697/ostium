import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  clear_mdns_reflect_events,
  get_mdns_reflect,
  save_mdns_reflect,
  type MdnsReflectConfig,
  type MdnsReflectView,
} from "@/api/systemMdnsReflect";

function clone(config: MdnsReflectConfig): MdnsReflectConfig {
  return {
    enabled: config.enabled,
    ifaces: [...config.ifaces],
    whitelist: [...config.whitelist],
    cache_ttl_secs: config.cache_ttl_secs,
    source_acl: {
      mode: config.source_acl.mode,
      entries: [...config.source_acl.entries],
    },
  };
}

export const useMdnsReflectStore = defineStore("mdns_reflect", () => {
  const view = ref<MdnsReflectView | null>(null);
  const draft = ref<MdnsReflectConfig | null>(null);
  const loading = ref(false);
  const saving = ref(false);
  const clearing = ref(false);
  const error = ref<string | null>(null);

  const available = computed(() => view.value !== null);
  const running = computed(() => view.value?.running ?? false);

  /** 有未保存的改动：轮询只刷新运行时读数，不回写草稿，免得打字打到一半被覆盖。 */
  const dirty = computed(
    () =>
      draft.value !== null &&
      view.value !== null &&
      JSON.stringify(draft.value) !== JSON.stringify(view.value.config),
  );

  function apply(next: MdnsReflectView) {
    view.value = next;
    if (!dirty.value) draft.value = clone(next.config);
  }

  async function load() {
    loading.value = true;
    error.value = null;
    try {
      const data = await get_mdns_reflect();
      view.value = data;
      draft.value = clone(data.config);
    } catch (e: any) {
      error.value = e?.message ?? String(e);
      view.value = null;
      draft.value = null;
    } finally {
      loading.value = false;
    }
  }

  /** 后台轮询入口：只更新读数与日志，草稿脏时不覆盖。 */
  async function refresh() {
    try {
      const data = await get_mdns_reflect();
      apply(data);
    } catch (e: any) {
      error.value = e?.message ?? String(e);
    }
  }

  async function save(): Promise<boolean> {
    if (!draft.value) return false;
    saving.value = true;
    error.value = null;
    try {
      const data = await save_mdns_reflect(draft.value);
      view.value = data;
      draft.value = clone(data.config);
      return true;
    } finally {
      saving.value = false;
    }
  }

  async function clearEvents(): Promise<boolean> {
    clearing.value = true;
    try {
      const data = await clear_mdns_reflect_events();
      apply(data);
      return true;
    } finally {
      clearing.value = false;
    }
  }

  return {
    view,
    draft,
    loading,
    saving,
    clearing,
    error,
    available,
    running,
    dirty,
    load,
    refresh,
    save,
    clearEvents,
  };
});
