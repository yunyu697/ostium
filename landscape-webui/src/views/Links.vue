<script setup lang="ts">
/**
 * `/links` 全部链路（T2 对象家页，帧 `docs/design/v0/screens.html` f-t2 L223–L492）。
 *
 * 帧给的形态（逐件可回读）：
 *   页头对象栏 L258（crumb「链路 全部链路」由顶条负责）→ 砖内 58 工具条 L266
 *   → 表头 36、九列（300 / 150 / 120 / 150→ / 140→ / 130→ / 110→ / flex / 84→）L271
 *   → 行 118，首列两行文案（名 15/650 + 副行 11.5 灰）L277。
 *
 * 三处按后端事实降级，都在 `LANDING §6.35` 写明：
 *   1) 延迟 / 丢包只对配了质量探测的 WAN 有值，其余照帧第二行写「— 未探测」；
 *   2) 今日断开取链路诊断的 carrier 事件，没有事件就是 0，不补演示数；
 *   3) 24 小时走查过没有「按接口的流量历史」接口（帧里那组竖条是吞吐），
 *      这一列照帧的空态文案写「无 24 小时数据」，不拿别的序列顶替。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_all_wan_links,
  get_wan_link_status,
} from "@/api/services/wan_link";
import type {
  StaticNatMappingV4ConfigView,
  WanLinkStatus,
} from "@landscape-router/types/api/schemas";
import { ifaces } from "@/api/network";
import { NetDev } from "@/lib/network/dev";
import { get_iface_stats } from "@/api/metric";
import {
  get_wan_quality,
  get_wan_quality_history,
  probe_wan_quality,
  type WanQualityHistory,
  type WanQualityTargetView,
} from "@/api/systemWanQuality";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import type { LinkDiagnosticsSnapshot } from "@/api/systemLinkDiagnostics";
import { get_lan_devices } from "@/api/lan_device";
import { get_status as get_app_status } from "@/api/apps";
import type { TailscaleStatus } from "@/api/apps";
import { get_docker_networks } from "@/api/docker";
import type { DockerNetworkInfo } from "@/api/docker";
import {
  get_wan_failover,
  type WanFailoverSnapshot,
} from "@/api/systemWanFailover";
import {
  list_config_revisions,
  type ConfigRevisionMeta,
} from "@/api/systemConfigRevision";
import { get_static_nat_mappings_v4 } from "@/api/static_nat_mapping";
import {
  docker_bridge_rows,
  tailscale_sub_parts,
} from "@/lib/links/extra_rows";
import {
  compareRate,
  ratePairText,
  rateReading,
  rateSortValue,
} from "@/lib/links/rate";
import { wan_link_label } from "@/lib/rail/link_rows";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";

const { t } = useI18n();
const router = useRouter();

type RowState =
  "running" | "idle" | "stop" | "failed" | "degraded" | "down" | "unknown";

interface LinkRow {
  key: string;
  name: string;
  sub: string;
  type: string;
  state: RowState;
  /** 下行速率（Mbps，无单位：帧里单位由列头暗示）；null = 没读到读数，不写 0 */
  bw: number | null;
  /** `下行 / 上行` 一格；一侧未知只写 `—` */
  bwText: string;
  /** 延迟 · 丢包；null = 没探测过 */
  quality: string | null;
  drops: string;
  hosts: string;
  /** 行点击落点：WAN 行进单条链路家页（帧 T3），其余进各自清单页 */
  to: { name: string; params?: Record<string, string> };
}

const loading = ref(true);
const wanLinks = ref<
  {
    id: string;
    name: string;
    label: string;
    iface: string;
    attach: string;
    typeLabel: string;
    typeShort: string;
    mssEnable: boolean;
    mssClamp: number;
  }[]
>([]);
const statuses = ref<Map<string, WanLinkStatus>>(new Map());
const diagSnap = ref<LinkDiagnosticsSnapshot | null>(null);
const qualityTargets = ref<WanQualityTargetView[]>([]);
const selectedWanId = ref<string | null>(null);
const failover = ref<WanFailoverSnapshot | null>(null);
const revisions = ref<ConfigRevisionMeta[]>([]);
const natRules = ref<StaticNatMappingV4ConfigView[]>([]);
const panelHistory = ref<WanQualityHistory | null>(null);
const panelHistoryLoading = ref(false);
const devs = ref<NetDev[]>([]);
const rateByIface = ref<
  Map<string, { down: number | null; up: number | null }>
>(new Map());
const qualityByIface = ref<
  Map<string, { rtt: number | null; loss: number | null }>
>(new Map());
const dropsByIface = ref<Map<string, { count: number; secs: number }>>(
  new Map(),
);
const hostsByIface = ref<Map<string, number>>(new Map());
/**
 * 四个来源各自是否读到（R3-F3 / V5）。取数失败时派生表是空的，
 * 那份「空」不能被当成「0 次断开 / 0 台主机 / 没有链路」——三者必须分开表达。
 */
const linksOk = ref(true);
const statusOk = ref(true);
const diagOk = ref(true);
const lanDevOk = ref(true);
/** 帧 L342 / L356 两行是「虚拟私有」与「容器网段」对象，行源分别是 Tailscale 运行态与 Docker 网络。 */
const tsStatus = ref<TailscaleStatus | null>(null);
const dockerNets = ref<DockerNetworkInfo[]>([]);
const sortedDesc = ref(true);
const stateFilter = ref<"all" | "running" | "idle" | "stop">("running");

const isWan = (d: NetDev) =>
  /^wan/i.test(d.name) || /^ppp/i.test(d.name) || String(d.zone_type) === "wan";
const isBridge = (d: NetDev) => String(d.dev_kind) === "bridge";
const isWlan = (d: NetDev) =>
  String(d.dev_kind) === "wifi" || /^wlan|^wlp/i.test(d.name);

function wanTypeShort(l: {
  kind?: { t?: string };
  v4?: { model?: { t?: string } };
}): string {
  const k = l.kind?.t;
  if (k === "pppd" || k === "pppoe_native") return "PPPoE";
  const m = l.v4?.model?.t;
  if (m === "ipcp") return "PPPoE";
  if (m === "dhcp_client") return "DHCP";
  if (m === "static") return t("links.type.static_short");
  return t("links.type.eth");
}
/** 帧的类型列只认地址取得方式：PPPoE 拨号 / DHCP 自动 / 内网口 / 桥接 / 无线回传 */
function wanTypeLabel(l: {
  kind?: { t?: string };
  v4?: { model?: { t?: string } };
}): string {
  const k = l.kind?.t;
  if (k === "pppd" || k === "pppoe_native") return t("links.type.pppoe");
  const m = l.v4?.model?.t;
  if (m === "ipcp") return t("links.type.pppoe");
  if (m === "dhcp_client") return t("links.type.dhcp");
  if (m === "static") return t("links.type.static");
  return t("links.type.eth");
}

/**
 * WAN 的 state 是六态枚举（`wan_link_state`），界面只分在用的几类。
 * **状态源读不到、或这张表里没有这条链路 → 未知**：没读到状态不等于「空闲」，
 * 更不能让一条真在用的链路因为状态读失败而落进「空闲」、被默认筛掉（R3-F3 / V5）。
 */
function wanState(
  s: WanLinkStatus | undefined,
  statusKnown: boolean,
): RowState {
  if (!statusKnown || !s) return "unknown";
  switch (s.state) {
    case "running":
      return "running";
    case "starting":
      return "degraded";
    case "degraded":
      return "degraded";
    case "failed":
      return "failed";
    case "stop":
      return "stop";
    case "idle":
      return "idle";
    default:
      return "unknown";
  }
}

function durationText(secs: number): string {
  if (secs <= 0) return "0";
  const m = Math.floor(secs / 60);
  const s = Math.round(secs % 60);
  return m > 0 ? `${m}m${s}s` : `${s}s`;
}

/** 按名字找 ifindex：`iface_stats` 与端口读数都以 index 为键，虚拟网与容器网桥的名字同样从这里换。 */
function ifaceIndex(name: string): number | null {
  const d = devs.value.find((x) => String(x.name) === name);
  return d ? Number(d.index) : null;
}

const rows = computed<LinkRow[]>(() => {
  const out: LinkRow[] = [];

  for (const link of wanLinks.value) {
    const rate = rateByIface.value.get(link.iface);
    const q = qualityByIface.value.get(link.iface);
    const drop = dropsByIface.value.get(link.iface);
    out.push({
      key: "wan:" + link.id,
      name: link.label,
      sub: `${link.typeShort} · ${link.attach}`,
      type: link.typeLabel,
      state: wanState(statuses.value.get(link.id), statusOk.value),
      bw: rateSortValue(rate?.down),
      bwText: ratePairText(rate?.down, rate?.up),
      drops: drop
        ? t("links.drops", { n: drop.count, d: durationText(drop.secs) })
        : diagOk.value
          ? "0"
          : "—",
      quality: q
        ? `${q.rtt === null ? "—" : q.rtt.toFixed(1) + "ms"} · ${
            q.loss === null ? "—" : q.loss.toFixed(1) + "%"
          }`
        : null,
      // WAN 后面挂的是整张内网，按接口分不出「经它出去几台」；不编数
      hosts: "—",
      to: { name: "routes.link", params: { id: link.id } },
    });
  }

  for (const d of devs.value) {
    if (String(d.zone_type) !== "lan" || isWan(d)) continue;
    const rate = rateByIface.value.get(String(d.index));
    const drop = dropsByIface.value.get(d.name);
    const bridge = isBridge(d);
    const wlan = isWlan(d);
    const hosts = hostsByIface.value.get(d.name);
    out.push({
      key: "iface:" + d.index,
      name: d.name,
      sub: bridge
        ? t("links.sub_bridge")
        : wlan
          ? t("links.sub_wlan")
          : t("links.sub_lan"),
      type: bridge
        ? t("links.type.bridge")
        : wlan
          ? t("links.type.wlan")
          : t("links.type.lan"),
      state: d.carrier === false ? "down" : "running",
      bw: rateSortValue(rate?.down),
      bwText: ratePairText(rate?.down, rate?.up),
      drops: drop
        ? t("links.drops", { n: drop.count, d: durationText(drop.secs) })
        : diagOk.value
          ? "0"
          : "—",
      quality: null,
      hosts:
        hosts === undefined
          ? lanDevOk.value
            ? t("links.hosts_n", { n: 0 })
            : "—"
          : t("links.hosts_n", { n: hosts }),
      to: { name: "routes.lan-devices" },
    });
  }

  /**
   * 帧 L340–353「Tailscale 出口 / 虚拟私有」：行源是 `tailscale status --json` 收敛后的运行态。
   * 副行三段取真字段——节点数 `peer_count`、出口节点取 `prefs.exit_node_id` 是否选中（0/1）；
   * 「经它出去」用 `online_peers`（在网节点数），不是设备表条数。
   */
  const ts = tsStatus.value;
  if (ts && ts.available) {
    const idx = ifaceIndex("tailscale0");
    const rate = idx === null ? undefined : rateByIface.value.get(String(idx));
    const drop = dropsByIface.value.get("tailscale0");
    const parts = tailscale_sub_parts(
      ts.peer_count,
      Boolean(ts.prefs?.exit_node_id),
    );
    out.push({
      key: "vpn:tailscale",
      name: t("links.name_tailscale"),
      sub: t("links.sub_tailscale", { n: parts.nodes, exit: parts.exit }),
      type: t("links.type.virtual"),
      state: ts.backend_state === "Running" ? "running" : "idle",
      bw: rateSortValue(rate?.down),
      bwText: ratePairText(rate?.down, rate?.up),
      drops: drop
        ? t("links.drops", { n: drop.count, d: durationText(drop.secs) })
        : diagOk.value
          ? "0"
          : "—",
      // 质量探测只对 WAN 目标配：虚拟网与容器网段没有探测源，照帧第二行给「— 未探测」
      quality: null,
      hosts: t("links.hosts_n", { n: ts.online_peers }),
      to: { name: "routes.app-tailscale" },
    });
  }

  /**
   * 帧 L354–367「Docker 网桥 / 容器网段」：行源是 `/docker/networks`，
   * 网桥名 `iface_name`、网段 `ip_info.subnet_ip/prefix`、容器数取该网络的 `containers` 条数。
   * 自定义网络有多少条就出多少行（一行一个网桥对象），不把多张网桥合成一行。
   */
  docker_bridge_rows(dockerNets.value, t("links.name_docker")).forEach((br) => {
    const idx = ifaceIndex(br.iface);
    const rate = idx === null ? undefined : rateByIface.value.get(String(idx));
    const drop = dropsByIface.value.get(br.iface);
    out.push({
      key: br.key,
      name: br.name,
      sub: [br.iface, t("links.containers_n", { n: br.count }), br.subnet]
        .filter(Boolean)
        .join(" · "),
      type: t("links.type.container"),
      state: "running",
      bw: rateSortValue(rate?.down),
      bwText: ratePairText(rate?.down, rate?.up),
      drops: drop
        ? t("links.drops", { n: drop.count, d: durationText(drop.secs) })
        : diagOk.value
          ? "0"
          : "—",
      quality: null,
      hosts: t("links.containers_n", { n: br.count }),
      to: { name: "routes.docker" },
    });
  });

  // 速率排序：没读到读数的行沉到最后，升降序都不许把它顶到前面
  return out.sort((a, b) => compareRate(a.bw, b.bw, sortedDesc.value));
});

const counts = computed(() => ({
  all: rows.value.length,
  running: rows.value.filter((r) => r.state === "running").length,
  idle: rows.value.filter((r) => r.state === "idle" || r.state === "degraded")
    .length,
  stop: rows.value.filter(
    (r) => r.state === "stop" || r.state === "failed" || r.state === "down",
  ).length,
}));

const shown = computed(() =>
  stateFilter.value === "all"
    ? rows.value
    : stateFilter.value === "idle"
      ? rows.value.filter((r) => r.state === "idle" || r.state === "degraded")
      : stateFilter.value === "stop"
        ? rows.value.filter(
            (r) =>
              r.state === "stop" || r.state === "failed" || r.state === "down",
          )
        : rows.value.filter((r) => r.state === "running"),
);

/**
 * 窄档（<1520 视口 → 1440 窗口）：帧 L271 的 px 轨道在 1112 宽的表里放不下
 * （1184 + 8×12 列间 + 32 内距），照 `/flow` 的做法收列宽，不横溢、不换行。
 * 帧只给了 2560 一档，窄档这套数就是它的收窄版；两档读数见 `LANDING §6.35`。
 */
const narrow = ref(window.innerWidth < 1520);
function onResize() {
  narrow.value = window.innerWidth < 1520;
}
window.addEventListener("resize", onResize);

const cols = computed<ListColumn[]>(() =>
  narrow.value
    ? [
        { key: "obj", label: t("links.col.obj"), w: "240px" },
        { key: "type", label: t("links.col.type"), w: "104px" },
        { key: "state", label: t("links.col.state"), w: "88px" },
        { key: "bw", label: t("links.col.bw"), w: "108px", align: "right" },
        { key: "q", label: t("links.col.q"), w: "96px", align: "right" },
        { key: "drop", label: t("links.col.drop"), w: "92px", align: "right" },
        {
          key: "hosts",
          label: t("links.col.hosts"),
          w: "88px",
          align: "right",
        },
        { key: "hour", label: t("links.col.hour"), w: "minmax(0,1fr)" },
        { key: "go", label: "", w: "68px" },
      ]
    : [
        { key: "obj", label: t("links.col.obj"), w: "300px" },
        { key: "type", label: t("links.col.type"), w: "150px" },
        { key: "state", label: t("links.col.state"), w: "120px" },
        { key: "bw", label: t("links.col.bw"), w: "150px", align: "right" },
        { key: "q", label: t("links.col.q"), w: "140px", align: "right" },
        { key: "drop", label: t("links.col.drop"), w: "130px", align: "right" },
        {
          key: "hosts",
          label: t("links.col.hosts"),
          w: "110px",
          align: "right",
        },
        { key: "hour", label: t("links.col.hour"), w: "minmax(0,1fr)" },
        { key: "go", label: "", w: "84px" },
      ],
);

const stateLabel = (s: RowState) =>
  ({
    running: t("links.state.running"),
    idle: t("links.state.idle"),
    degraded: t("links.state.degraded"),
    failed: t("links.state.failed"),
    stop: t("links.state.stop"),
    down: t("links.state.down"),
    unknown: t("links.state.unknown"),
  })[s];

const stateDot = (s: RowState) =>
  s === "running"
    ? "ok"
    : s === "idle" || s === "degraded" || s === "unknown"
      ? "warn"
      : "bad";

/**
 * 主源读失败与真的没有链路，是两件事（R3-F3 / V5）：
 * `/wan-link` 列表读不到时，空表写「取数失败」，不是「还没有链路」。
 */
const emptyTitle = computed(() =>
  linksOk.value ? t("links.empty.title") : t("links.empty.failed_title"),
);
const emptyHint = computed(() =>
  linksOk.value ? t("links.empty.hint") : t("links.empty.failed_hint"),
);

async function refresh() {
  loading.value = true;
  try {
    const [
      links,
      st,
      devList,
      stats,
      quality,
      diag,
      lanDev,
      tsApp,
      dkNet,
      fo,
      rev,
      nat,
    ] = await Promise.allSettled([
      get_all_wan_links(),
      get_wan_link_status(),
      ifaces(),
      get_iface_stats(),
      get_wan_quality(),
      get_link_diagnostics(),
      get_lan_devices(),
      get_app_status("tailscale"),
      get_docker_networks(),
      get_wan_failover(),
      list_config_revisions(),
      get_static_nat_mappings_v4(),
    ]);

    tsStatus.value =
      tsApp.status === "fulfilled" ? (tsApp.value?.tailscale ?? null) : null;
    dockerNets.value = dkNet.status === "fulfilled" ? (dkNet.value ?? []) : [];
    linksOk.value = links.status === "fulfilled";
    statusOk.value = st.status === "fulfilled";
    diagOk.value = diag.status === "fulfilled";
    lanDevOk.value = lanDev.status === "fulfilled";

    wanLinks.value =
      links.status === "fulfilled"
        ? links.value.map((l) => ({
            id: l.id,
            name: l.name || l.attach_iface_name || l.id,
            label: wan_link_label(l),
            iface: l.section_iface_name(),
            attach: l.attach_iface_name || l.section_iface_name(),
            typeLabel: wanTypeLabel(l),
            typeShort: wanTypeShort(l),
            mssEnable: !!l.mss?.enable,
            mssClamp: Number(l.mss?.clamp_size ?? 0),
          }))
        : [];
    statuses.value = st.status === "fulfilled" ? st.value : new Map();
    devs.value = devList.status === "fulfilled" ? devList.value : [];
    diagSnap.value = diag.status === "fulfilled" ? diag.value : null;
    qualityTargets.value =
      quality.status === "fulfilled" ? (quality.value.targets ?? []) : [];
    failover.value = fo.status === "fulfilled" ? fo.value : null;
    revisions.value =
      rev.status === "fulfilled" ? (rev.value.revisions ?? []) : [];
    natRules.value = nat.status === "fulfilled" ? nat.value : [];

    // 读数缺字段就是未知，在源头就写 null——否则下游三态又被这里的 0 抹平
    const rate = new Map<string, { down: number | null; up: number | null }>();
    if (stats.status === "fulfilled") {
      for (const s of stats.value) {
        const d = devs.value.find((x) => Number(x.index) === s.ifindex);
        rate.set(String(s.ifindex), {
          down: s.stats?.ingress_bps ?? null,
          up: s.stats?.egress_bps ?? null,
        });
        if (d)
          rate.set(d.name, {
            down: s.stats?.ingress_bps ?? null,
            up: s.stats?.egress_bps ?? null,
          });
      }
    }
    rateByIface.value = rate;

    const qmap = new Map<string, { rtt: number | null; loss: number | null }>();
    if (quality.status === "fulfilled") {
      for (const target of quality.value.targets ?? []) {
        if (!target.iface) continue;
        qmap.set(target.iface, {
          rtt: target.latest?.rtt_avg_ms ?? null,
          loss: target.latest?.loss_pct ?? null,
        });
      }
    }
    qualityByIface.value = qmap;

    const dmap = new Map<string, { count: number; secs: number }>();
    if (diag.status === "fulfilled") {
      const midnight = new Date();
      midnight.setHours(0, 0, 0, 0);
      const sinceMs = midnight.getTime();
      // 诊断事件的时间戳是秒；统一换成毫秒再比，避免「秒 ↔ 毫秒」混算
      const ms = (at: number) => (at > 1e12 ? at : at * 1000);
      const byIface = new Map<
        string,
        { at: number; carrier: boolean | null }[]
      >();
      for (const ev of diag.value.history ?? []) {
        const atMs = ms(ev.at);
        if (atMs < sinceMs) continue;
        const list = byIface.get(ev.iface) ?? [];
        list.push({ at: atMs, carrier: ev.carrier });
        byIface.set(ev.iface, list);
      }
      for (const [iface, events] of byIface) {
        events.sort((a, b) => a.at - b.at);
        let count = 0;
        let secs = 0;
        let downAt: number | null = null;
        for (const ev of events) {
          if (ev.carrier === false && downAt === null) {
            downAt = ev.at;
            count += 1;
          } else if (ev.carrier === true && downAt !== null) {
            secs += Math.max(0, ev.at - downAt) / 1000;
            downAt = null;
          }
        }
        dmap.set(iface, { count, secs });
      }
    }
    dropsByIface.value = dmap;

    const hmap = new Map<string, number>();
    if (lanDev.status === "fulfilled") {
      for (const dev of lanDev.value) {
        const key = dev.iface_name ?? "";
        if (!key) continue;
        hmap.set(key, (hmap.get(key) ?? 0) + (dev.online ? 1 : 0));
      }
    }
    hostsByIface.value = hmap;
  } finally {
    loading.value = false;
  }
}

const ms = (at: number) => (at > 1e12 ? at : at * 1000);

const selectedMeta = computed(
  () => wanLinks.value.find((l) => l.id === selectedWanId.value) ?? null,
);
const selectedStatus = computed(() =>
  selectedWanId.value ? statuses.value.get(selectedWanId.value) : undefined,
);
const selectedState = computed<RowState>(() =>
  wanState(selectedStatus.value, statusOk.value),
);
const selectedRate = computed(() =>
  selectedMeta.value
    ? rateByIface.value.get(selectedMeta.value.iface)
    : undefined,
);
const selectedQuality = computed(() =>
  selectedMeta.value
    ? qualityByIface.value.get(selectedMeta.value.iface)
    : undefined,
);
const selectedDrop = computed(() =>
  selectedMeta.value
    ? dropsByIface.value.get(selectedMeta.value.iface)
    : undefined,
);

/** 本次连接：与链路详情同一口径，取该接口最近一次 carrier=up 的观察时刻。 */
const connSecs = computed<number | null>(() => {
  const d = diagSnap.value;
  const m = selectedMeta.value;
  if (!d || !m) return null;
  const names = [m.iface, m.attach];
  const ups = (d.history ?? []).filter(
    (e) => names.includes(e.iface) && e.carrier === true,
  );
  if (ups.length === 0) return null;
  const last = Math.max(...ups.map((e) => ms(e.at)));
  return Math.max(0, Math.floor((Date.now() - last) / 1000));
});

const panelMetrics = computed(() => {
  const m = selectedMeta.value;
  if (!m) return [];
  const rate = selectedRate.value;
  const q = selectedQuality.value;
  const downR = rateReading(rate?.down);
  const upR = rateReading(rate?.up);
  let connValue = "—";
  let connUnit = "";
  const s = connSecs.value;
  if (s !== null) {
    if (s >= 86400) {
      connValue = String(Math.floor(s / 86400));
      connUnit = t("link_detail.unit.days");
    } else if (s >= 3600) {
      connValue = String(Math.floor(s / 3600));
      connUnit = t("link_detail.unit.hours");
    } else {
      connValue = String(Math.max(1, Math.floor(s / 60)));
      connUnit = t("link_detail.unit.minutes");
    }
  }
  const mtuOn = m.mssEnable && m.mssClamp > 0;
  return [
    {
      key: "down",
      label: t("link_detail.k.down"),
      value: downR.text,
      unit: downR.kind === "unknown" ? "" : "Mbps",
    },
    {
      key: "up",
      label: t("link_detail.k.up"),
      value: upR.text,
      unit: upR.kind === "unknown" ? "" : "Mbps",
    },
    {
      key: "rtt",
      label: t("link_detail.k.rtt"),
      value: q?.rtt === null || q?.rtt === undefined ? "—" : q.rtt.toFixed(1),
      unit: q?.rtt === null || q?.rtt === undefined ? "" : "ms",
    },
    {
      key: "loss",
      label: t("link_detail.k.loss"),
      value:
        q?.loss === null || q?.loss === undefined ? "—" : q.loss.toFixed(1),
      unit: q?.loss === null || q?.loss === undefined ? "" : "%",
    },
    {
      key: "conn",
      label: t("link_detail.k.conn"),
      value: connValue,
      unit: connUnit,
    },
    {
      key: "mtu",
      label: t("link_detail.k.mtu"),
      value: mtuOn ? String(m.mssClamp) : "—",
      unit: mtuOn ? t("link_detail.unit.mtu") : "",
    },
  ];
});

const standbyLink = computed(() => {
  const fo = failover.value;
  if (!fo?.enabled) return null;
  const id = (fo.standby_link_ids ?? []).find((x) => x !== selectedWanId.value);
  return wanLinks.value.find((l) => l.id === id) ?? null;
});
const standbyShort = computed(
  () => standbyLink.value?.label.split(/\s+/)[0] ?? null,
);
const impactText = computed(() => {
  if (!selectedMeta.value) return "";
  const stand = standbyLink.value;
  if (stand) {
    return t("links.panel.impact_auto", {
      name: stand.label,
      n: failover.value?.failure_rounds ?? 0,
    });
  }
  return t("links.panel.impact_manual");
});

interface PanelPort {
  key: string;
  ext: string;
  use: string;
  on: boolean;
}
const panelPorts = computed<PanelPort[]>(() =>
  natRules.value
    .filter((r) => String(r.wan_link_id ?? "") === selectedWanId.value)
    .map((r) => {
      const pair = r.mapping_pair_ports?.[0];
      return {
        key: String(r.id),
        ext: pair ? String(pair.wan_port) : "—",
        use: r.name || r.remark || t("link_detail.use_unfilled"),
        on: !!r.enable,
      };
    }),
);

const panelRevisions = computed(() =>
  [...revisions.value]
    .sort((a, b) => ms(b.created_at) - ms(a.created_at))
    .slice(0, 3)
    .map((r) => ({
      key: r.id,
      time: new Date(ms(r.created_at)).toLocaleString("zh-CN", {
        hour12: false,
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
      }),
      text: r.reason || r.version || r.id.slice(0, 8),
    })),
);

const panelHistoryTarget = computed(() => {
  const m = selectedMeta.value;
  if (!m) return null;
  return (
    qualityTargets.value.find(
      (tg) => tg.iface === m.iface || tg.iface === m.attach,
    ) ?? null
  );
});
let historySeq = 0;
watch(
  [selectedWanId, qualityTargets],
  async () => {
    const target = panelHistoryTarget.value;
    const seq = ++historySeq;
    if (!target) {
      panelHistory.value = null;
      panelHistoryLoading.value = false;
      return;
    }
    panelHistoryLoading.value = true;
    try {
      const h = await get_wan_quality_history(target.id, 86400);
      if (seq === historySeq) panelHistory.value = h;
    } catch {
      if (seq === historySeq) panelHistory.value = null;
    } finally {
      if (seq === historySeq) panelHistoryLoading.value = false;
    }
  },
  { immediate: true },
);

const spark = computed(() => {
  const h = panelHistory.value;
  if (!h || !h.series.some((b) => b.rtt_avg_ms !== null)) return null;
  const W = 380;
  const H = 68;
  const nowSec = Date.now() / 1000;
  const startSec = nowSec - 86400;
  const sec = (v: number) => (v > 1e12 ? v / 1000 : v);
  const vals = h.series
    .filter((b) => b.rtt_avg_ms !== null)
    .map((b) => ({ x: sec(b.start), v: b.rtt_avg_ms as number }));
  if (vals.length === 0) return null;
  const peak = Math.max(h.thresholds.rtt_ms, ...vals.map((v) => v.v), 1);
  const points = vals
    .map((p) => {
      const x = Math.max(0, Math.min(1, (p.x - startSec) / 86400)) * W;
      const y = H - (p.v / peak) * H;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  return { W, H, points, peak: Math.ceil(peak) };
});

const wanCounts = computed(() => {
  let running = 0;
  let idle = 0;
  for (const l of wanLinks.value) {
    const s = statuses.value.get(l.id);
    if (s?.state === "running") running += 1;
    else if (s?.state === "idle" || s?.state === "degraded") idle += 1;
  }
  return { all: wanLinks.value.length, running, idle };
});

watch(
  [wanLinks, loading],
  () => {
    if (loading.value) return;
    if (
      selectedWanId.value &&
      wanLinks.value.some((l) => l.id === selectedWanId.value)
    ) {
      return;
    }
    const running = wanLinks.value.find(
      (l) => statuses.value.get(l.id)?.state === "running",
    );
    selectedWanId.value = (running ?? wanLinks.value[0])?.id ?? null;
  },
  { immediate: true },
);

watch(
  [selectedMeta, selectedState, wanCounts, sortedDesc],
  () => {
    set_page_object(
      t("links.crumb_parent"),
      selectedMeta.value?.label ?? t("links.title"),
    );
    set_page_topbar({
      statusText: "",
      statusTone:
        selectedState.value === "running"
          ? "ok"
          : selectedState.value === "failed" || selectedState.value === "down"
            ? "bad"
            : "idle",
      meta: [t("links.mini", wanCounts.value)],
      metrics: [],
      note: "",
      actions: [
        {
          key: "sort",
          label: t("links.sort"),
          onClick: () => {
            sortedDesc.value = !sortedDesc.value;
          },
        },
        {
          key: "new",
          label: t("links.new_link"),
          primary: true,
          onClick: () => router.push({ name: "routes.net-settings" }),
        },
      ],
      refresh,
    });
  },
  { immediate: true },
);

const probeLoading = ref(false);
async function probeOnce() {
  if (probeLoading.value) return;
  probeLoading.value = true;
  try {
    await probe_wan_quality();
    await refresh();
  } catch {
    /* 失败由 refresh 后的读数/状态体现 */
  } finally {
    probeLoading.value = false;
  }
}

function enterRow(key: string) {
  const row = rows.value.find((r) => r.key === key);
  if (!row) return;
  router.push(row.to);
}

function onSelect(key: string) {
  if (key.startsWith("wan:")) {
    selectedWanId.value = key.slice(4);
    return;
  }
  enterRow(key);
}

onBeforeUnmount(() => {
  clear_page_object();
  clear_page_topbar();
});

onMounted(refresh);
</script>

<template>
  <div class="pg-page links-page pg-wide">
    <div class="pg-head">
      <div class="links-head__text">
        <h1 class="pg-title">{{ t("links.title") }}</h1>
        <!-- 帧 L260：对象栏那句计数，位置由顶条落到页头（顶条只放 crumb 与刷新） -->
        <div class="pg-lede links-head__count">
          {{
            t("links.mini", {
              all: counts.all,
              running: counts.running,
              idle: counts.idle,
            })
          }}
        </div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button @click="sortedDesc = !sortedDesc">
          {{ t("links.sort") }}
        </n-button>
        <n-button
          type="primary"
          @click="router.push({ name: 'routes.net-settings' })"
        >
          {{ t("links.new_link") }}
        </n-button>
      </div>
    </div>

    <div class="links-body">
      <div class="links-main">
        <div class="links-card">
          <!-- 帧 L266：58 高工具条，chip 30，右缘一句「按带宽 ↓ · 显示 n / n」 -->
          <div class="pg-tools pg-tools--bar links-tools">
            <!-- 帧 L268 只有三枚 chip（在用 / 待机 / 停用），没有「全部」；
               首枚带 on，再点一次取消筛选 -->
            <button
              type="button"
              class="pg-chip"
              :class="{ 'is-on': stateFilter === 'running' }"
              @click="
                stateFilter = stateFilter === 'running' ? 'all' : 'running'
              "
            >
              {{ t("links.chip.running", { n: counts.running }) }}
            </button>
            <button
              type="button"
              class="pg-chip"
              :class="{ 'is-on': stateFilter === 'idle' }"
              @click="stateFilter = stateFilter === 'idle' ? 'all' : 'idle'"
            >
              {{ t("links.chip.idle", { n: counts.idle }) }}
            </button>
            <button
              type="button"
              class="pg-chip"
              :class="{ 'is-on': stateFilter === 'stop' }"
              @click="stateFilter = stateFilter === 'stop' ? 'all' : 'stop'"
            >
              {{ t("links.chip.stop", { n: counts.stop }) }}
            </button>
            <span class="pg-tools__gap"></span>
            <span class="pg-tools__meta">
              {{
                t("links.tools_show", {
                  sort: sortedDesc
                    ? t("links.sort_bw_desc")
                    : t("links.sort_bw_asc"),
                  shown: shown.length,
                  total: rows.length,
                })
              }}
            </span>
          </div>

          <ListTable
            :cols="cols"
            :rows="shown"
            density="obj"
            :selected="selectedWanId ? 'wan:' + selectedWanId : null"
            :loading="loading"
            :empty-title="emptyTitle"
            :empty-hint="emptyHint"
            :empty-to="linksOk ? '/net-settings' : ''"
            :empty-label="linksOk ? t('links.new_link') : t('common.retry')"
            :empty-clickable="!linksOk"
            @empty-action="refresh"
            @select="onSelect"
          >
            <template #cell-obj="{ row }">
              <div class="lk-obj">
                <span class="lk-obj__name">{{ row.name }}</span>
                <span class="lk-obj__sub">{{ row.sub }}</span>
              </div>
            </template>
            <template #cell-type="{ row }">
              <span class="lk-type">{{ row.type }}</span>
            </template>
            <template #cell-state="{ row }">
              <span class="lk-state">
                <span
                  class="lk-dot"
                  :class="`is-${stateDot(row.state)}`"
                ></span>
                {{ stateLabel(row.state) }}
              </span>
            </template>
            <template #cell-bw="{ row }">
              <span class="lk-bw">{{ row.bwText }}</span>
            </template>
            <template #cell-q="{ row }">
              <span v-if="row.quality">{{ row.quality }}</span>
              <span v-else class="lk-mut">{{ t("links.q_unprobed") }}</span>
            </template>
            <template #cell-drop="{ row }">
              <span :class="{ 'lk-mut': row.drops === '—' }">{{
                row.drops
              }}</span>
            </template>
            <template #cell-hosts="{ row }">
              <span :class="{ 'lk-mut': row.hosts === '—' }">{{
                row.hosts
              }}</span>
            </template>
            <template #cell-hour>
              <span class="lk-mut lk-hour">{{ t("links.hour_empty") }}</span>
            </template>
            <template #cell-go="{ row }">
              <button
                type="button"
                class="lk-go"
                @click.stop="enterRow(row.key)"
              >
                {{ t("links.enter") }}
              </button>
            </template>
          </ListTable>
        </div>
      </div>
      <aside v-if="selectedMeta" class="links-side">
        <div class="lp-head">
          <div class="lp-head__text">
            <div class="lp-title">{{ selectedMeta.label }}</div>
            <div class="lp-sub">
              {{ selectedMeta.typeShort }} · {{ selectedMeta.attach }}
            </div>
          </div>
          <button
            type="button"
            class="lp-close"
            :aria-label="t('links.panel.close')"
            @click="selectedWanId = null"
          >
            ×
          </button>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">{{ t("links.panel.now") }}</div>
          <div class="lp-metrics">
            <div v-for="m in panelMetrics" :key="m.key" class="lp-metric">
              <span class="lp-metric__l">{{ m.label }}</span>
              <span class="lp-metric__v">
                {{ m.value }}
                <small v-if="m.unit">{{ m.unit }}</small>
              </span>
            </div>
          </div>
        </div>

        <div class="lp-impact">
          <b>{{ t("links.panel.impact_title") }}</b>
          <p>{{ impactText }}</p>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">{{ t("links.panel.h24") }}</div>
          <div v-if="spark" class="lp-spark">
            <svg
              :viewBox="`0 0 ${spark.W} ${spark.H + 2}`"
              preserveAspectRatio="none"
              class="lp-spark__svg"
            >
              <polyline
                :points="spark.points"
                fill="none"
                stroke="var(--v0-acc, #2563eb)"
                stroke-width="1.5"
                vector-effect="non-scaling-stroke"
              />
            </svg>
            <div class="lp-axis">
              <span>00</span><span>06</span><span>12</span><span>18</span>
              <span>{{ t("links.panel.axis_now") }}</span>
            </div>
          </div>
          <div v-else class="lp-empty">
            {{
              panelHistoryLoading ? t("common.loading") : t("links.hour_empty")
            }}
          </div>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">{{ t("links.panel.hosts_title") }}</div>
          <div class="lp-empty">{{ t("links.panel.hosts_none") }}</div>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">{{ t("links.panel.rev_title") }}</div>
          <div v-if="panelRevisions.length" class="lp-rows">
            <div v-for="r in panelRevisions" :key="r.key" class="lp-row">
              <span class="lp-row__time">{{ r.time }}</span>
              <span class="lp-row__text">{{ r.text }}</span>
            </div>
          </div>
          <div v-else class="lp-empty">{{ t("links.panel.rev_none") }}</div>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">
            {{ t("links.panel.ports_title", { n: panelPorts.length }) }}
          </div>
          <template v-if="panelPorts.length">
            <div class="lp-rows">
              <div
                v-for="p in panelPorts.slice(0, 3)"
                :key="p.key"
                class="lp-row"
              >
                <span class="lp-row__time">{{ p.ext }}</span>
                <span class="lp-row__text">{{ p.use }}</span>
                <span class="lp-row__tag">
                  {{
                    p.on ? t("link_detail.port_on") : t("link_detail.port_off")
                  }}
                </span>
              </div>
            </div>
            <div v-if="panelPorts.length > 3" class="lp-more">
              {{ t("links.panel.ports_more", { n: panelPorts.length - 3 }) }}
            </div>
          </template>
          <div v-else class="lp-empty">{{ t("links.panel.ports_none") }}</div>
          <p class="lp-note">{{ t("links.panel.ports_note") }}</p>
        </div>

        <div class="lp-sec">
          <div class="lp-sec__t">{{ t("links.panel.go_title") }}</div>
          <div class="lp-links">
            <button
              type="button"
              class="lp-link"
              @click="
                router.push({
                  name: 'routes.link-settings',
                  params: { id: selectedWanId ?? '' },
                })
              "
            >
              <span class="lp-link__main">{{
                t("links.panel.go_settings")
              }}</span>
              <span class="lp-link__sub">{{
                t("links.panel.go_settings_sub")
              }}</span>
              <span class="lp-link__go">→</span>
            </button>
            <button
              type="button"
              class="lp-link"
              @click="router.push({ name: 'routes.nat-v4' })"
            >
              <span class="lp-link__main">{{ t("links.panel.go_ports") }}</span>
              <span class="lp-link__sub">
                {{ t("links.panel.ports_title", { n: panelPorts.length }) }}
              </span>
              <span class="lp-link__go">→</span>
            </button>
            <button
              type="button"
              class="lp-link"
              @click="
                router.push({
                  name: 'routes.link-quality',
                  params: { id: selectedWanId ?? '' },
                })
              "
            >
              <span class="lp-link__main">{{
                t("links.panel.go_quality")
              }}</span>
              <span class="lp-link__sub">{{
                t("links.panel.go_quality_sub")
              }}</span>
              <span class="lp-link__go">→</span>
            </button>
          </div>
        </div>

        <div class="lp-actions">
          <n-button size="small" :loading="probeLoading" @click="probeOnce">
            {{ t("links.panel.probe") }}
          </n-button>
          <n-button
            size="small"
            @click="
              router.push({
                name: 'routes.link-quality',
                params: { id: selectedWanId ?? '' },
              })
            "
          >
            {{ t("link_detail.act_h24") }}
          </n-button>
          <n-button
            size="small"
            type="error"
            secondary
            :disabled="!standbyLink"
          >
            {{ t("links.panel.cut_to", { name: standbyShort ?? "WAN2" }) }}
          </n-button>
        </div>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.links-page {
  min-height: 100%;
}
@media (min-width: 1920px) {
  .links-page > .pg-head {
    display: none;
  }
}
.links-head__text {
  min-width: 0;
}
.links-body {
  display: flex;
  flex-direction: row;
  gap: 12px;
  min-height: 0;
  flex: 1 1 auto !important;
}
.links-main {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  flex: 1 1 auto;
}
.links-card {
  display: flex;
  flex-direction: column;
  min-height: 0;
  flex: 1 1 auto;
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 16px;
  overflow: hidden;
}
.links-tools {
  flex: 0 0 58px;
  height: 58px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
/* 外层砖已经给了圆角与描边，行表自身不再画一遍边框 */
.links-card :deep(.list-table) {
  border: 0;
  border-radius: 0;
  flex: 1 1 auto;
}
.lk-obj {
  display: flex;
  flex-direction: column;
  gap: 4px;
  justify-content: center;
  min-width: 0;
}
.lk-obj__name {
  font-size: 15px;
  font-weight: 650;
  line-height: 1.2;
  color: var(--v0-text, #1f2733);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lk-obj__sub {
  font-size: 11.5px;
  line-height: 1.2;
  color: var(--v0-faint, #98a1ad);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lk-type {
  font-size: 12.5px;
  color: var(--v0-text, #1f2733);
}
.lk-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--v0-text, #1f2733);
}
.lk-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--v0-faint, #98a1ad);
}
.lk-dot.is-ok {
  background: #16a34a;
}
.lk-dot.is-warn {
  background: #f59e0b;
}
.lk-dot.is-bad {
  background: #ef4444;
}
.lk-bw {
  font-weight: 650;
}
.lk-mut {
  color: var(--v0-faint, #98a1ad);
}
.lk-hour {
  font-size: 11px;
}
.lk-go {
  border: 0;
  padding: 0;
  background: transparent;
  color: var(--v0-acc, #2563eb);
  font-size: 12.5px;
  cursor: pointer;
}
.links-side {
  display: none;
  flex-direction: column;
  width: 420px;
  flex: 0 0 420px;
  min-height: 0;
  overflow-y: auto;
  padding: 16px;
  gap: 12px;
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 14px;
}
@media (min-width: 2100px) {
  .links-side {
    display: flex;
  }
}
.lp-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
}
.lp-head__text {
  min-width: 0;
}
.lp-title {
  font-size: 16px;
  font-weight: 650;
  line-height: 1.25;
  color: var(--v0-text, #1f2733);
}
.lp-sub {
  margin-top: 4px;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
}
.lp-close {
  border: 0;
  padding: 0;
  background: transparent;
  color: var(--v0-faint, #98a1ad);
  font-size: 17px;
  line-height: 1;
  cursor: pointer;
}
.lp-sec {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.lp-sec__t {
  font-size: 12px;
  font-weight: 650;
  color: var(--v0-text, #1f2733);
}
.lp-metrics {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}
.lp-metric {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px;
  border: 1px solid var(--v0-line2, #f1f4f8);
  border-radius: 8px;
}
.lp-metric__l {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
}
.lp-metric__v {
  font-size: 13px;
  font-weight: 650;
  color: var(--v0-text, #1f2733);
}
.lp-metric__v small {
  font-size: 10px;
  font-weight: 400;
  color: var(--v0-faint, #98a1ad);
}
.lp-impact {
  padding: 12px;
  border: 1px solid #f5d9b0;
  border-radius: 8px;
  background: #fff8ec;
}
.lp-impact b {
  display: block;
  margin-bottom: 4px;
  font-size: 12px;
  color: #9a5b0b;
}
.lp-impact p {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--v0-text, #1f2733);
}
.lp-spark__svg {
  width: 100%;
  height: 68px;
  display: block;
}
.lp-axis {
  display: flex;
  justify-content: space-between;
  margin-top: 4px;
  font-size: 10px;
  color: var(--v0-faint, #98a1ad);
}
.lp-empty {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.lp-rows {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.lp-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 0;
  font-size: 12px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
.lp-row__time {
  flex: none;
  min-width: 44px;
  color: var(--v0-faint, #98a1ad);
}
.lp-row__text {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--v0-text, #1f2733);
}
.lp-row__tag {
  flex: none;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
}
.lp-more,
.lp-note {
  font-size: 11px;
  line-height: 1.5;
  color: var(--v0-faint, #98a1ad);
}
.lp-note {
  margin: 0;
}
.lp-links {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.lp-link {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  column-gap: 8px;
  padding: 8px 0;
  border: 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
  background: transparent;
  text-align: left;
  cursor: pointer;
}
.lp-link__main {
  font-size: 13px;
  font-weight: 600;
  color: var(--v0-text, #1f2733);
}
.lp-link__sub {
  grid-column: 1;
  margin-top: 4px;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
}
.lp-link__go {
  grid-column: 2;
  grid-row: 1 / span 2;
  align-self: center;
  color: var(--v0-acc, #2563eb);
}
.lp-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: auto;
  padding-top: 8px;
}
</style>
