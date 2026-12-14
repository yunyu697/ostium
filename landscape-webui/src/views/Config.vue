<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { usePreferenceStore } from "@/stores/preference";
import { useMetricConfigStore } from "@/stores/metric_config";
import { useDnsConfigStore } from "@/stores/dns_config";
import { useLanHostnameConfigStore } from "@/stores/lan_hostname_config";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";

import { useTimeConfigStore } from "@/stores/time_config";
import TimeConfigCard from "@/components/config/TimeConfigCard.vue";
import UIConfigCard from "@/components/config/UIConfigCard.vue";
import AppearanceConfigCard from "@/components/config/AppearanceConfigCard.vue";
import LoginBackdropCard from "@/components/config/LoginBackdropCard.vue";
import DNSConfigCard from "@/components/config/DNSConfigCard.vue";
import LanHostnameConfigCard from "@/components/config/LanHostnameConfigCard.vue";
import SelfMonitorConfigCard from "@/components/config/SelfMonitorConfigCard.vue";
import { useCapabilityStore } from "@/stores/capability";
import MetricConfigCard from "@/components/config/MetricConfigCard.vue";
import BackupConfigCard from "@/components/config/BackupConfigCard.vue";
import PasswordConfigCard from "@/components/config/PasswordConfigCard.vue";
import TwoFactorConfigCard from "@/components/config/TwoFactorConfigCard.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageTabs from "@/components/layout/PageTabs.vue";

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

type GroupKey = "appearance" | "access" | "data" | "network";

const active_group = ref<GroupKey>("appearance");

const groups = computed<
  { key: GroupKey; label: string; includes: string; count: number }[]
>(() => [
  {
    key: "appearance",
    label: t("config.group_appearance"),
    includes: t("config.group_appearance_contains"),
    count: 3,
  },
  {
    key: "access",
    label: t("config.group_access"),
    includes: t("config.group_access_contains"),
    count: 2,
  },
  {
    key: "data",
    label: t("config.group_data"),
    includes: t("config.group_data_contains"),
    count: 3,
  },
  {
    key: "network",
    label: t("config.group_network"),
    includes: t("config.group_network_contains"),
    count: capabilities.HAS("mem_track") ? 5 : 4,
  },
]);

const active_meta = computed(() =>
  groups.value.find((g) => g.key === active_group.value)!,
);

const group_tabs = computed(() =>
  groups.value.map((g) => ({ id: g.key, label: g.label })),
);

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
        <h1 class="pg-title">{{ t("routes.config") }}</h1>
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
      <div class="cfg-tabs">
        <PageTabs
          :items="group_tabs"
          :model-value="active_group"
          @update:model-value="active_group = $event as GroupKey"
        />
        <div class="cfg-note">{{ active_meta.includes }}</div>
      </div>

      <section class="cfg-body">
        <div v-show="active_group === 'appearance'" class="cfg-grid">
          <AppearanceConfigCard />
          <UIConfigCard />
          <LoginBackdropCard class="cfg-span" />
        </div>

        <div v-show="active_group === 'access'" class="cfg-grid">
          <PasswordConfigCard />
          <TwoFactorConfigCard />
        </div>

        <div v-show="active_group === 'data'" class="cfg-grid">
          <BackupConfigCard />
          <TimeConfigCard />
          <LanHostnameConfigCard />
        </div>

        <div v-show="active_group === 'network'" class="cfg-grid">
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
          <DNSConfigCard />
          <MetricConfigCard kind="connect" />
          <MetricConfigCard kind="dns" />
          <SelfMonitorConfigCard v-if="capabilities.HAS('mem_track')" />
        </div>
      </section>
    </n-spin>
  </div>
</template>

<style scoped>
.cfg-page .pg-head > :first-child {
  flex: 1 1 auto;
  min-width: 0;
}

.cfg-tabs {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
}

.cfg-note {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.cfg-body {
  margin-top: 12px;
  min-width: 0;
}

/* 设置项两列并排：同一组里的卡片高度差不再拉成长条，宽屏也不留大片空右区。 */
.cfg-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
  align-items: start;
}

.cfg-grid > :deep(.n-card) {
  height: 100%;
  border-radius: var(--hig-r-card);
  box-shadow: none;
}

.cfg-span {
  grid-column: 1 / -1;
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

@media (max-width: 1000px) {
  .cfg-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 640px) {
  .diag-card__row {
    align-items: flex-start;
    flex-direction: column;
  }
}
</style>
