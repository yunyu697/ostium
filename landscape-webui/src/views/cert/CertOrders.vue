<script lang="ts" setup>
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import {
  get_certs,
  get_cert_tasks,
  delete_cert,
  issue_cert,
  cancel_cert,
  revoke_cert,
  renew_cert,
} from "@/api/cert/order";
import type {
  CertConfig,
  CertTaskProgress,
} from "@landscape-router/types/api/schemas";
import { h, ref, onMounted, onUnmounted, computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  NButton,
  NTag,
  NInput,
  NDropdown,
  useDialog,
  useMessage,
  type DataTableColumns,
} from "naive-ui";
import CertOrderEditModal from "@/components/cert/order/CertOrderEditModal.vue";
import CertInfoModal from "@/components/cert/order/CertInfoModal.vue";
import { useFrontEndStore } from "@/stores/front_end_config";

const items = ref<CertConfig[]>([]);
const task_progress = ref<Map<string, CertTaskProgress>>(new Map());
const now_ms = ref(Date.now());
const { t } = useI18n();
const frontEndStore = useFrontEndStore();
const dialog = useDialog();
const message = useMessage();
const show_edit_modal = ref(false);
const edit_id = ref<string | null>(null);
const show_info_modal = ref(false);
const current_info_cert = ref<CertConfig | null>(null);
const loading_ids = ref<Set<string>>(new Set());
const loading = ref(true);
const load_error = ref(false);
let poll_timer: ReturnType<typeof setInterval> | null = null;
let refresh_promise: Promise<void> | null = null;
let refresh_queued = false;

const has_processing = computed(() =>
  items.value.some((item) => item.status === "processing"),
);

async function refresh() {
  loading.value = true;
  if (refresh_promise) {
    refresh_queued = true;
    await refresh_promise;
    return;
  }

  load_error.value = false;
  refresh_promise = (async () => {
    do {
      refresh_queued = false;
      const [certs, tasks] = await Promise.all([get_certs(), get_cert_tasks()]);
      items.value = certs;
      task_progress.value = new Map(tasks.map((task) => [task.cert_id, task]));
      now_ms.value = Date.now();
    } while (refresh_queued);
  })();

  try {
    await refresh_promise;
  } catch {
    items.value = [];
    load_error.value = true;
  } finally {
    refresh_promise = null;
    loading.value = false;
  }
}

function start_polling() {
  if (poll_timer) return;
  poll_timer = setInterval(refresh, 5000);
}

function stop_polling() {
  if (poll_timer) {
    clearInterval(poll_timer);
    poll_timer = null;
  }
}

watch(has_processing, (val) => {
  if (val) {
    start_polling();
  } else {
    stop_polling();
  }
});

onMounted(async () => {
  await refresh();
});

onUnmounted(() => {
  stop_polling();
});

function status_type(status?: string) {
  switch (status) {
    case "valid":
      return "success";
    case "pending":
    case "ready":
    case "processing":
      return "warning";
    case "cancelled":
      return "default";
    case "invalid":
    case "expired":
    case "revoked":
      return "error";
    default:
      return "default";
  }
}

function phase_remaining(progress: CertTaskProgress): number | null {
  if (progress.phase_deadline == null) return null;
  return Math.max(
    0,
    Math.floor((progress.phase_deadline - now_ms.value) / 1000),
  );
}

function phase_label(progress: CertTaskProgress): string {
  const parts = [t(`cert.phase_${progress.phase}`)];
  if (progress.phase_detail) {
    parts.push(frontEndStore.MASK_INFO(progress.phase_detail));
  }
  const remaining = phase_remaining(progress);
  if (remaining != null && remaining > 0) {
    parts.push(`~${remaining}s`);
  }
  return parts.join(" · ");
}

function is_acme(row: CertConfig) {
  return row.cert_type?.t === "acme";
}

function is_auto_renew(row: CertConfig) {
  return row.cert_type?.t === "acme" && row.cert_type.auto_renew;
}

function renew_before_days(row: CertConfig) {
  return row.cert_type?.t === "acme" ? row.cert_type.renew_before_days : null;
}

// 后端这个字段实测是秒（157766400 → 2020-01-01），这里兼容秒/毫秒两种单位，
// 避免哪天上游改成毫秒整列失效。
function to_ms(ts?: number | null) {
  if (!ts || !Number.isFinite(ts) || ts <= 0) return 0;
  return ts > 1e12 ? ts : ts * 1000;
}

function format_date(ts?: number | null) {
  const ms = to_ms(ts);
  if (!ms) return t("cert.cert_time_unknown");
  const date = new Date(ms);
  const year = date.getFullYear();
  if (!Number.isFinite(year)) return t("cert.cert_time_unknown");
  // 自动兜底的 rcgen 自签证书：notBefore 是 rcgen 默认的 1975-01-01、notAfter 落在 2126，
  // 都是证书里真实写的值（不是编的占位），照实标成「自签默认 / 长期有效」更好读。
  if (year < 2000) return t("cert.cert_time_default");
  if (year > 2100) return t("cert.cert_time_long");
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${year}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

type RemainingKind = "long" | "days" | "expired" | "unknown";

function remaining_kind(row: CertConfig): RemainingKind {
  if (row.status === "expired") return "expired";
  const ms = to_ms(row.expires_at);
  if (!ms) return "unknown";
  // 2126 年那种自签兜底、或 4096 年的长期证书，都不适合按天倒计时。
  if (new Date(ms).getFullYear() > 2100) return "long";
  return "days";
}

function remaining_days(row: CertConfig) {
  const ms = to_ms(row.expires_at);
  if (!ms) return 0;
  return Math.max(0, Math.ceil((ms - now_ms.value) / 86400000));
}

function remaining_text(row: CertConfig) {
  const kind = remaining_kind(row);
  if (kind === "long") return t("cert.cert_remaining_long");
  if (kind === "expired") return t("cert.cert_remaining_expired");
  if (kind === "unknown") return "—";
  return t("cert.cert_remaining_days", { n: remaining_days(row) });
}

function remaining_tag_type(row: CertConfig) {
  const kind = remaining_kind(row);
  if (kind === "long") return "success";
  if (kind === "expired") return "error";
  if (kind === "unknown") return "default";
  const days = remaining_days(row);
  if (days > 60) return "success";
  if (days >= 30) return "warning";
  return "error";
}

function set_loading(id: string, val: boolean) {
  if (val) {
    loading_ids.value.add(id);
  } else {
    loading_ids.value.delete(id);
  }
  loading_ids.value = new Set(loading_ids.value);
}

async function run_action(
  row: CertConfig,
  fn: (id: string) => Promise<unknown>,
) {
  const id = row.id!;
  set_loading(id, true);
  try {
    await fn(id);
    await refresh();
  } catch {
    message.error(t("cert.cert_action_failed"));
  } finally {
    set_loading(id, false);
  }
}

function open_edit(id: string | null) {
  edit_id.value = id;
  show_edit_modal.value = true;
}

function open_info(cert: CertConfig) {
  current_info_cert.value = cert;
  show_info_modal.value = true;
}

function confirm_delete(row: CertConfig) {
  dialog.warning({
    title: t("cert.cert_delete_title"),
    content: t("cert.cert_delete_confirm"),
    positiveText: t("common.delete"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => run_action(row, delete_cert),
  });
}

function confirm_cancel(row: CertConfig) {
  dialog.warning({
    title: t("cert.action_cancel"),
    content: t("cert.confirm_cancel"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => run_action(row, cancel_cert),
  });
}

function confirm_revoke(row: CertConfig) {
  dialog.warning({
    title: t("cert.action_revoke"),
    content: t("cert.confirm_revoke"),
    positiveText: t("cert.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => run_action(row, revoke_cert),
  });
}

function action_options(row: CertConfig) {
  const opts: { label: string; key: string }[] = [
    { label: t("common.edit"), key: "edit" },
  ];
  if (is_acme(row)) {
    if (
      ["pending", "invalid", "expired", "revoked", "cancelled"].includes(
        row.status ?? "",
      )
    ) {
      opts.push({ label: t("cert.action_issue"), key: "issue" });
    }
    if (["valid", "expired"].includes(row.status ?? "")) {
      opts.push({ label: t("cert.action_renew"), key: "renew" });
    }
    if (row.status === "processing") {
      opts.push({ label: t("cert.action_cancel"), key: "cancel" });
    }
    if (row.status === "valid") {
      opts.push({ label: t("cert.action_revoke"), key: "revoke" });
    }
  }
  opts.push({ label: t("common.delete"), key: "delete" });
  return opts;
}

function on_action(row: CertConfig, key: string) {
  if (key === "edit") return open_edit(row.id!);
  if (key === "issue") return run_action(row, issue_cert);
  if (key === "renew") return run_action(row, renew_cert);
  if (key === "cancel") return confirm_cancel(row);
  if (key === "revoke") return confirm_revoke(row);
  if (key === "delete") return confirm_delete(row);
}

// 页头四张 stat 卡：证书总数 / 最近到期 / 自动续期 / 需处理。
// 只取真实字段：status、expires_at、cert_type.auto_renew / renew_before_days。
// 原型的「续期失败」没有历史数据源，这里换成可算的「异常」= invalid/expired/revoked。
const stats = computed(() => {
  const list = items.value;
  const total = list.length;
  const valid = list.filter((row) => row.status === "valid").length;
  const pending = list.filter((row) =>
    ["pending", "ready", "processing"].includes(row.status ?? ""),
  ).length;
  const bad = list.filter((row) =>
    ["invalid", "expired", "revoked"].includes(row.status ?? ""),
  ).length;
  const acme = list.filter(is_acme);
  const auto = acme.filter(is_auto_renew);
  const auto_on = auto.length;
  const renew_before = auto.length
    ? Math.min(...auto.map((row) => renew_before_days(row) ?? 0))
    : null;
  let next: { days: number; domain: string } | null = null;
  for (const row of list) {
    if (row.status !== "valid" || !row.expires_at) continue;
    // 长期证书不参与「最近到期」排序。
    if (remaining_kind(row) !== "days") continue;
    const days = remaining_days(row);
    if (!next || days < next.days) {
      next = {
        days,
        domain: frontEndStore.MASK_INFO(row.domains?.[0] ?? row.name ?? ""),
      };
    }
  }
  return {
    total,
    valid,
    pending,
    bad,
    next,
    need: pending + bad,
    acme_total: acme.length,
    auto_on,
    renew_before,
  };
});

const query = ref("");
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return items.value;
  return items.value.filter((row) =>
    [row.name, ...(row.domains ?? [])]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(q),
  );
});

const columns = computed<DataTableColumns<CertConfig>>(() => [
  {
    title: t("cert.cert_domains"),
    key: "domains",
    minWidth: 250,
    render(row) {
      const domains = row.domains ?? [];
      const all = domains.map((d: string) => frontEndStore.MASK_INFO(d));
      const primary = all[0] ?? frontEndStore.MASK_INFO(row.name ?? "");
      const children: any[] = [
        h(
          "span",
          { class: "cert-domain-name", title: all.join("\n") },
          primary,
        ),
      ];
      if (all.length > 1) {
        children.push(
          h(
            "span",
            { class: "cert-domain-more" },
            t("cert.cert_domains_more", { n: all.length - 1 }),
          ),
        );
      }
      return h("div", { class: "cert-domain" }, children);
    },
  },
  {
    title: t("cert.cert_issued_at"),
    key: "issued_at",
    width: 105,
    render(row) {
      return h("span", { class: "cert-date" }, format_date(row.issued_at));
    },
  },
  {
    title: t("cert.cert_expires"),
    key: "expires_at",
    width: 120,
    render(row) {
      return h("span", { class: "cert-date" }, format_date(row.expires_at));
    },
  },
  {
    title: t("cert.cert_remaining"),
    key: "remaining",
    width: 100,
    render(row) {
      return h(
        NTag,
        { size: "small", type: remaining_tag_type(row), bordered: false },
        () => remaining_text(row),
      );
    },
  },
  {
    title: t("cert.cert_status"),
    key: "status",
    width: 130,
    render(row) {
      const tag = h(
        NTag,
        { size: "small", type: status_type(row.status) },
        () => t(`cert.status_${row.status}`),
      );
      const progress = task_progress.value.get(row.id!);
      if (row.status !== "processing" || !progress) {
        return tag;
      }
      return h("div", { class: "cert-status" }, [
        tag,
        h(
          "span",
          { class: "cert-progress", title: phase_label(progress) },
          phase_label(progress),
        ),
      ]);
    },
  },
  {
    title: t("common.actions"),
    key: "actions",
    width: 150,
    align: "right",
    render(row) {
      const id = row.id!;
      const is_loading = loading_ids.value.has(id);
      return h("div", { class: "cert-actions" }, [
        h(
          NButton,
          {
            size: "small",
            secondary: true,
            onClick: () => open_info(row),
          },
          () => t("cert.action_view"),
        ),
        h(
          NDropdown,
          {
            options: action_options(row),
            trigger: "click",
            disabled: is_loading,
            onSelect: (key: string) => on_action(row, key),
          },
          {
            default: () =>
              h(
                NButton,
                { size: "small", secondary: true, loading: is_loading },
                () => t("cert.action_more"),
              ),
          },
        ),
      ]);
    },
  },
]);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("cert.cert_title") }}</h1>
        <div class="pg-lede">{{ t("cert.page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button size="small" type="primary" @click="open_edit(null)">
          {{ t("common.create") }}
        </n-button>
      </div>
    </div>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span
            class="ico"
            style="
              background: color-mix(
                in srgb,
                var(--hig-accent) 12%,
                transparent
              );
              color: var(--hig-accent);
            "
          >
            <svg viewBox="0 0 24 24">
              <path d="M12 3 4 6v6c0 4.4 3.4 7.9 8 9 4.6-1.1 8-4.6 8-9V6z" />
            </svg>
          </span>
          <span class="k">{{ t("cert.stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">
          {{
            stats.total
              ? t("cert.stat_total_note", { v: stats.valid })
              : t("cert.stat_total_empty")
          }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span
            class="ico"
            style="
              background: color-mix(in srgb, var(--hig-text3) 12%, transparent);
              color: var(--hig-text2);
            "
          >
            <svg viewBox="0 0 24 24">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 8v4l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("cert.stat_next") }}</span>
        </div>
        <div class="v">
          {{ stats.next ? stats.next.days : "—"
          }}<span v-if="stats.next" class="u">{{ t("cert.unit_day") }}</span>
        </div>
        <div class="f mono">
          {{ stats.next?.domain || t("cert.stat_next_none") }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span
            class="ico"
            style="
              background: color-mix(in srgb, var(--hig-text3) 12%, transparent);
              color: var(--hig-text2);
            "
          >
            <svg viewBox="0 0 24 24">
              <path d="M3 12a9 9 0 0 1 15-6.7L21 8" />
              <path d="M21 3v5h-5" />
              <path d="M21 12a9 9 0 0 1-15 6.7L3 16" />
              <path d="M3 21v-5h5" />
            </svg>
          </span>
          <span class="k">{{ t("cert.stat_auto_renew") }}</span>
        </div>
        <div class="v">
          {{ stats.acme_total ? `${stats.auto_on}/${stats.acme_total}` : "—" }}
        </div>
        <div class="f">
          {{
            stats.acme_total
              ? stats.auto_on
                ? t("cert.stat_auto_renew_days", { d: stats.renew_before })
                : t("cert.stat_auto_renew_off")
              : t("cert.stat_auto_renew_none")
          }}
        </div>
      </div>

      <div class="pg-stat">
        <div class="tp">
          <span
            class="ico"
            :style="
              stats.need
                ? 'background:color-mix(in srgb, var(--hig-warn) 12%, transparent);color:var(--hig-warn)'
                : 'background:color-mix(in srgb, var(--hig-text3) 12%, transparent);color:var(--hig-text2)'
            "
          >
            <svg viewBox="0 0 24 24">
              <path d="M12 4 2 20h20z" />
              <path d="M12 10v4M12 17h.01" />
            </svg>
          </span>
          <span class="k">{{ t("cert.stat_need") }}</span>
        </div>
        <div class="v">{{ stats.need }}</div>
        <div class="f">
          {{ t("cert.stat_need_note", { p: stats.pending, b: stats.bad }) }}
        </div>
      </div>
    </div>

    <n-card class="pg-card">
      <template #header>
        <span>
          {{ t("cert.section_certs") }}
          <span class="pg-note">{{
            t("cert.count_note", { n: filtered.length })
          }}</span>
        </span>
      </template>
      <template #header-extra>
        <n-input
          v-model:value="query"
          size="small"
          clearable
          class="pg-search"
          :placeholder="t('cert.search_ph')"
        />
      </template>

      <div class="table-scroll">
        <n-spin :show="loading" :description="t('common.loading')">
          <div v-if="load_error" class="list-loading-placeholder">
            <n-empty :description="t('common.load_error')" />
          </div>
          <ResponsiveDataTable
            v-else
            :columns="columns"
            :data="filtered"
            :bordered="false"
            :single-line="true"
            size="small"
            :scroll-x="855"
            style="min-width: 855px"
          >
            <template #empty>
              <n-empty :description="t('cert.cert_empty')">
                <template #extra>
                  <div class="cert-empty-hint">
                    {{ t("cert.cert_empty_hint") }}
                  </div>
                </template>
              </n-empty>
            </template>
          </ResponsiveDataTable>
        </n-spin>
      </div>
    </n-card>

    <CertOrderEditModal
      :rule_id="edit_id"
      @refresh="refresh"
      v-model:show="show_edit_modal"
    />
    <CertInfoModal :cert="current_info_cert" v-model:show="show_info_modal" />
  </div>
</template>

<style scoped>
/* 表格单元格由 render() 的 h() 生成，VNode 会挂上 CellRender 的 scope，
   本组件的 scoped 选择器匹配不到，必须走 :deep()。 */
:deep(.cert-domain) {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
:deep(.cert-domain-name) {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-weight: 600;
  font-size: 12px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
:deep(.cert-domain-more) {
  flex: none;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  color: var(--m3-on-surface-variant);
}
:deep(.cert-date) {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  white-space: nowrap;
  color: var(--m3-on-surface-variant);
}
:deep(.cert-status) {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
:deep(.cert-progress) {
  display: block;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--m3-on-surface-variant);
}
:deep(.cert-actions) {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
}
:deep(.cert-actions .n-button) {
  min-width: 56px;
}
.cert-empty-hint {
  font-size: 12px;
  color: var(--m3-on-surface-variant);
  max-width: 360px;
  text-align: center;
}
</style>
