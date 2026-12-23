import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  get_observability,
  save_observability,
  test_observability,
  type FlowConfigPayload,
  type ObservabilityPayload,
  type ObservabilitySnapshot,
  type ProbeOutcome,
  type SnmpConfigPayload,
  type SyslogConfigPayload,
} from "@/api/systemObservability";

function from_snapshot(snapshot: ObservabilitySnapshot): ObservabilityPayload {
  const {
    community_configured,
    auth_secret_configured,
    priv_secret_configured,
    runtime,
    ...snmp
  } = snapshot.snmp;
  const { runtime: _syslogRuntime, ...syslog } = snapshot.syslog;
  const { runtime: _flowRuntime, ...flow } = snapshot.flow;
  // 三个口令字段一律留空提交：后端把空串理解成「保留已存的值」。
  return {
    snmp: { ...snmp, community: "", v3_auth_secret: "", v3_priv_secret: "" },
    syslog,
    flow,
  };
}

export const useObservabilityStore = defineStore("observability", () => {
  const snapshot = ref<ObservabilitySnapshot | null>(null);
  const draft = ref<ObservabilityPayload | null>(null);
  const loading = ref(false);
  const saving = ref(false);
  const error = ref<string | null>(null);
  const testing = ref(false);
  const last_probe = ref<{
    kind: "snmp" | "syslog" | "flow";
    result: ProbeOutcome;
  } | null>(null);

  const available = computed(() => snapshot.value !== null);
  const load_error = computed(() => snapshot.value?.config_load_error ?? null);

  async function load() {
    loading.value = true;
    error.value = null;
    try {
      const data = await get_observability();
      snapshot.value = data;
      draft.value = from_snapshot(data);
    } catch (e: any) {
      error.value = e?.message ?? String(e);
      snapshot.value = null;
      draft.value = null;
    } finally {
      loading.value = false;
    }
  }

  async function save(): Promise<boolean> {
    if (!draft.value) return false;
    saving.value = true;
    try {
      const data = await save_observability(draft.value);
      snapshot.value = data;
      draft.value = from_snapshot(data);
      return true;
    } finally {
      saving.value = false;
    }
  }

  async function probe(
    kind: "snmp" | "syslog" | "flow",
  ): Promise<ProbeOutcome | null> {
    if (!draft.value) return null;
    testing.value = true;
    last_probe.value = null;
    try {
      const result = await test_observability(kind, draft.value);
      last_probe.value = { kind, result };
      return result;
    } finally {
      testing.value = false;
    }
  }

  function snmp(): SnmpConfigPayload | null {
    return draft.value?.snmp ?? null;
  }
  function syslog(): SyslogConfigPayload | null {
    return draft.value?.syslog ?? null;
  }
  function flow(): FlowConfigPayload | null {
    return draft.value?.flow ?? null;
  }

  return {
    snapshot,
    draft,
    loading,
    saving,
    testing,
    error,
    available,
    load_error,
    last_probe,
    load,
    save,
    probe,
    snmp,
    syslog,
    flow,
  };
});
