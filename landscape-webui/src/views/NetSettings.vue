<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";

import PageFresh from "@/components/layout/PageFresh.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import IfaceSettingsForm from "@/components/iface/IfaceSettingsForm.vue";
import {
  add_controller,
  change_zone,
  create_bridge,
  create_vlan,
} from "@/api/network";
import {
  apply_sqm,
  confirm_sqm,
  disable_sqm,
  get_sqm,
  type SqmStatus,
} from "@/api/systemSqm";
import { create_wan_link } from "@/api/services/wan_link";
import { default_ethernet_link } from "@/lib/wan/wan_link";
import { NetDev } from "@/lib/network/dev";
import { useIfaceNodeStore } from "@/stores/iface_node";

const { t } = useI18n();
const message = useMessage();
const store = useIfaceNodeStore();

const selectedName = ref<string | null>(null);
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
const sqmError = ref("");
const sqmCountdown = ref(0);
let sqmTimer: ReturnType<typeof setInterval> | null = null;

const devs = computed(() =>
  store.visible_net_devs.filter(
    (d) => d.dev_type?.toLowerCase() !== "loopback",
  ),
);

const appMap = computed(() => store.app_wiring_by_iface);

const sqmWanOptions = computed(() =>
  devs.value
    .filter(
      (d) =>
        d.zone_type === IfaceZoneType.wan && !appMap.value.has(d.name),
    )
    .map((d) => ({ label: `${d.name} · WAN`, value: d.name })),
);
const sqmLanOptions = computed(() =>
  devs.value
    .filter(
      (d) =>
        d.zone_type === IfaceZoneType.lan && !appMap.value.has(d.name),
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
        message: e?.response?.data?.message || e?.message || "",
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
      await change_zone({
        iface_name: pppoeAttach.value,
        zone: IfaceZoneType.wan,
      });
      await store.UPDATE_INFO();
      selectedName.value = pppoeAttach.value;
      showAdd.value = false;
    } catch (e: any) {
      createError.value = t("netset.create_failed", {
        message: e?.response?.data?.message || e?.message || "",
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
      message: e?.response?.data?.message || e?.message || "",
    });
  } finally {
    creating.value = false;
  }
}
async function refreshAll() {
  await store.UPDATE_INFO();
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
  try {
    const s = await get_sqm();
    sqm.value = s;
    fillSqmForm(s);
    if (s.pending?.seconds_left) startSqmCountdown(s.pending.seconds_left);
  } catch (e: any) {
    sqmError.value = t("netset.sqm_failed", {
      message: e?.response?.data?.message || e?.message || "",
    });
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
      message: e?.response?.data?.message || e?.message || "",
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
      message: e?.response?.data?.message || e?.message || "",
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
      message: e?.response?.data?.message || e?.message || "",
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

const queryIface = new URLSearchParams(window.location.search).get("iface");

watch(
  devs,
  (list) => {
    if (!list.length) return;
    if (queryIface && list.some((d) => d.name === queryIface)) {
      selectedName.value = queryIface;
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

onMounted(async () => {
  await store.UPDATE_INFO();
  await loadSqm();
});
onBeforeUnmount(clearSqmTimer);
</script>

<template>
  <div class="pg-page netset-page">
    <div class="pg-head">
      <div>
        <h2 class="pg-title">{{ t("routes.net-settings") }}</h2>
        <div class="pg-lede">{{ t("netset.page_lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
    </div>

    <section class="pg-card netset-list">
      <div class="netset-list__head">
        <strong>{{ t("netset.title") }}</strong>
        <span class="netset-list__sum">
          {{
            t("netset.summary", {
              total: summary.total,
              configured: summary.configured,
              unassigned: summary.unassigned,
              app: summary.app,
            })
          }}
        </span>
        <span class="pg-sp" />
        <router-link class="netset-topology" to="/topology">
          <AppIcon role="network" :size="13" />
          {{ t("netset.topology_link") }}
        </router-link>
        <n-button size="small" type="primary" @click="openAdd">
          {{ t("netset.add_interface") }}
        </n-button>
      </div>

      <div class="netset-table-wrap">
        <table class="netset-table">
          <thead>
            <tr>
              <th>{{ t("netset.col_iface") }}</th>
              <th>{{ t("netset.col_zone") }}</th>
              <th>{{ t("netset.col_type") }}</th>
              <th>{{ t("netset.col_attach") }}</th>
              <th>{{ t("netset.col_status") }}</th>
              <th class="act">{{ t("netset.col_action") }}</th>
            </tr>
          </thead>
          <tbody>
            <template v-for="group in groups" :key="group.key">
              <tr class="grp">
                <td colspan="6">
                  <b>{{ t(group.label) }}</b>
                  <em>{{ group.rows.length }} · {{ t(group.desc) }}</em>
                </td>
              </tr>
              <tr
                v-for="dev in group.rows"
                :key="dev.name"
                :class="{
                  sel: dev.name === selectedName,
                  approw: appMap.has(dev.name),
                }"
                @click="selectNode(dev)"
              >
                <td>
                  <span class="nm">
                    {{ dev.name }}
                  </span>
                </td>
                <td>
                  <span class="chip" :data-tone="zoneTone(dev.zone_type)">
                    <i class="dot" />{{ zoneLabel(dev.zone_type) }}
                  </span>
                </td>
                <td>{{ typeLabel(dev) }}</td>
                <td class="dim">{{ attachLabel(dev) }}</td>
                <td>
                  <span
                    class="chip"
                    :data-tone="dev.dev_status.t === 'up' ? 'mint' : 'gray'"
                  >
                    <i class="dot" />{{ statusLabel(dev) }}
                  </span>
                </td>
                <td class="act">
                  <span class="lnk">{{
                    appMap.has(dev.name)
                      ? t("netset.action_view")
                      : t("netset.action_set")
                  }}</span>
                </td>
              </tr>
            </template>
          </tbody>
        </table>
        <!-- 移动端：同一份 groups 渲染成卡片，身份、状态、动作同一屏可见，不再横向滚动六列。 -->
        <div class="netset-cards">
          <section
            v-for="group in groups"
            :key="group.key"
            class="netset-cgroup"
          >
            <div class="netset-cgroup-head">
              <b>{{ t(group.label) }}</b>
              <em>{{ group.rows.length }} · {{ t(group.desc) }}</em>
            </div>
            <button
              v-for="dev in group.rows"
              :key="dev.name"
              type="button"
              class="netset-card"
              :class="{
                sel: dev.name === selectedName,
                approw: appMap.has(dev.name),
              }"
              @click="selectNode(dev)"
            >
              <span class="netset-card__top">
                <span class="nm">{{ dev.name }}</span>
                <span
                  class="chip"
                  :data-tone="dev.dev_status.t === 'up' ? 'mint' : 'gray'"
                >
                  <i class="dot" />{{ statusLabel(dev) }}
                </span>
              </span>
              <span class="sub">
                {{
                  appMap.has(dev.name)
                    ? t("netset.app_managed")
                    : typeLabel(dev)
                }}
              </span>
              <span class="netset-card__meta">
                <span class="chip" :data-tone="zoneTone(dev.zone_type)">
                  <i class="dot" />{{ zoneLabel(dev.zone_type) }}
                </span>
                <span>{{ attachLabel(dev) }}</span>
              </span>
              <span class="netset-card__foot">
                <span class="lnk">{{
                  appMap.has(dev.name)
                    ? t("netset.action_view")
                    : t("netset.action_set")
                }}</span>
              </span>
            </button>
          </section>
        </div>
        <div v-if="!devs.length" class="netset-empty">
          {{ t("netset.empty") }}
        </div>
      </div>
    </section>

    <section class="pg-card netset-sqm">
      <div class="netset-sqm__head">
        <div>
          <strong>{{ t("netset.sqm_title") }}</strong>
          <span class="meta">{{ t("netset.sqm_desc") }}</span>
        </div>
        <span class="pg-sp" />
        <span class="chip" :data-tone="sqmStateTone">
          <i class="dot" />{{ sqmStateLabel }}
        </span>
      </div>

      <div class="netset-sqm__body">
        <div v-if="sqm && !sqm.supported" class="sqm-warn">
          {{ t("netset.sqm_unsupported") }}
        </div>
        <div v-if="sqm?.config.last_error" class="sqm-warn">
          {{ t("netset.sqm_last_error", { message: sqm.config.last_error }) }}
        </div>

        <div class="sqm-grid">
          <div class="sqm-side">
            <div class="sqm-side__head">
              <b>{{ t("netset.sqm_wan") }}</b>
              <span>{{ t("netset.sqm_wan_desc") }}</span>
            </div>
            <label class="sqm-field">
              <span>{{ t("netset.sqm_iface") }}</span>
              <n-select
                v-model:value="sqmWan"
                :options="sqmWanOptions"
                :placeholder="t('netset.sqm_iface_ph')"
              />
            </label>
            <label class="sqm-field">
              <span>{{ t("netset.sqm_rate") }}</span>
              <div class="sqm-rate">
                <n-input-number
                  v-model:value="sqmUpload"
                  :min="1"
                  :max="1000000"
                  :step="1000"
                  :show-button="false"
                  :placeholder="t('netset.sqm_rate_ph')"
                />
                <em>kbit/s</em>
              </div>
            </label>
          </div>

          <div class="sqm-side">
            <div class="sqm-side__head">
              <b>{{ t("netset.sqm_lan") }}</b>
              <span>{{ t("netset.sqm_lan_desc") }}</span>
            </div>
            <label class="sqm-field">
              <span>{{ t("netset.sqm_iface") }}</span>
              <n-select
                v-model:value="sqmLan"
                :options="sqmLanOptions"
                :placeholder="t('netset.sqm_iface_ph')"
              />
            </label>
            <label class="sqm-field">
              <span>{{ t("netset.sqm_rate") }}</span>
              <div class="sqm-rate">
                <n-input-number
                  v-model:value="sqmDownload"
                  :min="1"
                  :max="1000000"
                  :step="1000"
                  :show-button="false"
                  :placeholder="t('netset.sqm_rate_ph')"
                />
                <em>kbit/s</em>
              </div>
            </label>
          </div>
        </div>

        <div class="sqm-extra">
          <label class="sqm-field sqm-field--inline">
            <span>{{ t("netset.sqm_overhead") }}</span>
            <div class="sqm-rate">
              <n-input-number
                v-model:value="sqmOverhead"
                :min="0"
                :max="100"
                :show-button="false"
              />
              <em>byte</em>
            </div>
          </label>
          <span class="sqm-extra__hint">{{ t("netset.sqm_overhead_hint") }}</span>
          <span class="pg-sp" />
          <div class="sqm-fixed">
            <span>{{ t("netset.sqm_fixed") }}</span>
            <b>{{ t("netset.sqm_fixed_value") }}</b>
          </div>
        </div>

        <div class="sqm-status">
          <table class="sqm-table">
            <thead>
              <tr>
                <th>{{ t("netset.sqm_col_role") }}</th>
                <th>{{ t("netset.sqm_col_iface") }}</th>
                <th class="num">{{ t("netset.sqm_col_rate") }}</th>
                <th>{{ t("netset.sqm_col_qdisc") }}</th>
                <th class="act">{{ t("netset.sqm_col_state") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="link in sqm?.links ?? []" :key="link.role">
                <td>{{ link.role === "wan" ? "WAN" : "LAN" }}</td>
                <td class="mono">{{ link.iface || "—" }}</td>
                <td class="num">{{ formatSqmRate(link.configured_kbps) }}</td>
                <td class="qdisc" :title="link.qdisc">{{ link.qdisc }}</td>
                <td class="act">
                  <span
                    class="chip"
                    :data-tone="link.applied ? 'mint' : 'gray'"
                  >
                    <i class="dot" />{{
                      link.applied
                        ? t("netset.sqm_applied")
                        : t("netset.sqm_not_applied")
                    }}
                  </span>
                </td>
              </tr>
            </tbody>
          </table>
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
          <n-button
            type="primary"
            :loading="sqmBusy"
            @click="confirmSqm"
          >
            {{ t("netset.sqm_confirm", { seconds: sqmCountdown }) }}
          </n-button>
        </div>

        <div v-if="sqmError" class="add-err">{{ sqmError }}</div>

        <div class="netset-sqm__foot">
          <n-button
            :disabled="sqmBusy || (!sqm?.config.enabled && !sqm?.pending)"
            @click="stopSqm"
          >
            {{ t("netset.sqm_disable") }}
          </n-button>
          <n-button
            type="primary"
            :loading="sqmBusy"
            :disabled="!sqmCanApply"
            @click="submitSqm"
          >
            {{ t("netset.sqm_apply") }}
          </n-button>
        </div>
      </div>
    </section>

    <section v-if="selected" class="pg-card netset-detail">
      <div class="netset-detail__head">
        <div>
          <strong>{{ selected.name }} · {{ t("netset.detail_title") }}</strong>
          <span class="meta">
            {{ zoneLabel(selected.zone_type) }} · {{ typeLabel(selected) }} ·
            {{ statusLabel(selected) }}
          </span>
        </div>
        <span class="pg-sp" />
        <span v-if="selectedIsApp" class="chip mint">
          <i class="dot" />{{ t("netset.readonly_app") }}
        </span>
      </div>

      <div class="netset-detail__body">
        <IfaceSettingsForm
          :key="selected.index"
          :node="selected"
          :devs="devs"
          :app-map="appMap"
          :readonly="selectedIsApp"
          @refresh="refreshAll"
          @select="selectNode"
        />
      </div>
    </section>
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
              <span v-if="!memberOptions.length" class="add-empty">{{
                t("netset.no_member")
              }}</span>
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
  gap: 16px;
}

.netset-list {
  /* 页面是固定高的纵向 flex，列表不能让详情卡挤扁，否则表尾会被 overflow:hidden 裁掉 */
  flex: 0 0 auto;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
  overflow: hidden;
}
.netset-list__head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--hig-separator);
}
.netset-list__head strong {
  font-size: 14px;
  font-weight: 600;
  color: var(--hig-text);
}
.netset-list__sum {
  font-size: 11.5px;
  color: var(--hig-text3);
}
.netset-topology {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  color: var(--hig-text2);
  font-size: 11.5px;
  text-decoration: none;
}
.netset-topology:hover {
  border-color: var(--hig-accent);
  color: var(--hig-text);
}
.netset-table-wrap {
  overflow-x: auto;
}
.netset-table {
  width: 100%;
  border-collapse: collapse;
}
.netset-table th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 12px;
  font-weight: 600;
  text-align: left;
  white-space: nowrap;
}
.netset-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}
.netset-table tr.grp td {
  height: 36px;
  padding: 0 12px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 12px;
}
.netset-table tr.grp b {
  color: var(--hig-text2);
  font-size: 12px;
}
.netset-table tr.grp em {
  margin-left: 8px;
  font-style: normal;
  color: var(--hig-text3);
}
.netset-table tbody tr:not(.grp) {
  cursor: pointer;
}
.netset-table tbody tr:not(.grp):hover td {
  background: var(--hig-field);
}
.netset-table tbody tr.sel td {
  background: color-mix(in srgb, var(--hig-accent) 7%, var(--hig-card));
}
.netset-table tbody tr.approw td {
  background: color-mix(in srgb, var(--hig-accent) 4%, var(--hig-card));
}
.netset-table .nm {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--hig-text);
  font-weight: 600;
  line-height: 20px;
}
.netset-table .dim {
  color: var(--hig-text3);
}
.netset-table .act {
  text-align: right;
  white-space: nowrap;
}
.netset-table .lnk {
  color: var(--hig-accent);
  font-size: 11.5px;
  font-weight: 500;
}
.netset-table .chip,
.netset-card .chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 20px;
  padding: 0 7px;
  border-radius: 999px;
  font-size: 10.5px;
  white-space: nowrap;
}
.netset-table .chip[data-tone="prim"],
.netset-card .chip[data-tone="prim"] {
  background: color-mix(in srgb, var(--hig-accent) 12%, transparent);
  color: var(--hig-accent);
}
.netset-table .chip[data-tone="mint"],
.netset-card .chip[data-tone="mint"] {
  background: color-mix(in srgb, var(--hig-mint, #2bb673) 14%, transparent);
  color: var(--hig-mint, #2bb673);
}
.netset-table .chip[data-tone="gray"],
.netset-card .chip[data-tone="gray"] {
  background: var(--hig-field);
  color: var(--hig-text3);
}
.netset-table .dot,
.netset-card .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.netset-list__foot {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 10px 14px;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.55;
}
.netset-list__foot .dot {
  width: 5px;
  height: 5px;
  margin-top: 6px;
  border-radius: 50%;
  background: var(--hig-text3);
}
.netset-empty {
  padding: 24px;
  color: var(--hig-text3);
  text-align: center;
  font-size: 12px;
}

.netset-detail {
  flex: 0 0 auto;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
  overflow: hidden;
}
.netset-detail__head {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 14px 20px;
  border-bottom: 1px solid var(--hig-separator);
}
.netset-detail__head strong {
  display: block;
  color: var(--hig-text);
  font-size: 15px;
  font-weight: 600;
}
.netset-detail__head .meta {
  display: block;
  margin-top: 3px;
  color: var(--hig-text3);
  font-size: 11.5px;
}
.netset-detail__head .chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 8px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--hig-mint, #2bb673) 14%, transparent);
  color: var(--hig-mint, #2bb673);
  font-size: 11px;
}
.netset-detail__head .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.netset-detail__body {
  padding: 12px 20px 20px;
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
.netset-cgroup {
  display: grid;
  gap: 8px;
  margin-bottom: 14px;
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
.netset-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
  min-width: 0;
  min-height: 44px;
  padding: 10px 12px;
  border: 1px solid var(--hig-separator);
  border-radius: 12px;
  background: var(--hig-surface);
  color: var(--hig-text2);
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.netset-card.sel,
.netset-card:hover {
  border-color: color-mix(in srgb, var(--hig-accent) 35%, var(--hig-separator));
  background: color-mix(in srgb, var(--hig-accent) 5%, var(--hig-surface));
}
.netset-card.approw {
  background: var(--hig-field);
}
.netset-card__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-width: 0;
}
.netset-card__top .nm {
  min-width: 0;
  overflow-wrap: anywhere;
  color: var(--hig-text);
  font-size: 14px;
  font-weight: 600;
  line-height: 20px;
}
.netset-card__top .chip {
  flex: 0 0 auto;
}
.netset-card .sub {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}
.netset-card__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  color: var(--hig-text2);
  font-size: 11.5px;
  line-height: 18px;
  overflow-wrap: anywhere;
}
.netset-card__foot {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
  padding-top: 6px;
  border-top: 1px solid var(--hig-separator);
}
.netset-card__foot .lnk {
  color: var(--hig-accent);
  font-size: 12px;
  font-weight: 600;
}

.netset-sqm {
  flex: 0 0 auto;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
  overflow: hidden;
}
.netset-sqm__head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--hig-separator);
}
.netset-sqm__head strong {
  font-size: 14px;
  font-weight: 600;
  color: var(--hig-text);
}
.netset-sqm__head .meta {
  margin-left: 8px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.netset-sqm__body {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px 20px 20px;
}
.sqm-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(280px, 1fr));
  gap: 24px;
}
.sqm-side {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 12px 14px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
}
.sqm-side__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}
.sqm-side__head b {
  color: var(--hig-text);
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  white-space: nowrap;
}
.sqm-side__head span {
  min-width: 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.sqm-field {
  display: grid;
  grid-template-columns: 160px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
}
.sqm-field > span {
  color: var(--hig-text2);
  font-size: 13px;
  line-height: 20px;
}
.sqm-field :deep(.n-select),
.sqm-field :deep(.n-input-number) {
  width: 100%;
}
.sqm-rate {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.sqm-rate :deep(.n-input-number) {
  flex: 1 1 auto;
  min-width: 0;
}
.sqm-rate em {
  flex: 0 0 auto;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-style: normal;
}
.sqm-extra {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px;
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
.sqm-extra__hint {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.sqm-fixed {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.sqm-fixed b {
  color: var(--hig-text2);
  font-weight: 600;
}
.sqm-table {
  width: 100%;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 20px;
}
.sqm-table th:nth-child(1),
.sqm-table td:nth-child(1) {
  width: 54px;
}
.sqm-table th:nth-child(2),
.sqm-table td:nth-child(2) {
  width: 88px;
}
.sqm-table th:nth-child(3),
.sqm-table td:nth-child(3) {
  width: 104px;
}
.sqm-table th:nth-child(5),
.sqm-table td:nth-child(5) {
  width: 92px;
}
.sqm-table th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  font-weight: 600;
  text-align: left;
}
.sqm-table td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text);
}
.sqm-table tbody tr:last-child td {
  border-bottom: 0;
}
.sqm-table .num,
.sqm-table .act {
  text-align: right;
}
.sqm-table .num {
  white-space: nowrap;
}
.sqm-table .mono {
  color: var(--hig-text2);
  font-family: var(--hig-font-mono, ui-monospace, monospace);
}
.sqm-table .qdisc {
  max-width: 100%;
  overflow: hidden;
  color: var(--hig-text3);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sqm-table .chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 20px;
  padding: 0 8px;
  border-radius: 999px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 18px;
  white-space: nowrap;
}
.sqm-table .chip .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.sqm-table .chip[data-tone="mint"] {
  background: color-mix(in srgb, var(--hig-mint, #2bb673) 14%, transparent);
  color: var(--hig-mint, #2bb673);
}
.sqm-table .chip[data-tone="gray"] {
  background: var(--hig-field);
  color: var(--hig-text3);
}
.sqm-pending {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 14px;
  border: 1px solid color-mix(in srgb, var(--hig-accent) 45%, var(--hig-separator));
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
.netset-sqm__foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

@media (max-width: 900px) {
  .netset-table-wrap .netset-table {
    display: none;
  }
  .netset-cards {
    display: block;
  }
  .netset-cgroup {
    gap: 0;
    margin-bottom: 8px;
  }
  .netset-cgroup-head {
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--hig-field);
  }
  .netset-card {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "top top"
      "meta foot";
    gap: 4px 10px;
    padding: 10px 12px;
    border: 0;
    border-bottom: 1px solid var(--hig-separator);
    border-radius: 0;
    background: transparent;
  }
  .netset-card__top {
    grid-area: top;
  }
  .netset-card__meta {
    grid-area: meta;
    align-self: center;
  }
  .netset-card .sub {
    display: none;
  }
  .netset-card.approw,
  .netset-card.sel,
  .netset-card:hover {
    background: transparent;
  }
  .netset-card__foot {
    grid-area: foot;
    align-self: center;
    padding-top: 0;
    border-top: 0;
  }
  .netset-list__head {
    flex-wrap: wrap;
  }
  .netset-list__sum {
    width: 100%;
  }
  .netset-detail__body :deep(.service-list) {
    grid-template-columns: 1fr;
  }
  .sqm-grid {
    grid-template-columns: 1fr;
    gap: 16px;
  }
  .netset-sqm__body {
    padding: 16px;
  }
  .add-types {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 640px) {
  .sqm-field {
    grid-template-columns: 1fr;
    gap: 4px;
  }
  .sqm-field--inline {
    align-items: flex-start;
    flex-direction: column;
  }
  .netset-sqm__head .meta {
    display: none;
  }
  .sqm-pending {
    align-items: flex-start;
    flex-direction: column;
  }
  .netset-sqm__foot {
    justify-content: stretch;
  }
  .netset-sqm__foot :deep(.n-button) {
    flex: 1 1 0;
  }
}
</style>
