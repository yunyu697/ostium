<script setup lang="ts">
import { Close, Locked } from "@vicons/carbon";
import InterfaceServices from "./InterfaceServices.vue";
import PhysicalLinkSection from "./PhysicalLinkSection.vue";
import TopologyLinkOps from "./TopologyLinkOps.vue";
import BridgeCreateModal from "@/components/iface/BridgeCreateModal.vue";
import PPPDCreateConfigModal from "@/components/pppd/CreatePPPDConfigModal.vue";
import IfaceChangeZone from "@/components/iface/IfaceChangeZone.vue";
import IfaceCpuSoftBalance from "@/components/iface/IfaceCpuSoftBalance.vue";
import IfaceDisableGuardModal from "@/components/iface/IfaceDisableGuardModal.vue";
import {
  add_controller,
  change_iface_boot_status,
  change_iface_status,
  delete_bridge,
} from "@/api/network";
import { get_wan_link_runtime_status } from "@/api/services/wan_link";
import { NetDev } from "@/lib/network/dev";
import {
  formatHealthRuntime,
  formatPdRuntime,
  formatServiceStatus,
  formatV4Runtime,
  type RuntimeDisplay,
  type RuntimeMask,
  type RuntimeT,
} from "@/lib/wan/wan_runtime";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import type {
  PdLease,
  WanLinkSectionsSnapshot,
} from "@landscape-router/types/api/schemas";
import {
  bridgeMembers,
  buildWiringPlan,
  draftChanged,
  initialDraft,
  readWiring,
  uplinkVerdict,
  type WiringDir,
  type WiringDraft,
  type WiringOwn,
} from "@/lib/network/wiring";
import { ServiceExhibitSwitch } from "@/lib/network/services";
import { useZoneChange } from "@/lib/network/zoneChange";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useTopologyPeerStore } from "@/stores/topologyPeers";
import { useWanLinkStore } from "@/stores/wan_link";
import { useDialog, useMessage, useThemeVars } from "naive-ui";
import { changeColor } from "seemly";
import { computed, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

const props = withDefaults(
  defineProps<{
    node: NetDev;
    inDrawer?: boolean;
    readonly?: boolean;
    show_readonly_banner?: boolean;
    peer_selectable?: boolean;
  }>(),
  { show_readonly_banner: true, peer_selectable: false },
);

const emit = defineEmits<{
  close: [];
  "select-peer": [id: string];
}>();

const { t, te } = useI18n();
const dialog = useDialog();
const message = useMessage();
const { submitZoneChange } = useZoneChange();
const frontEndStore = useFrontEndStore();
const ifaceNodeStore = useIfaceNodeStore();
const themeVars = useThemeVars();
const show_zone_change = ref(false);
const show_cpu_balance_btn = ref(false);
const show_pppd_create = ref(false);
const show_bridge_create = ref(false);
const delete_loading = ref(false);
const disable_guard_modal = ref<InstanceType<
  typeof IfaceDisableGuardModal
> | null>(null);

const wiring_draft = ref<WiringDraft>({
  own: "core",
  dir: "down",
  bridge_name: null,
  detach: [],
});
const wiring_saving = ref(false);
const wiring_error = ref<string | undefined>(undefined);
const wiring_break_parent = ref(false);

const wiring_bridges = computed(() =>
  ifaceNodeStore.bridges.map((bridge) => ({
    name: bridge.label,
    ifindex: bridge.ifindex,
  })),
);

/**
 * 应用接线（mihomo / sing-box / tailscale）由后端 app_wiring 锁定，`readonly` 恒为 true。
 * 这类 TUN 的归属、子网、端口都是应用安装时生成的，用户只操作应用本身，不能在这里改接线。
 */
const app_wiring = computed(() =>
  ifaceNodeStore.app_wiring_by_iface.get(props.node.name),
);
const is_app_wired = computed(() => app_wiring.value !== undefined);
const app_wiring_state = computed(() => {
  const state = app_wiring.value?.state;
  if (!state) {
    return t("topology.panel.app_wiring_unknown");
  }
  return t(`topology.panel.app_wiring_state_${state}`);
});
const wiring_section_note = computed(() =>
  is_app_wired.value
    ? t("topology.panel.app_wiring_section_note")
    : t("topology.panel.wiring_note"),
);

function resetWiringDraft() {
  wiring_draft.value = initialDraft(props.node, wiring_bridges.value);
  wiring_error.value = undefined;
  wiring_break_parent.value = false;
}

watch(() => props.node.index, resetWiringDraft, { immediate: true });

const show_switch = computed(() => new ServiceExhibitSwitch(props.node));

const wanLinkStore = useWanLinkStore();
const peerStore = useTopologyPeerStore();
const node_link = computed(
  () => wanLinkStore.RESOLVE_NODE_LINK(props.node.name).value,
);
const node_peers = computed(
  () => peerStore.by_iface.get(props.node.name) ?? [],
);
const net_settings_href = computed(
  () => `/net-settings?iface=${encodeURIComponent(props.node.name)}`,
);

const runtime_snapshot = ref<WanLinkSectionsSnapshot | undefined>(undefined);
const runtime_state = ref<"pending" | "ok" | "not_running" | "unavailable">(
  "pending",
);
let runtime_timer: ReturnType<typeof setInterval> | undefined;

const runtime_rt: RuntimeT = (key, params) => t(key, params ?? {});
const runtime_mask: RuntimeMask = (value) =>
  frontEndStore.MASK_INFO(value) || value;

async function refresh_runtime_status(link_id: string) {
  try {
    const snapshot = await get_wan_link_runtime_status(link_id);
    if (node_link.value?.id !== link_id) {
      return;
    }
    runtime_snapshot.value = snapshot;
    runtime_state.value = "ok";
  } catch (err) {
    if (node_link.value?.id !== link_id) {
      return;
    }
    runtime_state.value =
      (err as { error_id?: string })?.error_id === "service.config_not_found"
        ? "not_running"
        : "unavailable";
  }
}

watch(
  () => node_link.value?.id,
  (link_id) => {
    if (runtime_timer !== undefined) {
      clearInterval(runtime_timer);
      runtime_timer = undefined;
    }
    runtime_snapshot.value = undefined;
    runtime_state.value = "pending";
    if (link_id !== undefined) {
      void refresh_runtime_status(link_id);
      runtime_timer = setInterval(
        () => void refresh_runtime_status(link_id),
        2000,
      );
    }
  },
  { immediate: true },
);

onUnmounted(() => {
  if (runtime_timer !== undefined) {
    clearInterval(runtime_timer);
  }
});

function deviceKindText(kind: NetDev["dev_kind"]): string | undefined {
  if (kind === null || kind === undefined) {
    return undefined;
  }
  const text = typeof kind === "string" ? kind : kind.other;
  return text === "" || text === "unknow" ? undefined : text;
}

const device_type_label = computed(() => {
  if (props.node.dev_kind === "tun") {
    return "TUN";
  }
  const type = displayValue(props.node.dev_type);
  const kind = deviceKindText(props.node.dev_kind);
  if (kind === undefined || kind === type) {
    return type;
  }
  return `${type}/${kind}`;
});

interface RuntimeRow {
  label: string;
  display: RuntimeDisplay;
  details?: string[];
  time?: number;
  time_label?: string;
}

function v4_lease_secs(rt: WanLinkSectionsSnapshot["v4"]): number | undefined {
  if (rt.t === "dhcp" && "bound" in rt) {
    return rt.bound.lease_secs;
  }
  return undefined;
}

function v4_connected_secs(
  rt: WanLinkSectionsSnapshot["v4"],
): number | undefined {
  let connected_at: number | undefined;
  if (rt.t === "pppoe" && "online" in rt) {
    connected_at = rt.online.connected_at;
  } else if (rt.t === "pppd" && "online" in rt) {
    connected_at = rt.online.connected_at;
  }
  if (connected_at === undefined || !Number.isFinite(connected_at)) {
    return undefined;
  }
  return Math.max(0, Math.floor((Date.now() - connected_at) / 1000));
}

function pd_lease(rt: WanLinkSectionsSnapshot["pd"]): PdLease | undefined {
  if (typeof rt === "string") {
    return undefined;
  }
  if ("bound" in rt) {
    return rt.bound;
  }
  if ("renewing" in rt) {
    return rt.renewing;
  }
  if ("rebinding" in rt) {
    return rt.rebinding;
  }
  return undefined;
}

const runtime_rows = computed<RuntimeRow[]>(() => {
  const link = node_link.value;
  const snapshot = runtime_snapshot.value;
  if (link === undefined || snapshot === undefined) {
    return [];
  }
  const rows: RuntimeRow[] = [];
  if (link.v4.enable) {
    const connected_secs = v4_connected_secs(snapshot.v4);
    rows.push({
      label: t("topology.panel.runtime_v4"),
      display: formatV4Runtime(snapshot.v4, runtime_rt, runtime_mask),
      time: v4_lease_secs(snapshot.v4) ?? connected_secs,
      time_label:
        connected_secs === undefined
          ? undefined
          : t("topology.panel.runtime_connected"),
    });
  }
  if (link.pd.enable) {
    const lease = pd_lease(snapshot.pd);
    if (lease?.wan_ip) {
      rows.push({
        label: t("topology.panel.runtime_ipv6"),
        display: { text: runtime_mask(lease.wan_ip), tone: "success" },
      });
    }
    rows.push({
      label: t("topology.panel.runtime_pd"),
      display: formatPdRuntime(snapshot.pd, runtime_rt, runtime_mask),
      time: lease?.preferred_secs,
    });
  }
  if (link.nat.enable) {
    rows.push({
      label: t("topology.panel.runtime_nat4"),
      display: formatServiceStatus(snapshot.nat4, runtime_rt),
    });
  }
  if (link.nat.enable && link.pd.enable) {
    rows.push({
      label: t("topology.panel.runtime_nat6"),
      display: formatServiceStatus(snapshot.nat6, runtime_rt),
    });
  }
  if (link.mss.enable) {
    rows.push({
      label: t("topology.panel.runtime_mss"),
      display: formatServiceStatus(snapshot.mss, runtime_rt),
    });
  }
  if (link.firewall.enable) {
    rows.push({
      label: t("topology.panel.runtime_firewall"),
      display: formatServiceStatus(snapshot.firewall, runtime_rt),
    });
  }
  if (link.health_check.enable) {
    const health = formatHealthRuntime(
      snapshot.health_check,
      runtime_rt,
      runtime_mask,
    );
    rows.push({
      label: t("topology.panel.runtime_health"),
      display: health.verdict,
      details: health.details,
    });
  }
  return rows;
});

const runtime_placeholder = computed(() => {
  if (runtime_state.value === "pending") {
    return "…";
  }
  if (runtime_state.value === "not_running") {
    return t("topology.panel.runtime_not_running");
  }
  if (runtime_state.value === "unavailable") {
    return t("topology.panel.runtime_unavailable");
  }
  if (runtime_rows.value.length === 0) {
    return t("topology.panel.runtime_not_running");
  }
  return undefined;
});

const has_controller = computed(() => props.node.controller_id !== undefined);
const controller_dev = computed(() => {
  if (!has_controller.value) {
    return undefined;
  }

  return ifaceNodeStore.FIND_DEV_BY_IFINDEX(props.node.controller_id!);
});
const child_devices = computed(() =>
  ifaceNodeStore.visible_net_devs.filter(
    (dev) => dev.controller_id === props.node.index,
  ),
);
function dev_type_text(
  dev_type: string,
  dev_kind?: NetDev["dev_kind"],
): string {
  if (dev_kind === "tun") {
    return "TUN";
  }
  const known = [
    "ethernet",
    "ppp",
    "tunnel",
    "tunnel6",
    "loopback",
    "unsupport",
  ];
  return known.includes(dev_type)
    ? t(`topology.dev_type.${dev_type}`)
    : displayValue(dev_type);
}

const relationship_kv = computed(() => {
  const controller_name = has_controller.value
    ? (controller_dev.value?.name ?? props.node.controller_name)
    : undefined;
  const bridge = has_controller.value
    ? controller_dev.value?.dev_kind === "bridge"
    : false;
  return [
    {
      key: "parent",
      label: t("topology.panel.parent"),
      value: is_app_wired.value
        ? t("topology.panel.parent_app_wiring")
        : (controller_name ?? t("topology.panel.no_parent")),
    },
    {
      key: "children",
      label: t("topology.panel.children"),
      value: child_devices.value.length
        ? child_devices.value.map((dev) => dev.name).join(" · ")
        : t("topology.panel.no_children"),
    },
    {
      key: "bridge",
      label: t("topology.panel.bridge_member"),
      value: bridge
        ? (controller_name ?? t("topology.panel.no_bridge"))
        : t("topology.panel.no_bridge"),
    },
    {
      key: "peer",
      label: t("topology.panel.peer_link"),
      value:
        props.node.peer_link_id == null
          ? t("topology.panel.peer_link_none")
          : props.node.peer_link_id,
    },
    {
      key: "index",
      label: t("topology.panel.ifindex"),
      value: props.node.index,
    },
    {
      key: "type",
      label: t("topology.panel.device_type"),
      value: dev_type_text(props.node.dev_type, props.node.dev_kind),
    },
    {
      key: "perm_mac",
      label: t("topology.node.perm_mac"),
      value: maskValue(props.node.perm_mac ?? props.node.mac),
    },
    {
      key: "boot",
      label: t("topology.panel.boot_enabled"),
      value: props.node.enable_in_boot
        ? t("topology.panel.yes")
        : t("topology.panel.kv_no"),
    },
  ];
});

const wiring_saved = computed(() =>
  readWiring(props.node, wiring_bridges.value),
);
const wiring_needs_break = computed(
  () =>
    wiring_draft.value.own === "bridge" &&
    wiring_saved.value.own === "core" &&
    !wiring_break_parent.value,
);
const wiring_dirty = computed(() =>
  draftChanged(props.node, wiring_draft.value, wiring_bridges.value),
);
const bridge_options = computed(() =>
  wiring_bridges.value.filter((bridge) => bridge.ifindex !== props.node.index),
);
const selected_bridge = computed(() =>
  wiring_bridges.value.find(
    (bridge) => bridge.name === wiring_draft.value.bridge_name,
  ),
);
const selected_bridge_members = computed(() => {
  const members = bridgeMembers(
    ifaceNodeStore.net_devs,
    selected_bridge.value?.ifindex,
  );
  return members.map((member) => ({
    name: member.name,
    carrier: member.carrier,
    current: member.index === props.node.index,
    pending_detach: wiring_draft.value.detach.includes(member.name),
  }));
});
const wiring_pending_detach = computed(() => wiring_draft.value.detach.length);
const wiring_uplink = computed(() =>
  uplinkVerdict(props.node, ifaceNodeStore.net_devs, wiring_draft.value),
);
const wiring_blocked_reason = computed(() => {
  if (wiring_draft.value.own !== "bridge") {
    return undefined;
  }
  if (props.node.dev_kind === "bridge") {
    return t("topology.panel.own_bridge_self");
  }
  if (!selected_bridge.value) {
    return t("topology.panel.need_bridge");
  }
  if (wiring_needs_break.value) {
    return t("topology.panel.wiring_break_first");
  }
  return undefined;
});
const wiring_save_note = computed(() => {
  if (wiring_blocked_reason.value) {
    return wiring_blocked_reason.value;
  }
  return wiring_dirty.value
    ? t("topology.panel.save_note_dirty")
    : t("topology.panel.save_note_clean");
});
const wiring_current_dir = computed(() =>
  wiring_saved.value.own === "core"
    ? wiring_saved.value.dir === "down"
      ? t("topology.panel.dir_down")
      : t("topology.panel.dir_up")
    : t("topology.panel.dir_current_none"),
);

function selectWiringOwn(own: WiringOwn) {
  if (own === "bridge" && props.node.dev_kind === "bridge") {
    return;
  }
  if (own !== "bridge") {
    wiring_break_parent.value = false;
  }
  wiring_draft.value.own = own;
  wiring_draft.value.detach = [];
  if (own === "bridge") {
    wiring_draft.value.bridge_name =
      wiring_saved.value.bridge_name ?? bridge_options.value[0]?.name ?? null;
  } else if (own === "none") {
    wiring_draft.value.bridge_name = null;
  }
  wiring_error.value = undefined;
}

function selectWiringDir(dir: WiringDir) {
  wiring_draft.value.dir = dir;
  wiring_error.value = undefined;
}

function selectWiringBridge(name: string) {
  wiring_draft.value.bridge_name = name;
  wiring_draft.value.detach = [];
  wiring_error.value = undefined;
}

function toggleWiringDetach(name: string) {
  const detach = wiring_draft.value.detach;
  wiring_draft.value.detach = detach.includes(name)
    ? detach.filter((item) => item !== name)
    : [...detach, name];
}

function apiErrorText(error: unknown) {
  const response = (
    error as { response?: { data?: { message?: string; code?: string } } }
  )?.response;
  return (
    response?.data?.message ??
    (error as { message?: string })?.message ??
    "request failed"
  );
}

async function saveWiring() {
  if (is_app_wired.value) {
    return;
  }
  if (wiring_saving.value || wiring_blocked_reason.value) {
    return;
  }

  const plan = buildWiringPlan(
    props.node,
    wiring_draft.value,
    wiring_bridges.value,
  );
  wiring_saving.value = true;
  wiring_error.value = undefined;

  try {
    for (const op of plan) {
      if (op.kind === "detach") {
        const dev =
          op.iface === props.node.name
            ? props.node
            : ifaceNodeStore.net_devs.find((item) => item.name === op.iface);
        if (!dev) {
          throw new Error(`interface ${op.iface} not found`);
        }
        await add_controller({
          link_name: dev.name,
          link_ifindex: dev.index,
          master_name: null,
          master_ifindex: null,
        });
      } else if (op.kind === "zone") {
        const written = await submitZoneChange({
          ifaceName: op.iface,
          zone: op.zone,
        });
        // 操作员在断线确认框上取消 = 整份接线草稿都别提交，别把半份改动落下去
        if (!written) {
          wiring_error.value = undefined;
          return;
        }
      } else {
        await add_controller({
          link_name: op.iface,
          link_ifindex: props.node.index,
          master_name: op.master_name,
          master_ifindex: op.master_ifindex,
        });
      }
    }
    await refreshGraph();
    resetWiringDraft();
    message.success(t("topology.panel.save_wiring_success"));
  } catch (error) {
    wiring_error.value = apiErrorText(error);
    message.error(
      t("topology.panel.save_wiring_failed", {
        reason: wiring_error.value,
      }),
    );
  } finally {
    wiring_saving.value = false;
  }
}
const can_manage_device_state = computed(() => props.node.dev_type !== "ppp");
const action_sections = computed(() => {
  const sections: Array<{
    key: string;
    short_label: string;
    menuLabel: string;
    label: string;
  }> = [];

  if (props.readonly) {
    return sections;
  }

  // 应用 TUN 的一切都由应用自身托管：不提供启用/停用、开机启用、改区域、CPU 平衡等入口，
  // 否则用户会在拓扑里误操作地把应用数据面弄坏（app-wiring-contract.md 第 9–20 行）。
  if (is_app_wired.value) {
    return sections;
  }

  if (can_manage_device_state.value) {
    sections.push({
      key: "toggle_device",
      menuLabel: t(
        props.node.dev_status.t === "up"
          ? "topology.panel.disable_iface"
          : "topology.panel.enable_iface",
      ),
      short_label: props.node.dev_status.t === "up" ? "OFF" : "ON",
      label:
        props.node.dev_status.t === "up"
          ? t("topology.panel.action_toggle_off", { name: props.node.name })
          : t("topology.panel.action_toggle_on", { name: props.node.name }),
    });

    sections.push({
      key: "boot",
      menuLabel: t(
        props.node.enable_in_boot
          ? "topology.panel.disable_boot"
          : "topology.panel.enable_boot",
      ),
      short_label: "BOOT",
      label: props.node.enable_in_boot
        ? t("topology.panel.action_boot_disable", { name: props.node.name })
        : t("topology.panel.action_boot_enable", { name: props.node.name }),
    });
  }

  if (show_switch.value.zone_type && !is_app_wired.value) {
    sections.push({
      key: "change_zone",
      menuLabel: t("topology.panel.change_zone"),
      short_label: "ZONE",
      label: t("topology.panel.action_zone", {
        name: props.node.name,
        zone: props.node.zone_type,
      }),
    });
  }
  sections.push({
    key: "cpu_balance",
    menuLabel: t("topology.node.cpu_balance"),
    short_label: "CPU",
    label: t("topology.panel.action_cpu", { name: props.node.name }),
  });

  // 原型操作行第五项就是「新建 PPPoE」（ostium-ia.html 1503–1506），
  // 它本来只藏在节点卡右上角小图标里，这里按稿面搬到操作行。
  if (show_switch.value.pppd) {
    sections.push({
      key: "create_pppd",
      menuLabel: t("topology.panel.action_create_pppoe"),
      short_label: "PPPoE",
      label: t("topology.node.create_pppd"),
    });
  }

  // 「创建网桥」是实机比稿面多出来的入口：此前挂在详情卡头右侧，
  // 与操作行同级的功能不该单独占卡头，收进操作行最后一位。
  // 只给未分区以太网口：WAN 口上开网桥没有语义，稿面 ens18 的操作行就是五项。
  if (
    props.node.dev_type === "ethernet" &&
    props.node.dev_kind !== "bridge" &&
    props.node.zone_type === IfaceZoneType.undefined
  ) {
    sections.push({
      key: "create_bridge",
      menuLabel: t("common.create_bridge_device"),
      short_label: "BR",
      label: t("common.create_bridge_device"),
    });
  }

  if (props.node.dev_kind === "bridge" && props.node.name !== "docker0") {
    sections.push({
      key: "delete_bridge",
      menuLabel: t("topology.panel.delete_bridge"),
      short_label: "DEL",
      label: t("topology.panel.action_del_bridge", { name: props.node.name }),
    });
  }

  return sections;
});
const panelStyle = computed(() => ({
  "--topology-panel-border": themeVars.value.borderColor,
  "--topology-panel-bg": changeColor(themeVars.value.cardColor, {
    alpha: 0.98,
  }),
  "--topology-panel-bg-soft": changeColor(themeVars.value.bodyColor, {
    alpha: 0.94,
  }),
  "--topology-panel-header-bg": changeColor(themeVars.value.bodyColor, {
    alpha: 0.92,
  }),
  "--topology-panel-shadow": `0 14px 30px ${changeColor(themeVars.value.textColor1, { alpha: 0.12 })}`,
  "--topology-panel-card-border": themeVars.value.borderColor,
  "--topology-panel-card-shadow": "none",
  "--topology-panel-rail-bg": "var(--m3-surface-container)",
  "--topology-panel-rail-hover":
    "color-mix(in srgb, var(--m3-primary) 7%, transparent)",
  "--topology-panel-rail-active-bg": "var(--m3-secondary-container)",
  "--topology-panel-rail-active-border": "transparent",
  "--topology-panel-rail-active-text": "var(--m3-on-secondary-container)",
  "--topology-panel-rail-wan-bg":
    "color-mix(in srgb, var(--m3-error) 12%, transparent)",
  "--topology-panel-rail-wan-border": "transparent",
  "--topology-panel-rail-wan-text": "var(--m3-error)",
  "--topology-panel-rail-lan-bg": "var(--m3-secondary-container)",
  "--topology-panel-rail-lan-border": "transparent",
  "--topology-panel-rail-lan-text": "var(--m3-on-secondary-container)",
  "--topology-panel-muted": themeVars.value.textColor3,
  "--topology-panel-text": themeVars.value.textColor1,
}));

function isActiveAction(action_key: string) {
  switch (action_key) {
    case "toggle_device":
      return props.node.dev_status.t === "up";
    case "boot":
      return props.node.enable_in_boot;
    default:
      return false;
  }
}

function zoneActionClass(action_key: string) {
  if (action_key !== "change_zone") {
    return undefined;
  }

  if (props.node.zone_type === IfaceZoneType.wan) {
    return "is-wan";
  }

  if (props.node.zone_type === IfaceZoneType.lan) {
    return "is-lan";
  }

  return undefined;
}

function closePanel() {
  emit("close");
}

function maskValue(value?: string | null) {
  const masked = frontEndStore.MASK_INFO(value ?? "N/A");
  return masked || "N/A";
}

function displayValue(value?: string | number | null) {
  if (value === undefined || value === null || value === "") {
    return "N/A";
  }
  return `${value}`;
}

// WifiType 后端给 PascalCase（Ap / Station / …），界面统一走一份中文映射。
function wifiModeLabel(mode: string) {
  const key = `topology.wifi_mode.${mode.toLowerCase()}`;
  return te(key) ? t(key) : mode;
}

function statusTagType(state: string) {
  if (state === "up") {
    return "success";
  }
  if (state === "down") {
    return "error";
  }
  return "warning";
}

/** 原型卡头只有一行元信息：区划 · 类型 · 链路状态（Figma d 皮肤 .ch 下那行 12px text3）。 */
const meta_line = computed(() => {
  const zone =
    props.node.zone_type === IfaceZoneType.undefined
      ? t("interface.zone_undefined")
      : props.node.zone_type.toUpperCase();
  const link = is_app_wired.value
    ? app_wiring_state.value
    : t(`topology.link_state.${props.node.dev_status.t}`);
  return [zone, device_type_label.value, link]
    .filter((part) => part !== undefined && part !== "")
    .join(" · ");
});

function zoneTagType(zone: IfaceZoneType) {
  if (zone === IfaceZoneType.wan) {
    return "warning";
  }
  if (zone === IfaceZoneType.lan) {
    return "info";
  }
  return "default";
}

async function refreshGraph() {
  await ifaceNodeStore.UPDATE_INFO();
}

async function onZoneChanged() {
  await refreshGraph();
  resetWiringDraft();
}

function openQuickAction(action_key: string) {
  switch (action_key) {
    case "toggle_device":
      dialog.warning({
        title: t("topology.panel.actions"),
        content: t("topology.node.confirm_toggle_iface", {
          action:
            props.node.dev_status.t === "up"
              ? t("topology.node.action_disable")
              : t("topology.node.action_enable"),
        }),
        positiveText: t("topology.panel.yes"),
        negativeText: t("topology.panel.close"),
        onPositiveClick: () => changeDeviceStatus(),
      });
      break;
    case "change_zone":
      show_zone_change.value = true;
      break;
    case "boot":
      dialog.warning({
        title: t("topology.panel.actions"),
        content: props.node.enable_in_boot
          ? t("topology.panel.confirm_disable_boot")
          : t("topology.panel.confirm_enable_boot"),
        positiveText: t("topology.panel.yes"),
        negativeText: t("topology.panel.close"),
        onPositiveClick: async () => {
          await change_iface_boot_status(
            props.node.name,
            !props.node.enable_in_boot,
          );
          await refreshGraph();
        },
      });
      break;
    case "cpu_balance":
      show_cpu_balance_btn.value = true;
      break;
    case "create_pppd":
      show_pppd_create.value = true;
      break;
    case "create_bridge":
      show_bridge_create.value = true;
      break;
    case "delete_bridge":
      dialog.error({
        title: t("topology.panel.delete_bridge"),
        content: t("topology.node.delete_bridge"),
        positiveText: t("topology.node.delete_btn"),
        negativeText: t("topology.panel.close"),
        onPositiveClick: () => handleDeleteBridge(),
      });
      break;
  }
}

async function changeDeviceStatus() {
  if (props.node.dev_status.t === "up") {
    if (disable_guard_modal.value) {
      await disable_guard_modal.value.check_and_execute(async () => {
        await change_iface_status(props.node.name, false);
        await refreshGraph();
      });
    } else {
      await change_iface_status(props.node.name, false);
      await refreshGraph();
    }
  } else {
    await change_iface_status(props.node.name, true);
    await refreshGraph();
  }
}

async function handleDeleteBridge() {
  try {
    delete_loading.value = true;
    await delete_bridge(props.node.name);
    await refreshGraph();
    message.info(t("topology.node.delete_success"));
    closePanel();
  } catch (error: any) {
    // 拦截器已按 error_id 弹过并标记 displayed，这里不再补第二条。
    if (error?.displayed) return;
    message.error(t("topology.node.delete_failed"));
  } finally {
    delete_loading.value = false;
  }
}
</script>

<template>
  <div
    class="topology-detail-shell nopan nowheel"
    :class="{ 'in-drawer': inDrawer }"
    :data-testid="`topology-detail-${node.index}`"
    :style="panelStyle"
  >
    <div
      v-if="!inDrawer && !readonly && action_sections.length"
      class="topology-detail__rail-shell"
    >
      <div class="topology-detail__rail">
        <span class="topology-detail__rail-caption">{{
          t("topology.panel.actions")
        }}</span>
        <n-tooltip
          v-for="section in action_sections"
          :key="section.key"
          trigger="hover"
          placement="left"
        >
          <template #trigger>
            <button
              type="button"
              class="topology-detail__rail-button"
              :class="[
                { 'is-active': isActiveAction(section.key) },
                zoneActionClass(section.key),
              ]"
              :aria-label="section.label"
              :data-testid="`topology-detail-${node.index}-action-${section.key}`"
              @click="openQuickAction(section.key)"
            >
              <span class="topology-detail__rail-label">
                {{ inDrawer ? section.short_label : section.menuLabel }}
              </span>
            </button>
          </template>
          {{ section.label }}
        </n-tooltip>
      </div>
    </div>

    <div class="topology-detail">
      <div v-if="inDrawer" class="topology-detail__header">
        <div class="topology-detail__header-main">
          <div class="topology-detail__title-row">
            <div class="topology-detail__title-wrap">
              <h3 class="topology-detail__title">
                {{ node.name }}
                <span class="topology-detail__title-suffix">
                  · {{ t("topology.detail_title") }}</span
                >
              </h3>
              <div class="topology-detail__meta">{{ meta_line }}</div>
            </div>
            <div class="topology-detail__title-actions">
              <n-dropdown
                v-if="inDrawer"
                trigger="click"
                placement="bottom-end"
                :options="
                  action_sections.map((section) => ({
                    key: section.key,
                    label: section.menuLabel,
                  }))
                "
                @select="openQuickAction"
              >
                <n-button size="small" secondary>{{
                  t("topology.panel.actions")
                }}</n-button>
              </n-dropdown>
              <n-button
                v-if="inDrawer"
                quaternary
                circle
                size="small"
                :aria-label="t('common.close')"
                @click="closePanel"
              >
                <template #icon><n-icon :component="Close" /></template>
              </n-button>
            </div>
          </div>
        </div>
      </div>

      <n-scrollbar class="topology-detail__content nowheel">
        <div class="topology-detail__content-inner">
          <div
            v-if="app_wiring"
            class="app-managed-banner"
            data-testid="topology-app-managed"
          >
            <div class="app-managed-banner__head">
              <n-icon :component="Locked" />
              <span class="app-managed-banner__title">{{
                t("topology.panel.app_managed_title")
              }}</span>
              <strong class="app-managed-banner__app">{{
                app_wiring.app_id
              }}</strong>
              <span class="app-managed-banner__state">{{
                app_wiring_state
              }}</span>
            </div>
            <div class="app-managed-banner__facts">
              <span
                >{{ app_wiring.iface_name }} ·
                {{ app_wiring.subnet ?? "—" }}</span
              >
              <span
                >mixed {{ app_wiring.mixed_port ?? "—" }} · controller
                {{ app_wiring.controller_port ?? "—" }} · DNS
                {{ app_wiring.dns_port ?? "—" }}</span
              >
            </div>
            <div class="app-managed-banner__note">
              {{ t("topology.panel.app_managed_note") }}
            </div>
          </div>

          <div class="ifsecs">
            <div
              v-if="readonly && show_readonly_banner"
              class="readonly-banner"
            >
              <span>{{
                is_app_wired
                  ? t("topology.panel.app_managed_title")
                  : t("topology.panel.readonly_banner")
              }}</span>
              <router-link
                class="readonly-link"
                :to="`/net-settings?iface=${encodeURIComponent(node.name)}`"
                >{{ t("topology.panel.manage_in_net_settings") }}</router-link
              >
            </div>
            <TopologyLinkOps
              v-if="node_link !== undefined && !readonly && !app_wiring"
              :link="node_link"
              @saved="refreshGraph"
            />
            <section v-if="!app_wiring && !readonly" class="ifsec">
              <h4 class="ifsec-t">
                {{ t("topology.panel.wiring_title") }}
                <span class="ifsec-n">{{ wiring_section_note }}</span>
              </h4>
              <div class="ifown">
                <button
                  type="button"
                  class="own"
                  :class="{ on: wiring_draft.own === 'none' }"
                  data-testid="topology-wiring-own-none"
                  @click="selectWiringOwn('none')"
                >
                  <span class="t"
                    ><i class="rd" />{{ t("topology.panel.own_none") }}</span
                  >
                  <span class="s">{{ t("topology.panel.own_none_desc") }}</span>
                </button>
                <button
                  type="button"
                  class="own"
                  :class="{ on: wiring_draft.own === 'core' }"
                  data-testid="topology-wiring-own-core"
                  @click="selectWiringOwn('core')"
                >
                  <span class="t"
                    ><i class="rd" />{{ t("topology.panel.own_core") }}</span
                  >
                  <span class="s">{{ t("topology.panel.own_core_desc") }}</span>
                </button>
                <button
                  type="button"
                  class="own"
                  :class="{
                    on: wiring_draft.own === 'bridge',
                    off: node.dev_kind === 'bridge',
                  }"
                  :disabled="node.dev_kind === 'bridge'"
                  data-testid="topology-wiring-own-bridge"
                  @click="selectWiringOwn('bridge')"
                >
                  <span class="t"
                    ><i class="rd" />{{ t("topology.panel.own_bridge") }}</span
                  >
                  <span class="s">
                    {{
                      node.dev_kind === "bridge"
                        ? t("topology.panel.own_bridge_self")
                        : t("topology.panel.own_bridge_desc")
                    }}
                  </span>
                </button>
              </div>

              <div v-if="wiring_draft.own === 'core'" class="ownbody">
                <div class="row">
                  <span class="lb">{{ t("topology.panel.dir_label") }}</span>
                  <span class="ownseg">
                    <button
                      type="button"
                      class="oseg"
                      :class="{ on: wiring_draft.dir === 'up' }"
                      :disabled="node.dev_kind === 'bridge'"
                      data-testid="topology-wiring-dir-up"
                      @click="selectWiringDir('up')"
                    >
                      {{ t("topology.panel.dir_up") }}
                    </button>
                    <button
                      type="button"
                      class="oseg"
                      :class="{ on: wiring_draft.dir === 'down' }"
                      data-testid="topology-wiring-dir-down"
                      @click="selectWiringDir('down')"
                    >
                      {{ t("topology.panel.dir_down") }}
                    </button>
                  </span>
                  <span class="lb cur">{{
                    t("topology.panel.dir_current", {
                      dir: wiring_current_dir,
                    })
                  }}</span>
                </div>
                <div class="onnote">
                  {{
                    node.dev_kind === "bridge"
                      ? t("topology.panel.dir_note_bridge", {
                          bridge: node.name,
                        })
                      : t("topology.panel.dir_note_core")
                  }}
                </div>
              </div>

              <div v-if="wiring_draft.own === 'bridge'" class="ownbody">
                <div class="row">
                  <span class="lb">{{ t("topology.panel.bridge_label") }}</span>
                  <span class="ownseg">
                    <button
                      v-for="bridge in bridge_options"
                      :key="bridge.name"
                      type="button"
                      class="oseg"
                      :class="{
                        on: wiring_draft.bridge_name === bridge.name,
                      }"
                      :data-testid="`topology-wiring-bridge-${bridge.name}`"
                      @click="selectWiringBridge(bridge.name)"
                    >
                      {{ bridge.name }}
                    </button>
                  </span>
                  <span class="lb cur">
                    {{
                      wiring_pending_detach
                        ? t("topology.panel.bridge_member_count_pending", {
                            count: selected_bridge_members.length,
                            pending: wiring_pending_detach,
                          })
                        : t("topology.panel.bridge_member_count", {
                            count: selected_bridge_members.length,
                          })
                    }}
                  </span>
                </div>
                <div v-if="selected_bridge_members.length" class="ifmbr">
                  <div
                    v-for="member in selected_bridge_members"
                    :key="member.name"
                    class="r"
                    :class="{ cur: member.current }"
                  >
                    <b>{{ member.name }}</b>
                    <span class="lk">
                      {{
                        member.carrier
                          ? t("topology.panel.carrier_connected")
                          : t("topology.panel.carrier_disconnected")
                      }}
                    </span>
                    <span class="sp" />
                    <template v-if="member.current">
                      <span class="chip gray">{{
                        t("topology.panel.bridge_current")
                      }}</span>
                    </template>
                    <template v-else-if="member.pending_detach">
                      <span class="chip gray">{{
                        t("topology.panel.bridge_detached")
                      }}</span>
                      <button
                        type="button"
                        class="mbtn"
                        @click="toggleWiringDetach(member.name)"
                      >
                        {{ t("topology.panel.bridge_undo") }}
                      </button>
                    </template>
                    <template v-else>
                      <button
                        type="button"
                        class="mbtn"
                        @click="toggleWiringDetach(member.name)"
                      >
                        {{ t("topology.panel.bridge_detach") }}
                      </button>
                    </template>
                  </div>
                </div>
                <div
                  v-if="wiring_needs_break"
                  class="warnbar"
                  data-testid="topology-wiring-break-bar"
                >
                  <span>{{
                    t("topology.panel.wiring_break_warn", {
                      dir:
                        wiring_saved.dir === "down"
                          ? t("topology.panel.dir_down")
                          : t("topology.panel.dir_up"),
                    })
                  }}</span>
                  <span class="sp" />
                  <button
                    type="button"
                    data-testid="topology-wiring-break-parent"
                    @click="wiring_break_parent = true"
                  >
                    {{ t("topology.panel.wiring_break_btn") }}
                  </button>
                </div>
                <div v-else-if="wiring_break_parent" class="onnote">
                  {{ t("topology.panel.wiring_break_done") }}
                </div>
                <div class="onnote">
                  {{ t("topology.panel.bridge_note") }}
                </div>
              </div>

              <div v-if="wiring_draft.own === 'none'" class="ownbody">
                <div class="onnote">{{ t("topology.panel.none_note") }}</div>
              </div>

              <div class="ifchk">
                <div class="r">
                  <span class="k">{{ t("topology.panel.chk_mutual") }}</span>
                  <i class="dot mint" />
                  {{ t("topology.panel.chk_mutual_text") }}
                </div>
                <div class="r">
                  <span class="k">{{ t("topology.panel.chk_uplink") }}</span>
                  <i
                    class="dot"
                    :class="wiring_uplink.kind === 'second' ? 'amber' : 'mint'"
                  />
                  <template v-if="wiring_uplink.kind === 'second'">
                    {{
                      t("topology.panel.chk_uplink_second", {
                        other: wiring_uplink.other,
                      })
                    }}
                  </template>
                  <template v-else-if="wiring_uplink.kind === 'only'">
                    {{ t("topology.panel.chk_uplink_only") }}
                  </template>
                  <template v-else>
                    {{ t("topology.panel.chk_uplink_idle") }}
                  </template>
                </div>
                <div class="r">
                  <span class="k">{{ t("topology.panel.chk_loop") }}</span>
                  <i class="dot amber" />
                  {{ t("topology.panel.chk_loop_text") }}
                </div>
              </div>

              <div class="facts wiring-facts">
                <button
                  type="button"
                  class="wbtn pri"
                  :disabled="
                    wiring_saving || wiring_blocked_reason !== undefined
                  "
                  data-testid="topology-wiring-save"
                  @click="saveWiring"
                >
                  {{
                    wiring_saving
                      ? t("topology.panel.save_wiring_saving")
                      : t("topology.panel.save_wiring")
                  }}
                </button>
                <button
                  type="button"
                  class="wbtn"
                  :disabled="wiring_saving"
                  data-testid="topology-wiring-cancel"
                  @click="resetWiringDraft"
                >
                  {{ t("topology.panel.cancel_wiring") }}
                </button>
                <span class="wiring-note">{{ wiring_save_note }}</span>
                <span v-if="wiring_error" class="wiring-err">{{
                  wiring_error
                }}</span>
              </div>
            </section>
            <InterfaceServices
              :key="node.name"
              :node="node"
              :app-managed="is_app_wired"
              :readonly="readonly"
              list
              @refresh="refreshGraph"
            />
            <PhysicalLinkSection :iface-name="node.name" />
            <section v-if="node_link !== undefined" class="ifsec">
              <h4 class="ifsec-t">
                {{ t("topology.panel.runtime_status") }}
              </h4>
              <div
                v-if="runtime_placeholder === undefined"
                class="topology-detail__kv"
              >
                <div
                  v-for="row in runtime_rows"
                  :key="row.label"
                  class="topology-detail__kv-item"
                >
                  <span class="topology-detail__kv-k">{{ row.label }}</span>
                  <span class="topology-detail__kv-v">
                    {{ row.display.text
                    }}<template v-if="row.time !== undefined">
                      ·
                      <template v-if="row.time_label">
                        {{ row.time_label }}:
                      </template>
                      <DurationTime :seconds="row.time" mode="detailed"
                    /></template>
                    <template v-for="detail in row.details ?? []" :key="detail">
                      · {{ detail }}</template
                    >
                  </span>
                </div>
              </div>
              <span v-else class="topology-detail__runtime-placeholder">
                {{ runtime_placeholder }}
              </span>
            </section>

            <section class="ifsec" data-testid="topology-node-peers">
              <h4 class="ifsec-t">
                {{ t("topology.sel.lldp") }}
              </h4>
              <div v-if="node_peers.length === 0" class="pg-sel__empty">
                {{ t("topology.sel.no_peer") }}
                <router-link class="peerlink" :to="net_settings_href">{{
                  t("topology.sel.settings")
                }}</router-link>
              </div>
              <div v-else class="node-peers">
                <button
                  v-for="peer in node_peers"
                  :key="peer.id"
                  type="button"
                  class="node-peer"
                  :disabled="!peer_selectable"
                  @click="emit('select-peer', peer.id)"
                >
                  <span class="nm">{{
                    peer.system_name ?? peer.chassis_id
                  }}</span>
                  <span class="meta">{{ peer.chassis_id }}</span>
                </button>
              </div>
            </section>

            <section class="ifsec">
              <h4 class="ifsec-t">
                {{ t("topology.panel.relationship") }}
                <span class="ifsec-n">{{
                  t("topology.panel.relation_note")
                }}</span>
              </h4>
              <div class="topology-detail__relationship">
                <div class="topology-detail__kv">
                  <div
                    v-for="item in relationship_kv"
                    :key="item.key"
                    class="topology-detail__kv-item"
                  >
                    <span class="topology-detail__kv-k">{{ item.label }}</span>
                    <span class="topology-detail__kv-v">{{ item.value }}</span>
                  </div>
                </div>
              </div>
            </section>
            <div class="ops-more">
              <router-link class="peerlink" :to="net_settings_href">{{
                t("topology.panel.manage_in_net_settings")
              }}</router-link>
            </div>
          </div>
        </div>
      </n-scrollbar>
    </div>
    <IfaceChangeZone
      v-model:show="show_zone_change"
      :zone="node.zone_type"
      :iface_name="node.name"
      @refresh="onZoneChanged"
    />
    <IfaceCpuSoftBalance
      v-model:show="show_cpu_balance_btn"
      :iface_name="node.name"
    />
    <IfaceDisableGuardModal
      ref="disable_guard_modal"
      :iface_name="node.name"
      @refresh="refreshGraph"
    />
    <PPPDCreateConfigModal
      v-model:show="show_pppd_create"
      :attach_iface_name="node.name"
      :origin_value="undefined"
      @refresh="refreshGraph"
    />
    <BridgeCreateModal v-model:show="show_bridge_create" />
  </div>
</template>

<style scoped>
.topology-detail-shell {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: stretch;
  gap: 0;
  overflow: hidden;
  border: 0;
  border-radius: 22px;
  background: var(--topology-panel-bg);
  box-shadow: var(--topology-panel-shadow);
}

.readonly-banner {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 10px 0 2px;
  padding: 9px 12px;
  border: 1px solid color-mix(in srgb, var(--hig-accent) 26%, transparent);
  border-radius: 8px;
  background: color-mix(in srgb, var(--hig-accent) 7%, var(--hig-card));
  color: var(--hig-text-2);
  font-size: 12px;
  line-height: 1.55;
}
.readonly-banner span {
  flex: 1;
  min-width: 0;
}
.readonly-link {
  flex: none;
  color: var(--hig-accent);
  font-size: 12px;
  font-weight: 600;
  text-decoration: none;
}
.readonly-link:hover {
  text-decoration: underline;
}

.topology-detail {
  display: flex;
  height: 100%;
  min-width: 0;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  border: 0;
  border-radius: 0 22px 22px 0;
  background: linear-gradient(
    180deg,
    var(--topology-panel-bg),
    var(--topology-panel-bg-soft)
  );
  box-shadow: none;
  color: var(--topology-panel-text);
  backdrop-filter: blur(16px);
}

.topology-detail__header {
  flex: none;
  padding: 18px 18px 14px;
  border-bottom: 1px solid var(--m3-outline-divider);
  background: var(--topology-panel-header-bg);
}

.topology-detail__header-main {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.topology-detail__title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.topology-detail__title {
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 20px;
  line-height: 1.1;
}

.topology-detail__title-suffix {
  margin-left: 6px;
  font-size: 13px;
  font-weight: 400;
}

.topology-detail__title-actions {
  display: flex;
  align-items: center;
  flex: none;
  gap: 8px;
}

.topology-detail__carrier-dot {
  width: 8px;
  height: 8px;
  flex: none;
  border-radius: 999px;
  margin-right: 5px;
  display: inline-block;
}

.topology-detail__runtime-placeholder {
  color: var(--n-text-color-disabled, inherit);
  font-size: 13px;
}

.topology-detail__runtime-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.topology-detail__runtime-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.topology-detail__runtime-label {
  flex: none;
  font-size: 13px;
  line-height: 22px;
  white-space: nowrap;
}

.topology-detail__runtime-value {
  display: flex;
  min-width: 0;
  flex-direction: column;
  align-items: flex-end;
  gap: 4px;
}

.topology-detail__runtime-tag {
  white-space: nowrap;
}

.topology-detail__runtime-detail {
  font-size: 12px;
  color: var(--n-text-color-disabled, inherit);
  white-space: nowrap;
}

.topology-detail__rail-shell {
  display: flex;
  width: 84px;
  flex: none;
  align-items: stretch;
  padding: 12px 6px;
  background: var(--topology-panel-rail-bg);
  border-right: 1px solid var(--m3-outline-divider);
}
.topology-detail__rail {
  display: flex;
  width: 100%;
  flex: none;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}
.topology-detail__rail-caption {
  padding: 2px 0 8px;
  color: var(--topology-panel-muted);
  font-size: 10px;
  line-height: 1.2;
  text-align: center;
  letter-spacing: 0.05em;
}
.topology-detail__rail-button {
  display: inline-flex;
  width: 68px;
  height: 54px;
  align-items: center;
  justify-content: center;
  flex-direction: column;
  gap: 4px;
  border: 1px solid transparent;
  border-radius: 12px;
  background: transparent;
  color: var(--topology-panel-muted);
  cursor: pointer;
  font: inherit;
  transition:
    background-color 0.18s ease,
    color 0.18s ease,
    border-color 0.18s ease,
    transform 0.18s ease;
}
.topology-detail__rail-button:hover {
  background: var(--topology-panel-rail-hover);
  color: var(--topology-panel-text);
  transform: translateX(1px);
}
.topology-detail__rail-button.is-active {
  border-color: var(--topology-panel-rail-active-border);
  background: var(--topology-panel-rail-active-bg);
  color: var(--topology-panel-rail-active-text);
}
.topology-detail__rail-button.is-active:hover {
  border-color: var(--topology-panel-rail-active-border);
  background: var(--topology-panel-rail-active-bg);
}
.topology-detail__rail-button.is-wan {
  border-color: var(--topology-panel-rail-wan-border);
  background: var(--topology-panel-rail-wan-bg);
  color: var(--topology-panel-rail-wan-text);
}
.topology-detail__rail-button.is-wan:hover {
  border-color: var(--topology-panel-rail-wan-border);
  background: var(--topology-panel-rail-wan-bg);
}
.topology-detail__rail-button.is-lan {
  border-color: var(--topology-panel-rail-lan-border);
  background: var(--topology-panel-rail-lan-bg);
  color: var(--topology-panel-rail-lan-text);
}
.topology-detail__rail-button.is-lan:hover {
  border-color: var(--topology-panel-rail-lan-border);
  background: var(--topology-panel-rail-lan-bg);
}
.topology-detail__rail-label {
  font-size: 11px;
  line-height: 1;
  font-weight: 600;
}
.topology-detail__content {
  min-width: 0;
  flex: 1;
}

.topology-detail__content-inner {
  padding: 12px;
}

/* 应用托管：只读横幅，不给任何可点控件，避免被当成「接线设置」 */
.app-managed-banner {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px 11px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-7);
  background: var(--hig-subtle);
}

.app-managed-banner__head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
}

.app-managed-banner__head :deep(svg) {
  width: 14px;
  height: 14px;
}

.app-managed-banner__title {
  font-weight: 600;
  color: var(--hig-text);
}

.app-managed-banner__app {
  color: var(--hig-text);
  font-weight: 600;
}

.app-managed-banner__state {
  margin-left: auto;
  color: var(--hig-text3);
  font-size: 11px;
}

.app-managed-banner__facts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  font-family: var(--hig-font-mono, ui-monospace, SFMono-Regular, monospace);
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text2);
}

.app-managed-banner__note {
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

/* 原型详情是无框分节（.ifsect 217）、节标题 12/600 + 11px 副注同行、节距 16 */
.ifsecs {
  display: flex;
  flex-direction: column;
}

.ifsec {
  margin-top: 0;
}

.ifsecs > :first-child {
  margin-top: 0;
}

/* 原型节距 16：操作之后的每个分节（接线设置 / 服务入口 / 运行状态 / 拓扑关系） */
.ifsecs > :not(:first-child) {
  margin-top: 16px;
}

.ifsec-t {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin: 0 0 10px;
  padding: 0;
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
  line-height: 16px;
}

.ifsec-n {
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 400;
}

.pg-sel__empty {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.peerlink {
  display: inline-flex;
  height: 32px;
  align-items: center;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  color: var(--hig-text);
  font-size: 12px;
  text-decoration: none;
}

.peerlink:hover {
  border-color: var(--hig-accent);
  color: var(--hig-accent-on-tint);
}

.node-peers {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.node-peer {
  display: flex;
  width: 100%;
  align-items: baseline;
  gap: 8px;
  padding: 8px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  color: var(--hig-text);
  font: inherit;
  font-size: 12px;
  text-align: start;
  cursor: pointer;
}

.node-peer:disabled {
  cursor: default;
  opacity: 1;
}

.node-peer:hover:not(:disabled) {
  border-color: var(--hig-accent);
}

.node-peer .meta {
  min-width: 0;
  margin-left: auto;
  color: var(--hig-text3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ops-more {
  margin-top: 16px;
}

/* 接线设置：一个入口、三种归属、互斥（原型 .ifown / .own / .ownbody 231–245） */
.ifown {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.own {
  display: flex;
  width: 100%;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  align-items: stretch;
  text-align: start;
  font: inherit;
  color: inherit;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  cursor: pointer;
  transition:
    border-color 0.16s ease,
    background 0.16s ease,
    box-shadow 0.16s ease;
}

.own:hover:not(:disabled) {
  border-color: color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
}

.own.on {
  border-color: color-mix(in srgb, var(--hig-accent) 55%, var(--hig-separator));
  background: color-mix(in srgb, var(--hig-accent) 8%, var(--hig-card));
}

.own.off,
.own:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.own .t {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--hig-text);
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.35;
}

.own .t .rd {
  width: 13px;
  height: 13px;
  flex: none;
  border: 1.5px solid var(--hig-border);
  border-radius: 50%;
}

.own.on .t .rd {
  border-color: var(--hig-accent);
  background: radial-gradient(circle, var(--hig-accent) 0 42%, transparent 46%);
}

.own .s {
  color: var(--hig-text2);
  font-size: 11px;
  line-height: 1.5;
}

.ownbody {
  margin-top: 12px;
  padding: 12px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-subtle);
}

.app-wiring-locked .appname {
  color: var(--hig-text);
  font-size: 12.5px;
  font-weight: 600;
}

.app-wiring-locked .onnote {
  margin-top: 8px;
}

.ownbody .row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.ownbody .lb {
  color: var(--hig-text2);
  font-size: 11.5px;
  white-space: nowrap;
}

.ownbody .lb.cur {
  margin-left: auto;
  color: var(--hig-text3);
  overflow: hidden;
  text-overflow: ellipsis;
}

.ownseg {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--hig-separator);
  border-radius: calc(var(--hig-r-ctl) - 3px);
  background: var(--hig-card);
}

.oseg {
  height: 24px;
  padding: 0 10px;
  border: 0;
  border-radius: calc(var(--hig-r-ctl) - 4px);
  background: transparent;
  color: var(--hig-text2);
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
}

.oseg.on {
  background: color-mix(in srgb, var(--hig-accent) 10%, var(--hig-card));
  color: var(--hig-accent-on-tint);
  font-weight: 600;
}

.oseg:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.ownbody .onnote {
  margin-top: 8px;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.55;
}

.ifmbr {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 10px;
}

.ifmbr .r {
  display: flex;
  min-height: 30px;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-4);
  background: var(--hig-card);
  color: var(--hig-text2);
  font-size: 11.5px;
}

.ifmbr .r.cur {
  border-color: color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
  background: color-mix(in srgb, var(--hig-accent) 8%, var(--hig-card));
}

.ifmbr .r b {
  color: var(--hig-text);
  font-size: 12px;
  font-weight: 600;
}

.ifmbr .r .sp {
  flex: 1;
}

.ifmbr .r .lk {
  color: var(--hig-text3);
  font-size: 11px;
}

.ifmbr .r .chip {
  flex: none;
  padding: 2px 6px;
  border-radius: var(--hig-r-4);
  font-size: 10.5px;
}

.ifmbr .r .chip.gray {
  background: var(--hig-hover);
  color: var(--hig-text3);
}

.warnbar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
  padding: 9px 11px;
  border: 1px solid
    color-mix(in srgb, var(--hig-warn) 45%, var(--hig-separator));
  border-radius: var(--hig-r-ctl);
  background: color-mix(in srgb, var(--hig-warn) 10%, var(--hig-card));
  color: var(--hig-text);
  font-size: 11.5px;
  line-height: 1.5;
}

.warnbar .sp {
  flex: 1;
}

.warnbar button {
  height: 24px;
  flex: none;
  padding: 0 9px;
  border: 1px solid var(--hig-warn);
  border-radius: var(--hig-r-4);
  background: var(--hig-card);
  color: var(--hig-text);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}

.mbtn {
  height: 22px;
  flex: none;
  padding: 0 8px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-4);
  background: var(--hig-card);
  color: var(--hig-text2);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}

.mbtn:hover {
  border-color: color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
  color: var(--hig-accent-on-tint);
}

.ifchk {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--hig-separator);
}

.ifchk .r {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--hig-text2);
  font-size: 11.5px;
  line-height: 1.5;
}

.ifchk .r .k {
  flex: none;
  min-width: 112px;
  color: var(--hig-text3);
  font-size: 11px;
}

.dot {
  display: inline-block;
  width: 6px;
  height: 6px;
  flex: none;
  border-radius: 50%;
  background: var(--hig-text3);
}

.dot.mint {
  background: var(--hig-ok);
}

.dot.amber {
  background: var(--hig-warn);
}

.wiring-facts {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
}

.wbtn {
  display: inline-flex;
  height: 32px;
  align-items: center;
  padding: 0 14px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  color: var(--hig-text);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}

.wbtn:hover:not(:disabled) {
  border-color: color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
  color: var(--hig-accent-on-tint);
}

.wbtn.pri {
  border-color: var(--m3-primary);
  background: var(--m3-primary);
  color: var(--m3-on-primary);
}

.wbtn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.wiring-note {
  color: var(--hig-text3);
  font-size: 11px;
}

.wiring-err {
  color: var(--hig-err);
  font-size: 11px;
}

.topology-detail :deep(.n-card) {
  border: 0;
  box-shadow: var(--topology-panel-card-shadow);
}

.topology-detail :deep(.topology-detail__card--plain.n-card) {
  border-color: transparent;
  box-shadow: none;
  --n-padding-left: 8px;
  --n-padding-right: 8px;
}

.topology-detail__relationship {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

/* 原型 .ifkv：四列、标签在上值在下，八项正好两行 */
.topology-detail__kv {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 14px 20px;
}

.topology-detail__kv-item {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
}

.topology-detail__kv-k {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.35;
}

.topology-detail__kv-v {
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 500;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.topology-detail__controller-box {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-top: 4px;
}

.in-drawer {
  align-items: stretch;
  box-sizing: border-box;
}
.in-drawer.topology-detail-shell {
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  overflow: visible;
}
.in-drawer .topology-detail {
  border: 0;
  border-radius: 0;
  background: var(--topology-panel-bg);
  box-shadow: none;
  backdrop-filter: none;
}
.in-drawer .topology-detail__header {
  padding: 12px 16px;
}
.in-drawer .topology-detail__header-main {
  gap: 6px;
}
.in-drawer .topology-detail__title {
  font-size: 18px;
}
.in-drawer .topology-detail__content {
  min-height: 0;
}
.in-drawer .topology-detail__content-inner {
  padding-bottom: max(12px, env(safe-area-inset-bottom));
}
.in-drawer .topology-detail__runtime-row {
  flex-wrap: wrap;
}
.in-drawer .topology-detail__runtime-value {
  max-width: 100%;
}
.in-drawer .topology-detail__runtime-detail,
.in-drawer .topology-detail__runtime-tag {
  white-space: normal;
  overflow-wrap: anywhere;
}
.in-drawer .topology-detail__runtime-tag {
  height: auto;
  min-height: 22px;
  max-width: 100%;
}

@media (max-width: 600px) {
  .topology-detail__kv {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px 14px;
  }
}
</style>
