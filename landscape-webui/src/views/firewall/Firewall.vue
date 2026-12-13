<script lang="ts" setup>
import { Renew } from "@vicons/carbon";
import type { FirewallBlacklistSource } from "@landscape-router/types/api/schemas";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { useRouter } from "vue-router";

import {
  delete_firewall_blacklist,
  get_firewall_blacklists,
  getFirewallBlacklistStats,
  type FirewallBlacklistRule,
  type FirewallBlacklistStat,
} from "@/api/firewall_blacklist";
import FirewallBlacklistEditModal from "@/components/firewall/FirewallBlacklistEditModal.vue";
import { is_test_iface, type NetDev } from "@/lib/network/dev";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useWanLinkStore } from "@/stores/wan_link";

const { t } = useI18n();
const router = useRouter();
const message = useMessage();
const store = useIfaceNodeStore();
const wanStore = useWanLinkStore();

const loading = ref(false);
const error = ref("");
const updatedAt = ref(0);

const configs = ref<FirewallBlacklistRule[]>([]);
const stats = ref<Record<string, FirewallBlacklistStat>>({});

const show_editor = ref(false);
const edit_id = ref<string | null>(null);

type IfaceState = "connected" | "running" | "degraded" | "down" | "unknown";
type FwState = "on" | "off" | "na";

interface IfaceFwRow {
  name: string;
  role: string;
  firewall: string;
  firewall_state: FwState;
  source: string;
  state: IfaceState;
  ops: "iface" | "apps" | "none";
}

function isApp(dev: NetDev): boolean {
  return store.app_wiring_by_iface.has(dev.name);
}

function wanLinkFor(dev: NetDev) {
  return wanStore.links.find(
    (link) =>
      link.attach_iface_name === dev.name ||
      (link.kind.t === "pppd" && link.name === dev.name),
  );
}

function firewallFor(dev: NetDev): { text: string; state: FwState } {
  if (is_test_iface(dev.name)) {
    return { text: t("firewall.fw_fw_na"), state: "na" };
  }
  if (isApp(dev)) {
    return { text: t("firewall.fw_fw_app"), state: "na" };
  }
  const link = wanLinkFor(dev);
  if (link) {
    return link.firewall?.enable
      ? { text: t("firewall.fw_fw_on"), state: "on" }
      : { text: t("firewall.fw_fw_off"), state: "off" };
  }
  if (dev.zone_type === "wan") {
    return { text: t("firewall.fw_fw_unknown"), state: "na" };
  }
  return { text: t("firewall.fw_fw_na"), state: "na" };
}

function roleFor(dev: NetDev): string {
  if (is_test_iface(dev.name)) return t("firewall.fw_role_test");
  if (isApp(dev)) return t("firewall.fw_role_app");
  if (dev.controller_name) return t("firewall.fw_role_member");
  if (dev.dev_kind === "bridge") return t("firewall.fw_role_lan");
  if (dev.zone_type === "wan") return t("firewall.fw_role_wan");
  return t("firewall.fw_role_other");
}

function stateFor(dev: NetDev): IfaceState {
  if (isApp(dev)) {
    const wiring = store.app_wiring_by_iface.get(dev.name);
    if (wiring?.state === "active") return "running";
    if (wiring?.state === "degraded") return "degraded";
    return "unknown";
  }
  if (dev.dev_status.t === "up" && dev.carrier) return "connected";
  if (dev.dev_status.t === "down") return "down";
  return "unknown";
}

const rows = computed<IfaceFwRow[]>(() => {
  const rank: Record<string, number> = {
    wan: 0,
    lan: 1,
    app: 2,
    test: 3,
    other: 4,
  };
  return store.visible_net_devs
    .filter((dev) => dev.dev_type?.toLowerCase() !== "loopback")
    .map((dev) => {
      const firewall = firewallFor(dev);
      const isWan = dev.zone_type === "wan" && !is_test_iface(dev.name);
      return {
        name: dev.name,
        role: roleFor(dev),
        firewall: firewall.text,
        firewall_state: firewall.state,
        source:
          isWan && firewall.state === "on"
            ? t("firewall.fw_rule_global")
            : t("firewall.fw_rule_na"),
        state: stateFor(dev),
        ops: is_test_iface(dev.name) ? "none" : isApp(dev) ? "apps" : "iface",
        kind: is_test_iface(dev.name)
          ? "test"
          : isApp(dev)
            ? "app"
            : isWan
              ? "wan"
              : dev.controller_name || dev.dev_kind === "bridge"
                ? "lan"
                : "other",
      } satisfies IfaceFwRow & { kind: string };
    })
    .sort((a, b) => {
      const byRank = (rank[a.kind] ?? 4) - (rank[b.kind] ?? 4);
      if (byRank !== 0) return byRank;
      return a.name.localeCompare(b.name);
    });
});

const wanTotal = computed(() => wanStore.links.length);
const wanEnabled = computed(
  () => wanStore.links.filter((link) => link.firewall?.enable).length,
);

const sourceCount = computed(() =>
  configs.value.reduce((sum, rule) => sum + (rule.source?.length ?? 0), 0),
);

const totalHits = computed(() =>
  Object.values(stats.value).reduce((sum, item) => sum + item.packets, 0),
);

const activeCount = computed(
  () => configs.value.filter((rule) => rule.enable && !isExpired(rule)).length,
);

const wanFoot = computed(() => {
  if (wanStore.links.length === 0) {
    return t("firewall.fw_stat_wan_none");
  }
  return wanStore.links
    .map((link) => {
      const enabled = link.firewall?.enable
        ? t("firewall.fw_fw_on")
        : t("firewall.fw_fw_off");
      return `${link.attach_iface_name || link.name || "WAN"} ${enabled}`;
    })
    .join(" · ");
});

const updatedText = computed(() =>
  updatedAt.value
    ? new Date(updatedAt.value).toLocaleTimeString([], { hour12: false })
    : "",
);

function isExpired(rule: FirewallBlacklistRule): boolean {
  return typeof rule.expires_at === "number"
    ? rule.expires_at * 1000 <= Date.now()
    : false;
}

function expiryText(rule: FirewallBlacklistRule): string {
  if (typeof rule.expires_at !== "number") {
    return t("firewall.fw_expiry_permanent");
  }
  return new Date(rule.expires_at * 1000).toLocaleString([], {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function hitText(rule: FirewallBlacklistRule): string {
  if (!rule.id) return "—";
  const packets = stats.value[rule.id]?.packets ?? 0;
  return packets.toLocaleString();
}

function lastHitText(rule: FirewallBlacklistRule): string {
  if (!rule.id) return t("firewall.fw_hit_never");
  const ago = stats.value[rule.id]?.last_hit_ago_secs;
  if (ago == null) return t("firewall.fw_hit_never");
  if (ago < 60) return t("firewall.fw_hit_secs", { n: Math.floor(ago) });
  if (ago < 3600) return t("firewall.fw_hit_mins", { n: Math.floor(ago / 60) });
  if (ago < 86400)
    return t("firewall.fw_hit_hours", { n: Math.floor(ago / 3600) });
  return t("firewall.fw_hit_days", { n: Math.floor(ago / 86400) });
}

function ruleName(rule: FirewallBlacklistRule): string {
  const name = rule.name?.trim();
  return name || rule.remark?.trim() || t("firewall.fw_rule_untitled");
}

function ruleRemark(rule: FirewallBlacklistRule): string {
  const name = rule.name?.trim();
  const remark = rule.remark?.trim();
  if (!name || !remark || name === remark) return "";
  return remark;
}

function sourceText(source: FirewallBlacklistSource): string {
  if (source.t === "config") {
    return `${source.ip}/${source.prefix}`;
  }
  const inverse = source.inverse ? ` · ${t("firewall.fw_geo_inverse")}` : "";
  return `${source.name || source.key}${inverse}`;
}

function ruleSources(rule: FirewallBlacklistRule): string[] {
  return (rule.source ?? []).map(sourceText);
}

function stateLabel(state: IfaceState): string {
  return t(`ipv6_status.state_${state}`);
}

function saveTime(rule: FirewallBlacklistRule): string {
  if (!rule.update_at) return t("firewall.fw_updated_never");
  return new Date(rule.update_at).toLocaleString([], {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function openOps(row: IfaceFwRow) {
  if (row.ops === "apps") {
    router.push("/apps/manage");
    return;
  }
  if (row.ops === "iface") {
    router.push({ path: "/net-settings", query: { iface: row.name } });
  }
}

function openCreate() {
  edit_id.value = null;
  show_editor.value = true;
}

function openEdit(rule: FirewallBlacklistRule) {
  if (!rule.id) return;
  edit_id.value = rule.id;
  show_editor.value = true;
}

async function removeRule(rule: FirewallBlacklistRule) {
  if (!rule.id) return;
  try {
    await delete_firewall_blacklist(rule.id);
    message.success(t("firewall.fw_delete_ok"));
    await read_configs();
  } catch (e) {
    const detail = e instanceof Error ? e.message : String(e);
    message.error(t("firewall.fw_delete_fail", { error: detail }));
  }
}

async function read_configs() {
  loading.value = true;
  error.value = "";
  try {
    const [list, hitList] = await Promise.all([
      get_firewall_blacklists(),
      getFirewallBlacklistStats().catch(() => [] as FirewallBlacklistStat[]),
      store.UPDATE_INFO(),
      wanStore.UPDATE_INFO(),
    ]);
    configs.value = list;
    stats.value = Object.fromEntries(hitList.map((item) => [item.id, item]));
    updatedAt.value = Date.now();
  } catch (e) {
    configs.value = [];
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

let timer: number | null = null;
onMounted(async () => {
  await read_configs();
  timer = window.setInterval(read_configs, 30_000);
});
onUnmounted(() => {
  if (timer) window.clearInterval(timer);
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("firewall.fw_page_title") }}</div>
        <div class="pg-lede">{{ t("firewall.fw_page_lede") }}</div>
      </div>
      <span class="pg-sp" />
      <div class="pg-actions">
        <span v-if="updatedText" class="pg-updated">{{
          t("routing_forward.updated", { time: updatedText })
        }}</span>
        <n-button :loading="loading" @click="read_configs">
          <template #icon>
            <n-icon><Renew /></n-icon>
          </template>
          {{ t("common.refresh") }}
        </n-button>
        <n-button type="primary" @click="openCreate">
          {{ t("common.create") }}
        </n-button>
      </div>
    </div>

    <n-alert v-if="error" type="error" :title="t('common.load_error')">
      <n-flex align="center" justify="space-between" :size="12">
        <span class="fw-error-text">{{ error }}</span>
        <n-button size="tiny" @click="read_configs">
          {{ t("common.retry") }}
        </n-button>
      </n-flex>
    </n-alert>

    <n-spin :show="loading" :description="t('common.loading')">
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    d="M12 3l7 3v5c0 4.4-2.9 7.7-7 9-4.1-1.3-7-4.6-7-9V6z"
                  />
                  <path d="M9 12l2 2 4-4" />
                </svg>
              </span>
              <span class="k">{{ t("firewall.fw_stat_rules") }}</span>
            </div>
            <div class="v">{{ configs.length }}</div>
            <div class="f">{{ t("firewall.fw_stat_rules_note") }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M5 12l4 4 10-10" />
                </svg>
              </span>
              <span class="k">{{ t("firewall.fw_stat_enabled") }}</span>
            </div>
            <div class="v">{{ activeCount }}</div>
            <div class="f">
              {{ t("firewall.fw_stat_enabled_note") }} ·
              {{ t("firewall.fw_hits_total", { n: totalHits }) }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="7" cy="8" r="2.5" />
                  <circle cx="17" cy="16" r="2.5" />
                  <path d="M9 9.5 15 14.5" />
                </svg>
              </span>
              <span class="k">{{ t("firewall.fw_stat_sources") }}</span>
            </div>
            <div class="v">{{ sourceCount }}</div>
            <div class="f">{{ t("firewall.fw_stat_sources_note") }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h16" />
                  <path d="M7 7h10M7 17h10" />
                </svg>
              </span>
              <span class="k">{{ t("firewall.fw_stat_wan") }}</span>
            </div>
            <div class="v fw-wide-value">{{ wanEnabled }} / {{ wanTotal }}</div>
            <div class="f">{{ wanFoot }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card fw-card">
          <template #header>
            <div class="fw-card-title">
              <strong>{{ t("firewall.fw_iface_section") }}</strong>
              <span class="fw-card-hint">{{
                t("firewall.fw_iface_note")
              }}</span>
            </div>
          </template>

          <div class="fw-table" role="table">
            <div class="fw-head" role="row">
              <div>{{ t("firewall.fw_col_iface") }}</div>
              <div>{{ t("firewall.fw_col_role") }}</div>
              <div>{{ t("firewall.fw_col_firewall") }}</div>
              <div>{{ t("firewall.fw_col_source") }}</div>
              <div>{{ t("firewall.fw_col_state") }}</div>
              <div class="fw-head-ops">{{ t("firewall.fw_col_ops") }}</div>
            </div>

            <div v-for="row in rows" :key="row.name" class="fw-row" role="row">
              <div class="fw-cell fw-name">
                <span class="fw-iface">{{ row.name }}</span>
              </div>
              <div
                class="fw-cell fw-role"
                :data-label="t('firewall.fw_col_role')"
              >
                {{ row.role }}
              </div>
              <div
                class="fw-cell fw-state-text"
                :data-label="t('firewall.fw_col_firewall')"
                :data-fw="row.firewall_state"
              >
                <span class="fw-status" :data-state="row.firewall_state">
                  <span class="fw-status-dot" />
                  {{ row.firewall }}
                </span>
              </div>
              <div
                class="fw-cell fw-source"
                :data-label="t('firewall.fw_col_source')"
              >
                {{ row.source }}
              </div>
              <div
                class="fw-cell fw-state"
                :data-label="t('firewall.fw_col_state')"
              >
                <span class="fw-status" :data-state="row.state">
                  <span class="fw-status-dot" />
                  {{ stateLabel(row.state) }}
                </span>
              </div>
              <div
                v-if="row.ops !== 'none'"
                class="fw-cell fw-ops"
                :data-label="t('firewall.fw_col_ops')"
              >
                <n-button text size="small" @click="openOps(row)">
                  {{
                    row.ops === "apps"
                      ? t("routing_forward.action_apps")
                      : t("routing_forward.action_iface")
                  }}
                </n-button>
              </div>
            </div>
          </div>

          <div class="fw-caption">{{ t("firewall.fw_iface_caption") }}</div>
        </n-card>

        <n-card class="m3-detail-card fw-card">
          <template #header>
            <div class="fw-card-title">
              <strong>
                {{ t("firewall.fw_rules_section") }}
                <span class="fw-count">{{ configs.length }}</span>
              </strong>
              <span class="fw-card-hint">{{
                t("firewall.fw_rules_hint")
              }}</span>
            </div>
          </template>

          <div v-if="configs.length > 0" class="fw-table fw-rules" role="table">
            <div class="fw-rules-head" role="row">
              <div>{{ t("firewall.fw_col_name") }}</div>
              <div>{{ t("firewall.fw_col_source") }}</div>
              <div>{{ t("firewall.fw_col_state") }}</div>
              <div>{{ t("firewall.fw_col_hits") }}</div>
              <div>{{ t("firewall.fw_col_expiry") }}</div>
              <div>{{ t("firewall.fw_col_updated") }}</div>
              <div class="fw-head-ops">{{ t("firewall.fw_col_ops") }}</div>
            </div>

            <div
              v-for="rule in configs"
              :key="rule.id ?? ruleName(rule)"
              class="fw-rules-row"
              role="row"
            >
              <div
                class="fw-cell fw-rule-name"
                :data-label="t('firewall.fw_col_name')"
              >
                <span class="fw-iface">{{ ruleName(rule) }}</span>
                <span v-if="ruleRemark(rule)" class="fw-sub">
                  {{ ruleRemark(rule) }}
                </span>
              </div>

              <div
                class="fw-cell fw-rule-sources"
                :data-label="t('firewall.fw_col_source')"
              >
                <span
                  v-for="(source, index) in ruleSources(rule)"
                  :key="`${rule.id}-${index}`"
                  class="fw-mono fw-source-line"
                >
                  {{ source }}
                </span>
                <span v-if="ruleSources(rule).length === 0" class="fw-muted">
                  {{ t("firewall.fw_rule_na") }}
                </span>
              </div>

              <div
                class="fw-cell fw-rule-state"
                :data-label="t('firewall.fw_col_state')"
              >
                <span
                  class="fw-status"
                  :data-state="
                    isExpired(rule) ? 'off' : rule.enable ? 'on' : 'off'
                  "
                >
                  <span class="fw-status-dot" />
                  {{
                    isExpired(rule)
                      ? t("firewall.fw_state_expired")
                      : rule.enable
                        ? t("firewall.fw_fw_on")
                        : t("firewall.fw_fw_off")
                  }}
                </span>
              </div>

              <div
                class="fw-cell fw-rule-hits"
                :data-label="t('firewall.fw_col_hits')"
              >
                <span class="fw-mono">{{ hitText(rule) }}</span>
                <span class="fw-sub">{{ lastHitText(rule) }}</span>
              </div>

              <div
                class="fw-cell fw-rule-time"
                :data-label="t('firewall.fw_col_expiry')"
              >
                {{ expiryText(rule) }}
              </div>

              <div
                class="fw-cell fw-rule-time"
                :data-label="t('firewall.fw_col_updated')"
              >
                {{ saveTime(rule) }}
              </div>

              <div
                class="fw-cell fw-rule-ops"
                :data-label="t('firewall.fw_col_ops')"
              >
                <n-button text size="small" @click="openEdit(rule)">
                  {{ t("common.edit") }}
                </n-button>
                <n-popconfirm
                  :positive-text="t('common.delete')"
                  :negative-text="t('common.cancel')"
                  @positive-click="removeRule(rule)"
                >
                  <template #trigger>
                    <n-button text type="error" size="small">
                      {{ t("common.delete") }}
                    </n-button>
                  </template>
                  {{
                    t("firewall.fw_delete_confirm", { name: ruleName(rule) })
                  }}
                </n-popconfirm>
              </div>
            </div>
          </div>

          <div v-else class="fw-empty">
            <n-empty :description="t('firewall.fw_rule_empty')">
              <template #extra>
                <n-flex vertical align="center" :size="12">
                  <span class="fw-empty-hint">
                    {{ t("firewall.fw_rule_empty_hint") }}
                  </span>
                  <n-button size="small" @click="openCreate">
                    {{ t("common.create") }}
                  </n-button>
                </n-flex>
              </template>
            </n-empty>
          </div>

          <div class="fw-caption">{{ t("firewall.fw_note") }}</div>
        </n-card>
      </n-flex>
    </n-spin>

    <FirewallBlacklistEditModal
      v-model:show="show_editor"
      :id="edit_id"
      @refresh="read_configs"
    />
  </div>
</template>

<style scoped>
.fw-error-text {
  min-width: 0;
  word-break: break-word;
}

.fw-wide-value {
  font-variant-numeric: tabular-nums;
}

.fw-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.fw-card-title strong {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 16px;
  font-weight: 600;
}

.fw-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 6px;
  border-radius: 999px;
  background: var(--n-action-color, rgba(128, 128, 128, 0.12));
  color: var(--n-text-color-3);
  font-size: 11px;
  font-weight: 500;
}

.fw-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.fw-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.fw-head,
.fw-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.2fr)
    96px 88px;
  align-items: center;
  gap: 16px;
}

.fw-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.fw-head-ops {
  text-align: right;
}

.fw-row {
  min-height: 62px;
  padding: 10px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.fw-cell {
  min-width: 0;
}

.fw-iface {
  display: block;
  overflow: hidden;
  font-family: var(--n-font-family-mono);
  font-size: 13px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.fw-sub {
  display: block;
  margin-top: 3px;
  color: var(--n-text-color-3);
  font-size: 12px;
}

.fw-role,
.fw-source {
  color: var(--n-text-color-2);
  font-size: 12px;
}

.fw-mono {
  font-family: var(--n-font-family-mono);
  font-size: 13px;
}

.fw-muted {
  color: var(--n-text-color-3);
}

.fw-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--n-text-color-2);
  white-space: nowrap;
}

.fw-status-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.fw-status[data-state="connected"] .fw-status-dot,
.fw-status[data-state="running"] .fw-status-dot,
.fw-status[data-state="on"] .fw-status-dot {
  background: var(--n-success-color);
}

.fw-status[data-state="degraded"] .fw-status-dot {
  background: var(--n-warning-color);
}

.fw-ops,
.fw-rule-ops {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
}

.fw-caption {
  padding-top: 10px;
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.6;
}

.fw-rules-head,
.fw-rules-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.2fr) minmax(0, 1.9fr) 88px 92px 108px minmax(0, 1fr)
    118px;
  align-items: center;
  gap: 16px;
}

.fw-rules-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.fw-rules-row {
  min-height: 62px;
  padding: 10px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.fw-rule-sources {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.fw-source-line {
  overflow: hidden;
  color: var(--n-text-color-2);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.fw-rule-time {
  color: var(--n-text-color-2);
  font-size: 12px;
  white-space: nowrap;
}

.fw-empty {
  padding: 32px 0 6px;
}

.fw-empty-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

@media (max-width: 760px) {
  .fw-head,
  .fw-rules-head {
    display: none;
  }

  .fw-row,
  .fw-rules-row {
    min-height: 0;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .fw-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
  }

  .fw-name,
  .fw-rule-name {
    display: block;
  }

  .fw-role::before,
  .fw-state-text::before,
  .fw-source::before,
  .fw-state::before,
  .fw-rule-sources::before,
  .fw-rule-state::before,
  .fw-rule-time::before,
  .fw-ops::before,
  .fw-rule-ops::before {
    content: attr(data-label);
    flex: 0 0 76px;
    color: var(--n-text-color-3);
    text-align: left;
  }

  .fw-rule-sources {
    align-items: flex-end;
    text-align: right;
  }

  .fw-ops,
  .fw-rule-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .fw-card-title {
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .fw-card-hint {
    max-width: none;
    text-align: left;
  }
}
</style>
