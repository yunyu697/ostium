import { defineStore } from "pinia";
import { computed, ref } from "vue";

import {
  create_lldp_peer_claim,
  delete_lldp_peer_claim,
  get_lldp_neighbors,
  get_lldp_peer_diff,
  type LldpDiffLink,
  type LldpNeighbor,
  type LldpPeerDiff,
  type LldpSnapshot,
} from "@/api/systemLldp";
import type { Peer, PeerLink } from "@/lib/network/lldp_peers";

// LLDP 是周期发送的（通常 30 秒一次），15 秒拉一次就能在两轮内看到新邻居与过期。
const POLL_MS = 15_000;

export const useLldpStore = defineStore("lldp", () => {
  const snapshot = ref<LldpSnapshot | null>(null);
  const load_state = ref<"idle" | "loading" | "ready" | "failed">("idle");
  const error = ref<string>("");
  const active = ref(false);

  /** 差异清单：邻居 − 台账（未记录）、交集（已确认）、台账 − 邻居（已确认但看不见）。 */
  const diff = ref<LldpPeerDiff | null>(null);
  const diff_error = ref<string>("");
  const diff_pending = ref<"idle" | "loading" | "failed">("idle");
  const claiming = ref<string>("");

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

  /** 差异清单没读到时前端只显示「未读到」，不把空表当「没有差异」。 */
  const diff_counts = computed(() => {
    const counts = diff.value?.counts;
    return {
      neighbors: counts?.neighbors ?? 0,
      new_links: counts?.new_links ?? 0,
      confirmed: counts?.confirmed ?? 0,
      vanished: counts?.vanished ?? 0,
    };
  });

  /** 需要用户处理的条数：没记下来的线 + 记了但看不见的线。 */
  const pending_count = computed(
    () => diff_counts.value.new_links + diff_counts.value.vanished,
  );

  async function UPDATE_DIFF(): Promise<void> {
    diff_pending.value = "loading";
    try {
      diff.value = await get_lldp_peer_diff();
      diff_error.value = "";
      diff_pending.value = "idle";
    } catch (err: unknown) {
      const message =
        typeof err === "object" && err !== null && "message" in err
          ? String((err as { message?: unknown }).message ?? "")
          : "";
      diff_error.value = message || String(err);
      diff_pending.value = "failed";
    }
  }

  function claim_key(iface: string, chassis_id: string, port_id: string) {
    return `${iface}|${chassis_id}|${port_id}`;
  }

  /** 收编一条线：只写确认台账，不改接口配置。 */
  async function CLAIM_LINK(link: LldpDiffLink, note: string | null = null) {
    claiming.value = claim_key(link.iface, link.chassis_id, link.port_id);
    try {
      await create_lldp_peer_claim({
        iface: link.iface,
        chassis_id: link.chassis_id,
        chassis_kind: link.chassis_kind,
        port_id: link.port_id,
        port_kind: link.port_kind,
        system_name: link.system_name,
        note,
      });
      await UPDATE_DIFF();
    } finally {
      claiming.value = "";
    }
  }

  /** 拓扑对端节点上的直接收编：从合并后的 Peer/PeerLink 取字段，不依赖差异清单先到。 */
  async function CLAIM_PEER_LINK(
    peer: Pick<Peer, "chassis_id" | "chassis_kind" | "system_name">,
    link: Pick<PeerLink, "iface" | "port_id" | "port_kind">,
    note: string | null = null,
  ) {
    claiming.value = claim_key(link.iface, peer.chassis_id, link.port_id);
    try {
      await create_lldp_peer_claim({
        iface: link.iface,
        chassis_id: peer.chassis_id,
        chassis_kind: peer.chassis_kind,
        port_id: link.port_id,
        port_kind: link.port_kind,
        system_name: peer.system_name,
        note,
      });
      await UPDATE_DIFF();
    } finally {
      claiming.value = "";
    }
  }

  /** 撤销确认：线还在也只是回到「未记录」，不动物理连接。 */
  async function UNCLAIM_LINK(id: string) {
    claiming.value = id;
    try {
      await delete_lldp_peer_claim(id);
      await UPDATE_DIFF();
    } finally {
      claiming.value = "";
    }
  }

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
    void UPDATE_DIFF();
    timer = setInterval(() => {
      void UPDATE_INFO();
      void UPDATE_DIFF();
    }, POLL_MS);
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
    diff,
    diff_error,
    diff_pending,
    diff_counts,
    pending_count,
    claiming,
    UPDATE_INFO,
    UPDATE_DIFF,
    CLAIM_LINK,
    CLAIM_PEER_LINK,
    UNCLAIM_LINK,
    START,
    STOP,
  };
});
