<script setup lang="ts">
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import {
  delete_static_nat_mapping_v6,
  get_static_nat_mappings_v6,
} from "@/api/static_nat_mapping";
import type { StaticNatMappingV6ConfigView as StaticNatMappingV6Config } from "@landscape-router/types/api/schemas";
import { computed, h, onMounted, ref } from "vue";
import { NButton, NPopconfirm, NTag, type DataTableColumns } from "naive-ui";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import { useI18n } from "vue-i18n";
import MappingEditV6Modal from "@/components/nat/static_mapping/MappingEditV6Modal.vue";

const mapping_rules = ref<StaticNatMappingV6Config[]>([]);
const { t } = useI18n();
const frontEndStore = useFrontEndStore();
const enrolledDeviceStore = useEnrolledDeviceStore();
const loading = ref(true);
const load_error = ref(false);

async function refresh_rules() {
  loading.value = true;
  load_error.value = false;
  try {
    mapping_rules.value = await get_static_nat_mappings_v6();
  } catch {
    mapping_rules.value = [];
    load_error.value = true;
  } finally {
    loading.value = false;
  }
}

const stats = computed(() => {
  const list = mapping_rules.value;
  return {
    total: list.length,
    enabled: list.filter((rule) => rule.enable).length,
    bound: list.filter((rule) => rule.wan_link_id).length,
    target: list.filter((rule) => rule.lan_target).length,
  };
});

function rule_name(rule: StaticNatMappingV6Config): string {
  return rule.name?.trim() || rule.remark || t("common.unnamed");
}

// v6 的映射没有「外部端口 ↔ 内网端口」这一层（后端只有 port_config），
// 所以一行就是一条规则：地址 + 端口集合 + 协议，和原型 P.nat6 的映射表同构。
function format_ipv6(ip: string | null): string {
  if (!ip) return "-";
  const masked = enrolledDeviceStore.GET_NAME_WITH_FALLBACK(ip);
  if (!masked) return "-";
  if (masked.length < 15) return `[${masked}]`;
  const parts = masked.split(":");
  if (parts.length > 4) return `[...:${parts.slice(-3).join(":")}]`;
  return `[${masked}]`;
}

function target_label(rule: StaticNatMappingV6Config): string {
  const target = rule.lan_target;
  if (!target) return "-";
  if (target.t === "local") return t("nat.mapping.target_type_local");
  if (target.t === "device") {
    const ids = target.device_ids ?? [];
    if (ids.length === 0) return t("nat.mapping.target_type_device");
    return ids
      .map((id: string) => enrolledDeviceStore.GET_DISPLAY_NAME_BY_ID(id))
      .join(", ");
  }
  return format_ipv6(target.ipv6 ?? null);
}

// 协议按原型写成纯文本，不用胶囊：两条协议同时开时胶囊会换行撑破 32 行高。
function protocol_text(protocols: number[] | undefined): string {
  const list = (protocols ?? []).map((p) => (p === 6 ? "TCP" : "UDP"));
  return list.length ? list.join(" / ") : "-";
}

function port_label(rule: StaticNatMappingV6Config): string {
  const pc = rule.port_config;
  if (!pc) return "-";
  if (pc.mode === "all") return t("nat.mapping.port_mode_all");
  const ports = pc.ports ?? [];
  if (ports.length === 0) return "-";
  return ports
    .map((port) => String(frontEndStore.MASK_PORT(String(port)) ?? "-"))
    .join("、");
}

const show_edit_modal = ref(false);
const edit_rule_id = ref<string | undefined>(undefined);

function open_edit(rule: StaticNatMappingV6Config) {
  edit_rule_id.value = rule.id;
  show_edit_modal.value = true;
}

async function del(rule: StaticNatMappingV6Config) {
  if (!rule.id) return;
  await delete_static_nat_mapping_v6(rule.id);
  await refresh_rules();
}

const columns = computed<DataTableColumns<StaticNatMappingV6Config>>(() => [
  {
    title: t("common.name"),
    key: "name",
    width: 170,
    ellipsis: { tooltip: true },
    render: (row) => frontEndStore.MASK_INFO(rule_name(row)),
  },
  {
    title: t("common.ipv6_target"),
    key: "target",
    width: 360,
    ellipsis: { tooltip: true },
    render: (row) => h("span", { class: "mono" }, target_label(row)),
  },
  {
    title: t("nat.mapping.port_config_label"),
    key: "ports",
    width: 250,
    ellipsis: { tooltip: true },
    render: (row) => h("span", { class: "mono" }, port_label(row)),
  },
  {
    title: t("nat.mapping.protocol"),
    key: "protocol",
    width: 110,
    render: (row) => protocol_text(row.l4_protocols),
  },
  {
    title: t("common.status"),
    key: "enable",
    width: 90,
    render: (row) =>
      h(
        NTag,
        { size: "small", type: row.enable ? "success" : "default" },
        () => (row.enable ? t("common.enable") : t("common.disable")),
      ),
  },
  {
    title: t("common.actions"),
    key: "actions",
    width: 170,
    align: "right",
    fixed: "right",
    render: (row) =>
      h("div", { class: "row-actions" }, [
        h(
          NButton,
          { size: "small", secondary: true, onClick: () => open_edit(row) },
          () => t("common.edit"),
        ),
        h(
          NPopconfirm,
          { onPositiveClick: () => del(row) },
          {
            trigger: () =>
              h(
                NButton,
                { size: "small", secondary: true, type: "error" },
                () => t("common.delete"),
              ),
            default: () => t("common.confirm_delete"),
          },
        ),
      ]),
  },
]);

onMounted(refresh_rules);
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("firewall.nat_v6_page_title") }}</h1>
        <div class="pg-lede">{{ t("firewall.nat_v6_page_lede") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button :loading="loading" @click="refresh_rules">{{
          t("common.refresh")
        }}</n-button>
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <PageSubnav
      :items="[
        { label: t('firewall.nat_view_v4'), name: 'routes.nat-v4' },
        { label: t('firewall.nat_view_v6'), name: 'routes.nat-v6' },
      ]"
    />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="3" y="5" width="18" height="14" rx="2" />
              <path d="M8 12h8M12 9v6" />
            </svg>
          </span>
          <span class="k">{{ t("firewall.nat_stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ t("firewall.nat_stat_total_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 12l4 4 10-10" />
            </svg>
          </span>
          <span class="k">{{ t("firewall.nat_stat_enabled") }}</span>
        </div>
        <div class="v">{{ stats.enabled }}</div>
        <div class="f">{{ t("firewall.nat_stat_enabled_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4v10" />
              <path d="M8 10l4 4 4-4" />
              <path d="M4 19h16" />
            </svg>
          </span>
          <span class="k">{{ t("firewall.nat_stat_bound") }}</span>
        </div>
        <div class="v">{{ stats.bound }}</div>
        <div class="f">{{ t("firewall.nat_stat_bound_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <circle cx="12" cy="12" r="3" />
            </svg>
          </span>
          <span class="k">{{ t("firewall.nat_stat_target") }}</span>
        </div>
        <div class="v">{{ stats.target }}</div>
        <div class="f">{{ t("firewall.nat_stat_target_note") }}</div>
      </div>
    </div>

    <n-card class="pg-card">
      <template #header>
        <span>
          {{ t("firewall.nat_section") }}
          <span class="pg-note">{{
            t("firewall.nat_count_note", { n: mapping_rules.length })
          }}</span>
        </span>
      </template>
      <div class="table-scroll">
        <n-spin :show="loading" :description="t('common.loading')">
          <ResponsiveDataTable
            :columns="columns"
            :data="mapping_rules"
            :bordered="false"
            :single-line="true"
            :scroll-x="1150"
            size="small"
          >
            <template #empty>
              <n-empty
                class="table-empty"
                :description="
                  load_error
                    ? t('common.load_error')
                    : t('firewall.static_mapping_v6_empty')
                "
              />
            </template>
          </ResponsiveDataTable>
        </n-spin>
      </div>
    </n-card>

    <MappingEditV6Modal
      :rule_id="edit_rule_id"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    />
  </div>
</template>

<style scoped>
.mono {
  font-family: var(--font-mono);
}

.row-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.table-empty {
  padding: 40px 0;
}
</style>
