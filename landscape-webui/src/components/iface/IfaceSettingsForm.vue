<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage, useDialog } from "naive-ui";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import AppIcon from "@/components/icons/AppIcon.vue";
import InterfaceServices from "@/components/topology/InterfaceServices.vue";
import IfaceAddressCard from "@/components/iface/IfaceAddressCard.vue";
import {
  add_controller,
  change_iface_boot_status,
  change_iface_status,
  change_zone,
  delete_bridge,
  delete_vlan,
} from "@/api/network";
import type { NetDev } from "@/lib/network/dev";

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

const zoneBusy = ref(false);
const bootBusy = ref(false);
const statusBusy = ref(false);
const memberBusy = ref<string | null>(null);
const deleting = ref(false);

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
    await change_zone({ iface_name: props.node.name, zone });
    emit("refresh");
  } catch (e: any) {
    message.error(
      t("netset.fact_save_failed", {
        message: e?.response?.data?.message || e?.message || "",
      }),
    );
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
  } catch (e: any) {
    message.error(
      t("netset.fact_save_failed", {
        message: e?.response?.data?.message || e?.message || "",
      }),
    );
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
  } catch (e: any) {
    message.error(
      t("netset.fact_save_failed", {
        message: e?.response?.data?.message || e?.message || "",
      }),
    );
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
    message.error(
      t("netset.delete_iface_failed", {
        message: e?.response?.data?.message || e?.message || "",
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

    <div class="ifsettings-grid">
      <section class="ifsec">
        <div class="ifsec-head">
          <div>
            <h4>{{ t("netset.section_identity") }}</h4>
          </div>
          <n-button
            v-if="canDelete"
            class="ifsec-del"
            size="tiny"
            quaternary
            type="error"
            :loading="deleting"
            @click="confirmDelete"
            >{{ t("netset.delete") }}</n-button
          >
        </div>

        <div class="id-facts">
          <div>
            <span>{{ t("netset.fact_name") }}</span>
            <b class="mono">{{ node.name }}</b>
          </div>
          <div>
            <span>{{ t("netset.fact_type") }}</span>
            <b>{{ typeLabel() }}</b>
          </div>
          <div>
            <span>{{ t("netset.fact_index") }}</span>
            <b class="mono">{{ node.index }}</b>
          </div>
          <div>
            <span>{{ t("netset.fact_mac") }}</span>
            <b class="mono">{{ node.mac ?? "—" }}</b>
          </div>
        </div>

        <div class="id-controls">
          <label>
            <span>{{ t("netset.fact_zone") }}</span>
            <n-select
              size="small"
              :value="node.zone_type"
              :options="zoneOptions"
              :loading="zoneBusy"
              :disabled="readonly"
              @update:value="setZone"
            />
          </label>
          <label class="id-switch">
            <span>{{ t("netset.fact_boot") }}</span>
            <n-switch
              size="small"
              :value="node.enable_in_boot"
              :loading="bootBusy"
              :disabled="readonly"
              @update:value="setBoot"
            />
          </label>
          <label class="id-switch">
            <span>{{ t("netset.fact_admin") }}</span>
            <n-switch
              size="small"
              :value="node.dev_status.t === 'up'"
              :loading="statusBusy"
              :disabled="readonly"
              @update:value="setAdminUp"
            />
          </label>
        </div>
      </section>

      <IfaceAddressCard
        :node="node"
        :readonly="readonly"
        @refresh="emit('refresh')"
      />
    </div>

    <section class="ifsec">
      <div class="ifsec-head">
        <div>
          <h4>{{ t("netset.section_wiring") }}</h4>
        </div>
      </div>

      <div v-if="isBridge" class="member-block">
        <div class="member-head">
          <b>{{ t("netset.members_title") }}</b>
          <span>{{ t("netset.members_desc") }}</span>
        </div>
        <div v-if="members.length" class="member-grid">
          <div v-for="port in members" :key="port.name" class="member-port on">
            <div class="member-port__id">
              <span class="mono">{{ port.name }}</span>
              <span class="member-port__chip">{{ portRole(port) }}</span>
            </div>
            <n-button
              size="tiny"
              secondary
              :loading="memberBusy === port.name"
              :disabled="readonly"
              @click="removeMember(port)"
              >{{ t("netset.remove_member") }}</n-button
            >
          </div>
        </div>
        <div v-else class="member-empty">{{ t("netset.members_empty") }}</div>

        <div class="member-sub">{{ t("netset.available_ports") }}</div>
        <div v-if="availablePorts.length" class="member-grid">
          <div
            v-for="port in availablePorts"
            :key="port.name"
            class="member-port"
          >
            <div class="member-port__id">
              <span class="mono">{{ port.name }}</span>
              <span class="member-port__chip">{{ portRole(port) }}</span>
              <span v-if="port.controller_name" class="member-port__parent">
                {{ port.controller_name }}
              </span>
            </div>
            <n-button
              size="tiny"
              tertiary
              :loading="memberBusy === port.name"
              :disabled="readonly"
              @click="addMember(port)"
              >{{ t("netset.add_member") }}</n-button
            >
          </div>
        </div>
        <div v-else class="member-empty">
          {{ t("netset.available_ports_empty") }}
        </div>
      </div>

      <div v-else-if="isMember" class="member-block">
        <div class="member-head">
          <b>{{ t("netset.parent_members_title") }}</b>
          <span>{{ t("netset.parent_members_desc") }}</span>
        </div>
        <div class="member-grid">
          <button
            v-if="parent"
            type="button"
            class="member-port on"
            @click="emit('select', parent)"
          >
            <div class="member-port__id">
              <span class="mono">{{ parent.name }}</span>
              <span class="member-port__chip">{{ portRole(parent) }}</span>
              <span class="member-port__parent">{{
                t("netset.member_of_bridge")
              }}</span>
            </div>
            <span class="member-arrow">{{ t("netset.open_bridge") }}</span>
          </button>
          <button
            v-for="port in siblings"
            :key="port.name"
            type="button"
            class="member-port"
            @click="emit('select', port)"
          >
            <div class="member-port__id">
              <span class="mono">{{ port.name }}</span>
              <span class="member-port__chip">{{ portRole(port) }}</span>
              <span class="member-port__parent">{{
                t("netset.sibling_member")
              }}</span>
            </div>
            <span class="member-arrow">{{ t("netset.open_port") }}</span>
          </button>
        </div>
        <div v-if="!siblings.length" class="member-empty">
          {{ t("netset.no_siblings") }}
        </div>
        <div class="member-safety">{{ t("netset.member_edit_hint") }}</div>
      </div>

      <div v-else-if="vlanParentName" class="member-block">
        <div class="member-head">
          <b>{{ t("netset.vlan_parent_title") }}</b>
          <span>{{ t("netset.vlan_parent_desc") }}</span>
        </div>
        <div class="member-grid">
          <button
            v-if="vlanParent"
            type="button"
            class="member-port on"
            @click="emit('select', vlanParent)"
          >
            <div class="member-port__id">
              <span class="mono">{{ vlanParent.name }}</span>
              <span class="member-port__chip">{{ portRole(vlanParent) }}</span>
              <span class="member-port__parent">{{
                t("netset.vlan_parent_chip")
              }}</span>
            </div>
            <span class="member-arrow">{{ t("netset.open_port") }}</span>
          </button>
          <button
            v-for="port in vlanSiblings"
            :key="port.name"
            type="button"
            class="member-port"
            @click="emit('select', port)"
          >
            <div class="member-port__id">
              <span class="mono">{{ port.name }}</span>
              <span class="member-port__chip">VLAN</span>
              <span class="member-port__parent">{{
                t("netset.vlan_sibling_chip")
              }}</span>
            </div>
            <span class="member-arrow">{{ t("netset.open_port") }}</span>
          </button>
        </div>
        <div v-if="!vlanParent" class="member-empty">
          {{ t("netset.vlan_parent_missing", { name: vlanParentName }) }}
        </div>
        <div class="member-safety">{{ t("netset.vlan_edit_hint") }}</div>
      </div>

      <div v-else-if="childVlans.length" class="member-block">
        <div class="member-head">
          <b>{{ t("netset.child_vlan_title") }}</b>
          <span>{{ t("netset.child_vlan_desc") }}</span>
        </div>
        <div class="member-grid">
          <button
            v-for="port in childVlans"
            :key="port.name"
            type="button"
            class="member-port"
            @click="emit('select', port)"
          >
            <div class="member-port__id">
              <span class="mono">{{ port.name }}</span>
              <span class="member-port__chip">VLAN</span>
              <span class="member-port__parent">{{
                t("netset.child_vlan_chip")
              }}</span>
            </div>
            <span class="member-arrow">{{ t("netset.open_port") }}</span>
          </button>
        </div>
        <div class="member-safety">{{ t("netset.child_vlan_hint") }}</div>
      </div>

      <div v-else class="member-empty member-empty--standalone">
        {{ t("netset.wiring_standalone") }}
      </div>
    </section>

    <section class="ifsec ifsec--services">
      <div class="ifsec-head">
        <div>
          <h4>{{ t("netset.section_services") }}</h4>
        </div>
      </div>
      <InterfaceServices
        :key="node.name"
        :node="node"
        :list="true"
        :app-managed="appMap.has(node.name)"
        :readonly="readonly"
        @refresh="emit('refresh')"
      />
    </section>
  </div>
</template>

<style scoped>
/* 本组件原先按视口宽度做响应式（1100/900），但它在 /net-settings 右栏只拿到 620 宽，
 * 视口 2560 时两列仍旧并排，身份事实与控件全被压成错位。改为容器响应：
 * 以自身内容盒宽度判断档位，码放位置换宿主不再重演。 */
.ifsettings {
  display: flex;
  flex-direction: column;
  gap: 12px;
  container-type: inline-size;
  /* 组件内仍写 hig 令牌名，值统一到 v0 口径（继承进子组件，地址卡一并换色）。 */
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
.ifsettings-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
  gap: 20px 28px;
}
.ifsec {
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
}
.ifsec-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-bottom: 12px;
}
.ifsec-head h4 {
  margin: 0;
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 600;
}
.ifsec-head p {
  margin: 3px 0 0;
  color: var(--hig-text3);
  font-size: 11px;
}
.ifsec-del {
  margin-left: auto;
}
.id-facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px 12px;
}
.id-facts div {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.id-facts span {
  color: var(--hig-text3);
  font-size: 11.5px;
}
.id-facts b {
  overflow: hidden;
  color: var(--hig-text);
  font-size: 12.5px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.id-controls {
  display: grid;
  grid-template-columns: minmax(0, 1.4fr) repeat(2, minmax(0, 1fr));
  gap: 10px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--hig-separator);
}
.id-controls label {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}
.id-controls label > span {
  color: var(--hig-text2);
  font-size: 11.5px;
}
.id-controls .id-switch {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
}
.member-block {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.member-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.member-head b {
  color: var(--hig-text);
  font-size: 12.5px;
  font-weight: 600;
}
.member-head span {
  color: var(--hig-text3);
  font-size: 11px;
}
.member-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
  gap: 8px;
}
.member-port {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.member-port.on {
  border-color: color-mix(in srgb, var(--hig-accent) 32%, var(--hig-separator));
}
.member-port__id {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
}
.member-port__id .mono {
  color: var(--hig-text);
  font-size: 12px;
  font-weight: 600;
}
.member-port__chip {
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--hig-card);
  color: var(--hig-text3);
  font-size: 9.5px;
}
.member-port__parent {
  color: var(--hig-text3);
  font-size: 10px;
}
.member-arrow {
  flex: none;
  color: var(--hig-accent);
  font-size: 10.5px;
}
.member-empty {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 11.5px;
}
.member-empty--standalone {
  margin-top: 2px;
}
.member-sub {
  padding-top: 10px;
  border-top: 1px dashed var(--hig-separator);
  color: var(--hig-text2);
  font-size: 11.5px;
  font-weight: 600;
}
.member-safety {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.55;
}
.ifsec--services :deep(.service-list) {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  padding: 0;
  border: 0;
}
.ifsec--services :deep(.service-list h4) {
  display: none;
}
.ifsec--services :deep(.service-row) {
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
.ifsec--services :deep(.service-row + .service-row) {
  border-top: 1px solid var(--hig-separator);
}
.ifsec--services :deep(.service-row .n-icon) {
  display: none;
}
/* 容器档位：≤980 单列（右栏 620 落在这里），≤720 值区再压字号与列数。 */
@container (max-width: 980px) {
  .ifsettings-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
  }
  .id-controls {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .id-controls label:first-child {
    grid-column: 1 / -1;
  }
  .ifsec--services :deep(.service-list) {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@container (max-width: 720px) {
  .ifsec--services :deep(.service-list) {
    grid-template-columns: minmax(0, 1fr);
  }
  .id-controls {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
