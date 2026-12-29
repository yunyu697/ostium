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
  <section class="addrblock">
    <div class="form-group">
      {{ t("netset.section_address") }}
      <span v-if="readonly" class="form-group__act pg-note">{{
        t("netset.readonly_app")
      }}</span>
    </div>

    <div class="form-grid">
      <div class="form-row">
        <span class="form-label">{{ t("netset.address_mode") }}</span>
        <div class="form-ctl addr-mode">
          <n-select
            :value="form.ip_model.t"
            :options="modes"
            :disabled="readonly"
            @update:value="selectMode"
          />
        </div>
        <span v-if="modeHint" class="form-hint">{{ modeHint }}</span>
      </div>

      <div class="form-row">
        <span class="form-label">{{ t("netset.address_enabled") }}</span>
        <div class="form-ctl">
          <n-switch v-model:value="form.enable" :disabled="readonly" />
        </div>
        <span class="form-hint">{{ t("netset.address_enabled_hint") }}</span>
      </div>

      <template v-if="form.ip_model.t === 'static'">
        <div class="form-row">
          <span class="form-label">{{ t("interface.static_ip") }}</span>
          <div class="form-ctl is-auto">
            <IpEdit
              v-model:ip="form.ip_model.ipv4"
              v-model:mask="form.ip_model.ipv4_mask"
            />
          </div>
        </div>
        <template v-if="node.zone_type === 'wan'">
          <div class="form-row">
            <span class="form-label">{{
              t("interface.set_default_route")
            }}</span>
            <div class="form-ctl">
              <n-switch
                v-model:value="form.ip_model.default_router"
                :disabled="readonly"
              />
            </div>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("interface.route_ip") }}</span>
            <div class="form-ctl is-auto">
              <IpEdit v-model:ip="form.ip_model.default_router_ip" />
            </div>
          </div>
        </template>
      </template>

      <template v-else-if="form.ip_model.t === 'pppoe'">
        <div class="form-row">
          <span class="form-label">{{ t("interface.username") }}</span>
          <div class="form-ctl">
            <n-input
              v-model:value="form.ip_model.username"
              :disabled="readonly"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("interface.password") }}</span>
          <div class="form-ctl">
            <n-input
              v-model:value="form.ip_model.password"
              type="password"
              show-password-on="click"
              :disabled="readonly"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("interface.set_default_route") }}</span>
          <div class="form-ctl">
            <n-switch
              v-model:value="form.ip_model.default_router"
              :disabled="readonly"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("interface.mtu") }}</span>
          <div class="form-ctl addr-num">
            <n-input-number
              v-model:value="form.ip_model.mtu"
              :min="576"
              :max="1492"
              :disabled="readonly"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("interface.ac_name") }}</span>
          <div class="form-ctl">
            <n-input
              v-model:value="form.ip_model.ac_name"
              :disabled="readonly"
            />
          </div>
        </div>
      </template>

      <template v-else-if="form.ip_model.t === 'dhcpclient'">
        <div class="form-row">
          <span class="form-label">{{ t("interface.set_default_route") }}</span>
          <div class="form-ctl">
            <n-switch
              v-model:value="form.ip_model.default_router"
              :disabled="readonly"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("netset.address_hostname") }}</span>
          <div class="form-ctl">
            <n-input
              v-model:value="form.ip_model.hostname"
              :disabled="readonly"
            />
          </div>
        </div>
      </template>
    </div>

    <div class="addr-foot">
      <span class="addr-stat">
        {{
          link ? t("netset.address_link_bound") : t("netset.address_link_new")
        }}
      </span>
      <span v-if="error" class="addr-err">{{ error }}</span>
      <n-button
        class="addr-save"
        :loading="saving"
        :disabled="readonly || !loaded"
        @click="save"
        >{{ saving ? t("netset.saving") : t("netset.save") }}</n-button
      >
    </div>
  </section>
</template>

<style scoped>
/* 地址段与「身份」组同形：组标题 + 单列字段行。原来两列 grid 是按视口断点排的，
 * 进 620 右栏后每列只剩 294，IP 与掩码挤在一行；这里恒为单列（理由同 IfaceSettingsForm）。 */
.addrblock {
  display: flex;
  flex-direction: column;
}
.addrblock .form-grid {
  grid-template-columns: minmax(0, 1fr) !important;
}
.addr-num {
  flex: 0 0 160px;
}
/* 存线：绑定状态在左、保存键在右。本页唯一主色是 SQM「应用并测试」，
 * 这里的保存是次动作，用有轮廓的默认键（不是 primary）。 */
.addr-foot {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 10px;
}
.addr-stat {
  color: var(--v0-faint, #98a1ad);
  font-size: 11px;
}
.addr-err {
  overflow: hidden;
  color: var(--v0-bad, #b91c1c);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.addr-save {
  flex: 0 0 auto;
  margin-left: auto;
}
</style>
