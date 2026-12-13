<script setup lang="ts">
import { computed, h, onMounted, ref } from "vue";
import type { DataTableColumns } from "naive-ui";
import { usePreferenceStore } from "@/stores/preference";
import { useMetricConfigStore } from "@/stores/metric_config";
import { useDnsConfigStore } from "@/stores/dns_config";
import { useLanHostnameConfigStore } from "@/stores/lan_hostname_config";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";

import { useTimeConfigStore } from "@/stores/time_config";
import TimeConfigCard from "@/components/config/TimeConfigCard.vue";
import UIConfigCard from "@/components/config/UIConfigCard.vue";
import DNSConfigCard from "@/components/config/DNSConfigCard.vue";
import LanHostnameConfigCard from "@/components/config/LanHostnameConfigCard.vue";
import SelfMonitorConfigCard from "@/components/config/SelfMonitorConfigCard.vue";
import { useCapabilityStore } from "@/stores/capability";
import MetricConfigCard from "@/components/config/MetricConfigCard.vue";
import BackupConfigCard from "@/components/config/BackupConfigCard.vue";
import PasswordConfigCard from "@/components/config/PasswordConfigCard.vue";
import TwoFactorConfigCard from "@/components/config/TwoFactorConfigCard.vue";
import PageFresh from "@/components/layout/PageFresh.vue";

const { t } = useI18n();
const prefStore = usePreferenceStore();
const timeStore = useTimeConfigStore();
const capabilities = useCapabilityStore();
const metricStore = useMetricConfigStore();
const dnsStore = useDnsConfigStore();
const lanHostnameStore = useLanHostnameConfigStore();
const message = useMessage();
const loading = ref(false);
const load_error = ref(false);

const group_columns = computed<
  DataTableColumns<{ group: string; includes: string; scope: string }>
>(() => [
  {
    title: t("config.col_group"),
    key: "group",
    width: 120,
    render: (row) => h("b", null, row.group),
  },
  { title: t("config.col_contains"), key: "includes" },
  {
    title: t("config.col_scope"),
    key: "scope",
    width: 200,
    render: (row) => h("span", { class: "cfg-scope" }, row.scope),
  },
]);

const group_rows = computed(() => [
  {
    group: t("config.group_appearance"),
    includes: t("config.group_appearance_contains"),
    scope: t("config.group_appearance_scope"),
  },
  {
    group: t("config.group_access"),
    includes: t("config.group_access_contains"),
    scope: t("config.group_access_scope"),
  },
  {
    group: t("config.group_data"),
    includes: t("config.group_data_contains"),
    scope: t("config.group_data_scope"),
  },
  {
    group: t("config.group_network"),
    includes: t("config.group_network_contains"),
    scope: t("config.group_network_scope"),
  },
]);

async function reload() {
  loading.value = true;
  load_error.value = false;
  try {
    await Promise.all([
      prefStore.loadPreferenceForEdit(),
      capabilities.LOAD(),
      metricStore.connect.load(),
      metricStore.dns.load(),
      dnsStore.loadCache(),
      dnsStore.loadDoh(),
      timeStore.loadTimeConfig(),
      lanHostnameStore.loadLanHostnameConfig(),
    ]);
  } catch (e) {
    load_error.value = true;
    message.error(t("config.load_failed"));
    console.error(e);
  } finally {
    loading.value = false;
  }
}

onMounted(reload);
</script>

<template>
  <div class="pg-page cfg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("routes.config") }}</div>
        <div class="pg-lede">{{ t("config.lede") }}</div>
      </div>
      <PageFresh @refresh="reload" />
    </div>

    <n-alert v-if="load_error" type="error" style="margin-bottom: 16px">
      {{ t("common.load_error") }}
    </n-alert>
    <n-spin
      v-else
      :show="loading"
      :description="t('common.loading')"
      :content-style="{ visibility: loading ? 'hidden' : 'visible' }"
    >
      <div class="cfg-stack">
        <n-card class="pg-card">
          <template #header>
            <span>
              {{ t("config.groups_title") }}
              <span class="pg-note">{{ t("config.groups_hint") }}</span>
            </span>
          </template>
          <div class="table-scroll">
            <n-data-table
              :columns="group_columns"
              :data="group_rows"
              :bordered="false"
              :single-line="true"
              size="small"
              :scroll-x="640"
            />
          </div>
        </n-card>

        <div class="cfg-sec">{{ t("config.settings_all") }}</div>

        <n-card id="diag-config" size="small" class="diag-card">
          <div class="diag-card__row">
            <div class="diag-card__text">
              <div class="diag-card__title">
                {{ t("config.diagnostics_title") }}
              </div>
              <div class="diag-card__desc">
                {{ t("config.diagnostics_desc") }}
              </div>
            </div>
            <router-link to="/self-monitor/memory">
              <n-button size="small" secondary type="primary">
                {{ t("config.diagnostics_open") }}
              </n-button>
            </router-link>
          </div>
        </n-card>
        <UIConfigCard />
        <DNSConfigCard />
        <TimeConfigCard />
        <LanHostnameConfigCard />
        <MetricConfigCard kind="connect" />
        <MetricConfigCard kind="dns" />
        <SelfMonitorConfigCard v-if="capabilities.HAS('mem_track')" />
        <PasswordConfigCard />
        <TwoFactorConfigCard />
        <BackupConfigCard />
      </div>
    </n-spin>
  </div>
</template>

<style scoped>
.cfg-stack {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.cfg-sec {
  margin-top: 4px;
  font-size: 14px;
  font-weight: 600;
  line-height: 20px;
  color: var(--hig-text);
}

.cfg-scope {
  color: var(--hig-text3);
}

.diag-card__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}
.diag-card__text {
  min-width: 0;
}
.diag-card__title {
  font-size: 15px;
  font-weight: 600;
  line-height: 22px;
}
.diag-card__desc {
  margin-top: 4px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}
@media (max-width: 640px) {
  .diag-card__row {
    align-items: flex-start;
    flex-direction: column;
  }
}
</style>
