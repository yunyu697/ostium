<script setup lang="ts">
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { useRoute, useRouter } from "vue-router";
import { useQueryState } from "@/composables/useQueryState";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";

import PageFresh from "@/components/layout/PageFresh.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import IfaceSettingsForm from "@/components/iface/IfaceSettingsForm.vue";
import { useZoneChange } from "@/lib/network/zoneChange";
import { add_controller, create_bridge, create_vlan } from "@/api/network";
import {
  apply_sqm,
  confirm_sqm,
  disable_sqm,
  get_sqm,
  type SqmStatus,
} from "@/api/systemSqm";
import {
  create_wan_link,
  get_all_wan_links,
  get_wan_link_status,
} from "@/api/services/wan_link";
import { get_wan_quality } from "@/api/systemWanQuality";
import { get_lan_devices } from "@/api/lan_device";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import { list_config_revisions } from "@/api/systemConfigRevision";
import { pick_ipv4, wan_link_label } from "@/lib/rail/link_rows";
import { get_runtime_ip_addresses } from "@/api/services/ip_config";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import type { WanLinkStatus } from "@landscape-router/types/api/schemas";
import type { WanQualityTargetView } from "@landscape-router/types/api/schemas";
import type { LinkDiagnosticsSnapshot } from "@/api/systemLinkDiagnostics";
import { default_ethernet_link } from "@/lib/wan/wan_link";
import { NetDev } from "@/lib/network/dev";
import { useIfaceNodeStore } from "@/stores/iface_node";

const { t } = useI18n();
const message = useMessage();
const store = useIfaceNodeStore();
// 改区域只经唯一写出口（判据 12/13）：这里新建 PPPoE 后把口划到 WAN，
// 也必须走预演 + 断线确认，不许直接调 change_zone。
const { submitZoneChange } = useZoneChange();

const selectedName = ref<string | null>(null);
const showDetail = ref(false);
const detailReadonly = ref(false);
const showSqm = ref(false);
const showAdd = ref(false);
const addType = ref<"bridge" | "vlan" | "pppoe">("bridge");
const bridgeName = ref("");
const initialMembers = ref<Set<string>>(new Set());
const vlanParent = ref("");
const vlanId = ref<number | null>(null);
const vlanZone = ref<IfaceZoneType>(IfaceZoneType.undefined);
const pppoeAttach = ref("");
const pppoeUsername = ref("");
const pppoePassword = ref("");
const pppoeDefaultRoute = ref(true);
const pppoeAcknowledged = ref(false);
const creating = ref(false);
const createError = ref("");

/* ---------------- SQM ---------------- */
const sqm = ref<SqmStatus | null>(null);
const sqmLoaded = ref(false);
const sqmWan = ref("");
const sqmLan = ref("");
const sqmUpload = ref<number | null>(null);
const sqmDownload = ref<number | null>(null);
const sqmOverhead = ref<number | null>(0);
const sqmBusy = ref(false);
const sqmLoading = ref(true);
const sqmError = ref("");
const loadError = computed(() =>
  store.loadState === "failed" ? t("common.load_error") : "",
);
const sqmCountdown = ref(0);
let sqmTimer: ReturnType<typeof setInterval> | null = null;

const devs = computed(() =>
  store.visible_net_devs.filter(
    (d) => d.dev_type?.toLowerCase() !== "loopback",
  ),
);

const appMap = computed(() => store.app_wiring_by_iface);

/* ---------------- 内外网对象表（p-net-settings 视觉基线） ---------------- */
const wanLinks = ref<Awaited<ReturnType<typeof get_all_wan_links>>>([]);
const wanStatuses = ref<Map<string, WanLinkStatus>>(new Map());
const wanTargets = ref<WanQualityTargetView[]>([]);
const linkDiag = ref<LinkDiagnosticsSnapshot | null>(null);
const onlineCount = ref<number | null>(null);
const lanIp = ref<string | null>(null);
const revisions = ref<{ created_at?: number }[]>([]);
const netTab = ref<"all" | "link" | "iface">("all");
const lastRefreshAt = ref("");

function wanTypeShort(l: {
  kind?: { t?: string };
  v4?: { model?: { t?: string } };
}): string {
  const k = l.kind?.t;
  if (k === "pppd" || k === "pppoe_native") return "PPPoE";
  const m = l.v4?.model?.t;
  if (m === "ipcp") return "PPPoE";
  if (m === "dhcp_client") return "DHCP";
  if (m === "static") return t("netset.type_static");
  return t("netset.type_eth");
}
function wanAddr(l: (typeof wanLinks.value)[number]): string {
  const m = l.v4?.model;
  if (m?.t === "static") {
    return `${m.ipv4 || "—"}/${m.ipv4_mask || "—"}`;
  }
  if (m?.t === "ipcp") {
    return l.mss?.enable ? `PPPoE / ${l.mss.clamp_size}` : "PPPoE";
  }
  if (m?.t === "dhcp_client") return `0.0.0.0 / ${t("netset.addr_auto")}`;
  return "—";
}
function wanReading(l: (typeof wanLinks.value)[number]): string {
  const names = [l.section_iface_name(), l.attach_iface_name];
  const target = wanTargets.value.find(
    (q) => q.enabled && names.includes(q.iface) && q.latest,
  );
  const latest = target?.latest;
  if (!latest) return t("netset.reading_unprobed");
  const rtt =
    latest.rtt_avg_ms === null || latest.rtt_avg_ms === undefined
      ? "—"
      : `${latest.rtt_avg_ms.toFixed(1)} ms`;
  const loss = `${latest.loss_pct.toFixed(1)}%`;
  return `${rtt} · ${loss}`;
}
function ifaceSpeed(name: string): string {
  const iface = linkDiag.value?.interfaces?.find((i) => i.name === name);
  const speed = Number(iface?.speed_mbps ?? 0);
  if (!(speed > 0)) return iface?.mtu ? `MTU ${iface.mtu}` : "—";
  return speed >= 1000
    ? `${(speed / 1000).toFixed(speed % 1000 === 0 ? 0 : 1)} Gbps`
    : `${speed} Mbps`;
}

type NetRow = {
  key: string;
  cat: "link" | "iface";
  kind: "wan" | "lan" | "bridge" | "iface";
  name: string;
  type: string;
  addr: string;
  status: string;
  tone: "ok" | "warn" | "off";
  reading: string;
  action: string;
  devName?: string;
  readonly?: boolean;
  to?: { name: string; params: { id: string } };
};

const netRows = computed<NetRow[]>(() => {
  const rows: NetRow[] = [];
  for (const l of wanLinks.value) {
    const st = wanStatuses.value.get(l.id)?.state;
    const running = st === "running";
    rows.push({
      key: `wan:${l.id}`,
      cat: "link",
      kind: "wan",
      name: wan_link_label(l),
      type: `WAN · ${wanTypeShort(l)}`,
      addr: wanAddr(l),
      status: running ? t("netset.state_in_use") : t("netset.state_standby"),
      tone: running ? "ok" : "warn",
      reading: wanReading(l),
      action: t("netset.action_edit"),
      to: { name: "routes.link-settings", params: { id: l.id } },
    });
  }
  const lanDev = devs.value.find((d) => d.zone_type === IfaceZoneType.lan);
  const bridges = devs.value.filter((d) => d.dev_kind === "bridge");
  if (lanDev) {
    const up = lanDev.dev_status.t === "up";
    rows.push({
      key: `lan:${lanDev.name}`,
      cat: "link",
      kind: "lan",
      name: "LAN",
      type: "LAN",
      addr: lanIp.value ?? "—",
      status: up ? t("netset.state_in_use") : t("netset.state_down"),
      tone: up ? "ok" : "off",
      reading:
        onlineCount.value === null
          ? "—"
          : `${onlineCount.value} ${t("netset.host_unit")}`,
      action: t("netset.action_edit"),
      devName: lanDev.name,
    });
  }
  for (const d of bridges) {
    const members = devs.value.filter((x) => x.controller_name === d.name);
    const up = d.dev_status.t === "up";
    rows.push({
      key: `bridge:${d.name}`,
      cat: "link",
      kind: "bridge",
      name: d.name,
      type: t("netset.type_bridge_short"),
      addr: t("netset.bridge_ports", { n: members.length }),
      status: up ? t("netset.state_in_use") : t("netset.state_down"),
      tone: up ? "ok" : "off",
      reading:
        members
          .map((m) => m.name)
          .slice(0, 2)
          .join(" / ") || "—",
      action: t("netset.action_edit"),
      devName: d.name,
    });
  }
  for (const d of devs.value) {
    if (d.dev_kind === "bridge") continue;
    const up = d.dev_status.t === "up";
    const managed = appMap.value.has(d.name);
    rows.push({
      key: `iface:${d.name}`,
      cat: "iface",
      kind: "iface",
      name: d.name,
      type:
        d.dev_kind === "tun"
          ? "TUN"
          : d.wifi_info
            ? "Wi-Fi"
            : t("netset.type_phys"),
      addr: ifaceSpeed(d.name),
      status: up ? t("netset.state_in_use") : t("netset.state_down"),
      tone: up ? "ok" : "off",
      reading: managed ? t("netset.app_managed") : d.dev_type || "—",
      action: t("netset.action_view"),
      devName: d.name,
      readonly: true,
    });
  }
  return rows;
});
const netTabs = computed(() => [
  { key: "all" as const, label: t("netset.tab_all"), n: netRows.value.length },
  {
    key: "link" as const,
    label: t("netset.tab_link"),
    n: netRows.value.filter((r) => r.cat === "link").length,
  },
  {
    key: "iface" as const,
    label: t("netset.tab_iface"),
    n: netRows.value.filter((r) => r.cat === "iface").length,
  },
]);
const filteredRows = computed(() =>
  netTab.value === "all"
    ? netRows.value
    : netRows.value.filter((r) => r.cat === netTab.value),
);
const netCols = computed<ListColumn[]>(() => [
  { key: "name", label: t("netset.col_object"), w: "minmax(0, 220px)" },
  { key: "type", label: t("netset.col_type"), w: "140px" },
  { key: "addr", label: t("netset.col_addr"), w: "minmax(0, 300px)" },
  { key: "status", label: t("netset.col_status"), w: "150px" },
  { key: "reading", label: t("netset.col_reading"), w: "minmax(0, 220px)" },
  { key: "act", label: t("netset.col_action"), w: "minmax(0, 1fr)" },
]);
const lastSavedText = computed(() => {
  const times = revisions.value
    .map((r) => Number(r.created_at ?? 0))
    .filter((v) => Number.isFinite(v) && v > 0)
    .map((v) => (v > 1e12 ? v : v * 1000));
  if (!times.length) return "—";
  const d = new Date(Math.max(...times));
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
});
const netCrumb = computed(() => {
  const q = queryIface.value;
  const hit = netRows.value.find((r) => r.name === q || r.devName === q);
  const name =
    hit?.name ||
    (selected.value?.name ?? devs.value[0]?.name ?? t("netset.title"));
  return `${name} · ${t("netset.crumb_title")}`;
});
function onNetRow(key: string) {
  const row = netRows.value.find((r) => r.key === key);
  if (!row) return;
  if (row.kind === "wan" && row.to) {
    router.push(row.to);
    return;
  }
  if (row.devName) {
    selectedName.value = row.devName;
    detailReadonly.value = !!row.readonly;
    showDetail.value = true;
  }
}
const router = useRouter();

const sqmWanOptions = computed(() =>
  devs.value
    .filter(
      (d) => d.zone_type === IfaceZoneType.wan && !appMap.value.has(d.name),
    )
    .map((d) => ({ label: `${d.name} · WAN`, value: d.name })),
);
const sqmLanOptions = computed(() =>
  devs.value
    .filter(
      (d) => d.zone_type === IfaceZoneType.lan && !appMap.value.has(d.name),
    )
    .map((d) => ({ label: `${d.name} · LAN`, value: d.name })),
);
const sqmCanApply = computed(
  () =>
    !!sqm.value?.supported &&
    !sqmBusy.value &&
    !sqm.value?.pending &&
    !!sqmWan.value &&
    !!sqmLan.value &&
    (sqmUpload.value ?? 0) > 0 &&
    (sqmDownload.value ?? 0) > 0,
);
const sqmStateLabel = computed(() => {
  if (!sqm.value) return "—";
  if (sqm.value.pending) return t("netset.sqm_status_pending");
  if (sqm.value.config.enabled) return t("netset.sqm_status_on");
  return t("netset.sqm_status_off");
});
const sqmStateTone = computed(() => {
  if (!sqm.value) return "gray";
  if (sqm.value.pending) return "prim";
  if (sqm.value.config.enabled) return "mint";
  return "gray";
});

const groups = computed(() => {
  const wan: NetDev[] = [];
  const lan: NetDev[] = [];
  const free: NetDev[] = [];
  const app: NetDev[] = [];
  for (const dev of devs.value) {
    if (appMap.value.has(dev.name)) {
      app.push(dev);
    } else if (dev.zone_type === IfaceZoneType.wan) {
      wan.push(dev);
    } else if (dev.zone_type === IfaceZoneType.lan) {
      lan.push(dev);
    } else {
      free.push(dev);
    }
  }
  return [
    {
      key: "wan",
      label: "netset.group_wan",
      desc: "netset.group_wan_desc",
      rows: wan,
    },
    {
      key: "lan",
      label: "netset.group_lan",
      desc: "netset.group_lan_desc",
      rows: lan,
    },
    {
      key: "free",
      label: "netset.group_unassigned",
      desc: "netset.group_unassigned_desc",
      rows: free,
    },
    {
      key: "app",
      label: "netset.group_app",
      desc: "netset.group_app_desc",
      rows: app,
    },
  ].filter((g) => g.rows.length > 0);
});

const selected = computed(
  () => devs.value.find((d) => d.name === selectedName.value) ?? null,
);
const selectedIsApp = computed(
  () => !!selected.value && appMap.value.has(selected.value.name),
);

const memberOptions = computed(() =>
  devs.value.filter(
    (d) => d.dev_kind !== "bridge" && !appMap.value.has(d.name),
  ),
);

/** VLAN 父口与 PPPoE 拨号口都只能选没有挂在网桥上的物理口。 */
const physicalPorts = computed(() =>
  devs.value.filter(
    (d) =>
      d.dev_kind !== "bridge" &&
      d.dev_kind !== "vlan" &&
      !d.controller_name &&
      !appMap.value.has(d.name),
  ),
);

/** 未分配物理口优先做 VLAN 父口；已承载 WAN/LAN 的网口仍可选，但要先给风险提示。 */
const freePhysicalPorts = computed(() =>
  physicalPorts.value.filter((d) => d.zone_type === IfaceZoneType.undefined),
);
const vlanParentDev = computed(
  () => physicalPorts.value.find((d) => d.name === vlanParent.value) ?? null,
);
const vlanParentOccupied = computed(
  () =>
    !!vlanParentDev.value &&
    vlanParentDev.value.zone_type !== IfaceZoneType.undefined,
);
const pppoeAttachDev = computed(
  () => physicalPorts.value.find((d) => d.name === pppoeAttach.value) ?? null,
);
const pppoeWillDisconnect = computed(
  () =>
    !!pppoeAttachDev.value &&
    pppoeAttachDev.value.zone_type !== IfaceZoneType.undefined,
);

const vlanName = computed(() =>
  vlanParent.value && vlanId.value ? `${vlanParent.value}.${vlanId.value}` : "",
);
watch(pppoeAttach, () => {
  pppoeAcknowledged.value = false;
});

const physicalOptions = computed(() =>
  physicalPorts.value.map((port) => ({
    label: `${port.name} · ${portRole(port)}`,
    value: port.name,
  })),
);

const vlanZoneOptions = computed(() => [
  { label: t("netset.zone_unassigned"), value: IfaceZoneType.undefined },
  { label: "WAN", value: IfaceZoneType.wan },
  { label: "LAN", value: IfaceZoneType.lan },
]);

const summary = computed(() => ({
  total: devs.value.length,
  configured: devs.value.filter(
    (d) =>
      !appMap.value.has(d.name) &&
      (d.zone_type === IfaceZoneType.wan || d.zone_type === IfaceZoneType.lan),
  ).length,
  unassigned: groups.value.find((g) => g.key === "free")?.rows.length ?? 0,
  app: groups.value.find((g) => g.key === "app")?.rows.length ?? 0,
}));

const anchor_effective = computed(() => {
  if (store.loadState === "pending")
    return t("netset.anchor_effective_loading");
  if (store.loadState === "failed") return t("netset.anchor_effective_unknown");
  const s = summary.value;
  return t("netset.anchor_effective", {
    total: s.total,
    configured: s.configured,
    unassigned: s.unassigned,
    app: s.app,
  });
});
const anchor_steps = computed(() => [
  { label: t("netset.anchor_step_edge") },
  { label: t("netset.anchor_step_zone"), active: true },
  { label: t("netset.anchor_step_service") },
]);

/* ---------------- 清单（T2 行表） ----------------
 * 四组（WAN / LAN / 未分配 / 应用占用）合成一张表，组落「区域」列并保留分组计数 chip。
 * 原实现用表内分组行（colspan 6 的 grp 行），一旦某组只有 1 行，读者要多扫两行才知道它属于哪组；
 * 落成列之后同一行的区域与状态在同一横线上。 */
const detailRef = ref<HTMLElement | null>(null);
const zone_filter = useQueryState<string>("zone", "all");

const zone_chips = computed(() => [
  { key: "all", label: t("netset.chip_all"), n: devs.value.length },
  ...groups.value.map((g) => ({
    key: g.key,
    label: t(g.label),
    n: g.rows.length,
  })),
]);

const list_rows = computed(() =>
  groups.value
    .filter((g) => zone_filter.value === "all" || g.key === zone_filter.value)
    .flatMap((g) => g.rows.map((dev) => ({ dev, g }))),
);

const list_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("netset.col_iface"), w: "minmax(0, 1.1fr)" },
  { key: "zone", label: t("netset.col_zone"), w: "132px" },
  { key: "type", label: t("netset.col_type"), w: "minmax(0, 1fr)" },
  { key: "attach", label: t("netset.col_attach"), w: "minmax(0, 1.2fr)" },
  { key: "status", label: t("netset.col_status"), w: "132px" },
  { key: "act", label: t("netset.col_action"), w: "88px" },
]);

/** ListTable 只回 key（这里是接口名），选中态要回查对象。
 *  窄档（<1520）设置段在清单下方，点行后把设置段滚进视野，否则点了看不出变化。 */
function onSelectRow(name: string) {
  const dev = devs.value.find((d) => d.name === name);
  if (!dev) return;
  selectNode(dev);
  if (window.innerWidth < 1520) {
    nextTick(() => {
      detailRef.value?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }
}

/* SQM 两链路状态表：只读，没有 @select 时 ListTable 自动进 is-static（行不可点、无 hover）。 */
const sqm_cols = computed<ListColumn[]>(() => [
  { key: "role", label: t("netset.sqm_col_role"), w: "72px" },
  { key: "iface", label: t("netset.sqm_col_iface"), w: "minmax(0, 1fr)" },
  { key: "rate", label: t("netset.sqm_col_rate"), w: "120px", align: "right" },
  { key: "qdisc", label: t("netset.sqm_col_qdisc"), w: "minmax(0, 1.4fr)" },
  { key: "state", label: t("netset.sqm_col_state"), w: "132px" },
]);

const sqm_rows = computed(() => sqm.value?.links ?? []);

function zoneLabel(zone: IfaceZoneType) {
  if (zone === IfaceZoneType.wan) return "WAN";
  if (zone === IfaceZoneType.lan) return "LAN";
  return t("netset.port_role_free");
}

function zoneTone(zone: IfaceZoneType) {
  if (zone === IfaceZoneType.wan) return "prim";
  if (zone === IfaceZoneType.lan) return "mint";
  return "gray";
}

function portRole(dev: NetDev) {
  if (dev.zone_type === IfaceZoneType.wan) return t("netset.port_role_wan");
  if (dev.zone_type === IfaceZoneType.lan) return t("netset.port_role_lan");
  return t("netset.port_role_free");
}

/** 网桥成员的角色按所属网桥的归属推导：成员口自身 zone 可能仍是 undefined，
    但在 LAN 网桥下它实际承载 LAN，标成「未分配」会误导。 */
function memberRole(dev: NetDev) {
  if (dev.zone_type === IfaceZoneType.undefined && dev.controller_name) {
    const parent = devs.value.find((d) => d.name === dev.controller_name);
    if (parent?.zone_type === IfaceZoneType.lan) {
      return t("netset.port_role_lan_member");
    }
    if (parent?.zone_type === IfaceZoneType.wan) {
      return t("netset.port_role_wan_member");
    }
  }
  return portRole(dev);
}

function typeLabel(dev: NetDev) {
  if (dev.dev_kind === "bridge") return t("topology.bridge");
  if (dev.dev_kind === "vlan") return "VLAN";
  if (dev.wifi_info) return "Wi-Fi";
  if (dev.dev_kind === "tun") return "TUN";
  return dev.dev_type || "—";
}

function statusLabel(dev: NetDev) {
  return dev.dev_status.t === "up"
    ? t("topology.link_state.up")
    : t("topology.link_state.down");
}

function attachLabel(dev: NetDev) {
  if (appMap.value.has(dev.name)) return t("netset.app_managed");
  return dev.controller_name || "—";
}

function selectNode(dev: NetDev) {
  selectedName.value = dev.name;
}

function toggleInitial(name: string) {
  const next = new Set(initialMembers.value);
  if (next.has(name)) next.delete(name);
  else next.add(name);
  initialMembers.value = next;
}

function openAdd() {
  addType.value = "bridge";
  bridgeName.value = "";
  initialMembers.value = new Set();
  // VLAN 默认落在未分配物理口；没有空闲口就不预选，强制用户显式选择并看到风险提示。
  vlanParent.value = freePhysicalPorts.value[0]?.name ?? "";
  vlanId.value = null;
  vlanZone.value = IfaceZoneType.undefined;
  pppoeAttach.value = physicalPorts.value[0]?.name ?? "";
  pppoeUsername.value = "";
  pppoePassword.value = "";
  pppoeDefaultRoute.value = true;
  pppoeAcknowledged.value = false;
  createError.value = "";
  showAdd.value = true;
}

async function submitAdd() {
  createError.value = "";
  if (addType.value === "vlan") {
    if (!vlanParent.value) {
      createError.value = t("netset.vlan_parent_required");
      return;
    }
    if (!vlanId.value || vlanId.value < 1 || vlanId.value > 4094) {
      createError.value = t("netset.vlan_id_invalid");
      return;
    }
    if (vlanName.value.length > 15) {
      createError.value = t("netset.vlan_name_too_long");
      return;
    }
    creating.value = true;
    try {
      await create_vlan({
        name: vlanName.value,
        parent: vlanParent.value,
        vlan_id: vlanId.value,
        zone_type: vlanZone.value,
        enable_in_boot: true,
      });
      await store.UPDATE_INFO();
      selectedName.value = vlanName.value;
      showAdd.value = false;
    } catch (e: any) {
      createError.value = t("netset.create_failed", {
        message: e?.displayed ? t("common.see_notice") : e?.message || "",
      });
    } finally {
      creating.value = false;
    }
    return;
  }

  if (addType.value === "pppoe") {
    if (!pppoeAttach.value) {
      createError.value = t("netset.pppoe_attach_required");
      return;
    }
    if (!pppoeUsername.value.trim()) {
      createError.value = t("netset.pppoe_username_required");
      return;
    }
    if (pppoeWillDisconnect.value && !pppoeAcknowledged.value) {
      createError.value = t("netset.pppoe_ack_required");
      return;
    }
    creating.value = true;
    try {
      const link = default_ethernet_link(pppoeAttach.value);
      link.kind = {
        t: "pppoe_native",
        username: pppoeUsername.value.trim(),
        password: pppoePassword.value,
        requested_mru: 1492,
        ac_name: null,
        lcp_echo_interval: null,
        redial_backoff_base_secs: null,
      };
      link.v4 = {
        enable: true,
        model: { t: "ipcp", default_router: pppoeDefaultRoute.value },
      };
      await create_wan_link(link);
      const zoned = await submitZoneChange({
        ifaceName: pppoeAttach.value,
        zone: IfaceZoneType.wan,
      });
      await store.UPDATE_INFO();
      selectedName.value = pppoeAttach.value;
      showAdd.value = false;
      if (!zoned) {
        // 链路已建、口没划到 WAN：不能静默（判据 12 页面可见处写清谁让谁）。
        message.warning(t("netset.pppoe_zone_skipped"));
      }
    } catch (e: any) {
      createError.value = t("netset.create_failed", {
        message: e?.displayed ? t("common.see_notice") : e?.message || "",
      });
    } finally {
      creating.value = false;
    }
    return;
  }

  const name = bridgeName.value.trim();
  if (!name) {
    createError.value = t("netset.name_required");
    return;
  }
  if (!/^[A-Za-z0-9_-]{1,15}$/.test(name)) {
    createError.value = t("netset.name_invalid");
    return;
  }
  creating.value = true;
  try {
    await create_bridge(name);
    await store.UPDATE_INFO();
    const bridge = devs.value.find((d) => d.name === name);
    if (bridge) {
      for (const memberName of initialMembers.value) {
        const member = devs.value.find((d) => d.name === memberName);
        if (!member) continue;
        await add_controller({
          link_name: member.name,
          link_ifindex: member.index,
          master_name: bridge.name,
          master_ifindex: bridge.index,
        });
      }
      await store.UPDATE_INFO();
      selectedName.value = bridge.name;
    }
    showAdd.value = false;
  } catch (e: any) {
    createError.value = t("netset.create_failed", {
      message: e?.displayed ? t("common.see_notice") : e?.message || "",
    });
  } finally {
    creating.value = false;
  }
}
async function refreshAll() {
  const [links, statuses, quality, diag, lanDevs, revs] = await Promise.all([
    get_all_wan_links().catch(() => null),
    get_wan_link_status().catch(() => null),
    get_wan_quality().catch(() => null),
    get_link_diagnostics().catch(() => null),
    get_lan_devices().catch(() => null),
    list_config_revisions().catch(() => null),
  ]);
  if (links) wanLinks.value = links;
  if (statuses) wanStatuses.value = statuses;
  if (quality) wanTargets.value = quality.targets ?? [];
  if (diag) linkDiag.value = diag;
  if (lanDevs) onlineCount.value = lanDevs.filter((d) => d.online).length;
  if (revs) revisions.value = revs.revisions ?? [];
  const d = new Date();
  lastRefreshAt.value = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  await Promise.allSettled([store.UPDATE_INFO(), loadSqm()]);
  const bridgeLan = devs.value.find(
    (d) => d.dev_kind === "bridge" && d.zone_type === IfaceZoneType.lan,
  );
  if (bridgeLan) {
    const addrs = await get_runtime_ip_addresses(bridgeLan.name).catch(
      () => null,
    );
    lanIp.value = pick_ipv4(addrs);
  } else {
    lanIp.value = null;
  }
}

function defaultSqmWan() {
  return sqmWanOptions.value[0]?.value ?? "";
}
function defaultSqmLan() {
  return (
    sqmLanOptions.value.find((o) => o.value === "br-lan")?.value ??
    sqmLanOptions.value[0]?.value ??
    ""
  );
}
function clearSqmTimer() {
  if (sqmTimer !== null) {
    clearInterval(sqmTimer);
    sqmTimer = null;
  }
}
function startSqmCountdown(seconds: number) {
  clearSqmTimer();
  sqmCountdown.value = Math.max(0, Math.floor(seconds));
  sqmTimer = setInterval(() => {
    if (sqmCountdown.value > 0) sqmCountdown.value -= 1;
    if (sqmCountdown.value <= 0) {
      clearSqmTimer();
      void loadSqm();
    }
  }, 1000);
}
function fillSqmForm(s: SqmStatus) {
  if (sqmLoaded.value) return;
  sqmWan.value = s.config.wan_iface || defaultSqmWan();
  sqmLan.value = s.config.lan_iface || defaultSqmLan();
  sqmUpload.value = s.config.upload_kbps || null;
  sqmDownload.value = s.config.download_kbps || null;
  sqmOverhead.value = s.config.overhead ?? 0;
  sqmLoaded.value = true;
}
async function loadSqm() {
  sqmError.value = "";
  sqmLoading.value = true;
  try {
    const s = await get_sqm();
    sqm.value = s;
    fillSqmForm(s);
    if (s.pending?.seconds_left) startSqmCountdown(s.pending.seconds_left);
  } catch (e: any) {
    sqmError.value = t("netset.sqm_failed", {
      message: e?.displayed ? t("common.see_notice") : e?.message || "",
    });
  } finally {
    sqmLoading.value = false;
  }
}
async function submitSqm() {
  sqmError.value = "";
  if (!sqmWan.value || !sqmLan.value) {
    sqmError.value = t("netset.sqm_need_iface");
    return;
  }
  const up = sqmUpload.value ?? 0;
  const down = sqmDownload.value ?? 0;
  if (up <= 0 || down <= 0) {
    sqmError.value = t("netset.sqm_need_rate");
    return;
  }
  sqmBusy.value = true;
  try {
    const res = await apply_sqm({
      wan_iface: sqmWan.value,
      lan_iface: sqmLan.value,
      upload_kbps: up,
      download_kbps: down,
      overhead: sqmOverhead.value ?? 0,
    });
    sqm.value = await get_sqm();
    startSqmCountdown(res.seconds_left);
    message.success(t("netset.sqm_applied_temp"));
  } catch (e: any) {
    sqmError.value = t("netset.sqm_failed", {
      message: e?.displayed ? t("common.see_notice") : e?.message || "",
    });
  } finally {
    sqmBusy.value = false;
  }
}
async function confirmSqm() {
  const token = sqm.value?.pending?.token;
  if (!token) return;
  sqmBusy.value = true;
  sqmError.value = "";
  try {
    sqm.value = await confirm_sqm(token);
    clearSqmTimer();
    sqmCountdown.value = 0;
    message.success(t("netset.sqm_saved"));
  } catch (e: any) {
    sqmError.value = t("netset.sqm_failed", {
      message: e?.displayed ? t("common.see_notice") : e?.message || "",
    });
  } finally {
    sqmBusy.value = false;
  }
}
async function stopSqm() {
  sqmBusy.value = true;
  sqmError.value = "";
  try {
    sqm.value = await disable_sqm();
    clearSqmTimer();
    sqmCountdown.value = 0;
    message.success(t("netset.sqm_disabled"));
  } catch (e: any) {
    sqmError.value = t("netset.sqm_failed", {
      message: e?.displayed ? t("common.see_notice") : e?.message || "",
    });
  } finally {
    sqmBusy.value = false;
  }
}
function formatSqmRate(kbps: number) {
  if (!kbps) return "—";
  return kbps >= 1000
    ? `${(kbps / 1000).toFixed(kbps % 1000 === 0 ? 0 : 1)} Mbit/s`
    : `${kbps} kbit/s`;
}

/* 左栏「点谁看谁」：桥行 / 接口行都落本页，靠 `?iface=<name>` 指定对象。
   查询串要跟着路由变（SPA 内换行不会重新 mount，读一次 `window.location.search` 只会认第一次）。 */
const route = useRoute();
const queryIface = computed(() => String(route.query.iface ?? ""));

watch(
  devs,
  (list) => {
    if (!list.length) return;
    const want = queryIface.value;
    if (want && list.some((d) => d.name === want)) {
      selectedName.value = want;
      return;
    }
    if (
      !selectedName.value ||
      !list.some((d) => d.name === selectedName.value)
    ) {
      selectedName.value = list[0].name;
    }
  },
  { immediate: true },
);

/* 同页内再从左栏点另一张口：设备列表不变，上面的 watch 不会触发，这里补一次。 */
watch(queryIface, (want) => {
  if (want && devs.value.some((d) => d.name === want))
    selectedName.value = want;
});

function syncTopbar() {
  set_page_object(t("netset.crumb_device"), netCrumb.value);
  set_page_topbar({ meta: [t("netset.page_note")] });
}
watch(netCrumb, syncTopbar);
onMounted(async () => {
  syncTopbar();
  await refreshAll();
});
onBeforeUnmount(() => {
  clearSqmTimer();
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page netset-page">
    <div class="pg-head">
      <div>
        <h2 class="pg-title">{{ t("routes.net-settings") }}</h2>
        <div class="pg-lede">{{ t("netset.page_lede") }}</div>
      </div>
      <PageFresh @refresh="refreshAll" />
      <div class="pg-actions">
        <n-button type="primary" @click="openAdd">
          {{ t("netset.add_interface") }}
        </n-button>
      </div>
      <span class="pg-sp" />
    </div>

    <ConceptAnchor
      :what="t('netset.anchor_what')"
      :layer="t('netset.anchor_layer')"
      :impact="t('netset.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert v-if="loadError" type="error" class="netset-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refreshAll">
        {{ t("common.retry") }}
      </button>
    </n-alert>

    <div class="net-panel">
      <div class="net-panel__bar">
        <button
          v-for="tab in netTabs"
          :key="tab.key"
          type="button"
          class="list-chip"
          :class="{ 'is-on': netTab === tab.key }"
          @click="netTab = tab.key"
        >
          {{ tab.label }} {{ tab.n }}
        </button>
        <span class="net-panel__sp"></span>
        <span class="net-panel__meta">
          {{
            t("netset.show_count", {
              shown: filteredRows.length,
              total: netRows.length,
            })
          }}
          · {{ t("netset.last_saved", { time: lastSavedText }) }}
        </span>
      </div>
      <div class="net-thead">
        <span class="net-c-obj">{{ t("netset.col_object") }}</span>
        <span class="net-c-type">{{ t("netset.col_type") }}</span>
        <span class="net-c-addr">{{ t("netset.col_addr") }}</span>
        <span class="net-c-status">{{ t("netset.col_status") }}</span>
        <span class="net-c-reading">{{ t("netset.col_reading") }}</span>
        <span class="net-c-act">{{ t("netset.col_action") }}</span>
      </div>
      <div v-if="!filteredRows.length" class="net-empty-state">
        <p>{{ t("netset.empty") }}</p>
        <button type="button" class="list-act" @click="openAdd">
          {{ t("netset.add_interface") }}
        </button>
      </div>
      <div
        v-for="row in filteredRows"
        :key="row.key"
        class="net-row"
        :class="{ 'is-on': showDetail && selectedName === row.devName }"
        @click="onNetRow(row.key)"
      >
        <span class="net-c-obj">{{ row.name }}</span>
        <span class="net-c-type">{{ row.type }}</span>
        <span class="net-c-addr">{{ row.addr }}</span>
        <span class="net-c-status"
          ><i class="net-dot" :class="`is-${row.tone}`"></i
          >{{ row.status }}</span
        >
        <span class="net-c-reading">{{ row.reading }}</span>
        <span class="net-c-act">
          <RouterLink v-if="row.to" :to="row.to" class="net-act" @click.stop>{{
            row.action
          }}</RouterLink>
          <button
            v-else
            type="button"
            class="net-act net-act--btn"
            @click.stop="onNetRow(row.key)"
          >
            {{ row.action }}
          </button>
        </span>
      </div>
      <div class="net-panel__foot">
        <span>{{
          t("netset.show_count", {
            shown: filteredRows.length,
            total: netRows.length,
          })
        }}</span>
        <span>{{
          t("netset.recent_update", { time: lastRefreshAt || "—" })
        }}</span>
        <span class="net-panel__sp"></span>
        <span>{{ t("netset.action_right") }}</span>
      </div>
    </div>

    <div class="net-notes">
      <div class="net-notes__head">
        <span class="t">{{ t("netset.notes_title") }}</span>
        <span class="s">{{ t("netset.notes_sub") }}</span>
      </div>
      <div class="net-notes__grid">
        <div class="net-note">
          <b>{{ t("netset.note_entry_t") }}</b>
          <p>{{ t("netset.note_entry_b") }}</p>
        </div>
        <div class="net-note">
          <b>{{ t("netset.note_related_t") }}</b>
          <p>{{ t("netset.note_related_b") }}</p>
        </div>
        <div class="net-note">
          <b>{{ t("netset.note_edge_t") }}</b>
          <p>{{ t("netset.note_edge_b") }}</p>
        </div>
      </div>
    </div>

    <div class="netset-body">
      <div class="netset-main">
        <div class="pg-sec pg-sec--list netset-list">
          <div class="pg-sec__head">
            {{ t("netset.title") }}
            <span class="pg-note">
              {{
                t("netset.summary", {
                  total: summary.total,
                  configured: summary.configured,
                  unassigned: summary.unassigned,
                  app: summary.app,
                })
              }}
            </span>
            <div class="list-chips" role="tablist">
              <button
                v-for="c in zone_chips"
                :key="c.key"
                class="list-chip"
                :class="{ 'is-on': zone_filter === c.key }"
                role="tab"
                :aria-selected="zone_filter === c.key"
                @click="zone_filter = c.key"
              >
                {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
              </button>
            </div>
            <span class="pg-sec__act">
              <router-link class="list-act is-muted" to="/topology">
                {{ t("netset.topology_link") }}
              </router-link>
            </span>
          </div>

          <div class="pg-list-body">
            <ListTable
              class="list-grow"
              :loading="store.loadState === 'pending'"
              :cols="list_cols"
              :rows="list_rows"
              density="line"
              :selected="selectedName"
              :row-key="(row: any) => row.dev.name"
              :empty-title="t('netset.empty')"
              :empty-hint="t('netset.page_lede')"
              :empty-label="t('netset.add_interface')"
              empty-clickable
              @empty-action="openAdd"
              @select="onSelectRow"
            >
              <template #cell-name="{ row }">
                <div class="ns-name">
                  <strong class="mono">{{ row.dev.name }}</strong>
                  <span class="ns-sub" :title="t(row.g.desc)">{{
                    t(row.g.label)
                  }}</span>
                </div>
              </template>
              <template #cell-zone="{ row }">
                <span
                  class="list-st"
                  :class="
                    row.dev.zone_type === IfaceZoneType.undefined
                      ? 'is-off'
                      : ''
                  "
                  >{{ memberRole(row.dev) }}</span
                >
              </template>
              <template #cell-type="{ row }">{{ typeLabel(row.dev) }}</template>
              <template #cell-attach="{ row }">{{
                attachLabel(row.dev)
              }}</template>
              <template #cell-status="{ row }">
                <span
                  class="list-st"
                  :class="row.dev.dev_status.t === 'up' ? '' : 'is-off'"
                  >{{ statusLabel(row.dev) }}</span
                >
              </template>
              <template #cell-act="{ row }">
                <span class="list-act is-muted">{{
                  appMap.has(row.dev.name)
                    ? t("netset.action_view")
                    : t("netset.action_set")
                }}</span>
              </template>
            </ListTable>
          </div>
        </div>

        <div class="pg-sec pg-sec--panel netset-sqm">
          <div class="pg-sec__head">
            {{ t("netset.sqm_title") }}
            <span class="pg-note">{{ t("netset.sqm_desc") }}</span>
            <span class="pg-sec__act">
              <span
                class="list-st"
                :class="sqm?.config.enabled ? '' : 'is-off'"
                >{{ sqmStateLabel }}</span
              >
              <button
                class="list-act is-warn"
                :disabled="sqmBusy || (!sqm?.config.enabled && !sqm?.pending)"
                @click="stopSqm"
              >
                {{ t("netset.sqm_disable") }}
              </button>
              <n-button
                size="small"
                type="primary"
                :loading="sqmBusy"
                :disabled="!sqmCanApply"
                @click="submitSqm"
              >
                {{ t("netset.sqm_apply") }}
              </n-button>
            </span>
          </div>

          <div class="pg-sec__body">
            <div v-if="sqm && !sqm.supported" class="sqm-warn">
              {{ t("netset.sqm_unsupported") }}
            </div>
            <div v-if="sqm?.config.last_error" class="sqm-warn">
              {{
                t("netset.sqm_last_error", { message: sqm.config.last_error })
              }}
            </div>

            <div class="form-grid">
              <div class="form-row">
                <span class="form-label">{{
                  t("netset.sqm_lab_up_port")
                }}</span>
                <div class="form-ctl">
                  <n-select
                    v-model:value="sqmWan"
                    :options="sqmWanOptions"
                    :placeholder="t('netset.sqm_iface_ph')"
                  />
                </div>
                <span class="form-hint">{{ t("netset.sqm_wan_desc") }}</span>
              </div>

              <div class="form-row">
                <span class="form-label">{{
                  t("netset.sqm_lab_down_port")
                }}</span>
                <div class="form-ctl">
                  <n-select
                    v-model:value="sqmLan"
                    :options="sqmLanOptions"
                    :placeholder="t('netset.sqm_iface_ph')"
                  />
                </div>
                <span class="form-hint">{{ t("netset.sqm_lan_desc") }}</span>
              </div>

              <div class="form-row">
                <span class="form-label">{{
                  t("netset.sqm_lab_up_rate")
                }}</span>
                <div class="form-ctl">
                  <n-input-number
                    v-model:value="sqmUpload"
                    :min="1"
                    :max="1000000"
                    :step="1000"
                    :show-button="false"
                    :placeholder="t('netset.sqm_rate_ph')"
                  />
                </div>
                <span class="form-hint">kbit/s</span>
              </div>

              <div class="form-row">
                <span class="form-label">{{
                  t("netset.sqm_lab_down_rate")
                }}</span>
                <div class="form-ctl">
                  <n-input-number
                    v-model:value="sqmDownload"
                    :min="1"
                    :max="1000000"
                    :step="1000"
                    :show-button="false"
                    :placeholder="t('netset.sqm_rate_ph')"
                  />
                </div>
                <span class="form-hint">kbit/s</span>
              </div>

              <div class="form-row">
                <span class="form-label">{{ t("netset.sqm_overhead") }}</span>
                <div class="form-ctl">
                  <n-input-number
                    v-model:value="sqmOverhead"
                    :min="0"
                    :max="100"
                    :show-button="false"
                  />
                </div>
                <span class="form-hint">{{
                  t("netset.sqm_overhead_hint")
                }}</span>
              </div>

              <div class="form-row">
                <span class="form-label">{{ t("netset.sqm_fixed") }}</span>
                <div class="form-ctl is-auto">
                  <b class="sqm-fixed-v">{{ t("netset.sqm_fixed_value") }}</b>
                </div>
              </div>
            </div>

            <div class="ns-subsec">
              <div class="ns-subsec__t">{{ t("netset.sqm_col_state") }}</div>
              <ListTable
                :loading="sqmLoading"
                :cols="sqm_cols"
                :rows="sqm_rows"
                density="line"
              >
                <template #cell-role="{ row }">{{
                  row.role === "wan" ? "WAN" : "LAN"
                }}</template>
                <template #cell-iface="{ row }">
                  <span class="mono">{{ row.iface || "—" }}</span>
                </template>
                <template #cell-rate="{ row }">{{
                  formatSqmRate(row.configured_kbps)
                }}</template>
                <template #cell-qdisc="{ row }">
                  <span :title="row.qdisc">{{ row.qdisc }}</span>
                </template>
                <template #cell-state="{ row }">
                  <span class="list-st" :class="row.applied ? '' : 'is-off'">{{
                    row.applied
                      ? t("netset.sqm_applied")
                      : t("netset.sqm_not_applied")
                  }}</span>
                </template>
              </ListTable>
            </div>

            <div v-if="sqm?.pending" class="sqm-pending">
              <div>
                <b>{{ t("netset.sqm_pending_title") }}</b>
                <p>
                  {{
                    t("netset.sqm_pending_desc", {
                      seconds: sqmCountdown,
                    })
                  }}
                </p>
              </div>
              <n-button type="primary" :loading="sqmBusy" @click="confirmSqm">
                {{ t("netset.sqm_confirm", { seconds: sqmCountdown }) }}
              </n-button>
            </div>

            <div v-if="sqmError" class="add-err">
              <span>{{ sqmError }}</span>
              <button type="button" class="list-act" @click="loadSqm()">
                {{ t("common.retry") }}
              </button>
            </div>
          </div>
        </div>
      </div>
      <div class="netset-side">
        <div ref="detailRef" class="pg-sec pg-sec--panel netset-detail">
          <div class="pg-sec__head">
            {{ selected?.name }} · {{ t("netset.detail_title") }}
            <span v-if="selected" class="pg-note">
              {{ zoneLabel(selected.zone_type) }} · {{ typeLabel(selected) }} ·
              {{ statusLabel(selected) }}
            </span>
            <span class="pg-sec__act">
              <span v-if="selectedIsApp" class="list-chip is-on">
                {{ t("netset.readonly_app") }}
              </span>
            </span>
          </div>
          <div class="pg-sec__body">
            <IfaceSettingsForm
              v-if="selected"
              :key="selected.index"
              :node="selected"
              :devs="devs"
              :app-map="appMap"
              :readonly="selectedIsApp"
              @refresh="refreshAll"
              @select="selectNode"
            />
            <div v-else class="list-empty">
              <b>{{ t("netset.detail_empty") }}</b>
              <button type="button" class="list-act" @click="openAdd">
                {{ t("netset.add_interface") }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
    <n-drawer v-model:show="showDetail" :width="620" placement="right">
      <n-drawer-content
        :title="
          selected
            ? `${selected.name} · ${t('netset.detail_title')}`
            : t('netset.detail_title')
        "
      >
        <IfaceSettingsForm
          v-if="selected"
          :key="selected.index"
          :node="selected"
          :devs="devs"
          :app-map="appMap"
          :readonly="selectedIsApp || detailReadonly"
          @refresh="refreshAll"
          @select="selectNode"
        />
        <div v-else class="netset-detail-empty">
          <p>{{ t("netset.detail_empty") }}</p>
          <button type="button" class="list-act" @click="openAdd">
            {{ t("netset.add_interface") }}
          </button>
        </div>
      </n-drawer-content>
    </n-drawer>

    <n-modal v-model:show="showAdd" :mask-closable="!creating">
      <n-card
        class="add-card"
        :title="t('netset.add_title')"
        :bordered="false"
        role="dialog"
        aria-modal="true"
      >
        <div class="add-desc">{{ t("netset.add_desc") }}</div>
        <div class="add-types">
          <button
            v-for="kind in ['bridge', 'vlan', 'pppoe'] as const"
            :key="kind"
            type="button"
            class="add-type"
            :class="{ on: addType === kind }"
            @click="addType = kind"
          >
            <span class="add-type__t"
              ><b>{{
                t(
                  kind === "bridge"
                    ? "netset.type_bridge"
                    : kind === "vlan"
                      ? "netset.type_vlan"
                      : "netset.type_pppoe",
                )
              }}</b>
            </span>
            <span class="add-type__d">{{
              t(
                kind === "bridge"
                  ? "netset.type_bridge_desc"
                  : kind === "vlan"
                    ? "netset.type_vlan_desc"
                    : "netset.type_pppoe_desc",
              )
            }}</span>
          </button>
        </div>

        <div v-if="addType === 'bridge'" class="add-form">
          <label class="add-row">
            <span>{{ t("netset.bridge_name") }}</span>
            <n-input
              v-model:value="bridgeName"
              :placeholder="t('netset.bridge_name_placeholder')"
              maxlength="15"
              show-count
            />
          </label>
          <div class="add-row add-row--block">
            <span>{{ t("netset.initial_members") }}</span>
            <div class="add-hint">{{ t("netset.initial_members_hint") }}</div>
            <div class="add-chips">
              <button
                v-for="port in memberOptions"
                :key="port.name"
                type="button"
                class="add-chip"
                :class="{ on: initialMembers.has(port.name) }"
                @click="toggleInitial(port.name)"
              >
                <span class="mono">{{ port.name }}</span>
                <em>{{ memberRole(port) }}</em>
              </button>
              <span v-if="!memberOptions.length" class="add-empty">
                {{ t("netset.no_member") }}
                <button type="button" class="list-act" @click="showAdd = false">
                  {{ t("netset.no_member_action") }}
                </button>
              </span>
            </div>
          </div>
          <div v-if="createError" class="add-err">{{ createError }}</div>
        </div>
        <div v-else-if="addType === 'vlan'" class="add-form">
          <label class="add-row">
            <span>{{ t("netset.vlan_parent") }}</span>
            <n-select
              v-model:value="vlanParent"
              size="small"
              :options="physicalOptions"
              :placeholder="t('netset.vlan_parent_ph')"
            />
          </label>
          <label class="add-row">
            <span>{{ t("netset.vlan_id") }}</span>
            <n-input-number
              v-model:value="vlanId"
              size="small"
              :min="1"
              :max="4094"
              :placeholder="t('netset.vlan_id_ph')"
            />
          </label>
          <label class="add-row">
            <span>{{ t("netset.vlan_zone") }}</span>
            <n-select
              v-model:value="vlanZone"
              size="small"
              :options="vlanZoneOptions"
            />
          </label>
          <div class="add-preview">
            {{ t("netset.vlan_name") }}：
            <b>{{ vlanName || "—" }}</b>
          </div>
          <div v-if="!freePhysicalPorts.length" class="add-warn">
            {{ t("netset.vlan_no_free_parent") }}
          </div>
          <div v-if="vlanParentOccupied" class="add-warn">
            {{ t("netset.vlan_parent_occupied") }}
          </div>
          <div v-if="createError" class="add-err">{{ createError }}</div>
        </div>
        <div v-else class="add-form">
          <label class="add-row">
            <span>{{ t("netset.pppoe_attach") }}</span>
            <n-select
              v-model:value="pppoeAttach"
              size="small"
              :options="physicalOptions"
              :placeholder="t('netset.pppoe_attach_ph')"
            />
          </label>
          <label class="add-row">
            <span>{{ t("netset.pppoe_username") }}</span>
            <n-input
              v-model:value="pppoeUsername"
              size="small"
              :placeholder="t('netset.pppoe_username_ph')"
            />
          </label>
          <label class="add-row">
            <span>{{ t("netset.pppoe_password") }}</span>
            <n-input
              v-model:value="pppoePassword"
              type="password"
              size="small"
              show-password-on="click"
            />
          </label>
          <label class="add-row">
            <span>{{ t("netset.address_default_route") }}</span>
            <n-switch v-model:value="pppoeDefaultRoute" size="small" />
          </label>
          <div class="add-preview">
            {{ t("netset.pppoe_hint") }}
          </div>
          <div v-if="pppoeWillDisconnect" class="add-warn">
            {{ t("netset.pppoe_disconnect_warning") }}
          </div>
          <div
            v-if="pppoeWillDisconnect && pppoeAttach && pppoeUsername.trim()"
            class="add-ack"
          >
            <n-checkbox v-model:checked="pppoeAcknowledged">
              {{ t("netset.pppoe_ack") }}
            </n-checkbox>
          </div>
          <div v-if="createError" class="add-err">{{ createError }}</div>
        </div>

        <template #footer>
          <n-flex justify="end">
            <n-button :disabled="creating" @click="showAdd = false">{{
              t("netset.cancel")
            }}</n-button>
            <n-button
              type="primary"
              :loading="creating"
              :disabled="
                (addType === 'bridge' && !bridgeName.trim()) ||
                (addType === 'vlan' && (!vlanParent || !vlanId)) ||
                (addType === 'pppoe' &&
                  (!pppoeAttach ||
                    !pppoeUsername.trim() ||
                    (pppoeWillDisconnect && !pppoeAcknowledged)))
              "
              @click="submitAdd"
            >
              {{ creating ? t("netset.creating") : t("netset.create") }}
            </n-button>
          </n-flex>
        </template>
      </n-card>
    </n-modal>
  </div>
</template>

<style scoped>
.netset-page {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

/* 三段分工：清单 + SQM 在主栏，接口设置在右栏。
 * 三段都参与分高会把清单压死——1440 实测清单段高 0、段头与 SQM 段头叠在一行；
 * 2560 也只露 1 行。主栏吃剩余高度、两段按内容高、主栏自滚，右栏固定 620 自滚。 */
/* 必须带 `.netset-page` 前缀：hig.css 的 `html[data-skin="hig"] .pg-page > *`（0,2,1）
 * 会把单类的 `.netset-body`（0,2,0）压成 flex:0 0 auto，body 就不吃剩余高度了。 */
.netset-page > .netset-body {
  display: flex;
  gap: 12px;
  flex: 1 1 0;
  min-height: 0;
}
/* 右栏自己滚：不让设置段的内容高把 body 行撑破（实测 1802 高、右栏 620 宽时整页被裁）。 */
.netset-body > .netset-side {
  height: 100%;
  max-height: 100%;
}
.netset-main {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  padding-right: 4px;
}
.netset-side {
  display: flex;
  flex-direction: column;
  flex: 0 0 620px;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
}
/* 主栏两段分工：清单按内容高但可压缩（`0 1 auto` + `min-height:0`，行多时在段内滚），
 * SQM 按内容高常驻。写成 `1 1 auto` 会让筛选后只剩 3 行的清单也占满 752，下方留一片空白。 */
.netset-page .netset-list {
  flex: 0 1 auto !important;
  min-height: 0;
  max-height: 100%;
}
/* 右栏设置段吃满右栏高度、段体自滚：面板只到内容高（555）时右栏下半截留空，
 * 看着像没加载完；吃满 + 段体滚动后右栏只有一层滚动条。 */
.netset-page .netset-detail {
  flex: 1 1 auto !important;
  min-height: 0;
  max-height: 100%;
  overflow: hidden;
}
.netset-page .netset-detail > .pg-sec__body {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
}
/* 段头右端两枚轻动作之间要留缝，贴在一起会看成一条链接。 */
.netset-page .pg-sec__head .pg-sec__act {
  display: flex;
  align-items: center;
  gap: 12px;
}

/* 宽档：页面高度取自外壳，主栏与右栏在一屏内各滚。
 * 窄档不取 100%——单列内容高 2000+，页面要按内容撑开交给外层滚，固定 100% 会被裁掉。 */
@media (min-width: 1520px) {
  .pg-page.netset-page {
    height: 100%;
    min-height: 0;
  }
}

/* 窄档（<1520，与全站窄档同档）：右栏放不下表单两列，改单列整页滚。
 * 单列时页面不再限高（.pg-page 默认 flex:1 会被外壳压成一屏），按内容撑开交给外层滚。 */
@media (max-width: 1519px) {
  .pg-page.netset-page {
    flex: 0 0 auto;
    height: auto;
  }
  .netset-page > .netset-body {
    flex: 0 0 auto;
    flex-direction: column;
  }
  .netset-main,
  .netset-side {
    flex: 0 0 auto;
    overflow-y: visible;
  }
  .netset-page > .netset-body > .netset-side {
    height: auto;
    max-height: none;
  }
  /* 单列时设置段回落内容高，否则 flex:1 会把它拉成整屏。 */
  .netset-page .netset-detail {
    flex: 0 0 auto !important;
    max-height: none;
  }
  .netset-page .netset-detail > .pg-sec__body {
    overflow-y: visible;
  }
}
.add-desc {
  color: var(--hig-text3);
  font-size: 11.5px;
}
.add-types {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
  margin-top: 14px;
}
.add-type {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 12px;
  border: 1px solid var(--hig-separator);
  border-radius: 11px;
  background: var(--hig-card);
  color: var(--hig-text3);
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.add-type.on {
  border-color: var(--hig-accent);
  background: color-mix(in srgb, var(--hig-accent) 7%, var(--hig-card));
}
.add-type__t {
  display: flex;
  align-items: center;
  gap: 6px;
}
.add-type__t b {
  color: var(--hig-text);
  font-size: 13px;
}
.add-type__t em {
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 9.5px;
  font-style: normal;
}
.add-type__d {
  font-size: 11px;
  line-height: 1.5;
}
.add-form {
  margin-top: 14px;
}
.add-row {
  display: grid;
  grid-template-columns: 116px minmax(0, 1fr);
  gap: 6px 14px;
  align-items: center;
  padding: 10px 0;
  border-top: 1px solid var(--hig-separator);
}
.add-row > span {
  color: var(--hig-text2);
  font-size: 12px;
}
.add-row--block {
  align-items: start;
}
.add-row--block .add-chips,
.add-row--block .add-hint {
  grid-column: 2;
}
.add-hint {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.5;
}
.add-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 4px;
}
.add-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 9px;
  border: 1px solid var(--hig-separator);
  border-radius: 8px;
  background: var(--hig-field);
  color: var(--hig-text2);
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
}
.add-chip.on {
  border-color: var(--hig-accent);
  background: color-mix(in srgb, var(--hig-accent) 9%, var(--hig-card));
  color: var(--hig-text);
  font-weight: 600;
}
.add-chip em {
  color: var(--hig-text3);
  font-size: 9.5px;
  font-style: normal;
  font-weight: 400;
}
.add-empty {
  color: var(--hig-text3);
  font-size: 11.5px;
}
.add-err {
  padding: 4px 0;
  color: var(--hig-danger, #d64545);
  font-size: 11.5px;
}
.add-warn {
  margin-top: 8px;
  padding: 8px 10px;
  border: 1px solid
    color-mix(in srgb, var(--hig-warning, #c58a1c) 30%, transparent);
  border-radius: 8px;
  background: color-mix(
    in srgb,
    var(--hig-warning, #c58a1c) 8%,
    var(--hig-card)
  );
  color: var(--hig-text2);
  font-size: 11.5px;
  line-height: 1.55;
}
.add-ack {
  margin-top: 8px;
}
.add-card {
  width: min(720px, calc(100vw - 32px));
}

/* 桌面保持六列表格；移动端换成卡片，避免 428/372 的横向裁切。 */
.netset-cards {
  display: none;
}
.netset-cgroup-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 0 2px;
  color: var(--hig-text2);
  font-size: 12px;
}
.netset-cgroup-head b {
  font-size: 13px;
  font-weight: 600;
}
.netset-cgroup-head em {
  color: var(--hig-text3);
  font-style: normal;
}
.sqm-field--inline {
  display: flex;
  align-items: center;
  gap: 8px;
}
.sqm-field--inline > span {
  white-space: nowrap;
}
.sqm-field--inline :deep(.n-input-number) {
  width: 120px;
}
.sqm-fixed b {
  color: var(--hig-text2);
  font-weight: 600;
}
.sqm-pending {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 14px;
  border: 1px solid
    color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
  border-radius: var(--hig-r-ctl);
  background: color-mix(in srgb, var(--hig-accent) 8%, transparent);
}
.sqm-pending b {
  color: var(--hig-text);
  font-size: 13px;
  line-height: 20px;
}
.sqm-pending p {
  margin: 2px 0 0;
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}
.sqm-warn {
  padding: 10px 12px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

@media (max-width: 900px) {
  .netset-table-wrap .netset-table {
    display: none;
  }
  .netset-cgroup-head {
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--hig-field);
  }
  .add-types {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 640px) {
  .sqm-field--inline {
    align-items: flex-start;
    flex-direction: column;
  }
  .sqm-pending {
    align-items: flex-start;
    flex-direction: column;
  }
}

/* ── N26：/net-settings 页专属件（段壳、行表、字段行统一走 v0 标准件）───────
 * 清单段 .pg-sec--list、设置段 / SQM 段 .pg-sec--panel、SQM 字段行 .form-row，
 * 本页只留两类自有件：行表里的「接口名 + 组名」双行，与 SQM 的固定值一行。 */
.ns-name {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.ns-name strong {
  font-size: 13px;
  font-weight: 600;
  line-height: 18px;
  color: var(--v0-txt, #161b23);
  letter-spacing: 0;
}
.ns-sub {
  font-size: 11.5px;
  line-height: 15px;
  color: var(--v0-faint, #98a1ad);
}
.ns-subsec {
  margin-top: 16px;
}
.ns-subsec__t {
  margin-bottom: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-mut, #6a7480);
}
.sqm-fixed-v {
  font-size: 13px;
  line-height: 18px;
  color: var(--v0-txt, #161b23);
}

/* ---------------- p-net-settings 视觉基线：统一对象表 + 入口与边界 ---------------- */
.netset-page {
  gap: 12px;
}
.netset-page > .netset-body {
  display: none !important;
}
.netset-page :deep(.concept-anchor) {
  display: none !important;
}
@media (min-width: 1920px) {
  .netset-page > .pg-head {
    display: none;
  }
}
.netset-page > .net-panel {
  flex: 1 1 auto !important;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
}
.net-panel__bar {
  flex: 0 0 58px;
  height: 58px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.net-panel__sp {
  flex: 1;
}
.net-panel__meta {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.net-thead,
.net-row {
  display: grid;
  grid-template-columns: 220px 140px 300px 150px 220px minmax(0, 1fr);
  align-items: center;
  padding: 0 20px;
  min-width: 0;
}
.net-thead {
  flex: 0 0 36px;
  height: 36px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.net-row {
  min-height: 100px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
  font-size: 13px;
  color: var(--v0-txt, #161b23);
  cursor: pointer;
}
.net-row:hover {
  background: var(--v0-hover, #f7f9fc);
}
.net-row.is-on {
  background: var(--v0-hover, #f7f9fc);
}
.net-thead > span,
.net-row > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding-right: 12px;
}
.net-c-status {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.net-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 8px;
  background: var(--v0-faint, #98a1ad);
}
.net-dot.is-ok {
  background: #16a34a;
}
.net-dot.is-warn {
  background: #d97706;
}
.net-dot.is-off {
  background: var(--v0-faint, #98a1ad);
}
.net-act {
  border: 0;
  background: none;
  padding: 0;
  font: inherit;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
  text-decoration: none;
  white-space: nowrap;
}
.net-act:hover {
  text-decoration: underline;
}
.net-panel__foot {
  flex: 0 0 42px;
  height: 42px;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 0 20px;
  border-top: 1px solid var(--v0-line2, #eef0f3);
  color: var(--v0-faint, #98a1ad);
  font-size: 12px;
}
.net-empty-state,
.netset-detail-empty {
  padding: 32px 20px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
  display: flex;
  align-items: center;
  gap: 12px;
}
.net-notes {
  flex: 0 0 auto;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
  padding: 12px 20px 16px;
}
.net-notes__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 12px;
}
.net-notes__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #161b23);
}
.net-notes__head .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.net-notes__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.net-note {
  min-height: 132px;
  padding: 12px 16px;
  border: 1px solid #f1e1cf;
  border-radius: 10px;
  background: #fbf3e9;
  color: #7c4a24;
  font-size: 12px;
  line-height: 1.7;
}
.net-note b {
  display: block;
  font-size: 13px;
  font-weight: 650;
  color: #8a4b22;
  margin-bottom: 4px;
}
.net-note p {
  margin: 0;
}
/* 新增按钮所在旧头在宽屏隐藏，但窄屏保留；Detail 表单仍在抽屉里。 */
@media (max-width: 1519px) {
  .net-thead,
  .net-row {
    grid-template-columns: 180px 120px 220px 120px 160px minmax(120px, 1fr);
  }
  .net-panel {
    overflow-x: auto;
  }
}
</style>
