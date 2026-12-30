<script setup lang="ts">
import { useZoneChange } from "@/lib/network/zoneChange";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import type { ZoneChangePreview } from "@landscape-router/types/api/schemas";
import IfaceDisableGuardModal from "@/components/iface/IfaceDisableGuardModal.vue";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const { preview, submitZoneChange } = useZoneChange();

const showModal = defineModel<boolean>("show", { required: true });
const emit = defineEmits(["refresh"]);

const iface_info = defineProps<{
  iface_name: string;
  zone: IfaceZoneType;
}>();

const spin = ref(false);
const temp_zone = ref(iface_info.zone);
// 这个口承载当前面板会话时，本弹窗就是「看过断线说明」的现场，不再叠第二个确认框
const lockout = ref<ZoneChangePreview | null>(null);
const lockout_inline = computed(() => {
  const impact = lockout.value;
  if (!impact) return "";
  return t("interface.zone_change_lockout_inline", {
    addresses: impact.addresses.length ? impact.addresses.join(", ") : "—",
    source: impact.source,
  });
});
const disable_guard_modal = ref<InstanceType<
  typeof IfaceDisableGuardModal
> | null>(null);

async function chageIfaceZone() {
  const action = async () => {
    spin.value = true;
    try {
      await submitZoneChange(
        { ifaceName: iface_info.iface_name, zone: temp_zone.value },
        { alreadyConfirmed: true },
      );
      // TODO 调用 拓扑刷新
      emit("refresh");
      showModal.value = false;
    } catch (error) {
    } finally {
      spin.value = false;
    }
  };

  if (disable_guard_modal.value) {
    await disable_guard_modal.value.check_and_execute(action);
  } else {
    await action();
  }
}

function reflush_zone() {
  temp_zone.value = iface_info.zone;
  refreshLockout();
}

async function refreshLockout() {
  try {
    const impact = await preview({
      ifaceName: iface_info.iface_name,
      zone: temp_zone.value,
    });
    lockout.value = impact.carries_current_session ? impact : null;
  } catch {
    // 预演拿不到就按「不承载」处理：真承载时后端仍会 409，不会静默改坏
    lockout.value = null;
  }
}
</script>

<template>
  <n-modal
    @after-enter="reflush_zone"
    :auto-focus="false"
    v-model:show="showModal"
  >
    <n-spin :show="spin">
      <n-card
        style="width: 600px; max-width: calc(100vw - 24px); display: flex"
        :title="t('interface.change_zone_title')"
        :bordered="false"
        role="dialog"
        aria-modal="true"
      >
        <n-flex style="flex: 1" vertical>
          <n-alert style="flex: 1" type="warning">
            {{ t("interface.change_zone_warning_1") }} <br />
            {{ t("interface.change_zone_warning_2") }}
          </n-alert>
          <n-alert v-if="lockout" type="error">
            {{ lockout_inline }}
          </n-alert>
          <n-flex justify="center">
            <n-radio-group v-model:value="temp_zone" name="iface_service_type">
              <n-radio-button :value="IfaceZoneType.wan" label="WAN" />
              <n-radio-button :value="IfaceZoneType.lan" label="LAN" />
              <n-radio-button
                :value="IfaceZoneType.undefined"
                :label="t('interface.zone_undefined')"
              />
            </n-radio-group>
          </n-flex>
        </n-flex>

        <template #action>
          <n-flex justify="space-between">
            <n-button @click="showModal = false">{{
              t("common.cancel")
            }}</n-button>
            <n-button @click="chageIfaceZone" type="primary">{{
              t("common.confirm")
            }}</n-button>
          </n-flex>
        </template>
      </n-card>
    </n-spin>
  </n-modal>

  <IfaceDisableGuardModal
    ref="disable_guard_modal"
    :iface_name="iface_name"
    @refresh="emit('refresh')"
  />
</template>
