<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  list_service_apps,
  service_action,
  service_logs,
  type ServiceApp,
} from "@/api/platform";

const { t } = useI18n();
const items = ref<ServiceApp[]>([]);
const loading = ref(false);
const error = ref("");
const busy = ref<string | null>(null);
const logOpen = ref(false);
const logTitle = ref("");
const logText = ref("");
const logLoading = ref(false);

function messageOf(e: any) {
  const m =
    e?.response?.data?.message ?? e?.response?.data ?? e?.message ?? String(e);
  return typeof m === "string" ? m : JSON.stringify(m);
}

async function load() {
  loading.value = true;
  error.value = "";
  try {
    items.value = await list_service_apps();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    loading.value = false;
  }
}

async function run(
  id: string,
  action: "install" | "start" | "stop" | "uninstall",
) {
  busy.value = `${id}:${action}`;
  error.value = "";
  try {
    await service_action(id, action);
    await load();
  } catch (e: any) {
    error.value = messageOf(e);
  } finally {
    busy.value = null;
  }
}

async function openLogs(item: ServiceApp) {
  logOpen.value = true;
  logTitle.value = t("platform.services.log_title", { name: item.name });
  logText.value = "";
  logLoading.value = true;
  try {
    logText.value = (await service_logs(item.id)).trim();
  } catch (e: any) {
    logText.value = messageOf(e);
  } finally {
    logLoading.value = false;
  }
}

onMounted(load);
</script>

<template>
  <section class="ov-card service-card">
    <div class="ov-card-h">
      <span class="t">{{ t("platform.services.title") }}</span>
      <span class="n">{{ t("platform.services.subtitle") }}</span>
      <span class="sp" />
      <n-button size="small" :loading="loading" @click="load">
        {{ t("common.refresh") }}
      </n-button>
    </div>
    <div class="ov-card-b">
      <p v-if="error" class="svc-error">{{ error }}</p>
      <table v-else class="ov-tbl svc-tbl">
        <thead>
          <tr>
            <th>{{ t("platform.services.title") }}</th>
            <th class="c-state">{{ t("platform.services.installed") }}</th>
            <th class="c-port">{{ t("platform.services.ports") }}</th>
            <th class="c-act">{{ t("common.actions") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in items" :key="item.id">
            <td>
              <div class="svc-name">{{ item.name }}</div>
              <div class="svc-sum">{{ item.summary }}</div>
            </td>
            <td class="c-state">
              <span v-if="!item.installed" class="chip">{{
                t("platform.services.not_installed")
              }}</span>
              <span v-else-if="item.health" class="chip is-ok">{{
                t("platform.services.healthy")
              }}</span>
              <span v-else-if="item.running" class="chip is-warn">{{
                t("platform.services.unhealthy")
              }}</span>
              <span v-else class="chip">{{
                t("platform.services.stopped")
              }}</span>
            </td>
            <td class="c-port svc-port">{{ item.ports.join(" / ") }}</td>
            <td class="c-act">
              <div class="svc-act">
                <button
                  v-if="!item.installed"
                  type="button"
                  class="list-act is-muted"
                  :disabled="busy === `${item.id}:install`"
                  @click="run(item.id, 'install')"
                >
                  {{ t("platform.services.install") }}
                </button>
                <template v-else>
                  <button
                    type="button"
                    class="list-act is-muted"
                    :disabled="item.running || busy === `${item.id}:start`"
                    @click="run(item.id, 'start')"
                  >
                    {{ t("platform.services.start") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-muted"
                    :disabled="!item.running || busy === `${item.id}:stop`"
                    @click="run(item.id, 'stop')"
                  >
                    {{ t("platform.services.stop") }}
                  </button>
                  <button
                    type="button"
                    class="list-act is-muted"
                    @click="openLogs(item)"
                  >
                    {{ t("platform.services.logs") }}
                  </button>
                  <n-popconfirm
                    :positive-text="t('platform.services.uninstall')"
                    :negative-text="t('common.cancel')"
                    @positive-click="run(item.id, 'uninstall')"
                  >
                    <template #trigger>
                      <button type="button" class="list-act is-danger">
                        {{ t("platform.services.uninstall") }}
                      </button>
                    </template>
                    {{ t("platform.services.uninstall_confirm") }}
                  </n-popconfirm>
                </template>
              </div>
            </td>
          </tr>
          <tr v-if="!items.length && !loading">
            <td colspan="4" class="svc-empty">
              {{ t("platform.services.empty") }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <n-modal
      v-model:show="logOpen"
      preset="card"
      class="svc-log-modal"
      :title="logTitle"
    >
      <n-spin v-if="logLoading" size="small" />
      <pre v-else class="svc-log">{{
        logText || t("platform.services.log_empty")
      }}</pre>
    </n-modal>
  </section>
</template>

<style scoped>
.service-card {
  min-width: 0;
}
.svc-tbl {
  table-layout: fixed;
}
.svc-name {
  font-weight: 600;
  line-height: 20px;
}
.svc-sum {
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}
.c-state {
  width: 108px;
}
.c-port {
  width: 92px;
}
.c-act {
  width: 292px;
}
.svc-port {
  font-variant-numeric: tabular-nums;
}
.chip {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 8px;
  background: var(--hig-subtle);
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}
.chip.is-ok {
  background: color-mix(in srgb, var(--hig-ok) 18%, transparent);
  color: var(--hig-ok);
}
.chip.is-warn {
  background: color-mix(in srgb, var(--hig-warn) 18%, transparent);
  color: var(--hig-warn);
}
.svc-act {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
  flex-wrap: wrap;
}
.svc-error,
.svc-empty {
  margin: 0;
  color: var(--hig-text3);
  font-size: 13px;
  line-height: 20px;
}
.svc-error {
  color: var(--hig-err);
}
.svc-empty {
  text-align: center;
}
.svc-log-modal {
  width: min(860px, 92vw);
}
.svc-log {
  margin: 0;
  max-height: 60vh;
  overflow: auto;
  padding: 12px;
  border-radius: 10px;
  background: var(--hig-subtle);
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  white-space: pre-wrap;
}
@media (max-width: 760px) {
  .svc-tbl {
    table-layout: auto;
  }
  .c-state,
  .c-port,
  .c-act {
    width: auto;
  }
  .svc-act {
    justify-content: flex-start;
  }
}
</style>
