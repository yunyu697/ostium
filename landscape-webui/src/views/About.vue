<script setup lang="ts">
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const version = __APP_VERSION__;
</script>

<template>
  <div class="pg-page about-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("routes.about") }}</div>
        <div class="pg-lede">{{ t("about.lede") }}</div>
      </div>
    </div>

    <n-card class="pg-card">
      <template #header>
        <span>{{ t("about.section") }}</span>
      </template>

      <div class="about-body">
        <div class="about-brand">
          <div class="about-name">Ostium</div>
          <div class="about-sub">Router Console</div>
          <p class="about-intro">{{ t("about.description") }}</p>
        </div>

        <div class="about-kv">
          <div class="about-row">
            <span class="about-label">{{ t("about.version_label") }}</span>
            <span class="about-value about-mono">{{ version }}</span>
          </div>
          <div class="about-row">
            <span class="about-label">{{ t("about.runtime_label") }}</span>
            <span class="about-value about-mono">landscape-webserver</span>
          </div>
          <div class="about-row">
            <span class="about-label">{{ t("about.license_label") }}</span>
            <span class="about-value">GPLv3</span>
          </div>
        </div>
      </div>
    </n-card>
  </div>
</template>

<style scoped>
.about-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 320px;
  gap: 40px;
  align-items: start;
  padding: 4px 2px 8px;
}

.about-name {
  font-size: 28px;
  font-weight: 600;
  line-height: 36px;
  color: var(--hig-text);
}

.about-sub {
  margin-top: 2px;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.about-intro {
  margin: 16px 0 0;
  max-width: 46em;
  font-size: 13px;
  line-height: 21px;
  color: var(--hig-text2);
}

.about-kv {
  border: 1px solid var(--hig-border);
  border-radius: 10px;
  overflow: hidden;
}

.about-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 40px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--hig-border);
}

.about-row:last-child {
  border-bottom: 0;
}

.about-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.about-value {
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text);
  text-align: right;
  word-break: break-all;
}

.about-mono {
  font-family: var(--hig-font-mono);
}

@media (max-width: 860px) {
  .about-body {
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
  }
}
</style>
