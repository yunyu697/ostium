<script lang="ts" setup>
import type {
  ApiLanIPv6ServiceConfigV2 as LanIPv6ServiceConfigV2,
  IPV6PDPrefixStatus,
  RouteStatusView,
  RuntimeIpAddress,
} from "@landscape-router/types/api/schemas";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";

import { get_all_lan_ipv6_configs } from "@/api/services/lan_ipv6";
import { get_all_ipv6pd_prefix_status } from "@/api/services/ipv6pd";
import { get_runtime_ip_addresses } from "@/api/services/ip_config";
import { get_route_status } from "@/api/route/status";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import PageFresh from "@/components/layout/PageFresh.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { is_test_iface, type NetDev } from "@/lib/network/dev";
import { link_label } from "@/lib/wan/wan_link";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useWanLinkStore } from "@/stores/wan_link";

const { t } = useI18n();
const router = useRouter();
const store = useIfaceNodeStore();
const wanStore = useWanLinkStore();

const loading = ref(false);
const error = ref("");
const now = ref(Date.now());
const pdMap = ref<Map<string, IPV6PDPrefixStatus>>(new Map());
const lanConfigs = ref<Map<string, LanIPv6ServiceConfigV2>>(new Map());
const runtime = ref<Map<string, RuntimeIpAddress[]>>(new Map());
const routeStatus = ref<RouteStatusView>({
  ipv4_wan: [],
  ipv6_wan: [],
  ipv4_lan: [],
  ipv6_lan: [],
});

type IfaceState = "connected" | "running" | "degraded" | "down" | "unknown";

interface V6Row {
  name: string;
  sub: string;
  addresses: string[];
  source: string;
  ra: string;
  state: IfaceState;
  state_text: string;
  tone: string;
  ops: "iface" | "apps";
  ops_text: string;
  rank: number;
}

function isLinkLocal(address: string): boolean {
  return address.toLowerCase().startsWith("fe80:");
}

function isIpv6(address: string): boolean {
  return address.includes(":");
}

function isGlobalV6(entry: RuntimeIpAddress): boolean {
  return isIpv6(entry.address) && !isLinkLocal(entry.address);
}

function addressText(entry: RuntimeIpAddress): string {
  return `${entry.address}/${entry.prefix_length}`;
}

function v6AddressesFor(name: string): RuntimeIpAddress[] {
  return (runtime.value.get(name) ?? []).filter((each) => isIpv6(each.address));
}

function isApp(dev: NetDev): boolean {
  return store.app_wiring_by_iface.has(dev.name);
}

function sublineFor(dev: NetDev): string {
  if (is_test_iface(dev.name)) return t("common.test_port");
  if (isApp(dev)) return t("ipv6_status.sub_app");
  if (dev.dev_kind === "bridge") return t("ipv6_status.sub_lan");
  if (dev.controller_name) {
    return t("ipv6_status.sub_member");
  }
  if (dev.zone_type === "wan") return t("ipv6_status.sub_wan");
  if (dev.dev_kind === "veth") return t("ipv6_status.sub_veth");
  if (dev.dev_kind === "tun") return t("ipv6_status.sub_tun");
  return t("ipv6_status.sub_eth");
}

function stateFor(dev: NetDev): IfaceState {
  if (isApp(dev)) {
    const wiring = store.app_wiring_by_iface.get(dev.name);
    if (wiring?.state === "active") return "running";
    if (wiring?.state === "degraded") return "degraded";
    return "unknown";
  }
  if (dev.dev_status.t === "up" && dev.carrier) return "connected";
  if (dev.dev_status.t === "down") return "down";
  return "unknown";
}

/* 状态只承担状态：默认色 = 正常（已连接 / 运行中），琥珀 = 降级，红 = 断开，灰 = 未知。
 * 与 .list-st 的三档一一对应，不再另造一套色点。 */
function toneFor(state: IfaceState): string {
  if (state === "degraded") return "is-warn";
  if (state === "down") return "is-bad";
  if (state === "unknown") return "is-off";
  return "";
}

/* 来源列只说「这些地址是谁给的」。测试口在副行已经写了「测试口」，这里再写一次
 * 同一行里会连读成两遍；一个地址都没有的接口写「链路本地」也是假话——它没有地址。 */
function sourceFor(dev: NetDev, entries: RuntimeIpAddress[]): string {
  if (is_test_iface(dev.name)) return t("ipv6_status.dash");
  if (isApp(dev)) return t("ipv6_status.source_app");
  if (dev.dev_kind === "veth") return t("ipv6_status.source_veth");
  if (dev.controller_name) {
    return t("ipv6_status.source_member", { iface: dev.controller_name });
  }
  const global = entries.filter(isGlobalV6);
  if (global.length > 0) {
    return global.some((each) => each.is_permanent)
      ? t("ipv6_status.source_static")
      : t("ipv6_status.source_dynamic");
  }
  if (entries.length > 0) return t("ipv6_status.source_link");
  return t("ipv6_status.source_none");
}

function lanConfigFor(name: string): LanIPv6ServiceConfigV2 | undefined {
  return lanConfigs.value.get(name);
}

function lanRaText(): string {
  const config = lanConfigFor("br-lan");
  if (config) {
    const interval = config.config.ad_interval;
    const na = config.config.ra_flag.managed_address_config
      ? t("ipv6_status.ra_on")
      : t("ipv6_status.ra_na_off");
    if (interval !== undefined) {
      return t("ipv6_status.ra_format", { interval, na });
    }
    return `NA ${na}`;
  }
  return t("ipv6_status.ra_off");
}

function raFor(dev: NetDev): string {
  if (isApp(dev)) return t("ipv6_status.ra_app");
  if (dev.controller_name) {
    return t("ipv6_status.ra_follow", { iface: dev.controller_name });
  }
  if (dev.dev_kind === "bridge") return lanRaText();
  return t("ipv6_status.dash");
}

function rankFor(dev: NetDev): number {
  if (dev.name === "ens18" || dev.zone_type === "wan") return 0;
  if (dev.dev_kind === "bridge") return 1;
  if (dev.controller_name) return 2;
  if (isApp(dev)) return 3;
  if (dev.dev_kind === "veth") return 4;
  return 5;
}

function stateLabel(state: IfaceState): string {
  return t(`ipv6_status.state_${state}`);
}

const iface_rows = computed<V6Row[]>(() => {
  return store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => {
      const entries = v6AddressesFor(dev.name);
      const state = stateFor(dev);
      return {
        name: dev.name,
        sub: sublineFor(dev),
        addresses: entries
          .slice()
          .sort(
            (a, b) =>
              Number(isLinkLocal(a.address)) - Number(isLinkLocal(b.address)),
          )
          .map(addressText),
        source: sourceFor(dev, entries),
        ra: raFor(dev),
        state,
        state_text: stateLabel(state),
        tone: toneFor(state),
        ops: isApp(dev) ? "apps" : "iface",
        ops_text: isApp(dev)
          ? t("ipv6_status.action_apps")
          : t("ipv6_status.action_iface"),
        rank: rankFor(dev),
      } satisfies V6Row;
    })
    .sort((a, b) => {
      if (a.rank !== b.rank) return a.rank - b.rank;
      return a.name.localeCompare(b.name, undefined, { numeric: true });
    });
});

const ifaceNames = computed(() => iface_rows.value.map((row) => row.name));

const globalIfaces = computed(() =>
  iface_rows.value
    .filter((row) => (runtime.value.get(row.name) ?? []).some(isGlobalV6))
    .map((row) => row.name),
);

const brLanGlobal = computed(() =>
  (runtime.value.get("br-lan") ?? []).filter(isGlobalV6),
);
const lanService = computed(() => lanConfigFor("br-lan"));
const lanEnabled = computed(() => lanService.value?.enable === true);

/* 时间统一落「月-日 时:分」：前缀续期是以小时计的，秒级精度在这页只增加宽度。
 * 取不到值（0 / NaN）一律落「—」，不拿 1970 或空串冒充读数。 */
function time_text(ms: number): string {
  if (!ms || Number.isNaN(ms)) return t("ipv6_status.dash");
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return t("ipv6_status.dash");
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getMonth() + 1}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const pd_rows = computed(() =>
  Array.from(pdMap.value.entries())
    .map(([key, status]) => {
      const prefix = status.actual_prefix;
      const expires_at = prefix.last_update_time + prefix.valid_lifetime * 1000;
      return {
        key,
        label: link_label(wanStore.links, key) || key,
        has_prefix: Boolean(prefix.prefix_ip),
        prefix: `${prefix.prefix_ip}/${prefix.prefix_len}`,
        len_text: t("ipv6_status.pd_len_text", {
          actual: prefix.prefix_len,
          expected: status.expected_pd_len,
        }),
        len_chip: status.meets_expected_pd_len
          ? t("ipv6_status.pd_len_ok")
          : t("ipv6_status.pd_len_short"),
        len_tone: status.meets_expected_pd_len ? "" : "is-warn",
        remain: Math.max(0, Math.round((expires_at - now.value) / 1000)),
        valid: prefix.valid_lifetime,
        preferred: prefix.preferred_lifetime,
        updated_text: time_text(prefix.last_update_time),
        expired: expires_at <= now.value,
      };
    })
    .filter((row) => row.has_prefix)
    .sort((a, b) => a.label.localeCompare(b.label)),
);

const pdCount = computed(() => pd_rows.value.length);

const iface_cols = computed<ListColumn[]>(() => [
  { key: "iface", label: t("ipv6_status.col_iface"), w: "minmax(0, 1.1fr)" },
  {
    key: "addr",
    label: t("ipv6_status.col_address"),
    w: "minmax(0, 2fr)",
  },
  { key: "source", label: t("ipv6_status.col_source"), w: "minmax(0, 1fr)" },
  { key: "ra", label: t("ipv6_status.col_ra"), w: "minmax(0, 1.1fr)" },
  { key: "state", label: t("ipv6_status.col_state"), w: "104px" },
  {
    key: "ops",
    label: t("ipv6_status.col_ops"),
    w: "104px",
    align: "right",
  },
]);

const pd_cols = computed<ListColumn[]>(() => [
  { key: "link", label: t("ipv6_status.col_link"), w: "minmax(0, 1fr)" },
  {
    key: "prefix",
    label: t("ipv6_status.col_prefix"),
    w: "minmax(0, 1.6fr)",
  },
  { key: "len", label: t("ipv6_status.col_len"), w: "minmax(0, 1.3fr)" },
  { key: "valid", label: t("ipv6_status.col_valid"), w: "minmax(0, 1.1fr)" },
  {
    key: "updated",
    label: t("ipv6_status.col_updated"),
    w: "128px",
    align: "right",
  },
]);

/* 页内读数条只有「键 + 值」一行（44 高）：平台层对 `.pg-stats > .pg-stat .f` 是
 * `display:none`，第二行的脚注在这类页面上永远看不见，写了等于没写。
 * 需要交代的分母/分配比走 `.v` 里的单位位 `.u`（同 44 高，能装下）。 */
const now_items = computed(() => [
  {
    k: t("ipv6_status.stat_pd"),
    v:
      pdCount.value > 0 ? String(pdCount.value) : t("ipv6_status.stat_pd_none"),
    cls: pdCount.value > 0 ? "" : "is-text",
    u: "",
  },
  {
    k: t("ipv6_status.stat_global"),
    v: String(globalIfaces.value.length),
    cls: "",
    u: t("ipv6_status.stat_global_unit", { total: iface_rows.value.length }),
  },
  {
    k: t("ipv6_status.stat_lan"),
    v: lanEnabled.value
      ? t("ipv6_status.stat_lan_on")
      : t("ipv6_status.stat_lan_off"),
    cls: "is-text",
    u: "",
  },
  {
    k: t("ipv6_status.stat_routes"),
    v: `${routeStatus.value.ipv6_wan.length} / ${routeStatus.value.ipv6_lan.length}`,
    cls: "",
    u: "",
  },
]);

const lede_text = computed(() =>
  t("ipv6_status.lede_now", {
    pd: pdCount.value,
    g: globalIfaces.value.length,
    total: iface_rows.value.length,
    lan: lanEnabled.value
      ? t("ipv6_status.stat_lan_on")
      : t("ipv6_status.stat_lan_off"),
  }),
);

const lanPrefixText = computed(() => {
  const first = brLanGlobal.value[0];
  return first ? addressText(first) : t("ipv6_status.lan_unset");
});

const lan_fields = computed(() => {
  const config = lanService.value;
  const interval = config?.config.ad_interval;
  const na = config
    ? config.config.ra_flag.managed_address_config
      ? t("ipv6_status.ra_on")
      : t("ipv6_status.ra_na_off")
    : t("ipv6_status.dash");
  const groups = config?.config.prefix_groups?.length;
  return [
    { k: t("ipv6_status.lan_iface"), v: "br-lan", mono: true },
    { k: t("ipv6_status.lan_prefix"), v: lanPrefixText.value, mono: true },
    {
      k: t("ipv6_status.lan_ra"),
      v: interval !== undefined ? `${interval}s` : t("ipv6_status.dash"),
      mono: false,
    },
    { k: t("ipv6_status.lan_na"), v: na, mono: false },
    {
      k: t("ipv6_status.lan_groups"),
      v:
        groups !== undefined
          ? t("ipv6_status.group_count", { count: groups })
          : t("ipv6_status.dash"),
      mono: false,
    },
  ];
});

function openOps(row: V6Row) {
  if (row.ops === "apps") {
    router.push("/apps/manage");
    return;
  }
  router.push({ path: "/net-settings", query: { iface: row.name } });
}

function goTopology() {
  router.push("/topology");
}

function goLanSettings() {
  router.push({ path: "/net-settings", query: { iface: "br-lan" } });
}

async function loadRuntime() {
  const names = ifaceNames.value;
  if (names.length === 0) return;
  const values = await Promise.all(
    names.map(async (name) => {
      try {
        const entries = await get_runtime_ip_addresses(name);
        return [name, entries] as const;
      } catch {
        return [name, [] as RuntimeIpAddress[]] as const;
      }
    }),
  );
  runtime.value = new Map(values);
  now.value = Date.now();
}

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    const [, pd, lan, route] = await Promise.all([
      store.UPDATE_INFO(),
      get_all_ipv6pd_prefix_status(),
      get_all_lan_ipv6_configs().catch(() => [] as LanIPv6ServiceConfigV2[]),
      get_route_status(),
      /* 链路名只用来给「链路」列一个好读的标签。wan_link store 取不到链路时，
       * 这页的读数、接口表、前缀表都不该跟着一起变成空页——失败就退回用接口名。 */
      wanStore.UPDATE_INFO().catch(() => undefined),
    ]);
    pdMap.value = pd;
    lanConfigs.value = new Map(lan.map((each) => [each.iface_name, each]));
    routeStatus.value = route;

    const devices = store.visible_net_devs.filter(
      (dev) => dev.dev_type?.toLowerCase() !== "loopback",
    );
    if (devices.length === 0) {
      await nextTick();
    }
    await loadRuntime();
    now.value = Date.now();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

let timer: number | null = null;
watch(ifaceNames, (names, prev) => {
  if (names.join("|") !== (prev ?? []).join("|")) {
    void loadRuntime();
  }
});
onMounted(async () => {
  await refresh();
  timer = window.setInterval(refresh, 30_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
});

/* U3-F5 概念锚点：四段解释 + 路径条，生效值只报真读数。 */
const anchor_effective = computed(() => {
  if (loading.value && pdCount.value === 0 && globalIfaces.value.length === 0) {
    return t("ipv6_status.anchor_effective_loading");
  }
  if (error.value && pdCount.value === 0 && globalIfaces.value.length === 0) {
    return t("ipv6_status.anchor_effective_unknown");
  }
  return t("ipv6_status.anchor_effective_loaded", {
    pd: pdCount.value,
    ifaces: globalIfaces.value.length,
    total: ifaceNames.value.length,
    lan: lanEnabled.value
      ? t("ipv6_status.anchor_lan_on")
      : t("ipv6_status.anchor_lan_off"),
  });
});

const anchor_steps = computed(() => [
  { label: t("ipv6_status.anchor_step_pd") },
  { label: t("ipv6_status.anchor_step_delegate"), active: true },
  { label: t("ipv6_status.anchor_step_iface") },
  { label: t("ipv6_status.anchor_step_lan") },
]);
</script>

<template>
  <div class="pg-page v6-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("ipv6_status.title") }}</h1>
        <div class="pg-lede">{{ lede_text }}</div>
      </div>
      <span class="pg-sp" />
      <PageFresh @refresh="refresh" />
    </div>

    <ConceptAnchor
      :what="t('ipv6_status.anchor_what')"
      :layer="t('ipv6_status.anchor_layer')"
      :impact="t('ipv6_status.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <NAlert v-if="error" type="error" :bordered="false" class="v6-alert">
      <div class="v6-alert__row">
        <span class="v6-alert__text">{{ error }}</span>
        <button class="list-act" @click="refresh">
          {{ t("ipv6_status.retry") }}
        </button>
      </div>
    </NAlert>

    <!-- A 现场读数：键 + 值一行，分母/分配比走值的单位位 -->
    <div class="pg-stats">
      <div v-for="item in now_items" :key="item.k" class="pg-stat">
        <div class="tp">
          <span class="k">{{ item.k }}</span>
        </div>
        <span class="v" :class="item.cls"
          >{{ item.v }}<span v-if="item.u" class="u">{{ item.u }}</span></span
        >
      </div>
    </div>

    <!-- A2 接口 IPv6 状态 -->
    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("ipv6_status.section_ifaces") }}
        <span class="pg-note">{{ t("ipv6_status.note_ifaces") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ iface_rows.length }}</span>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="iface_cols"
          :rows="iface_rows"
          density="line"
          :row-key="(row: any) => String(row.name)"
          :empty-title="t('ipv6_status.empty_ifaces')"
          :empty-hint="t('ipv6_status.caption_ifaces')"
          :loading="loading"
        >
          <template #cell-iface="{ row }">
            <div class="v6-iface">
              <span class="v6-mono v6-iface__name" :title="row.name">{{
                row.name
              }}</span>
              <span class="v6-sub">{{ row.sub }}</span>
            </div>
          </template>
          <template #cell-addr="{ row }">
            <div class="v6-addr">
              <span
                v-for="line in row.addresses"
                :key="line"
                class="v6-mono v6-addr__line"
                :title="line"
                >{{ line }}</span
              >
              <span v-if="row.addresses.length === 0" class="v6-muted">{{
                t("ipv6_status.dash")
              }}</span>
            </div>
          </template>
          <template #cell-source="{ row }">
            <span class="v6-dim">{{ row.source }}</span>
          </template>
          <template #cell-ra="{ row }">
            <span class="v6-dim">{{ row.ra }}</span>
          </template>
          <template #cell-state="{ row }">
            <span class="list-st" :class="row.tone">{{ row.state_text }}</span>
          </template>
          <template #cell-ops="{ row }">
            <button class="list-act is-muted" @click.stop="openOps(row)">
              {{ row.ops_text }}
            </button>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- A3 上游前缀委派（现场快照，不是变更记录） -->
    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("ipv6_status.section_prefix") }}
        <span class="pg-note">{{ t("ipv6_status.note_prefix") }}</span>
        <div class="pg-sec__act">
          <span class="list-chip">{{ pd_rows.length }}</span>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="pd_cols"
          :rows="pd_rows"
          density="line"
          :row-key="(row: any) => String(row.key)"
          :empty-title="t('ipv6_status.pd_empty')"
          :empty-hint="t('ipv6_status.pd_empty_hint')"
          :loading="loading"
        >
          <template #cell-link="{ row }">
            <div class="v6-iface">
              <span class="v6-iface__name" :title="row.label">{{
                row.label
              }}</span>
              <span
                v-if="row.label !== row.key"
                class="v6-sub"
                :title="row.key"
                >{{ row.key.slice(0, 8) }}</span
              >
            </div>
          </template>
          <template #cell-prefix="{ row }">
            <div class="v6-addr">
              <span class="v6-mono v6-addr__line" :title="row.prefix">{{
                row.prefix
              }}</span>
              <span v-if="row.expired" class="v6-sub is-bad">{{
                t("ipv6_status.pd_expired_tag")
              }}</span>
            </div>
          </template>
          <template #cell-len="{ row }">
            <div class="v6-len">
              <span class="v6-dim">{{ row.len_text }}</span>
              <span class="list-st" :class="row.len_tone">{{
                row.len_chip
              }}</span>
            </div>
          </template>
          <template #cell-valid="{ row }">
            <div class="v6-len">
              <span class="v6-dim"
                >{{ t("ipv6_status.pd_remain") }}
                <DurationTime :seconds="row.remain" mode="detailed"
              /></span>
              <span class="v6-sub"
                >{{ t("ipv6_status.pd_lifetime") }}
                <DurationTime :seconds="row.valid" mode="detailed"
              /></span>
            </div>
          </template>
          <template #cell-updated="{ row }">
            <span class="v6-dim v6-mono">{{ row.updated_text }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- B 本机 LAN 下发参数（只读：写接口在接口设置页） -->
    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("ipv6_status.section_lan") }}
        <span class="pg-note">{{ t("ipv6_status.note_lan") }}</span>
      </div>
      <div class="pg-sec__body">
        <div class="form-grid is-single">
          <div v-for="item in lan_fields" :key="item.k" class="form-row">
            <span class="form-label">{{ item.k }}</span>
            <div class="form-val" :class="{ 'is-mono': item.mono }">
              {{ item.v }}
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- C 改在哪 -->
    <section class="pg-sec pg-sec--panel">
      <div class="pg-sec__head">
        {{ t("ipv6_status.section_where") }}
        <span class="pg-note">{{ t("ipv6_status.note_where") }}</span>
      </div>
      <div class="pg-sec__body">
        <p class="v6-note">{{ t("ipv6_status.where_cost") }}</p>
        <div class="v6-where">
          <button class="list-act" @click="goTopology">
            {{ t("ipv6_status.where_topology") }}
          </button>
          <button class="list-act" @click="goLanSettings">
            {{ t("ipv6_status.where_iface", { iface: "br-lan" }) }}
          </button>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.v6-alert {
  margin: 0;
}

.v6-alert__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.v6-alert__text {
  min-width: 0;
  word-break: break-word;
}

/* 接口名与链路名：标识与副行两行，副行 11.5 灰。行高仍由 ListTable 的 line 档兜底，
 * 地址多条时会自然撑开（min-height 而不是 height）。 */
.v6-iface {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.v6-iface__name {
  font-size: 13.5px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.v6-sub {
  font-size: 11.5px;
  color: var(--v0-mut);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.v6-sub.is-bad {
  color: var(--v0-bad, #c4314b);
}

.v6-addr {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.v6-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.v6-addr__line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--v0-txt);
}

.v6-dim {
  font-size: 12.5px;
  color: var(--v0-txt);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.v6-muted {
  font-size: 12.5px;
  color: var(--v0-mut);
}

/* 委派长度与有效期：两行短句，主句 12.5、副句 11.5，右缘一枚状态 chip 承担达标与否 */
.v6-len {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  align-items: flex-start;
}

.v6-note {
  margin: 0 0 12px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--v0-mut);
}

.v6-where {
  display: flex;
  align-items: center;
  gap: 20px;
  flex-wrap: wrap;
}
</style>
