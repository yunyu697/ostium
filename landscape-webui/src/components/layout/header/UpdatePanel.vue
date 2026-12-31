<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import type { UpdateChannel } from "@/api/systemUpdate";

const { t } = useI18n();
const store = useSystemUpdateStore();
const targetVersion = ref<string | null>(null);

const channelOptions = computed(() => [
  { label: t("about.update.channel_stable"), value: "stable" },
  { label: t("about.update.channel_beta"), value: "beta" },
]);

const versionOptions = computed(() =>
  store.versions.map((v) => ({
    label: `${v.version}${v.prerelease ? ` · ${t("about.update.beta_tag")}` : ""}`,
    value: v.version,
  })),
);

const progress = computed(() => {
  const phase = store.job?.phase;
  return (
    {
      queued: 8,
      downloading: 28,
      verifying: 44,
      applying: 64,
      restarting: 82,
      rollback: 70,
      success: 100,
      failed: 100,
    }[phase ?? ""] ?? 0
  );
});

const jobTone = computed(() => {
  if (store.job?.phase === "failed") return "error";
  if (store.job?.phase === "success") return "success";
  return "info";
});

const canInstall = computed(() => {
  if (!store.installSupported || store.busy || store.running) return false;
  if (targetVersion.value) return true;
  return !!store.latest?.update_available;
});

const installLabel = computed(() => {
  if (store.busy) return t("about.update.installing");
  if (targetVersion.value)
    return t("about.update.install_version", { v: targetVersion.value });
  return t("about.update.install_latest");
});

function fmtTime(sec?: number | null) {
  if (!sec) return "—";
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(sec * 1000));
}

function phaseText(phase?: string) {
  if (!phase) return "";
  const key = `about.update.phase_${phase}`;
  return t(key);
}

async function install() {
  await store.install(targetVersion.value);
  targetVersion.value = null;
}

onMounted(() => {
  void store.load();
  void store.loadVersions();
});
</script>

<template>
  <n-modal
    v-model:show="store.panelOpen"
    preset="card"
    class="update-panel"
    :title="t('about.update.title')"
    :bordered="false"
    :style="{ width: '620px', maxWidth: '94vw' }"
    @mask-click="store.closePanel"
  >
    <div v-if="store.loading && !store.status" class="up-empty">
      <n-spin size="small" />
      <span>{{ t("about.update.loading") }}</span>
    </div>

    <template v-else>
      <n-alert
        v-if="store.status && !store.status.install_supported"
        type="warning"
        :bordered="false"
        class="up-alert"
      >
        {{ store.status.install_reason || t("about.update.unsupported") }}
      </n-alert>

      <div class="up-rows">
        <div class="up-row">
          <span class="up-k">{{ t("about.update.current") }}</span>
          <span class="up-v up-mono">
            v{{ store.current }}
            <span v-if="store.status?.git" class="up-dim">
              · {{ store.status.git.slice(0, 8) }}
            </span>
          </span>
        </div>

        <div class="up-row">
          <span class="up-k">{{ t("about.update.latest") }}</span>
          <span class="up-v">
            <template v-if="store.latest">
              <span class="up-mono">v{{ store.latest.version }}</span>
              <n-tag
                v-if="store.latest.update_available"
                size="small"
                type="warning"
                :bordered="false"
              >
                {{ t("about.update.newer") }}
              </n-tag>
              <n-tag v-else size="small" type="success" :bordered="false">
                {{ t("about.update.up_to_date") }}
              </n-tag>
              <span class="up-dim">
                {{ fmtTime(store.status?.last_check_at) }}
              </span>
            </template>
            <span v-else class="up-dim">
              {{ t("about.update.not_checked") }}
            </span>
          </span>
        </div>

        <div class="up-row">
          <span class="up-k">{{ t("about.update.channel") }}</span>
          <span class="up-v">
            <n-select
              size="small"
              class="up-channel"
              :value="store.channel"
              :options="channelOptions"
              :consistent-menu-width="false"
              @update:value="(v: UpdateChannel) => store.setChannel(v)"
            />
            <span class="up-dim">{{ t("about.update.channel_hint") }}</span>
          </span>
        </div>

        <div class="up-row">
          <span class="up-k">{{ t("about.update.source") }}</span>
          <span class="up-v up-mono up-dim"> github.com/yunyu697/ostium </span>
        </div>

        <div class="up-row">
          <span class="up-k">{{ t("about.update.notify") }}</span>
          <span class="up-v">
            <n-switch
              size="small"
              :value="store.notify"
              @update:value="store.setNotify"
            />
            <span class="up-dim">{{ t("about.update.notify_hint") }}</span>
          </span>
        </div>

        <div class="up-row">
          <span class="up-k">{{ t("about.update.version") }}</span>
          <span class="up-v">
            <n-select
              v-model:value="targetVersion"
              size="small"
              class="up-version"
              clearable
              filterable
              tag
              :options="versionOptions"
              :placeholder="
                store.latest?.version || t('about.update.version_ph')
              "
            />
            <span class="up-dim">{{ t("about.update.version_hint") }}</span>
          </span>
        </div>
      </div>

      <p v-if="store.latest?.notes" class="up-notes">
        {{ store.latest.notes }}
      </p>
      <p v-if="store.error || store.status?.last_error" class="up-error">
        {{ store.error || store.status?.last_error }}
      </p>

      <div v-if="store.job" class="up-job">
        <n-progress
          type="line"
          :percentage="progress"
          :status="jobTone"
          :show-indicator="false"
          :height="3"
        />
        <div class="up-job-line">
          <span class="up-job-phase">{{ phaseText(store.job.phase) }}</span>
          <span class="up-dim">{{ store.job.message }}</span>
        </div>
        <pre v-if="store.job.log_tail" class="up-log">{{
          store.job.log_tail
        }}</pre>
      </div>

      <div class="up-actions">
        <n-button
          size="small"
          quaternary
          :loading="store.checking"
          :disabled="store.busy || store.checking"
          @click="store.check(true)"
        >
          {{
            store.checking
              ? t("about.update.checking")
              : t("about.update.check")
          }}
        </n-button>
        <n-button
          v-if="store.status?.rollback"
          size="small"
          quaternary
          :disabled="store.busy || store.running"
          @click="store.rollback()"
        >
          {{ t("about.update.rollback") }}
        </n-button>
        <span class="up-spacer" />
        <n-button
          size="small"
          type="primary"
          :disabled="!canInstall"
          :loading="store.busy"
          @click="install"
        >
          {{ installLabel }}
        </n-button>
      </div>
      <p v-if="store.status?.rollback" class="up-foot">
        {{
          t("about.update.rollback_hint", {
            v: store.status.rollback.version,
            time: fmtTime(store.status.rollback.backed_up_at),
          })
        }}
      </p>
    </template>
  </n-modal>
</template>

<style scoped>
.update-panel :deep(.n-card-header__main) {
  font-size: 16px;
  font-weight: 600;
  line-height: 24px;
}

.up-empty {
  min-height: 120px;
  display: grid;
  place-items: center;
}

.up-alert {
  margin-bottom: 12px;
  border-radius: 10px;
}

.up-rows {
  display: flex;
  flex-direction: column;
}

.up-row {
  display: flex;
  align-items: center;
  min-height: 40px;
  gap: 12px;
  border-bottom: 1px solid var(--hig-separator);
}

.up-row:last-child {
  border-bottom: 0;
}

.up-k {
  flex: 0 0 148px;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text3);
}

.up-v {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex: 1;
  font-size: 13px;
  line-height: 20px;
  color: var(--hig-text);
}

.up-dim {
  font-size: 12px;
  line-height: 18px;
  color: var(--hig-text3);
}

.up-mono {
  font-family: var(--hig-font-mono);
}

.up-channel {
  width: 128px;
}

.up-version {
  width: 220px;
}

.up-notes,
.up-foot {
  margin: 12px 0 0;
  font-size: 12px;
  line-height: 19px;
  color: var(--hig-text3);
  white-space: pre-wrap;
  word-break: break-word;
}

.up-error {
  margin: 12px 0 0;
  font-size: 12px;
  line-height: 19px;
  color: var(--hig-err);
  white-space: pre-wrap;
  word-break: break-word;
}

.up-job {
  margin-top: 16px;
  padding: 12px 14px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-field);
}

.up-job-line {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-top: 8px;
}

.up-job-phase {
  font-size: 12px;
  font-weight: 600;
  color: var(--hig-text);
}

.up-log {
  margin: 10px 0 0;
  max-height: 120px;
  overflow: auto;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--hig-bg);
  font-family: var(--hig-font-mono);
  font-size: 11px;
  line-height: 17px;
  color: var(--hig-text2);
  white-space: pre-wrap;
}

.up-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 20px;
  padding-top: 16px;
  border-top: 1px solid var(--hig-separator);
}

.up-spacer {
  flex: 1;
}

@media (max-width: 640px) {
  .up-k {
    flex-basis: 104px;
  }

  .up-channel,
  .up-version {
    width: 100%;
    max-width: 180px;
  }

  .up-row {
    align-items: flex-start;
    padding: 8px 0;
  }
}
</style>
