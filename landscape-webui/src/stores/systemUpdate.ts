import { defineStore } from "pinia";
import { computed, ref } from "vue";
import * as api from "@/api/systemUpdate";
import type {
  UpdateChannel,
  UpdateJob,
  UpdateStatus,
  UpdateSummary,
} from "@/api/systemUpdate";

const LAST_CHECK_KEY = "ostium.update.lastAutoCheck";
const AUTO_CHECK_MS = 6 * 60 * 60 * 1000;

export const useSystemUpdateStore = defineStore("systemUpdate", () => {
  const status = ref<UpdateStatus | null>(null);
  const versions = ref<UpdateSummary[]>([]);
  const job = ref<UpdateJob | null>(null);
  const panelOpen = ref(false);
  const loading = ref(false);
  const checking = ref(false);
  const busy = ref(false);
  const error = ref("");

  const current = computed(() => status.value?.current_version ?? "");
  const channel = computed<UpdateChannel>(
    () => status.value?.channel ?? "stable",
  );
  const notify = computed(() => status.value?.notify ?? true);
  const latest = computed(() => status.value?.latest ?? null);
  const available = computed(
    () => !!status.value?.notify && !!latest.value?.update_available,
  );
  const installSupported = computed(
    () => status.value?.install_supported ?? false,
  );
  const running = computed(() => {
    const phase = job.value?.phase;
    return !!phase && !["success", "failed"].includes(phase);
  });

  async function load() {
    loading.value = true;
    try {
      status.value = await api.get_status();
      error.value = "";
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    } finally {
      loading.value = false;
    }
  }

  async function check(refresh = false) {
    if (checking.value) return;
    checking.value = true;
    error.value = "";
    try {
      const res = await api.check_update(channel.value, refresh);
      if (status.value) {
        status.value.last_check_at = res.checked_at;
        status.value.latest = res.latest ?? null;
        status.value.last_error = res.error ?? null;
      } else {
        await load();
      }
      localStorage.setItem(LAST_CHECK_KEY, String(Date.now()));
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    } finally {
      checking.value = false;
    }
  }

  async function ensureFresh() {
    if (status.value) return;
    await load();
    if (!notify.value) return;
    const last = Number(localStorage.getItem(LAST_CHECK_KEY) || 0);
    if (Date.now() - last > AUTO_CHECK_MS) {
      void check(false);
    }
  }

  async function loadVersions() {
    try {
      versions.value = await api.list_versions(channel.value);
    } catch {
      versions.value = [];
    }
  }

  async function install(version?: string | null) {
    busy.value = true;
    error.value = "";
    try {
      job.value = await api.install_update({
        version: version?.trim() || null,
        channel: channel.value,
      });
      await pollJob(job.value.id);
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    } finally {
      busy.value = false;
    }
  }

  async function rollback() {
    busy.value = true;
    error.value = "";
    try {
      job.value = await api.rollback_update();
      await pollJob(job.value.id);
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    } finally {
      busy.value = false;
    }
  }

  async function pollJob(id: string) {
    let misses = 0;
    for (let i = 0; i < 180; i += 1) {
      await new Promise((r) => setTimeout(r, 1500));
      try {
        job.value = await api.get_job(id);
        misses = 0;
        if (job.value.phase === "success" || job.value.phase === "failed") {
          break;
        }
      } catch {
        // 安装时后端会重启，短暂 502 是预期；连续失败太久才算任务失联。
        misses += 1;
        if (misses > 40) break;
      }
    }
    await load();
    await loadVersions();
  }

  async function setChannel(next: UpdateChannel) {
    if (status.value) status.value.channel = next;
    error.value = "";
    try {
      await api.save_settings({ channel: next });
      versions.value = [];
      await check(true);
      await loadVersions();
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    }
  }

  async function setNotify(next: boolean) {
    if (status.value) status.value.notify = next;
    error.value = "";
    try {
      await api.save_settings({ notify: next });
      if (next) void check(false);
    } catch (e: any) {
      error.value = String(e?.message ?? e);
    }
  }

  function openPanel(checkNow = true) {
    panelOpen.value = true;
    if (!status.value) void load();
    void loadVersions();
    if (checkNow && notify.value) void check(false);
  }

  function closePanel() {
    panelOpen.value = false;
  }

  return {
    status,
    versions,
    job,
    panelOpen,
    loading,
    checking,
    busy,
    error,
    current,
    channel,
    notify,
    latest,
    available,
    installSupported,
    running,
    load,
    check,
    ensureFresh,
    loadVersions,
    install,
    rollback,
    setChannel,
    setNotify,
    openPanel,
    closePanel,
  };
});
