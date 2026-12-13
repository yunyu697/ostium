<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import DockerImageDrawer from "@/components/docker/image/DockerImageDrawer.vue";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";

import {
  remove_container,
  start_container,
  start_docker_service,
  stop_container,
  stop_docker_service,
} from "@/api/docker";
import {
  dockerPortConflicts,
  dockerPortText,
  type DockerContainerSummary,
} from "@/lib/docker";
import { useDockerStore } from "@/stores/status_docker";
import useDockerImgTask from "@/stores/docker_img_task";
import { useFetchIntervalStore } from "@/stores/fetch_interval";

const { t } = useI18n();
const message = useMessage();
const dockerStore = useDockerStore();
const dockerImgTask = useDockerImgTask();
const fetchIntervalStore = useFetchIntervalStore();

const busy = ref(false);
const actionBusy = ref<string | null>(null);
const show_image_drawer = ref(false);

const containers = computed(() => dockerStore.container_summarys);
const runningCount = computed(
  () => containers.value.filter((c) => stateOf(c) === "running").length,
);
const stoppedCount = computed(
  () => containers.value.length - runningCount.value,
);

const imageSize = computed(() =>
  dockerStore.images.reduce((sum, item) => sum + (item.Size ?? 0), 0),
);
const imageNote = computed(() =>
  dockerStore.image_error
    ? t("docker.stat_images_unavailable")
    : t("docker.stat_images_note", { size: formatBytes(imageSize.value) }),
);

const conflicts = computed(() => dockerPortConflicts(containers.value));
const portNote = computed(() =>
  conflicts.value > 0
    ? t("docker.stat_ports_conflict", { n: conflicts.value })
    : t("docker.stat_ports_note"),
);

const latestCreated = computed(() =>
  containers.value.reduce((max, c) => Math.max(max, c.Created ?? 0), 0),
);
const recentText = computed(() => {
  if (!latestCreated.value) return t("docker.recent_none");
  return new Date(latestCreated.value * 1000).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
});

const serviceDown = computed(
  () =>
    dockerStore.docker_status.t === "stop" ||
    dockerStore.docker_status.t === "failed",
);
const serviceTone = computed(() => {
  if (dockerStore.docker_status.t === "failed") return "err";
  if (dockerStore.docker_status.t === "stop") return "off";
  if (dockerStore.container_error) return "warn";
  return "on";
});
const serviceText = computed(() => {
  if (dockerStore.docker_status.t === "failed")
    return t("docker.service_failed");
  if (dockerStore.docker_status.t === "stop")
    return t("docker.service_stopped");
  if (dockerStore.container_error) return t("docker.service_client");
  return t("docker.service_running");
});

function formatBytes(bytes: number): string {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = value >= 100 || unit === 0 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[unit]}`;
}

function nameOf(container: DockerContainerSummary): string {
  return (container.Names?.[0] ?? "").replace(/^\/+/, "");
}

function stateOf(container: DockerContainerSummary): string {
  return (container.State ?? "").toLowerCase();
}

function stateLabel(container: DockerContainerSummary): string {
  const state = stateOf(container);
  const known = [
    "running",
    "exited",
    "created",
    "restarting",
    "paused",
    "dead",
  ];
  return t(
    `docker.docker_container.state_${known.includes(state) ? state : "unknown"}`,
  );
}

function stateTone(container: DockerContainerSummary): string {
  switch (stateOf(container)) {
    case "running":
      return "on";
    case "restarting":
      return "info";
    case "paused":
      return "warn";
    case "dead":
      return "err";
    default:
      return "off";
  }
}

function canStart(container: DockerContainerSummary): boolean {
  return ["created", "exited"].includes(stateOf(container));
}

function canStop(container: DockerContainerSummary): boolean {
  return ["running", "restarting", "paused"].includes(stateOf(container));
}

function portText(container: DockerContainerSummary): string {
  return dockerPortText(container.Ports) || t("docker.ports_none");
}

async function reload() {
  busy.value = true;
  try {
    await dockerStore.UPDATE_INFO();
    fetchIntervalStore.last_update = Date.now();
  } finally {
    busy.value = false;
  }
}

async function startService() {
  try {
    await start_docker_service();
  } catch (error) {
    message.error(String(error));
  }
  await reload();
}

async function stopService() {
  try {
    await stop_docker_service();
  } catch (error) {
    message.error(String(error));
  }
  await reload();
}

async function startContainer(container: DockerContainerSummary) {
  const name = nameOf(container);
  if (!name) return;
  actionBusy.value = name;
  try {
    await start_container(name);
    await reload();
  } catch (error) {
    message.error(String(error));
  } finally {
    actionBusy.value = null;
  }
}

async function stopContainer(container: DockerContainerSummary) {
  const name = nameOf(container);
  if (!name) return;
  actionBusy.value = name;
  try {
    await stop_container(name);
    await reload();
  } catch (error) {
    message.error(String(error));
  } finally {
    actionBusy.value = null;
  }
}

async function removeContainer(container: DockerContainerSummary) {
  const name = nameOf(container);
  if (!name) return;
  actionBusy.value = name;
  try {
    await remove_container(name);
    await reload();
  } catch (error) {
    message.error(String(error));
  } finally {
    actionBusy.value = null;
  }
}

onMounted(() => {
  dockerStore.SET_ACTIVE(true);
  dockerImgTask.SET_ACTIVE(true);
  void reload();
});

onBeforeUnmount(() => {
  dockerStore.SET_ACTIVE(false);
  dockerImgTask.SET_ACTIVE(false);
  dockerImgTask.DISCONNECT();
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <div class="pg-title">{{ t("routes.docker") }}</div>
        <div class="pg-lede">{{ t("docker.page_lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
      <div class="pg-actions">
        <span class="docker-service" :data-state="serviceTone">
          <span class="docker-service-dot" />
          {{ serviceText }}
        </span>
        <n-button size="small" secondary @click="show_image_drawer = true">
          {{ t("common.image") }}
        </n-button>
        <n-button
          v-if="serviceDown"
          size="small"
          :loading="busy"
          @click="startService"
        >
          {{ t("docker.service_on") }}
        </n-button>
        <n-popconfirm v-else @positive-click="stopService">
          <template #trigger>
            <n-button size="small" :loading="busy">
              {{ t("docker.service_off") }}
            </n-button>
          </template>
          {{ t("common.confirm_stop") }}
        </n-popconfirm>
      </div>
    </div>

    <n-alert
      v-if="dockerStore.container_error"
      class="docker-alert"
      type="warning"
      :title="t('docker.client_alert')"
    >
      <n-flex align="center" justify="space-between" :size="12">
        <span class="docker-alert-text">{{
          t("docker.client_alert_hint")
        }}</span>
        <n-button size="tiny" @click="reload">
          {{ t("common.retry") }}
        </n-button>
      </n-flex>
    </n-alert>

    <n-spin
      :show="dockerStore.initial_loading"
      :description="t('common.loading')"
    >
      <n-flex vertical :size="16">
        <div class="pg-stats">
          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="prim">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" />
                  <path d="M4 7.5l8 4.5 8-4.5M12 12v9" />
                </svg>
              </span>
              <span class="k">{{ t("docker.stat_containers") }}</span>
            </div>
            <div class="v">
              {{
                dockerStore.container_error
                  ? t("docker.value_unknown")
                  : containers.length
              }}
            </div>
            <div class="f">
              {{
                dockerStore.container_error
                  ? t("docker.stat_containers_unavailable")
                  : t("docker.stat_containers_note", {
                      running: runningCount,
                      stopped: stoppedCount,
                    })
              }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M12 3l9 5-9 5-9-5z" />
                  <path d="M3 13l9 5 9-5M3 18l9 5 9-5" />
                </svg>
              </span>
              <span class="k">{{ t("docker.stat_images") }}</span>
            </div>
            <div class="v">
              {{
                dockerStore.image_error
                  ? t("docker.value_unknown")
                  : dockerStore.images.length
              }}
            </div>
            <div class="f">{{ imageNote }}</div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="ok">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    d="M8 4v6M16 4v6M6 10h12v2a6 6 0 0 1-6 6 6 6 0 0 1-6-6z"
                  />
                  <path d="M12 18v3" />
                </svg>
              </span>
              <span class="k">{{ t("docker.stat_ports") }}</span>
            </div>
            <div class="v">
              {{
                dockerStore.container_error
                  ? t("docker.value_unknown")
                  : conflicts
              }}
            </div>
            <div class="f">
              {{
                dockerStore.container_error
                  ? t("docker.stat_ports_unavailable")
                  : portNote
              }}
            </div>
          </div>

          <div class="pg-stat">
            <div class="tp">
              <span class="ico" data-tone="gray">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="8" />
                  <path d="M12 7v5l3 2" />
                </svg>
              </span>
              <span class="k">{{ t("docker.stat_recent") }}</span>
            </div>
            <div class="v docker-time-value">{{ recentText }}</div>
            <div class="f">{{ t("docker.stat_recent_note") }}</div>
          </div>
        </div>

        <n-card class="m3-detail-card docker-card">
          <template #header>
            <div class="docker-card-title">
              <strong>{{ t("docker.container_title") }}</strong>
              <span class="docker-card-hint">{{
                t("docker.container_hint")
              }}</span>
            </div>
          </template>

          <div v-if="containers.length > 0" class="docker-table" role="table">
            <div class="dk-head" role="row">
              <div>{{ t("docker.col_name") }}</div>
              <div>{{ t("docker.col_image") }}</div>
              <div>{{ t("docker.col_state") }}</div>
              <div>{{ t("docker.col_ports") }}</div>
              <div class="dk-head-ops">{{ t("docker.col_ops") }}</div>
            </div>

            <div
              v-for="container in containers"
              :key="nameOf(container) || container.Image"
              class="dk-row"
              role="row"
            >
              <div class="dk-cell dk-name">
                <span class="dk-cname" :title="nameOf(container)">
                  {{ nameOf(container) || t("common.unnamed") }}
                </span>
              </div>
              <div class="dk-cell dk-image" :data-label="t('docker.col_image')">
                <span class="dk-mono" :title="container.Image">
                  {{ container.Image || t("common.unknown") }}
                </span>
              </div>
              <div class="dk-cell dk-state" :data-label="t('docker.col_state')">
                <span class="dk-status" :data-state="stateTone(container)">
                  <span class="dk-status-dot" />
                  {{ stateLabel(container) }}
                </span>
              </div>
              <div class="dk-cell dk-ports" :data-label="t('docker.col_ports')">
                <span class="dk-port" :title="portText(container)">
                  {{ portText(container) }}
                </span>
              </div>
              <div class="dk-cell dk-ops" :data-label="t('docker.col_ops')">
                <n-button
                  v-if="canStart(container)"
                  text
                  size="small"
                  type="primary"
                  :loading="actionBusy === nameOf(container)"
                  :disabled="
                    actionBusy !== null && actionBusy !== nameOf(container)
                  "
                  @click="startContainer(container)"
                >
                  {{ t("docker.docker_container.start") }}
                </n-button>
                <n-button
                  v-if="canStop(container)"
                  text
                  size="small"
                  :loading="actionBusy === nameOf(container)"
                  :disabled="
                    actionBusy !== null && actionBusy !== nameOf(container)
                  "
                  @click="stopContainer(container)"
                >
                  {{ t("docker.docker_container.stop") }}
                </n-button>
                <n-popconfirm @positive-click="removeContainer(container)">
                  <template #trigger>
                    <n-button
                      text
                      size="small"
                      type="error"
                      :disabled="
                        actionBusy !== null && actionBusy !== nameOf(container)
                      "
                    >
                      {{ t("common.delete") }}
                    </n-button>
                  </template>
                  {{ t("common.confirm_delete") }}
                </n-popconfirm>
              </div>
            </div>
          </div>

          <div v-else class="docker-empty">
            <n-empty :description="t('docker.list_empty')">
              <template #extra>
                <span class="docker-empty-hint">
                  {{
                    dockerStore.container_error
                      ? t("docker.client_alert_hint")
                      : t("docker.list_empty_hint")
                  }}
                </span>
              </template>
            </n-empty>
          </div>
        </n-card>
      </n-flex>
    </n-spin>

    <DockerImageDrawer v-model:show="show_image_drawer" />
  </div>
</template>

<style scoped>
.docker-alert {
  margin-bottom: 16px;
}

.docker-alert-text {
  min-width: 0;
  word-break: break-word;
}

.docker-service {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--n-text-color-2);
  font-size: 12px;
  white-space: nowrap;
}

.docker-service-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.docker-service[data-state="on"] .docker-service-dot {
  background: var(--n-success-color);
}

.docker-service[data-state="warn"] .docker-service-dot {
  background: var(--n-warning-color);
}

.docker-service[data-state="err"] .docker-service-dot {
  background: var(--n-error-color);
}

.docker-card-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.docker-card-title strong {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 16px;
  font-weight: 600;
}

.docker-card-hint {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.docker-table {
  width: 100%;
  border-top: 1px solid var(--n-border-color);
}

.dk-head,
.dk-row {
  display: grid;
  grid-template-columns:
    minmax(0, 1.2fr) minmax(0, 1.45fr) 96px minmax(0, 1.55fr)
    148px;
  align-items: center;
  gap: 16px;
}

.dk-head {
  padding: 9px 4px;
  color: var(--n-text-color-3);
  font-size: 12px;
  font-weight: 500;
  border-bottom: 1px solid var(--n-border-color);
}

.dk-head-ops {
  text-align: right;
}

.dk-row {
  min-height: 58px;
  padding: 10px 4px;
  border-bottom: 1px solid var(--n-border-color);
}

.dk-cell {
  min-width: 0;
}

.dk-cname {
  display: block;
  overflow: hidden;
  font-family: var(--n-font-family-mono);
  font-size: 13px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dk-mono {
  display: block;
  overflow: hidden;
  color: var(--n-text-color-2);
  font-family: var(--n-font-family-mono);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dk-port {
  display: block;
  color: var(--n-text-color-2);
  font-family: var(--n-font-family-mono);
  font-size: 11.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.dk-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--n-text-color-2);
  font-size: 12px;
  white-space: nowrap;
}

.dk-status-dot {
  flex: 0 0 auto;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--n-text-color-3);
}

.dk-status[data-state="on"] .dk-status-dot {
  background: var(--n-success-color);
}

.dk-status[data-state="info"] .dk-status-dot {
  background: var(--n-info-color);
}

.dk-status[data-state="warn"] .dk-status-dot {
  background: var(--n-warning-color);
}

.dk-status[data-state="err"] .dk-status-dot {
  background: var(--n-error-color);
}

.dk-ops {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.docker-time-value {
  font-variant-numeric: tabular-nums;
}

.docker-empty {
  padding: 32px 0 6px;
}

.docker-empty-hint {
  display: block;
  max-width: 460px;
  color: var(--n-text-color-3);
  font-size: 12px;
  line-height: 1.5;
}

@media (max-width: 760px) {
  .dk-head {
    display: none;
  }

  .dk-row {
    min-height: 0;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 14px 2px;
  }

  .dk-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
  }

  .dk-name {
    display: block;
  }

  .dk-image::before,
  .dk-state::before,
  .dk-ports::before,
  .dk-ops::before {
    content: attr(data-label);
    flex: 0 0 68px;
    color: var(--n-text-color-3);
    text-align: left;
  }

  .dk-image,
  .dk-ports {
    align-items: flex-start;
  }

  .dk-image .dk-mono,
  .dk-port {
    text-align: right;
  }

  .dk-ops {
    justify-content: flex-start;
    padding-top: 2px;
  }

  .docker-card-title {
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .docker-card-hint {
    max-width: none;
    text-align: left;
  }
}
</style>
