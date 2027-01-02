<script setup lang="ts">
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
/**
 * `/links/:id/settings` — 链路 · 链路 WAN 设置（T4 设置页，帧 `docs/design/v0/screens.html` f-t4 L745–L955）。
 *
 * 帧骨架（逐件可回读）：
 *   L780 crumb「链路 WAN1 设置」（父级由 `stores/pageObject` 登记）
 *   L781 mini「在用 · 连接 26 天」　L783 改动尚未保存　L784 放弃改动　L785 保存并生效
 *   L790 节 1 拨号（70 字段行 × 两列：拨号方式 / 账号 / 密码 / 服务名）
 *   L812 节 2 单包与探测（单包大小 / 探测频率 + 一行底注）
 *   L827 节 3 故障切换（备用出口 / 切换等待 / 切回方式 / 备用预探测）
 *   L849 节 4 生效范围（四句说明 + 34/72 四列表五行 + 420 note）
 *   L875 节 5 回滚与备份（34 表头 + 42 行 ×3 + 两按钮）
 *   L893 右 560：保存后会做什么（5 步）/ 最近改动（4 行）/ 诊断（四格）/ 危险区
 *
 * 降级逐条写进 `LANDING §6.37`（本页不编数）：
 *   1) 切换等待 / 切回方式：后端无这两号枚举，按 `check_interval_secs × failure_rounds` 与
 *      `recovery_rounds / failback_hold_secs` 派生只读；
 *   2) 备用预探测：后端只有手动 `probe`，没有常开字段 → 显示「关闭」+「探测一次」；
 *   3) 生效范围：远程 / 容器两类无计数源 → 破折号；「未识别」按 online=false 计；
 *   4) 诊断四格：ping 取故障切换的探测 RTT、MTU 取 `link-diagnostics` 的接口值、
 *      DNS 取全局解析均值、traceroute 无接口 → 破折号；
 *   5) 危险区「断开并切到备用」：后端无强制切换动作 → 置灰并给出口。
 */
import {
  computed,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch,
} from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import {
  NButton,
  NInput,
  NInputNumber,
  NSelect,
  NSpin,
  useDialog,
  useMessage,
} from "naive-ui";

import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";
import {
  get_all_wan_links,
  get_wan_link_status,
  update_wan_link,
} from "@/api/services/wan_link";
import {
  get_wan_failover,
  probe_wan_failover,
  save_wan_failover,
  type WanFailoverSnapshot,
} from "@/api/systemWanFailover";
import {
  download_config_revision,
  list_config_revisions,
  restore_config_revision,
  type ConfigRevisionMeta,
} from "@/api/systemConfigRevision";
import { get_link_diagnostics } from "@/api/systemLinkDiagnostics";
import type { LinkDiagnosticsSnapshot } from "@/api/systemLinkDiagnostics";
import { get_lan_devices } from "@/api/lan_device";
import { get_static_nat_mappings_v4 } from "@/api/static_nat_mapping";
import { get_dns_summary } from "@/api/metric/dns";
import type {
  LanDeviceView,
  StaticNatMappingV4ConfigView,
  WanLinkStatus,
} from "@landscape-router/types/api/schemas";
import { WanLink } from "@/lib/wan/wan_link";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";

const { t, locale } = useI18n();
const route = useRoute();
const router = useRouter();
const message = useMessage();
const dialog = useDialog();

type KindT = "ethernet" | "pppd" | "pppoe_native";

const loading = ref(true);
const saving = ref(false);
const loadError = ref("");
const formError = ref("");
const probing = ref(false);
const pwdShown = ref(false);
const resetArmed = ref(false);
const resetName = ref("");

const linkId = computed(() => String(route.params.id ?? ""));
const link = ref<WanLink | null>(null);
const status = ref<WanLinkStatus | undefined>(undefined);
const diag = ref<LinkDiagnosticsSnapshot | null>(null);
const fo = ref<WanFailoverSnapshot | null>(null);
const revisions = ref<ConfigRevisionMeta[]>([]);
const devices = ref<LanDeviceView[]>([]);
const natRules = ref<StaticNatMappingV4ConfigView[]>([]);
const dnsAvg = ref<number | null>(null);

interface Draft {
  /** 运营商（帧左栏 `WAN1 电信 1000M` 的第二段）；空串 = 未填。 */
  isp: string;
  /** 额定带宽 Mbps（第三段）；`null` = 未填。 */
  ratedMbps: number | null;
  kindT: KindT;
  pppIface: string;
  account: string;
  password: string;
  acName: string;
  clampSize: number | null;
  hcEnable: boolean;
  hcInterval: number | null;
  hcFailure: number | null;
  foStandby: string | null;
}

const draft = reactive<Draft>({
  isp: "",
  ratedMbps: null,
  kindT: "ethernet",
  pppIface: "",
  account: "",
  password: "",
  acName: "",
  clampSize: null,
  hcEnable: false,
  hcInterval: 10,
  hcFailure: 3,
  foStandby: null,
});

/** 载入时的原始值，用来算「改动几项」与放弃回滚 */
const origin = ref<Draft | null>(null);

const ms = (at: number) => (at > 1e12 ? at : at * 1000);

const stateKey = computed(() => {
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
const stateText = computed(() => t(`link_detail.state.${stateKey.value}`));
const stateDot = computed(() =>
  stateKey.value === "running"
    ? "ok"
    : stateKey.value === "degraded"
      ? "warn"
      : stateKey.value === "idle"
        ? "g"
        : "bad",
);

/** 本次连接：该接口最近一次 carrier=up 的观察时刻（`/sys/class/net` 口径） */
const connSecs = computed<number | null>(() => {
  if (!diag.value || !link.value) return null;
  const names = [link.value.section_iface_name(), link.value.attach_iface_name];
  const ups = (diag.value.history ?? []).filter(
    (e) => names.includes(e.iface) && e.carrier === true,
  );
  if (ups.length === 0) return null;
  const last = Math.max(...ups.map((e) => ms(e.at)));
  return Math.max(0, Math.floor((Date.now() - last) / 1000));
});
const connText = computed(() => {
  const s = connSecs.value;
  if (s === null) return "—";
  if (s >= 86400)
    return `${Math.floor(s / 86400)}${t("link_detail.unit.days")}`;
  if (s >= 3600) return `${Math.floor(s / 3600)}${t("link_detail.unit.hours")}`;
  return `${Math.max(1, Math.floor(s / 60))}${t("link_detail.unit.minutes")}`;
});

const attach = computed(() => link.value?.attach_iface_name ?? "");
const mtuVal = computed<number | null>(() => {
  const d = diag.value;
  if (!d) return null;
  const hit = (d.interfaces ?? []).find(
    (i) =>
      i.name === attach.value || i.name === link.value?.section_iface_name(),
  );
  return hit?.mtu ?? null;
});

/** 派生：判定断开耗时 = 探测间隔 × 失败次数（后端没有独立的「切换等待」字段） */
const foWaitSecs = computed(() => {
  const f = fo.value;
  if (!f) return null;
  return Math.max(1, f.check_interval_secs) * Math.max(1, f.failure_rounds);
});
const changeKeys = computed<string[]>(() => {
  const o = origin.value;
  if (!o) return [];
  const out: string[] = [];
  if (draft.isp.trim() !== o.isp.trim() || draft.ratedMbps !== o.ratedMbps)
    out.push("ident");
  if (draft.kindT !== o.kindT) out.push("kind");
  else if (
    draft.account !== o.account ||
    draft.password !== o.password ||
    draft.acName !== o.acName
  )
    out.push("dial");
  if (draft.clampSize !== o.clampSize) out.push("pkt");
  if (
    draft.hcEnable !== o.hcEnable ||
    draft.hcInterval !== o.hcInterval ||
    draft.hcFailure !== o.hcFailure
  )
    out.push("probe");
  if (draft.foStandby !== o.foStandby) out.push("fo");
  return out;
});
const changeLabels = computed(() => {
  const map: Record<string, string> = {
    ident: t("link_settings.s0_t"),
    kind: t("link_settings.s1_t"),
    dial: t("link_settings.dial_account"),
    pkt: t("link_settings.pkt_size"),
    probe: t("link_settings.probe_freq"),
    fo: t("link_settings.fo_standby"),
  };
  return changeKeys.value.map((k) => map[k]).join(" / ");
});
const linkDirty = computed(() =>
  changeKeys.value.some(
    (k) =>
      k === "ident" ||
      k === "kind" ||
      k === "dial" ||
      k === "pkt" ||
      k === "probe",
  ),
);
const foDirty = computed(() => changeKeys.value.includes("fo"));
const isPrimary = computed(
  () =>
    !!fo.value && !!link.value && fo.value.primary_link_id === link.value.id,
);

const anchor_effective = computed(() => {
  if (loading.value) return t("link_settings.anchor_effective_loading");
  if (loadError.value) return t("link_settings.anchor_effective_unknown");
  if (!link.value || !origin.value)
    return t("link_settings.anchor_effective_missing");
  const o = origin.value;
  return t("link_settings.anchor_effective", {
    state: stateText.value,
    isp: o.isp.trim() || t("link_settings.anchor_effective_unset"),
    mbps: o.ratedMbps
      ? `${o.ratedMbps} Mbps`
      : t("link_settings.anchor_effective_unset"),
  });
});
const anchor_steps = computed(() => [
  { label: t("link_settings.anchor_step_link") },
  { label: t("link_settings.anchor_step_cfg"), active: true },
  { label: t("link_settings.anchor_step_egress") },
]);

const linksOwned = ref<WanLink[]>([]);
const standbyOptions = computed(() => {
  const selfId = link.value?.id ?? "";
  return (linksOwned.value ?? [])
    .filter((l) => l.id !== selfId)
    .map((l) => ({ label: l.name || l.attach_iface_name, value: l.id }));
});

const onlineCount = computed(
  () => devices.value.filter((d) => d.online).length,
);
const fwCount = computed(
  () => natRules.value.filter((r) => r.wan_link_id === link.value?.id).length,
);
const wiredCount = computed(() => {
  const iface = attach.value;
  return devices.value.filter(
    (d) =>
      d.online &&
      d.iface_name === iface &&
      !String(d.iface_name).startsWith("wlan"),
  ).length;
});
const wifiCount = computed(
  () =>
    devices.value.filter(
      (d) => d.online && String(d.iface_name ?? "").startsWith("wlan"),
    ).length,
);
const unknownCount = computed(
  () => devices.value.filter((d) => !d.online).length,
);

const revisionsSorted = computed(() =>
  [...revisions.value].sort((a, b) => ms(b.created_at) - ms(a.created_at)),
);
const currentRev = computed<ConfigRevisionMeta | null>(
  () =>
    revisionsSorted.value.find((r) => r.current) ??
    revisionsSorted.value[0] ??
    null,
);
const prevRev = computed<ConfigRevisionMeta | null>(() => {
  const cur = currentRev.value;
  const rest = revisionsSorted.value.filter((r) => r.id !== cur?.id);
  return rest[0] ?? null;
});
const olderRev = computed<ConfigRevisionMeta | null>(() => {
  const cur = currentRev.value?.id;
  const p = prevRev.value?.id;
  return (
    revisionsSorted.value.filter((r) => r.id !== cur && r.id !== p)[0] ?? null
  );
});

const diagPing = computed(() => {
  const f = fo.value;
  if (!f) return null;
  const p = (f.links ?? []).find((l) => l.role === "primary");
  return p?.rtt_avg_ms ?? null;
});
const diagDns = computed(() => dnsAvg.value);

/** 帧顶条 crumb 是「WAN1 设置」：只取名称首段，不用整条长名 */
function shortName(l: WanLink): string {
  const full = (l.name || l.attach_iface_name || "").trim();
  return full.split(/\s+/)[0] || full;
}

function fmtAt(at: number): string {
  const d = new Date(ms(at));
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getMonth() + 1}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function fill(l: WanLink) {
  const k = l.kind;
  let d: Draft;
  if (k.t === "pppd") {
    d = {
      isp: l.isp ?? "",
      ratedMbps: l.rated_mbps > 0 ? l.rated_mbps : null,
      kindT: "pppd",
      pppIface: k.ppp_iface_name ?? "",
      account: k.peer_id ?? "",
      password: k.password ?? "",
      acName: (k as any).ac ?? "",
      clampSize: l.mss.enable ? (l.mss.clamp_size ?? null) : null,
      hcEnable: !!l.health_check.enable,
      hcInterval: l.health_check.interval_secs ?? 10,
      hcFailure: l.health_check.failure_threshold ?? 3,
      foStandby: null,
    };
  } else if (k.t === "pppoe_native") {
    d = {
      isp: l.isp ?? "",
      ratedMbps: l.rated_mbps > 0 ? l.rated_mbps : null,
      kindT: "pppoe_native",
      pppIface: "",
      account: k.username ?? "",
      password: k.password ?? "",
      acName: k.ac_name ?? "",
      clampSize: l.mss.enable ? (l.mss.clamp_size ?? null) : null,
      hcEnable: !!l.health_check.enable,
      hcInterval: l.health_check.interval_secs ?? 10,
      hcFailure: l.health_check.failure_threshold ?? 3,
      foStandby: null,
    };
  } else {
    d = {
      isp: l.isp ?? "",
      ratedMbps: l.rated_mbps > 0 ? l.rated_mbps : null,
      kindT: "ethernet",
      pppIface: "",
      account: "",
      password: "",
      acName: "",
      clampSize: l.mss.enable ? (l.mss.clamp_size ?? null) : null,
      hcEnable: !!l.health_check.enable,
      hcInterval: l.health_check.interval_secs ?? 10,
      hcFailure: l.health_check.failure_threshold ?? 3,
      foStandby: null,
    };
  }
  d.foStandby = fo.value?.standby_link_ids?.[0] ?? null;
  Object.assign(draft, d);
  origin.value = { ...d };
}

function buildKind() {
  const prev = link.value?.kind;
  if (draft.kindT === "pppd") {
    return {
      t: "pppd" as const,
      ppp_iface_name: draft.pppIface || "ppp0",
      peer_id: draft.account,
      password: draft.password,
      ac: draft.acName || null,
      plugin: "rp_pppoe" as const,
    };
  }
  if (draft.kindT === "pppoe_native") {
    const mru = prev && prev.t === "pppoe_native" ? prev.requested_mru : 1492;
    return {
      t: "pppoe_native" as const,
      username: draft.account,
      password: draft.password,
      requested_mru: mru ?? 1492,
      ac_name: draft.acName || null,
      lcp_echo_interval:
        prev && prev.t === "pppoe_native"
          ? (prev.lcp_echo_interval ?? null)
          : null,
      redial_backoff_base_secs:
        prev && prev.t === "pppoe_native"
          ? (prev.redial_backoff_base_secs ?? null)
          : null,
    };
  }
  return { t: "ethernet" as const };
}

async function load() {
  loading.value = true;
  loadError.value = "";
  const now = Date.now();
  const [linksR, stR, diagR, foR, revR, devR, natR, dnsR] =
    await Promise.allSettled([
      get_all_wan_links(),
      get_wan_link_status(),
      get_link_diagnostics(),
      get_wan_failover(),
      list_config_revisions(),
      get_lan_devices(),
      get_static_nat_mappings_v4(),
      get_dns_summary({ start_time: now - 10 * 60 * 1000, end_time: now }),
    ]);

  if (linksR.status === "fulfilled") {
    linksOwned.value = linksR.value ?? [];
    const hit = linksOwned.value.find((l) => l.id === linkId.value) ?? null;
    link.value = hit;
    if (hit)
      set_page_object(
        t("link_settings.crumb_parent"),
        t("link_settings.crumb_current", { name: shortName(hit) }),
      );
  } else {
    loadError.value = String(
      (linksR as PromiseRejectedResult).reason?.message ?? linksR,
    );
  }
  status.value =
    stR.status === "fulfilled" ? stR.value.get(linkId.value) : undefined;
  diag.value = diagR.status === "fulfilled" ? diagR.value : null;
  fo.value = foR.status === "fulfilled" ? foR.value : null;
  revisions.value =
    revR.status === "fulfilled" ? (revR.value.revisions ?? []) : [];
  devices.value = devR.status === "fulfilled" ? (devR.value ?? []) : [];
  natRules.value = natR.status === "fulfilled" ? (natR.value ?? []) : [];
  dnsAvg.value =
    dnsR.status === "fulfilled" ? (dnsR.value.avg_duration_ms ?? null) : null;

  if (link.value) fill(link.value);
  loading.value = false;
}

function snapshotInput(f: WanFailoverSnapshot) {
  return {
    enabled: f.enabled,
    primary_link_id: f.primary_link_id,
    standby_link_ids: f.standby_link_ids ?? [],
    check_interval_secs: f.check_interval_secs,
    failure_rounds: f.failure_rounds,
    recovery_rounds: f.recovery_rounds,
    failback_hold_secs: f.failback_hold_secs,
    sticky_idle_secs: f.sticky_idle_secs,
    max_loss_pct: f.max_loss_pct,
    max_rtt_ms: f.max_rtt_ms,
    probe_host: f.probe_host,
  };
}

async function save() {
  if (!link.value || changeKeys.value.length === 0) return;
  saving.value = true;
  formError.value = "";
  try {
    if (linkDirty.value) {
      const l = link.value;
      // 线路标识：左栏链路行名用的两段，纯展示，不参与数据面。
      l.isp = draft.isp.trim();
      l.rated_mbps = draft.ratedMbps ?? 0;
      l.kind = buildKind() as any;
      l.mss = {
        enable: draft.clampSize !== null,
        clamp_size: draft.clampSize ?? undefined,
      } as any;
      l.health_check = {
        ...l.health_check,
        enable: draft.hcEnable,
        interval_secs: draft.hcInterval ?? 10,
        failure_threshold: draft.hcFailure ?? 3,
      };
      await update_wan_link(l);
    }
    if (foDirty.value && fo.value) {
      await save_wan_failover({
        ...snapshotInput(fo.value),
        standby_link_ids: draft.foStandby ? [draft.foStandby] : [],
      });
    }
    message.success(t("link_settings.save_ok"));
    await load();
  } catch (e: any) {
    formError.value = String(e?.message ?? e);
    message.error(`${t("link_settings.save_fail")}：${formError.value}`);
  } finally {
    saving.value = false;
    resetArmed.value = false;
    resetName.value = "";
  }
}

function discard() {
  if (origin.value) Object.assign(draft, origin.value);
  resetArmed.value = false;
  resetName.value = "";
}

async function probeStandby() {
  if (!fo.value) return;
  probing.value = true;
  try {
    const s = await probe_wan_failover();
    fo.value = s;
    const st = (s.links ?? []).find((l) => l.role === "standby");
    message.success(
      st?.healthy === true
        ? `${t("link_settings.fo_probe")}：${st.name} OK`
        : `${t("link_settings.fo_probe")}：${st?.name ?? "—"} ${st?.healthy === false ? "unhealthy" : "unknown"}`,
    );
  } catch (e: any) {
    message.error(String(e?.message ?? e));
  } finally {
    probing.value = false;
  }
}

function armReset() {
  resetArmed.value = true;
  resetName.value = "";
}

function applyReset() {
  if (
    !link.value ||
    resetName.value.trim() !== (link.value.name || "").trim()
  ) {
    message.error(
      t("link_settings.r4_confirm_ph", { name: link.value?.name ?? "" }),
    );
    return;
  }
  draft.clampSize = 1492;
  draft.hcEnable = false;
  draft.hcInterval = 10;
  draft.hcFailure = 3;
  resetArmed.value = false;
  resetName.value = "";
}

function revertPrev() {
  const p = prevRev.value;
  if (!p) return;
  dialog.warning({
    title: t("link_settings.s5_restore"),
    content: t("link_settings.s5_restore_ask"),
    positiveText: t("link_settings.s5_restore"),
    negativeText: t("link_settings.discard"),
    async onPositiveClick() {
      try {
        await restore_config_revision(p.id);
        message.success(t("link_settings.s5_restore_ok"));
        await load();
      } catch (e: any) {
        message.error(String(e?.message ?? e));
      }
    },
  });
}

async function exportCurrent() {
  const c = currentRev.value;
  if (!c) return;
  try {
    await download_config_revision(c);
  } catch (e: any) {
    message.error(String(e?.message ?? e));
  }
}

/* 视觉基线 f-t4：状态行、未保存提示与放弃/保存按钮在顶条，宽屏隐藏页内重复页头。 */
watch(
  () => [
    link.value?.name,
    link.value?.attach_iface_name,
    stateText.value,
    stateDot.value,
    connText.value,
    changeKeys.value.length,
    changeLabels.value,
    saving.value,
    locale.value,
  ],
  () => {
    if (!link.value) {
      clear_page_topbar();
      return;
    }
    const tone = stateDot.value;
    const dirty = changeKeys.value.length > 0;
    set_page_topbar({
      statusText: `${stateText.value} · ${t("link_settings.mini_conn", {
        d: connText.value,
      })}`,
      statusTone: tone === "g" ? "idle" : tone,
      meta: [link.value.attach_iface_name],
      metrics: [],
      note: dirty
        ? t("link_settings.dirty_n", { n: changeKeys.value.length })
        : t("link_settings.saved_none"),
      actions: [
        {
          key: "discard",
          label: t("link_settings.discard"),
          disabled: saving.value || !dirty,
          onClick: discard,
        },
        {
          key: "save",
          label: saving.value
            ? t("link_settings.saving")
            : t("link_settings.save_apply"),
          primary: true,
          disabled: !dirty || saving.value,
          loading: saving.value,
          onClick: save,
        },
      ],
      refresh: null,
    });
  },
  { immediate: true },
);

onMounted(load);
watch(linkId, () => {
  link.value = null;
  load();
});
onBeforeUnmount(() => {
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page ls-page pg-wide">
    <div class="pg-head ls-head">
      <div v-if="link" class="ls-head__mini">
        <span class="ls-state">
          <span class="ls-dot" :class="`is-${stateDot}`"></span>
          {{ stateText }}
          <span class="ls-mut"
            >· {{ t("link_settings.mini_conn", { d: connText }) }}</span
          >
        </span>
        <span class="ls-mut">{{ link.attach_iface_name }}</span>
      </div>
      <div class="save-line" :data-on="String(changeKeys.length > 0)">
        <span class="save-line__t">
          {{
            changeKeys.length
              ? t("link_settings.dirty_n", { n: changeKeys.length })
              : t("link_settings.saved_none")
          }}
          <span v-if="changeLabels" class="ls-dirty-sub"
            >· {{ changeLabels }}</span
          >
        </span>
        <n-button
          quaternary
          :disabled="saving || changeKeys.length === 0"
          @click="discard"
        >
          {{ t("link_settings.discard") }}
        </n-button>
        <n-button
          type="primary"
          :loading="saving"
          :disabled="changeKeys.length === 0"
          @click="save"
        >
          {{
            saving ? t("link_settings.saving") : t("link_settings.save_apply")
          }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      v-if="link"
      :what="t('link_settings.anchor_what')"
      :layer="t('link_settings.anchor_layer')"
      :impact="t('link_settings.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <div v-if="formError" class="ls-error">{{ formError }}</div>

    <div v-if="!link && !loading" class="ls-missing">
      <OverviewEmpty
        :title="t('link_settings.notfound_title')"
        :hint="t('link_settings.notfound_hint')"
        :label="t('link_settings.notfound_action')"
        to="/links"
      />
    </div>

    <n-spin v-else :show="loading" :description="t('common.loading')">
      <div v-if="link" class="ls-body">
        <div class="ls-left">
          <!-- 节 0 · 线路标识（左栏链路行名 WAN1 电信 1000M 的两段） -->
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s0_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s0_s") }}</span>
            </div>
            <div class="form-grid">
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.ident_isp")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input
                    v-model:value="draft.isp"
                    :maxlength="16"
                    :placeholder="t('link_settings.ident_isp_ph')"
                  />
                </div>
              </div>
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.ident_mbps")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input-number
                    v-model:value="draft.ratedMbps"
                    :min="1"
                    :max="100000"
                    :show-button="false"
                    :placeholder="'—'"
                  >
                    <template #suffix>
                      <span class="form-hint">Mbps</span>
                    </template>
                  </n-input-number>
                </div>
              </div>
            </div>
          </section>

          <!-- 节 1 · 拨号（帧 L790） -->
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s1_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s1_s") }}</span>
              <span v-if="changeKeys.length" class="ls-bh__r">{{
                changeKeys.length
              }}</span>
            </div>
            <div class="form-grid">
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.dial_kind")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-select
                    v-model:value="draft.kindT"
                    :options="[
                      {
                        label: t('link_settings.dial_kind_ethernet'),
                        value: 'ethernet',
                      },
                      {
                        label: t('link_settings.dial_kind_pppd'),
                        value: 'pppd',
                      },
                      {
                        label: t('link_settings.dial_kind_pppoe'),
                        value: 'pppoe_native',
                      },
                    ]"
                  />
                </div>
              </div>
              <div v-if="draft.kindT !== 'ethernet'" class="form-row">
                <span class="form-label">{{
                  t("link_settings.dial_account")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input v-model:value="draft.account" />
                </div>
              </div>
              <div v-if="draft.kindT !== 'ethernet'" class="form-row">
                <span class="form-label">{{
                  t("link_settings.dial_password")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input
                    v-model:value="draft.password"
                    :type="pwdShown ? 'text' : 'password'"
                    :placeholder="'••••••••'"
                  >
                    <template #suffix>
                      <button
                        type="button"
                        class="ls-link"
                        @click="pwdShown = !pwdShown"
                      >
                        {{
                          pwdShown
                            ? t("link_settings.dial_hide")
                            : t("link_settings.dial_show")
                        }}
                      </button>
                    </template>
                  </n-input>
                </div>
              </div>
              <div v-if="draft.kindT !== 'ethernet'" class="form-row">
                <span class="form-label">{{
                  t("link_settings.dial_service")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input
                    v-model:value="draft.acName"
                    :placeholder="t('link_settings.dial_service_ph')"
                  />
                </div>
              </div>
              <div v-if="draft.kindT === 'ethernet'" class="form-row is-span-2">
                <span class="form-label">{{
                  t("link_settings.dial_kind")
                }}</span>
                <div class="form-ctl is-auto">
                  <span class="form-hint">{{
                    t("link_settings.dial_no_kind")
                  }}</span>
                </div>
              </div>
            </div>
          </section>

          <!-- 节 2 · 单包与探测（帧 L812） -->
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s2_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s2_s") }}</span>
            </div>
            <div class="form-grid">
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.pkt_size")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-input-number
                    v-model:value="draft.clampSize"
                    :min="1200"
                    :max="1500"
                    :show-button="false"
                    :placeholder="'—'"
                  >
                    <template #suffix>
                      <span class="ls-ctl-hint">
                        {{
                          draft.clampSize !== null
                            ? t("link_settings.pkt_on", {
                                mtu:
                                  mtuVal ?? t("link_settings.pkt_mtu_unknown"),
                              })
                            : t("link_settings.pkt_off", {
                                mtu:
                                  mtuVal ?? t("link_settings.pkt_mtu_unknown"),
                              })
                        }}
                      </span>
                    </template>
                  </n-input-number>
                </div>
              </div>
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.probe_freq")
                }}</span>
                <div class="form-ctl is-auto ls-probe-ctl">
                  <span class="ls-probe-x">{{
                    t("link_settings.probe_every")
                  }}</span>
                  <n-input-number
                    v-model:value="draft.hcInterval"
                    :min="1"
                    :show-button="false"
                  >
                    <template #suffix>{{
                      t("link_settings.probe_unit_s")
                    }}</template>
                  </n-input-number>
                  <span class="ls-probe-x">{{
                    t("link_settings.probe_tail")
                  }}</span>
                  <n-input-number
                    v-model:value="draft.hcFailure"
                    :min="1"
                    :max="10"
                    :show-button="false"
                  >
                    <template #suffix>{{
                      t("link_settings.probe_unit_n")
                    }}</template>
                  </n-input-number>
                  <span class="ls-probe-x">{{
                    t("link_settings.probe_fail")
                  }}</span>
                </div>
              </div>
            </div>
            <div class="ls-foot-note">
              {{ t("link_settings.pkt_note", { n: draft.clampSize ?? 1492 }) }}
            </div>
          </section>

          <!-- 节 3 · 故障切换（帧 L827） -->
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s3_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s3_s") }}</span>
              <span class="ls-bh__r">{{ t("link_settings.s3_scope") }}</span>
            </div>
            <div class="form-grid">
              <div class="form-row">
                <span class="form-label">{{
                  t("link_settings.fo_standby")
                }}</span>
                <div class="form-ctl is-auto">
                  <n-select
                    v-model:value="draft.foStandby"
                    clearable
                    :disabled="!isPrimary"
                    :options="standbyOptions"
                    :placeholder="t('link_settings.fo_standby_none')"
                  />
                </div>
              </div>
              <div class="form-row">
                <span class="form-label">{{ t("link_settings.fo_wait") }}</span>
                <div class="form-ctl is-auto">
                  <span class="form-val">
                    {{
                      foWaitSecs === null
                        ? "—"
                        : t("link_settings.fo_wait_val", {
                            n: foWaitSecs,
                            i: fo?.check_interval_secs ?? 0,
                            f: fo?.failure_rounds ?? 0,
                          })
                    }}
                  </span>
                </div>
              </div>
              <div class="form-row">
                <span class="form-label">{{ t("link_settings.fo_back") }}</span>
                <div class="form-ctl is-auto">
                  <span class="form-val">
                    {{
                      fo
                        ? t("link_settings.fo_back_val", {
                            r: fo.recovery_rounds,
                            s: fo.failback_hold_secs,
                          })
                        : "—"
                    }}
                  </span>
                </div>
              </div>
              <div class="form-row">
                <span class="form-label">{{ t("link_settings.fo_pre") }}</span>
                <div class="form-ctl is-auto ls-probe-ctl">
                  <span class="form-val is-warn">{{
                    t("link_settings.fo_pre_off")
                  }}</span>
                  <n-button
                    size="tiny"
                    secondary
                    :loading="probing"
                    :disabled="!fo"
                    @click="probeStandby"
                  >
                    {{
                      probing
                        ? t("link_settings.fo_probing")
                        : t("link_settings.fo_probe")
                    }}
                  </n-button>
                </div>
              </div>
            </div>
            <div v-if="fo && !fo.enabled" class="ls-foot-note">
              {{ t("link_settings.fo_disabled") }}
            </div>
            <div v-else-if="fo && !isPrimary" class="ls-foot-note">
              {{ t("link_settings.fo_not_primary") }}
            </div>
          </section>

          <!-- 节 4 · 生效范围（帧 L849） -->
          <section class="ls-brick ls-brick--grow">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s4_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s4_s") }}</span>
            </div>
            <div class="ls-s4">
              <div class="ls-s4__main">
                <div class="ls-lines">
                  <div>
                    · {{ t("link_settings.s4_l1", { n: onlineCount }) }}
                  </div>
                  <div>· {{ t("link_settings.s4_l2", { n: fwCount }) }}</div>
                  <div>· {{ t("link_settings.s4_l3") }}</div>
                  <div class="ls-dim">· {{ t("link_settings.s4_l4") }}</div>
                </div>
                <div class="ls-tblh ls-tblh--r8">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_th_face")
                  }}</span>
                  <span class="ls-c-120 is-right">{{
                    t("link_settings.s4_th_n")
                  }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_th_how")
                  }}</span>
                  <span class="ls-c-flex">{{
                    t("link_settings.s4_th_when")
                  }}</span>
                </div>
                <div class="ls-trow ls-trow--72">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_r_wired", { iface: attach })
                  }}</span>
                  <span class="ls-c-120 is-right">{{ wiredCount }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_v_break")
                  }}</span>
                  <span class="ls-c-flex ls-dim">{{
                    t("link_settings.s4_t_work")
                  }}</span>
                </div>
                <div class="ls-trow ls-trow--72">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_r_wifi", { iface: "wlan0" })
                  }}</span>
                  <span class="ls-c-120 is-right">{{ wifiCount }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_v_reconnect")
                  }}</span>
                  <span class="ls-c-flex ls-dim">{{
                    t("link_settings.s4_t_none")
                  }}</span>
                </div>
                <div class="ls-trow ls-trow--72">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_r_unknown")
                  }}</span>
                  <span class="ls-c-120 is-right">{{ unknownCount }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_v_unknown")
                  }}</span>
                  <span class="ls-c-flex ls-dim">{{
                    t("link_settings.s4_t_unknown")
                  }}</span>
                </div>
                <div class="ls-trow ls-trow--72">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_r_remote")
                  }}</span>
                  <span class="ls-c-120 is-right">{{
                    t("link_detail.unknown")
                  }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_v_remote")
                  }}</span>
                  <span class="ls-c-flex ls-dim">{{
                    t("link_settings.s4_t_remote")
                  }}</span>
                </div>
                <div class="ls-trow ls-trow--72">
                  <span class="ls-c-250">{{
                    t("link_settings.s4_r_container")
                  }}</span>
                  <span class="ls-c-120 is-right">{{
                    t("link_detail.unknown")
                  }}</span>
                  <span class="ls-c-160">{{
                    t("link_settings.s4_v_container")
                  }}</span>
                  <span class="ls-c-flex ls-dim">{{
                    t("link_settings.s4_t_none")
                  }}</span>
                </div>
                <div class="ls-foot-note">{{ t("link_settings.s4_why") }}</div>
              </div>
              <div class="ls-note">
                <b>{{ t("link_settings.s4_note_b") }}</b>{{
                  t("link_settings.s4_note")
                }}
              </div>
            </div>
          </section>

          <!-- 节 5 · 回滚与备份（帧 L875） -->
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.s5_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.s5_s") }}</span>
              <span class="ls-bh__r">{{
                revisionsSorted.length
                  ? t("link_settings.s5_count", { n: revisionsSorted.length })
                  : t("link_settings.s5_count_none")
              }}</span>
            </div>
            <div class="ls-tblh ls-tblh--r8">
              <span class="ls-c-150">{{ t("link_settings.s5_th_ver") }}</span>
              <span class="ls-c-180">{{ t("link_settings.s5_th_at") }}</span>
              <span class="ls-c-220">{{ t("link_settings.s5_th_what") }}</span>
              <span class="ls-c-flex">{{ t("link_settings.s5_th_cost") }}</span>
            </div>
            <div class="ls-trow ls-trow--42">
              <span class="ls-c-150">{{ t("link_settings.s5_cur") }}</span>
              <span class="ls-c-180">{{ t("link_settings.s5_this") }}</span>
              <span class="ls-c-220">
                {{
                  draft.clampSize !== null
                    ? `${t("link_settings.pkt_size")} ${draft.clampSize}`
                    : t("link_settings.s5_loaded")
                }}
              </span>
              <span class="ls-c-flex ls-dim">—</span>
            </div>
            <div class="ls-trow ls-trow--42">
              <span class="ls-c-150">{{ t("link_settings.s5_prev") }}</span>
              <span class="ls-c-180">{{
                prevRev ? fmtAt(prevRev.created_at) : "—"
              }}</span>
              <span class="ls-c-220 ls-ell">{{
                prevRev
                  ? prevRev.reason || prevRev.version
                  : t("link_settings.s5_no_prev")
              }}</span>
              <span class="ls-c-flex ls-dim">{{ prevRev ? "—" : "—" }}</span>
            </div>
            <div class="ls-trow ls-trow--42">
              <span class="ls-c-150">{{ t("link_settings.s5_prev2") }}</span>
              <span class="ls-c-180">{{
                olderRev ? fmtAt(olderRev.created_at) : "—"
              }}</span>
              <span class="ls-c-220 ls-ell">{{
                olderRev
                  ? olderRev.reason || olderRev.version
                  : t("link_settings.s5_no_prev")
              }}</span>
              <span class="ls-c-flex ls-dim">—</span>
            </div>
            <div class="ls-s5-act">
              <button
                type="button"
                class="ls-btn"
                :disabled="!prevRev"
                @click="revertPrev"
              >
                {{ t("link_settings.s5_restore") }}
              </button>
              <button
                type="button"
                class="ls-btn"
                :disabled="!currentRev"
                @click="exportCurrent"
              >
                {{ t("link_settings.s5_export") }}
              </button>
              <span class="ls-grow"></span>
              <span class="ls-dim ls-11">{{ t("link_settings.s5_foot") }}</span>
            </div>
          </section>
        </div>

        <!-- 右 560（帧 L893） -->
        <div class="ls-right">
          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.r1_t") }}</span>
              <span class="ls-bh__s">{{
                t("link_settings.r1_s", { n: 5 })
              }}</span>
            </div>
            <div class="ls-steps">
              <div>1 {{ t("link_settings.r1_1") }}</div>
              <div>2 {{ t("link_settings.r1_2") }}</div>
              <div>3 {{ t("link_settings.r1_3") }}</div>
              <div>4 {{ t("link_settings.r1_4") }}</div>
              <div>5 {{ t("link_settings.r1_5") }}</div>
            </div>
          </section>

          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.r2_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.r2_s") }}</span>
              <button
                type="button"
                class="ls-bh__r"
                @click="router.push({ name: 'routes.config' })"
              >
                {{ t("link_settings.r2_all") }}
              </button>
            </div>
            <div
              v-if="revisionsSorted.length === 0"
              class="ls-empty ls-steps ls-dim"
            >
              {{ t("link_settings.r2_empty") }}
              <router-link class="list-act" :to="{ name: 'routes.config' }">
                {{ t("link_settings.r2_empty_action") }}
              </router-link>
            </div>
            <div v-else class="ls-steps">
              <div v-for="r in revisionsSorted.slice(0, 4)" :key="r.id">
                {{
                  t("link_settings.r2_row", {
                    at: fmtAt(r.created_at),
                    reason: r.reason || r.version,
                  })
                }}
              </div>
            </div>
          </section>

          <section class="ls-brick">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.r3_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.r3_s") }}</span>
            </div>
            <div class="ls-cells">
              <div class="ls-cell">
                <span class="ls-cell__ic">PI</span>
                <span class="ls-cell__nm">{{
                  t("link_settings.r3_ping")
                }}</span>
                <span class="ls-cell__v">{{
                  diagPing === null
                    ? t("link_settings.r3_no_probe")
                    : `${diagPing.toFixed(1)}ms`
                }}</span>
              </div>
              <div class="ls-cell">
                <span class="ls-cell__ic">MT</span>
                <span class="ls-cell__nm">{{ t("link_settings.r3_mtu") }}</span>
                <span class="ls-cell__v">{{ mtuVal ?? "—" }}</span>
              </div>
              <div class="ls-cell">
                <span class="ls-cell__ic">DN</span>
                <span class="ls-cell__nm">{{ t("link_settings.r3_dns") }}</span>
                <span class="ls-cell__v">{{
                  diagDns === null ? "—" : `${Math.round(diagDns)}ms`
                }}</span>
              </div>
              <div class="ls-cell">
                <span class="ls-cell__ic">TR</span>
                <span class="ls-cell__nm">{{
                  t("link_settings.r3_trace")
                }}</span>
                <span class="ls-cell__v">{{ t("link_settings.r3_na") }}</span>
              </div>
            </div>
          </section>

          <section class="ls-brick ls-brick--grow">
            <div class="ls-bh">
              <span class="ls-bh__t">{{ t("link_settings.r4_t") }}</span>
              <span class="ls-bh__s">{{ t("link_settings.r4_s") }}</span>
            </div>
            <div class="ls-danger">
              <div class="ls-danger__row">
                <span class="ls-grow">{{ t("link_settings.r4_reset") }}</span>
                <button type="button" class="ls-btn" @click="armReset">
                  {{ t("link_settings.r4_reset_btn") }}
                </button>
              </div>
              <div v-if="resetArmed" class="ls-danger__confirm">
                <n-input
                  v-model:value="resetName"
                  size="small"
                  :placeholder="
                    t('link_settings.r4_confirm_ph', { name: link.name })
                  "
                />
                <n-button size="small" type="primary" @click="applyReset">{{
                  t("link_settings.r4_reset_btn")
                }}</n-button>
              </div>
              <div class="ls-danger__row">
                <span class="ls-grow">{{ t("link_settings.r4_cut") }}</span>
                <button type="button" class="ls-btn ls-btn--d" disabled>
                  {{ t("link_settings.r4_cut_btn") }}
                </button>
              </div>
              <div class="ls-dim ls-11">
                {{ t("link_settings.r4_cut_off") }}
              </div>

              <div class="ls-psec">{{ t("link_settings.r4_who") }}</div>
              <div class="ls-cells ls-cells--3">
                <div class="ls-cell">
                  <span class="ls-cell__ic">DV</span>
                  <span class="ls-cell__nm">{{
                    t("link_settings.r4_who_dev")
                  }}</span>
                  <span class="ls-cell__v">{{ onlineCount }}</span>
                </div>
                <div class="ls-cell">
                  <span class="ls-cell__ic">PF</span>
                  <span class="ls-cell__nm">{{
                    t("link_settings.r4_who_fw")
                  }}</span>
                  <span class="ls-cell__v">{{ fwCount }}</span>
                </div>
                <div class="ls-cell">
                  <span class="ls-cell__ic">RL</span>
                  <span class="ls-cell__nm">{{
                    t("link_settings.r4_who_rule")
                  }}</span>
                  <span class="ls-cell__v">—</span>
                </div>
              </div>
              <div class="ls-impacts">
                <div>
                  · {{ t("link_settings.r4_imp_dev", { n: onlineCount }) }}
                </div>
                <div>· {{ t("link_settings.r4_imp_fw", { n: fwCount }) }}</div>
                <div>· {{ t("link_settings.r4_imp_rule") }}</div>
                <div>· {{ t("link_settings.r4_imp_remote") }}</div>
              </div>
              <div class="ls-grow"></div>
              <div class="ls-psec">{{ t("link_settings.r4_confirm") }}</div>
              <div class="ls-11 ls-dim">
                {{ t("link_settings.r4_confirm_body", { name: link.name }) }}
              </div>
              <div class="ls-psec">{{ t("link_settings.r4_recent") }}</div>
              <div class="ls-empty ls-11 ls-dim">
                {{ t("link_settings.r4_recent_empty") }}
                <router-link class="list-act" :to="{ name: 'routes.config' }">
                  {{ t("link_settings.r4_recent_action") }}
                </router-link>
              </div>
              <div class="ls-danger__foot">
                {{ t("link_settings.r4_foot") }}
              </div>
            </div>
          </section>
        </div>
      </div>
    </n-spin>

    <div v-if="loadError" class="ls-alert">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="load()">
        {{ t("common.retry") }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.ls-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 100%;
  /* 设置页内容高于视口（5 节 + 右 560 栏），按概览页同一口径让本页自滚；
     父壳 .main-body 是 overflow:hidden，不加这一行第 5 节会被裁掉看不见。 */
  overflow-y: auto;
  overflow-x: hidden;
}

.ls-head {
  align-items: center;
}

.ls-head__mini {
  display: flex;
  align-items: center;
  gap: 12px;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
  min-width: 0;
}

.ls-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.ls-mut {
  color: var(--v0-faint, #98a1ad);
}

.ls-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 999px;
  background: var(--v0-faint, #98a1ad);
}

.ls-dot.is-ok {
  background: #16a34a;
}
.ls-dot.is-warn {
  background: #f59e0b;
}
.ls-dot.is-bad {
  background: #ef4444;
}
.ls-dot.is-g {
  background: #98a1ad;
}

.ls-dirty-sub {
  color: var(--v0-faint, #98a1ad);
  margin-left: 4px;
}

.ls-missing {
  margin: 40px auto;
  max-width: 560px;
}

.ls-body {
  display: flex;
  gap: 12px;
  flex: 1 1 auto;
  min-height: 0;
}

.ls-left {
  flex: 1 1 auto;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
  overflow: visible;
}

.ls-right {
  flex: 0 0 560px;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

/* 砖：帧 `v0.css` `.brick`（圆角 16 / 内距 14×20） */
.ls-brick {
  display: flex;
  flex-direction: column;
  min-width: 0;
  background: var(--v0-panel, #ffffff);
  border-radius: 16px;
  border: 1px solid var(--v0-line, #e2e7ee);
  padding: 14px 20px;
  overflow: hidden;
}

.ls-brick--grow {
  flex: 1 1 auto;
  min-height: 0;
}

.ls-bh {
  display: flex;
  align-items: baseline;
  gap: 9px;
  margin-bottom: 8px;
}

.ls-bh__t {
  font-size: 15px;
  font-weight: 650;
  color: #222b36;
}

.ls-bh__s {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.ls-bh__r {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--v0-acc, #2563eb);
  background: none;
  border: 0;
  padding: 0;
  cursor: pointer;
  white-space: nowrap;
}

.ls-link {
  background: none;
  border: 0;
  padding: 0;
  font-size: 11.5px;
  color: var(--v0-acc, #2563eb);
  cursor: pointer;
}

.ls-foot-note {
  font-size: 11px;
  line-height: 1.6;
  color: var(--v0-faint, #98a1ad);
  padding-top: 9px;
}

.ls-error {
  font-size: 12px;
  line-height: 1.6;
  color: var(--v0-bad, #b91c1c);
  background: #fdf0f0;
  border: 1px solid #f3d1d1;
  border-radius: 10px;
  padding: 9px 12px;
}

.ls-ctl-hint {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}

.ls-probe-ctl {
  display: flex;
  align-items: center;
  gap: 8px;
}

/* v0-form.css 的 `.form-ctl.is-auto > *{flex:1 1 auto}`（L55）与 `.form-ctl > *{width:100%}`
   （L59）两条一起把子项拉成等分（实测五项各 666 宽、只露第一项）；width 与 flex 都要压。 */
.ls-probe-ctl > * {
  flex: 0 0 auto !important;
  width: auto !important;
}

.ls-probe-ctl :deep(.n-input-number) {
  width: 84px !important;
  flex: 0 0 84px !important;
}

.ls-probe-x {
  font-size: 11.5px;
  color: var(--v0-mut, #6a7480);
  white-space: nowrap;
}

.is-warn {
  color: var(--v0-warn, #b45309);
}

.ls-11 {
  font-size: 11.5px;
  line-height: 1.8;
}

.ls-dim {
  color: var(--v0-faint, #98a1ad);
}

.ls-ell {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.ls-grow {
  flex: 1 1 auto;
}

.ls-s4 {
  display: flex;
  gap: 20px;
  flex: 1 1 auto;
  min-height: 0;
}

.ls-s4__main {
  flex: 1 1 auto;
  min-width: 0;
  width: 100%;
  display: flex;
  flex-direction: column;
}

.ls-lines {
  font-size: 12.5px;
  line-height: 1.8;
  color: #4a545f;
}

.ls-note {
  flex: 0 0 420px;
  align-self: flex-start;
  background: var(--v0-note, #fdf6ee);
  border-radius: 10px;
  padding: 11px 12px;
  font-size: 11.5px;
  line-height: 1.6;
  color: #4a545f;
}

.ls-note b {
  color: var(--v0-warn, #b45309);
  font-size: 12px;
}

/* 表：帧 `.tblh` 34 / `.trow` 72·42 / 单元格内距 12 */
.ls-tblh {
  width: 100%;
  display: flex;
  align-items: center;
  height: 34px;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  background: var(--v0-line2, #f1f4f8);
  padding: 0;
}

.ls-tblh--r8 {
  border-radius: 8px 8px 0 0;
  margin-top: 10px;
}

.ls-trow {
  width: 100%;
  display: flex;
  align-items: center;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  font-size: 12.5px;
}

.ls-trow--72 {
  height: 72px;
}
.ls-trow--42 {
  height: 42px;
}

.ls-tblh span,
.ls-trow span {
  padding: 0 12px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  flex: 0 0 auto;
}

.ls-c-250 {
  width: 250px;
}
.ls-c-150 {
  width: 150px;
}
.ls-c-180 {
  width: 180px;
}
.ls-c-220 {
  width: 220px;
}
.ls-c-120 {
  width: 120px;
}
.ls-c-160 {
  width: 160px;
}
.ls-c-flex {
  flex: 1 1 auto;
  min-width: 0;
}
.is-right {
  text-align: right;
}

.ls-s5-act {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 10px;
}

/* 帧 `.btn`：38 高、白底、1px 线、8 圆角、12.5 字。naive 的 secondary 会带底色调，
   两枚按钮在机侧一深一浅，与帧的白底并列不符，所以本处用原生 button 自绘。 */
.ls-btn {
  height: 38px;
  padding: 0 14px;
  font-size: 12.5px;
  color: var(--v0-txt, #161b23);
  background: #fff;
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: 8px;
  cursor: pointer;
  font-family: inherit;
}

.ls-btn:hover:not(:disabled) {
  border-color: var(--v0-acc, #2563eb);
  color: var(--v0-acc, #2563eb);
}

.ls-btn:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
}

/* 帧 `.btn.d`：危险动作红字红线，禁用时灰掉（本批后端无强制切换动作，恒禁用）。 */
.ls-btn--d {
  color: var(--v0-bad, #b91c1c);
  border-color: #f0c9c9;
}

.ls-btn--d:disabled {
  color: var(--v0-faint, #98a1ad);
  border-color: var(--v0-line, #e2e7ee);
}

.ls-steps {
  font-size: 12px;
  line-height: 1.9;
  color: #4a545f;
}

.ls-cells {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}

.ls-cells--3 {
  grid-template-columns: 1fr 1fr 1fr;
  margin-top: 8px;
}

.ls-cell {
  display: flex;
  align-items: center;
  gap: 9px;
  background: var(--v0-line2, #f1f4f8);
  border-radius: 10px;
  padding: 8px 10px;
  font-size: 12px;
  min-width: 0;
}

.ls-cell__ic {
  width: 22px;
  height: 22px;
  border-radius: 5px;
  background: #fff;
  font-size: 10px;
  color: #5c6675;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 600;
  flex: 0 0 22px;
}

.ls-cell__nm {
  flex: 1 1 auto;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  color: var(--v0-mut, #6a7480);
}

.ls-cell__v {
  font-size: 11px;
  color: var(--v0-mut, #6a7480);
  white-space: nowrap;
}

.ls-danger {
  display: flex;
  flex-direction: column;
  gap: 9px;
  flex: 1 1 auto;
  min-height: 0;
}

.ls-danger__row {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 12px;
  color: #4a545f;
}

.ls-danger__confirm {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ls-danger__foot {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  line-height: 1.7;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  padding-top: 9px;
  margin-top: 9px;
}

.ls-psec {
  font-size: 10.5px;
  color: var(--v0-faint, #98a1ad);
  letter-spacing: 0.04em;
  margin-top: 10px;
}

.ls-impacts {
  font-size: 11.5px;
  line-height: 1.9;
  color: #4a545f;
  margin-top: 8px;
}

.ls-alert {
  font-size: 12px;
  color: var(--v0-bad, #b91c1c);
}

/* 窄档 <1520：右列会压掉左列表单的说明位，两列叠起来。
 * 1440 档内容宽 1152，560 右列只剩 580 给两列表单（每列 278），说明被裁成省略。 */
@media (max-width: 1520px) {
  .ls-body {
    flex-direction: column;
    overflow: visible;
  }

  .ls-right {
    flex: 0 0 auto;
    width: 100%;
  }

  .ls-s4 {
    flex-direction: column;
  }

  .ls-note {
    flex: 0 0 auto;
    align-self: stretch;
    max-width: 420px;
  }

  /* 窄档（<1520）没有对应帧，按 T4 标准件的 300 控件宽；宽档才是帧里的 flex:1 撑满列。 */
  .ls-page .form-ctl.is-auto {
    flex: 0 1 300px !important;
  }
}
</style>
