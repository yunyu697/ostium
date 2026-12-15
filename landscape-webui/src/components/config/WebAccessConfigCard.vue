<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { useWebAccessConfigStore } from "@/stores/web_access_config";

const store = useWebAccessConfigStore();
const message = useMessage();
const { t } = useI18n();
const saving = ref(false);
const restartPending = ref(false);

const host = computed(() => window.location.hostname);

function httpUrl(port: number) {
  return `http://${host.value}${port === 80 ? "" : `:${port}`}`;
}

function httpsUrl(port: number) {
  return `https://${host.value}${port === 443 ? "" : `:${port}`}`;
}

const liveUrl = computed(() => httpsUrl(store.liveHttpsPort));
const nextUrl = computed(() => httpsUrl(store.httpsPort));

function validPort(value: number) {
  return Number.isInteger(value) && value >= 1 && value <= 65535;
}

async function save() {
  if (!validPort(store.port) || !validPort(store.httpsPort)) {
    message.error(t("config.web_access_invalid"));
    return;
  }
  if (store.port === store.httpsPort) {
    message.error(t("config.web_access_same"));
    return;
  }
  saving.value = true;
  try {
    restartPending.value = await store.saveWebAccessConfig();
    message.success(t("config.save_success"));
  } catch (e: any) {
    if (!e?.error_id) {
      message.error(t("config.save_failed") + ": " + e.message);
    }
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <n-card
    v-if="store.available"
    :title="t('config.web_access_title')"
    id="web-access-config"
  >
    <template #header-extra>
      <n-button type="primary" :loading="saving" @click="save">
        {{ t("config.web_access_save") }}
      </n-button>
    </template>

    <div class="web-access-layout">
      <div class="web-access-main">
        <div class="web-access-desc">{{ t("config.web_access_desc") }}</div>

        <n-form label-placement="left" label-width="140">
          <n-form-item :label="t('config.web_access_http')">
            <n-input-number
              v-model:value="store.port"
              :min="1"
              :max="65535"
              :show-button="false"
              style="width: 160px"
            />
            <template #feedback>{{
              t("config.web_access_http_desc")
            }}</template>
          </n-form-item>
          <n-form-item :label="t('config.web_access_https')">
            <n-input-number
              v-model:value="store.httpsPort"
              :min="1"
              :max="65535"
              :show-button="false"
              style="width: 160px"
            />
            <template #feedback>{{
              t("config.web_access_https_desc")
            }}</template>
          </n-form-item>
        </n-form>
      </div>

      <div class="web-access-side">
        <div class="web-access-urls">
          <div>
            <span class="web-access-label">{{
              t("config.web_access_current")
            }}</span>
            <span class="web-access-url">{{ liveUrl }}</span>
          </div>
          <div>
            <span class="web-access-label">{{
              t("config.web_access_next")
            }}</span>
            <span class="web-access-url">{{ nextUrl }}</span>
          </div>
        </div>

        <n-alert
          v-if="restartPending"
          type="info"
          :show-icon="true"
          class="web-access-note"
        >
          {{ t("config.web_access_restart") }}
        </n-alert>

        <div v-if="$slots.diagnostics" class="web-access-diag">
          <slot name="diagnostics" />
        </div>
      </div>
    </div>
  </n-card>
</template>

<style scoped>
.web-access-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 360px;
  gap: 24px;
  align-items: start;
}

.web-access-main,
.web-access-side {
  min-width: 0;
}

.web-access-desc {
  margin-bottom: 14px;
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.web-access-urls {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  border-radius: var(--hig-r-ctl);
  background: var(--hig-subtle);
}

.web-access-urls > div {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}

.web-access-label {
  flex: none;
  font-size: 12px;
  color: var(--hig-text3);
}

.web-access-url {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--hig-font-mono);
  font-size: 12px;
  color: var(--hig-text);
}

.web-access-note {
  margin-top: 12px;
}

.web-access-diag {
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

@media (max-width: 900px) {
  .web-access-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
  }
}
</style>
