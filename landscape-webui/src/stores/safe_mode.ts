import { defineStore } from "pinia";
import { computed, ref } from "vue";

import {
  confirmSafeMode,
  getSafeMode,
  heartbeatSafeMode,
  rollbackSafeMode,
  type SafeModeStatus,
} from "@/api/safeMode";

export const useSafeModeStore = defineStore("safe_mode", () => {
  const status = ref<SafeModeStatus | null>(null);
  const deadline_ms = ref(0);
  const now = ref(Date.now());
  const busy = ref(false);
  const error = ref("");

  let poll_timer: number | null = null;
  let heartbeat_timer: number | null = null;
  let clock_timer: number | null = null;
  let running = false;

  const session = computed(() => status.value?.session ?? null);
  const active = computed(() => Boolean(status.value?.active && session.value));
  const applied = computed(() => session.value?.state === "applied");
  const seconds_left = computed(() =>
    Math.max(0, Math.ceil((deadline_ms.value - now.value) / 1000)),
  );
  const critical = computed(
    () => active.value && applied.value && seconds_left.value <= 15,
  );

  function adopt(next: SafeModeStatus) {
    status.value = next;
    deadline_ms.value = Date.now() + Math.max(0, next.seconds_left) * 1000;
  }

  async function refresh() {
    try {
      adopt(await getSafeMode());
      error.value = "";
    } catch (err: any) {
      error.value = String(err?.message ?? err);
    }
  }

  async function heartbeat() {
    const current = session.value;
    if (!active.value || !current) return;
    try {
      adopt(await heartbeatSafeMode(current.id));
    } catch {
      // A failed heartbeat is expected while the service restarts. Keep the
      // local countdown and let the next refresh pick up the new session.
    }
  }

  async function start() {
    busy.value = true;
    try {
      adopt(await getSafeMode());
      error.value = "";
    } finally {
      busy.value = false;
    }
  }

  async function confirm() {
    const current = session.value;
    if (!current) return false;
    busy.value = true;
    try {
      adopt(await confirmSafeMode(current.id));
      return true;
    } catch {
      return false;
    } finally {
      busy.value = false;
    }
  }

  async function rollback() {
    const current = session.value;
    if (!current) return false;
    busy.value = true;
    try {
      adopt(await rollbackSafeMode(current.id));
      return true;
    } catch {
      return false;
    } finally {
      busy.value = false;
    }
  }

  function START_POLLING() {
    if (running) return;
    running = true;
    void refresh();
    clock_timer = window.setInterval(() => {
      now.value = Date.now();
    }, 1000);
    poll_timer = window.setInterval(() => {
      if (document.hidden) return;
      void refresh();
    }, 15000);
    heartbeat_timer = window.setInterval(() => {
      if (document.hidden) return;
      if (!active.value || seconds_left.value <= 0) return;
      void heartbeat();
    }, 10000);
  }

  function STOP_POLLING() {
    running = false;
    if (clock_timer) window.clearInterval(clock_timer);
    if (poll_timer) window.clearInterval(poll_timer);
    if (heartbeat_timer) window.clearInterval(heartbeat_timer);
    clock_timer = null;
    poll_timer = null;
    heartbeat_timer = null;
  }

  return {
    status,
    session,
    active,
    applied,
    seconds_left,
    critical,
    busy,
    error,
    refresh,
    start,
    heartbeat,
    confirm,
    rollback,
    START_POLLING,
    STOP_POLLING,
  };
});
