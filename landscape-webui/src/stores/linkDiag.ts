import { defineStore } from "pinia";
import { computed, ref } from "vue";

import {
  get_link_diagnostics,
  type LinkDiagnosticsSnapshot,
  type LinkInterface,
} from "@/api/systemLinkDiagnostics";

const POLL_MS = 15_000;

export const useLinkDiagStore = defineStore("link_diag", () => {
  const snapshot = ref<LinkDiagnosticsSnapshot | null>(null);
  const load_state = ref<"idle" | "loading" | "ready" | "failed">("idle");
  const error = ref<string>("");
  const active = ref(false);

  let timer: ReturnType<typeof setInterval> | undefined;
  let pending: Promise<void> | undefined;

  const by_name = computed(() => {
    const map = new Map<string, LinkInterface>();
    for (const iface of snapshot.value?.interfaces ?? []) {
      map.set(iface.name, iface);
    }
    return map;
  });

  const history_by_iface = computed(() => {
    const map = new Map<string, LinkDiagnosticsSnapshot["history"]>();
    for (const event of snapshot.value?.history ?? []) {
      const events = map.get(event.iface) ?? [];
      events.push(event);
      map.set(event.iface, events);
    }
    // Backend appends events in observation order; newest first for the panel.
    for (const [name, events] of map) {
      map.set(name, [...events].reverse());
    }
    return map;
  });

  function get_by_name(name: string): LinkInterface | undefined {
    return by_name.value.get(name);
  }

  function get_history(name: string): LinkDiagnosticsSnapshot["history"] {
    return history_by_iface.value.get(name) ?? [];
  }

  async function UPDATE_INFO(): Promise<void> {
    if (pending !== undefined) {
      return pending;
    }
    load_state.value = "loading";
    pending = get_link_diagnostics()
      .then((next) => {
        snapshot.value = next;
        error.value = next.read_error ?? "";
        load_state.value = "ready";
      })
      .catch((err: unknown) => {
        const message =
          typeof err === "object" && err !== null && "message" in err
            ? String((err as { message?: unknown }).message ?? "")
            : "";
        error.value = message || String(err);
        load_state.value = "failed";
      })
      .finally(() => {
        pending = undefined;
      });
    return pending;
  }

  function START() {
    if (active.value) {
      return;
    }
    active.value = true;
    void UPDATE_INFO();
    timer = setInterval(() => void UPDATE_INFO(), POLL_MS);
  }

  function STOP() {
    active.value = false;
    if (timer !== undefined) {
      clearInterval(timer);
      timer = undefined;
    }
  }

  return {
    snapshot,
    load_state,
    error,
    active,
    by_name,
    history_by_iface,
    get_by_name,
    get_history,
    UPDATE_INFO,
    START,
    STOP,
  };
});
