<script setup lang="ts">
import ListTable from "@/components/common/ListTable.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import type { ListColumn } from "@/components/common/listTable";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import {
  delete_static_nat_mapping_v4,
  get_static_nat_mappings_v4,
} from "@/api/static_nat_mapping";
import type { StaticNatMappingV4ConfigView as StaticNatMappingV4Config } from "@landscape-router/types/api/schemas";

type V4Rule = StaticNatMappingV4Config & { source_cidr?: string | null };
import { computed, onMounted, ref } from "vue";

import { useFrontEndStore } from "@/stores/front_end_config";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import { useI18n } from "vue-i18n";
import MappingEditV4Modal from "@/components/nat/static_mapping/MappingEditV4Modal.vue";

const mapping_rules = ref<V4Rule[]>([]);
const { t } = useI18n();
const frontEndStore = useFrontEndStore();
const enrolledDeviceStore = useEnrolledDeviceStore();
const loading = ref(true);
const load_error = ref(false);

async function refresh_rules() {
  loading.value = true;
  load_error.value = false;
  try {
    mapping_rules.value = await get_static_nat_mappings_v4();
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

// 一行 = 一条「外部端口 → 内网端口」映射，和原型 P.nat4 的映射表同构。
// 一条规则里有多个端对时展开成多行，规则级字段（名称/地址/协议/状态）逐行重复，
// 这样每行都能独立看出「哪个外部口进了哪个内网口」。
type NatRow = {
  key: string;
  rule: V4Rule;
  wan_port: number;
  lan_port: number;
};

const rows = computed<NatRow[]>(() => {
  const out: NatRow[] = [];
  for (const rule of mapping_rules.value) {
    const pairs = rule.mapping_pair_ports ?? [];
    if (pairs.length === 0) {
      out.push({
        key: `${rule.id ?? "new"}-none`,
        rule,
        wan_port: NaN,
        lan_port: NaN,
      });
      continue;
    }
    pairs.forEach((pair, index) => {
      out.push({
        key: `${rule.id ?? "new"}-${index}`,
        rule,
        wan_port: pair.wan_port,
        lan_port: pair.lan_port,
      });
    });
  }
  return out;
});

function rule_name(rule: V4Rule): string {
  return rule.name?.trim() || rule.remark || t("common.unnamed");
}

function target_label(rule: V4Rule): string {
  const target = rule.lan_target;
  if (!target) return "-";
  if (target.t === "local") return t("nat.mapping.target_type_local");
  if (target.t === "device") {
    return enrolledDeviceStore.GET_DISPLAY_NAME_BY_ID(target.device_id);
  }
  return target.ipv4
    ? enrolledDeviceStore.GET_NAME_WITH_FALLBACK(target.ipv4)
    : "-";
}

// 协议按原型写成纯文本（原型 .tbl 的协议列就是 "TCP"），不再用胶囊：
// 一条规则同时开 TCP/UDP 时两枚胶囊会换行，把合同行高 32 撑成 50。
function protocol_text(protocols: number[] | undefined): string {
  const list = (protocols ?? []).map((p) => (p === 6 ? "TCP" : "UDP"));
  return list.length ? list.join(" / ") : "-";
}

function port_text(port: number): string {
  if (Number.isNaN(port)) return "-";
  return String(frontEndStore.MASK_PORT(String(port)) ?? "-");
}

function source_text(rule: V4Rule): string {
  const raw = rule.source_cidr?.trim();
  return raw || t("nat.mapping.source_any");
}

const show_edit_modal = ref(false);
const edit_rule_id = ref<string | undefined>(undefined);

function open_edit(rule: V4Rule) {
  edit_rule_id.value = rule.id;
  show_edit_modal.value = true;
}

async function del(rule: V4Rule) {
  if (!rule.id) return;
  await delete_static_nat_mapping_v4(rule.id);
  await refresh_rules();
}

/* 列顺序按 T2 固定成「对象 → 关键事实 → 状态 → 动作」，动作永远在最右；
   单元格渲染交给模板 slot，不再用 render() 拼 VNode。 */
const cols: ListColumn[] = [
  { key: "name", label: t("common.name"), w: "minmax(0,1.3fr)" },
  { key: "wan_port", label: t("nat.mapping.wan_port"), w: "104px" },
  { key: "target", label: t("common.ipv4_target"), w: "minmax(0,1.5fr)" },
  { key: "lan_port", label: t("nat.mapping.lan_port"), w: "104px" },
  { key: "protocol", label: t("nat.mapping.protocol"), w: "92px" },
  { key: "source", label: t("nat.mapping.source"), w: "minmax(0,1.1fr)" },
  { key: "enable", label: t("common.status"), w: "84px" },
  { key: "actions", label: t("common.actions"), w: "180px", align: "right" },
];

/* 目标列要把 device_id / ipv4 换成设备名，设备表没加载时印的是 id 原文。
 * 只打开本页的人也看得到名字，所以这里自己拉一次（store 内幂等）。 */
onMounted(() => {
  void enrolledDeviceStore.UPDATE_INFO();
  refresh_rules();
});
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("firewall.nat_v4_page_title") }}</h1>
        <div class="pg-lede">{{ t("firewall.nat_v4_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_rules" />
      <div class="pg-actions">
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('firewall.nat_v4_anchor_what')"
      :layer="t('firewall.nat_v4_anchor_layer')"
      :impact="t('firewall.nat_v4_anchor_impact')"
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
          t("firewall.nat_count_note", { n: rows.length })
        }}</span>
      </div>

      <!-- 行表换 T2 共用壳（ListTable）：表头 36 / 行 56 / 无横滚。
           不用 n-data-table 的原因与设备页、Flow 页相同——行高与表头由它内部决定。 -->
      <ListTable
        class="list-grow"
        :cols="cols"
        :rows="rows"
        density="row100"
        :loading="loading"
        :empty-title="
          load_error
            ? t('common.load_error')
            : t('firewall.static_mapping_v4_empty_title')
        "
        :empty-hint="load_error ? '' : t('firewall.static_mapping_v4_empty')"
      >
        <template #cell-name="{ row }">
          <span class="nat-name">{{
            frontEndStore.MASK_INFO(rule_name(row.rule))
          }}</span>
        </template>
        <template #cell-wan_port="{ row }">
          <span class="mono">{{ port_text(row.wan_port) }}</span>
        </template>
        <template #cell-target="{ row }">
          <span class="mono">{{ target_label(row.rule) }}</span>
        </template>
        <template #cell-lan_port="{ row }">
          <span class="mono">{{ port_text(row.lan_port) }}</span>
        </template>
        <template #cell-protocol="{ row }">
          {{ protocol_text(row.rule.l4_protocols) }}
        </template>
        <template #cell-source="{ row }">
          <span class="mono">{{ source_text(row.rule) }}</span>
        </template>
        <template #cell-enable="{ row }">
          <span class="list-st" :class="{ 'is-off': !row.rule.enable }">{{
            row.rule.enable ? t("common.enable") : t("common.disable")
          }}</span>
        </template>
        <template #cell-actions="{ row }">
          <div class="row-actions">
            <button class="list-act" @click.stop="open_edit(row.rule)">
              {{ t("common.edit") }}
            </button>
            <n-popconfirm @positive-click="del(row.rule)">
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

    <MappingEditV4Modal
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
