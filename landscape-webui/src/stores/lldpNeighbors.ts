import { defineStore } from "pinia";
import { computed, ref } from "vue";

import {
  get_lldp_neighbors,
  type LldpNeighbor,
  type LldpSnapshot,
} from "@/api/systemLldp";

// LLDP 是周期发送的（通常 30 秒一次），15 秒拉一次就能在两轮内看到新邻居与过期。
const POLL_MS = 15_000;

export const useLldpStore = defineStore("lldp", () => {
  const snapshot = ref<LldpSnapshot | null>(null);
  const load_state = ref<"idle" | "loading" | "ready" | "failed">("idle");
  const error = ref<string>("");
  const active = ref(false);

  let timer: ReturnType<typeof setInterval> | undefined;
  let pending: Promise<void> | undefined;

  const neighbors = computed<LldpNeighbor[]>(
    () => snapshot.value?.neighbors ?? [],
  );

  /** 没有邻居时的原因要分开说：平台不支持 / 没在监听 / 监听了但没人发。 */
  const empty_reason = computed<
    "unsupported" | "not_listening" | "silent" | null
  >(() => {
    const snap = snapshot.value;
    if (snap === null) return null;
    if (!snap.supported) return "unsupported";
    if (snap.listening === 0) return "not_listening";
    return snap.neighbors.length === 0 ? "silent" : null;
  });

  const listening_names = computed<string[]>(() =>
    (snapshot.value?.ifaces ?? [])
      .filter((i) => i.listening)
      .map((i) => i.name),
  );

  const failed_ifaces = computed(() =>
    (snapshot.value?.ifaces ?? []).filter((i) => !i.listening && i.last_error),
  );

  async function UPDATE_INFO(): Promise<void> {
    if (pending !== undefined) {
      return pending;
    }
    load_state.value = "loading";
    pending = get_lldp_neighbors()
      .then((next) => {
        snapshot.value = next;
        error.value = next.last_error ?? "";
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
    neighbors,
    empty_reason,
    listening_names,
    failed_ifaces,
    UPDATE_INFO,
    START,
    STOP,
  };
});
