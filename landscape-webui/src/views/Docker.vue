<script setup lang="ts">
import PageFresh from "@/components/layout/PageFresh.vue";
import DockerImageDrawer from "@/components/docker/image/DockerImageDrawer.vue";
import ComposeWorkloadsCard from "@/components/platform/ComposeWorkloadsCard.vue";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import ListTable from "@/components/common/ListTable.vue";
import DetailDrawer from "@/components/common/DetailDrawer.vue";
import type { ListColumn } from "@/components/common/listTable";
import { useMessage, useThemeVars } from "naive-ui";

import {
  remove_container,
  run_docker_host_action,
  start_container,
  stop_container,
  type DockerHostAction,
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
const themeVars = useThemeVars();
const message = useMessage();
const dockerStore = useDockerStore();
const dockerImgTask = useDockerImgTask();
const fetchIntervalStore = useFetchIntervalStore();

const busy = ref(false);
const actionBusy = ref<string | null>(null);
const hostPending = ref<DockerHostAction | null>(null);
const show_image_drawer = ref(false);

const host = computed(() => dockerStore.host);
const installed = computed(() => Boolean(host.value?.installed));
const hostActive = computed(() => Boolean(host.value?.active));
const statsReady = computed(() => installed.value && hostActive.value);
const hostOperation = computed(() => host.value?.operation ?? null);
const hostOperationRunning = computed(
  () => hostOperation.value?.phase === "running",
);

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

const conflicts = computed(() => dockerPortConflicts(containers.value));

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

const stateText = computed(() => {
  if (!host.value) return t("docker.value_unknown");
  if (!installed.value) return t("docker.host_state_absent");
  if (hostActive.value) return t("docker.host_state_running");
  if (host.value.enabled) return t("docker.host_state_enabled_stopped");
  return t("docker.host_state_disabled");
});
const stateTone = computed(() => {
  if (!host.value) return "err";
  if (!installed.value) return "off";
  if (hostActive.value) return "on";
  if (host.value.enabled) return "warn";
  return "off";
});

function gate(action: DockerHostAction) {
  return (
    host.value?.actions[action] ?? {
      available: false,
      reason: "busy",
    }
  );
}

function gateTitle(action: DockerHostAction): string {
  const current = gate(action);
  return current.available ? "" : t(`docker.reason_${current.reason}` as const);
}

function actionLabel(action: DockerHostAction): string {
  return t(`docker.act_${action}` as const);
}

function statsValue(values: number, error = false): string {
  if (!statsReady.value || error) {
    return t("docker.value_unknown");
  }
  return String(values);
}

const containerNote = computed(() => {
  if (!installed.value) return t("docker.stats_not_installed");
  if (!hostActive.value) return t("docker.stats_not_running");
  if (dockerStore.container_error)
    return t("docker.stat_containers_unavailable");
  return t("docker.stat_containers_note", {
    running: runningCount.value,
    stopped: stoppedCount.value,
  });
});

const imageNote = computed(() => {
  if (!installed.value) return t("docker.stats_not_installed");
  if (!hostActive.value) return t("docker.stats_not_running");
  if (dockerStore.image_error) return t("docker.stat_images_unavailable");
  return t("docker.stat_images_note", { size: formatBytes(imageSize.value) });
});

const portNote = computed(() => {
  if (!installed.value) return t("docker.stats_not_installed");
  if (!hostActive.value) return t("docker.stats_not_running");
  if (dockerStore.container_error) return t("docker.stat_ports_unavailable");
  return conflicts.value > 0
    ? t("docker.stat_ports_conflict", { n: conflicts.value })
    : t("docker.stat_ports_note");
});

const hostSearchNote = computed(() => {
  if (!host.value) return t("docker.host_error");
  if (!installed.value) return t("docker.host_not_installed_hint");
  if (!hostActive.value) return t("docker.host_not_running_hint");
  return t("docker.host_ready_hint");
});

const recentNote = computed(() => {
  if (!installed.value) return t("docker.stats_not_installed");
  if (!hostActive.value) return t("docker.stats_not_running");
  if (dockerStore.container_error)
    return t("docker.stat_containers_unavailable");
  return t("docker.stat_recent_note");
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

/* N19：段头状态 chip + 选中即出的上下文抽屉（容器清单页的标准件）。
 * 分组三支：运行中 / 已停止 / 需处理（restarting·paused·dead）。 */
type DkGroup = "all" | "running" | "stopped" | "attention";
const filter_state = ref<DkGroup>("all");
const selected_id = ref<string | null>(null);

function dk_key(container: DockerContainerSummary): string {
  return String(nameOf(container) || container.Image || "");
}

function dk_group(container: DockerContainerSummary): Exclude<DkGroup, "all"> {
  const state = stateOf(container);
  if (state === "running") return "running";
  if (state === "restarting" || state === "paused" || state === "dead") {
    return "attention";
  }
  return "stopped";
}

const status_chips = computed(() => {
  const counts: Record<Exclude<DkGroup, "all">, number> = {
    running: 0,
    stopped: 0,
    attention: 0,
  };
  for (const c of containers.value) counts[dk_group(c)] += 1;
  return [
    {
      key: "all" as DkGroup,
      label: t("common.all"),
      n: containers.value.length,
    },
    {
      key: "running" as DkGroup,
      label: t("docker.docker_container.state_running"),
      n: counts.running,
    },
    {
      key: "stopped" as DkGroup,
      label: t("docker.docker_container.state_exited"),
      n: counts.stopped,
    },
    {
      key: "attention" as DkGroup,
      label: t("docker.chip_attention"),
      n: counts.attention,
    },
  ];
});

const filtered_containers = computed(() =>
  filter_state.value === "all"
    ? containers.value
    : containers.value.filter((c) => dk_group(c) === filter_state.value),
);

const selected_row = computed(
  () => containers.value.find((c) => dk_key(c) === selected_id.value) ?? null,
);

function toggle_select(key: string) {
  selected_id.value = selected_id.value === key ? null : key;
}

const sel_tone = computed<"ok" | "warn" | "off">(() => {
  if (!selected_row.value) return "off";
  const group = dk_group(selected_row.value);
  if (group === "running") return "ok";
  if (group === "attention") return "warn";
  return "off";
});

function compose_of(container: DockerContainerSummary): string {
  const project = container.Labels?.get("com.docker.compose.project");
  const service = container.Labels?.get("com.docker.compose.service");
  if (!project) return t("docker.not_compose");
  return service ? `${project} / ${service}` : project;
}

function dk_created_text(container: DockerContainerSummary): string {
  if (!container.Created) return t("common.unknown");
  const date = new Date(container.Created * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/* 容器清单（N18d）：line 5 列。状态沿用统一色点，动作收成文字链（原来三个 text 按钮）。 */
const dk_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("docker.col_name"), w: "minmax(0,1.15fr)" },
  // 抽屉一出表的可用宽掉一档：镜像与端口抽屉里都给全了，选中态不再占列。
  ...(selected_id.value
    ? []
    : [{ key: "image", label: t("docker.col_image"), w: "minmax(0,1.6fr)" }]),
  { key: "state", label: t("docker.col_state"), w: "116px" },
  ...(selected_id.value
    ? []
    : [{ key: "ports", label: t("docker.col_ports"), w: "minmax(0,1.1fr)" }]),
  { key: "ops", label: t("docker.col_ops"), w: "230px", align: "right" },
]);

function dk_state_class(container: DockerContainerSummary): string {
  const tone = stateToneOf(container);
  if (tone === "on" || tone === "info") return "";
  if (tone === "warn") return "is-warn";
  if (tone === "err") return "is-bad";
  return "is-off";
}
function stateToneOf(container: DockerContainerSummary): string {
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

function errorText(error: any): string {
  const raw = error?.message ?? error?.response?.data?.message ?? error;
  if (typeof raw === "string") return raw;
  try {
    return JSON.stringify(raw);
  } catch {
    return String(raw);
  }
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

async function runHost(action: DockerHostAction) {
  if (
    !gate(action).available ||
    hostPending.value ||
    hostOperationRunning.value
  ) {
    return;
  }
  hostPending.value = action;
  try {
    await run_docker_host_action(action);
    await dockerStore.refresh_host();
    fetchIntervalStore.last_update = Date.now();
  } catch (error) {
    message.error(errorText(error));
    await dockerStore.refresh_host();
  } finally {
    hostPending.value = null;
  }
}

async function startContainer(container: DockerContainerSummary) {
  const name = nameOf(container);
  if (!name) return;
  actionBusy.value = name;
  try {
    await start_container(name);
    await reload();
  } catch (error) {
    message.error(errorText(error));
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
    message.error(errorText(error));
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
    message.error(errorText(error));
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
  <div
    class="pg-page pg-docker"
    :style="{
      '--docker-ok': themeVars.successColor,
      '--docker-err': themeVars.errorColor,
      '--docker-warn': themeVars.warningColor,
    }"
  >
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("routes.docker") }}</h1>
        <div class="pg-lede">{{ t("docker.page_lede") }}</div>
      </div>
      <PageFresh />
    </div>

    <n-card class="m3-detail-card docker-host-card">
      <template #header>
        <div class="docker-card-title">
          <strong>{{ t("docker.host_card_title") }}</strong>
          <span class="docker-card-hint">{{ t("docker.host_card_hint") }}</span>
        </div>
      </template>

      <div class="host-facts">
        <div class="host-fact">
          <span class="host-k">{{ t("docker.host_state") }}</span>
          <strong class="host-v" :data-tone="stateTone">{{ stateText }}</strong>
          <small class="host-note">{{
            host?.service ?? "docker.service"
          }}</small>
        </div>
        <div class="host-fact">
          <span class="host-k">{{ t("docker.host_autostart") }}</span>
          <strong class="host-v" :data-tone="host?.enabled ? 'on' : 'off'">
            {{
              installed
                ? host?.enabled
                  ? t("docker.host_autostart_on")
                  : t("docker.host_autostart_off")
                : t("docker.value_unknown")
            }}
          </strong>
          <small class="host-note">{{ hostSearchNote }}</small>
        </div>
        <div class="host-fact">
          <span class="host-k">{{ t("docker.host_version") }}</span>
          <strong class="host-v host-version" :title="host?.version ?? ''">
            {{ host?.version ?? t("docker.value_unknown") }}
          </strong>
          <small class="host-note">{{ t("docker.host_version_note") }}</small>
        </div>
        <div class="host-fact">
          <span class="host-k">{{ t("docker.host_package") }}</span>
          <strong class="host-v">
            {{ host?.package_manager ?? t("docker.host_package_none") }}
          </strong>
          <small class="host-note">{{ t("docker.host_package_note") }}</small>
        </div>
      </div>

      <div
        v-if="hostOperation"
        class="host-op"
        :data-phase="hostOperation.phase"
      >
        <n-spin v-if="hostOperation.phase === 'running'" size="small" />
        <div class="host-op-main">
          <span class="host-op-title">
            {{ actionLabel(hostOperation.action) }}
            · {{ t(`docker.op_phase_${hostOperation.phase}`) }}
          </span>
          <span class="host-op-message">{{ hostOperation.message }}</span>
        </div>
      </div>

      <div class="host-actions">
        <div class="host-action-buttons">
          <n-popconfirm @positive-click="runHost('install')">
            <template #trigger>
              <n-button
                size="small"
                :type="gate('install').available ? 'primary' : 'default'"
                :loading="
                  hostPending === 'install' ||
                  (hostOperationRunning && hostOperation?.action === 'install')
                "
                :disabled="
                  !gate('install').available ||
                  hostPending !== null ||
                  hostOperationRunning
                "
                :title="gateTitle('install')"
              >
                {{ t("docker.act_install") }}
              </n-button>
            </template>
            {{ t("docker.confirm_install") }}
          </n-popconfirm>

          <n-button
            size="small"
            :type="!hostActive ? 'primary' : 'default'"
            :loading="
              hostPending === 'enable' ||
              (hostOperationRunning && hostOperation?.action === 'enable')
            "
            :disabled="
              !gate('enable').available ||
              hostPending !== null ||
              hostOperationRunning
            "
            :title="gateTitle('enable')"
            @click="runHost('enable')"
          >
            {{ t("docker.act_enable") }}
          </n-button>

          <n-popconfirm @positive-click="runHost('disable')">
            <template #trigger>
              <n-button
                size="small"
                :loading="
                  hostPending === 'disable' ||
                  (hostOperationRunning && hostOperation?.action === 'disable')
                "
                :disabled="
                  !gate('disable').available ||
                  hostPending !== null ||
                  hostOperationRunning
                "
                :title="gateTitle('disable')"
              >
                {{ t("docker.act_disable") }}
              </n-button>
            </template>
            {{ t("docker.confirm_disable") }}
          </n-popconfirm>

          <n-popconfirm @positive-click="runHost('uninstall')">
            <template #trigger>
              <n-button
                size="small"
                :type="gate('uninstall').available ? 'error' : 'default'"
                :tertiary="gate('uninstall').available"
                :loading="
                  hostPending === 'uninstall' ||
                  (hostOperationRunning &&
                    hostOperation?.action === 'uninstall')
                "
                :disabled="
                  !gate('uninstall').available ||
                  hostPending !== null ||
                  hostOperationRunning
                "
                :title="gateTitle('uninstall')"
              >
                {{ t("docker.act_uninstall") }}
              </n-button>
            </template>
            {{ t("docker.confirm_uninstall") }}
          </n-popconfirm>
        </div>
      </div>
    </n-card>

    <n-alert
      v-if="dockerStore.host_error"
      class="docker-alert"
      type="error"
      :title="t('docker.host_error')"
    >
      <n-flex align="center" justify="space-between" :size="12">
        <span class="docker-alert-text">{{ t("docker.host_error_hint") }}</span>
        <n-button size="tiny" @click="reload">
          {{ t("common.retry") }}
        </n-button>
      </n-flex>
    </n-alert>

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
      class="pg-flex-fill"
      :show="dockerStore.initial_loading"
      :description="t('common.loading')"
    >
      <n-flex vertical :size="16" class="pg-flex-fill">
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
              {{ statsValue(containers.length, dockerStore.container_error) }}
            </div>
            <div class="f">{{ containerNote }}</div>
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
                statsValue(dockerStore.images.length, dockerStore.image_error)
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
              {{ statsValue(conflicts, dockerStore.container_error) }}
            </div>
            <div class="f">{{ portNote }}</div>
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
            <div class="v docker-time-value">
              {{
                statsReady && !dockerStore.container_error
                  ? recentText
                  : t("docker.value_unknown")
              }}
            </div>
            <div class="f">{{ recentNote }}</div>
          </div>
        </div>

        <!-- is-fixed：宿主席 / 读数条 / 容器清单 / Compose 四块要在一屏内，段按内容高不抢页高 -->
        <div class="pg-sec pg-sec--list is-fixed">
          <div class="pg-sec__head">
            {{ t("docker.container_title") }}
            <span class="pg-note">{{ containers.length }}</span>
            <div class="list-chips" role="tablist">
              <button
                v-for="c in status_chips"
                :key="c.key"
                class="list-chip"
                :class="{ 'is-on': filter_state === c.key }"
                role="tab"
                :aria-selected="filter_state === c.key"
                @click="filter_state = c.key"
              >
                {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
              </button>
            </div>
            <n-button
              size="small"
              secondary
              class="dk-sec-act"
              :disabled="!hostActive"
              @click="show_image_drawer = true"
            >
              {{ t("common.image") }}
            </n-button>
          </div>

          <div class="pg-list-body">
            <ListTable
              class="list-grow"
              :cols="dk_cols"
              :rows="filtered_containers"
              :selected="selected_id"
              density="line"
              :row-key="(c: any) => dk_key(c)"
              @select="toggle_select"
              :empty-title="t('docker.list_empty')"
              :empty-hint="
                !installed
                  ? t('docker.list_not_installed_hint')
                  : !hostActive
                    ? t('docker.list_not_running_hint')
                    : dockerStore.container_error
                      ? t('docker.client_alert_hint')
                      : t('docker.list_empty_hint')
              "
            >
              <template #cell-name="{ row }">
                <span class="dk-cname" :title="nameOf(row)">{{
                  nameOf(row) || t("common.unnamed")
                }}</span>
              </template>

              <template #cell-image="{ row }">
                <span class="dk-mono" :title="row.Image">{{
                  row.Image || t("common.unknown")
                }}</span>
              </template>

              <template #cell-state="{ row }">
                <span class="list-st" :class="dk_state_class(row)">
                  {{ stateLabel(row) }}
                </span>
              </template>

              <template #cell-ports="{ row }">
                <span class="dk-port" :title="portText(row)">{{
                  portText(row)
                }}</span>
              </template>

              <template #cell-ops="{ row }">
                <div class="dk-row-acts">
                  <button
                    v-if="canStart(row)"
                    class="list-act"
                    :disabled="
                      actionBusy !== null && actionBusy !== nameOf(row)
                    "
                    @click.stop="startContainer(row)"
                  >
                    {{ t("docker.docker_container.start") }}
                  </button>
                  <button
                    v-if="canStop(row)"
                    class="list-act is-warn"
                    :disabled="
                      actionBusy !== null && actionBusy !== nameOf(row)
                    "
                    @click.stop="stopContainer(row)"
                  >
                    {{ t("docker.docker_container.stop") }}
                  </button>
                  <n-popconfirm @positive-click="() => removeContainer(row)">
                    <template #trigger>
                      <button
                        class="list-act is-danger"
                        :disabled="
                          actionBusy !== null && actionBusy !== nameOf(row)
                        "
                      >
                        {{ t("common.delete") }}
                      </button>
                    </template>
                    {{ t("common.confirm_delete") }}
                  </n-popconfirm>
                </div>
              </template>
            </ListTable>

            <!-- N19：选中行的上下文抽屉（C23）。镜像与端口在表里已省略，这里给全。 -->
            <DetailDrawer
              v-if="selected_row"
              open
              :title="nameOf(selected_row) || t('common.unnamed')"
              :sub="compose_of(selected_row)"
              :tone="sel_tone"
              :state="stateLabel(selected_row)"
              @close="selected_id = null"
            >
              <div class="list-drawer__sec">
                <div class="list-drawer__sec__t">
                  {{ t("common.sec_ident") }}
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{ t("docker.col_name") }}</span>
                  <span class="list-drawer__v dk-drawer-mono">{{
                    nameOf(selected_row) || t("common.unnamed")
                  }}</span>
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{
                    t("docker.col_image")
                  }}</span>
                  <span class="list-drawer__v dk-drawer-mono">{{
                    selected_row.Image || t("common.unknown")
                  }}</span>
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{
                    t("docker.compose_from")
                  }}</span>
                  <span class="list-drawer__v">{{
                    compose_of(selected_row)
                  }}</span>
                </div>
              </div>

              <div class="list-drawer__sec">
                <div class="list-drawer__sec__t">
                  {{ t("common.sec_runtime") }}
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{
                    t("docker.col_state")
                  }}</span>
                  <span
                    class="list-drawer__v list-st"
                    :class="dk_state_class(selected_row)"
                    >{{ stateLabel(selected_row) }}</span
                  >
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{
                    t("docker.col_ports")
                  }}</span>
                  <span class="list-drawer__v dk-drawer-mono">{{
                    portText(selected_row)
                  }}</span>
                </div>
                <div class="list-drawer__row">
                  <span class="list-drawer__k">{{
                    t("docker.created_at")
                  }}</span>
                  <span class="list-drawer__v">{{
                    dk_created_text(selected_row)
                  }}</span>
                </div>
              </div>

              <template #footer>
                <button
                  v-if="canStart(selected_row)"
                  class="list-act"
                  :disabled="
                    actionBusy !== null && actionBusy !== nameOf(selected_row)
                  "
                  @click="startContainer(selected_row)"
                >
                  {{ t("docker.docker_container.start") }}
                </button>
                <button
                  v-if="canStop(selected_row)"
                  class="list-act is-warn"
                  :disabled="
                    actionBusy !== null && actionBusy !== nameOf(selected_row)
                  "
                  @click="stopContainer(selected_row)"
                >
                  {{ t("docker.docker_container.stop") }}
                </button>
                <button class="list-act is-muted" @click="selected_id = null">
                  {{ t("common.close") }}
                </button>
              </template>
            </DetailDrawer>
          </div>
        </div>
      </n-flex>
    </n-spin>

    <ComposeWorkloadsCard />

    <DockerImageDrawer v-model:show="show_image_drawer" />
  </div>
</template>

<style scoped>
/* N18d：容器段（原 n-card 里的手写 role=table 已由 ListTable 接管） */
.dk-sec-act {
  margin-left: auto;
}

.dk-row-acts {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  white-space: nowrap;
}
.docker-alert {
  margin-bottom: 16px;
}

.docker-host-card {
  height: auto;
  flex: 0 0 auto;
  margin-bottom: 16px;
}

.host-facts {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  border-top: 1px solid var(--n-border-color);
}

.host-fact {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
  padding: 14px 16px;
  border-right: 1px solid var(--n-border-color);
}

.host-fact:last-child {
  border-right: 0;
}

@media (max-width: 1100px) {
  .host-facts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .host-fact {
    border-bottom: 1px solid var(--n-border-color);
  }
  .host-fact:nth-child(2n) {
    border-right: 0;
  }
  .host-fact:nth-last-child(-n + 2) {
    border-bottom: 0;
  }
}

.host-k {
  color: var(--n-text-color-3);
  font-size: 12px;
}

.host-v {
  overflow: hidden;
  font-size: 15px;
  font-weight: 600;
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.host-v[data-tone="on"] {
  color: var(--docker-ok);
}

.host-v[data-tone="warn"] {
  color: var(--docker-warn);
}

.host-v[data-tone="off"] {
  color: var(--n-text-color-3);
}

.host-version {
  font-family: var(--n-font-family-mono);
  font-size: 12px;
  font-weight: 500;
  /* Docker 版本串带 build 哈希，1440 也被截成 build a…；长值换行而不是省略。 */
  overflow: visible;
  white-space: normal;
  text-overflow: clip;
  overflow-wrap: anywhere;
}

.host-note {
  overflow: hidden;
  color: var(--n-text-color-3);
  font-size: 11.5px;
  line-height: 1.4;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.host-op {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 14px;
  padding: 10px 12px;
  border: 0;
  border-left: 3px solid var(--n-border-color);
  border-radius: 8px;
  background: var(--n-color-embedded);
}

.host-op[data-phase="done"] {
  border-left-color: var(--docker-ok);
  background: color-mix(in srgb, var(--docker-ok) 6%, var(--n-color-embedded));
}

.host-op[data-phase="failed"] {
  border-left-color: var(--docker-err);
  background: color-mix(in srgb, var(--docker-err) 6%, var(--n-color-embedded));
}

.host-op-main {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 3px;
}

.host-op-title {
  font-size: 12px;
  font-weight: 600;
}

.host-op[data-phase="done"] .host-op-title {
  color: var(--docker-ok);
}

.host-op[data-phase="failed"] .host-op-title {
  color: var(--docker-err);
}

.host-op-message {
  color: var(--n-text-color-2);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.host-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  margin-top: 14px;
  padding-top: 14px;
  border-top: 1px solid var(--n-border-color);
}

.host-actions-hint {
  color: var(--n-text-color-3);
  font-size: 11.5px;
  line-height: 1.45;
}

.host-action-buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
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
  background: var(--docker-ok);
}

.docker-service[data-state="warn"] .docker-service-dot {
  background: var(--docker-warn);
}

.docker-service[data-state="err"] .docker-service-dot {
  background: var(--docker-err);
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
  background: var(--docker-ok);
}

.dk-status[data-state="info"] .dk-status-dot {
  background: var(--n-info-color);
}

.dk-status[data-state="warn"] .dk-status-dot {
  background: var(--docker-warn);
}

.dk-status[data-state="err"] .dk-status-dot {
  background: var(--docker-err);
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
  .host-facts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .host-fact:nth-child(2) {
    border-right: 0;
  }

  .host-fact:nth-child(-n + 2) {
    border-bottom: 1px solid var(--n-border-color);
  }

  .host-actions {
    align-items: flex-start;
    flex-direction: column;
  }

  .host-action-buttons {
    justify-content: flex-start;
  }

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

  .docker-containers-card .docker-card-title {
    flex-direction: row;
    align-items: center;
    gap: 12px;
  }

  .docker-card-hint {
    max-width: none;
    text-align: left;
  }
}
</style>
