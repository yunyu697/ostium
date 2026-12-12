<script setup lang="ts">
import { onMounted, ref } from "vue";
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

const scrollTarget = () => document.querySelector(".main-body");

onMounted(async () => {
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
});
</script>

<template>
  <div class="config-container">
    <div class="main-content">
      <n-alert v-if="load_error" type="error" style="margin-bottom: 16px">
        {{ t("common.load_error") }}
      </n-alert>
      <n-spin
        v-else
        :show="loading"
        :description="t('common.loading')"
        :content-style="{ visibility: loading ? 'hidden' : 'visible' }"
      >
        <n-space vertical size="large">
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
          <div style="height: 400px"></div>
        </n-space>
      </n-spin>
    </div>

    <!-- 侧边目录容器 -->
    <div class="side-nav hidden-mobile">
      <div class="config-toc">
        <div class="config-toc__title">{{ t("config.directory") }}</div>
        <n-anchor :bound="24" :ignore-gap="true" listen-to=".main-body">
          <n-anchor-link
            v-if="capabilities.HAS('mem_track')"
            :title="t('config.diagnostics_title')"
            href="#diag-config"
          />
          <n-anchor-link :title="t('config.ui_title')" href="#ui-config" />
          <n-anchor-link :title="t('config.dns_title')" href="#dns-config" />
          <n-anchor-link :title="t('config.doh_title')" href="#doh-config" />
          <n-anchor-link :title="t('config.time_title')" href="#time-config" />
          <n-anchor-link
            :title="t('config.lan_hostname_title')"
            href="#lan-hostname-config"
          />
          <n-anchor-link
            :title="t('config.connect_metric_title')"
            href="#connect-metric-config"
          />
          <n-anchor-link
            :title="t('config.dns_metric_title')"
            href="#dns-metric-config"
          />
          <n-anchor-link
            v-if="capabilities.HAS('mem_track')"
            :title="t('config.self_monitor_title')"
            href="#self-monitor-config"
          />
          <n-anchor-link
            :title="t('config.password_title')"
            href="#password-config"
          />
          <n-anchor-link :title="t('config.totp_title')" href="#totp-config" />
          <n-anchor-link
            :title="t('config.backup_title')"
            href="#backup-config"
          />
        </n-anchor>
      </div>
    </div>
  </div>
</template>

<style scoped>
.config-container {
  padding: 20px;
  width: 100%;
  display: flex;
  flex-direction: row;
  align-items: flex-start;
  align-self: flex-start;
  min-height: 100%;
  gap: 20px;
}

.main-content {
  flex: 1;
  min-width: 0; /* 防止内容撑破 flex 容器 */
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

/* 236 = 目录最长项 "DNS over HTTPS（DoH）"（文本实测 179px）+ 链接内距 28 + 目录内距 16
   + 13px 余量；220 时该项被 ellipsis 吃掉 3px（176/179）。见 LS-32。 */
.side-nav {
  width: 236px;
  flex-shrink: 0;
  position: sticky;
  top: 24px;
}

.config-toc {
  box-sizing: border-box;
  padding: 8px;
  border-radius: var(--hig-r-card);
  background: var(--m3-surface-container);
  border: 0;
  max-height: calc(100vh - 120px);
  overflow-y: auto;
  overflow-x: hidden;
}

.config-toc__title {
  padding: 10px 14px 6px;
  color: var(--m3-on-surface);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

/* 响应式：在窄屏下隐藏目录，主内容自动占满 */
@media (max-width: 992px) {
  .hidden-mobile {
    display: none;
  }
  .config-container {
    gap: 0;
  }
}

:deep(.n-anchor) {
  width: 100%;
  box-sizing: border-box;
}
:deep(.n-anchor-link) {
  box-sizing: border-box;
  padding: 10px 14px;
  border-radius: var(--hig-r-ctl);
  font-size: 14px;
  transition:
    background-color 0.18s ease,
    color 0.18s ease;
}

:deep(.n-anchor-link:hover) {
  background: color-mix(in srgb, var(--m3-primary) 7%, transparent);
}

:deep(.n-anchor-link.n-anchor-link--active) {
  background: var(--m3-secondary-container);
  color: var(--m3-on-secondary-container);
  font-weight: 500;
}
</style>
