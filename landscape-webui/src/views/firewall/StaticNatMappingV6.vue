<script setup lang="ts">
import ListTable from "@/components/common/ListTable.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import type { ListColumn } from "@/components/common/listTable";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import {
  delete_static_nat_mapping_v6,
  get_static_nat_mappings_v6,
} from "@/api/static_nat_mapping";
import type { StaticNatMappingV6ConfigView as StaticNatMappingV6Config } from "@landscape-router/types/api/schemas";
import { computed, onMounted, ref } from "vue";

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

const anchor_steps = computed(() => [
  { label: t("firewall.nat_anchor_step_wan") },
  { label: t("firewall.nat_anchor_step_dnat"), active: true },
  { label: t("firewall.nat_anchor_step_lan") },
]);

const anchor_effective = computed(() => {
  if (loading.value) return t("firewall.nat_anchor_loading");
  if (load_error.value) return t("firewall.nat_anchor_unknown");
  return t("firewall.nat_anchor_effective", {
    total: stats.value.total,
    enabled: stats.value.enabled,
  });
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

/* 列顺序按 T2：对象 → 关键事实 → 状态 → 动作，动作在最右。 */
const cols: ListColumn[] = [
  { key: "name", label: t("common.name"), w: "minmax(0,1.2fr)" },
  { key: "target", label: t("common.ipv6_target"), w: "minmax(0,1.9fr)" },
  {
    key: "ports",
    label: t("nat.mapping.port_config_label"),
    w: "minmax(0,1.2fr)",
  },
  { key: "protocol", label: t("nat.mapping.protocol"), w: "96px" },
  { key: "enable", label: t("common.status"), w: "84px" },
  { key: "actions", label: t("common.actions"), w: "180px", align: "right" },
];

/* 目标列要把 device_id / ipv6 换成设备名，设备表没加载时印的是 id 原文。 */
onMounted(() => {
  void enrolledDeviceStore.UPDATE_INFO();
  refresh_rules();
});
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("firewall.nat_v6_page_title") }}</h1>
        <div class="pg-lede">{{ t("firewall.nat_v6_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_rules" />
      <div class="pg-actions">
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('firewall.nat_v6_anchor_what')"
      :layer="t('firewall.nat_v6_anchor_layer')"
      :impact="t('firewall.nat_v6_anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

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

    <div class="pg-sec pg-sec--list">
      <div class="pg-sec__head">
        {{ t("firewall.nat_section") }}
        <span class="pg-note">{{
          t("firewall.nat_count_note", { n: mapping_rules.length })
        }}</span>
      </div>

      <!-- 行表换 T2 共用壳（ListTable）：表头 36 / 行 56 / 无横滚。 -->
      <ListTable
        class="list-grow"
        :cols="cols"
        :rows="mapping_rules"
        density="row100"
        :loading="loading"
        :empty-title="
          load_error
            ? t('common.load_error')
            : t('firewall.static_mapping_v6_empty_title')
        "
        :empty-hint="load_error ? '' : t('firewall.static_mapping_v6_empty')"
      >
        <template #cell-name="{ row }">
          <span class="nat-name">{{
            frontEndStore.MASK_INFO(rule_name(row))
          }}</span>
        </template>
        <template #cell-target="{ row }">
          <span class="mono">{{ target_label(row) }}</span>
        </template>
        <template #cell-ports="{ row }">
          <span class="mono">{{ port_label(row) }}</span>
        </template>
        <template #cell-protocol="{ row }">
          {{ protocol_text(row.l4_protocols) }}
        </template>
        <template #cell-enable="{ row }">
          <span class="list-st" :class="{ 'is-off': !row.enable }">{{
            row.enable ? t("common.enable") : t("common.disable")
          }}</span>
        </template>
        <template #cell-actions="{ row }">
          <div class="row-actions">
            <button class="list-act" @click.stop="open_edit(row)">
              {{ t("common.edit") }}
            </button>
            <n-popconfirm @positive-click="del(row)">
              <template #trigger>
                <button class="list-act is-muted" @click.stop>
                  {{ t("common.delete") }}
                </button>
              </template>
              {{ t("common.confirm_delete") }}
            </n-popconfirm>
          </div>
        </template>
      </ListTable>
    </div>

    <MappingEditV6Modal
      :rule_id="edit_rule_id"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    />
  </div>
</template>

<style scoped>
/* render() 单元格挂 CellRender 的 scope，这里必须 :deep() 才能命中。 */
:deep(.mono) {
  font-family: var(--font-mono);
}

:deep(.row-actions) {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}

.table-empty {
  padding: 40px 0;
}
</style>
