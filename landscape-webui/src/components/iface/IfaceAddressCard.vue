<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import IpEdit from "@/components/IpEdit.vue";
import {
  apply_ip_form,
  default_ethernet_link,
  IpConfigForm,
  ip_form_from_link,
  WanIpMode,
} from "@/lib/wan/wan_link";
import { create_wan_link, update_wan_link } from "@/api/services/wan_link";
import { useWanLinkStore } from "@/stores/wan_link";
import type { NetDev } from "@/lib/network/dev";

const props = defineProps<{
  node: NetDev;
  readonly?: boolean;
}>();

const emit = defineEmits<{ refresh: [] }>();

const { t } = useI18n();
const wan = useWanLinkStore();

const form = ref<IpConfigForm>(new IpConfigForm());
const saving = ref(false);
const error = ref("");
const loaded = ref(false);

const link = computed(() => wan.RESOLVE_NODE_LINK(props.node.name).value);

const modes = computed(() => {
  const base = [
    { label: t("interface.mode_none"), value: WanIpMode.Nothing },
    { label: t("interface.mode_static"), value: WanIpMode.Static },
  ];
  if (props.node.zone_type === IfaceZoneType.wan) {
    base.push(
      { label: t("interface.mode_pppoe_native"), value: WanIpMode.PPPoE },
      { label: t("interface.mode_dhcp_client"), value: WanIpMode.DHCPClient },
    );
  }
  return base;
});

const modeHint = computed(() => {
  const current = form.value.ip_model.t;
  if (current === WanIpMode.PPPoE) {
    return t("interface.pppoe_native_warn_1");
  }
  if (current === WanIpMode.DHCPClient) {
    return t("interface.dhcp_warn");
  }
  return "";
});

async function load() {
  loaded.value = false;
  await wan.UPDATE_INFO();
  const current = wan.RESOLVE_NODE_LINK(props.node.name).value;
  form.value = current
    ? ip_form_from_link(current)
    : new IpConfigForm({ iface_name: props.node.name });
  loaded.value = true;
  error.value = "";
}

watch(() => props.node.index, load, { immediate: true });

function selectMode(value: WanIpMode) {
  if (value === WanIpMode.Nothing) {
    form.value.ip_model = { t: WanIpMode.Nothing };
  } else if (value === WanIpMode.Static) {
    form.value.ip_model = {
      t: WanIpMode.Static,
      default_router_ip: "0.0.0.0",
      default_router: false,
      ipv4: "0.0.0.0",
      ipv4_mask: 24,
      ipv6: null,
    };
  } else if (value === WanIpMode.PPPoE) {
    form.value.ip_model = {
      t: WanIpMode.PPPoE,
      default_router: false,
      username: "",
      password: "",
      mtu: 1492,
      ac_name: null,
    };
  } else if (value === WanIpMode.DHCPClient) {
    form.value.ip_model = {
      t: WanIpMode.DHCPClient,
      default_router: false,
      hostname: null,
      custome_opts: [],
    };
  }
}

async function save() {
  if (props.readonly || saving.value) return;
  saving.value = true;
  error.value = "";
  try {
    const target = link.value ?? default_ethernet_link(props.node.name);
    apply_ip_form(target, form.value);
    if (target.is_new()) {
      await create_wan_link(target);
    } else {
      await update_wan_link(target);
    }
    await wan.UPDATE_INFO();
    emit("refresh");
  } catch (e: any) {
    error.value =
      e?.response?.data?.message ||
      e?.message ||
      t("netset.address_save_failed");
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <section class="ifsec">
    <div class="ifsec-head">
      <div>
        <h4>{{ t("netset.section_address") }}</h4>
      </div>
      <span v-if="readonly" class="ifsec-lock">{{
        t("netset.readonly_app")
      }}</span>
    </div>

    <div class="addr-grid">
      <label class="addr-field">
        <span>{{ t("netset.address_mode") }}</span>
        <n-select
          :value="form.ip_model.t"
          :options="modes"
          :disabled="readonly"
          @update:value="selectMode"
        />
      </label>

      <label class="addr-field">
        <span>{{ t("netset.address_enabled") }}</span>
        <n-switch v-model:value="form.enable" :disabled="readonly" />
      </label>
    </div>

    <div v-if="modeHint" class="addr-hint">{{ modeHint }}</div>

    <div
      v-if="form.ip_model.t === 'static'"
      class="addr-grid addr-grid--static"
    >
      <label class="addr-field addr-field--wide">
        <span>{{ t("interface.static_ip") }}</span>
        <IpEdit
          v-model:ip="form.ip_model.ipv4"
          v-model:mask="form.ip_model.ipv4_mask"
        />
      </label>
      <template v-if="node.zone_type === 'wan'">
        <label class="addr-field">
          <span>{{ t("interface.set_default_route") }}</span>
          <n-switch
            v-model:value="form.ip_model.default_router"
            :disabled="readonly"
          />
        </label>
        <label class="addr-field">
          <span>{{ t("interface.route_ip") }}</span>
          <IpEdit v-model:ip="form.ip_model.default_router_ip" />
        </label>
      </template>
    </div>

    <div v-else-if="form.ip_model.t === 'pppoe'" class="addr-grid">
      <label class="addr-field">
        <span>{{ t("interface.username") }}</span>
        <n-input v-model:value="form.ip_model.username" :disabled="readonly" />
      </label>
      <label class="addr-field">
        <span>{{ t("interface.password") }}</span>
        <n-input
          v-model:value="form.ip_model.password"
          type="password"
          show-password-on="click"
          :disabled="readonly"
        />
      </label>
      <label class="addr-field">
        <span>{{ t("interface.set_default_route") }}</span>
        <n-switch
          v-model:value="form.ip_model.default_router"
          :disabled="readonly"
        />
      </label>
      <label class="addr-field">
        <span>{{ t("interface.mtu") }}</span>
        <n-input-number
          v-model:value="form.ip_model.mtu"
          :min="576"
          :max="1492"
          :disabled="readonly"
          style="width: 100%"
        />
      </label>
      <label class="addr-field addr-field--wide">
        <span>{{ t("interface.ac_name") }}</span>
        <n-input v-model:value="form.ip_model.ac_name" :disabled="readonly" />
      </label>
    </div>

    <div v-else-if="form.ip_model.t === 'dhcpclient'" class="addr-grid">
      <label class="addr-field">
        <span>{{ t("interface.set_default_route") }}</span>
        <n-switch
          v-model:value="form.ip_model.default_router"
          :disabled="readonly"
        />
      </label>
      <label class="addr-field">
        <span>{{ t("netset.address_hostname") }}</span>
        <n-input v-model:value="form.ip_model.hostname" :disabled="readonly" />
      </label>
    </div>

    <div class="addr-foot">
      <span class="addr-stat">
        {{
          link ? t("netset.address_link_bound") : t("netset.address_link_new")
        }}
      </span>
      <span class="pg-sp" />
      <span v-if="error" class="addr-err">{{ error }}</span>
      <n-button
        class="addr-save"
        size="small"
        type="primary"
        :loading="saving"
        :disabled="readonly || !loaded"
        @click="save"
        >{{ saving ? t("netset.saving") : t("netset.save") }}</n-button
      >
    </div>
  </section>
</template>

<style scoped>
.ifsec {
  padding: 14px 16px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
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
.ifsec-lock {
  margin-left: auto;
  color: var(--hig-text3);
  font-size: 10.5px;
}
.addr-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}
.addr-grid--static {
  margin-top: 10px;
}
.addr-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}

.addr-field:has(.n-switch) {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
}
.addr-field--wide {
  grid-column: 1 / -1;
}
.addr-field > span {
  color: var(--hig-text2);
  font-size: 11px;
}
.addr-hint {
  margin-top: 10px;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--hig-field);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 1.55;
}
.addr-foot {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 12px;
}
.addr-stat {
  color: var(--hig-text3);
  font-size: 11px;
}
.addr-save {
  margin-left: auto;
}
.addr-err {
  color: var(--hig-danger, #d64545);
  font-size: 11px;
}
@media (max-width: 900px) {
  .addr-grid {
    grid-template-columns: 1fr;
  }
}
</style>
