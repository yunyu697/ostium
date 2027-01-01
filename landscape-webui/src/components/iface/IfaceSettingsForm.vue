<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage, useDialog } from "naive-ui";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import AppIcon from "@/components/icons/AppIcon.vue";
import InterfaceServices from "@/components/topology/InterfaceServices.vue";
import IfaceAddressCard from "@/components/iface/IfaceAddressCard.vue";
import IfaceCpuSoftBalance from "@/components/iface/IfaceCpuSoftBalance.vue";
import {
  add_controller,
  change_iface_boot_status,
  change_iface_status,
  delete_bridge,
  delete_vlan,
} from "@/api/network";
import type { NetDev } from "@/lib/network/dev";
import { useZoneChange } from "@/lib/network/zoneChange";

const props = defineProps<{
  node: NetDev;
  devs: NetDev[];
  appMap: Map<string, unknown>;
  readonly?: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  select: [node: NetDev];
}>();

const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();
const { submitZoneChange } = useZoneChange();

const zoneBusy = ref(false);
const bootBusy = ref(false);
const statusBusy = ref(false);
const memberBusy = ref<string | null>(null);
const deleting = ref(false);
const cpu_balance_show = ref(false);

const canDelete = computed(
  () =>
    !props.readonly &&
    ((props.node.dev_kind === "bridge" && props.node.name !== "docker0") ||
      props.node.dev_kind === "vlan"),
);

const isBridge = computed(() => props.node.dev_kind === "bridge");
const parent = computed(() => {
  const name = props.node.controller_name;
  if (!name) return null;
  return props.devs.find((d) => d.name === name) ?? null;
});
const isMember = computed(() => !isBridge.value && parent.value !== null);
const members = computed(() =>
  isBridge.value
    ? props.devs.filter((d) => d.controller_name === props.node.name)
    : [],
);
const memberNames = computed(() => new Set(members.value.map((d) => d.name)));
const availablePorts = computed(() =>
  isBridge.value
    ? props.devs.filter(
        (d) =>
          d.dev_kind !== "bridge" &&
          !props.appMap.has(d.name) &&
          !memberNames.value.has(d.name),
      )
    : [],
);
const siblings = computed(() => {
  const p = props.node.controller_name;
  if (!p) return [];
  return props.devs.filter(
    (d) => d.controller_name === p && d.name !== props.node.name,
  );
});

/** VLAN 的父口只存在配置里，接口 API 不带；按创建时约定的 `<父口>.<VID>` 命名反推。 */
const vlanParentName = computed(() => {
  if (props.node.dev_kind !== "vlan") return null;
  const parts = props.node.name.split(".");
  if (parts.length < 2) return null;
  return parts.slice(0, -1).join(".");
});
const vlanParent = computed(() => {
  if (!vlanParentName.value) return null;
  return props.devs.find((d) => d.name === vlanParentName.value) ?? null;
});
const vlanSiblings = computed(() => {
  if (!vlanParentName.value) return [];
  const prefix = `${vlanParentName.value}.`;
  return props.devs.filter(
    (d) =>
      d.dev_kind === "vlan" &&
      d.name !== props.node.name &&
      d.name.startsWith(prefix),
  );
});
/** 物理口 / 网桥上挂的子接口，按同一命名约定反查。 */
const childVlans = computed(() => {
  if (props.node.dev_kind === "vlan") return [];
  const prefix = `${props.node.name}.`;
  return props.devs.filter(
    (d) => d.dev_kind === "vlan" && d.name.startsWith(prefix),
  );
});

const zoneOptions = computed(() => [
  { label: "WAN", value: IfaceZoneType.wan },
  { label: "LAN", value: IfaceZoneType.lan },
  { label: t("netset.zone_unassigned"), value: IfaceZoneType.undefined },
]);

function zoneLabel(zone: IfaceZoneType) {
  if (zone === IfaceZoneType.wan) return "WAN";
  if (zone === IfaceZoneType.lan) return "LAN";
  return t("netset.zone_unassigned");
}

function typeLabel() {
  if (props.node.dev_kind === "bridge") return t("topology.bridge");
  if (props.node.dev_kind === "vlan") return "VLAN";
  if (props.node.wifi_info) return "Wi-Fi";
  if (props.node.dev_kind === "tun") return "TUN";
  return props.node.dev_type || "—";
}

function portRole(dev: NetDev) {
  if (dev.zone_type === IfaceZoneType.wan) return "WAN";
  if (dev.zone_type === IfaceZoneType.lan) return "LAN";
  return t("netset.port_role_free");
}

async function setZone(zone: IfaceZoneType) {
  if (props.readonly || zoneBusy.value || zone === props.node.zone_type) return;
  zoneBusy.value = true;
  try {
    // 唯一写出口：承载当前会话的口会被后端 409，这里先问一句再把「会断线」摆出来
    const written = await submitZoneChange({
      ifaceName: props.node.name,
      zone,
    });
    if (!written) return;
    emit("refresh");
    message.success(t("netset.fact_saved", { name: props.node.name }));
  } catch (e: any) {
    // 拦截器已按 error_id 弹过中文并打了 displayed 标记，页内再弹就是说两遍
    if (e?.displayed) return;
    message.error(t("netset.fact_save_failed", { message: e?.message || "" }));
  } finally {
    zoneBusy.value = false;
  }
}

async function setBoot(value: boolean) {
  if (props.readonly || bootBusy.value) return;
  bootBusy.value = true;
  try {
    await change_iface_boot_status(props.node.name, value);
    emit("refresh");
    message.success(t("netset.fact_saved", { name: props.node.name }));
  } catch (e: any) {
    if (e?.displayed) return;
    message.error(t("netset.fact_save_failed", { message: e?.message || "" }));
  } finally {
    bootBusy.value = false;
  }
}

async function setAdminUp(value: boolean) {
  if (props.readonly || statusBusy.value) return;
  statusBusy.value = true;
  try {
    await change_iface_status(props.node.name, value);
    emit("refresh");
    message.success(t("netset.fact_saved", { name: props.node.name }));
  } catch (e: any) {
    if (e?.displayed) return;
    message.error(t("netset.fact_save_failed", { message: e?.message || "" }));
  } finally {
    statusBusy.value = false;
  }
}

function confirmDelete() {
  if (!canDelete.value || deleting.value) return;
  const kind = props.node.dev_kind === "vlan" ? "VLAN" : "网桥";
  dialog.error({
    title: t("netset.delete_iface", { kind, name: props.node.name }),
    content: t("netset.delete_iface_confirm", { name: props.node.name }),
    positiveText: t("netset.delete"),
    negativeText: t("netset.cancel"),
    onPositiveClick: () => deleteIface(),
  });
}

async function deleteIface() {
  deleting.value = true;
  try {
    if (props.node.dev_kind === "vlan") {
      await delete_vlan(props.node.name);
    } else {
      await delete_bridge(props.node.name);
    }
    emit("refresh");
    message.success(t("netset.delete_iface_done", { name: props.node.name }));
  } catch (e: any) {
    // 拦截器已经弹过并标记 displayed：页面再弹就是把同一件事说两遍，
    // 而且这里只能拿到后端的英文原文。只处理「拦截器没弹」的兜底。
    if (e?.displayed) return;
    message.error(
      t("netset.delete_iface_failed", {
        message: e?.message || "",
      }),
    );
  } finally {
    deleting.value = false;
  }
}

async function addMember(port: NetDev) {
  memberBusy.value = port.name;
  try {
    await add_controller({
      link_name: port.name,
      link_ifindex: port.index,
      master_name: props.node.name,
      master_ifindex: props.node.index,
    });
    emit("refresh");
    message.success(t("netset.member_added", { name: port.name }));
  } catch (e: any) {
    message.error(
      t("netset.member_failed", {
        message: e?.response?.data?.message || e?.message || "",
      }),
    );
  } finally {
    memberBusy.value = null;
  }
}

async function removeMember(port: NetDev) {
  memberBusy.value = port.name;
  try {
    await add_controller({
      link_name: port.name,
      link_ifindex: port.index,
      master_name: null,
      master_ifindex: null,
    });
    emit("refresh");
    message.success(t("netset.member_removed", { name: port.name }));
  } catch (e: any) {
    message.error(
      t("netset.member_failed", {
        message: e?.response?.data?.message || e?.message || "",
      }),
    );
  } finally {
    memberBusy.value = null;
  }
}
</script>

<template>
  <div class="ifsettings">
    <div v-if="appMap.has(node.name)" class="ifsettings-banner">
      <AppIcon role="terminal" :size="15" />
      <strong>{{ t("netset.app_managed") }}</strong>
      <span>{{ t("netset.readonly_app_hint") }}</span>
    </div>

    <div class="form-group">
      {{ t("netset.section_identity") }}
      <span v-if="readonly" class="form-group__act pg-note">{{
        t("netset.readonly_app")
      }}</span>
    </div>

    <div class="form-grid">
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_name") }}</span>
        <div class="form-ctl is-auto">
          <span class="form-val is-mono">{{ node.name }}</span>
        </div>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_type") }}</span>
        <div class="form-ctl is-auto">
          <span class="form-val">{{ typeLabel() }}</span>
        </div>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_index") }}</span>
        <div class="form-ctl is-auto">
          <span class="form-val is-mono">{{ node.index }}</span>
        </div>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_mac") }}</span>
        <div class="form-ctl is-auto">
          <span class="form-val is-mono">{{ node.mac ?? "—" }}</span>
        </div>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_zone") }}</span>
        <div class="form-ctl">
          <n-select
            :value="node.zone_type"
            :options="zoneOptions"
            :loading="zoneBusy"
            :disabled="readonly"
            @update:value="setZone"
          />
        </div>
        <span class="form-hint">{{ t("netset.fact_zone_hint") }}</span>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_boot") }}</span>
        <div class="form-ctl">
          <n-switch
            :value="node.enable_in_boot"
            :loading="bootBusy"
            :disabled="readonly"
            @update:value="setBoot"
          />
        </div>
        <span class="form-hint">{{ t("netset.fact_boot_hint") }}</span>
      </div>
      <div class="form-row">
        <span class="form-label">{{ t("netset.fact_admin") }}</span>
        <div class="form-ctl">
          <n-switch
            :value="node.dev_status.t === 'up'"
            :loading="statusBusy"
            :disabled="readonly"
            @update:value="setAdminUp"
          />
        </div>
        <span class="form-hint">{{ t("netset.fact_admin_hint") }}</span>
      </div>
    </div>

    <IfaceAddressCard
      :node="node"
      :readonly="readonly"
      @refresh="emit('refresh')"
    />

    <div class="form-group">{{ t("netset.section_wiring") }}</div>

    <div v-if="isBridge" class="ifc-wire">
      <div class="ifc-wire__head">
        <span>{{ t("netset.members_title") }}</span>
        <span class="ifc-wire__desc">{{ t("netset.members_desc") }}</span>
      </div>
      <div v-if="members.length" class="ifc-ports">
        <div v-for="port in members" :key="port.name" class="ifc-port">
          <span class="ifc-port__n">{{ port.name }}</span>
          <span class="list-chip">{{ portRole(port) }}</span>
          <button
            type="button"
            class="list-act is-muted ifc-port__act"
            :disabled="readonly || memberBusy === port.name"
            @click="removeMember(port)"
          >
            {{ t("netset.remove_member") }}
          </button>
        </div>
      </div>
      <div v-else class="ifc-wire__empty">{{ t("netset.members_empty") }}</div>

      <div class="ifc-wire__head">
        <span>{{ t("netset.available_ports") }}</span>
      </div>
      <div v-if="availablePorts.length" class="ifc-ports">
        <div v-for="port in availablePorts" :key="port.name" class="ifc-port">
          <span class="ifc-port__n">{{ port.name }}</span>
          <span class="list-chip">{{ portRole(port) }}</span>
          <span v-if="port.controller_name" class="ifc-port__p">
            {{ port.controller_name }}
          </span>
          <button
            type="button"
            class="list-act ifc-port__act"
            :disabled="readonly || memberBusy === port.name"
            @click="addMember(port)"
          >
            {{ t("netset.add_member") }}
          </button>
        </div>
      </div>
      <div v-else class="ifc-wire__empty">
        {{ t("netset.available_ports_empty") }}
      </div>
    </div>

    <div v-else-if="isMember" class="ifc-wire">
      <div class="ifc-wire__head">
        <span>{{ t("netset.parent_members_title") }}</span>
        <span class="ifc-wire__desc">{{
          t("netset.parent_members_desc")
        }}</span>
      </div>
      <div class="ifc-ports">
        <div v-if="parent" class="ifc-port">
          <span class="ifc-port__n">{{ parent.name }}</span>
          <span class="list-chip">{{ portRole(parent) }}</span>
          <span class="ifc-port__p">{{ t("netset.member_of_bridge") }}</span>
          <button
            type="button"
            class="list-act ifc-port__act"
            @click="emit('select', parent)"
          >
            {{ t("netset.open_bridge") }}
          </button>
        </div>
        <div v-for="port in siblings" :key="port.name" class="ifc-port">
          <span class="ifc-port__n">{{ port.name }}</span>
          <span class="list-chip">{{ portRole(port) }}</span>
          <span class="ifc-port__p">{{ t("netset.sibling_member") }}</span>
          <button
            type="button"
            class="list-act ifc-port__act"
            @click="emit('select', port)"
          >
            {{ t("netset.open_port") }}
          </button>
        </div>
      </div>
      <div v-if="!siblings.length" class="ifc-wire__empty">
        {{ t("netset.no_siblings") }}
      </div>
      <div class="ifc-wire__note">{{ t("netset.member_edit_hint") }}</div>
    </div>

    <div v-else-if="vlanParentName" class="ifc-wire">
      <div class="ifc-wire__head">
        <span>{{ t("netset.vlan_parent_title") }}</span>
        <span class="ifc-wire__desc">{{ t("netset.vlan_parent_desc") }}</span>
      </div>
      <div class="ifc-ports">
        <div v-if="vlanParent" class="ifc-port">
          <span class="ifc-port__n">{{ vlanParent.name }}</span>
          <span class="list-chip">{{ portRole(vlanParent) }}</span>
          <span class="ifc-port__p">{{ t("netset.vlan_parent_chip") }}</span>
          <button
            type="button"
            class="list-act ifc-port__act"
            @click="emit('select', vlanParent)"
          >
            {{ t("netset.open_port") }}
          </button>
        </div>
        <div v-for="port in vlanSiblings" :key="port.name" class="ifc-port">
          <span class="ifc-port__n">{{ port.name }}</span>
          <span class="list-chip">VLAN</span>
          <span class="ifc-port__p">{{ t("netset.vlan_sibling_chip") }}</span>
          <button
            type="button"
            class="list-act ifc-port__act"
            @click="emit('select', port)"
          >
            {{ t("netset.open_port") }}
          </button>
        </div>
      </div>
      <div v-if="!vlanParent" class="ifc-wire__empty">
        {{ t("netset.vlan_parent_missing", { name: vlanParentName }) }}
      </div>
      <div class="ifc-wire__note">{{ t("netset.vlan_edit_hint") }}</div>
    </div>

    <div v-else-if="childVlans.length" class="ifc-wire">
      <div class="ifc-wire__head">
        <span>{{ t("netset.child_vlan_title") }}</span>
        <span class="ifc-wire__desc">{{ t("netset.child_vlan_desc") }}</span>
      </div>
      <div class="ifc-ports">
        <div v-for="port in childVlans" :key="port.name" class="ifc-port">
          <span class="ifc-port__n">{{ port.name }}</span>
          <span class="list-chip">VLAN</span>
          <span class="ifc-port__p">{{ t("netset.child_vlan_chip") }}</span>
          <button
            type="button"
            class="list-act ifc-port__act"
            @click="emit('select', port)"
          >
            {{ t("netset.open_port") }}
          </button>
        </div>
      </div>
      <div class="ifc-wire__note">{{ t("netset.child_vlan_hint") }}</div>
    </div>

    <div v-else class="ifc-wire__empty ifc-wire__empty--alone">
      {{ t("netset.wiring_standalone") }}
    </div>

    <div class="form-group">{{ t("netset.section_cpu") }}</div>
    <div class="ifc-wire">
      <div class="ifc-wire__head">
        <span>{{ t("netset.cpu_balance_title") }}</span>
        <span class="ifc-wire__desc">{{ t("netset.cpu_balance_hint") }}</span>
      </div>
      <button
        type="button"
        class="list-act ifc-wire__act"
        :disabled="readonly"
        @click="cpu_balance_show = true"
      >
        {{ t("netset.cpu_balance_open") }}
      </button>
    </div>

    <div class="form-group">{{ t("netset.section_services") }}</div>
    <section class="ifsettings-services">
      <InterfaceServices
        :key="node.name"
        :node="node"
        :list="true"
        :app-managed="appMap.has(node.name)"
        :readonly="readonly"
        @refresh="emit('refresh')"
      />
    </section>

    <div v-if="canDelete" class="ifc-danger">
      <span class="ifc-danger__t">{{ t("netset.danger_hint") }}</span>
      <button
        type="button"
        class="list-act ifc-danger__act"
        :disabled="deleting"
        @click="confirmDelete"
      >
        {{ t("netset.delete") }}
      </button>
    </div>

    <IfaceCpuSoftBalance
      v-model:show="cpu_balance_show"
      :iface_name="node.name"
    />
  </div>
</template>

<style scoped>
/* 这个组件只被 `/net-settings` 右栏（620）引用一次，字段行因此恒为单列：
 * v0-form.css 的两列是页级形态（`html[data-skin="hig"] .pg-page .form-grid`，0,3,1），
 * 620 里放两列会把标签与值各压成 294，必须在这里压回一列。
 * 组件内仍写 hig 令牌名，值统一到 v0 口径（继承进子组件，地址卡一并换色）。 */
.ifsettings {
  display: flex;
  flex-direction: column;
  container-type: inline-size;
  --hig-text: var(--v0-txt);
  --hig-text2: var(--v0-mut);
  --hig-text3: var(--v0-faint);
  --hig-separator: var(--v0-line);
  --hig-field: var(--v0-line2);
  --hig-card: var(--v0-panel);
  --hig-accent: var(--v0-acc);
  --hig-r-ctl: 10px;
  --hig-r-card: 16px;
}
.ifsettings .form-grid {
  grid-template-columns: minmax(0, 1fr) !important;
}
.ifsettings-banner {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  border: 1px solid
    color-mix(in srgb, var(--hig-accent) 28%, var(--hig-separator));
  border-radius: var(--hig-r-card);
  background: color-mix(in srgb, var(--hig-accent) 7%, var(--hig-card));
  color: var(--hig-text2);
  font-size: 11.5px;
}
.ifsettings-banner strong {
  color: var(--hig-text);
}

/* 接线：一个接口与其他端口的关系。端口名 + 角色 + 一句关系，右缘一个文字链。
 * 原先是 190px 的卡网格，620 里每行三个卡、动作按钮各占一列，读起来像按钮墙。 */
.ifc-wire {
  display: flex;
  flex-direction: column;
}
.ifc-wire__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 8px;
  min-height: 28px;
  height: auto;
  color: var(--v0-mut);
  font-size: 12px;
  font-weight: 600;
}
.ifc-wire__desc {
  min-width: 0;
  overflow: visible;
  color: var(--v0-faint);
  font-size: 11px;
  font-weight: 400;
  line-height: 16px;
  text-overflow: clip;
  white-space: normal;
}
.ifc-wire__act {
  align-self: flex-start;
  margin-top: 2px;
}
.ifc-ports {
  display: flex;
  flex-direction: column;
}
.ifc-port {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 40px;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
.ifc-ports > .ifc-port:last-child {
  border-bottom: 0;
}
.ifc-port__n {
  flex: 0 0 auto;
  color: var(--v0-txt);
  font-size: 12.5px;
  font-weight: 600;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}
.ifc-port__p {
  overflow: hidden;
  color: var(--v0-faint);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ifc-port__act {
  flex: 0 0 auto;
  margin-left: auto;
}
.ifc-wire__empty {
  padding: 12px 0 4px;
  color: var(--v0-faint);
  font-size: 11.5px;
  line-height: 18px;
}
.ifc-wire__empty--alone {
  padding: 4px 0 0;
}
.ifc-wire__note {
  margin-top: 4px;
  color: var(--v0-faint);
  font-size: 11px;
  line-height: 16px;
}

/* 服务：沿用 §3-18 的 chip 卡。实测 586 内容宽落 2 列、1118（单列档）落 3 列，
 * 由 `InterfaceServices` 自身按最小卡宽均分，这里只压掉卡壳厚度与图标。 */
.ifsettings-services :deep(.service-list) {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  padding: 0;
  border: 0;
}
.ifsettings-services :deep(.service-list h4) {
  display: none;
}
.ifsettings-services :deep(.service-row) {
  height: auto;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding: 9px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  text-align: start;
}
.ifsettings-services :deep(.service-row + .service-row) {
  border-top: 1px solid var(--hig-separator);
}
.ifsettings-services :deep(.service-row .n-icon) {
  display: none;
}

/* 危险区：对象级删除收在最后一行，段头只留轻动作（§3-9）。
 * 一屏只有这一处红（C5）；`.list-act.is-danger` 默认是 mut、悬停才红，
 * 这里直接给红——删除是这一屏唯一的破坏性动作，藏在悬停里等于没有。 */
.ifc-danger {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
}
.ifc-danger__t {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--v0-faint);
  font-size: 11px;
  line-height: 16px;
}
.ifc-danger__act {
  flex: 0 0 auto;
  color: var(--v0-bad, #b91c1c);
}
@container (max-width: 720px) {
  .ifsettings-services :deep(.service-list) {
    grid-template-columns: minmax(0, 1fr);
  }

  /* 窄容器（右栏 620、内容 586）放不下「标签 120 + 控件 300 + 说明」同一行：
   * `form-hint` 是 flex:1 1 auto、`form-ctl` 是 flex:0 1 300，空间不足时两者按比例
   * 一起收缩 —— 实测归属下拉被压到 186 宽（「未分配接口」这类值装不下），开关行
   * 控件宽 275/210 各行不一。窄容器里把说明换到第二行、缩进到控件起点，控件锁 300。
   * 宽档（单列 1440 的 1118 内容宽）不触发，仍是单行三段式。
   * 必须用 `:deep()`：地址卡（`IfaceAddressCard.vue`）的字段行属于子组件，
   * 不带本组件的 data-v 标记，普通 scoped 选择器匹配不到它。 */
  .ifsettings :deep(.form-row:has(.form-hint)) {
    flex-wrap: wrap;
    align-items: flex-start;
    padding-top: 12px;
    padding-bottom: 12px;
  }
  .ifsettings :deep(.form-row:has(.form-hint) .form-label) {
    line-height: 40px;
  }
  .ifsettings :deep(.form-row:has(.form-hint) .form-ctl) {
    flex: 0 0 300px;
  }
  /* 说明宽度要扣掉缩进，否则 100% + 131 会横向溢出（实测 586 行溢出到 717）。 */
  .ifsettings :deep(.form-row:has(.form-hint) .form-hint) {
    flex: 0 0 calc(100% - 131px);
    margin-left: 131px;
    margin-top: 2px;
  }
}
</style>
