<script lang="ts" setup>
import type {
  GatewayStatus,
  HttpUpstreamRuleConfig,
} from "@landscape-router/types/api/schemas";
import {
  get_gateway_config_edit,
  get_gateway_rules,
  get_gateway_status,
  restart_gateway,
  update_gateway_config,
} from "@/api/gateway";
import {
  get_service_status_label,
  get_service_status_tag_type,
} from "@/lib/network/services";
import ConceptAnchor from "@/components/common/ConceptAnchor.vue";
import { list_apps, type AppSummary } from "@/api/apps";
import { get_app_wirings, type AppWiring } from "@/api/wiring";

import { Settings } from "@vicons/carbon";
import { useTimeoutPoll } from "@vueuse/core";
import { useMessage } from "naive-ui";
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

const rules = ref<HttpUpstreamRuleConfig[]>([]);
const apps = ref<AppSummary[]>([]);
const wirings = ref<AppWiring[]>([]);
const status = ref<GatewayStatus>();
let statusRequestId = 0;
const gatewayEnabled = ref(false);
const httpPort = ref<number | null>(8080);
const httpsPort = ref<number | null>(8443);
const configHash = ref("");
const savingConfig = ref(false);
const restartingGateway = ref(false);
const show_edit_modal = ref(false);
const show_settings = ref(false);
const loading = ref(true);
const load_error = ref(false);
const { t } = useI18n();
const message = useMessage();

async function refresh_rules() {
  rules.value = await get_gateway_rules();
}

async function refresh_config() {
  const { gateway, hash } = await get_gateway_config_edit();
  gatewayEnabled.value = gateway.enable ?? false;
  httpPort.value = gateway.http_port ?? 8080;
  httpsPort.value = gateway.https_port ?? 8443;
  configHash.value = hash;
}

async function refresh_status() {
  const requestId = ++statusRequestId;
  const result = await get_gateway_status();
  if (requestId === statusRequestId) status.value = result;
}

/** DNS 入站的真实状态来自应用清单与接线探针；失败只影响这两张卡，不让整页报错。 */
async function refresh_services() {
  try {
    const [appList, wiringList] = await Promise.all([
      list_apps(),
      get_app_wirings(),
    ]);
    apps.value = appList;
    wirings.value = wiringList;
  } catch (error) {
    console.error("Failed to refresh gateway services", error);
    apps.value = [];
    wirings.value = [];
  }
}

function retryAll() {
  void refreshAll().catch(() => {});
}

async function refreshAll() {
  loading.value = true;
  load_error.value = false;
  try {
    await Promise.all([
      refresh_rules(),
      refresh_status(),
      refresh_config(),
      refresh_services(),
    ]);
  } catch (error) {
    load_error.value = true;
    throw error;
  } finally {
    loading.value = false;
  }
}

const statusPoll = useTimeoutPoll(
  () =>
    refresh_status().catch((error) =>
      console.error("Failed to refresh gateway status", error),
    ),
  () => (status.value?.status.t === "running" ? 10_000 : 2000),
  { immediate: false },
);

function gateway_status_label(statusValue: GatewayStatus | undefined) {
  return get_service_status_label(statusValue?.status, t);
}

function gateway_status_tag_type(statusValue: GatewayStatus | undefined) {
  return get_service_status_tag_type(statusValue?.status);
}

/** 标题行胶囊只借语义色，不再用 n-tag（n-tag 的灰底在画布上比页头轻一档）。 */
const gw_chip_tone = computed(() => {
  const kind = gateway_status_tag_type(status.value);
  if (kind === "success") return "ok";
  if (kind === "warning") return "warn";
  if (kind === "error") return "err";
  return "gray";
});

/** 面板端口取当前 URL 会在 SSH 隧道下失真，因此这里只报会话可用性。 */
const dns_app = computed(() =>
  apps.value.find((app) => app.kind === "sing-box"),
);
const dns_wiring = computed(() =>
  wirings.value.find((wiring) => wiring.app_id === "sing-box"),
);

const dns_service = computed(() => {
  const app = dns_app.value;
  if (!app) {
    return { tone: "gray", label: t("gateway.service_unknown") };
  }
  if (!app.enabled) {
    return { tone: "gray", label: t("gateway.service_not_enabled") };
  }
  if (!app.running) {
    return { tone: "warn", label: t("common.stopped") };
  }
  if (dns_wiring.value?.health_json?.dns_port_ok === false) {
    return { tone: "warn", label: t("gateway.service_dns_not_listening") };
  }
  return { tone: "ok", label: t("common.running") };
});

const gateway_running = computed(() => status.value?.status.t === "running");

const gateway_service = computed(() => {
  if (status.value?.supported === false) {
    return { tone: "gray", label: t("gateway.service_unsupported") };
  }
  return {
    tone: gw_chip_tone.value,
    label: gateway_status_label(status.value),
  };
});

const running_service_count = computed(
  () =>
    1 +
    (gateway_running.value ? 1 : 0) +
    (dns_app.value?.enabled &&
    dns_app.value.running &&
    dns_wiring.value?.health_json?.dns_port_ok !== false
      ? 1
      : 0),
);

const gateway_entry = computed(() =>
  gateway_running.value && status.value ? `${status.value.https_port}` : "—",
);

const gateway_entry_note = computed(() =>
  status.value
    ? `HTTP ${status.value.http_port} · HTTPS ${status.value.https_port}`
    : t("gateway.stat_entry_off"),
);

const anchor_steps = computed(() => [
  { label: t("gateway.anchor_step_client") },
  { label: t("gateway.anchor_step_gateway"), active: true },
  { label: t("gateway.anchor_step_upstream") },
]);

const anchor_effective = computed(() => {
  if (loading.value) return t("gateway.anchor_effective_loading");
  if (load_error.value || !status.value) {
    return t("gateway.anchor_effective_unknown");
  }
  const entry = gateway_running.value
    ? t("gateway.anchor_entry_on", { port: status.value.https_port })
    : t("gateway.anchor_entry_off");
  return t("gateway.anchor_effective", {
    service: gateway_service.value.label,
    entry,
    rules: rules.value.length,
  });
});

async function saveGatewayConfig(showSuccess = true) {
  await update_gateway_config({
    new_gateway: {
      enable: gatewayEnabled.value,
      http_port: httpPort.value ?? undefined,
      https_port: httpsPort.value ?? undefined,
    },
    expected_hash: configHash.value,
  });
  await refresh_config();
  if (showSuccess) {
    show_settings.value = false;
    message.success(t("config.save_success"));
  }
}

async function handleSaveGatewayConfig() {
  savingConfig.value = true;
  try {
    await saveGatewayConfig();
  } catch (e: any) {
    if (e?.error_id === "config.conflict" || e?.response?.status === 409) {
      message.error(t("config.conflict"));
    } else if (!e?.error_id) {
      message.error(t("config.save_failed") + ": " + e.message);
    }
  } finally {
    savingConfig.value = false;
  }
}

async function handleSaveAndRestartGateway() {
  restartingGateway.value = true;
  try {
    await saveGatewayConfig(false);
    const restarted = await restart_gateway();
    // A status read started before the restart can finish after it.
    ++statusRequestId;
    status.value = restarted;
    show_settings.value = false;
    message.success(t("gateway.restart_success"));
  } catch (e: any) {
    if (e?.error_id === "config.conflict" || e?.response?.status === 409) {
      message.error(t("config.conflict"));
    } else if (!e?.error_id) {
      message.error(t("gateway.restart_failed") + ": " + e.message);
    }
    await refresh_status().catch((refreshError) => {
      console.error("Failed to refresh gateway status", refreshError);
    });
  } finally {
    restartingGateway.value = false;
  }
}

onMounted(async () => {
  try {
    await refreshAll();
  } catch (e) {
    message.error(t("config.load_failed"));
    console.error(e);
  }
});

watch(
  () => status.value?.status.t,
  (phase) => {
    if (
      phase === "staring" ||
      phase === "running" ||
      phase === "stopping" ||
      phase === "failed"
    ) {
      statusPoll.resume();
    } else {
      statusPoll.pause();
    }
  },
);
</script>
<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="gw-title-row">
          <h2 class="pg-title">{{ t("routes.gateway") }}</h2>
        </div>
        <div class="pg-lede">{{ t("gateway.lede") }}</div>
      </div>
      <PageFresh @refresh="retryAll" />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-popover
          v-model:show="show_settings"
          trigger="click"
          placement="bottom-end"
        >
          <template #trigger>
            <n-button
              quaternary
              circle
              size="small"
              :aria-label="t('common.settings')"
            >
              <template #icon>
                <n-icon :component="Settings" />
              </template>
            </n-button>
          </template>

          <n-flex
            vertical
            size="small"
            style="padding: 4px; min-width: 320px; max-width: 360px"
          >
            <n-text strong>{{ t("gateway.runtime_title") }}</n-text>
            <n-form label-placement="top">
              <n-form-item :label="t('gateway.enabled')">
                <n-switch v-model:value="gatewayEnabled" />
                <template #feedback>
                  {{ t("gateway.enabled_desc") }}
                </template>
              </n-form-item>
              <n-grid x-gap="12" cols="2">
                <n-grid-item>
                  <n-form-item :label="t('gateway.http_port')">
                    <n-input-number
                      v-model:value="httpPort"
                      :min="1"
                      :max="65535"
                      style="width: 100%"
                    />
                    <template #feedback>
                      {{ t("gateway.http_port_desc") }}
                    </template>
                  </n-form-item>
                </n-grid-item>
                <n-grid-item>
                  <n-form-item :label="t('gateway.https_port')">
                    <n-input-number
                      v-model:value="httpsPort"
                      :min="1"
                      :max="65535"
                      style="width: 100%"
                    />
                    <template #feedback>
                      {{ t("gateway.https_port_desc") }}
                    </template>
                  </n-form-item>
                </n-grid-item>
              </n-grid>
            </n-form>

            <n-alert type="info" :show-icon="false">
              {{ t("gateway.restart_hint") }}
            </n-alert>

            <n-flex justify="end" :size="8">
              <n-button
                :loading="savingConfig"
                @click="handleSaveGatewayConfig"
              >
                {{ t("gateway.save_runtime") }}
              </n-button>
              <n-button
                type="primary"
                :disabled="status?.supported === false"
                :loading="restartingGateway"
                @click="handleSaveAndRestartGateway"
              >
                {{ t("gateway.save_and_restart") }}
              </n-button>
            </n-flex>
          </n-flex>
        </n-popover>
        <n-button size="small" type="primary" @click="show_edit_modal = true">
          {{ t("common.create") }}
        </n-button>
      </div>
    </div>

    <ConceptAnchor
      :what="t('gateway.anchor_what')"
      :layer="t('gateway.anchor_layer')"
      :impact="t('gateway.anchor_impact')"
      :effective="anchor_effective"
      :steps="anchor_steps"
    />

    <n-alert
      v-if="status?.last_error"
      type="error"
      :title="t('gateway.service_error')"
    >
      <n-flex vertical :size="4">
        <n-text style="white-space: pre-wrap; overflow-wrap: anywhere">
          {{ status.last_error }}
        </n-text>
        <n-text depth="3">{{ t("gateway.recovery_hint") }}</n-text>
        <button type="button" class="list-act" @click="retryAll">
          {{ t("common.retry") }}
        </button>
      </n-flex>
    </n-alert>
    <n-spin :show="loading" :description="t('common.loading')">
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <rect x="3" y="4" width="18" height="6" rx="2" />
                  <rect x="3" y="14" width="18" height="6" rx="2" />
                  <path d="M7 7h.01M7 17h.01" />
                </svg>
              </span>
              <span class="k">{{ t("gateway.stat_services") }}</span>
            </div>
            <div class="v">{{ running_service_count }}/3</div>
            <div class="f">
              {{
                running_service_count === 3
                  ? t("gateway.stat_services_all")
                  : t("gateway.stat_services_partial", {
                      n: 3 - running_service_count,
                    })
              }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 12h16" />
                  <rect x="2" y="9" width="4" height="6" rx="1" />
                  <rect x="18" y="9" width="4" height="6" rx="1" />
                </svg>
              </span>
              <span class="k">{{ t("gateway.stat_entry") }}</span>
            </div>
            <div class="v">{{ gateway_entry }}</div>
            <div class="f">{{ gateway_entry_note }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="mint">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M4 6h16M4 12h16M4 18h10" />
                </svg>
              </span>
              <span class="k">{{ t("gateway.stat_rules") }}</span>
            </div>
            <div class="v">
              {{ status ? status.rule_count : "—" }}
            </div>
            <div class="f">{{ t("gateway.stat_rules_note") }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <rect x="3" y="4" width="18" height="14" rx="2" />
                  <path d="M8 21h8M12 18v3" />
                </svg>
              </span>
              <span class="k">{{ t("gateway.stat_panel") }}</span>
            </div>
            <div class="v">{{ t("gateway.panel_online") }}</div>
            <div class="f">{{ t("gateway.stat_panel_note") }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card gw-card">
          <template #header>
            <div class="gw-sec-head">
              <strong>{{ t("gateway.section_services") }}</strong>
            </div>
          </template>

          <div class="gw-service-grid">
            <div class="gw-service">
              <div class="gw-svc-main">
                <span class="gw-svc-icon" data-tone="gray">
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <rect x="3" y="4" width="18" height="14" rx="2" />
                    <path d="M8 21h8M12 18v3" />
                  </svg>
                </span>
                <div class="gw-svc-text">
                  <strong>{{ t("gateway.service_panel") }}</strong>
                  <span>{{ t("gateway.service_panel_sub") }}</span>
                </div>
              </div>
              <span class="gw-chip" data-tone="ok">
                <i class="gw-chip-dot" />{{ t("common.running") }}
              </span>
            </div>

            <div class="gw-service">
              <div class="gw-svc-main">
                <span class="gw-svc-icon" :data-tone="gateway_service.tone">
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M4 7h16M4 12h10M4 17h16" />
                    <circle cx="18" cy="12" r="2" />
                  </svg>
                </span>
                <div class="gw-svc-text">
                  <strong>{{ t("gateway.service_gateway") }}</strong>
                  <span v-if="status">
                    HTTP {{ status.http_port }} · HTTPS {{ status.https_port }}
                  </span>
                  <span v-else>
                    {{ t("gateway.service_gateway_sub") }}
                  </span>
                </div>
              </div>
              <span class="gw-chip" :data-tone="gateway_service.tone">
                <i class="gw-chip-dot" />{{ gateway_service.label }}
              </span>
            </div>

            <div class="gw-service">
              <div class="gw-svc-main">
                <span class="gw-svc-icon" :data-tone="dns_service.tone">
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <circle cx="12" cy="12" r="9" />
                    <path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18" />
                  </svg>
                </span>
                <div class="gw-svc-text">
                  <strong>{{ t("gateway.service_dns") }}</strong>
                  <span v-if="dns_wiring?.dns_port">
                    :{{ dns_wiring.dns_port }} · sing-box
                  </span>
                  <span v-else>
                    {{ t("gateway.service_dns_sub") }}
                  </span>
                </div>
              </div>
              <span class="gw-chip" :data-tone="dns_service.tone">
                <i class="gw-chip-dot" />{{ dns_service.label }}
              </span>
            </div>
          </div>
        </n-card>

        <n-card class="m3-detail-card gw-card">
          <template #header>
            <div class="gw-sec-head">
              <strong>{{ t("gateway.section_rules") }}</strong>
            </div>
          </template>

          <div class="gateway-content">
            <n-grid
              v-if="rules.length > 0"
              x-gap="12"
              y-gap="10"
              cols="1 600:2 1200:3 1600:3"
            >
              <n-grid-item v-for="rule in rules" :key="rule.id">
                <GatewayRuleCard @refresh="refreshAll" :rule="rule" />
              </n-grid-item>
            </n-grid>
            <n-empty
              v-else-if="load_error && !loading"
              :description="t('common.load_error')"
              style="padding: 32px 0"
            >
              <template #extra>
                <button type="button" class="list-act" @click="retryAll">
                  {{ t("common.retry") }}
                </button>
              </template>
            </n-empty>
            <n-empty
              v-else-if="!loading"
              :description="t('gateway.rules_empty')"
              style="padding: 32px 0"
            >
              <template #extra>
                <button
                  type="button"
                  class="list-act"
                  @click="show_edit_modal = true"
                >
                  {{ t("common.create") }}
                </button>
              </template>
            </n-empty>
          </div>
        </n-card>
      </n-flex>
    </n-spin>

    <GatewayRuleEditModal
      @refresh="refreshAll"
      v-model:show="show_edit_modal"
    />
  </div>
</template>

<style scoped>
/* 页头与卡片壳由 hig.css 统一给，这里只补标题行的状态胶囊和内容区兜底高度 */
.gw-title-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.gw-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 22px;
  padding: 0 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 500;
  line-height: 14px;
  background: var(--hig-subtle);
  color: var(--hig-text2);
}
.gw-chip-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
  flex: 0 0 auto;
  opacity: 0.85;
}
.gw-chip[data-tone="ok"] {
  background: color-mix(in srgb, var(--hig-ok) 14%, var(--hig-card));
  color: color-mix(in srgb, var(--hig-ok) 78%, #000);
}
.gw-chip[data-tone="warn"] {
  background: color-mix(in srgb, var(--hig-warn) 14%, var(--hig-card));
  color: var(--hig-warn);
}
.gw-chip[data-tone="err"] {
  background: color-mix(in srgb, var(--hig-err) 14%, var(--hig-card));
  color: var(--hig-err);
}
.gateway-content {
  min-height: 0;
}
.gw-card {
  height: auto;
  flex: 0 0 auto;
}
.gw-sec-head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  flex-wrap: wrap;
}
.gw-sec-head strong {
  font-size: 15px;
  font-weight: 600;
}
.gw-sec-head span {
  color: var(--hig-text3);
  font-size: 12px;
}
.gw-service-grid {
  display: flex;
  flex-direction: column;
}
.gw-service {
  display: flex;
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
  min-height: 58px;
  padding: 10px 4px;
  border: 0;
  border-top: 0.5px solid var(--hig-separator);
  border-radius: 0;
  background: transparent;
}
.gw-service:first-child {
  border-top: 0;
}
.gw-svc-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.gw-svc-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 8px;
  flex: 0 0 auto;
  color: var(--hig-text2);
  background: var(--hig-card);
}
.gw-svc-icon svg {
  width: 18px;
  height: 18px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.gw-svc-icon[data-tone="ok"] {
  color: var(--hig-ok);
}
.gw-svc-icon[data-tone="warn"] {
  color: var(--hig-warn);
}
.gw-svc-icon[data-tone="err"] {
  color: var(--hig-err);
}
.gw-svc-icon[data-tone="prim"] {
  color: var(--hig-accent);
}
.gw-svc-text {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.gw-svc-text strong {
  font-size: 13px;
  font-weight: 600;
  color: var(--hig-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.gw-svc-text span {
  font-size: 11px;
  line-height: 15px;
  color: var(--hig-text3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.gateway-content :deep(.n-empty__description) {
  max-width: 520px;
  margin: 0 auto;
}
@media (max-width: 1100px) {
  .gw-service-grid {
    grid-template-columns: 1fr;
  }
}
</style>
