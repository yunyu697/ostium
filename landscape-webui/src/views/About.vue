<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { Renew } from "@vicons/carbon";
import OstiumMark from "../components/brand/OstiumMark.vue";
import { useSystemUpdateStore } from "@/stores/systemUpdate";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const update = useSystemUpdateStore();
const version = computed(() => update.current || __APP_VERSION__);

function openUpdate() {
  update.openPanel();
}

onMounted(() => {
  void update.load();
  if (route.query.update === "1") {
    update.openPanel();
    void router.replace({ path: "/about", query: {} });
  }
});
</script>

<template>
  <div class="pg-page pg-narrow about-page">
    <div class="pg-head about-head-row">
      <div>
        <h1 class="pg-title">{{ t("routes.about") }}</h1>
        <div class="pg-lede">{{ t("about.lede") }}</div>
      </div>
      <div class="about-head-actions">
        <n-tag
          v-if="update.available && update.latest"
          size="small"
          type="warning"
          :bordered="false"
        >
          {{ t("about.update.newer") }} · v{{ update.latest.version }}
        </n-tag>
        <n-button size="small" secondary @click="openUpdate">
          <template #icon>
            <n-icon :component="Renew" :size="16" />
          </template>
          {{ t("about.update.check") }}
        </n-button>
      </div>
    </div>

    <n-card class="pg-card about-card">
      <div class="about-inner">
        <div class="about-head">
          <div class="about-mark"><OstiumMark /></div>
          <div class="about-id">
            <div class="about-name">Ostium</div>
            <div class="about-sub">Router Console</div>
          </div>
          <span class="about-version about-mono">v{{ version }}</span>
        </div>

        <p class="about-intro">{{ t("about.description") }}</p>

        <div class="about-upstream">
          <div class="about-upstream-head">
            <span class="about-upstream-label">{{
              t("about.license_project_name")
            }}</span>
            <a
              class="about-upstream-link"
              href="https://github.com/ThisSeanZhang/landscape"
              target="_blank"
              rel="noopener noreferrer"
            >
              {{ t("about.upstream_repo") }}
            </a>
          </div>
          <p class="about-upstream-note">{{ t("about.upstream_note") }}</p>
        </div>

        <div class="about-meta">
          <div class="about-item">
            <span class="about-label">{{ t("about.version_label") }}</span>
            <span class="about-value about-mono">{{ version }}</span>
          </div>
          <div class="about-item">
            <span class="about-label">{{ t("about.runtime_label") }}</span>
            <span class="about-value about-mono">Ostium Web</span>
          </div>
          <div class="about-item">
            <span class="about-label">{{ t("about.license_label") }}</span>
            <span class="about-value">GPLv3</span>
          </div>
        </div>
      </div>
    </n-card>
  </div>
</template>

<style scoped>
.about-page {
  max-width: 860px;
}

.about-head-row {
  align-items: flex-end;
}

.about-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}

.about-inner {
  padding: 22px 24px 20px;
}

.about-head {
  display: flex;
  align-items: center;
  gap: 14px;
}

.about-mark {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  flex: none;
  color: var(--hig-text);
}

.about-mark :deep(svg) {
  width: 40px;
  height: 40px;
  display: block;
}

.about-id {
  min-width: 0;
}

.about-name {
  font-size: 22px;
  font-weight: 700;
  line-height: 28px;
  letter-spacing: -0.2px;
  color: var(--hig-text);
}

.about-sub {
  margin-top: 2px;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.about-version {
  margin-left: auto;
  padding: 4px 10px;
  border: 1px solid var(--hig-border);
  border-radius: 999px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text2);
  white-space: nowrap;
}

.about-intro {
  margin: 18px 0 0;
  max-width: none;
  font-size: 14px;
  line-height: 23px;
  color: var(--hig-text2);
}

.about-upstream {
  margin-top: 18px;
  padding: 12px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-field);
}

.about-upstream-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.about-upstream-label {
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
  color: var(--hig-text);
}

.about-upstream-link {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-accent-on-tint);
  text-decoration: none;
  white-space: nowrap;
}

.about-upstream-link:hover {
  text-decoration: underline;
}

.about-upstream-note {
  margin: 6px 0 0;
  font-size: 12px;
  line-height: 19px;
  color: var(--hig-text3);
}

.about-meta {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  margin-top: 20px;
  padding-top: 18px;
  border-top: 1px solid var(--hig-separator);
}

.about-item {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  padding-right: 20px;
}

.about-item + .about-item {
  padding-left: 20px;
  border-left: 1px solid var(--hig-separator);
}

.about-label {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.about-value {
  font-size: 14px;
  line-height: 22px;
  color: var(--hig-text);
  word-break: break-all;
}

.about-mono {
  font-family: var(--hig-font-mono);
}

@media (max-width: 720px) {
  .about-head-row {
    align-items: flex-start;
    flex-direction: column;
    gap: 12px;
  }

  .about-head-actions {
    align-self: stretch;
    justify-content: space-between;
  }

  .about-inner {
    padding: 18px 16px 16px;
  }

  .about-meta {
    grid-template-columns: minmax(0, 1fr);
  }

  .about-item {
    flex-direction: row;
    align-items: baseline;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 0;
  }

  .about-item + .about-item {
    padding-left: 0;
    border-left: 0;
    border-top: 1px solid var(--hig-separator);
  }
}
</style>
