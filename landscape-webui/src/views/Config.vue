<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { usePreferenceStore } from "@/stores/preference";
import { useMetricConfigStore } from "@/stores/metric_config";
import { useDnsConfigStore } from "@/stores/dns_config";
import { useLanHostnameConfigStore } from "@/stores/lan_hostname_config";
import { useWebAccessConfigStore } from "@/stores/web_access_config";
import { useObservabilityStore } from "@/stores/observability";
import { useMdnsReflectStore } from "@/stores/mdns_reflect";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import { useQueryState } from "@/composables/useQueryState";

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
import ObservabilityConfigCard from "@/components/config/ObservabilityConfigCard.vue";
import BondingConfigCard from "@/components/config/BondingConfigCard.vue";
import HaConfigCard from "@/components/config/HaConfigCard.vue";
import MdnsReflectConfigCard from "@/components/config/MdnsReflectConfigCard.vue";
import BackupConfigCard from "@/components/config/BackupConfigCard.vue";
import ConfigHistoryCard from "@/components/config/ConfigHistoryCard.vue";
import AppDataBackupCard from "@/components/platform/AppDataBackupCard.vue";
import PasswordConfigCard from "@/components/config/PasswordConfigCard.vue";
import TwoFactorConfigCard from "@/components/config/TwoFactorConfigCard.vue";
import WebAccessConfigCard from "@/components/config/WebAccessConfigCard.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import PageTabs from "@/components/layout/PageTabs.vue";

const { t } = useI18n();
const prefStore = usePreferenceStore();
const timeStore = useTimeConfigStore();
const capabilities = useCapabilityStore();
const metricStore = useMetricConfigStore();
const dnsStore = useDnsConfigStore();
const lanHostnameStore = useLanHostnameConfigStore();
const webAccessStore = useWebAccessConfigStore();
const observabilityStore = useObservabilityStore();
const mdnsReflectStore = useMdnsReflectStore();
const message = useMessage();
const loading = ref(false);
const load_error = ref(false);
const history_ref = ref<{ refresh: () => Promise<void> } | null>(null);

type GroupKey = "appearance" | "access" | "data" | "network" | "monitor";

const active_group = useQueryState<GroupKey>("tab", "appearance", [
  "appearance",
  "access",
  "data",
  "network",
  "monitor",
]);

const groups = computed<{ key: GroupKey; label: string }[]>(() => [
  {
    key: "appearance",
    label: t("config.group_appearance"),
  },
  {
    key: "access",
    label: t("config.group_access"),
  },
  {
    key: "data",
    label: t("config.group_data"),
  },
  {
    key: "network",
    label: t("config.group_network"),
  },
  {
    key: "monitor",
    label: t("config.group_monitor"),
  },
]);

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
      webAccessStore.loadWebAccessConfig().catch((e) => {
        webAccessStore.available = false;
        console.warn("web access config unavailable", e);
      }),
      history_ref.value?.refresh() ?? Promise.resolve(),
      observabilityStore.load(),
      mdnsReflectStore.load(),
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
      <span>{{ t("common.load_error") }}</span>
      <button type="button" class="list-act" @click="reload()">
        {{ t("common.retry") }}
      </button>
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
      </div>

      <section class="cfg-body">
        <div v-show="active_group === 'appearance'" class="cfg-grid">
          <AppearanceConfigCard class="cfg-7" />
          <UIConfigCard class="cfg-5" />
          <LoginBackdropCard class="cfg-12 cfg-backdrop" />
        </div>

        <div v-show="active_group === 'access'" class="cfg-grid">
          <PasswordConfigCard class="cfg-6" />
          <TwoFactorConfigCard class="cfg-6" />
        </div>

        <div v-show="active_group === 'data'" class="cfg-grid">
          <BackupConfigCard class="cfg-7" />
          <AppDataBackupCard class="cfg-5" />
          <ConfigHistoryCard ref="history_ref" class="cfg-12" />
          <LanHostnameConfigCard class="cfg-5" />
          <TimeConfigCard class="cfg-12" />
        </div>

        <div v-show="active_group === 'network'" class="cfg-grid">
          <WebAccessConfigCard class="cfg-12">
            <template #diagnostics>
              <div class="diag-side">
                <div class="diag-card__title">
                  {{ t("config.diagnostics_title") }}
                </div>
                <div class="diag-card__desc">
                  {{ t("config.diagnostics_desc") }}
                </div>
                <router-link to="/self-monitor/memory">
                  <n-button secondary type="primary">
                    {{ t("config.diagnostics_open") }}
                  </n-button>
                </router-link>
              </div>
            </template>
          </WebAccessConfigCard>
          <DNSConfigCard part="cache" class="cfg-7" />
          <DNSConfigCard part="doh" class="cfg-5" />
          <MetricConfigCard kind="connect" class="cfg-12" />
          <MetricConfigCard kind="dns" class="cfg-12" />
          <SelfMonitorConfigCard
            v-if="capabilities.HAS('mem_track')"
            class="cfg-12"
          />
          <MdnsReflectConfigCard class="cfg-12" />
          <BondingConfigCard class="cfg-12" />
          <HaConfigCard class="cfg-12" />
        </div>

        <div v-show="active_group === 'monitor'" class="cfg-grid">
          <ObservabilityConfigCard kind="snmp" class="cfg-12" />
          <ObservabilityConfigCard kind="syslog" class="cfg-6" />
          <ObservabilityConfigCard kind="flow" class="cfg-6" />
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
  margin-top: 20px;
  min-width: 0;
}

/*
 * 12 栏：卡片按内容跨 5/6/7/12（AGENTS §7.4），不写死两列 566/566。
 */
.cfg-grid {
  --cfg-label-w: 120px;
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  grid-auto-flow: row dense;
  gap: 20px;
  /* 卡片高度由内容决定：同一行顶部对齐、不互相拉伸，避免短卡里出现大片空白。 */
  align-items: start;
}
.cfg-5 {
  grid-column: span 5;
}
.cfg-6 {
  grid-column: span 6;
}
.cfg-7 {
  grid-column: span 7;
}
.cfg-12 {
  grid-column: 1 / -1;
}
/* 品牌图/动态需要整行；纯色只有 8 个色块和取色器，随上方主题卡占 7 栏。 */
.cfg-grid > :deep(.cfg-backdrop:has(.bd-solid)) {
  grid-column: span 7;
}

/*
 * 段壳：卡头 44 只放段名与右缘保存线，卡内容自己就是面板（白底 + 1px + 圆角 16）。
 * `n-card` 自带的边框与底色全去掉，否则会变成「砖套砖」（CONTROLS §3-16/§3-17）。
 */
.cfg-grid > :deep(.n-card) {
  height: auto;
  padding: 0 !important;
  border: none !important;
  background: transparent !important;
  border-radius: 0 !important;
  box-shadow: none !important;
}
.cfg-page :deep(.n-card-header) {
  box-sizing: border-box;
  min-height: 44px !important;
  padding: 0 !important;
  align-items: center !important;
}
.cfg-page :deep(.n-card-header__extra) {
  /* 保存线贴段头右缘：naive 的 header 不保证 extra 靠右 */
  margin-left: auto;
}
.cfg-page :deep(.n-card-header__main) {
  /* 段名吃满剩余宽度，保存线才会真正贴到段头右缘 */
  flex: 1 1 auto;
  min-width: 0;
  font-size: 16px;
  font-weight: 600;
  line-height: 22px;
}
.cfg-page :deep(.n-card-content) {
  padding: 16px;
  background: var(--v0-panel, #fff);
  border: 1px solid var(--v0-line, #e2e7ee);
  border-radius: var(--v0-r-brick, 16px);
}
/*
 * 段头右缘的保存键沿用 naive primary（旧 hig 蓝 #3568d8），
 * 与 v0 令牌 --v0-acc(#2563eb) 不一致：这是全站按钮令牌统一的事，
 * 不在本页单独改色，否则同页与邻页会出现两种蓝（先挂账）。
 */

/*
 * 字段行按稿取值：行 70（上留 18 + 控件 34 + 下留 18）、行底 1px 分隔、
 * 标签 120 左对齐 12.5 淡色、控件 300。Naive 默认给空反馈也留 24，且行距 12、
 * 标签 160 右对齐，三处一起让设置页显得又散又对不齐。
 */
.cfg-page :deep(.n-form-item) {
  grid-template-columns: minmax(var(--cfg-label-w), max-content) minmax(
      0,
      1fr
    ) !important;
  grid-template-rows: 34px auto !important;
  margin-bottom: 0;
  padding: 18px 0;
  border-bottom: 1px solid var(--v0-line2, #f1f4f8);
}
.cfg-page :deep(.n-form-item:last-child) {
  border-bottom: none;
}
.cfg-page :deep(.n-form-item-label),
.cfg-page :deep(.n-form-item-label .n-form-item-label__text) {
  white-space: nowrap;
}
.cfg-page :deep(.n-form-item-label) {
  grid-column: 1;
  /* 标签 120 起、超长中文按内容伸（"启用局域网主机名解析"在 120 里会被折成两行） */
  width: auto !important;
  padding: 0 12px 0 0;
  font-size: 12.5px;
  line-height: 20px;
  color: var(--v0-mut, #6a7480);
  text-align: left;
}
.cfg-page :deep(.n-form-item-blank) {
  grid-column: 2;
  min-height: 34px;
}
.cfg-page :deep(.n-form-item-feedback-wrapper) {
  min-height: 0;
}
.cfg-page :deep(.n-form-item-feedback) {
  grid-column: 2;
  min-height: 0;
  padding-top: 2px;
  font-size: 11px;
  line-height: 16px;
  color: var(--hig-text3);
}

/* 控件宽度按类型固定：数值 160、选择 300、文本 320、文本域 640。 */
.cfg-page :deep(.n-input-number) {
  width: 160px !important;
}
.cfg-page :deep(.n-select) {
  width: 100%;
  max-width: 300px !important;
}
.cfg-page :deep(.n-input:not(.n-input--textarea)) {
  width: 100% !important;
  max-width: 320px !important;
}
.cfg-page :deep(.n-input--textarea) {
  width: 100% !important;
  max-width: 640px !important;
}
.cfg-page :deep(.n-button) {
  border-radius: var(--hig-r-ctl);
}
.cfg-page :deep(.n-divider) {
  margin: 16px 0;
}

.cfg-span {
  grid-column: 1 / -1;
}

.diag-side {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
}
.diag-side :deep(.n-button) {
  margin-top: 8px;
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

/* 1000–1199：12 栏内收成 6/12；641–999 落单列（ui-control-baseline §1.6）。 */
@media (max-width: 1199px) {
  .cfg-5,
  .cfg-7,
  .cfg-grid > :deep(.cfg-backdrop:has(.bd-solid)) {
    grid-column: span 6;
  }
}
@media (max-width: 999px) {
  .cfg-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
  }
  .cfg-5,
  .cfg-6,
  .cfg-7,
  .cfg-12,
  .cfg-grid > :deep(.cfg-backdrop:has(.bd-solid)) {
    grid-column: 1 / -1;
  }
}

/* 窄窗口标签换到控件上方，固定 140px 标签列不再挤压输入框。 */
@media (max-width: 640px) {
  .cfg-page :deep(.n-card-header) {
    padding: 16px 16px 0;
  }
  .cfg-page :deep(.n-card-content) {
    padding: 16px;
  }
  /* 窄窗口改成横排表单：标签在上、控件满宽，直接绕开 Naive 的命名网格行。 */
  .cfg-page :deep(.n-form-item) {
    display: flex !important;
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
  }
  .cfg-page :deep(.n-form-item-label) {
    width: auto !important;
    min-height: 20px !important;
    padding: 0 !important;
    text-align: left;
  }
  .cfg-page :deep(.n-form-item-blank),
  .cfg-page :deep(.n-form-item-feedback) {
    width: 100%;
  }
  .diag-card__row {
    align-items: flex-start;
    flex-direction: column;
  }
}
</style>
