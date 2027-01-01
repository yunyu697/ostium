<script lang="ts" setup>
import {
  delete_dns_upstream,
  get_dns_upstreams,
} from "@/api/dns_rule/upstream";
import ListTable from "@/components/common/ListTable.vue";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import DetailDrawer from "@/components/common/DetailDrawer.vue";
import type { ListColumn } from "@/components/common/listTable";
import { upstream_mode_exhibit_name, UPSTREAM_OPTIONS } from "@/lib/dns";
import { useFrontEndStore } from "@/stores/front_end_config";
import PageSubnav from "@/components/layout/PageSubnav.vue";
import type { DnsUpstreamConfig } from "@landscape-router/types/api/schemas";
import { computed, ref, onMounted, onUnmounted } from "vue";
import { useI18n } from "vue-i18n";
import { useFetchIntervalStore } from "@/stores/fetch_interval";
import { useQueryState } from "@/composables/useQueryState";

const redirect_rules = ref<DnsUpstreamConfig[]>([]);
const { t } = useI18n();
const frontEndStore = useFrontEndStore();
const fetchIntervalStore = useFetchIntervalStore();
const loading = ref(true);
const load_error = ref(false);

async function refresh_rules() {
  loading.value = true;
  load_error.value = false;
  try {
    redirect_rules.value = await get_dns_upstreams();
    fetchIntervalStore.last_update = Date.now();
  } catch {
    redirect_rules.value = [];
    load_error.value = true;
  } finally {
    loading.value = false;
  }
}

const stats = computed(() => {
  const list = redirect_rules.value;
  return {
    total: list.length,
    ips: list.reduce((sum, rule) => sum + (rule.ips?.length ?? 0), 0),
    check: list.filter((rule) => rule.enable_ip_validation).length,
    bind: list.filter((rule) => rule.bind_config).length,
  };
});

const anchor_steps = computed(() => [
  { label: t("dns.upstream_anchor_step_client") },
  { label: t("dns.upstream_anchor_step_rule") },
  { label: t("dns.upstream_anchor_step_upstream"), active: true },
]);

const anchor_effective = computed(() => {
  if (loading.value) return t("dns.upstream_anchor_loading");
  if (load_error.value) return t("dns.upstream_anchor_unknown");
  return t("dns.upstream_anchor_effective", {
    total: stats.value.total,
    ips: stats.value.ips,
    check: stats.value.check,
  });
});

onMounted(() => {
  on_resize();
  window.addEventListener("resize", on_resize);
  refresh_rules();
});
onUnmounted(() => window.removeEventListener("resize", on_resize));

const show_edit_modal = ref(false);

/* N20：T2 清单形态（段头状态 chip + 选中即出 420 抽屉）。
 * 原先这页是「每个上游一张单列卡」（卡里 14px 间距 × 4 段），6 个上游就滚一屏多，
 * 而每张卡只有 4 项定性读数 —— 压成 7 列 row100 行表，一次扫完；
 * 卡组件保留（`UpstreamExhibit` 的只读展示还在用它）。 */
type StatusKey = "all" | "check" | "bind";
const status_filter = useQueryState<StatusKey>("status", "all", [
  "all",
  "check",
  "bind",
]);

const status_chips = computed<{ key: StatusKey; label: string; n: number }[]>(
  () => [
    { key: "all", label: t("common.all"), n: redirect_rules.value.length },
    {
      key: "check",
      label: t("dns.upstream_stat_check"),
      n: redirect_rules.value.filter((r) => r.enable_ip_validation).length,
    },
    {
      key: "bind",
      label: t("dns.upstream_stat_bind"),
      n: redirect_rules.value.filter((r) => r.bind_config).length,
    },
  ],
);

const filtered_rules = computed(() => {
  const f = status_filter.value;
  if (f === "check")
    return redirect_rules.value.filter((r) => r.enable_ip_validation);
  if (f === "bind") return redirect_rules.value.filter((r) => r.bind_config);
  return redirect_rules.value;
});

/* 窄档（<1520 即 1440 屏）七列装不下：按 T2「窄档收列」口径先收掉方式/端口/绑定，抽屉里有全量。 */
const narrow = ref(window.innerWidth < 1520);
function on_resize() {
  narrow.value = window.innerWidth < 1520;
}

const list_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("common.name"), w: "minmax(0,1.1fr)" },
  ...(selected_id.value || narrow.value
    ? []
    : [
        {
          key: "mode",
          label: t("dns.upstream_card.request_mode"),
          w: "120px",
        },
        {
          key: "port",
          label: t("dns.upstream_card.request_port"),
          w: "96px",
          align: "right" as const,
        },
      ]),
  {
    key: "domain",
    label: t("dns.upstream_card.domain_addr"),
    w: "minmax(0,1.3fr)",
  },
  {
    key: "ips",
    label: t("dns.upstream_card.upstream_ip"),
    w: "minmax(0,1.6fr)",
  },
  { key: "check", label: t("dns.upstream_stat_check"), w: "116px" },
  ...(narrow.value
    ? []
    : [{ key: "bind", label: t("dns.upstream_stat_bind"), w: "128px" }]),
  {
    key: "ops",
    label: t("common.actions"),
    w: "170px",
    align: "right" as const,
  },
]);

const selected_id = ref<string | null>(null);
const selected_row = computed(
  () =>
    redirect_rules.value.find((r) => String(r.id) === selected_id.value) ??
    null,
);

function toggle_select(key: string) {
  selected_id.value = selected_id.value === key ? null : key;
}

const show_row_edit = ref(false);
const edit_id = ref<string | null>(null);

function open_edit(rule: DnsUpstreamConfig) {
  edit_id.value = rule.id ?? null;
  show_row_edit.value = true;
}

async function del(rule: DnsUpstreamConfig) {
  if (!rule.id) return;
  await delete_dns_upstream(rule.id);
  if (selected_id.value === String(rule.id)) selected_id.value = null;
  await refresh_rules();
}

/** 卡片标题口径：名称 → 备注 → 未命名，没有名称的上游不该显示成空白行。 */
function title_of(rule: DnsUpstreamConfig): string {
  return rule.name?.trim() || rule.remark || t("common.unnamed");
}

/** 显示端口：手填的 port 优先，否则取该协议默认口（与卡片同一个口径）。 */
function port_of(rule: DnsUpstreamConfig): string | number {
  if (rule.port != null) return rule.port;
  const hit = UPSTREAM_OPTIONS.find((o) => o.value === rule.mode.t);
  return hit?.defaultPort ?? "—";
}

function masked(v: string): string {
  return frontEndStore.MASK_INFO(v);
}

function domain_of(rule: DnsUpstreamConfig): string {
  if (rule.mode.t === "plaintext") return t("dns.upstream_card.no_config");
  const host = rule.mode.domain ?? "";
  if (rule.mode.t === "https") {
    return masked(`${host}${rule.mode.http_endpoint ?? "/dns-query"}`);
  }
  return masked(host);
}
</script>
<template>
  <div class="pg-page dns-upstream-page pg-dnsup">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("dns.upstream_page_title") }}</h1>
        <div class="pg-lede">{{ t("dns.upstream_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh_rules" />
      <div class="pg-actions">
        <n-button type="primary" @click="show_edit_modal = true">{{
          t("common.create")
        }}</n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('dns.upstream_anchor_what')"
      :layer="t('dns.upstream_anchor_layer')"
      :impact="t('dns.upstream_anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <PageSubnav
      :items="[
        { label: t('dns.view_upstream'), name: 'routes.dns-upstream' },
        { label: t('dns.view_redirect'), name: 'routes.dns-redirect' },
      ]"
    />

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path
                d="M3 12h18M12 3c3 3.4 3 14.6 0 18M12 3c-3 3.4-3 14.6 0 18"
              />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ t("dns.upstream_stat_total_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 7h16M4 12h16M4 17h10" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_ips") }}</span>
        </div>
        <div class="v">{{ stats.ips }}</div>
        <div class="f">{{ t("dns.upstream_stat_ips_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4l7 3v5c0 4-3 6.4-7 8-4-1.6-7-4-7-8V7z" />
              <path d="M9 12l2 2 4-4" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_check") }}</span>
        </div>
        <div class="v">{{ stats.check }}</div>
        <div class="f">{{ t("dns.upstream_stat_check_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M10 14l4-4" />
              <path d="M8 12l-2 2a3 3 0 0 0 4 4l2-2" />
              <path d="M16 12l2-2a3 3 0 0 0-4-4l-2 2" />
            </svg>
          </span>
          <span class="k">{{ t("dns.upstream_stat_bind") }}</span>
        </div>
        <div class="v">{{ stats.bind }}</div>
        <div class="f">{{ t("dns.upstream_stat_bind_note") }}</div>
      </div>
    </div>

    <div class="pg-sec pg-sec--list">
      <div class="pg-sec__head">
        {{ t("dns.upstream_section") }}
        <span class="pg-note">{{
          t("dns.upstream_count_note", { n: filtered_rules.length })
        }}</span>
        <div class="list-chips" role="tablist">
          <button
            v-for="c in status_chips"
            :key="c.key"
            class="list-chip"
            :class="{ 'is-on': status_filter === c.key }"
            role="tab"
            :aria-selected="status_filter === c.key"
            @click="status_filter = c.key"
          >
            {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
          </button>
        </div>
      </div>

      <div class="pg-list-body">
        <ListTable
          class="list-grow"
          :cols="list_cols"
          :rows="filtered_rules"
          density="row100"
          :selected="selected_id"
          :row-key="(row: DnsUpstreamConfig) => String(row.id)"
          :loading="loading"
          :empty-title="t('dns.upstream_empty')"
          :empty-hint="t('dns.upstream_page_lede')"
          @select="toggle_select"
        >
          <template #cell-name="{ row }">
            <div class="up-name">
              <strong :title="title_of(row)">{{ title_of(row) }}</strong>
              <span v-if="row.name" class="sub">{{ row.remark || "—" }}</span>
            </div>
          </template>

          <template #cell-mode="{ row }">
            {{ upstream_mode_exhibit_name(row.mode.t) }}
          </template>

          <template #cell-port="{ row }">
            <span class="up-num">{{ port_of(row) }}</span>
          </template>

          <template #cell-domain="{ row }">
            <span class="up-domain" :title="domain_of(row)">{{
              domain_of(row)
            }}</span>
          </template>

          <template #cell-ips="{ row }">
            <div class="up-ips">
              <span
                v-for="ip in (row.ips ?? []).slice(0, 1)"
                :key="ip"
                class="up-ip"
                >{{ masked(ip) }}</span
              >
              <span v-if="(row.ips ?? []).length > 1" class="up-more"
                >+{{ row.ips.length - 1 }}</span
              >
              <span v-if="!(row.ips ?? []).length" class="up-more">—</span>
            </div>
          </template>

          <template #cell-check="{ row }">
            <span
              class="list-st"
              :class="row.enable_ip_validation ? '' : 'is-off'"
              >{{
                row.enable_ip_validation
                  ? t("dns.upstream_on")
                  : t("dns.upstream_off")
              }}</span
            >
          </template>

          <template #cell-bind="{ row }">
            <span class="list-st" :class="row.bind_config ? '' : 'is-off'">{{
              row.bind_config ? t("dns.upstream_on") : t("dns.upstream_off")
            }}</span>
          </template>

          <template #cell-ops="{ row }">
            <div class="up-acts">
              <button class="list-act is-muted" @click.stop="open_edit(row)">
                {{ t("dns.upstream_card.edit") }}
              </button>
              <n-popconfirm @positive-click="del(row)">
                <template #trigger>
                  <button class="list-act is-danger" @click.stop>
                    {{ t("dns.upstream_card.delete") }}
                  </button>
                </template>
                {{ t("dns.upstream_card.confirm_delete") }}
              </n-popconfirm>
            </div>
          </template>
        </ListTable>

        <!-- N20：选中行的上下文抽屉（C23）。栏头 56 / 中段自滚 / 底栏 60。 -->
        <DetailDrawer
          v-if="selected_row"
          open
          :title="title_of(selected_row)"
          :sub="upstream_mode_exhibit_name(selected_row.mode.t)"
          :tone="selected_row.enable_ip_validation ? 'ok' : 'off'"
          :state="
            selected_row.bind_config
              ? t('dns.upstream_card.bind_on')
              : t('dns.upstream_off')
          "
          @close="selected_id = null"
        >
          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_ident") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("common.remark") }}</span>
              <span class="list-drawer__v">{{
                selected_row.remark || t("common.no_remark")
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns.upstream_card.domain_addr")
              }}</span>
              <span class="list-drawer__v">{{ domain_of(selected_row) }}</span>
            </div>
          </div>

          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">
              {{ t("dns.upstream_sec_addr") }}
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns.upstream_card.request_port")
              }}</span>
              <span class="list-drawer__v">{{ port_of(selected_row) }}</span>
            </div>
            <div
              v-for="ip in selected_row.ips ?? []"
              :key="ip"
              class="list-drawer__row"
            >
              <span class="list-drawer__k">{{
                t("dns.upstream_card.upstream_ip")
              }}</span>
              <span class="list-drawer__v">{{ masked(ip) }}</span>
            </div>
          </div>

          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">
              {{ t("dns.upstream_sec_policy") }}
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns.upstream_stat_check")
              }}</span>
              <span class="list-drawer__v">{{
                selected_row.enable_ip_validation
                  ? t("dns.upstream_on")
                  : t("dns.upstream_off")
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns.upstream_stat_bind")
              }}</span>
              <span class="list-drawer__v">{{
                selected_row.bind_config
                  ? t("dns.upstream_on")
                  : t("dns.upstream_off")
              }}</span>
            </div>
          </div>

          <template #footer>
            <button class="list-act" @click="open_edit(selected_row)">
              {{ t("dns.upstream_card.edit") }}
            </button>
          </template>
        </DetailDrawer>
      </div>
    </div>

    <UpstreamEditModal
      :rule_id="null"
      @refresh="refresh_rules"
      v-model:show="show_edit_modal"
    >
    </UpstreamEditModal>
    <UpstreamEditModal
      :rule_id="edit_id"
      @refresh="refresh_rules"
      v-model:show="show_row_edit"
    >
    </UpstreamEditModal>
  </div>
</template>

<style scoped>
/* 列间呼吸：ListTable 的列轨道没有 gap，chip 串会与下一列文字贴死 */
:deep(.list-head),
:deep(.list-row) {
  column-gap: 12px;
}

.up-name {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding-right: 12px;
}

.up-name strong {
  overflow: visible;
  overflow-wrap: anywhere;
  text-overflow: clip;
  white-space: normal;
  font-weight: 500;
  color: var(--v0-txt);
}

.up-name .sub {
  overflow: visible;
  overflow-wrap: anywhere;
  text-overflow: clip;
  white-space: normal;
  font-size: 11.5px;
  color: var(--v0-faint);
}

.up-num {
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 12px;
  color: var(--v0-txt);
}

.up-domain {
  display: block;
  overflow: visible;
  overflow-wrap: anywhere;
  padding-right: 12px;
  text-overflow: clip;
  white-space: normal;
  color: var(--v0-mut);
}

.up-ips {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  padding-right: 12px;
  overflow: hidden;
}

.up-ip {
  flex: none;
  padding: 2px 7px;
  border: 1px solid var(--v0-line);
  border-radius: 8px;
  font-family: var(--hig-font-mono, ui-monospace, monospace);
  font-size: 11.5px;
  color: var(--v0-mut);
  white-space: nowrap;
}

.up-more {
  flex: none;
  font-size: 11.5px;
  color: var(--v0-faint);
}

.up-acts {
  display: flex;
  justify-content: flex-end;
  gap: 16px;
  min-width: 0;
  white-space: nowrap;
}

.dns-upstream-page :deep(.pg-sec__grid) {
  grid-template-columns: minmax(0, 1fr);
}

.dns-upstream-page :deep(.upstream-card .n-card-content) {
  display: grid;
  grid-template-columns: minmax(180px, 0.9fr) minmax(0, 1.3fr) minmax(0, 1fr);
  align-items: start;
  gap: 14px 24px;
}

.dns-upstream-page :deep(.upstream-remark) {
  grid-column: 1 / -1;
  margin-top: 0;
}

@media (max-width: 760px) {
  .dns-upstream-page :deep(.upstream-card .n-card-content) {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
