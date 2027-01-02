<script setup lang="ts">
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
/**
 * `/links/:id` — 链路 · 单条链路家页（T3 对象家页，帧 `docs/design/v0/screens.html` f-t3 L493–L742）。
 *
 * 帧骨架（逐件可回读）：
 *   L528 crumb「链路 WAN1 电信 1000M」（顶条由 `stores/pageObject` 登记父级）
 *   L540 读数带 150（8 格：下行 / 上行 / 延迟 / 丢包 / 抖动 / 本次连接 / 单包大小 / 经它出去）
 *   L555 中段 330：左「这条链路走到哪」三卡 + 两条连线 + 三句底注；右「健康 · 近 6 小时」曲线砖 636
 *   L617 端口表砖：52 卡头 + 34 表头 + 100 行 + 96 折叠条
 *   L706 右侧 420 上下文面板（选中一行才出）
 *
 * 后端没有的块按「不编数」降级，逐条写进 `LANDING §6.36`：
 *   1) 经它出去：`LanDeviceView` 无出口归属（`B-10` 判死）→ 破折号；
 *   2) 单包大小：帧写「探测过」的 MTU，后端只有 `/sys/class/net/<if>/mtu` 内核值 → 标「MTU」；
 *   3) 端口表命中 / 占本链路命中：静态 NAT 无命中字段（`B-7` 判死）→ 两列不出；
 *   4) 面板的「命中」「被谁用」同源缺失 → 换成一句真话，不画来源条。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import PageFresh from "@/components/layout/PageFresh.vue";
import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";
import {
  get_all_wan_links,
  get_wan_link_status,
} from "@/api/services/wan_link";
import type { WanLinkStatus } from "@landscape-router/types/api/schemas";
import { ifaces } from "@/api/network";
import { NetDev } from "@/lib/network/dev";
import { get_iface_stats } from "@/api/metric";
import {
  get_wan_quality,
  get_wan_quality_history,
} from "@/api/systemWanQuality";
import type { WanQualityHistory } from "@/api/systemWanQuality";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import type { LinkDiagnosticsSnapshot } from "@/api/systemLinkDiagnostics";
import { get_lan_devices } from "@/api/lan_device";
import { get_static_nat_mappings_v4 } from "@/api/static_nat_mapping";
import type { StaticNatMappingV4ConfigView } from "@landscape-router/types/api/schemas";
import { useSysInfo } from "@/stores/systeminfo";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";
import { rateReading, rateWithUnit } from "@/lib/links/rate";
import { wan_link_label } from "@/lib/rail/link_rows";
import { errorText } from "@/lib/http/error";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const sysinfo = useSysInfo();

type RowState =
  "running" | "idle" | "starting" | "degraded" | "failed" | "stop" | "down";

const loading = ref(true);
const loadError = ref("");
const link_id = computed(() => String(route.params.id ?? ""));

const link = ref<{
  id: string;
  name: string;
  section: string;
  attach: string;
  typeShort: string;
} | null>(null);
const status = ref<WanLinkStatus | undefined>(undefined);
const devs = ref<NetDev[]>([]);
/** 这一条链路的实时速率（bps）；读不到给 null，不写 0（`/links` 同口径，见 `lib/links/rate.ts`） */
const rate = ref<{ down: number | null; up: number | null }>({
  down: null,
  up: null,
});
const quality = ref<{
  rtt: number | null;
  loss: number | null;
  jitter: number | null;
} | null>(null);
const history = ref<WanQualityHistory | null>(null);
const diag = ref<LinkDiagnosticsSnapshot | null>(null);
const natRules = ref<StaticNatMappingV4ConfigView[]>([]);
const lanOnline = ref(0);
const lanIfaceHosts = ref<Map<string, number>>(new Map());

const selectedId = ref<string | null>(null);
let initialSelectDone = false;

const wanTypeShort = (l: {
  kind?: { t?: string };
  v4?: { model?: { t?: string } };
}) => {
  const k = l.kind?.t;
  if (k === "pppd" || k === "pppoe_native") return "PPPoE";
  const m = l.v4?.model?.t;
  if (m === "ipcp") return "PPPoE";
  if (m === "dhcp_client") return "DHCP";
  if (m === "static") return t("links.type.static_short");
  return t("links.type.eth");
};

/** 读数带两个大数字：拿不到读数只写 `—`，单位跟着读数走（见 `lib/links/rate.ts`） */
const downReading = computed(() => rateReading(rate.value.down));
const upReading = computed(() => rateReading(rate.value.up));

const ms = (at: number) => (at > 1e12 ? at : at * 1000);
/** 连接时长按量级换单位（帧是「26 天」，短连接不该硬凑天数） */
const connParts = computed<{ v: string; unit: string } | null>(() => {
  const s = connSecs.value;
  if (s === null) return null;
  if (s >= 86400)
    return {
      v: String(Math.floor(s / 86400)),
      unit: t("link_detail.unit.days"),
    };
  if (s >= 3600)
    return {
      v: String(Math.floor(s / 3600)),
      unit: t("link_detail.unit.hours"),
    };
  return {
    v: String(Math.max(1, Math.floor(s / 60))),
    unit: t("link_detail.unit.minutes"),
  };
});

const state = computed<RowState>(() => {
  switch (status.value?.state) {
    case "running":
      return "running";
    case "starting":
      return "starting";
    case "degraded":
      return "degraded";
    case "failed":
      return "failed";
    case "stop":
      return "stop";
    default:
      return "idle";
  }
});
const stateLabel = computed(() => t(`link_detail.state.${state.value}`));
const anchor_effective = computed(() => {
  if (loading.value && !link.value)
    return t("link_detail.anchor_effective_loading");
  if (loadError.value) return t("link_detail.anchor_effective_unknown");
  if (!link.value) return t("link_detail.anchor_effective_missing");
  const conn = connParts.value
    ? `${connParts.value.v}${connParts.value.unit}`
    : "—";
  return t("link_detail.anchor_effective", {
    state: stateLabel.value,
    conn,
    down: rateWithUnit(rate.value.down),
    up: rateWithUnit(rate.value.up),
  });
});
const anchor_steps = computed(() => [
  { label: t("link_detail.anchor_step_iface") },
  { label: t("link_detail.anchor_step_link"), active: true },
  { label: t("link_detail.anchor_step_egress") },
]);
const stateDot = computed(() =>
  state.value === "running"
    ? "ok"
    : state.value === "starting" || state.value === "degraded"
      ? "warn"
      : state.value === "idle"
        ? "g"
        : "bad",
);

/** 本次连接：取该接口最近一次 carrier=up 的观察时刻（`/sys/class/net` 口径，事件合并过） */
const connSecs = computed<number | null>(() => {
  if (!diag.value || !link.value) return null;
  const names = [link.value.section, link.value.attach];
  const ups = (diag.value.history ?? []).filter(
    (e) => names.includes(e.iface) && e.carrier === true,
  );
  if (ups.length === 0) return null;
  const last = Math.max(...ups.map((e) => ms(e.at)));
  return Math.max(0, Math.floor((Date.now() - last) / 1000));
});

/** 今日（本机零点起）断开次数与时刻：carrier 由 true 变 false 的观察事件 */
const dropEvents = computed<{ at: number; iface: string }[]>(() => {
  if (!diag.value || !link.value) return [];
  const names = [link.value.section, link.value.attach];
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  return (diag.value.history ?? [])
    .filter(
      (e) =>
        names.includes(e.iface) &&
        e.carrier === false &&
        ms(e.at) >= midnight.getTime(),
    )
    .map((e) => ({ at: ms(e.at), iface: e.iface }))
    .sort((a, b) => a.at - b.at);
});

/** 该链路的接口读数：优先 section（pppd 是 ppp0），没有就退回 attach（eth0） */
function ifaceOf(d: LinkDiagnosticsSnapshot | null, name: string) {
  return (d?.interfaces ?? []).find((i) => i.name === name) ?? null;
}
const linkIface = computed(() => {
  if (!link.value) return null;
  return (
    ifaceOf(diag.value, link.value.section) ??
    ifaceOf(diag.value, link.value.attach)
  );
});
const mtu = computed(() => linkIface.value?.mtu ?? null);
const upSpeed = computed(() => linkIface.value?.speed_mbps ?? null);

const cpuPct = computed(() => {
  if (sysinfo.lastSampleAt === undefined) return null;
  const raw = Number(sysinfo.router_status.global_cpu_info ?? NaN);
  return Number.isFinite(raw) ? Math.max(0, Math.min(100, raw)) : null;
});

const lanHostsByIface = computed(() => lanIfaceHosts.value);
const lanIfaceCount = computed(
  () =>
    devs.value.filter(
      (d) => String(d.zone_type) === "lan" && String(d.dev_kind) !== "wifi",
    ).length,
);
const wifiHosts = computed(() => {
  let n = 0;
  for (const [iface, hosts] of lanIfaceHosts.value) {
    const d = devs.value.find((x) => x.name === iface);
    if (d && String(d.dev_kind) === "wifi") n += hosts;
  }
  return n;
});

/** 端口转发：只取绑到本链路的手工规则（UPnP / DMZ 自动行不归链路） */
const ports = computed(() => {
  const rows = natRules.value
    .filter((r) => String(r.wan_link_id ?? "") === link_id.value)
    .map((r) => {
      const pair = r.mapping_pair_ports?.[0];
      const ext = pair ? String(pair.wan_port) : "—";
      const innerHost =
        r.lan_target?.t === "address"
          ? String((r.lan_target as { ipv4?: string }).ipv4 ?? "—")
          : r.lan_target?.t === "local"
            ? "本机"
            : r.lan_target?.t === "device"
              ? "设备"
              : "—";
      const inner = pair ? `${innerHost}:${pair.lan_port}` : innerHost;
      const proto = (r.l4_protocols ?? [])
        .map((p: number) => (p === 6 ? "TCP" : "UDP"))
        .join("/");
      return {
        key: String(r.id),
        id: String(r.id),
        ext,
        inner,
        use: r.name || r.remark || "",
        proto: proto || "—",
        source: r.source_cidr ?? "",
        changed: r.update_at
          ? new Date(ms(r.update_at)).toISOString().slice(5, 10)
          : "—",
        on: !!r.enable,
      };
    });
  // 帧 L620：「按最近改动排序」；后端 update_at 是秒级 epoch
  return rows.sort((a, b) => (a.changed < b.changed ? 1 : -1));
});
const portsOn = computed(() => ports.value.filter((p) => p.on).length);
const portsOff = computed(() => ports.value.filter((p) => !p.on).length);
const portsSrc = computed(() => ports.value.filter((p) => p.source).length);

const selected = computed(
  () => ports.value.find((p) => p.key === selectedId.value) ?? null,
);

/* ---------------- 健康曲线（近 6 小时） ---------------- */
const chart = computed(() => {
  const h = history.value;
  if (!h || h.series.length === 0) return null;
  const buckets = h.series;
  const thr = h.thresholds;
  const values = buckets.flatMap((b) =>
    [b.rtt_avg_ms ?? null, b.jitter_avg_ms ?? null].filter(
      (v): v is number => v !== null,
    ),
  );
  const peak = Math.max(thr.rtt_ms, ...values, 1);
  // 上界取 5 的整数倍，刻度才读得整
  const ymax = Math.ceil(peak / 5) * 5;
  const W = 560;
  const H = 150;
  const top = 6;
  const bottom = 140;
  const yOf = (v: number) => bottom - (v / ymax) * (bottom - top);
  const xOf = (i: number) => (i / Math.max(1, buckets.length - 1)) * W;

  const seg = (pick: (b: (typeof buckets)[number]) => number | null) => {
    const out: string[] = [];
    let cur: string[] = [];
    buckets.forEach((b, i) => {
      const v = pick(b);
      if (v === null || v === undefined) {
        if (cur.length > 1) out.push(cur.join(" "));
        cur = [];
        return;
      }
      cur.push(`${xOf(i).toFixed(1)},${yOf(v).toFixed(1)}`);
    });
    if (cur.length > 1) out.push(cur.join(" "));
    return out;
  };
  const rttSegs = seg((b) => b.rtt_avg_ms ?? null);
  const jitterSegs = seg((b) => b.jitter_avg_ms ?? null);

  const start = buckets[0].start;
  const step = h.bucket_secs || 300;
  const span = buckets.length * step;
  const dropPts = dropEvents.value
    .filter((e) => e.at >= ms(start) && e.at <= ms(start) + span * 1000)
    .map((e) => ({
      x: Math.min(W, Math.max(0, ((e.at - ms(start)) / (span * 1000)) * W)),
      at: new Date(e.at),
    }));

  const worst = h.summary.worst_at
    ? { at: new Date(ms(h.summary.worst_at)), v: h.summary.rtt_max_ms ?? null }
    : null;

  return {
    W,
    H,
    ymax,
    thrY: yOf(thr.rtt_ms),
    rttSegs,
    jitterSegs,
    dropPts,
    worst,
    empty: h.coverage.covered_buckets === 0,
  };
});

/* ---------------- 拉数 ---------------- */
async function refresh() {
  loading.value = true;
  try {
    const [links, st, devList, stats, qualitySnap, diagSnap, lanDev, nat] =
      await Promise.allSettled([
        get_all_wan_links(),
        get_wan_link_status(),
        ifaces(),
        get_iface_stats(),
        get_wan_quality(),
        get_link_diagnostics(),
        get_lan_devices(),
        get_static_nat_mappings_v4(),
      ]);

    const all = links.status === "fulfilled" ? links.value : [];
    loadError.value =
      links.status === "rejected"
        ? errorText(links.reason) || t("common.load_error")
        : "";
    const found = all.find((l) => String(l.id) === link_id.value);
    link.value = found
      ? {
          id: String(found.id),
          name: found.name || found.attach_iface_name || String(found.id),
          section: found.section_iface_name(),
          attach: found.attach_iface_name || found.section_iface_name(),
          typeShort: wanTypeShort(found),
        }
      : null;

    if (found) {
      set_page_object(t("link_detail.crumb_parent"), wan_link_label(found));
    } else {
      clear_page_object();
    }

    status.value =
      st.status === "fulfilled"
        ? (st.value.get(link_id.value) as WanLinkStatus | undefined)
        : undefined;
    devs.value = devList.status === "fulfilled" ? devList.value : [];
    diag.value = diagSnap.status === "fulfilled" ? diagSnap.value : null;
    natRules.value = nat.status === "fulfilled" ? nat.value : [];

    // 带宽：按 section 名找 NetDev 的 ifindex，再取该口的 bps（pppd 行的 ppp0 与 eth0 都登记）
    // 取数失败、没有命中的口、命中但读数缺字段，都给 null（未知），不给 0
    rate.value = { down: null, up: null };
    // section 与 attach 都登记：pppd 行的 section 是 ppp0、attach 才是 eth0
    if (stats.status === "fulfilled" && link.value) {
      const idx = [link.value.section, link.value.attach]
        .map((n) => devs.value.find((x) => x.name === n))
        .map((d) => (d ? Number(d.index) : null))
        .filter((v): v is number => v !== null);
      const hit = stats.value.find((s) => idx.includes(Number(s.ifindex)));
      if (hit)
        rate.value = {
          down: hit.stats?.ingress_bps ?? null,
          up: hit.stats?.egress_bps ?? null,
        };
    }

    // 质量：targets 里的 iface 可能是 ppp0 或 eth0，两种都认
    quality.value = null;
    history.value = null;
    if (qualitySnap.status === "fulfilled" && link.value) {
      const names = [link.value.section, link.value.attach];
      const target = (qualitySnap.value.targets ?? []).find((x) =>
        names.includes(x.iface),
      );
      if (target) {
        quality.value = {
          rtt: target.latest?.rtt_avg_ms ?? null,
          loss: target.latest?.loss_pct ?? null,
          jitter: target.latest?.jitter_ms ?? null,
        };
        try {
          history.value = await get_wan_quality_history(target.id, 21600);
        } catch {
          history.value = null;
        }
      }
    }

    const byIface = new Map<string, number>();
    let online = 0;
    if (lanDev.status === "fulfilled") {
      for (const d of lanDev.value) {
        if (!d.online) continue;
        online += 1;
        const key = d.iface_name ?? "";
        if (key) byIface.set(key, (byIface.get(key) ?? 0) + 1);
      }
    }
    lanOnline.value = online;
    lanIfaceHosts.value = byIface;
  } finally {
    loading.value = false;
  }
  /* 视觉基线 f-t3：首屏默认选中第一条端口转发并展开右侧 420 面板；
     只在首次载入自动选中一次，用户手动关闭后刷新不再抢回。 */
  if (!initialSelectDone && ports.value.length > 0) {
    initialSelectDone = true;
    selectedId.value = ports.value[0].key;
  }
}

function openH24() {
  router.push({ name: "routes.link-quality", params: { id: link_id.value } });
}
function openEdit() {
  router.push({ name: "routes.link-settings", params: { id: link_id.value } });
}
function openNat() {
  router.push({ name: "routes.nat-v4" });
}

/* 视觉基线 f-t3：状态行、更新时间/刷新、看 24 小时与编辑在顶条，
   页面内的重复页头在宽屏隐藏；窄屏仍用页内页头。 */
watch(
  () => [
    link.value?.name,
    link.value?.typeShort,
    link.value?.attach,
    stateLabel.value,
    stateDot.value,
    connSecs.value,
    connParts.value?.v,
    connParts.value?.unit,
  ],
  () => {
    if (!link.value) {
      clear_page_topbar();
      return;
    }
    const conn = connParts.value
      ? `${connParts.value.v}${connParts.value.unit}`
      : "—";
    const statusText =
      connSecs.value === null
        ? stateLabel.value
        : `${stateLabel.value} · ${t("link_detail.mini_conn", { d: conn })}`;
    const tone = stateDot.value;
    set_page_topbar({
      statusText,
      statusTone: tone === "g" ? "idle" : tone,
      meta: [`${link.value.typeShort} · ${link.value.attach}`],
      actions: [
        { key: "h24", label: t("link_detail.act_h24"), onClick: openH24 },
        {
          key: "edit",
          label: t("link_detail.act_edit"),
          primary: true,
          onClick: openEdit,
        },
      ],
      refresh,
    });
  },
  { immediate: true },
);

onMounted(refresh);
watch(link_id, () => {
  selectedId.value = null;
  initialSelectDone = false;
  refresh();
});
onBeforeUnmount(() => {
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page ld-page pg-wide">
    <!-- 帧 L528–L534：对象信息与两枚按钮在顶条；app 顶条只放 crumb，这里落到页头 -->
    <div v-if="link" class="pg-head ld-head">
      <div class="ld-head__text">
        <h1 class="pg-title">{{ link?.name }}</h1>
        <div class="ld-head__mini">
          <span class="ld-state">
            <span class="ld-dot" :class="`is-${stateDot}`"></span>
            {{ stateLabel }}
            <span v-if="connSecs !== null" class="ld-mut">
              ·
              {{
                t("link_detail.mini_conn", {
                  d: connParts ? `${connParts.v}${connParts.unit}` : "—",
                })
              }}
            </span>
          </span>
          <span class="ld-mut">{{ link?.typeShort }} · {{ link?.attach }}</span>
        </div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button secondary @click="openH24">
          {{ t("link_detail.act_h24") }}
        </n-button>
        <n-button type="primary" @click="openEdit">
          {{ t("link_detail.act_edit") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      v-if="link"
      :what="t('link_detail.anchor_what')"
      :layer="t('link_detail.anchor_layer')"
      :impact="t('link_detail.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="loadError" class="ld-missing">
      <n-alert type="error" class="ld-alert">
        <span>{{ loadError }}</span>
        <button type="button" class="list-act" @click="refresh()">
          {{ t("common.retry") }}
        </button>
      </n-alert>
    </div>

    <div v-else-if="!link && !loading" class="ld-missing">
      <OverviewEmpty
        :title="t('link_detail.notfound_title')"
        :hint="t('link_detail.notfound_hint')"
        :label="t('link_detail.notfound_action')"
        to="/links"
      />
    </div>

    <div v-else-if="loading" class="ld-missing">
      <n-spin :description="t('common.loading')" />
    </div>

    <div v-else class="ld-shell">
      <div class="ld-main">
        <!-- 读数带 150（帧 L540） -->
        <div class="ld-brick ld-band">
          <div class="ld-bh">
            <span class="ld-bh__t">{{ t("link_detail.now_title") }}</span>
            <span class="ld-bh__s">{{ t("link_detail.now_note") }}</span>
            <button
              type="button"
              class="ld-bh__r"
              @click="router.push({ name: 'routes.alerts' })"
            >
              {{ t("link_detail.now_drops", { n: dropEvents.length }) }}
            </button>
          </div>
          <div class="ld-band__row">
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.down") }}</span>
              <span class="ld-big">
                {{ downReading.text
                }}<span v-if="downReading.kind !== 'unknown'" class="ld-unit">{{
                  t("link_detail.unit.mbps")
                }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.up") }}</span>
              <span class="ld-big">
                {{ upReading.text
                }}<span v-if="upReading.kind !== 'unknown'" class="ld-unit">{{
                  t("link_detail.unit.mbps")
                }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.rtt") }}</span>
              <span class="ld-mid">
                {{
                  quality?.rtt === null || quality?.rtt === undefined
                    ? "—"
                    : quality.rtt.toFixed(1)
                }}<span class="ld-unit">{{ t("link_detail.unit.ms") }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.loss") }}</span>
              <span class="ld-mid">
                {{
                  quality?.loss === null || quality?.loss === undefined
                    ? "—"
                    : quality.loss.toFixed(1)
                }}<span class="ld-unit">{{ t("link_detail.unit.pct") }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.jitter") }}</span>
              <span class="ld-mid">
                {{
                  quality?.jitter === null || quality?.jitter === undefined
                    ? "—"
                    : quality.jitter.toFixed(1)
                }}<span class="ld-unit">{{ t("link_detail.unit.ms") }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.conn") }}</span>
              <span class="ld-mid">
                {{ connParts === null ? "—" : connParts.v
                }}<span v-if="connParts" class="ld-unit">{{
                  connParts.unit
                }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.mtu") }}</span>
              <span class="ld-mid">
                {{ mtu === null ? "—" : mtu
                }}<span class="ld-unit">{{ t("link_detail.unit.mtu") }}</span>
              </span>
            </div>
            <div class="ld-kv">
              <span class="ld-kv__k">{{ t("link_detail.k.hosts") }}</span>
              <span class="ld-mid ld-mut">—</span>
            </div>
          </div>
        </div>

        <!-- 中段 330（帧 L555） -->
        <div class="ld-midband">
          <div class="ld-brick ld-topo">
            <div class="ld-bh">
              <span class="ld-bh__t">{{ t("link_detail.topo_title") }}</span>
              <span class="ld-bh__s">{{ t("link_detail.topo_note") }}</span>
              <button
                type="button"
                class="ld-bh__r"
                @click="router.push({ name: 'routes.topology' })"
              >
                {{ t("link_detail.topo_all") }}
              </button>
            </div>
            <div class="ld-topo__body">
              <button
                type="button"
                class="ld-card ld-card--up"
                @click="openEdit"
              >
                <span class="ld-card__k">{{
                  t("link_detail.topo_up_small", { iface: link?.attach })
                }}</span>
                <span class="ld-card__v">
                  {{
                    upSpeed === null
                      ? t("link_detail.topo_up_speed_none")
                      : t("link_detail.topo_up_speed", { speed: `${upSpeed}M` })
                  }}
                </span>
                <span class="ld-card__s">{{ link?.typeShort }}</span>
              </button>
              <div class="ld-edge">
                <span class="ld-edge__v">
                  {{
                    t("link_detail.topo_edge_bw", {
                      bw: rateWithUnit(rate.down),
                      rtt:
                        quality?.rtt == null
                          ? "—"
                          : `${quality.rtt.toFixed(1)}ms`,
                    })
                  }}
                </span>
                <svg
                  class="ld-edge__svg"
                  viewBox="0 0 200 12"
                  preserveAspectRatio="none"
                >
                  <line
                    x1="0"
                    y1="6"
                    x2="200"
                    y2="6"
                    stroke="#2563eb"
                    stroke-width="2"
                  />
                  <circle cx="0" cy="6" r="3" fill="#2563eb" />
                  <circle cx="200" cy="6" r="3" fill="#2563eb" />
                </svg>
              </div>
              <button
                type="button"
                class="ld-card"
                @click="router.push({ name: 'routes.dashboard' })"
              >
                <span class="ld-card__k">{{
                  t("link_detail.topo_self_small")
                }}</span>
                <span class="ld-card__v">
                  {{
                    cpuPct === null
                      ? "—"
                      : t("link_detail.topo_self_big", {
                          pct: Math.round(cpuPct),
                        })
                  }}
                </span>
                <span class="ld-card__s">{{
                  t("link_detail.topo_self_sub", { n: ports.length })
                }}</span>
              </button>
              <div class="ld-edge">
                <span class="ld-edge__v">{{
                  t("link_detail.topo_edge_inner", {
                    bw: rateWithUnit(rate.up),
                  })
                }}</span>
                <svg
                  class="ld-edge__svg"
                  viewBox="0 0 200 12"
                  preserveAspectRatio="none"
                >
                  <line
                    x1="0"
                    y1="6"
                    x2="200"
                    y2="6"
                    stroke="#60a5fa"
                    stroke-width="2"
                  />
                  <circle cx="0" cy="6" r="3" fill="#60a5fa" />
                  <circle cx="200" cy="6" r="3" fill="#60a5fa" />
                </svg>
              </div>
              <button
                type="button"
                class="ld-card ld-card--lan"
                @click="router.push({ name: 'routes.lan-devices' })"
              >
                <span class="ld-card__k">{{
                  t("link_detail.topo_lan_small", { n: lanOnline })
                }}</span>
                <span class="ld-card__s">
                  {{
                    wifiHosts > 0
                      ? t("link_detail.topo_lan_sub", {
                          ports: lanIfaceCount,
                          wifi: wifiHosts,
                        })
                      : t("link_detail.topo_lan_sub_none", {
                          ports: lanIfaceCount,
                        })
                  }}
                </span>
                <span class="ld-card__chips">
                  <i
                    v-for="[iface, hosts] in [...lanHostsByIface].slice(0, 4)"
                    :key="iface"
                  >
                    {{ iface }} {{ hosts }}
                  </i>
                </span>
              </button>
            </div>
            <div class="ld-topo__foot">
              <span>{{
                t("link_detail.topo_foot_ports", { n: ports.length })
              }}</span>
              <span>{{ t("link_detail.topo_foot_off", { n: portsOff }) }}</span>
              <span>{{ t("link_detail.topo_foot_src", { n: portsSrc }) }}</span>
            </div>
          </div>

          <div class="ld-brick ld-health">
            <div class="ld-bh">
              <span class="ld-bh__t">{{ t("link_detail.health_title") }}</span>
              <span class="ld-bh__s">
                {{
                  t("link_detail.health_note", {
                    rtt: history?.thresholds.rtt_ms ?? 20,
                    loss: history?.thresholds.loss_pct ?? 1,
                  })
                }}
              </span>
              <span class="ld-bh__r">{{
                t("link_detail.health_right", { n: dropEvents.length })
              }}</span>
            </div>
            <div v-if="!chart || chart.empty" class="ld-health__empty">
              <span class="ld-health__empty-t">{{
                t("link_detail.health_empty_title")
              }}</span>
              <span class="ld-health__empty-h">{{
                t("link_detail.health_empty_hint")
              }}</span>
              <button type="button" class="list-act" @click="openH24">
                {{ t("link_detail.health_empty_action") }}
              </button>
            </div>
            <div v-else class="ld-health__body">
              <div class="ld-health__y">
                <span>{{ chart.ymax }}</span>
                <span>{{ Math.round(chart.ymax / 2) }}</span>
                <span>0</span>
              </div>
              <svg
                class="ld-health__svg"
                :viewBox="`0 0 ${chart.W} ${chart.H}`"
                preserveAspectRatio="none"
              >
                <g stroke="#eef1f6">
                  <line x1="0" :y1="6" :x2="chart.W" :y2="6" />
                  <line x1="0" :y1="73" :x2="chart.W" :y2="73" />
                  <line x1="0" :y1="140" :x2="chart.W" :y2="140" />
                </g>
                <line
                  x1="0"
                  :y1="chart.thrY"
                  :x2="chart.W"
                  :y2="chart.thrY"
                  stroke="#b45309"
                  stroke-dasharray="4 4"
                  stroke-width="1"
                />
                <polyline
                  v-for="(pts, i) in chart.rttSegs"
                  :key="`r${i}`"
                  fill="none"
                  stroke="#2563eb"
                  stroke-width="2"
                  :points="pts"
                />
                <polyline
                  v-for="(pts, i) in chart.jitterSegs"
                  :key="`j${i}`"
                  fill="none"
                  stroke="#e8a33d"
                  stroke-width="2"
                  :points="pts"
                />
                <circle
                  v-for="(p, i) in chart.dropPts"
                  :key="`d${i}`"
                  :cx="p.x"
                  cy="110"
                  r="3"
                  fill="#b91c1c"
                />
              </svg>
            </div>
            <div class="ld-health__foot">
              <span
                ><i class="ld-swatch" style="background: #2563eb"></i
                >{{ t("link_detail.health_legend_rtt") }}</span
              >
              <span
                ><i class="ld-swatch" style="background: #e8a33d"></i
                >{{ t("link_detail.health_legend_jitter") }}</span
              >
              <span>
                <i class="ld-swatch ld-swatch--dash"></i>
                {{
                  t("link_detail.health_legend_thr", {
                    n: history?.thresholds.rtt_ms ?? 20,
                  })
                }}
              </span>
              <span class="ld-health__worst">
                {{
                  chart?.worst && chart.worst.v !== null
                    ? t("link_detail.health_worst", {
                        at: chart.worst.at.toLocaleTimeString("zh-CN", {
                          hour12: false,
                          hour: "2-digit",
                          minute: "2-digit",
                        }),
                        v: chart.worst.v.toFixed(1),
                      })
                    : t("link_detail.health_worst_none")
                }}
              </span>
            </div>
          </div>
        </div>

        <!-- 端口表砖（帧 L617） -->
        <div class="ld-brick ld-ports">
          <div class="ld-ports__bar">
            <span class="ld-ports__title">{{
              t("link_detail.ports_title", { n: ports.length })
            }}</span>
            <span class="ld-ports__note">{{
              t("link_detail.ports_note")
            }}</span>
            <span class="ld-gap"></span>
            <span class="pg-chip is-on">{{
              t("link_detail.ports_chip_in", { n: ports.length })
            }}</span>
            <n-button size="small" @click="openNat">{{
              t("link_detail.ports_new")
            }}</n-button>
          </div>

          <div
            class="ld-table"
            :style="{
              '--ld-cols': '130px 220px minmax(0,1fr) 180px 150px 120px',
            }"
          >
            <div class="ld-thead">
              <span>{{ t("link_detail.col.ext") }}</span>
              <span>{{ t("link_detail.col.inner") }}</span>
              <span>{{ t("link_detail.col.use") }}</span>
              <span>{{ t("link_detail.col.dir") }}</span>
              <span>{{ t("link_detail.col.changed") }}</span>
              <span>{{ t("link_detail.col.state") }}</span>
            </div>
            <div v-if="ports.length === 0" class="ld-toverflow__empty">
              <OverviewEmpty
                :title="t('link_detail.ports_empty_title')"
                :hint="t('link_detail.ports_empty_hint')"
                :label="t('link_detail.ports_empty_action')"
                to="/firewall-nat/nat/v4"
              />
            </div>
            <div v-else class="ld-tbody">
              <button
                v-for="p in ports"
                :key="p.key"
                type="button"
                class="ld-trow"
                :class="{ 'is-sel': p.key === selectedId }"
                @click="selectedId = selectedId === p.key ? null : p.key"
              >
                <span class="ld-strong">{{ p.ext }}</span>
                <span>{{ p.inner }}</span>
                <span>{{ p.use || t("link_detail.use_unfilled") }}</span>
                <span>{{ t("link_detail.dir_in") }}</span>
                <span class="ld-mut">{{ p.changed }}</span>
                <span class="ld-tstate">
                  <i class="ld-dot" :class="p.on ? 'is-ok' : 'is-g'"></i>
                  {{
                    p.on ? t("link_detail.port_on") : t("link_detail.port_off")
                  }}
                </span>
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- 420 上下文面板（帧 L706）：选中一行才出，未选中不占位 -->
      <div v-if="selected" class="ld-panel">
        <div class="ld-panel__h">
          <i class="ld-dot" :class="selected.on ? 'is-ok' : 'is-g'"></i>
          <b
            >{{ selected.ext }} ·
            {{ selected.use || t("link_detail.use_unfilled") }}</b
          >
          <span class="ld-mut">{{ t("link_detail.dir_in") }}</span>
          <button type="button" class="ld-panel__x" @click="selectedId = null">
            ×
          </button>
        </div>
        <div class="ld-panel__b">
          <div>
            <div class="ld-psec">{{ t("link_detail.panel_now") }}</div>
            <div class="ld-pgrid">
              <div class="ld-kv">
                <span class="ld-kv__k">{{ t("link_detail.pk.ext") }}</span><span
                  class="ld-pv"
                  >{{ selected.ext }}</span
                >
              </div>
              <div class="ld-kv">
                <span class="ld-kv__k">{{
                  t("link_detail.pk.inner")
                }}</span><span class="ld-pv">{{ selected.inner }}</span>
              </div>
              <div class="ld-kv">
                <span class="ld-kv__k">{{
                  t("link_detail.pk.proto")
                }}</span><span class="ld-pv">{{ selected.proto }}</span>
              </div>
              <div class="ld-kv">
                <span class="ld-kv__k">{{
                  t("link_detail.pk.source")
                }}</span><span class="ld-pv">{{
                  selected.source || t("link_detail.pk_source_any")
                }}</span>
              </div>
              <div class="ld-kv">
                <span class="ld-kv__k">{{
                  t("link_detail.pk.changed")
                }}</span><span class="ld-pv">{{ selected.changed }}</span>
              </div>
            </div>
          </div>
          <div class="ld-note">{{ t("link_detail.panel_hits_note") }}</div>
          <div>
            <div class="ld-psec">{{ t("link_detail.panel_impact_title") }}</div>
            <div class="ld-note">{{ t("link_detail.panel_impact") }}</div>
          </div>
          <div class="ld-panel__basis">
            <div class="ld-psec">{{ t("link_detail.panel_basis") }}</div>
            <div class="ld-basis">
              {{
                t("link_detail.panel_basis_line", {
                  id: selected.id.slice(0, 8),
                  proto: selected.proto,
                  ext: selected.ext,
                  inner: selected.inner,
                })
              }}
            </div>
          </div>
        </div>
        <div class="ld-panel__f">
          <n-button size="small" @click="openNat">{{
            t("link_detail.panel_open")
          }}</n-button>
          <span class="ld-gap"></span>
          <n-button size="small" quaternary @click="selectedId = null">{{
            t("link_detail.panel_close")
          }}</n-button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ld-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 100%;
}
.ld-head__text {
  min-width: 0;
}
.ld-head__mini {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 6px;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
}
.ld-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.ld-mut {
  color: var(--v0-faint, #98a1ad);
}
.ld-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 999px;
  background: var(--v0-faint, #98a1ad);
}
.ld-dot.is-ok {
  background: #16a34a;
}
.ld-dot.is-warn {
  background: #f59e0b;
}
.ld-dot.is-bad {
  background: #ef4444;
}
.ld-dot.is-g {
  background: #98a1ad;
}
.ld-missing {
  margin: 40px auto;
  max-width: 560px;
}
.ld-shell {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
}
.ld-main {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  flex: 1 1 auto;
}

/* 砖：帧 `v0.css` `.brick`（圆角 16 / 内距 14×20 / 纵向 flex） */
.ld-brick {
  display: flex;
  flex-direction: column;
  min-width: 0;
  background: var(--v0-panel, #ffffff);
  border-radius: 16px;
  border: 1px solid var(--v0-line, #e2e7ee);
  padding: var(--v0-brick-pad-y, 14px) var(--v0-brick-pad-x, 20px);
  overflow: hidden;
}
.ld-bh {
  display: flex;
  align-items: baseline;
  gap: 9px;
  margin-bottom: 8px;
}
.ld-bh__t {
  font-size: 15px;
  font-weight: 650;
  color: #222b36;
}
.ld-bh__s {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}
.ld-bh__r {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--v0-acc, #2563eb);
  background: none;
  border: 0;
  padding: 0;
  cursor: pointer;
  white-space: nowrap;
}
.ld-band {
  flex: 0 0 150px;
  height: 150px;
}
.ld-band__row {
  display: flex;
  align-items: flex-end;
  gap: 44px;
  flex: 1;
  min-height: 0;
  flex-wrap: wrap;
}
.ld-kv {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.ld-kv__k {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.ld-big {
  font-size: 40px;
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1;
}
.ld-mid {
  font-size: 26px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1;
}
.ld-unit {
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
  margin-left: 5px;
  font-weight: 500;
}
.ld-mid.ld-mut {
  color: var(--v0-faint, #98a1ad);
}

.ld-midband {
  display: flex;
  gap: 12px;
  flex: 0 0 330px;
  height: 330px;
  min-height: 0;
}
.ld-topo {
  flex: 1 1 auto;
}
.ld-health {
  flex: 0 0 636px;
}
.ld-topo__body {
  display: flex;
  align-items: center;
  gap: 0;
  flex: 1;
  min-height: 0;
}
.ld-card {
  width: 200px;
  flex: 0 0 200px;
  text-align: left;
  padding: 14px;
  border-radius: 12px;
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  cursor: pointer;
  display: flex;
  flex-direction: column;
}
.ld-card--up {
  background: #f1f6ff;
  border-color: #cfdcf7;
}
.ld-card--up .ld-card__k {
  color: #25508f;
}
.ld-card--lan {
  width: 230px;
  flex: 0 0 230px;
}
.ld-card__k {
  font-size: 11px;
  font-weight: 600;
  color: var(--v0-mut, #6a7480);
}
.ld-card__v {
  font-size: 19px;
  font-weight: 700;
  margin-top: 5px;
  color: var(--v0-text, #1f2733);
}
.ld-card__s {
  font-size: 11px;
  color: var(--v0-mut, #6a7480);
  margin-top: 4px;
}
.ld-card__chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}
.ld-card__chips i {
  font-style: normal;
  font-size: 10.5px;
  background: #f1f4f8;
  border-radius: 6px;
  padding: 3px 7px;
  color: #4a545f;
}
.ld-edge {
  flex: 1 1 auto;
  min-width: 24px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
}
.ld-edge__v {
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.ld-edge__svg {
  width: 100%;
  height: 12px;
}
.ld-topo__foot {
  display: flex;
  gap: 26px;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  padding-top: 7px;
  margin-top: 8px;
}

.ld-health__body {
  display: flex;
  gap: 6px;
  flex: 1;
  min-height: 0;
}
.ld-health__y {
  width: 34px;
  flex: 0 0 34px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  padding-bottom: 18px;
  text-align: right;
  font-size: 10px;
  color: var(--v0-faint, #98a1ad);
}
.ld-health__svg {
  flex: 1;
  height: 100%;
}
.ld-health__empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
}
.ld-health__empty-t {
  font-size: 13px;
  font-weight: 650;
  color: var(--v0-text, #1f2733);
}
.ld-health__empty-h {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}
.ld-health__foot {
  display: flex;
  gap: 20px;
  align-items: center;
  font-size: 10.5px;
  color: var(--v0-mut, #6a7480);
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  padding-top: 6px;
  margin-top: 6px;
}
.ld-swatch {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 999px;
  margin-right: 4px;
  vertical-align: middle;
}
.ld-swatch--dash {
  width: 12px;
  height: 2px;
  border-radius: 0;
  background: #b45309;
}
.ld-health__worst {
  margin-left: auto;
}

.ld-ports {
  flex: 1 1 auto;
  min-height: 240px;
  padding: 0;
}
.ld-ports__bar {
  height: 52px;
  flex: 0 0 52px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
.ld-ports__title {
  font-size: 15px;
  font-weight: 650;
  color: #222b36;
}
.ld-ports__note {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ld-gap {
  flex: 1;
}
.ld-table {
  display: flex;
  flex-direction: column;
  min-height: 0;
  flex: 1 1 auto;
}
.ld-thead {
  display: grid;
  grid-template-columns: var(--ld-cols);
  align-items: center;
  flex: 0 0 var(--v0-thead-sm, 34px);
  height: var(--v0-thead-sm, 34px);
  column-gap: var(--v0-table-gap, 0px);
  background: var(--v0-line2, #f1f4f8);
  background: var(--v0-line2, #f1f4f8);
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
}
.ld-thead > span {
  padding: 0 var(--v0-cell-pad, 12px);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.ld-tbody {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
}
.ld-trow {
  display: grid;
  grid-template-columns: var(--ld-cols);
  align-items: center;
  width: 100%;
  height: var(--v0-row-table, 100px);
  column-gap: var(--v0-table-gap, 0px);
  /* 帧 trow.paddingLeft=0：全局 button 默认 6px 内距会把行首与表头错开 */
  padding: 0;
  border: 0;
  border: 0;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  background: transparent;
  font-size: 12.5px;
  color: var(--v0-text, #1f2733);
  text-align: left;
  cursor: pointer;
}
.ld-trow > span {
  padding: 0 var(--v0-cell-pad, 12px);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.ld-trow.is-sel {
  background: #f7f9fc;
  box-shadow: inset 3px 0 0 var(--v0-acc, #2563eb);
}
.ld-strong {
  font-weight: 650;
}
.ld-tstate {
  display: flex;
  align-items: center;
  gap: 6px;
}
.ld-toverflow__empty {
  flex: 1 1 auto;
  display: flex;
  align-items: center;
  justify-content: center;
}

.ld-panel {
  width: 420px;
  flex: 0 0 420px;
  margin-left: 12px;
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 16px;
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.ld-panel__h {
  height: 56px;
  flex: 0 0 56px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 16px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
.ld-panel__h b {
  font-size: 14px;
  font-weight: 650;
}
.ld-panel__x {
  margin-left: auto;
  border: 0;
  background: none;
  font-size: 13px;
  color: var(--v0-faint, #98a1ad);
  cursor: pointer;
}
.ld-panel__b {
  flex: 1;
  min-height: 0;
  padding: 14px 16px;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.ld-panel__f {
  height: 60px;
  flex: 0 0 60px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 16px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
}
.ld-panel__basis {
  margin-top: auto;
}
.ld-psec {
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
  letter-spacing: 0.04em;
  margin-bottom: 6px;
}
.ld-pgrid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 9px 8px;
}
.ld-pv {
  font-size: 15px;
  font-weight: 650;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ld-note {
  background: var(--v0-note, #f7f9fc);
  border-radius: 10px;
  padding: var(--v0-note-pad, 11px 12px);
  font-size: 11.5px;
  line-height: 1.6;
  color: #4a545f;
}
.ld-basis {
  font-size: 11px;
  color: var(--v0-mut, #6a7480);
  line-height: 1.7;
}

/* 窄档（<1520）：帧只给 2560 一档。中段改纵向、面板改浮层，读数带允许换行 */
@media (max-width: 1519px) {
  .ld-band__row {
    gap: 24px;
    row-gap: 8px;
  }
  .ld-midband {
    flex-direction: column;
    flex: 0 0 auto;
    height: auto;
  }
  .ld-health {
    flex: 0 0 auto;
    min-height: 240px;
  }
  .ld-topo {
    min-height: 220px;
  }
  .ld-panel {
    position: fixed;
    right: 0;
    top: 48px;
    bottom: 0;
    width: 360px;
    margin: 0;
    border-radius: 0;
    border-left: 1px solid var(--v0-line, #e2e7ee);
    box-shadow: -8px 0 24px rgb(15 23 42 / 0.08);
    z-index: 30;
  }
}
</style>
