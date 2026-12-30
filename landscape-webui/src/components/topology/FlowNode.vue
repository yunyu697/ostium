<script setup lang="ts">
import type { IfaceRealtimeStat } from "@landscape-router/types/api/schemas";
import { Handle, Position } from "@vue-flow/core";
import PPPDCreateConfigModal from "@/components/pppd/CreatePPPDConfigModal.vue";
import WifiModeChange from "@/components/wifi/WifiModeChange.vue";
import InterfaceServices from "./InterfaceServices.vue";
import LinkDiagBadge from "./LinkDiagBadge.vue";
import { Edit, Link, Locked, TrashCan } from "@vicons/carbon";
import { useThemeVars } from "naive-ui";
import { changeColor } from "seemly";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";

import { stop_and_del_wan_link } from "@/api/services/wan_link";
import { NetDev } from "@/lib/network/dev";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import { formatPackets, formatRate } from "@/lib/util";
import { ServiceExhibitSwitch } from "@/lib/network/services";
import { useWanLinkStore } from "@/stores/wan_link";
import { useLinkDiagStore } from "@/stores/linkDiag";
import { link_is_down, link_verdict } from "@/lib/network/link_diag";
import { useIfaceNodeStore, NODE_WIDTH } from "@/stores/iface_node";

const props = withDefaults(
  defineProps<{
    node: NetDev;
    metric?: IfaceRealtimeStat;
    selected?: boolean;
    dimmed?: boolean;
  }>(),
  {
    selected: false,
    dimmed: false,
  },
);

const { t, te } = useI18n();
const themeVars = useThemeVars();
const show_switch = computed(() => new ServiceExhibitSwitch(props.node));
const ifaceNodeStore = useIfaceNodeStore();
const show_pppd_create_modal = ref(false);
const show_pppd_edit_modal = ref(false);
const wanLinkStore = useWanLinkStore();
const linkDiagStore = useLinkDiagStore();

const link_diag = computed(() => linkDiagStore.get_by_name(props.node.name));
const link_info = computed(() => link_verdict(link_diag.value));
const physical_carrier_down = computed(() => link_is_down(link_diag.value));

const link_health = computed(() => {
  const link = wanLinkStore.RESOLVE_NODE_LINK(props.node.name).value;
  return link?.health_check.enable
    ? (wanLinkStore.health.get(link.id) ?? "unknown")
    : undefined;
});

const is_virtual_pppd = computed(() => props.node.virtual);
const pppd_link = computed(() =>
  props.node.wan_link?.kind.t === "pppd" ? props.node.wan_link : undefined,
);
const is_live_pppd = computed(
  () =>
    !props.node.virtual &&
    props.node.dev_type === "ppp" &&
    pppd_link.value !== undefined,
);
const can_delete_pppd = computed(
  () =>
    (is_virtual_pppd.value || is_live_pppd.value) &&
    pppd_link.value?.v4.enable !== true,
);

/** 应用 TUN 的启停由应用进程决定，内核网卡的 `unknown` 不能当作未启用。 */
const app_wiring = computed(() =>
  ifaceNodeStore.app_wiring_by_iface.get(props.node.name),
);
const is_app_wired = computed(() => app_wiring.value !== undefined);

/** 原型节点状态徽标只用三色：已连接 mint / 未启用 amber / 断开 err（`.st` 172–179）。 */
const status_tone = computed(() => {
  if (physical_carrier_down.value) {
    return "err";
  }
  if (app_wiring.value !== undefined) {
    return app_wiring.value.state === "active"
      ? "ok"
      : app_wiring.value.state === "degraded"
        ? "err"
        : "warn";
  }
  if (is_virtual_pppd.value) {
    return pppd_link.value?.v4.enable ? "warn" : "cold";
  }
  if (props.node.dev_status.t === "up") {
    return "ok";
  }
  if (props.node.dev_status.t === "down") {
    return "err";
  }
  return "warn";
});

const status_text = computed(() => {
  if (physical_carrier_down.value) {
    return t("topology.link_diag.node_down");
  }
  if (app_wiring.value !== undefined) {
    const key = `topology.panel.app_wiring_state_${app_wiring.value.state}`;
    return te(key) ? t(key) : t("topology.panel.app_wiring_unknown");
  }
  if (is_virtual_pppd.value) {
    return pppd_link.value?.v4.enable
      ? t("pppoe.status_not_dialed")
      : t("pppoe.status_disabled");
  }
  // 后端给的是 DevState 枚举（up/down/unknown/…），直接渲染会在中文界面里露出英文原始值。
  const key = `topology.link_state.${props.node.dev_status.t}`;
  return te(key) ? t(key) : t("topology.link_state.other");
});

async function delete_pppd_config() {
  if (pppd_link.value === undefined) {
    return;
  }
  await stop_and_del_wan_link(pppd_link.value.id);
  await refreshGraph();
}

const role_tags = computed(() => {
  const tags: string[] = [];

  if (is_app_wired.value) {
    tags.push(t("topology.panel.app_managed_tag"));
  }

  if (props.node.dev_kind === "bridge") {
    tags.push(t("topology.bridge"));
  }

  if (props.node.wifi_info) {
    const mode = props.node.wifi_info.wifi_type.t.toLowerCase();
    tags.push(
      te(`topology.wifi_mode.${mode}`)
        ? t(`topology.wifi_mode.${mode}`)
        : props.node.wifi_info.wifi_type.t,
    );
  } else if (props.node.dev_kind === "tun") {
    // 旧接口把 TUN 的 dev_type 报成 `unsupport`，按 dev_kind 收敛成 TUN。
    tags.push("TUN");
  } else if (props.node.dev_type) {
    tags.push(
      te(`topology.dev_type.${props.node.dev_type}`)
        ? t(`topology.dev_type.${props.node.dev_type}`)
        : props.node.dev_type,
    );
  }

  return tags.slice(0, 2);
});

const zone_text = computed(() =>
  props.node.zone_type === IfaceZoneType.undefined
    ? t("interface.zone_undefined")
    : props.node.zone_type.toUpperCase(),
);

const has_metric = computed(
  () =>
    props.metric !== undefined &&
    ((props.metric.stats.ingress_bps || 0) > 0 ||
      (props.metric.stats.egress_bps || 0) > 0 ||
      (props.metric.stats.active_conns || 0) > 0),
);

async function refreshGraph() {
  await ifaceNodeStore.UPDATE_INFO();
}

const node_style = computed(() => ({
  "--topology-node-width": `${NODE_WIDTH}px`,
  "--topology-node-border": themeVars.value.borderColor,
  "--topology-node-bg": changeColor(themeVars.value.cardColor, { alpha: 0.98 }),
  "--topology-node-shadow": `0 1px 2px ${changeColor(themeVars.value.textColor1, { alpha: 0.08 })}, 0 3px 10px ${changeColor(themeVars.value.textColor1, { alpha: 0.06 })}`,
  "--topology-node-text": themeVars.value.textColor1,
  "--topology-node-muted": themeVars.value.textColor3,
  "--topology-node-handle-bg": changeColor(themeVars.value.primaryColor, {
    alpha: 0.9,
  }),
  "--topology-node-handle-ring": changeColor(themeVars.value.cardColor, {
    alpha: 0.98,
  }),
  "--topology-node-handle-shadow": `0 0 0 4px ${changeColor(themeVars.value.primaryColor, { alpha: 0.12 })}`,
}));
</script>

<template>
  <div
    class="topology-node"
    :class="{ 'is-selected': selected, 'is-dimmed': dimmed }"
    :data-testid="`topology-node-${node.index}`"
    :style="node_style"
  >
    <div class="topology-node__card-shell">
      <Handle
        type="target"
        :position="Position.Left"
        class="topology-node__handle"
        :class="{ 'is-app-hidden': is_app_wired }"
      />

      <div
        class="topology-node__card"
        :class="{
          'is-wan': node.zone_type === IfaceZoneType.wan,
          'is-app-locked': is_app_wired,
        }"
        :data-link-tone="link_info.tone"
      >
        <div class="topology-node__r1">
          <span class="topology-node__nm" :title="node.name">{{
            node.name
          }}</span>
          <span class="topology-node__lk"><Link /></span>
          <span
            v-if="is_app_wired"
            class="topology-node__lock"
            :title="t('topology.panel.app_managed_badge_title')"
            data-testid="topology-node-app-locked"
          >
            <Locked />
          </span>
          <span
            class="topology-node__st"
            :data-tone="status_tone"
            :title="status_text"
            >{{ status_text }}</span
          >
        </div>

        <div class="topology-node__tags">
          <span class="topology-node__tg">{{ zone_text }}</span>
          <LinkDiagBadge :link="link_diag" hide-down />
          <span v-for="tag in role_tags" :key="tag" class="topology-node__tg">{{
            tag
          }}</span>
          <span
            v-if="link_health"
            class="topology-node__tg"
            data-tone="warn"
            :title="t(`route_status.health_${link_health}`)"
            >{{ t(`route_status.health_${link_health}`) }}</span
          >
          <span
            v-if="(is_virtual_pppd || is_live_pppd) && pppd_link"
            class="topology-node__tg"
            >{{
              t("pppoe.attach_to", { iface_name: pppd_link.attach_iface_name })
            }}</span
          >
        </div>

        <div v-if="has_metric && metric" class="topology-node__rate">
          <span>
            ↑ <b>{{ formatRate(metric.stats.egress_bps || 0) }}</b> ·
            {{ formatPackets(metric.stats.egress_pps || 0) }}
          </span>
          <span>
            ↓ <b>{{ formatRate(metric.stats.ingress_bps || 0) }}</b> ·
            {{ formatPackets(metric.stats.ingress_pps || 0) }}
          </span>
        </div>

        <InterfaceServices
          class="topology-node__services"
          :key="node.name"
          :node="node"
          :app-managed="is_app_wired"
          @refresh="refreshGraph"
        />
      </div>

      <div class="topology-node__header-actions">
        <WifiModeChange
          v-if="(show_switch.wifi || show_switch.station) && !is_app_wired"
          :iface_name="node.name"
          :wifi_info="node.wifi_mode"
          :show_switch="show_switch"
          @refresh="refreshGraph"
        />
        <n-popconfirm
          v-if="can_delete_pppd"
          @positive-click="delete_pppd_config"
        >
          <template #trigger>
            <n-button
              quaternary
              circle
              size="tiny"
              type="error"
              :focusable="false"
              data-testid="topology-node-delete-pppd"
              :aria-label="t('common.delete')"
              @click.stop
            >
              <template #icon>
                <n-icon><TrashCan /></n-icon>
              </template>
            </n-button>
          </template>
          {{ t("common.confirm_delete") }}
        </n-popconfirm>
        <n-button
          v-if="is_virtual_pppd || is_live_pppd"
          quaternary
          circle
          size="tiny"
          :focusable="false"
          data-testid="topology-node-edit-pppd"
          :aria-label="t('topology.node.edit_pppd')"
          @click.stop="show_pppd_edit_modal = true"
        >
          <template #icon>
            <n-icon><Edit /></n-icon>
          </template>
        </n-button>
        <n-button
          v-if="show_switch.pppd"
          quaternary
          circle
          size="tiny"
          :focusable="false"
          data-testid="topology-node-open-pppd"
          :aria-label="t('topology.node.create_pppd')"
          @click.stop="show_pppd_create_modal = true"
        >
          <template #icon>
            <n-icon><Link /></n-icon>
          </template>
        </n-button>
      </div>

      <Handle
        type="source"
        :position="Position.Right"
        class="topology-node__handle"
        :class="{ 'is-app-hidden': is_app_wired }"
      />
    </div>

    <PPPDCreateConfigModal
      v-model:show="show_pppd_create_modal"
      :attach_iface_name="node.name"
      :origin_value="undefined"
      @refresh="refreshGraph"
    />
    <PPPDCreateConfigModal
      v-if="pppd_link !== undefined"
      v-model:show="show_pppd_edit_modal"
      :attach_iface_name="pppd_link.attach_iface_name"
      :origin_value="pppd_link"
      @refresh="refreshGraph"
    />
  </div>
</template>

<style scoped>
/* 节点卡按原型 `.ifnode`（ostium-ia.html 165–196）：
   定宽 248、9×11 内距、1px 边、r1 高 18、nm 13.5/600、st 10px 徽标、tags 10px、
   rate 10.5、fchips 9.5/700。 */
.topology-node {
  position: relative;
  width: var(--topology-node-width);
  box-sizing: border-box;
  transition:
    opacity 0.18s ease,
    filter 0.18s ease;
}

/* 原型节点高是定值：带速率的 WAN 口 120，其余 104（`.ifnode` style height，1452）。 */
.topology-node__card.is-wan {
  min-height: 120px;
}

.topology-node.is-dimmed {
  opacity: 0.34;
  filter: saturate(0.55);
}

.topology-node__card-shell {
  position: relative;
  width: var(--topology-node-width);
  box-sizing: border-box;
}

.topology-node__card {
  width: var(--topology-node-width);
  min-height: 104px;
  padding: 9px 11px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  box-shadow: 0 1px 2px rgb(7 19 31 / 6%);
  box-sizing: border-box;
  transition:
    border-color 0.2s ease,
    box-shadow 0.2s ease;
}

.topology-node:hover .topology-node__card {
  border-color: color-mix(in srgb, var(--hig-accent) 32%, transparent);
}

.is-selected .topology-node__card {
  border-color: color-mix(in srgb, var(--hig-accent) 32%, transparent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--hig-accent) 10%, transparent);
}

.topology-node__r1 {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 18px;
}

.topology-node__nm {
  overflow: hidden;
  color: var(--hig-text);
  font-size: 13.5px;
  font-weight: 600;
  line-height: 18px;
  text-overflow: ellipsis;
  white-space: nowrap;
  letter-spacing: 0.01em;
}

.topology-node__lk {
  display: inline-flex;
  flex: none;
  color: var(--hig-text3);
}

.topology-node__lk :deep(svg) {
  width: 13px;
  height: 13px;
}

/* 应用托管：锁标必须比 TUN 类型标签更显眼，用户一眼能看出这个口不归拓扑管 */
.topology-node__lock {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 18px;
  height: 18px;
  margin-left: 1px;
  border: 1px solid var(--hig-border);
  border-radius: var(--hig-r-4);
  color: var(--hig-text2);
  background: var(--hig-subtle);
}

.topology-node__lock :deep(svg) {
  width: 12px;
  height: 12px;
}

/* 应用托管口用「浅主色底 + 主色描边」与普通网口区分，不靠灰底，也不加左侧色条 */
.topology-node__card.is-app-locked {
  border-color: color-mix(in srgb, var(--hig-accent) 30%, var(--hig-border));
  background: color-mix(in srgb, var(--hig-accent) 5%, var(--hig-card));
}

.topology-node__st {
  margin-left: auto;
  flex: none;
  padding: 3px 6px;
  border-radius: var(--hig-r-4);
  font-size: 10px;
  font-weight: 600;
  line-height: 1;
  color: var(--hig-ok);
  background: color-mix(in srgb, var(--hig-ok) 12%, transparent);
}

.topology-node__st[data-tone="warn"] {
  color: var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 14%, transparent);
}

.topology-node__st[data-tone="err"] {
  color: var(--hig-err);
  background: color-mix(in srgb, var(--hig-err) 12%, transparent);
}

.topology-node__st[data-tone="cold"] {
  color: var(--hig-text2);
  background: var(--hig-hover);
}

.topology-node__tags {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 7px;
}

.topology-node__tg {
  padding: 3px 6px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-4);
  color: var(--hig-text2);
  font-size: 10px;
  line-height: 1;
}

.topology-node__tg[data-tone="warn"] {
  border-color: color-mix(in srgb, var(--hig-warn) 40%, transparent);
  color: var(--hig-warn);
}

/* 物理载波异常在节点边界也保留一处提示，标签之外不改动节点主色。 */
.topology-node__card[data-link-tone="err"] {
  border-color: color-mix(in srgb, var(--hig-err) 48%, var(--hig-border));
}

.topology-node__card[data-link-tone="warn"] {
  border-color: color-mix(in srgb, var(--hig-warn) 42%, var(--hig-border));
}

.topology-node__rate {
  display: flex;
  gap: 12px;
  margin-top: 7px;
  color: var(--hig-text2);
  font-size: 10.5px;
  line-height: 13px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.topology-node__rate b {
  color: var(--hig-text);
  font-weight: 600;
}

.topology-node :deep(.service-pills) {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  margin-top: 8px;
}

.topology-node :deep(.service-pill) {
  padding: 3px 5px;
  border-radius: 4px;
  font-size: 10px;
  font-weight: 700;
  line-height: 1;
  letter-spacing: 0.02em;
}

/* 节点上的改 wifi / PPPoE 编辑删除是实机多出来的能力，常态收进卡面，
   悬停才浮出，避免在 r1 里挤掉原生型的「名称 + 链路 + 状态」。 */
.topology-node__header-actions {
  position: absolute;
  top: 5px;
  right: 6px;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 1px 3px;
  border-radius: var(--hig-r-6);
  background: var(--hig-card);
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.15s ease;
}

.topology-node:hover .topology-node__header-actions,
.is-selected .topology-node__header-actions {
  opacity: 1;
  pointer-events: auto;
}

.topology-node__handle {
  width: 10px;
  height: 10px;
  opacity: 0;
  z-index: 2;
  cursor: default;
  pointer-events: none;
  background: var(--topology-node-handle-bg);
  border: 2px solid var(--topology-node-handle-ring);
  box-shadow: var(--topology-node-handle-shadow);
  transition: opacity 0.15s ease;
}

/* 拓扑页只读：连接锚点只用于既有边定位，任何状态都不显示、不可抓。
   接口的接线与网桥成员调整统一在「内外网设置」里做。 */
.topology-node:hover .topology-node__handle,
.topology-node.is-selected .topology-node__handle {
  opacity: 0;
  pointer-events: none;
}

/* 应用托管口不参与拖线：连接锚点保留给既有边定位，但任何状态都不显示、不可抓 */
.topology-node .topology-node__handle.is-app-hidden,
.topology-node:hover .topology-node__handle.is-app-hidden,
.topology-node.is-selected .topology-node__handle.is-app-hidden {
  opacity: 0;
  pointer-events: none;
  cursor: default;
}
</style>
