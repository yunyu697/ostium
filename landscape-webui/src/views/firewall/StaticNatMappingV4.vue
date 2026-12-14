<script setup lang="ts">
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import {
  delete_static_nat_mapping_v4,
  get_static_nat_mappings_v4,
} from "@/api/static_nat_mapping";
import type { StaticNatMappingV4ConfigView as StaticNatMappingV4Config } from "@landscape-router/types/api/schemas";

type V4Rule = StaticNatMappingV4Config & { source_cidr?: string | null };
import { computed, h, onMounted, ref } from "vue";
import { NButton, NPopconfirm, NTag, type DataTableColumns } from "naive-ui";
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

const columns = computed<DataTableColumns<NatRow>>(() => [
  {
    title: t("common.name"),
    key: "name",
    width: 140,
    ellipsis: { tooltip: true },
    render: (row) => frontEndStore.MASK_INFO(rule_name(row.rule)),
  },
  {
    title: t("nat.mapping.wan_port"),
    key: "wan_port",
    width: 100,
    render: (row) => h("span", { class: "mono" }, port_text(row.wan_port)),
  },
  {
    title: t("common.ipv4_target"),
    key: "target",
    width: 230,
    ellipsis: { tooltip: true },
    render: (row) => h("span", { class: "mono" }, target_label(row.rule)),
  },
  {
    title: t("nat.mapping.lan_port"),
    key: "lan_port",
    width: 100,
    render: (row) => h("span", { class: "mono" }, port_text(row.lan_port)),
  },
  {
    title: t("nat.mapping.protocol"),
    key: "protocol",
    width: 100,
    render: (row) => protocol_text(row.rule.l4_protocols),
  },
  {
    title: t("nat.mapping.source"),
    key: "source",
    width: 170,
    render: (row) => h("span", { class: "mono" }, source_text(row.rule)),
  },
  {
    title: t("common.status"),
    key: "enable",
    width: 80,
    render: (row) =>
      h(
        NTag,
        { size: "small", type: row.rule.enable ? "success" : "default" },
        () => (row.rule.enable ? t("common.enable") : t("common.disable")),
      ),
  },
  {
    title: t("common.actions"),
    key: "actions",
    width: 220,
    align: "right",
    fixed: "right",
    render: (row) =>
      h("div", { class: "row-actions" }, [
        h(
          NButton,
          {
            size: "small",
            secondary: true,
            onClick: () => open_edit(row.rule),
          },
          () => t("common.edit"),
        ),
        h(
          NPopconfirm,
          { onPositiveClick: () => del(row.rule) },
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
        <h1 class="pg-title">{{ t("firewall.nat_v4_page_title") }}</h1>
        <div class="pg-lede">{{ t("firewall.nat_v4_page_lede") }}</div>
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
            t("firewall.nat_count_note", { n: rows.length })
          }}</span>
        </span>
      </template>
      <div class="table-scroll">
        <n-spin :show="loading" :description="t('common.loading')">
          <ResponsiveDataTable
            :columns="columns"
            :data="rows"
            :bordered="false"
            :single-line="true"
            :scroll-x="1140"
            size="small"
          >
            <template #empty>
              <n-empty
                class="table-empty"
                :description="
                  load_error
                    ? t('common.load_error')
                    : t('firewall.static_mapping_v4_empty')
                "
              />
            </template>
          </ResponsiveDataTable>
        </n-spin>
      </div>
    </n-card>

    <MappingEditV4Modal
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
