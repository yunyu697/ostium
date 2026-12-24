<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import LabelHint from "./LabelHint.vue";
import { useObservabilityStore } from "@/stores/observability";

const props = defineProps<{ kind: "snmp" | "syslog" | "flow" }>();

const { t } = useI18n();
const message = useMessage();
const store = useObservabilityStore();

const snmp = computed(() => store.draft?.snmp ?? null);
const syslog = computed(() => store.draft?.syslog ?? null);
const flow = computed(() => store.draft?.flow ?? null);
const snap = computed(() => store.snapshot);

const probe_result = computed(() =>
  store.last_probe && store.last_probe.kind === props.kind
    ? store.last_probe.result
    : null,
);

const probe_tone = computed(() => {
  switch (probe_result.value?.state) {
    case "ok":
      return "ok";
    case "unconfirmed":
      return "warn";
    case "failed":
      return "err";
    default:
      return "idle";
  }
});

const probe_label = computed(() => {
  switch (probe_result.value?.state) {
    case "ok":
      return t("config.obs_probe_ok");
    case "unconfirmed":
      return t("config.obs_probe_unconfirmed");
    case "failed":
      return t("config.obs_probe_failed");
    default:
      return "";
  }
});

const title = computed(() => t(`config.obs_${props.kind}_title`));
const hint = computed(() => t(`config.obs_${props.kind}_desc`));

/** 最近一次失败的原文；只在「当前没有连续失败」时降级为提示，不当作当前故障。 */
const last_error = computed(() => {
  if (props.kind === "snmp") return snap.value?.snmp.runtime.last_error ?? "";
  if (props.kind === "syslog")
    return snap.value?.syslog.runtime.last_error ?? "";
  return snap.value?.flow.runtime.last_error ?? "";
});

/** 连续失败次数：>0 才说明现在仍然断着。SNMP 没有连续失败计数，有 last_error 即视为当前异常。 */
const streak = computed(() => {
  if (props.kind === "snmp") {
    return snap.value?.snmp.runtime.last_error ? 1 : 0;
  }
  if (props.kind === "syslog") {
    return snap.value?.syslog.runtime.consecutive_failures ?? 0;
  }
  return snap.value?.flow.runtime.consecutive_failures ?? 0;
});

/** true = 当前仍在失败（红字）；false 且 last_error 非空 = 已恢复，只留一行浅色「上次失败」。 */
const failing_now = computed(() => streak.value > 0);

const auth_protocols = [
  "none",
  "md5",
  "sha1",
  "sha224",
  "sha256",
  "sha384",
  "sha512",
] as const;
const priv_protocols = ["none", "des", "aes128"] as const;
const transports = ["udp", "tcp"] as const;
const levels = ["error", "warn", "info", "debug"] as const;
const facilities = Array.from({ length: 24 }, (_, index) => index);
const facility_name = (value: number) => {
  if (value === 0) return t("config.obs_facility_kern");
  if (value === 1) return t("config.obs_facility_user");
  if (value >= 16) return `local${value - 16}`;
  return String(value);
};

async function handleSave() {
  try {
    await store.save();
    message.success(t("config.save_success"));
  } catch (error: any) {
    message.error(`${t("config.save_failed")}: ${error?.message ?? error}`);
  }
}

async function handleProbe() {
  try {
    const result = await store.probe(props.kind);
    if (result?.state === "failed") message.warning(result.detail);
    else message.success(result?.detail ?? t("config.obs_probe_done"));
  } catch (error: any) {
    message.error(`${t("config.obs_probe_error")}: ${error?.message ?? error}`);
  }
}

onMounted(() => {
  if (!store.available) store.load();
});
</script>

<template>
  <n-card :title="title">
    <template #header-extra>
      <div class="obs-actions">
        <n-button
          secondary
          :loading="store.testing"
          :disabled="store.saving || store.loading"
          @click="handleProbe"
          >{{ t("config.obs_probe") }}</n-button
        >
        <n-button type="primary" :loading="store.saving" @click="handleSave">{{
          t("config.obs_save")
        }}</n-button>
      </div>
    </template>

    <div class="obs-hint">{{ hint }}</div>

    <n-alert
      v-if="store.error"
      type="error"
      :show-icon="false"
      class="obs-alert"
    >
      {{ store.error }}
    </n-alert>

    <!-- SNMP -->
    <n-form
      v-if="kind === 'snmp' && snmp"
      label-placement="left"
      label-width="150"
    >
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_enabled')"
        /></template>
        <n-switch v-model:value="snmp.enabled" />
      </n-form-item>

      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_port')"
            :hint="t('config.obs_snmp_port_hint')"
          />
        </template>
        <n-input-number v-model:value="snmp.port" :min="1" :max="65535" />
        <template #feedback>
          {{
            t("config.obs_snmp_listening", {
              port: snap?.snmp.runtime.port ?? snmp.port,
              listening: snap?.snmp.runtime.listening
                ? t("config.obs_listening")
                : t("config.obs_not_listening"),
            })
          }}
        </template>
      </n-form-item>

      <n-divider title-placement="left">{{
        t("config.obs_snmp_v2c")
      }}</n-divider>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_enabled')"
        /></template>
        <n-switch v-model:value="snmp.v2c_enabled" />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_community')"
            :hint="t('config.obs_community_hint')"
          />
        </template>
        <n-input
          v-model:value="snmp.community"
          type="password"
          show-password-on="click"
          :placeholder="
            snap?.snmp.community_configured
              ? t('config.obs_secret_keep')
              : t('config.obs_secret_empty')
          "
        />
      </n-form-item>

      <n-divider title-placement="left">{{
        t("config.obs_snmp_v3")
      }}</n-divider>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_enabled')"
        /></template>
        <n-switch v-model:value="snmp.v3_enabled" />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled">
        <template #label
          ><LabelHint :label="t('config.obs_username')"
        /></template>
        <n-input v-model:value="snmp.v3_username" />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled">
        <template #label
          ><LabelHint :label="t('config.obs_auth_protocol')"
        /></template>
        <n-select
          v-model:value="snmp.v3_auth_protocol"
          :options="auth_protocols.map((value) => ({ label: value, value }))"
        />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled && snmp.v3_auth_protocol !== 'none'">
        <template #label
          ><LabelHint :label="t('config.obs_auth_secret')"
        /></template>
        <n-input
          v-model:value="snmp.v3_auth_secret"
          type="password"
          show-password-on="click"
          :placeholder="
            snap?.snmp.auth_secret_configured
              ? t('config.obs_secret_keep')
              : t('config.obs_secret_empty')
          "
        />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled">
        <template #label
          ><LabelHint :label="t('config.obs_priv_protocol')"
        /></template>
        <n-select
          v-model:value="snmp.v3_priv_protocol"
          :options="priv_protocols.map((value) => ({ label: value, value }))"
          :disabled="snmp.v3_auth_protocol === 'none'"
        />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled && snmp.v3_priv_protocol !== 'none'">
        <template #label
          ><LabelHint :label="t('config.obs_priv_secret')"
        /></template>
        <n-input
          v-model:value="snmp.v3_priv_secret"
          type="password"
          show-password-on="click"
          :placeholder="
            snap?.snmp.priv_secret_configured
              ? t('config.obs_secret_keep')
              : t('config.obs_secret_empty')
          "
        />
      </n-form-item>
      <n-form-item v-if="snmp.v3_enabled">
        <template #label>
          <LabelHint
            :label="t('config.obs_engine_id')"
            :hint="t('config.obs_engine_hint')"
          />
        </template>
        <span class="obs-mono">{{
          snap?.snmp.v3_engine_id || t("config.obs_engine_pending")
        }}</span>
      </n-form-item>

      <n-divider title-placement="left">{{
        t("config.obs_snmp_access")
      }}</n-divider>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_allowed_sources')"
            :hint="t('config.obs_allowed_hint')"
          />
        </template>
        <n-dynamic-tags v-model:value="snmp.allowed_sources" :max="32" />
      </n-form-item>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_sys_contact')"
        /></template>
        <n-input v-model:value="snmp.sys_contact" />
      </n-form-item>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_sys_location')"
        /></template>
        <n-input v-model:value="snmp.sys_location" />
      </n-form-item>

      <div class="obs-runtime">
        {{
          t("config.obs_snmp_runtime", {
            mib: snap?.snmp.runtime.mib_entries ?? 0,
            total: snap?.snmp.runtime.requests_total ?? 0,
            v2c: snap?.snmp.runtime.v2c_requests ?? 0,
            v3: snap?.snmp.runtime.v3_requests ?? 0,
            sets: snap?.snmp.runtime.rejected_sets ?? 0,
          })
        }}
      </div>
    </n-form>

    <!-- syslog -->
    <n-form
      v-else-if="kind === 'syslog' && syslog"
      label-placement="left"
      label-width="150"
    >
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_enabled')"
        /></template>
        <n-switch v-model:value="syslog.enabled" />
      </n-form-item>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_target')"
        /></template>
        <n-input v-model:value="syslog.target" placeholder="192.0.2.10" />
      </n-form-item>
      <n-form-item>
        <template #label><LabelHint :label="t('config.obs_port')" /></template>
        <n-input-number v-model:value="syslog.port" :min="1" :max="65535" />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_transport')"
            :hint="t('config.obs_transport_hint')"
          />
        </template>
        <n-select
          v-model:value="syslog.transport"
          :options="
            transports.map((value) => ({ label: value.toUpperCase(), value }))
          "
        />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_facility')"
            :hint="t('config.obs_facility_hint')"
          />
        </template>
        <n-select
          v-model:value="syslog.facility"
          :options="
            facilities.map((value) => ({
              label: `${value} · ${facility_name(value)}`,
              value,
            }))
          "
        />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_min_level')"
            :hint="t('config.obs_min_level_hint')"
          />
        </template>
        <n-select
          v-model:value="syslog.min_level"
          :options="
            levels.map((value) => ({ label: value.toUpperCase(), value }))
          "
        />
      </n-form-item>

      <div class="obs-runtime">
        {{
          t("config.obs_syslog_runtime", {
            sent: snap?.syslog.runtime.sent ?? 0,
            failed: snap?.syslog.runtime.failed ?? 0,
            retried: snap?.syslog.runtime.retried ?? 0,
            streak: snap?.syslog.runtime.consecutive_failures ?? 0,
            queued: snap?.syslog.runtime.queued ?? 0,
          })
        }}
      </div>
    </n-form>

    <!-- flow -->
    <n-form
      v-else-if="kind === 'flow' && flow"
      label-placement="left"
      label-width="150"
    >
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_enabled')"
        /></template>
        <n-switch v-model:value="flow.enabled" />
      </n-form-item>
      <n-form-item>
        <template #label
          ><LabelHint :label="t('config.obs_collector')"
        /></template>
        <n-input v-model:value="flow.collector" placeholder="192.0.2.10" />
      </n-form-item>
      <n-form-item>
        <template #label><LabelHint :label="t('config.obs_port')" /></template>
        <n-input-number v-model:value="flow.port" :min="1" :max="65535" />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_interval')"
            :hint="t('config.obs_interval_hint')"
          />
        </template>
        <n-input-number
          v-model:value="flow.interval_secs"
          :min="10"
          :max="300"
        />
      </n-form-item>
      <n-form-item>
        <template #label>
          <LabelHint
            :label="t('config.obs_engine_id_flow')"
            :hint="t('config.obs_flow_engine_hint')"
          />
        </template>
        <n-input-number v-model:value="flow.engine_id" :min="0" :max="255" />
      </n-form-item>

      <div class="obs-runtime">
        {{
          t("config.obs_flow_runtime", {
            packets: snap?.flow.runtime.packets_sent ?? 0,
            records: snap?.flow.runtime.records_sent ?? 0,
            tracked: snap?.flow.runtime.tracked_flows ?? 0,
            ipv6: snap?.flow.runtime.skipped_ipv6 ?? 0,
            streak: snap?.flow.runtime.consecutive_failures ?? 0,
          })
        }}
      </div>
    </n-form>

    <div
      v-if="probe_result"
      class="obs-probe"
      :class="`obs-probe--${probe_tone}`"
    >
      <span class="obs-probe__tag">{{ probe_label }}</span>
      <span class="obs-probe__text">{{ probe_result.detail }}</span>
      <span class="obs-probe__ms">{{ probe_result.elapsed_ms }} ms</span>
    </div>

    <div
      v-if="last_error"
      class="obs-last-error"
      :class="{ 'obs-last-error--stale': !failing_now }"
    >
      <span v-if="!failing_now" class="obs-last-error__tag">{{
        t("config.obs_last_error_stale")
      }}</span>
      {{ last_error }}
    </div>
  </n-card>
</template>

<style scoped>
.obs-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
.obs-hint {
  margin-bottom: 12px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
.obs-alert {
  margin-bottom: 12px;
}
.obs-mono {
  font-family: var(
    --hig-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    monospace
  );
  font-size: 12px;
  color: var(--hig-text2);
}
.obs-runtime {
  margin-top: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--hig-separator);
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
.obs-probe {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-top: 12px;
  font-size: 12px;
  line-height: 18px;
}
.obs-probe__tag {
  flex: none;
  font-weight: 600;
}
.obs-probe__text {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--hig-text2);
}
.obs-probe__ms {
  flex: none;
  color: var(--hig-text3);
}
.obs-probe--ok .obs-probe__tag {
  color: var(--hig-ok);
}
.obs-probe--warn .obs-probe__tag {
  color: var(--hig-warn);
}
.obs-probe--err .obs-probe__tag {
  color: var(--hig-err);
}
.obs-last-error {
  margin-top: 8px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-warn);
  word-break: break-all;
}
/* 已恢复：保留一条可追溯的最近失败，但不再用告警色冒充当前故障。 */
.obs-last-error--stale {
  color: var(--hig-text-2);
}
.obs-last-error__tag {
  margin-right: 4px;
  opacity: 0.75;
}
</style>
