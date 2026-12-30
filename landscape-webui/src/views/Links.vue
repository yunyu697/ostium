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
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_all_wan_links,
  get_wan_link_status,
} from "@/api/services/wan_link";
import type { WanLinkStatus } from "@landscape-router/types/api/schemas";
import { ifaces } from "@/api/network";
import { NetDev } from "@/lib/network/dev";
import { get_iface_stats } from "@/api/metric";
import { get_wan_quality } from "@/api/systemWanQuality";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import { get_lan_devices } from "@/api/lan_device";
import { get_status as get_app_status } from "@/api/apps";
import type { TailscaleStatus } from "@/api/apps";
import { get_docker_networks } from "@/api/docker";
import type { DockerNetworkInfo } from "@/api/docker";
import {
  docker_bridge_rows,
  tailscale_sub_parts,
} from "@/lib/links/extra_rows";
import { compareRate, ratePairText, rateSortValue } from "@/lib/links/rate";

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
    iface: string;
    attach: string;
    typeLabel: string;
    typeShort: string;
  }[]
>([]);
const statuses = ref<Map<string, WanLinkStatus>>(new Map());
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
      name: link.name,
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
    const [links, st, devList, stats, quality, diag, lanDev, tsApp, dkNet] =
      await Promise.allSettled([
        get_all_wan_links(),
        get_wan_link_status(),
        ifaces(),
        get_iface_stats(),
        get_wan_quality(),
        get_link_diagnostics(),
        get_lan_devices(),
        get_app_status("tailscale"),
        get_docker_networks(),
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
            iface: l.section_iface_name(),
            attach: l.attach_iface_name || l.section_iface_name(),
            typeLabel: wanTypeLabel(l),
            typeShort: wanTypeShort(l),
          }))
        : [];
    statuses.value = st.status === "fulfilled" ? st.value : new Map();
    devs.value = devList.status === "fulfilled" ? devList.value : [];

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

function onSelect(key: string) {
  const row = rows.value.find((r) => r.key === key);
  if (!row) return;
  router.push(row.to);
}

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
        <n-button size="small" @click="sortedDesc = !sortedDesc">
          {{ t("links.sort") }}
        </n-button>
        <n-button
          type="primary"
          size="small"
          @click="router.push({ name: 'routes.net-settings' })"
        >
          {{ t("links.new_link") }}
        </n-button>
      </div>
    </div>

    <div class="links-body">
      <div class="links-card">
        <!-- 帧 L266：58 高工具条，chip 30，右缘一句「按带宽 ↓ · 显示 n / n」 -->
        <div class="pg-tools pg-tools--bar links-tools">
          <!-- 帧 L268 只有三枚 chip（在用 / 待机 / 停用），没有「全部」；
               首枚带 on，再点一次取消筛选 -->
          <button
            type="button"
            class="pg-chip"
            :class="{ 'is-on': stateFilter === 'running' }"
            @click="stateFilter = stateFilter === 'running' ? 'all' : 'running'"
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
              <span class="lk-dot" :class="`is-${stateDot(row.state)}`"></span>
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
          <template #cell-go>
            <span class="lk-go">{{ t("links.enter") }}</span>
          </template>
        </ListTable>
      </div>
    </div>
  </div>
</template>

<style scoped>
.links-page {
  min-height: 100%;
}
.links-head__text {
  min-width: 0;
}
.links-body {
  display: flex;
  flex-direction: column;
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
  color: var(--v0-acc, #2563eb);
  font-size: 12.5px;
}
</style>
