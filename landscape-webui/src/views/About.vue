<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import type { LandscapeSystemInfo } from "@landscape-router/types/api/schemas";
import type { AppKind, KernelInfo } from "@/api/apps";
import type { BackupTarget } from "@/api/platform";
import type { ConfigRevisionList } from "@/api/systemConfigRevision";
import type { PowerHealthSnapshot } from "@/api/systemPowerHealth";
import { get_kernel } from "@/api/apps";
import { list_backups } from "@/api/platform";
import { get_host_metric_history, get_sysinfo } from "@/api/sys";
import { list_config_revisions } from "@/api/systemConfigRevision";
import { get_power_health } from "@/api/systemPowerHealth";
import { useSystemUpdateStore } from "@/stores/systemUpdate";
import { copy_with_fallback } from "@/lib/common";

/**
 * T8 系统页族第三页 `/about`（稿 `screens.html#f-t8` 的「关于 700」）：
 * 一张 700 卡——读数 3 列 6 项（每项点一下即复制）→ 诊断摘要 → 升级 → 健康检查 6 项 → 许可页脚。
 * 不带左侧对象树，由布局层按 `meta.bare` 收起（同 404 / 不可用）。
 *
 * 稿里三样没有来源的东西按 §3-31(d) 判死，不接假件：
 * ① 读数「存储 41% 已用」——后端 `statvfs` 只在告警内部用（`alerts.rs` 的 `read_disk_used_percent`），
 *    没有磁盘使用率接口，改读可得的 CPU 架构；
 * ② 「下载 zip」诊断包——没有打包/日志下载端点，本页改「复制诊断摘要」，只汇总这页读得到的值；
 * ③ 页脚「反馈 12 条」——没有 issue / 反馈计数接口。
 */
const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const update = useSystemUpdateStore();

const sysinfo = ref<LandscapeSystemInfo | null>(null);
const kernel_versions = ref<Partial<Record<AppKind, string>>>({});
const mem_pct = ref<number | null>(null);
const power = ref<PowerHealthSnapshot | null>(null);
const revs = ref<ConfigRevisionList | null>(null);
const backups = ref<BackupTarget[]>([]);
const loading = ref(false);
const notes_open = ref(false);

const version = computed(() => update.current || __APP_VERSION__);

/************ 时间与日期 ************/

function short_date(ts: number) {
  if (!ts) return "—";
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** 后端有的给秒有的给毫秒，超过 1e11 当毫秒。 */
function to_ms(ts: number) {
  return ts > 1e11 ? ts : ts * 1000;
}

function stamp(ts: number | null | undefined) {
  if (!ts) return "—";
  const d = new Date(to_ms(ts));
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/************ 配置版本与备份（健康检查要用，先算） ************/

const rev_cur = computed(() => {
  const list = revs.value?.revisions ?? [];
  return list.find((r) => r.current) ?? list[0] ?? null;
});
const rev_prev = computed(() => {
  const list = revs.value?.revisions ?? [];
  const i = list.findIndex((r) => r.id === rev_cur.value?.id);
  return i >= 0 ? (list[i + 1] ?? null) : null;
});

const backup_total = computed(() =>
  backups.value.reduce((n, b) => n + (b.backups?.length ?? 0), 0),
);
const backup_latest = computed(() => {
  let ts = 0;
  backups.value.forEach((b) =>
    (b.backups ?? []).forEach((f) => {
      const at = f.created_at ?? 0;
      if (at > ts) ts = at;
    }),
  );
  return ts ? to_ms(ts) : 0;
});

/************ 读数 ************/

const uptime = computed(() => {
  const start = sysinfo.value?.start_at;
  if (!start) return null;
  const ms = Date.now() - start * 1000;
  if (ms <= 0) return null;
  const days = Math.floor(ms / 86400000);
  if (days >= 1) return t("about.unit_day", { n: days });
  return t("about.unit_hour", {
    n: Math.max(1, Math.floor(ms / 3600000)),
  });
});

const kernel_text = computed(() => {
  const entries = Object.entries(kernel_versions.value).filter(([, v]) => v);
  if (!entries.length) return t("about.kv_kernel_none");
  return entries.map(([k, v]) => `${k} ${v}`).join(" · ");
});

const sys_text = computed(() => {
  const i = sysinfo.value;
  if (!i) return "—";
  const name = i.system_name || i.os_version || "";
  const kernel = i.kernel_version || "";
  if (name && kernel) return `${name} · ${kernel}`;
  return name || kernel || "—";
});

const readings = computed(() => {
  const i = sysinfo.value;
  return [
    { key: "version", k: t("about.version_label"), v: version.value },
    { key: "kernel", k: t("about.kv_kernel"), v: kernel_text.value },
    { key: "uptime", k: t("about.kv_uptime"), v: uptime.value ?? "—" },
    { key: "device", k: t("about.kv_device"), v: i?.host_name || "—" },
    { key: "system", k: t("about.kv_system"), v: sys_text.value },
    // 稿的「存储 %」无接口，改可读的 CPU 架构（判死见文件头注释）
    { key: "arch", k: t("about.kv_arch"), v: i?.cpu_arch || "—" },
  ];
});

/************ 健康检查 ************/

type HealthStatus = "ok" | "warn" | "unknown";

const temp_max = computed(() => power.value?.config?.smart_temp_max_c ?? null);

const health = computed<{ key: string; s: HealthStatus; text: string }[]>(
  () => {
    const rows: { key: string; s: HealthStatus; text: string }[] = [];

    const disk = power.value?.disk;
    if (!disk || disk.state === "unavailable") {
      rows.push({
        key: "disk",
        s: "unknown",
        text: t("about.h_disk_na", { reason: disk?.reason || "—" }),
      });
    } else if (disk.state === "healthy") {
      rows.push({ key: "disk", s: "ok", text: t("about.h_disk_ok") });
    } else {
      rows.push({
        key: "disk",
        s: "warn",
        text: t("about.h_disk_warn", { reason: disk.warn_reasons?.[0] || "—" }),
      });
    }

    rows.push({
      key: "mem",
      s: mem_pct.value === null ? "unknown" : "ok",
      text:
        mem_pct.value === null
          ? t("about.h_mem_na")
          : t("about.h_mem", { pct: Math.round(Number(mem_pct.value)) }),
    });

    const temp = disk?.temperature_c ?? null;
    if (temp === null) {
      rows.push({ key: "temp", s: "unknown", text: t("about.h_temp_na") });
    } else {
      const over = temp_max.value !== null && temp > temp_max.value;
      rows.push({
        key: "temp",
        s: over ? "warn" : "ok",
        text:
          temp_max.value !== null
            ? t("about.h_temp", { t: temp, max: temp_max.value })
            : t("about.h_temp_only", { t: temp }),
      });
    }

    const has_kernel = Object.values(kernel_versions.value).some((v) => v);
    rows.push({
      key: "kernel",
      s: has_kernel ? "ok" : "warn",
      text: has_kernel
        ? t("about.h_kernel", { v: kernel_text.value })
        : t("about.h_kernel_none"),
    });

    const cur = rev_cur.value;
    const prev = rev_prev.value;
    if (!cur) {
      rows.push({ key: "rev", s: "unknown", text: t("about.h_rev_none") });
    } else {
      const sha = cur.sha256.slice(0, 8);
      if (!prev) {
        rows.push({
          key: "rev",
          s: "unknown",
          text: t("about.h_rev_one", { sha }),
        });
      } else if (prev.sha256 === cur.sha256) {
        rows.push({
          key: "rev",
          s: "ok",
          text: t("about.h_rev_same", { sha }),
        });
      } else {
        rows.push({
          key: "rev",
          s: "warn",
          text: t("about.h_rev_diff", { sha }),
        });
      }
    }

    const n = backup_total.value;
    rows.push({
      key: "backup",
      s: n > 0 ? "ok" : "warn",
      text:
        n > 0
          ? t("about.h_backup", { n, date: short_date(backup_latest.value) })
          : t("about.h_backup_none"),
    });

    return rows;
  },
);

const health_ok = computed(
  () => health.value.filter((r) => r.s === "ok").length,
);
const health_all = computed(() => health_ok.value === health.value.length);

/************ 诊断摘要 ************/

const diag_lines = computed(() =>
  [
    `Ostium v${version.value}`,
    ...readings.value.map((r) => `${r.k}: ${r.v}`),
    `config.sha256: ${rev_cur.value?.sha256 ?? "—"}`,
    `config.revisions: ${revs.value?.revisions.length ?? 0}`,
    `backups: ${backup_total.value}`,
  ].join("\n"),
);

/**
 * 面板平时是 `http://<局域网 IP>`，不是安全上下文 —— 复制链与 404 页共用
 * `lib/common.ts` 的 `copy_with_fallback`，这里只管提示文案。
 * 本页「只读值都能复制走」是稿里的硬要求，复制这条链不能只在 https 下成立。
 */
async function copy(text: string) {
  const ok = await copy_with_fallback(text);
  if (ok) (window as any).$message?.success(t("about.copy_ok"));
  else (window as any).$message?.error(t("about.copy_fail"));
}

/************ 升级 ************/

const update_line = computed(() => {
  if (update.available && update.latest) {
    return t("about.up_newer", {
      cur: version.value,
      latest: update.latest.version,
    });
  }
  if (update.status?.last_check_at) {
    return t("about.up_latest", { time: stamp(update.status.last_check_at) });
  }
  return t("about.up_unchecked");
});

async function check_now() {
  update.openPanel(false);
  await update.check(true);
}

/************ 载入 ************/

async function load_all() {
  loading.value = true;
  const kinds: AppKind[] = ["sing-box", "mihomo"];
  await Promise.allSettled([
    get_sysinfo().then((v) => {
      sysinfo.value = v;
    }),
    get_power_health().then((v) => {
      power.value = v;
    }),
    list_config_revisions().then((v) => {
      revs.value = v;
    }),
    list_backups().then((v) => {
      backups.value = Array.isArray(v) ? v : [];
    }),
    get_host_metric_history().then((v) => {
      const last = v.samples[v.samples.length - 1];
      mem_pct.value = last ? Number(last.mem) : null;
    }),
    ...kinds.map((k) =>
      get_kernel(k).then((info: KernelInfo) => {
        const v = info?.installed?.version;
        if (v) kernel_versions.value[k] = v;
      }),
    ),
  ]);
  loading.value = false;
}

onMounted(() => {
  void update.ensureFresh();
  void load_all();
  if (route.query.update === "1") {
    update.openPanel();
    void router.replace({ path: "/about", query: {} });
  }
});
</script>

<template>
  <div class="ab-page">
    <div class="ab-card">
      <header class="ab-head">
        <h1 class="ab-title">{{ t("about.head_title") }}</h1>
        <p class="ab-note">{{ t("about.head_note") }}</p>
      </header>

      <n-spin v-if="loading" :description="t('common.loading')" />

      <div class="ab-read">
        <button
          v-for="r in readings"
          :key="r.key"
          type="button"
          class="ab-kv"
          :title="t('about.copy_hint')"
          @click="copy(`${r.k}: ${r.v}`)"
        >
          <span class="k">{{ r.k }}</span>
          <span class="v">{{ r.v }}</span>
        </button>
      </div>

      <section class="ab-sec">
        <div class="psec">{{ t("about.sec_diag") }}</div>
        <div class="ab-diag">
          <div class="ab-diag-text">
            <p>{{ t("about.diag_include") }}</p>
            <p class="dim">{{ t("about.diag_exclude") }}</p>
          </div>
          <n-button size="small" secondary @click="copy(diag_lines)">
            {{ t("about.diag_copy") }}
          </n-button>
        </div>
      </section>

      <section class="ab-sec">
        <div class="psec">{{ t("about.sec_update") }}</div>
        <div class="ab-upd">
          <p class="ab-upd-line">{{ update_line }}</p>
          <div class="ab-upd-act">
            <n-button
              v-if="update.available"
              size="small"
              secondary
              @click="notes_open = true"
            >
              {{ t("about.up_notes") }}
            </n-button>
            <n-button
              v-if="update.available"
              size="small"
              type="primary"
              @click="update.openPanel()"
            >
              {{ t("about.up_install") }}
            </n-button>
            <n-button
              v-else
              size="small"
              type="primary"
              :loading="update.checking"
              :disabled="update.checking"
              @click="check_now"
            >
              {{ t("about.up_check") }}
            </n-button>
          </div>
        </div>
      </section>

      <section class="ab-sec">
        <div class="psec">
          {{
            health_all
              ? t("about.sec_health_all", { n: health.length })
              : t("about.sec_health_part", { ok: health_ok, n: health.length })
          }}
        </div>
        <div class="ab-hp">
          <div v-for="h in health" :key="h.key" class="ab-hrow">
            <span class="dot" :class="h.s"></span>
            <span class="ab-htext">{{ h.text }}</span>
          </div>
        </div>
      </section>

      <footer class="ab-foot">
        <span>{{ t("about.foot_license") }} · GPL-3.0</span>
        <span>·</span>
        <span>{{ t("about.foot_upstream") }}</span>
        <span>·</span>
        <span>{{ t("about.foot_repo") }}</span>
      </footer>
    </div>

    <n-modal v-model:show="notes_open">
      <div class="ab-notes">
        <div class="ab-notes-head">
          <span class="psec">
            {{ t("about.up_notes")
            }}<template v-if="update.latest">
              · v{{ update.latest.version }}</template
            >
          </span>
        </div>
        <pre class="ab-notes-body">{{
          update.latest?.notes || t("about.notes_empty")
        }}</pre>
        <div class="ab-notes-foot">
          <n-button size="small" secondary @click="notes_open = false">
            {{ t("common.cancel") }}
          </n-button>
        </div>
      </div>
    </n-modal>
  </div>
</template>

<style scoped>
.ab-page {
  flex: 1;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  min-width: 0;
  min-height: 100%;
  box-sizing: border-box;
  padding: 40px;
  background: var(--v0-bg);
  overflow: auto;
}

.ab-card {
  box-sizing: border-box;
  width: 700px;
  max-width: 100%;
  padding: 0 0 24px;
  border: 1px solid var(--v0-line);
  border-radius: 18px;
  background: var(--v0-panel);
  box-shadow: 0 8px 30px rgba(22, 27, 35, 0.06);
}

.ab-head {
  padding: 26px 30px;
  border-bottom: 1px solid var(--v0-line2);
}

.ab-title {
  margin: 0;
  font-size: 19px;
  line-height: 1.35;
  font-weight: 700;
  color: var(--v0-txt);
}

.ab-note {
  margin: 5px 0 0;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--v0-faint);
}

.ab-read {
  display: grid;
  grid-template-columns: 1fr 1fr 1fr;
  gap: 18px 20px;
  padding: 22px 30px;
}

.ab-kv {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  padding: 0;
  border: 0;
  background: none;
  text-align: left;
  cursor: pointer;
  font: inherit;
}

.ab-kv .k {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--v0-faint);
}

.ab-kv .v {
  font-size: 13px;
  line-height: 1.5;
  color: var(--v0-txt);
  word-break: break-word;
}

.ab-kv:hover .v {
  color: var(--v0-acc);
}

.ab-kv:focus-visible {
  outline: 2px solid var(--v0-acc);
  outline-offset: 2px;
  border-radius: 4px;
}

.ab-sec {
  padding: 0 30px 22px;
}

.psec {
  font-size: 12px;
  font-weight: 600;
  color: var(--v0-mut);
}

.ab-diag {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 8px;
}

.ab-diag-text {
  flex: 1;
  min-width: 0;
  padding: 12px;
  border-radius: 10px;
  background: #f7f9fc;
  font-size: 11.5px;
  line-height: 1.7;
  color: #4a545f;
}

.ab-diag-text p {
  margin: 0;
}

.ab-diag-text .dim {
  color: #6a7480;
}

.ab-upd {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 8px;
}

.ab-upd-line {
  flex: 1;
  min-width: 0;
  margin: 0;
  font-size: 12px;
  line-height: 1.7;
  color: #4a545f;
}

.ab-upd-act {
  display: flex;
  gap: 8px;
  flex: none;
}

.ab-hp {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px 16px;
  margin-top: 8px;
}

.ab-hrow {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  font-size: 11.5px;
  color: var(--v0-txt);
}

.dot {
  width: 6px;
  height: 6px;
  flex: none;
  border-radius: 50%;
  background: var(--v0-faint);
}

.dot.ok {
  background: var(--v0-ok);
}

.dot.warn {
  background: var(--v0-warn);
}

.ab-htext {
  flex: 1 1 auto;
  min-width: 0;
  overflow: visible;
  overflow-wrap: anywhere;
  text-overflow: clip;
  white-space: normal;
}

.ab-foot {
  display: flex;
  gap: 8px;
  padding: 0 30px;
  font-size: 11px;
  color: var(--v0-faint);
  flex-wrap: wrap;
}

.ab-notes {
  width: 560px;
  max-width: calc(100vw - 40px);
  border-radius: 14px;
  background: var(--v0-panel);
  overflow: hidden;
}

.ab-notes-head {
  padding: 16px 20px 10px;
  border-bottom: 1px solid var(--v0-line2);
}

.ab-notes-body {
  margin: 0;
  padding: 14px 20px;
  max-height: 50vh;
  overflow: auto;
  font-size: 12px;
  line-height: 1.7;
  color: var(--v0-txt);
  white-space: pre-wrap;
  word-break: break-word;
}

.ab-notes-foot {
  display: flex;
  justify-content: flex-end;
  padding: 0 20px 16px;
}

/* 稿 `#f-t8` 关于段的按钮是 `btn lg`：40 高 / 13 字 / 圆角 10 */
.ab-diag :deep(.n-button),
.ab-upd-act :deep(.n-button) {
  height: 40px;
  padding: 0 16px;
  font-size: var(--v0-fs-btn, 13px);
  border-radius: var(--v0-r-btn, 10px);
}

@media (max-width: 760px) {
  .ab-page {
    padding: 16px;
  }
  /* 卡宽 700 固定值在 390 档会把外层 flex 项（min-width:auto）的 min-content 撑到 732；
   * 窄档改为随容器（760 档 728、390 档 358）。 */
  .ab-card {
    width: 100%;
  }
  .ab-read {
    grid-template-columns: 1fr 1fr;
  }
  .ab-hp {
    grid-template-columns: 1fr;
  }
  .ab-diag,
  .ab-upd {
    flex-direction: column;
    align-items: stretch;
  }
}
</style>
